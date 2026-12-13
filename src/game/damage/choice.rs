use super::{Counters, DamageSource, Game, Recipient, Seat, Target};
use crate::game::{InPlay, PlayerResult, depths::PermanentRef};

impl Game<'_> {
    /// Choose an entity from a damage ability's legal choices, which can include
    /// players or permanents that the ability is allowed to affect without targeting.
    pub fn choose_damage_entity(
        &self,
        chooser: Seat,
        origin: PermanentRef,
        amount: u16,
        preventable: bool,
        choices: &[Target],
        optional: bool,
    ) -> Option<Target> {
        self.player_result(chooser)?;
        self.player_result(origin.controller)?;
        let body = self.permanent_by_ref(origin)?;
        self.choose_damage_with_source(
            chooser,
            DamageSource::permanent(origin.controller, body),
            amount,
            preventable,
            choices,
            optional,
        )
    }

    pub(in crate::game) fn choose_damage_with_source(
        &self,
        chooser: Seat,
        source: DamageSource,
        amount: u16,
        preventable: bool,
        choices: &[Target],
        optional: bool,
    ) -> Option<Target> {
        let mut defeated = None;
        let mut opposing = None;
        let mut teammate = None;
        let mut own = None;
        for &target in choices {
            let Target::Creature { controller, id } = target else {
                continue;
            };
            if self.player_result(controller) != Some(PlayerResult::Playing) {
                continue;
            }
            let Some(body) = self.permanent_by_ref(PermanentRef { controller, id }) else {
                continue;
            };
            let Some(value) = crate::state_evaluator::creature(body) else {
                continue;
            };
            if !self.allied(chooser, controller) {
                if opposing.is_none_or(|(best, _)| value > best) {
                    opposing = Some((value, target));
                }
                if defeated.is_none_or(|(best, _)| value > best)
                    && !body.card.marked_for_sacrifice
                    && self.damage_choice_can_kill(controller, body, source, amount, preventable)
                {
                    defeated = Some((value, target));
                }
            } else {
                let worst = if controller == chooser {
                    &mut own
                } else {
                    &mut teammate
                };
                if worst.is_none_or(|(best, _)| value < best) {
                    *worst = Some((value, target));
                }
            }
        }
        if let Some((_, target)) = defeated {
            return Some(target);
        }
        let offered_opponents = || {
            self.opponents(chooser)
                .filter(|&player| choices.contains(&Target::Player(player)))
        };
        let first = offered_opponents().next().map(Target::Player);
        let go_face = offered_opponents()
            .min_by_key(|&seat| self.player(seat).life)
            .is_some_and(|seat| {
                let p = self.player(seat);
                let target = Target::Player(seat);
                !source.infect
                    && !p.life_total_frozen()
                    && self
                        .damage_packet(target, amount, preventable, source)
                        .hits()
                        .find(|&(victim, _)| victim == target)
                        .is_some_and(|(_, damage)| {
                            i64::from(p.life)
                                .saturating_sub(self.life_loss_from_damage(seat, u32::from(damage)))
                                < 5
                        })
            });
        if go_face {
            return first;
        }
        if let Some((_, target)) = opposing {
            return Some(target);
        }
        if first.is_some() || optional {
            return first;
        }
        teammate.or(own).map(|(_, target)| target).or_else(|| {
            let target = Target::Player(chooser);
            choices.contains(&target).then_some(target)
        })
    }

    pub(in crate::game) fn damage_choice_can_kill(
        &self,
        seat: Seat,
        body: &InPlay,
        source: DamageSource,
        amount: u16,
        preventable: bool,
    ) -> bool {
        let Some((_, toughness)) = body.power_toughness() else {
            return false;
        };
        let target = Target::Creature {
            controller: seat,
            id: body.id,
        };
        let dealt = self
            .damage_packet(target, amount, preventable, source)
            .hits()
            .find(|&(victim, _)| victim == target)
            .map_or(0, |(_, damage)| damage);
        if dealt == 0 {
            return false;
        }
        let (marked, toughness) =
            if source.infect || source.wither || self.player(source.controller).damage_withers {
                let placed = self.replace_counters(
                    seat,
                    Recipient::Card(&body.card, Some(body.id)),
                    Counters {
                        minus: dealt,
                        ..Default::default()
                    },
                    true,
                );
                (body.damage, toughness.saturating_sub(placed.minus))
            } else {
                (body.damage.saturating_add(u32::from(dealt)), toughness)
            };
        if toughness == 0 {
            return true;
        }
        if (marked < u32::from(toughness) && !source.deathtouch)
            || body.has_indestructible()
            || body.regeneration_shields() > 0
        {
            return false;
        }
        !body.card.regeneration.is_some_and(|cost| {
            body.plus_one_counters >= cost.counters
                && toughness > cost.counters
                && self.nonmana_activation_allowed(&body.card)
                && self
                    .player(seat)
                    .pay_source_ability(body.id, cost.mana, 0, Default::default())
                    .is_some()
        })
    }
}
