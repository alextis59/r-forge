//! A resolved spell grants one optional cast during its controller's next upkeep.
use super::{
    Card, CastCosts, CastFrom, Destination, FreeCastDecision, Game, Outcome, Seat, StackItem,
    Target,
    commander::{ExileCast, ExilePermission},
    modal::ModeChoice,
};

/// The choice made as a rebound trigger resolves.
#[derive(Clone, Copy, Debug)]
pub enum Choice<'a> {
    Decline,
    Cast(Target),
    CastModes(&'a [ModeChoice]),
}

fn source(id: u64) -> CastFrom {
    CastFrom::EffectExile(ExileCast {
        id,
        owner: None,
        permission: ExilePermission::Free,
    })
}

impl<'a> Game<'a> {
    pub(super) fn exile_for_rebound(&mut self, caster: Seat, card: Card<'a>) {
        let id = self.player(caster).next_exile;
        self.move_card(caster, card, Destination::Exile);
        if source(id).card_in(self, caster).is_some() {
            self.next_upkeep_rebounds[caster as usize].push(id);
        }
    }

    pub(super) fn queue_rebounds(&mut self, seat: Seat) {
        let pending = std::mem::take(&mut self.next_upkeep_rebounds[seat as usize]);
        self.pending_triggers[seat as usize]
            .extend(pending.into_iter().map(|id| StackItem::Rebound(seat, id)));
    }

    pub(super) fn cast_rebound(&mut self, seat: Seat, id: u64) {
        let from = source(id);
        let Some(card) = from.card_in(self, seat) else {
            return;
        };
        // Modal and other multiple-target spells announce their choices in commit_cast.
        let Some(target) = self.exile_target(seat, card) else {
            return;
        };
        if self.free_cast_decision(seat, from, target, false, true) == FreeCastDecision::WillPlay {
            let _ = self.commit_cast(seat, from, target, CastCosts::default(), |_, _| {});
        }
    }

    /// The card offered by the top rebound trigger, if it is still in the same exile visit.
    pub fn rebound_card(&self) -> Option<(Seat, &Card<'a>)> {
        let StackItem::Rebound(seat, id) = *self.stack.last()? else {
            return None;
        };
        Some((seat, source(id).card_in(self, seat)?))
    }

    pub fn resolve_rebound(&mut self, choice: Choice<'_>) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if self.stack.needs_priority_trigger_order() {
            return Err("simultaneous triggers must be ordered");
        }
        let Some(&StackItem::Rebound(seat, id)) = self.stack.last() else {
            return Err("expected a rebound trigger");
        };
        if matches!(choice, Choice::Decline) || source(id).card_in(self, seat).is_none() {
            self.stack.pop();
            self.check_losses();
            return Ok(());
        }
        let (target, costs) = match choice {
            Choice::Decline => unreachable!(),
            Choice::Cast(target) => (target, CastCosts::default()),
            Choice::CastModes(modes) => (
                Target::None,
                CastCosts {
                    modes: Some(modes),
                    ..Default::default()
                },
            ),
        };
        let mut next = self.clone();
        next.stack.pop();
        next.commit_cast(seat, source(id), target, costs, |_, _| {})?;
        next.check_losses();
        self.commit_game_copy(next);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Phase, Player};

    #[test]
    fn rebound_permission_expires_when_the_card_leaves_exile() {
        let seat = Seat::One;
        let mut game = Game::new([Player::default(), Player::default()]);
        let mut card = Card::plain("Rebound spell");
        card.game_id = Some(game.next_card_id());
        game.exile_for_rebound(seat, card);
        let card = game.player_mut(seat).exile.remove(0);
        let old_visit = card.exile_id;
        game.move_card(seat, card, Destination::Hand);
        let card = game.player_mut(seat).hand.remove(0);
        game.move_card(seat, card, Destination::Exile);
        assert_ne!(game.player(seat).exile[0].exile_id, old_visit);

        game.phase = Phase::End;
        game.advance().unwrap();
        assert_eq!(game.stack_size(), 0);
        game.phase = Phase::End;
        game.advance().unwrap();
        assert_eq!(game.stack_size(), 1);
        assert!(game.rebound_card().is_none());
        game.resolve_stack().unwrap();
        assert_eq!(game.player(seat).exile.len(), 1);
    }
}
