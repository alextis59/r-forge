//! Full match snapshots carried by setGameView.
use super::{
    Arguments, GuiEvent, InlineArguments,
    views::{ViewKey, ViewTracker},
};
use crate::netplay::{
    JavaString, invalid,
    object_stream::{EnumClass, Object, TrackableFields, TrackedView, Value},
};
use std::{io, sync::Arc};

const ZONES: &[&str] = &[
    "Hand",
    "Library",
    "Graveyard",
    "Battlefield",
    "Exile",
    "Flashback",
    "Command",
    "Sideboard",
    "Ante",
    "SchemeDeck",
    "PlanarDeck",
    "AttractionDeck",
    "Junkyard",
    "ContraptionDeck",
    "StickerSheets",
];

/// Retains the complete decoded graph so links back to a player stay live.
#[derive(Clone, Debug)]
pub struct GameSnapshot {
    view: Object,
    pub sequence: i64,
}

impl GuiEvent {
    pub fn game_snapshot(&self) -> io::Result<GameSnapshot> {
        if self.method != "setGameView" {
            return Err(invalid("expected a full game view message"));
        }
        let [view, sequence] = self
            .object_arguments()?
            .try_into()
            .map_err(|_| invalid("expected a game view and sequence number"))?;
        if !matches!(view.as_deref(), None | Some(Value::GameView(_))) {
            return Err(invalid("expected a game view object"));
        }
        let Some(Value::Long(sequence)) = sequence.as_deref() else {
            return Err(invalid("expected a game view sequence number"));
        };
        Ok(GameSnapshot {
            view,
            sequence: *sequence,
        })
    }

    pub fn with_game_snapshot(id: i32, snapshot: &GameSnapshot) -> io::Result<Self> {
        let arguments = InlineArguments::from_objects(&[
            snapshot.view.clone(),
            Some(Arc::new(Value::Long(snapshot.sequence))),
        ])?;
        Ok(Self {
            id,
            method: "setGameView".to_owned(),
            arguments: Arguments::Inline(arguments),
        })
    }
}

impl GameSnapshot {
    pub(in crate::netplay) fn from_view(view: TrackableFields, sequence: i64) -> Self {
        Self {
            view: Some(Arc::new(Value::GameView(view))),
            sequence,
        }
    }

    /// The Java host can clear its view by sending a null snapshot.
    pub fn view(&self) -> Option<&TrackableFields> {
        match self.view.as_deref() {
            Some(Value::GameView(fields)) => Some(fields),
            _ => None,
        }
    }

    pub fn title(&self) -> Option<&JavaString> {
        match self.view()?.property("Title")? {
            Value::Text(title) => Some(title),
            _ => None,
        }
    }

    pub fn turn(&self) -> Option<i32> {
        match self.view()?.property("Turn")? {
            Value::Integer(turn) => Some(*turn),
            _ => None,
        }
    }

    pub fn game_type(&self) -> Option<&JavaString> {
        match self.view()?.property("GameType")? {
            Value::Enum(value) if value.class == EnumClass::GameType => Some(&value.name),
            _ => None,
        }
    }

    pub fn phase(&self) -> Option<&JavaString> {
        match self.view()?.property("Phase")? {
            Value::Enum(value) if value.class == EnumClass::PhaseType => Some(&value.name),
            _ => None,
        }
    }

    pub fn players(&self) -> io::Result<&[Object]> {
        collection(self.view().and_then(|view| view.property("Players")))
    }

    pub fn stack(&self) -> io::Result<&[Object]> {
        collection(self.view().and_then(|view| view.property("Stack")))
    }

    /// Install the players and their zone cards before applying compact updates.
    /// Retain the snapshot as long as callers need to follow links within its graph.
    pub fn install_views(&self, tracker: &mut ViewTracker<TrackedView>) -> io::Result<()> {
        for view in self.tracked_views()? {
            tracker.put(view.key(), view);
        }
        Ok(())
    }

    pub(super) fn tracked_views(&self) -> io::Result<Vec<Arc<TrackedView>>> {
        let mut snapshots = Vec::new();
        for player in self.players()? {
            let player = tracked_view(player)?;
            if !matches!(player.key(), ViewKey::Player(_)) {
                return Err(invalid("match snapshot contains a non-player in Players"));
            }
            for zone in ZONES {
                for card in collection(player.fields().property(zone))? {
                    let card = tracked_view(card)?;
                    if !matches!(card.key(), ViewKey::Card(_)) {
                        return Err(invalid("match snapshot contains a non-card in a zone"));
                    }
                    snapshots.push(card);
                }
            }
            snapshots.push(player);
        }
        Ok(snapshots)
    }
}

pub(in crate::netplay) fn collection(value: Option<&Value>) -> io::Result<&[Object]> {
    match value {
        None => Ok(&[]),
        Some(Value::TrackableCollection(list)) => match list.as_deref() {
            Some(Value::List(values)) => Ok(values),
            _ => Err(invalid("expected the snapshot collection's backing list")),
        },
        _ => Err(invalid("expected a snapshot collection")),
    }
}

fn tracked_view(object: &Object) -> io::Result<Arc<TrackedView>> {
    let resolved = match object.as_deref() {
        Some(Value::Reference(reference)) => reference.target(),
        _ => object.clone(),
    };
    match resolved.as_deref() {
        Some(Value::TrackedView(view)) => Ok(Arc::clone(view)),
        _ => Err(invalid("expected a full snapshot view")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_snapshot_checks_the_sequence_when_clearing_the_view() {
        let call = |value| GuiEvent {
            id: 7,
            method: "setGameView".to_owned(),
            arguments: Arguments::Inline(
                InlineArguments::from_objects(&[None, Some(Arc::new(value))]).unwrap(),
            ),
        };
        assert!(call(Value::Integer(-1)).game_snapshot().is_err());
        let cleared = call(Value::Long(-1)).game_snapshot().unwrap();
        assert_eq!(cleared.sequence, -1);
        assert!(cleared.view().is_none());
        assert!(cleared.players().unwrap().is_empty());
        let rewritten = GuiEvent::with_game_snapshot(7, &cleared).unwrap();
        assert_eq!(rewritten, call(Value::Long(-1)));
    }
}
