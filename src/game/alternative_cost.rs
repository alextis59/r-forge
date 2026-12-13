//! Printed alternative costs use the spell's existing zone permission and timing.
use super::{
    Card, CastCosts, CastFrom, Destination, Game, ManaCost, Player, Seat, SpellMana, Target,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Objects<'a> {
    #[default]
    None,
    ExileColor(u8),
    Land {
        kind: &'a str,
        destination: Destination,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Condition {
    #[default]
    Always,
    OpposingTurn,
    ControlsCommander,
    LandTypes {
        own: super::BasicLandType,
        opposing: Option<super::BasicLandType>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlternativeCost<'a> {
    pub condition: Condition,
    pub controller_only: bool,
    pub mana: ManaCost,
    pub life: u16,
    pub count: usize,
    pub objects: Objects<'a>,
}

impl Default for AlternativeCost<'_> {
    fn default() -> Self {
        Self {
            condition: Condition::Always,
            controller_only: false,
            mana: ManaCost::ZERO,
            life: 0,
            count: 0,
            objects: Objects::None,
        }
    }
}

impl Objects<'_> {
    fn permits_land(self, card: &Card) -> bool {
        matches!(self, Self::Land {kind, ..} if card.is_land()
            && card.has_type(if kind == "Land.Basic" { "Basic" } else { kind }))
    }
}

impl AlternativeCost<'_> {
    pub(super) fn available(self, game: &Game, seat: Seat, source: CastFrom) -> bool {
        let controller = source.zone_owner(seat);
        if self.controller_only && controller != seat {
            return false;
        }
        let controls = |s, kind: super::BasicLandType| {
            game.player(s)
                .battlefield
                .iter()
                .any(|b| b.card.is_land() && b.card.has_type(kind.name()))
        };
        match self.condition {
            Condition::Always => true,
            Condition::OpposingTurn => controller != game.active,
            Condition::ControlsCommander => game
                .player(controller)
                .battlefield
                .iter()
                .any(|b| b.card.commander.is_some()),
            Condition::LandTypes { own, opposing } => {
                controls(controller, own)
                    && opposing.is_none_or(|land| controls(controller.opponent(), land))
            }
        }
    }

    // Hand objects are game card IDs. Battlefield objects are permanent IDs.
    fn eligible(self, p: &Player, spell: &Card, ai: bool, targeted_land: Option<u64>) -> Vec<u64> {
        match self.objects {
            Objects::None => vec![],
            Objects::ExileColor(mask) => {
                let mut cards: Vec<_> = p
                    .hand
                    .iter()
                    .filter(|c| {
                        c.game_id.is_some()
                            && c.game_id != spell.game_id
                            && c.colors & mask != 0
                            && (!ai || !p.deck_plan.protects_from_discard(c))
                    })
                    .collect();
                cards.sort_by_key(|c| match c.permanent {
                    super::Permanent::Creature { power, .. } => power,
                    _ => 0,
                });
                cards
                    .into_iter()
                    .filter_map(|c| c.game_id.map(|id| id.get()))
                    .collect()
            }
            Objects::Land { destination, .. } => {
                let mut lands: Vec<_> = p
                    .battlefield
                    .iter()
                    .filter(|b| {
                        self.objects.permits_land(&b.card) && !(ai && targeted_land == Some(b.id))
                    })
                    .collect();
                if destination == Destination::Hand {
                    lands.sort_by_key(|b| b.signed_power_toughness().map_or(0, |(power, _)| power));
                } else {
                    lands.sort_by_key(|b| {
                        (!b.tapped, crate::state_evaluator::land_value(p, &b.card))
                    });
                }
                lands.into_iter().map(|b| b.id).collect()
            }
        }
    }

    pub(super) fn choose<T>(
        self,
        p: &Player,
        spell: &Card,
        ai: bool,
        targeted_land: Option<u64>,
        mut try_payment: impl FnMut(&[u64]) -> Option<T>,
    ) -> Option<T> {
        fn combinations<T>(
            pool: &[u64],
            needed: usize,
            selected: &mut Vec<u64>,
            visit: &mut impl FnMut(&[u64]) -> Option<T>,
        ) -> Option<T> {
            if needed == 0 {
                return visit(selected);
            }
            let last = pool.len().checked_sub(needed)?;
            for i in 0..=last {
                selected.push(pool[i]);
                let chosen = combinations(&pool[i + 1..], needed - 1, selected, visit);
                selected.pop();
                if chosen.is_some() {
                    return chosen;
                }
            }
            None
        }
        if !p.can_pay_life(i32::from(self.life)) {
            return None;
        }
        combinations(
            &self.eligible(p, spell, ai, targeted_land),
            self.count,
            &mut Vec::new(),
            &mut try_payment,
        )
    }

    pub(super) fn validate(
        self,
        p: &Player,
        spell: &Card,
        ids: &[u64],
    ) -> Result<Vec<usize>, &'static str> {
        if !p.can_pay_life(i32::from(self.life)) || ids.len() != self.count {
            return Err("cannot pay alternative cost");
        }
        ids.iter()
            .enumerate()
            .map(|(i, &id)| {
                if ids[..i].contains(&id) {
                    return Err("duplicate alternative payment");
                }
                match self.objects {
                    Objects::ExileColor(mask) => p.hand.iter().position(|c| {
                        c.game_id.is_some_and(|x| x.get() == id)
                            && c.game_id != spell.game_id
                            && c.colors & mask != 0
                    }),
                    Objects::Land { .. } => p
                        .battlefield
                        .iter()
                        .position(|b| b.id == id && self.objects.permits_land(&b.card)),
                    Objects::None => None,
                }
                .ok_or("ineligible alternative payment")
            })
            .collect()
    }
}

impl Game<'_> {
    pub(crate) fn payable_alternatives(
        &self,
        caster: Seat,
        source: CastFrom,
        card: &Card,
        target: Target,
    ) -> Vec<usize> {
        (0..card.alternative_costs.len())
            .filter(|&cost| {
                self.payment_for_cast(
                    caster,
                    source,
                    target,
                    CastCosts {
                        ai: true,
                        mana: SpellMana::Alternative(cost),
                        ..Default::default()
                    },
                )
                .is_ok()
            })
            .collect()
    }

    pub(crate) fn alternative_plays(&self, caster: Seat) -> Vec<crate::duel::PriorityPlay> {
        use crate::duel::PriorityPlay;
        let mut plays = Vec::new();
        let reactive = self.stack_size() != 0;
        let opposing_end_step = !reactive && self.end_step_before_untap(caster);
        for source in self.alternative_cast_sources(caster) {
            let Some(card) = source
                .card_in(self, caster)
                .filter(|c| !c.alternative_costs.is_empty() || !c.additional_costs.is_empty())
            else {
                continue;
            };
            let Some(default) = self.exile_target(caster, card) else {
                continue;
            };
            let destruction = card
                .target_clauses
                .as_ref()
                .is_some_and(|spec| spec.has_destruction_clause());
            if opposing_end_step && !destruction {
                continue;
            }
            if reactive
                && !destruction
                && (!matches!(default, Target::Spell(_) | Target::Ability(_))
                    || !self
                        .stack_targets()
                        .any(|(s, t)| s != caster && t == default)
                    || !self.target_can_be_countered(default))
            {
                continue;
            }
            let mut targets = vec![default];
            if !reactive && matches!(default, Target::Player(_) | Target::Creature { .. }) {
                for (s, p) in [
                    (caster.opponent(), self.player(caster.opponent())),
                    (caster, self.player(caster)),
                ] {
                    for target in
                        std::iter::once(Target::Player(s)).chain(p.battlefield.iter().map(|b| {
                            Target::Creature {
                                controller: s,
                                id: b.id,
                            }
                        }))
                    {
                        if target != default && self.valid_target(caster, card, target) {
                            targets.push(target);
                        }
                    }
                }
            }
            for target in targets {
                plays.extend(self.additional_cost_plays(caster, source, target, card));
                let alternatives = self.payable_alternatives(caster, source, card, target);
                if alternatives.is_empty() && !reactive && !destruction {
                    continue;
                }
                if card.additional_costs.is_empty()
                    && self.payment_from_x(caster, source, target, 0, true).is_ok()
                {
                    plays.push(PriorityPlay::Cast(source, target));
                }
                plays.extend(
                    alternatives
                        .into_iter()
                        .map(|cost| PriorityPlay::CastAlternative {
                            source,
                            target,
                            cost,
                        }),
                );
            }
        }
        plays
    }

    pub(crate) fn cast_alternative_for_ai(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        cost: usize,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            target,
            CastCosts {
                ai: true,
                mana: SpellMana::Alternative(cost),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    /// Choose the exact cards to pay a printed alternative cost. Invalid choices do not move cards.
    pub fn cast_paying_alternative(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        cost: usize,
        ids: &[u64],
    ) -> Result<(), &'static str> {
        self.commit_cast(
            caster,
            source,
            target,
            CastCosts {
                x,
                mana: SpellMana::Alternative(cost),
                alternative_objects: Some(ids),
                ..Default::default()
            },
            |_, _| {},
        )
    }
}
