use super::{Peer, view};
use crate::{
    game::{GameEvent, Seat},
    netplay::{
        gui::{
            delta::{DeltaChecksum, DeltaState, compare, property_ordinal},
            game_view::GameSnapshot,
        },
        invalid,
        object_stream::Object,
    },
};
use std::io;

const CHECKSUM_PROPERTIES: &[&str] = &[
    "Owner",
    "Controller",
    "Zone",
    "Tapped",
    "Name",
    "Battlefield",
    "Exile",
    "Graveyard",
    "Hand",
    "Library",
    "Stack",
];

pub(super) struct ViewStream {
    pub(super) snapshot: GameSnapshot,
    state: DeltaState,
    next_event_id: i32,
    checksum_properties: Vec<i32>,
}

impl ViewStream {
    pub(super) fn open(
        peer: &mut Peer<'_>,
        snapshot: GameSnapshot,
        viewer: Seat,
    ) -> io::Result<Self> {
        let stream = Self {
            state: DeltaState::from_snapshot(snapshot.clone())?,
            snapshot,
            next_event_id: 2,
            checksum_properties: CHECKSUM_PROPERTIES
                .iter()
                .map(|name| property_ordinal(name).expect("pinned match checksum property") as i32)
                .collect(),
        };
        let viewer = stream.viewer(viewer)?;
        peer.snapshot(0, &stream.snapshot)?;
        peer.call(1, "openView", &[view::collection(vec![viewer])])?;
        Ok(stream)
    }

    pub(super) fn viewer(&self, seat: Seat) -> io::Result<Object> {
        self.snapshot
            .players()?
            .get(seat as usize)
            .cloned()
            .ok_or_else(|| invalid("missing viewer in the match"))
    }

    pub(super) fn next_sequence(&self) -> io::Result<i64> {
        self.snapshot
            .sequence
            .checked_add(1)
            .ok_or_else(|| invalid("match sequence overflow"))
    }

    pub(super) fn publish(
        &mut self,
        peer: &mut Peer<'_>,
        snapshot: GameSnapshot,
        events: &[GameEvent],
        skip_unchanged: bool,
    ) -> io::Result<()> {
        let current = DeltaState::from_snapshot(snapshot.clone())?;
        let delta = compare(
            &self.state,
            &current,
            Some(DeltaChecksum::Sampled(&self.checksum_properties)),
        )?;
        if skip_unchanged
            && delta.new_objects.is_empty()
            && delta.updates.is_empty()
            && events.is_empty()
        {
            return Ok(());
        }
        let id = self.event_id()?;
        self.snapshot = snapshot;
        self.state = current;
        peer.delta(id, delta, events)
    }

    pub(super) fn send_snapshot(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        let id = self.event_id()?;
        peer.snapshot(id, &self.snapshot)
    }

    pub(super) fn send_end(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        let id = self.event_id()?;
        peer.call(id, "afterGameEnd", &[])
    }

    pub(super) fn event_id(&mut self) -> io::Result<i32> {
        let id = self.next_event_id;
        self.next_event_id = id
            .checked_add(1)
            .ok_or_else(|| invalid("match event ID overflow"))?;
        Ok(id)
    }
}
