//! Forge's deck plan for exiling both libraries down to six cards.
use super::{Card, CastFrom, Game, Player, Seat, Target, reanimation_plan::Role};
use crate::ai_lists::AiLists;

const LEFT: usize = 6;

impl<'a> Player<'a> {
    pub fn library_cut_safe(&self) -> bool {
        let finisher = |c: &Card| AiLists::bundled().has("LIBRARY_CUT_FINISHER", Some(c.name));
        self.battlefield
            .iter()
            .any(|b| b.card.has_type("Land") && finisher(&b.card))
            || self.hand.iter().any(|c| !c.has_type("Land") && finisher(c))
    }

    pub(crate) fn library_cut_progress(&self, opponent: &Player) -> i64 {
        let cut = &self.deck_plan.engines.library_cut;
        let mine = self.library.len();
        let theirs = opponent.library.len();
        if mine > LEFT {
            let ready = self
                .graveyard
                .iter()
                .chain(&self.hand)
                .any(|c| cut.payoff(c.name));
            if !ready || !self.library_cut_safe() {
                return 0;
            }
            return if self
                .hand
                .iter()
                .any(|c| c.has_type("Creature") && c.reanimator_role() == Role::Spell)
            {
                150
            } else {
                40
            };
        }
        if theirs == 0 {
            return 500;
        }
        let value = if self.library_cut_safe() {
            300 + 40 * i64::try_from(LEFT + 1 - theirs.min(LEFT + 1)).unwrap()
        } else if mine <= theirs {
            -150
        } else {
            0
        };
        value - if mine <= 1 { 100 } else { 0 }
    }

    pub fn library_cut_clone_choice<'c>(
        &self,
        options: impl Iterator<Item = &'c Card<'a>> + Clone,
    ) -> Option<&'c Card<'a>>
    where
        'a: 'c,
    {
        let cut = &self.deck_plan.engines.library_cut;
        let first = options.clone().find(|c| cut.payoff(c.name))?;
        if self.library.len() > LEFT && self.library_cut_safe() {
            return Some(first);
        }
        options.filter(|c| !cut.payoff(c.name)).reduce(|best, c| {
            if crate::state_evaluator::deploy_value(c) > crate::state_evaluator::deploy_value(best)
            {
                c
            } else {
                best
            }
        })
    }
}

impl Game<'_> {
    pub fn library_cut_problem(&self, seat: Seat, card: &Card) -> Option<&'static str> {
        let ai = self.player(seat);
        let cut = &ai.deck_plan.engines.library_cut;
        if cut.strength == 0 || card.has_type("Land") || ai.library_cut_safe() {
            return None;
        }
        let lists = AiLists::bundled();
        let cutting = |c: &Card| lists.has("LIBRARY_CUT", Some(c.name));
        if cutting(card) {
            return Some("library-cut-unsafe");
        }
        if !card.has_type("Creature") || !lists.has("REANIMATION_SPELL", Some(card.name)) {
            return None;
        }
        let mut has_cut = false;
        for creature in self
            .players
            .iter()
            .flat_map(|p| &p.graveyard)
            .filter(|c| c.has_type("Creature"))
        {
            if !cutting(creature) {
                return None;
            }
            has_cut = true;
        }
        has_cut.then_some("library-cut-unsafe")
    }

    pub fn sure_library_cut(
        &self,
        seat: Seat,
        candidates: impl Iterator<Item = CastFrom>,
    ) -> Option<CastFrom> {
        let p = self.player(seat);
        let cut = &p.deck_plan.engines.library_cut;
        if cut.strength == 0
            || p.library.len() <= LEFT
            || self.player(seat.opponent()).library.len() <= LEFT
            || !p.library_cut_safe()
        {
            return None;
        }
        let in_yard = self
            .players
            .iter()
            .flat_map(|p| &p.graveyard)
            .any(|c| c.has_type("Creature") && cut.payoff(c.name));
        candidates.into_iter().find(|&source| {
            let CastFrom::Hand(i) = source else {
                return false;
            };
            p.hand.get(i).is_some_and(|c| {
                !c.has_type("Land")
                    && (cut.payoff(c.name)
                        || in_yard && c.has_type("Creature") && c.reanimator_role() == Role::Spell)
            }) && self.can_pay_ai_spell(seat, source, Target::None, 0)
        })
    }
}
