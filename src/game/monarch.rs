//! The monarch designation and self-crowning activated abilities.
use super::depths::PermanentRef;
use super::{Destination, Game, Outcome, PaymentPlan, Restrictions, Seat, StackItem};
use crate::mana::ManaCost;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct CrownCost {
    pub mana: ManaCost,
    pub exile_self: bool,
}

impl Game<'_> {
    pub fn monarch(&self) -> Option<Seat> {
        self.seats().iter().copied().find(|&s| {
            self.player(s)
                .has_effect(super::player_effect::PlayerEffect::Monarch)
        })
    }

    pub fn become_monarch(&mut self, player: Seat) {
        use super::player_effect::PlayerEffect;
        for &seat in self.seats().iter().filter(|&&seat| seat != player) {
            self.remove_monarch_effect(seat);
        }
        self.set_player_effect(player, PlayerEffect::Monarch, true, "???");
    }

    pub fn remove_monarch_effect(&mut self, player: Seat) {
        self.set_player_effect(
            player,
            super::player_effect::PlayerEffect::Monarch,
            false,
            "???",
        );
    }

    fn crown_payment(&self, source: PermanentRef) -> Option<(CrownCost, PaymentPlan)> {
        let player = self.player(source.controller);
        let (index, host) = player
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source.id && self.nonmana_activation_allowed(&b.card))?;
        if self.outcome != Outcome::InProgress || !host.can_pay_tap_cost() {
            return None;
        }
        self.ability_definitions(source)
            .filter_map(|c| c.crown_cost)
            .find_map(|cost| {
                player
                    .pay_source_ability(source.id, cost.mana, 0, Restrictions::exclude(&[index]))
                    .map(|plan| (cost, plan))
            })
    }

    pub(crate) fn next_crown(&self, player: Seat) -> Option<PermanentRef> {
        if self.monarch() == Some(player) {
            return None;
        }
        self.player(player)
            .battlefield
            .iter()
            .filter(|b| b.card.crown_cost.is_some())
            .map(|b| PermanentRef {
                controller: player,
                id: b.id,
            })
            .find(|&source| self.crown_payment(source).is_some())
    }

    pub fn activate_crown(&mut self, source: PermanentRef) -> Result<(), &'static str> {
        let (cost, plan) = self
            .crown_payment(source)
            .ok_or("cannot pay for monarch ability")?;
        let seat = source.controller;
        self.spend_mana_sources(seat, plan);
        let board = &mut self.players[seat as usize].battlefield;
        let index = board
            .iter()
            .position(|b| b.id == source.id)
            .expect("reserved source");
        let mut host = board.remove(index);
        host.set_tapped(true, &mut self.events);
        self.stack.activate(seat, StackItem::BecomeMonarch(seat));
        self.leave_battlefield(
            seat,
            host,
            if cost.exile_self {
                Destination::Exile
            } else {
                Destination::Graveyard
            },
        );
        self.check_losses();
        Ok(())
    }
}
