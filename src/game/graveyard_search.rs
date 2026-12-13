//! Library-to-graveyard search and simultaneous, untargeted graveyard choices.
use super::{
    Card, Effect, Game, LibraryGraveyardAction, ResolutionChoice, Seat, StackItem,
    counters::EntryOrigin,
};
use crate::state_evaluator;

impl<'a> Game<'a> {
    /// Index into the supplied options, in the order the searching player sees them.
    pub fn graveyard_fuel_choice<'c>(
        &self,
        seat: Seat,
        options: impl IntoIterator<Item = &'c Card<'a>>,
    ) -> Option<usize>
    where
        'a: 'c,
    {
        let p = self.player(seat);
        let plan = &p.deck_plan;
        if !(plan.mass_reanimation.active() || plan.reanimator || plan.dredge) {
            return None;
        }
        options
            .into_iter()
            .enumerate()
            .filter(|(_, c)| c.has_type("Creature"))
            .max_by_key(|(i, c)| {
                let big = c.reanimator_role() == super::reanimation_plan::Role::Target
                    && !self.duplicates_working_legend(seat, c);
                (
                    1000 * i64::from(big)
                        + 400 * i64::from(plan.dredge && c.dredge.is_some())
                        + state_evaluator::deploy_value(c),
                    std::cmp::Reverse(*i),
                )
            })
            .map(|(i, _)| i)
    }
    pub(super) fn entomb_choice(&self, seat: Seat) -> Option<usize> {
        let lib = &self.player(seat).library;
        self.graveyard_fuel_choice(seat, lib.iter().rev())
            .or_else(|| {
                lib.iter()
                    .rev()
                    .enumerate()
                    .max_by_key(|(i, c)| {
                        (
                            super::dredge::works_from_graveyard(c.types, c.script),
                            c.has_type("Creature"),
                            state_evaluator::deploy_value(c),
                            std::cmp::Reverse(*i),
                        )
                    })
                    .map(|(i, _)| i)
            })
    }
    /// Entomb searches for a card without a stated quality, so a nonempty library must supply one.
    pub fn resolve_graveyard_search(&mut self, depth: Option<usize>) -> Result<(), &'static str> {
        let Some(StackItem::Spell(s)) = self.stack.last() else {
            return Err("expected a search spell");
        };
        if !s.card.spell.contains(&Effect::SearchGraveyardFuel) {
            return Err("expected a library to graveyard search");
        }
        let n = self.player(s.caster).library.len();
        if !depth.map_or(n == 0, |i| i < n) {
            return Err("choose a card from the library");
        }
        self.resolve_top_choices(ResolutionChoice::GraveyardFuel(depth), None)
    }
    pub(super) fn entomb(&mut self, seat: Seat, depth: Option<usize>) {
        if let Some(i) = depth {
            let lib = &mut self.player_mut(seat).library;
            let card = lib.remove(lib.len() - 1 - i);
            self.library_to_graveyard(seat, card, LibraryGraveyardAction::Search);
        }
        self.shuffle_library(seat);
    }
    pub(super) fn exhume_choices(&self) -> [Option<u64>; 2] {
        [Seat::One, Seat::Two].map(|seat| {
            self.player(seat)
                .graveyard
                .iter()
                .enumerate()
                .filter(|(_, c)| c.has_type("Creature"))
                .max_by_key(|(i, c)| {
                    (
                        !self.duplicates_working_legend(seat, c),
                        state_evaluator::deploy_value(c),
                        std::cmp::Reverse(*i),
                    )
                })
                .and_then(|(_, c)| c.graveyard_id)
        })
    }
    /// Each seat supplies a graveyard object ID, or None when its graveyard has no creatures.
    pub fn resolve_exhume(&mut self, ids: [Option<u64>; 2]) -> Result<(), &'static str> {
        if !matches!(self.stack.last(),Some(StackItem::Spell(s)) if s.card.spell.contains(&Effect::Exhume))
        {
            return Err("expected an untargeted reanimation spell");
        }
        for (seat, id) in [Seat::One, Seat::Two].into_iter().zip(ids) {
            let mut options = self
                .player(seat)
                .graveyard
                .iter()
                .filter(|c| c.has_type("Creature"));
            if !match id {
                Some(id) => options.any(|c| c.graveyard_id == Some(id)),
                None => options.next().is_none(),
            } {
                return Err("choose a creature in its owner's graveyard");
            }
        }
        self.resolve_top_choices(ResolutionChoice::Exhume(ids), None)
    }
    pub(super) fn exhume(&mut self, ids: [Option<u64>; 2]) {
        let seats = [Seat::One, Seat::Two];
        let restrictions = self.graveyard_and_library_entries();
        let origins = seats.map(|s| EntryOrigin::from_graveyard(&self.player(s).graveyard, None));
        let returning = seats.map(|s| {
            let yard = &mut self.player_mut(s).graveyard;
            ids[s as usize]
                .and_then(|id| {
                    yard.iter()
                        .position(|c| c.graveyard_id == Some(id) && restrictions.allows(c))
                })
                .map(|i| yard.remove(i))
                .into_iter()
                .collect()
        });
        self.enter_simultaneously(returning, origins, false);
    }
}
