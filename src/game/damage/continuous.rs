use super::Game;
use crate::game::{Seat, depths::PermanentRef};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::game) struct TurnRestrictions {
    pub(in crate::game) no_prevention: bool,
    pub(in crate::game) no_life_gain: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Rules {
    pub(crate) exile_graveyard_for_damage: bool,
    pub(crate) exile_creature_hit_by_equipped: bool,
    pub(crate) life_floor: Option<LifeFloor>,
    pub(crate) double_opponent_life_loss_during_turn: bool,
    pub(crate) prevent_damage_life_loss_as_monarch: bool,
    pub(crate) destroy_damage_source: Option<super::DestroyDamageSource>,
    pub(crate) gain_for_creature_death: bool,
    pub(crate) no_gain: bool,
    pub(crate) freeze_controller_life: bool,
    pub(crate) unpreventable: bool,
    pub(crate) wither: bool,
    pub(crate) no_poison: bool,
    pub(crate) no_minus: bool,
    pub(crate) strip_infect: bool,
    pub(crate) prefer_persist: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LifeFloor {
    pub(crate) minimum: i32,
    pub(crate) requires_creature: bool,
}

#[derive(Clone, Copy)]
enum LifeLossChange {
    Double,
    Limit(i64),
}

impl Game<'_> {
    /// Choose the affected player's order when more than one life-loss replacement applies.
    pub fn set_life_loss_replacement_order(&mut self, seat: Seat, order: Vec<PermanentRef>) {
        self.player_mut(seat).life_loss_replacement_order = order;
    }

    pub(in crate::game) fn life_loss_from_damage(&self, seat: Seat, damage: u32) -> i64 {
        self.replace_life_loss(seat, i64::from(damage), true)
    }

    pub(in crate::game) fn replace_life_loss(
        &self,
        seat: Seat,
        mut amount: i64,
        damage: bool,
    ) -> i64 {
        let player = self.player(seat);
        if amount == 0 || player.life_total_frozen() {
            return 0;
        }
        let doubles_apply = self
            .turn_players()
            .any(|owner| !self.allied(owner, seat) && self.player(owner).seen_damage_rules);
        let check_damage_rules = damage && player.seen_damage_rules;
        if !doubles_apply && !check_damage_rules {
            return amount;
        }
        if check_damage_rules
            && self.monarch() == Some(seat)
            && player
                .battlefield
                .iter()
                .any(|b| b.card.damage_rules.prevent_damage_life_loss_as_monarch)
        {
            return 0;
        }
        let controls_creature = check_damage_rules
            && player
                .battlefield
                .iter()
                .any(|b| b.power_toughness().is_some());
        let mut effects: Vec<_> = self
            .seats()
            .iter()
            .copied()
            .flat_map(|owner| {
                let doubles =
                    doubles_apply && self.is_player_turn(owner) && !self.allied(owner, seat);
                let limits = check_damage_rules && owner == seat;
                self.player(owner)
                    .battlefield
                    .iter()
                    .filter_map(move |body| {
                        let rule = body.card.damage_rules;
                        let change = if doubles && rule.double_opponent_life_loss_during_turn {
                            LifeLossChange::Double
                        } else if limits {
                            let floor = rule.life_floor?;
                            if player.life < floor.minimum
                                || floor.requires_creature && !controls_creature
                            {
                                return None;
                            }
                            LifeLossChange::Limit(i64::from(player.life) - i64::from(floor.minimum))
                        } else {
                            return None;
                        };
                        Some((
                            PermanentRef {
                                controller: owner,
                                id: body.id,
                            },
                            change,
                        ))
                    })
            })
            .collect();
        let order = &player.life_loss_replacement_order;
        if !order.is_empty() {
            // Listed replacements have priority over unlisted ones, preserving battlefield order for ties.
            effects.sort_by_key(|(source, _)| {
                order.iter().position(|v| v == source).unwrap_or(usize::MAX)
            });
        }
        while amount > 0 {
            let index = effects.iter().position(|(_, effect)| match *effect {
                LifeLossChange::Double => true,
                LifeLossChange::Limit(limit) => amount > limit,
            });
            let Some(index) = index else {
                break;
            };
            match effects.remove(index).1 {
                LifeLossChange::Double => amount = amount.saturating_mul(2),
                LifeLossChange::Limit(limit) => amount = limit,
            }
        }
        amount
    }

    pub(in crate::game) fn refresh_damage_rules(&mut self) {
        let temporary = self.turn_damage_restrictions;
        if temporary == TurnRestrictions::default()
            && !self.is_two_headed_giant()
            && !self
                .players
                .iter()
                .any(|p| p.seen_damage_rules || p.damage_unpreventable || p.cannot_gain_life)
        {
            return;
        }
        let rules = self.player_slots().map(|player| {
            let mut active = Rules::default();
            for body in player.into_iter().flat_map(|p| &p.battlefield) {
                let r = body.card.damage_rules;
                active.no_gain |= r.no_gain;
                active.freeze_controller_life |= r.freeze_controller_life;
                active.unpreventable |= r.unpreventable;
                active.wither |= r.wither;
                active.strip_infect |= r.strip_infect;
                active.prefer_persist |= r.prefer_persist;
            }
            active
        });
        let restricted =
            self.players
                .iter()
                .flat_map(|p| &p.command_zone)
                .fold(0u8, |mask, card| match card.player_effect {
                    Some(crate::game::player_effect::PlayerEffect::CannotGainLife { players }) => {
                        mask | players
                    }
                    _ => mask,
                });
        for &seat in self.seats() {
            let team_freeze = self.shared_partner(seat).is_some_and(|partner| {
                rules[partner as usize].freeze_controller_life
                    || self.player(partner).life_frozen_until_next_turn
            });
            let strip_infect = self
                .opponents(seat)
                .any(|other| rules[other as usize].strip_infect);
            let p = self.player_mut(seat);
            p.life_frozen_by_permanent = rules[seat as usize].freeze_controller_life || team_freeze;
            p.cannot_gain_life = restricted & (1 << seat as u8) != 0
                || temporary.no_life_gain
                || rules.iter().any(|r| r.no_gain);
            p.damage_unpreventable =
                temporary.no_prevention || rules.iter().any(|r| r.unpreventable);
            p.damage_withers = rules.iter().any(|r| r.wither);
            for b in &mut p.battlefield {
                b.infect_removed = strip_infect && b.power_toughness().is_some();
                b.persist_sacrifice_preferred =
                    rules[seat as usize].prefer_persist && b.card.keywords.persist;
            }
        }
    }
}
