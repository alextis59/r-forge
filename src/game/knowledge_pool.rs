//! A linked exile offer made during resolution of the original spell's cast trigger.
use super::{
    CastFrom, Destination, Game, ResolutionChoice, Seat, StackItem,
    card_identity::CardId,
    cast_restriction::CastZone,
    commander::{ExileCast, ExilePermission},
    control::Visit,
    imprint::Cast,
};

impl Game<'_> {
    pub(super) fn imprint_top_of_libraries(&mut self, source: Visit, count: u16) {
        if count > 0
            && self
                .turn_order()
                .any(|s| !self.player(s).library.is_empty())
        {
            self.priority_barrier("Information revealed");
        }
        for owner in self.turn_order() {
            for _ in 0..count {
                let Some(card) = self.player_mut(owner).library.pop() else {
                    break;
                };
                let exile_id = self.player(owner).next_exile;
                self.move_card(owner, card, Destination::Exile);
                self.remember_imprint(source, owner, exile_id);
            }
        }
    }

    /// Resolve the hand-cast trigger and choose a different linked card to cast, if any.
    pub fn resolve_knowledge_pool(&mut self, cast: Option<Cast<'_>>) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::ImprintCastSpell { .. })) {
            return Err("expected a linked spell exile trigger");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::PoolCast(cast), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_pool_offer(
        &mut self,
        caster: Seat,
        source: Visit,
        spell: u64,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let choice = match selection {
            ResolutionChoice::PoolCast(choice) => Some(choice),
            _ => None,
        };
        let Some(original) = self.exile_pool_spell(source, spell) else {
            return if matches!(choice, Some(Some(_))) {
                Err("the spell did not move from the stack to exile")
            } else {
                Ok(())
            };
        };
        if matches!(choice, Some(None)) {
            return Ok(());
        }
        let Some(host) = self.imprint_source(source) else {
            return if choice.is_some() {
                Err("no linked cards remain in exile")
            } else {
                Ok(())
            };
        };
        let offered = self.imprinted_exile(host).filter_map(|(owner, card)| {
            let id = card.game_id?;
            if card.is_land() || id == original {
                return None;
            }
            let from = CastFrom::EffectExile(ExileCast {
                id: card.exile_id?,
                owner: Some(owner),
                permission: ExilePermission::Free,
            });
            Some((id, from, card))
        });
        if let Some(Some(cast)) = choice {
            let (_, from, _) = offered
                .into_iter()
                .find(|(id, _, _)| *id == cast.original)
                .ok_or("choose another card exiled by the same source")?;
            return self.cast_linked_exile(caster, from, Some(cast));
        }
        let mut offered: Vec<_> = offered
            .filter(|&(_, _, card)| self.permits_spell(caster, card, CastZone::ResolvingExile))
            .map(|(_, from, card)| (from, crate::state_evaluator::deploy_value(card)))
            .collect();
        offered.sort_by_key(|&(_, value)| std::cmp::Reverse(value));
        for (from, _) in offered {
            let mut next = self.clone();
            if next.cast_linked_exile(caster, from, None).is_ok() {
                self.commit_game_copy(next);
                break;
            }
        }
        Ok(())
    }

    fn exile_pool_spell(&mut self, source: Visit, spell: u64) -> Option<CardId> {
        let entry = self.spell(spell)?;
        let original = entry.card.game_id?;
        let owner = entry.card.owner.unwrap_or(entry.caster);
        let exile_id = self.player(owner).next_exile;
        self.move_spell_from_stack(spell, Destination::Exile);
        if self
            .player(owner)
            .exile
            .last()
            .is_some_and(|c| c.exile_id == Some(exile_id) && c.game_id == Some(original))
        {
            self.remember_imprint(source, owner, exile_id);
            return Some(original);
        }
        None
    }
}
