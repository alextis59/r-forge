//! Synchronous event batch boundaries for Forge's replay and GUI protocol.
use super::{STREAM_OBJECT, invalid, read_thin_name};
use std::io;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Change,
    RedrawHint,
    TurnEnded,
    PlayerPriority,
}

impl EventKind {
    pub fn from_class(class: &str) -> Self {
        match class {
            "forge.game.event.GameEventCardStatsChanged"
            | "forge.game.event.GameEventPlayerStatsChanged"
            | "forge.game.event.GameEventZone" => Self::RedrawHint,
            "forge.game.event.GameEventTurnEnded" => Self::TurnEnded,
            "forge.game.event.GameEventPlayerPriority" => Self::PlayerPriority,
            _ => Self::Change,
        }
    }
}

/// Buffers events on the producer's thread so each emitted batch can share its state snapshot.
pub struct EventForwarder<T> {
    pending: Vec<T>,
    changed: bool,
}

impl<T> Default for EventForwarder<T> {
    fn default() -> Self {
        Self {
            pending: Vec::new(),
            changed: false,
        }
    }
}

impl<T> EventForwarder<T> {
    /// Emit any pending changes before the end-of-turn event or at the next priority pass.
    pub fn push(&mut self, kind: EventKind, event: T) -> Option<Vec<T>> {
        let before_turn_end = if kind == EventKind::TurnEnded && self.changed {
            self.flush()
        } else {
            None
        };
        self.pending.push(event);
        match kind {
            EventKind::PlayerPriority if self.changed => self.flush(),
            EventKind::Change | EventKind::TurnEnded => {
                self.changed = true;
                before_turn_end
            }
            _ => None,
        }
    }

    pub fn has_pending_events(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Flush at an explicit sync point or when the input queue changes.
    pub fn flush(&mut self) -> Option<Vec<T>> {
        if self.pending.is_empty() {
            return None;
        }
        self.changed = false;
        Some(std::mem::take(&mut self.pending))
    }
}

/// Read the class from a standalone serialized event without loading the event's object graph.
pub(super) fn wrapped_event_class(data: &[u8]) -> io::Result<String> {
    let mut descriptor = data
        .strip_prefix(&STREAM_OBJECT)
        .and_then(|input| input.strip_prefix(&[0x72]))
        .ok_or_else(|| invalid("expected a wrapped event class descriptor"))?;
    read_thin_name(&mut descriptor)
}
