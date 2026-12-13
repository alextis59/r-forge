//! Forge counts repeated AI activations by player, card name and ability text across battlefield visits.
use super::{Game, Seat};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Activation<'a> {
    pub card: &'a str,
    pub description: &'a str,
}
impl<'a> Activation<'a> {
    pub fn from_script(card: &'a str, script: &'a str, api: &str) -> Option<Self> {
        crate::ability::front(script)
            .filter_map(|line| line.strip_prefix("A:"))
            .find(|line| crate::ability::field(line, "AB") == Some(api))
            .map(|line| Self {
                card,
                description: crate::ability::field(line, "SpellDescription").unwrap_or(line),
            })
    }
}
#[derive(PartialEq, Clone, Default, Debug)]
pub(super) struct History<'a> {
    turn: u32,
    pub(super) simulation: bool,
    counts: HashMap<(Seat, Activation<'a>), u32>,
}
impl<'a> Game<'a> {
    pub fn note_ai_activation(&mut self, seat: Seat, ability: Activation<'a>) {
        if self.activation_history.turn != self.turn {
            self.activation_history.counts.clear();
            self.activation_history.turn = self.turn;
        }
        let count = self
            .activation_history
            .counts
            .entry((seat, ability))
            .or_default();
        *count = count.saturating_add(1);
    }
    pub fn ai_activation_limit_reached(&self, seat: Seat, ability: Activation, limit: u32) -> bool {
        self.activation_history.turn == self.turn
            && self
                .activation_history
                .counts
                .get(&(seat, ability))
                .is_some_and(|&n| n >= limit)
    }
    pub fn prevent_runaway_activation(&self, seat: Seat, ability: Activation) -> bool {
        self.ai_activation_limit_reached(
            seat,
            ability,
            if self.activation_history.simulation {
                5
            } else {
                40
            },
        )
    }
}
