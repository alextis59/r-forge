use super::{DecodedDelta, DecodedUpdate, checksum::property_ordinal};
use crate::netplay::{
    JavaString, invalid,
    object_stream::{Class, EnumClass, EnumMap, EnumValue, Object, Value, wire_record},
};
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::Arc,
};

fn object(value: Value) -> Object {
    Some(Arc::new(value))
}

type PropertyMap = [(String, Object)];

#[derive(Default)]
struct MapWriter {
    names: HashMap<usize, Arc<Value>>,
    maps: HashMap<*const PropertyMap, Arc<Value>>,
}

impl MapWriter {
    fn updates(&mut self, updates: &[DecodedUpdate]) -> io::Result<Object> {
        if updates.is_empty() {
            return Ok(object(Value::EmptyMap));
        }
        let mut keys = HashSet::new();
        let mut entries = Vec::with_capacity(updates.len());
        for update in updates {
            if !keys.insert(update.key) {
                return Err(invalid("duplicate delta object key"));
            }
            let address = Arc::as_ptr(&update.properties);
            let properties = if let Some(value) = self.maps.get(&address) {
                Arc::clone(value)
            } else {
                let value = self.properties(&update.properties)?;
                self.maps.insert(address, Arc::clone(&value));
                value
            };
            entries.push((object(Value::Integer(update.key)), Some(properties)));
        }
        Ok(object(Value::LinkedMap {
            entries,
            access_order: false,
        }))
    }

    fn properties(&mut self, properties: &PropertyMap) -> io::Result<Arc<Value>> {
        if properties.is_empty() {
            return Ok(Arc::new(Value::EmptyMap));
        }
        let mut ordinals = HashSet::new();
        let mut previous = None;
        let mut enum_order = true;
        let mut entries = Vec::with_capacity(properties.len());
        for (name, value) in properties {
            let ordinal =
                property_ordinal(name).ok_or_else(|| invalid("unknown delta property name"))?;
            if !ordinals.insert(ordinal) {
                return Err(invalid("duplicate delta property"));
            }
            enum_order &= previous.is_none_or(|previous| previous < ordinal);
            previous = Some(ordinal);
            let name = self.names.entry(ordinal).or_insert_with(|| {
                Arc::new(Value::Enum(EnumValue {
                    class: EnumClass::TrackableProperty,
                    name: JavaString::from(name.as_str()),
                }))
            });
            entries.push((Some(Arc::clone(name)), value.clone()));
        }
        Ok(Arc::new(if enum_order {
            Value::EnumMap(EnumMap {
                class: EnumClass::TrackableProperty,
                entries,
            })
        } else {
            // EnumMap always iterates in ordinal order on the Java receiver.
            Value::LinkedMap {
                entries,
                access_order: false,
            }
        }))
    }
}

pub(super) fn packet(delta: &DecodedDelta) -> io::Result<Object> {
    let mut maps = MapWriter::default();
    let created = maps.updates(&delta.new_objects)?;
    let updates = maps.updates(&delta.updates)?;
    let sample = delta
        .checksum_properties
        .as_ref()
        .and_then(|sample| object(Value::Integers(sample.clone())));
    let events = delta
        .events
        .as_ref()
        .and_then(|events| object(Value::List(events.clone())));
    Ok(wire_record(
        Class::DeltaPacket,
        vec![
            object(Value::Integer(delta.checksum)),
            object(Value::Long(delta.sequence)),
            sample,
            events,
            created,
            updates,
        ],
    ))
}
