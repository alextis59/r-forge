//! Card snapshots inside a wrapped GameEvent, resolved after the client applies its state deltas.
use super::gui::views::{ViewKey, ViewTracker};
use super::{
    JavaString, STREAM_OBJECT,
    event_forwarder::wrapped_event_class,
    invalid,
    object_stream::{self, Record, Value},
    read_array, read_descriptor, read_string, write_descriptor, write_string,
};
use std::io;
use std::sync::Arc;

const EVENT_REF: &str = "forge.gamemodes.net.TrackableSerializer$EventCardRef";
pub(super) const TAPPED_EVENT_CLASS: &str = "forge.game.event.GameEventCardTapped";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CardView {
    pub id: i32,
    pub name: Option<JavaString>,
    pub image_key: Option<JavaString>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    Tapped(bool),
    Phased(bool),
    Sacrificed,
}

impl Change {
    fn class_name(self) -> &'static str {
        match self {
            Self::Tapped(_) => TAPPED_EVENT_CLASS,
            Self::Phased(_) => "forge.game.event.GameEventCardPhased",
            Self::Sacrificed => "forge.game.event.GameEventCardSacrificed",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CardEvent {
    pub change: Change,
    pub card: Option<Arc<CardView>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WrappedEvent(pub Vec<u8>);

impl CardEvent {
    pub(super) fn wrap_tapped(id: i32, tapped: bool) -> io::Result<WrappedEvent> {
        Self {
            change: Change::Tapped(tapped),
            card: Some(Arc::new(CardView {
                id,
                name: None,
                image_key: None,
            })),
        }
        .wrap(&ViewTracker::default())
    }

    pub fn wrap(&self, host: &ViewTracker<CardView>) -> io::Result<WrappedEvent> {
        let mut out = STREAM_OBJECT.to_vec();
        write_descriptor(&mut out, self.change.class_name())?;
        if let Change::Tapped(value) | Change::Phased(value) = self.change {
            out.push(u8::from(value));
        }
        if let Some(card) = &self.card {
            let replaced = host
                .get(ViewKey::Card(card.id))
                .is_some_and(|tracked| !Arc::ptr_eq(&tracked, card));
            out.push(0x73);
            write_descriptor(&mut out, EVENT_REF)?;
            out.extend_from_slice(&card.id.to_be_bytes());
            out.push(u8::from(replaced));
            // Java serialization orders primitive fields first, then object fields by name.
            write_string(&mut out, &card.image_key)?;
            write_string(&mut out, &card.name)?;
        } else {
            out.push(0x70);
        }
        Ok(WrappedEvent(out))
    }
}

impl WrappedEvent {
    pub fn class_name(&self) -> io::Result<String> {
        wrapped_event_class(&self.0)
    }

    /// Decode the event fields without resolving card or player references in a live game.
    pub fn decode_record(&self) -> io::Result<Record> {
        Self::decode_record_bytes(&self.0)
    }

    pub(super) fn decode_record_bytes(bytes: &[u8]) -> io::Result<Record> {
        let object = object_stream::decode(bytes)?;
        let Some(Value::Record(record)) = object.as_deref() else {
            return Err(invalid("expected a wrapped game event record"));
        };
        if !record.is_game_event() {
            return Err(invalid("expected a wrapped game event record"));
        }
        Ok(record.clone())
    }

    pub fn from_record(record: Record) -> io::Result<Self> {
        if !record.is_game_event() {
            return Err(invalid("expected a wrapped game event record"));
        }
        object_stream::encode(&Some(Arc::new(Value::Record(record)))).map(Self)
    }

    pub fn resolve(&self, client: &ViewTracker<CardView>) -> io::Result<CardEvent> {
        Self::resolve_bytes(&self.0, client)
    }

    pub(super) fn resolve_bytes(
        mut input: &[u8],
        client: &ViewTracker<CardView>,
    ) -> io::Result<CardEvent> {
        if read_array::<5>(&mut input)? != STREAM_OBJECT {
            return Err(invalid("expected a wrapped Forge event"));
        }
        let change = match read_descriptor(&mut input)?.as_str() {
            TAPPED_EVENT_CLASS => Change::Tapped(read_array::<1>(&mut input)?[0] != 0),
            "forge.game.event.GameEventCardPhased" => {
                Change::Phased(read_array::<1>(&mut input)?[0] != 0)
            }
            "forge.game.event.GameEventCardSacrificed" => Change::Sacrificed,
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "unsupported wrapped game event",
                ));
            }
        };
        let card = match read_array::<1>(&mut input)? {
            [0x70] => None,
            [0x73] if read_descriptor(&mut input)? == EVENT_REF => {
                let id = i32::from_be_bytes(read_array(&mut input)?);
                let preserve_snapshot = read_array::<1>(&mut input)?[0] != 0;
                let mut handles = vec![None; 4]; // descriptors and instances of the event and card reference
                let image_key = read_string(&mut input, &mut handles)?;
                let name = read_string(&mut input, &mut handles)?;
                let current = if preserve_snapshot {
                    None
                } else {
                    client.get(ViewKey::Card(id))
                };
                Some(current.unwrap_or_else(|| {
                    Arc::new(CardView {
                        id,
                        name,
                        image_key,
                    })
                }))
            }
            _ => return Err(invalid("expected an event card reference")),
        };
        if !input.is_empty() {
            return Err(invalid("trailing bytes in wrapped card event"));
        }
        Ok(CardEvent { change, card })
    }
}
