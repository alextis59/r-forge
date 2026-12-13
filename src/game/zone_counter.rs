//! Reinforce and scavenge pay by moving their own card and then target a creature.
use super::{
    Game, ManaCost, Outcome, PaymentPlan, Phase, Restrictions, Seat, StackItem,
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reinforce {
    pub cost: ManaCost,
    pub counters: Option<u16>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Reinforce(usize),
    Scavenge(u64),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    caster: Seat,
    pub(super) target: PermanentRef,
    counters: u16,
    colors: u8,
}

impl Game<'_> {
    fn counter_payment(
        &self,
        seat: Seat,
        source: Source,
        target: PermanentRef,
        x: u16,
    ) -> Option<(Pending, PaymentPlan)> {
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let p = self.player(seat);
        let (host, cost, amount, protected) = match source {
            Source::Reinforce(i) => {
                let host = p.hand.get(i)?;
                let rule = host.reinforce.as_deref()?;
                (host, rule.cost, rule.counters.unwrap_or(x), Some(i))
            }
            Source::Scavenge(id) => {
                if seat != self.active || !self.main_with_priority() {
                    return None;
                }
                let host = p.graveyard.iter().find(|c| c.graveyard_id == Some(id))?;
                let (power, _) = self.zone_creature_stats(seat, host)?;
                (host, **host.scavenge.as_ref()?, power, None)
            }
        };
        if cost.x_symbols == 0 && x != 0 {
            return None;
        }
        if !self.nonmana_activation_allowed(host) {
            return None;
        }
        let pending = Pending {
            caster: seat,
            target,
            counters: amount,
            colors: host.colors,
        };
        if !self.valid_counter_recipient(pending) {
            return None;
        }
        let plan = p.pay_ability(
            cost,
            u32::from(x) * u32::from(cost.x_symbols),
            Restrictions {
                protected_hand_card: protected,
                zone_ability: Some(host),
                ..Default::default()
            },
        )?;
        Some((pending, plan))
    }

    fn valid_counter_recipient(&self, ability: Pending) -> bool {
        self.player(ability.target.controller)
            .battlefield
            .iter()
            .find(|b| b.id == ability.target.id)
            .is_some_and(|b| {
                b.targetable_from(ability.caster, ability.target.controller, ability.colors)
            })
    }

    pub fn activate_zone_counters(
        &mut self,
        seat: Seat,
        source: Source,
        target: PermanentRef,
        x: u16,
    ) -> Result<(), &'static str> {
        let (effect, plan) = self
            .counter_payment(seat, source, target, x)
            .ok_or("cannot activate counter ability")?;
        let source = match source {
            Source::Reinforce(i) => Source::Reinforce(i - plan.exiles_before(i)),
            other => other,
        };
        self.stack.activate(seat, StackItem::ZoneCounters(effect));
        self.spend_mana_sources(seat, plan);
        match source {
            Source::Reinforce(index) => {
                let card = self.player_mut(seat).hand.remove(index);
                self.discard_one(seat, card);
            }
            Source::Scavenge(id) => {
                let p = self.player_mut(seat);
                let i = p
                    .graveyard
                    .iter()
                    .position(|c| c.graveyard_id == Some(id))
                    .expect("paid scavenge source");
                self.exile_from_graveyard(seat, i)?;
            }
        }
        self.stack_pending_triggers();
        self.check_losses();
        Ok(())
    }

    pub(super) fn resolve_zone_counters(&mut self, effect: Pending) {
        if self.valid_counter_recipient(effect) {
            self.put_plus_counters(
                effect.caster,
                effect.target.controller,
                effect.target.id,
                effect.counters,
            );
        }
    }

    pub fn discovers_zone_counters(&self, seat: Seat, source: Source) -> bool {
        match source {
            Source::Reinforce(i) => {
                self.phase == Phase::Combat
                    && self.combat_step == super::CombatStep::DeclareBlockers
                    && self
                        .player(seat)
                        .hand
                        .get(i)
                        .is_some_and(|c| c.reinforce.is_some())
            }
            Source::Scavenge(id) => {
                seat == self.active
                    && self.main_with_priority()
                    && self
                        .player(seat)
                        .graveyard
                        .iter()
                        .any(|c| c.graveyard_id == Some(id) && c.scavenge.is_some())
            }
        }
    }

    pub(crate) fn scavenge_plays(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (u64, PermanentRef)> + '_ {
        let p = self.player(seat);
        p.graveyard.iter().filter_map(move |c| {
            let id = c.graveyard_id?;
            c.scavenge.as_ref()?;
            p.battlefield
                .iter()
                .filter_map(|b| {
                    let target = PermanentRef {
                        controller: seat,
                        id: b.id,
                    };
                    let (pending, plan) =
                        self.counter_payment(seat, Source::Scavenge(id), target, 0)?;
                    (pending.counters > 0 && self.approves_ability_payment(seat, c, &plan))
                        .then_some((b, target))
                })
                .max_by_key(|(b, _)| crate::state_evaluator::sacrifice_value(b))
                .map(|(_, target)| (id, target))
        })
    }

    pub(super) fn reinforce_size(
        &self,
        seat: Seat,
        index: usize,
        target: PermanentRef,
    ) -> Option<(u16, u16)> {
        let p = self.player(seat);
        let rule = p.hand.get(index)?.reinforce.as_deref()?;
        let source = Source::Reinforce(index);
        let x = if rule.cost.x_symbols > 0 {
            p.max_payable_x(|x| self.counter_payment(seat, source, target, x).is_some())
        } else {
            0
        };
        let (effect, _) = self.counter_payment(seat, source, target, x)?;
        (effect.counters > 0).then_some((x, effect.counters))
    }
}
