//! Delta packets and their embedded event stream.
mod card_detail;
mod checksum;
mod diff;
mod read;
mod state;
mod write;

use super::{Arguments, GuiEvent, InlineArguments, OBJECT_ARRAY};
use crate::netplay::{
    JavaString,
    card_events::WrappedEvent,
    event_forwarder::wrapped_event_class,
    invalid,
    object_stream::{Class, Object, Record, Value, wire_record},
};
pub(in crate::netplay) use checksum::property_ordinal;
pub use checksum::{ChecksumMode, ChecksumStatus};
pub use diff::DeltaChecksum;
pub(in crate::netplay) use diff::compare;
pub use state::{CombatBand, DeltaKey, DeltaState, StateProperty};
use std::io;
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PropertyValue {
    Null,
    Boolean(bool),
    Integer(i32),
    Long(i64),
    Text(JavaString),
}

/// Properties in the order they were sent. References to a map share its storage.
pub type Properties = Arc<[(String, PropertyValue)]>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ViewUpdate {
    pub key: i32,
    pub properties: Properties,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeltaPacket {
    pub sequence: i64,
    pub checksum: i32,
    pub checksum_properties: Option<Vec<i32>>,
    pub updates: Vec<ViewUpdate>,
    /// Java transmits new objects parent-first, so preserve the original order.
    pub new_objects: Vec<ViewUpdate>,
}

#[derive(Clone, Debug)]
pub struct DecodedUpdate {
    pub key: i32,
    /// Ordered network values keyed by their pinned TrackableProperty names.
    pub properties: Arc<[(String, Object)]>,
}

#[derive(Clone, Debug)]
pub struct DecodedDelta {
    pub sequence: i64,
    pub checksum: i32,
    pub checksum_properties: Option<Vec<i32>>,
    pub new_objects: Vec<DecodedUpdate>,
    pub updates: Vec<DecodedUpdate>,
    /// The Java encoder wraps each event in its own object stream.
    pub events: Option<Vec<Object>>,
}

impl DecodedDelta {
    pub fn approximate_size(&self) -> u64 {
        estimate_size(
            self.checksum_properties.as_deref(),
            self.updates
                .iter()
                .chain(&self.new_objects)
                .map(|update| update.properties.len()),
        )
    }

    /// Return the class names of the serialized events in delivery order.
    pub fn event_classes(&self) -> io::Result<Vec<String>> {
        self.event_payloads()
            .map(|event| wrapped_event_class(event?))
            .collect()
    }

    /// Decode bundled event records in delivery order with their references intact.
    pub fn event_records(&self) -> impl Iterator<Item = io::Result<Record>> {
        self.event_payloads()
            .map(|payload| WrappedEvent::decode_record_bytes(payload?))
    }

    pub(in crate::netplay) fn event_payloads(&self) -> impl Iterator<Item = io::Result<&[u8]>> {
        self.events.iter().flatten().map(|event| {
            let Some(Value::Record(record)) = event.as_deref() else {
                return Err(invalid("expected a wrapped delta event"));
            };
            if record.class_name() != Class::WrappedEvent.name() {
                return Err(invalid("expected a wrapped delta event record"));
            }
            let Some(Value::Bytes(payload)) = record.field("data") else {
                return Err(invalid("expected a wrapped delta event payload"));
            };
            Ok(payload.as_slice())
        })
    }

    pub(in crate::netplay) fn append_events(
        &mut self,
        events: impl Iterator<Item = io::Result<WrappedEvent>>,
    ) -> io::Result<()> {
        for event in events {
            let event = event?;
            event.class_name()?;
            self.events.get_or_insert_with(Vec::new).push(wire_record(
                Class::WrappedEvent,
                vec![Some(Arc::new(Value::Bytes(event.0)))],
            ));
        }
        Ok(())
    }
}

impl DeltaPacket {
    /// Estimate state size using the original monitor's per-property formula.
    /// The estimate excludes transport framing, compression and bundled events.
    pub fn approximate_size(&self) -> u64 {
        estimate_size(
            self.checksum_properties.as_deref(),
            self.updates
                .iter()
                .chain(&self.new_objects)
                .map(|update| update.properties.len()),
        )
    }
}

fn estimate_size(ordinals: Option<&[i32]>, property_counts: impl Iterator<Item = usize>) -> u64 {
    let header = 12 + ordinals.map_or(0, |ordinals| 4 + ordinals.len() as u64 * 4);
    property_counts.fold(header, |size, count| size + 4 + count as u64 * 50)
}

impl GuiEvent {
    /// Encode a batch of standalone Forge object streams as an events-only delta.
    pub fn with_event_batch(id: i32, events: Vec<WrappedEvent>) -> io::Result<Self> {
        if events.is_empty() {
            return Err(invalid("expected a nonempty event batch"));
        }
        let mut delta = DecodedDelta {
            sequence: -1,
            checksum: 0,
            checksum_properties: None,
            new_objects: Vec::new(),
            updates: Vec::new(),
            events: None,
        };
        delta.append_events(events.into_iter().map(Ok))?;
        Self::with_delta(id, &delta)
    }

    /// Build an applyDelta call from ordered changes, including shared property maps.
    pub fn with_delta(id: i32, delta: &DecodedDelta) -> io::Result<Self> {
        let packet = write::packet(delta)?;
        Ok(Self {
            id,
            method: "applyDelta".into(),
            arguments: Arguments::Inline(InlineArguments::from_objects(&[packet])?),
        })
    }

    /// Decode scalar and structured properties as well as serialized bundled events.
    pub fn decoded_delta(&self) -> io::Result<DecodedDelta> {
        read::decoded(self.delta_elements()?)
    }

    /// Decode scalar updates from a state-only applyDelta call.
    /// The existing replay codec retains the original arguments for other packet shapes.
    pub fn delta_packet(&self) -> io::Result<DeltaPacket> {
        read::packet(self.delta_elements()?)
    }

    fn delta_elements(&self) -> io::Result<&[u8]> {
        let Arguments::Inline(args) = &self.arguments else {
            return Err(invalid("expected inline delta arguments"));
        };
        if self.method != "applyDelta" || args.count != 1 || args.array_class != OBJECT_ARRAY {
            return Err(invalid("expected one delta packet argument"));
        }
        Ok(&args.elements)
    }
}
