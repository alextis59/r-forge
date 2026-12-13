//! Beholding and exiling a card as a spell cost links that exile visit to the spell.
use super::{Card, CastCosts, CastFrom, Destination, Game, Seat, Target, card_identity::CardId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Exiled {
    pub owner: Seat,
    pub visit: u64,
}

#[derive(Clone, Copy)]
pub(super) enum Payment {
    Hand(usize),
    Permanent(usize),
}

impl Game<'_> {
    pub fn cast_beholding(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        chosen: CardId,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            caster,
            source,
            target,
            CastCosts {
                behold: Some(chosen),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub(super) fn behold_candidates(&self, caster: Seat, spell: &Card, kind: &str) -> Vec<CardId> {
        let p = self.player(caster);
        let mut available: Vec<_> = p
            .hand
            .iter()
            .chain(p.battlefield.iter().map(|b| &b.card))
            .filter(|c| c.game_id != spell.game_id && c.has_type(kind))
            .collect();
        available.sort_by_key(|c| crate::state_evaluator::deploy_value(c));
        available.into_iter().filter_map(|c| c.game_id).collect()
    }
    pub(super) fn behold_payment(
        &self,
        caster: Seat,
        spell: &Card,
        kind: &str,
        id: CardId,
    ) -> Option<Payment> {
        if Some(id) == spell.game_id {
            return None;
        }
        let p = self.player(caster);
        let matches = |c: &Card| c.game_id == Some(id) && c.has_type(kind);
        p.hand
            .iter()
            .position(matches)
            .map(Payment::Hand)
            .or_else(|| {
                p.battlefield
                    .iter()
                    .position(|b| matches(&b.card))
                    .map(Payment::Permanent)
            })
    }
    pub(super) fn find_beheld(&self, id: CardId) -> Option<Exiled> {
        for owner in [Seat::One, Seat::Two] {
            if let Some(visit) = self
                .player(owner)
                .exile
                .iter()
                .find(|c| c.game_id == Some(id))
                .and_then(|c| c.exile_id)
            {
                return Some(Exiled { owner, visit });
            }
        }
        None
    }
    pub(super) fn return_beheld_card(&mut self, exiled: Exiled) {
        let p = self.player_mut(exiled.owner);
        if let Some(i) = p
            .exile
            .iter()
            .position(|c| c.exile_id == Some(exiled.visit))
        {
            let card = p.exile.remove(i);
            self.move_card(exiled.owner, card, Destination::Hand);
        }
    }
}
