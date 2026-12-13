use super::{DecodedDelta, DecodedUpdate, DeltaPacket, Properties, PropertyValue, ViewUpdate};
use crate::netplay::{
    invalid,
    object_stream::{self, Class, EnumClass, Object, Value},
};
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::Arc,
};

pub(super) fn decoded(input: &[u8]) -> io::Result<DecodedDelta> {
    let args = object_stream::decode_inline(input, 1, true, "applyDelta")?;
    let Some(Value::Record(record)) = args[0].as_deref() else {
        return Err(invalid("expected a delta packet"));
    };
    if record.class_name() != Class::DeltaPacket.name() {
        return Err(invalid("expected a delta packet record"));
    }
    let Some(Value::Long(sequence)) = record.field("sequenceNumber") else {
        return Err(invalid("expected a delta sequence number"));
    };
    let Some(Value::Integer(checksum)) = record.field("checksum") else {
        return Err(invalid("expected a delta checksum"));
    };
    let checksum_properties = match record.field("checksumProperties") {
        None => None,
        Some(Value::Integers(ordinals)) => Some(ordinals.clone()),
        _ => return Err(invalid("expected checksum property ordinals")),
    };
    let events = match record.field("events") {
        None => None,
        Some(
            Value::List(events)
            | Value::ImmutableList {
                entries: events, ..
            },
        ) => Some(events.clone()),
        _ => return Err(invalid("expected a list of bundled events")),
    };
    let mut shared = HashMap::new();
    let new_objects = updates(record.field("newObjects"), &mut shared)?;
    let updates = updates(record.field("objectDeltas"), &mut shared)?;
    Ok(DecodedDelta {
        sequence: *sequence,
        checksum: *checksum,
        checksum_properties,
        new_objects,
        updates,
        events,
    })
}

type NamedProperties = Arc<[(String, Object)]>;

fn entries(value: Option<&Value>, properties: bool) -> io::Result<&[(Object, Object)]> {
    match value {
        Some(Value::Map(entries) | Value::LinkedMap { entries, .. }) => Ok(entries),
        Some(Value::EnumMap(map)) if properties && map.class == EnumClass::TrackableProperty => {
            Ok(&map.entries)
        }
        Some(Value::EmptyMap) => Ok(&[]),
        _ => Err(invalid("expected a delta map")),
    }
}

fn updates(
    value: Option<&Value>,
    shared: &mut HashMap<*const Value, NamedProperties>,
) -> io::Result<Vec<DecodedUpdate>> {
    let mut seen = HashSet::new();
    entries(value, false)?
        .iter()
        .map(|(key, props)| {
            let Some(Value::Integer(key)) = key.as_deref() else {
                return Err(invalid("expected an integer delta object key"));
            };
            if !seen.insert(*key) {
                return Err(invalid("duplicate delta object key"));
            }
            let props = props
                .as_ref()
                .ok_or_else(|| invalid("missing delta properties"))?;
            let address = Arc::as_ptr(props);
            let properties = if let Some(known) = shared.get(&address) {
                Arc::clone(known)
            } else {
                let mut seen = HashSet::new();
                let named: NamedProperties = entries(Some(props), true)?
                    .iter()
                    .map(|(key, value)| {
                        let Some(Value::Enum(key)) = key.as_deref() else {
                            return Err(invalid("expected a delta property key"));
                        };
                        if key.class != EnumClass::TrackableProperty {
                            return Err(invalid("expected a TrackableProperty enum"));
                        }
                        let name = String::from_utf16(&key.name.0)
                            .map_err(|_| invalid("invalid delta property name"))?;
                        if !seen.insert(name.clone()) {
                            return Err(invalid("duplicate delta property"));
                        }
                        Ok((name, value.clone()))
                    })
                    .collect::<io::Result<_>>()?;
                shared.insert(address, Arc::clone(&named));
                named
            };
            Ok(DecodedUpdate {
                key: *key,
                properties,
            })
        })
        .collect()
}

pub(super) fn packet(input: &[u8]) -> io::Result<DeltaPacket> {
    let delta = decoded(input)?;
    if delta.events.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "delta packet carries bundled events",
        ));
    }
    let mut shared = HashMap::new();
    let new_objects = scalar_updates(delta.new_objects, &mut shared)?;
    let updates = scalar_updates(delta.updates, &mut shared)?;
    Ok(DeltaPacket {
        sequence: delta.sequence,
        checksum: delta.checksum,
        checksum_properties: delta.checksum_properties,
        updates,
        new_objects,
    })
}

fn scalar_updates(
    updates: Vec<DecodedUpdate>,
    shared: &mut HashMap<*const [(String, Object)], Properties>,
) -> io::Result<Vec<ViewUpdate>> {
    updates
        .into_iter()
        .map(|DecodedUpdate { key, properties }| {
            let address = Arc::as_ptr(&properties);
            let scalar = if let Some(known) = shared.get(&address) {
                Arc::clone(known)
            } else {
                let values: Properties = properties
                    .iter()
                    .map(|(name, object)| {
                        let value = match object.as_deref() {
                            None => PropertyValue::Null,
                            Some(Value::Boolean(boolean)) => PropertyValue::Boolean(*boolean),
                            Some(Value::Integer(integer)) => PropertyValue::Integer(*integer),
                            Some(Value::Long(integer)) => PropertyValue::Long(*integer),
                            Some(Value::Text(text)) => PropertyValue::Text(text.clone()),
                            _ => {
                                return Err(io::Error::new(
                                    io::ErrorKind::Unsupported,
                                    "non-scalar delta property",
                                ));
                            }
                        };
                        Ok((name.clone(), value))
                    })
                    .collect::<io::Result<_>>()?;
                shared.insert(address, Arc::clone(&values));
                values
            };
            Ok(ViewUpdate {
                key,
                properties: scalar,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netplay::{BASE_HANDLE, write_descriptor};

    #[test]
    fn delta_inspection_checks_boundaries_and_reference_types() {
        let mut bytes = vec![0x73];
        write_descriptor(&mut bytes, Class::DeltaPacket.name()).unwrap();
        bytes.extend([0; 12]); // checksum and sequence
        bytes.extend([0x70, 0x70, 0x73]); // no checksum sample or events, then a map
        write_descriptor(&mut bytes, Class::EmptyMap.name()).unwrap();
        bytes.push(0x71);
        bytes.extend((BASE_HANDLE + 11).to_be_bytes());
        assert_eq!(packet(&bytes).unwrap().approximate_size(), 12);
        for end in 0..bytes.len() {
            assert!(packet(&bytes[..end]).is_err());
        }
        let last = bytes.len() - 1;
        bytes[last] = 3; // a class descriptor from the enclosing GUI message
        assert_eq!(
            packet(&bytes).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );

        bytes.clear();
        bytes.push(0x73);
        write_descriptor(&mut bytes, Class::DeltaPacket.name()).unwrap();
        bytes.extend([0; 12]);
        bytes.push(0x75);
        write_descriptor(&mut bytes, "[I").unwrap();
        bytes.extend(u32::MAX.to_be_bytes());
        assert_eq!(
            packet(&bytes).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
