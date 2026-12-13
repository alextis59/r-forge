//! The One Ring's triggered and activated abilities.
use super::{
    Game, Outcome, Seat, StackItem,
    counters::{Counters, Recipient},
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Abilities {
    pub cast_protection: bool,
    pub burden_upkeep: bool,
    pub burden_draw: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Burden {
    pub source: PermanentRef,
    pub last_count: u16,
    pub draw: bool,
}

impl Game<'_> {
    pub fn activate_burden_draw(&mut self, source: PermanentRef) -> Result<(), &'static str> {
        self.check_battlefield_activation(source.controller, source.id)?;
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let player = self.player(source.controller);
        let index = player
            .battlefield
            .iter()
            .position(|b| b.id == source.id && b.card.ring.burden_draw && b.can_pay_tap_cost())
            .ok_or("unavailable burden draw ability")?;
        let payment = player
            .pay_tap_activation_surcharge(index, 0)
            .ok_or("cannot pay burden draw surcharge")?;
        self.spend_mana_sources(source.controller, payment);
        let body = self.players[source.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .expect("reserved burden source");
        body.set_tapped(true, &mut self.events);
        let effect = Burden {
            source,
            last_count: body.burden_counters,
            draw: true,
        };
        self.stack
            .activate(source.controller, StackItem::Burden(effect));
        self.check_losses();
        Ok(())
    }

    pub(super) fn resolve_burden(&mut self, ability: Burden) {
        let seat = ability.source.controller;
        let count = if let Some((index, b)) = self
            .player(seat)
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == ability.source.id)
        {
            if ability.draw {
                let added = self
                    .replace_counters(
                        seat,
                        Recipient::Card(&b.card, Some(b.id)),
                        Counters {
                            burden: 1,
                            ..Counters::default()
                        },
                        true,
                    )
                    .burden;
                let b = &mut self.player_mut(seat).battlefield[index];
                b.burden_counters = b.burden_counters.saturating_add(added);
                b.burden_counters
            } else {
                b.burden_counters
            }
        } else {
            ability.last_count
        };
        if ability.draw {
            self.draw_cards(seat, count);
        } else {
            self.change_life(seat, -i32::from(count));
        }
    }

    pub(crate) fn next_burden_draw(&self, seat: Seat) -> Option<PermanentRef> {
        let p = self.player(seat);
        p.battlefield
            .iter()
            .enumerate()
            .find(|(index, b)| {
                self.nonmana_activation_allowed(&b.card)
                    && b.card.ring.burden_draw
                    && b.can_pay_tap_cost()
                    && p.can_afford_burden(b.burden_counters)
                    && p.pay_tap_activation_surcharge(*index, 0).is_some()
            })
            .map(|(_, b)| PermanentRef {
                controller: seat,
                id: b.id,
            })
    }
}
impl super::Player<'_> {
    pub(super) fn can_afford_burden(&self, count: u16) -> bool {
        self.library.len() > 3 + usize::from(count) && self.life > 2 * (i32::from(count) + 3)
    }
}
