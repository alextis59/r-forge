//! Bargain is an optional cost paid when casting. Its choice is copied with the spell.
use super::{
    CastCosts, CastFrom, Destination, Effect, Game, InPlay, ResolutionChoice, Seat, StackItem,
    Target,
};

impl InPlay<'_> {
    pub(super) fn bargain_fodder(&self) -> bool {
        self.can_be_sacrificed()
            && (self.card.is_token
                || self.card.has_type("Artifact")
                || self.card.has_type("Enchantment"))
    }
}
impl Game<'_> {
    pub fn cast_bargained(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        fodder: u64,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            target,
            CastCosts {
                bargain: Some(fodder),
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub(super) fn preferred_bargain(
        &self,
        seat: Seat,
        source: CastFrom,
        target: Target,
    ) -> Option<u64> {
        let p = self.player(seat);
        let c = source.card_in(self, seat)?;
        if !c.spell.contains(&Effect::Beseech) || p.library.is_empty() {
            return None;
        }
        p.battlefield
            .iter()
            .filter(|b| b.bargain_fodder())
            .filter(|b| {
                self.payment_for_cast(
                    seat,
                    source,
                    target,
                    CastCosts {
                        ai: true,
                        bargain: Some(b.id),
                        ..Default::default()
                    },
                )
                .is_ok()
            })
            .min_by_key(|b| crate::state_evaluator::sacrifice_value(b))
            .map(|b| b.id)
    }
    /// Depth zero is the top card. Passing a target accepts the optional free cast.
    pub fn resolve_beseech(
        &mut self,
        depth: Option<usize>,
        cast: Option<Target>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(),Some(StackItem::Spell(s)) if s.card.spell.contains(&Effect::Beseech))
        {
            return Err("expected Beseech the Mirror");
        }
        let mut copy = self.clone();
        copy.resolve_top_choices(ResolutionChoice::Beseech(depth, cast), None)?;
        self.commit_game_copy(copy);
        Ok(())
    }
    pub(super) fn beseech(
        &mut self,
        seat: Seat,
        bargained: bool,
        choice: Option<(Option<usize>, Option<Target>)>,
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        let size = p.library.len();
        let depth = if let Some((depth, _)) = choice {
            depth
        } else {
            self.storm_tutor_pick(seat, p.library.iter().rev(), bargained)
                .or_else(|| {
                    p.library
                        .iter()
                        .rev()
                        .enumerate()
                        .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
                        .map(|(i, _)| i)
                })
        };
        let Some(depth) = depth else {
            if size != 0 || choice.is_some_and(|(_, t)| t.is_some()) {
                return Err("choose one library card");
            }
            return Ok(());
        };
        if depth >= size {
            return Err("library position out of bounds");
        }
        let card = self.player_mut(seat).library.remove(size - 1 - depth);
        let may_cast = bargained && !card.is_land() && card.printed_mana_value() <= 4;
        if !may_cast && choice.is_some_and(|(_, c)| c.is_some()) {
            return Err("search result cannot be cast for free");
        }
        let id = self.player(seat).next_exile;
        self.move_card(seat, card, Destination::Exile);
        self.shuffle_library(seat);
        if may_cast {
            self.cast_exiled(seat, id, false, choice.map(|(_, t)| t))?;
        }
        if let Some(i) = self
            .player(seat)
            .exile
            .iter()
            .position(|c| c.exile_id == Some(id))
        {
            let card = self.player_mut(seat).exile.remove(i);
            self.move_card(seat, card, Destination::Hand);
        }
        Ok(())
    }
}
