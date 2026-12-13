use super::{
    CastFrom, Destination, Game, ResolutionChoice, Seat, StackItem,
    commander::{ExileCast, ExilePermission},
    imprint::Cast,
};

impl Game<'_> {
    /// Resolve a Possibility Storm trigger, casting the matching card or declining it.
    pub fn resolve_possibility_storm(
        &mut self,
        cast: Option<Cast<'_>>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::PossibilityStorm { .. })) {
            return Err("expected a Possibility Storm trigger");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::PoolCast(cast), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_storm_offer(
        &mut self,
        caster: Seat,
        spell: u64,
        types: u16,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let mut exiled = Vec::new();
        if let Some(entry) = self.spell(spell) {
            let owner = entry.card.owner.unwrap_or(entry.caster);
            let id = self.player(owner).next_exile;
            self.move_spell_from_stack(spell, Destination::Exile);
            if self.player(owner).next_exile != id {
                exiled.push((owner, id));
            }
        }

        if !self.player(caster).library.is_empty() {
            self.priority_barrier("Information revealed");
        }
        let mut found = None;
        while let Some(card) = self.player_mut(caster).library.pop() {
            let shares_type = card.core_type_mask() & types != 0;
            let owner = card.owner.unwrap_or(caster);
            let id = self.player(owner).next_exile;
            self.move_card(owner, card, Destination::Exile);
            exiled.push((owner, id));
            if shares_type {
                found = Some(CastFrom::EffectExile(ExileCast {
                    id,
                    owner: Some(owner),
                    permission: ExilePermission::Free,
                }));
                break;
            }
        }

        match selection {
            ResolutionChoice::PoolCast(Some(cast)) => {
                let source = found.ok_or("no card shared a type with the spell")?;
                if source.card_in(self, caster).and_then(|card| card.game_id) != Some(cast.original)
                {
                    return Err("choose the first card that shared a type with the spell");
                }
                self.cast_linked_exile(caster, source, Some(cast))?;
            }
            ResolutionChoice::PoolCast(None) => (),
            _ if let Some(source) = found => {
                let mut next = self.clone();
                if next.cast_linked_exile(caster, source, None).is_ok() {
                    self.commit_game_copy(next);
                }
            }
            _ => (),
        }

        self.rng.shuffle(&mut exiled);
        for (owner, id) in exiled {
            let pile = &mut self.player_mut(owner).exile;
            if let Some(i) = pile.iter().position(|card| card.exile_id == Some(id)) {
                let card = pile.remove(i);
                self.move_card(owner, card, Destination::Library(-1));
            }
        }
        Ok(())
    }
}
