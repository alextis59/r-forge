use super::{Card, Game, Outcome, PlayerResult, Seat};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TurnControl {
    pending: [Vec<Seat>; Seat::MAX],
    active: [Vec<Seat>; Seat::MAX],
}

impl TurnControl {
    pub(super) fn remove_player(&mut self, seat: Seat) {
        for controllers in [&mut self.pending, &mut self.active] {
            controllers[seat as usize].clear();
            for others in controllers {
                others.retain(|&controller| controller != seat);
            }
        }
    }
}

impl<'a> Game<'a> {
    /// The player who makes decisions for this seat under current turn control.
    pub fn decision_controller(&self, seat: Seat) -> Seat {
        if self.outcome != Outcome::InProgress {
            return seat;
        }
        self.turn_control.active[seat as usize]
            .last()
            .copied()
            .unwrap_or(seat)
    }

    pub fn can_view_hand(&self, viewer: Seat, owner: Seat) -> bool {
        owner == viewer || self.decision_controller(owner) == viewer
    }

    pub fn visible_hand(&self, viewer: Seat, owner: Seat) -> Option<&[Card<'a>]> {
        (self.seats().contains(&owner) && self.can_view_hand(viewer, owner))
            .then(|| self.player(owner).hand.as_slice())
    }

    pub(super) fn control_next_turn(&mut self, controller: Seat, target: Seat) {
        if self.outcome == Outcome::InProgress
            && self.player_result(controller) == Some(PlayerResult::Playing)
            && self.player_result(target) == Some(PlayerResult::Playing)
        {
            let pending = &mut self.turn_control.pending[target as usize];
            pending.retain(|&previous| previous != controller);
            pending.push(controller);
        }
    }

    pub(super) fn begin_turn_control(&mut self) {
        self.turn_control.active.iter_mut().for_each(Vec::clear);
        for seat in self.turn_players() {
            std::mem::swap(
                &mut self.turn_control.active[seat as usize],
                &mut self.turn_control.pending[seat as usize],
            );
        }
        if self
            .turn_players()
            .any(|seat| self.decision_controller(seat) != seat)
        {
            self.priority_barrier("Information revealed");
        }
    }

    pub(super) fn has_pending_turn_control(&self, seat: Seat) -> bool {
        !self.turn_control.pending[seat as usize].is_empty()
    }

    pub(crate) fn require_decision_controller(
        &self,
        controller: Seat,
        actor: Seat,
    ) -> Result<(), &'static str> {
        if self.player_result(actor) == Some(PlayerResult::Playing)
            && self.player_result(controller) == Some(PlayerResult::Playing)
            && self.decision_controller(actor) == controller
        {
            Ok(())
        } else {
            Err("that player does not control this decision")
        }
    }
}
