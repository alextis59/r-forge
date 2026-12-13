//! Derive a wire delta from consecutive views of a match.
use super::{
    CombatBand, DecodedDelta, DecodedUpdate, DeltaKey, DeltaState, GuiEvent, StateProperty,
    checksum::property_name, state::Properties,
};
use crate::netplay::{
    invalid,
    object_stream::{Class, Object, Value, wire_record},
};
use std::{io, sync::Arc};

#[derive(Clone, Copy, Debug)]
pub enum DeltaChecksum<'a> {
    /// Use with a receiver configured for Forge's stable checksum mode.
    Stable,
    Sampled(&'a [i32]),
}

impl GuiEvent {
    /// Encode property changes between two states at consecutive sequences of the same game.
    /// A receiver must already have the previous state. Removed views become unreachable
    /// through changed properties. If an ID reappears, its view is sent in full.
    pub fn with_state_diff(
        id: i32,
        previous: &DeltaState,
        current: &DeltaState,
        checksum: Option<DeltaChecksum<'_>>,
    ) -> io::Result<Self> {
        let delta = compare(previous, current, checksum)?;
        Self::with_delta(id, &delta)
    }
}

pub(in crate::netplay) fn compare(
    previous: &DeltaState,
    current: &DeltaState,
    checksum: Option<DeltaChecksum<'_>>,
) -> io::Result<DecodedDelta> {
    if current.game_key().is_none() || current.game_key() != previous.game_key() {
        return Err(invalid("state delta requires the same initialized game"));
    }
    if current.sequence() < 0 || previous.sequence().checked_add(1) != Some(current.sequence()) {
        return Err(invalid("state delta requires consecutive sequences"));
    }
    let (checksum, checksum_properties) = match checksum {
        None => (0, None),
        Some(DeltaChecksum::Stable) => (current.stable_checksum()?, Some(Vec::new())),
        Some(DeltaChecksum::Sampled(ordinals)) => {
            (current.sampled_checksum(ordinals)?, Some(ordinals.to_vec()))
        }
    };
    let mut new_objects = Vec::new();
    let mut updates = Vec::new();
    for (&key, after) in &current.objects {
        let before = previous.properties(key);
        let properties = changes(before, after)?;
        if before.is_none() || !properties.is_empty() {
            let update = DecodedUpdate {
                key: key.to_wire()?,
                properties: properties.into(),
            };
            match before {
                Some(_) => updates.push(update),
                None => new_objects.push(update),
            }
        }
    }
    // Composite tags put cards before their card states. Order both tables for deterministic frames.
    new_objects.sort_unstable_by_key(|update| update.key);
    updates.sort_unstable_by_key(|update| update.key);
    Ok(DecodedDelta {
        sequence: current.sequence(),
        checksum,
        checksum_properties,
        new_objects,
        updates,
        events: None,
    })
}

fn changes(before: Option<&Properties>, after: &Properties) -> io::Result<Vec<(String, Object)>> {
    if !after.other.is_empty() || before.is_some_and(|properties| !properties.other.is_empty()) {
        return Err(invalid("unknown property in state delta"));
    }
    let mut changed = Vec::new();
    for (ordinal, property) in &after.known {
        let prior = before.and_then(|before| before.by_ordinal(*ordinal));
        if prior.is_none_or(|prior| prior.value != property.value) {
            changed.push((*ordinal, Some(&property.value)));
        }
    }
    if let Some(before) = before {
        for (ordinal, _) in &before.known {
            if after.by_ordinal(*ordinal).is_none() {
                changed.push((*ordinal, None));
            }
        }
    }
    changed.sort_unstable_by_key(|&(ordinal, _)| ordinal);
    changed
        .into_iter()
        .map(|(ordinal, value)| {
            let name = property_name(ordinal);
            Ok((name.to_owned(), encode_property(name, value)?))
        })
        .collect()
}

fn object(value: Value) -> Object {
    Some(Arc::new(value))
}

fn encode_property(name: &str, value: Option<&StateProperty>) -> io::Result<Object> {
    use StateProperty::{Collection, Combat, Data, Reference};
    match value {
        None => Ok(None),
        Some(Data(data)) => Ok(Some(Arc::clone(data))),
        Some(Reference(DeltaKey::CardState { ordinal, .. })) => {
            Ok(object(Value::Integer(i32::from(*ordinal))))
        }
        Some(Reference(key)) if name == "EntityAttachedTo" => entity(*key),
        Some(Reference(key)) => Ok(object(Value::Integer(key.id()))),
        Some(Collection(keys)) => Ok(ids(keys)),
        Some(Combat(bands)) => combat(bands),
    }
}

fn ids(keys: &[DeltaKey]) -> Object {
    object(Value::List(
        keys.iter()
            .map(|key| object(Value::Integer(key.id())))
            .collect(),
    ))
}

fn entity(key: DeltaKey) -> io::Result<Object> {
    let tag = match key {
        DeltaKey::Card(_) => 0,
        DeltaKey::Player(_) => 1,
        _ => return Err(invalid("invalid game entity in state delta")),
    };
    Ok(object(Value::Integers(vec![tag, key.id()])))
}

fn combat(bands: &[CombatBand]) -> io::Result<Object> {
    let mut attackers = Vec::with_capacity(bands.len());
    let mut blockers = Vec::with_capacity(bands.len());
    let mut defenders = Vec::with_capacity(bands.len());
    let mut planned = Vec::with_capacity(bands.len());
    for band in bands {
        attackers.push(ids(&band.attackers));
        blockers.push(
            (!band.blockers.is_empty())
                .then(|| ids(&band.blockers))
                .flatten(),
        );
        defenders.push(entity(band.defender)?);
        planned.push(
            (!band.planned_blockers.is_empty())
                .then(|| ids(&band.planned_blockers))
                .flatten(),
        );
    }
    Ok(wire_record(
        Class::CombatData,
        [attackers, blockers, defenders, planned]
            .into_iter()
            .map(|entries| object(Value::List(entries)))
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netplay::{Event, read_wire};

    fn snapshot_at(sequence: i64) -> DeltaState {
        let frame = include_bytes!("../../../../fixtures/netplay/resume.wire");
        let Some(Event::Gui(event)) = read_wire(&mut frame.as_slice(), frame.len()).unwrap() else {
            panic!("expected a Java snapshot");
        };
        let mut snapshot = event.game_snapshot().unwrap();
        snapshot.sequence = sequence;
        DeltaState::from_snapshot(snapshot).unwrap()
    }

    #[test]
    fn unchanged_views_advance_the_sequence_without_sending_properties() {
        let mut previous = snapshot_at(2);
        let current = snapshot_at(3);
        assert!(GuiEvent::with_state_diff(0, &current, &previous, None).is_err());
        assert!(GuiEvent::with_state_diff(0, &previous, &snapshot_at(4), None).is_err());
        let call = GuiEvent::with_state_diff(0, &previous, &current, None).unwrap();
        let delta = call.decoded_delta().unwrap();
        assert!(delta.new_objects.is_empty() && delta.updates.is_empty());
        assert!(delta.checksum_properties.is_none());
        assert_eq!(previous.apply(&delta).unwrap(), 0);
        assert_eq!(previous.sequence(), 3);
    }
}
