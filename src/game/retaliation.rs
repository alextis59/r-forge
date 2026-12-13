//! Targeted destruction of a creature that dealt damage to the activating player this turn.
use super::{Game, Outcome, PaymentPlan, Seat, StackItem, depths::PermanentRef};

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    pub source: PermanentRef,
    pub target: PermanentRef,
    pub colors: u8,
}

impl super::InPlay<'_> {
    pub(super) fn targetable_damage_dealer(
        &self,
        caster: Seat,
        controller: Seat,
        colors: u8,
    ) -> bool {
        self.dealt_damage_to[caster as usize] && self.targetable_from(caster, controller, colors)
    }
}

impl Pending {
    pub(super) fn legal(self, game: &Game) -> bool {
        let seat = self.source.controller;
        let colors = game
            .permanent_by_ref(self.source)
            .map_or(self.colors, |b| b.card.colors);
        game.permanent_by_ref(self.target)
            .is_some_and(|b| b.targetable_damage_dealer(seat, self.target.controller, colors))
    }
}

impl Game<'_> {
    fn retaliation_payment(&self, source: PermanentRef) -> Option<(usize, PaymentPlan)> {
        let p = self.player(source.controller);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == source.id && self.nonmana_activation_allowed(&b.card))?;
        let mana = *p.battlefield[i].card.retaliation_cost.as_deref()?;
        p.pay_tap_ability(i, mana).map(|p| (i, p))
    }

    pub fn activate_retaliation(
        &mut self,
        source: PermanentRef,
        target: PermanentRef,
    ) -> Result<(), &'static str> {
        let body = self
            .permanent_by_ref(source)
            .ok_or("missing destruction source")?;
        let ability = Pending {
            source,
            target,
            colors: body.card.colors,
        };
        if self.outcome != Outcome::InProgress || !ability.legal(self) {
            return Err("target must be a creature that dealt damage to you this turn");
        }
        let (i, payment) = self
            .retaliation_payment(source)
            .ok_or("cannot pay destruction cost")?;
        self.players[source.controller as usize].battlefield[i].set_tapped(true, &mut self.events);
        self.stack
            .activate(source.controller, StackItem::Retaliation(ability));
        self.spend_mana_sources(source.controller, payment);
        self.stack_pending_triggers();
        Ok(())
    }

    pub(crate) fn retaliation_plays(&self, seat: Seat) -> Vec<(PermanentRef, PermanentRef)> {
        let mut plays = Vec::new();
        for host in &self.player(seat).battlefield {
            if host.card.retaliation_cost.is_none() || !host.can_pay_tap_cost() {
                continue;
            }
            let source = PermanentRef {
                controller: seat,
                id: host.id,
            };
            let targets = [seat.opponent(), seat].into_iter().flat_map(|controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter_map(move |b| {
                        let target = PermanentRef {
                            controller,
                            id: b.id,
                        };
                        b.targetable_damage_dealer(seat, controller, host.card.colors)
                            .then_some((source, target))
                    })
            });
            let mut targets = targets.peekable();
            if targets.peek().is_some()
                && self
                    .retaliation_payment(source)
                    .is_some_and(|(_, p)| self.approves_ability_payment(seat, &host.card, &p))
            {
                plays.extend(targets);
            }
        }
        plays
    }

    pub(crate) fn retaliation_sweep_value(&self, seat: Seat) -> i64 {
        let losses = |controller| {
            self.player(controller)
                .battlefield
                .iter()
                .filter(|b| {
                    b.dealt_damage_to[seat as usize]
                        && !b.has_indestructible()
                        && b.regeneration_shields() == 0
                })
                .filter_map(crate::state_evaluator::creature)
                .sum::<i64>()
        };
        losses(seat.opponent()) - losses(seat)
    }

    pub(crate) fn preferred_retaliation(&self, seat: Seat) -> Option<crate::duel::PriorityPlay> {
        use crate::duel::PriorityPlay;
        if let Some((source, target)) = self.preferred_retaliation_ability(seat) {
            return Some(PriorityPlay::Retaliation(source, target));
        }
        self.instant_responses(seat).find_map(|(from, card)| {
            let target = if card.spell.contains(&super::Effect::ExileDamageDealer) {
                let b = self
                    .player(seat.opponent())
                    .battlefield
                    .iter()
                    .filter(|b| b.targetable_damage_dealer(seat, seat.opponent(), card.colors))
                    .max_by_key(|b| crate::state_evaluator::creature(b))?;
                PermanentRef {
                    controller: seat.opponent(),
                    id: b.id,
                }
                .target()
            } else if card.spell.contains(&super::Effect::DestroyDamageDealers)
                && self.retaliation_sweep_value(seat) > 0
            {
                super::Target::None
            } else {
                return None;
            };
            self.payment_for_cast(seat, from, target, super::CastCosts::default())
                .ok()?;
            Some(PriorityPlay::Cast(from, target))
        })
    }

    fn preferred_retaliation_ability(&self, seat: Seat) -> Option<(PermanentRef, PermanentRef)> {
        self.retaliation_plays(seat)
            .into_iter()
            .filter(|(_, t)| t.controller != seat)
            .filter_map(|play| {
                let b = self.permanent_by_ref(play.1)?;
                (!b.has_indestructible() && b.regeneration_shields() == 0)
                    .then_some((crate::state_evaluator::creature(b)?, play))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, play)| play)
    }
}
