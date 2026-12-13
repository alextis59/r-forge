//! Collecting evidence as a spell cost and searching for cards that share an exiled card's name.
use super::{
    Card, CastCosts, CastFrom, Destination, Effect, Game, Player, ResolutionChoice, Seat,
    StackItem, Target, card_identity::CardId,
};
use std::collections::HashSet;

pub(super) type Pick<'c> = dyn Fn(&[Card]) -> Option<CardId> + 'c;
pub(super) type Copies<'c> = dyn Fn(&Card, &Player) -> Vec<CardId> + 'c;

impl<'a> Game<'a> {
    /// Pay the additional cost with graveyard visit IDs. Omitting the optional cost uses the ordinary cast API.
    pub fn cast_collecting_evidence(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        ids: &[u64],
    ) -> Result<(), &'static str> {
        self.commit_cast(
            caster,
            source,
            target,
            CastCosts {
                evidence: Some(ids),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub(super) fn check_evidence(
        &self,
        caster: Seat,
        source: CastFrom,
        spell: &Card,
        ids: &[u64],
        escape: Option<&[u64]>,
    ) -> Result<(), &'static str> {
        let amount = spell
            .optional_evidence
            .ok_or("spell has no collect evidence cost")?;
        let yard = &self.player(caster).graveyard;
        let mut total = 0u32;
        for (i, id) in ids.iter().enumerate() {
            let card = yard
                .iter()
                .find(|c| c.graveyard_id == Some(*id))
                .ok_or("missing evidence card")?;
            if ids[..i].contains(id)
                || std::ptr::eq(card, spell)
                || card.game_id.is_some() && card.game_id == spell.game_id
                || escape.is_some_and(|paid| paid.contains(id))
            {
                return Err("card already used for this cast");
            }
            total = total.saturating_add(card.printed_mana_value());
        }
        if total < u32::from(amount) {
            return Err("insufficient evidence");
        }
        if let Some((owner, _, count)) = source.escape_payment(spell)
            && yard
                .len()
                .saturating_sub(ids.len() + usize::from(owner == caster))
                < usize::from(count)
        {
            return Err("insufficient cards for escape");
        }
        Ok(())
    }

    pub(super) fn collect_evidence(&mut self, caster: Seat, ids: &[u64]) {
        for &id in ids {
            let yard = &mut self.player_mut(caster).graveyard;
            let position = yard
                .iter()
                .position(|c| c.graveyard_id == Some(id))
                .expect("validated evidence");
            let card = yard.remove(position);
            self.move_card(caster, card, Destination::Exile);
        }
    }

    pub fn preferred_evidence(&self, caster: Seat, source: CastFrom) -> Option<Vec<u64>> {
        let spell = source.card_in(self, caster)?;
        let mut needed = u32::from(spell.optional_evidence?);
        let mut eligible: Vec<_> = self
            .player(caster)
            .graveyard
            .iter()
            .filter(|&c| {
                !std::ptr::eq(c, spell) && (c.game_id.is_none() || c.game_id != spell.game_id)
            })
            .collect();
        eligible.sort_by_key(|card| card.printed_mana_value());
        let mut ids = Vec::new();
        for c in eligible {
            ids.push(c.graveyard_id?);
            needed = needed.saturating_sub(c.printed_mana_value());
            if needed == 0 {
                return self
                    .check_evidence(caster, source, spell, &ids, None)
                    .is_ok()
                    .then_some(ids);
            }
        }
        None
    }

    /// The caster chooses the mandatory graveyard card after the creatures die, then chooses any number of copies.
    pub fn resolve_extracting(
        &mut self,
        pick: impl Fn(&[Card]) -> Option<CardId>,
        copies: impl Fn(&Card, &Player) -> Vec<CardId>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Spell(s)) if s.card.spell.contains(&Effect::ExtractAfterEvidence))
        {
            return Err("expected an extraction spell");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::Evidence(&pick, &copies), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    fn preferred_graveyard_extraction(&mut self, owner: Seat) -> Option<CardId> {
        // ChangeZoneEffect passes the chooser as the player in this hidden-zone search.
        // ChangeZoneAi therefore uses getWorstAI even though the cards belong to the opponent.
        let mut cards: Vec<_> = self.players[owner as usize].graveyard.iter().collect();
        self.rng.shuffle(&mut cards);
        let lands = cards.iter().filter(|c| c.is_land()).count();
        let card = if lands > 6 || lands == cards.len() {
            cards
                .iter()
                .copied()
                .filter(|c| c.is_land())
                .max_by_key(|c| {
                    (
                        i32::from(c.has_type("Basic")) - 4 * i32::from(c.has_type("Creature")),
                        cards
                            .iter()
                            .filter(|other| other.is_named(c.display_name()))
                            .count(),
                    )
                })
        } else if cards
            .iter()
            .any(|c| c.has_type("Artifact") || c.has_type("Enchantment"))
        {
            cards
                .iter()
                .copied()
                .filter(|c| {
                    (c.has_type("Artifact") || c.has_type("Enchantment"))
                        && crate::ability::svar(c.script, "DoNotDiscardIfAble").is_none()
                })
                .min_by_key(|c| c.printed_mana_value())
        } else if cards.iter().any(|c| c.has_type("Creature")) {
            cards
                .iter()
                .copied()
                .filter(|c| c.has_type("Creature"))
                .min_by_key(|c| crate::state_evaluator::deploy_value(c))
        } else {
            cards.iter().copied().min_by_key(|c| c.printed_mana_value())
        };
        card.or_else(|| cards.first().copied())
            .and_then(|c| c.game_id)
    }

    pub(super) fn extract_after_evidence(
        &mut self,
        caster: Seat,
        selection: ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        let owner = caster.opponent();
        if self.player(owner).graveyard.is_empty() {
            return Ok(());
        }
        let chosen = match selection {
            ResolutionChoice::Evidence(pick, _) => pick(&self.player(owner).graveyard),
            _ => self.preferred_graveyard_extraction(owner),
        };
        let idx = chosen
            .and_then(|id| {
                self.player(owner)
                    .graveyard
                    .iter()
                    .position(|c| c.game_id == Some(id))
            })
            .ok_or("choose a card in the opponent's graveyard")?;
        let first = self.player_mut(owner).graveyard.remove(idx);
        self.move_card(owner, first.clone(), Destination::Exile);
        let p = self.player(owner);
        let eligible: HashSet<_> = p
            .graveyard
            .iter()
            .chain(&p.hand)
            .chain(&p.library)
            .filter(|card| {
                card.is_named(first.display_name()) || first.is_named(card.display_name())
            })
            .filter_map(|card| card.game_id)
            .collect();
        let selected = match selection {
            ResolutionChoice::Evidence(_, copies) => {
                let chosen = copies(&first, p);
                let ids: HashSet<_> = chosen.iter().copied().collect();
                if ids.len() != chosen.len() || !ids.is_subset(&eligible) {
                    return Err("invalid extraction choices");
                }
                ids
            }
            _ => eligible,
        };
        let mut draws = 0;
        for zone in [
            super::card_identity::PlayerZone::Graveyard,
            super::card_identity::PlayerZone::Hand,
            super::card_identity::PlayerZone::Library,
        ] {
            let p = self.player_mut(owner);
            use super::card_identity::PlayerZone::*;
            let cards = match zone {
                Graveyard => &mut p.graveyard,
                Hand => &mut p.hand,
                Library => &mut p.library,
                _ => unreachable!(),
            };
            let removed: Vec<_> = cards
                .extract_if(.., |c| c.game_id.is_some_and(|id| selected.contains(&id)))
                .collect();
            if zone == Hand {
                draws = removed.len();
            }
            for c in removed {
                self.move_card(owner, c, Destination::Exile);
            }
        }
        self.shuffle_library(owner);
        for _ in 0..draws {
            self.draw_cards(owner, 1);
        }
        Ok(())
    }
}
