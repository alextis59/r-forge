//! Delve pays generic portions of an adjusted spell cost with graveyard cards.
use super::{
    Card, CastCosts, CastFrom, Destination, Game, ManaCost, Player, Restrictions, Seat, Target,
};
use std::sync::Arc;

/// A card's visit to exile when it was used to pay for a spell.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Exiled {
    pub owner: Seat,
    pub exile_id: u64,
}

impl Player<'_> {
    pub(super) fn apply_delve(
        &self,
        spell: &Card,
        mut cost: ManaCost,
        extra: u32,
        limits: Restrictions,
    ) -> Option<(ManaCost, u32, Vec<u64>)> {
        if !spell.delve {
            return limits
                .delve_exiles
                .is_none()
                .then_some((cost, extra, Vec::new()));
        }
        let generic = extra.saturating_add(u32::from(cost.generic_component())) as usize;
        if generic == 0 {
            return limits
                .delve_exiles
                .is_none_or(<[u64]>::is_empty)
                .then_some((cost, extra, Vec::new()));
        }
        let eligible = |card: &Card| {
            card.graveyard_id.filter(|id| {
                !std::ptr::eq(card, spell)
                    && (spell.game_id.is_none() || card.game_id != spell.game_id)
                    && limits
                        .delve_reserved
                        .iter()
                        .all(|reserved| !reserved.contains(id))
            })
        };
        let cards = if let Some(selected) = limits.delve_exiles {
            if selected.len() > generic
                || selected.iter().enumerate().any(|(i, &id)| {
                    selected[..i].contains(&id)
                        || !self.graveyard.iter().any(|card| eligible(card) == Some(id))
                })
            {
                return None;
            }
            selected.to_vec()
        } else {
            let mut candidates: Vec<_> = self
                .graveyard
                .iter()
                .filter_map(|card| {
                    let id = eligible(card)?;
                    let creature = card.has_type("Creature");
                    let value = if creature {
                        crate::state_evaluator::deploy_value(card)
                    } else {
                        0
                    };
                    Some((creature, value, id))
                })
                .collect();
            // Forge's default AI uses noncreatures in graveyard order before choosing creatures.
            candidates.sort_by_key(|&(creature, value, _)| (creature, value));
            candidates
                .into_iter()
                .take(generic)
                .map(|(_, _, id)| id)
                .collect()
        };
        let paid = cards.len() as u32;
        let from_extra = extra.min(paid);
        cost.reduce_generic((paid - from_extra) as u16);
        Some((cost, extra - from_extra, cards))
    }
}

impl<'a> Game<'a> {
    /// Cast a spell with an explicit delve payment using graveyard visit IDs.
    pub fn cast_with_delve(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        exiles: &[u64],
    ) -> Result<(), &'static str> {
        self.commit_cast(
            caster,
            source,
            target,
            CastCosts {
                delve_exiles: Some(exiles),
                x,
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub(super) fn pay_delve(&mut self, caster: Seat, paid: Vec<u64>) -> Option<Arc<[Exiled]>> {
        if paid.is_empty() {
            return None;
        }
        let mut links = Vec::with_capacity(paid.len());
        for id in paid {
            let yard = &mut self.player_mut(caster).graveyard;
            let index = yard
                .iter()
                .position(|card| card.graveyard_id == Some(id))
                .expect("validated delve payment");
            let card = yard.remove(index);
            let owner = card
                .commander
                .map_or(card.owner.unwrap_or(caster), |id| id.owner);
            let exile_id = self.player(owner).next_exile;
            self.move_card(caster, card, Destination::Exile);
            if self.player(owner).next_exile != exile_id {
                links.push(Exiled { owner, exile_id });
            }
        }
        (!links.is_empty()).then(|| Arc::from(links))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        catalog::Catalog,
        duel::parse_card,
        game::{Phase, card_identity::PlayerZone},
    };

    #[test]
    fn murktide_counts_live_exile_visits_and_spell_copies_do_not_share_them() {
        let db = Catalog::installed().unwrap();
        let card = |name| parse_card(db.get(name).unwrap()).unwrap();
        let mut game = Game::new([Player::default(), Player::default()]);
        let seat = Seat::One;
        game.phase = Phase::Main1;
        for _ in 0..2 {
            game.add_card_to_zone(seat, PlayerZone::Battlefield, card("Island"));
        }
        for name in ["Shock", "Ponder", "Grizzly Bears", "Opt", "Island"] {
            game.add_card_to_zone(seat, PlayerZone::Graveyard, card(name));
        }
        game.add_card_to_zone(seat, PlayerZone::Hand, card("Murktide Regent"));
        game.cast_with_priority(seat, CastFrom::Hand(0), Target::None, 0)
            .unwrap();
        let original = game.spell(game.top_spell_id().unwrap()).unwrap().clone();
        game.push_spell_copy(seat, &original, Target::None);
        game.resolve_top().unwrap();
        let token = game.player(seat).battlefield.last().unwrap();
        assert!(token.card.is_token);
        assert_eq!(token.plus_one_counters, 0);

        let index = game
            .player(seat)
            .exile
            .iter()
            .position(|c| c.name == "Opt")
            .unwrap();
        let exiled = game.player_mut(seat).exile.remove(index);
        let old_visit = exiled.exile_id;
        game.move_card(seat, exiled, Destination::Graveyard);
        game.exile_from_graveyard(seat, 0).unwrap();
        assert_ne!(game.player(seat).exile.last().unwrap().exile_id, old_visit);
        assert_eq!(game.stack_size(), 2);
        game.resolve_top().unwrap();
        assert_eq!(
            game.player(seat)
                .battlefield
                .last()
                .unwrap()
                .plus_one_counters,
            1
        );
        game.resolve_top().unwrap();
        assert_eq!(
            game.player(seat)
                .battlefield
                .last()
                .unwrap()
                .plus_one_counters,
            2
        );
    }
}
