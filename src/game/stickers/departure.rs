use crate::{
    game::{
        Destination, Game, InPlay, PlayerResult, Seat, StackItem, death_recovery,
        targeted_permanents,
    },
    sticker::{Departure, DepartureEffect},
};
use std::sync::Arc;

impl<'a> InPlay<'a> {
    pub(in crate::game) fn sticker_departure(
        &self,
        controller: Seat,
        rule: Departure<'a>,
    ) -> StackItem<'a> {
        let targeted = |pending: targeted_permanents::Pending<'a>| {
            StackItem::TargetedPermanents(pending.with_optional_choice(rule.optional))
        };
        match rule.effect {
            DepartureEffect::Draw(n) => StackItem::Draw(controller, n),
            DepartureEffect::Tickets(n) => StackItem::GainTickets(controller, n),
            DepartureEffect::Drain { loss, gain } => StackItem::LifeDrain(controller, loss, gain),
            DepartureEffect::Tokens(effect) => {
                StackItem::Tokens(controller, self.card.edition, effect, 0)
            }
            DepartureEffect::Destroy(filter) => targeted(
                targeted_permanents::Pending::destruction(controller, self, filter, true),
            ),
            DepartureEffect::BounceCreature => targeted(
                targeted_permanents::Pending::return_creature(controller, self),
            ),
            DepartureEffect::CountersForPower => {
                let count = self.power_toughness().map_or(0, |(power, _)| power);
                targeted(targeted_permanents::Pending::counters(
                    controller, self, count,
                ))
            }
            DepartureEffect::Recover(filter) => {
                StackItem::TriggeredRecovery(death_recovery::Pending {
                    controller,
                    source: None,
                    cause_mana_value: None,
                    rule: Arc::new(death_recovery::Rule {
                        filters: Arc::from([filter]),
                        to: death_recovery::MoveTo::Zone(Destination::Hand),
                        optional: rule.optional,
                        optional_target: false,
                    }),
                    target: None,
                })
            }
            DepartureEffect::Discard(count) => StackItem::TriggeredDiscard {
                target: None,
                count,
            },
        }
    }
}

impl Game<'_> {
    pub(in crate::game) fn legal_discard_target(&self, seat: Seat) -> bool {
        self.seats().contains(&seat)
            && self.player_result(seat) == Some(PlayerResult::Playing)
            && !self.player(seat).protected_until_next_turn
    }

    pub(in crate::game) fn announce_discard_target(&self, controller: Seat) -> Option<Seat> {
        self.seats()
            .iter()
            .copied()
            .filter(|&seat| self.legal_discard_target(seat))
            .max_by_key(|&seat| (!self.allied(controller, seat), self.player(seat).hand.len()))
    }

    pub fn triggered_discard_target(&self) -> Option<Seat> {
        let StackItem::TriggeredDiscard { target, .. } = self.stack.announced()? else {
            return None;
        };
        *target
    }

    pub fn choose_triggered_discard_target(&mut self, chosen: Seat) -> Result<(), &'static str> {
        if !matches!(
            self.stack.announced(),
            Some(StackItem::TriggeredDiscard { .. })
        ) {
            return Err("expected triggered discard");
        }
        if !self.legal_discard_target(chosen) {
            return Err("illegal discard target");
        }
        self.stack.revise_targets(|item| {
            let StackItem::TriggeredDiscard { target, .. } = item else {
                unreachable!()
            };
            *target = Some(chosen);
        });
        Ok(())
    }

    pub(in crate::game) fn resolve_triggered_discard(
        &mut self,
        target: Option<Seat>,
        count: u16,
    ) -> Result<(), &'static str> {
        if let Some(seat) = target.filter(|&seat| self.legal_discard_target(seat)) {
            self.draw_then_discard(seat, 0, count, true, |game, n| {
                game.choose_discards(seat, n)
            })?;
        }
        Ok(())
    }
}
