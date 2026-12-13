use super::{Effect, Game, Pending, Seat, StackItem};

impl Game<'_> {
    /// Select up to the stated number of differently named artifacts, by depth from the top.
    pub fn resolve_loyalty_artifact_search(
        &mut self,
        depths: &[usize],
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Loyalty(Pending {
                effect: Effect::FindDifferentArtifacts(_),
                ..
            }))
        ) {
            return Err("expected artifact search");
        }
        let mut next = self.clone();
        next.resolve_top_choices(
            super::super::ResolutionChoice::LibraryPermanents(depths),
            None,
        )?;
        self.commit_game_copy(next);
        Ok(())
    }
    pub(super) fn find_different_artifacts(
        &mut self,
        seat: Seat,
        maximum: u16,
        chosen: Option<&[usize]>,
    ) -> Result<(), &'static str> {
        let lib = &self.player(seat).library;
        let mut selected = Vec::new();
        let mut names = Vec::new();
        let offset = |depth| {
            lib.len()
                .checked_sub(1)
                .and_then(|last| last.checked_sub(depth))
        };
        if let Some(depths) = chosen {
            if depths.len() > usize::from(maximum) {
                return Err("too many artifacts");
            }
            for &depth in depths {
                let i = offset(depth).ok_or("invalid library depth")?;
                let c = &lib[i];
                if !c.has_type("Artifact") || names.contains(&c.name) {
                    return Err("expected artifacts with different names");
                }
                names.push(c.name);
                selected.push(i);
            }
        } else {
            let mut artifacts: Vec<_> = lib
                .iter()
                .enumerate()
                .filter(|(_, c)| c.has_type("Artifact") && self.can_enter_attached(seat, c))
                .collect();
            artifacts.sort_by_cached_key(|(_, c)| {
                std::cmp::Reverse(crate::state_evaluator::deploy_value(c))
            });
            for (i, c) in artifacts {
                if selected.len() == usize::from(maximum) {
                    break;
                }
                if !names.contains(&c.name) {
                    names.push(c.name);
                    selected.push(i);
                }
            }
        }
        let mut entering = [Vec::new(), Vec::new()];
        let mut taken = Vec::new();
        let restrictions = self.graveyard_and_library_entries();
        let lib = &mut self.player_mut(seat).library;
        // Remove in descending index order, then restore the controller’s declared order.
        let mut indices: Vec<_> = selected.into_iter().enumerate().collect();
        indices.sort_unstable_by_key(|&(_, i)| std::cmp::Reverse(i));
        for (order, i) in indices {
            if restrictions.allows(&lib[i]) {
                taken.push((order, lib.remove(i)));
            }
        }
        taken.sort_unstable_by_key(|&(order, _)| order);
        let mut taken = taken.into_iter().map(|(_, card)| card).collect();
        if !self.divert_search_results(seat, &mut taken) {
            entering[seat as usize] = taken;
            self.enter_simultaneously(
                entering,
                [super::super::counters::EntryOrigin::Library; 2],
                false,
            );
        }
        self.shuffle_library(seat);
        Ok(())
    }
}
