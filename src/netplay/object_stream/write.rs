use super::{
    ARRAY, BLOCK, CLASS, CLASS_OBJECT, CardState, Class, END_BLOCK, ENUM, EnumClass, EnumMap,
    HEADER, MAX_DEPTH, MAX_REFERENCES, NULL, OBJECT, Object, REFERENCE, Record, TrackableFields,
    TrackedView, Value, records::Field,
};
use crate::netplay::{BASE_HANDLE, JavaString, MAX_ARRAY, MAX_PAYLOAD, invalid, write_string};
use std::{collections::HashMap, io, sync::Arc};

struct Writer {
    output: Vec<u8>,
    classes: HashMap<Class, u32>,
    class_objects: HashMap<Class, u32>,
    values: HashMap<*const Value, u32>,
    next_handle: u32,
    references: usize,
    cards: Vec<(u32, i32)>,
}

pub(super) fn root(object: &Object) -> io::Result<Vec<u8>> {
    let mut writer = Writer::new(0);
    writer.output.extend_from_slice(&HEADER);
    writer.value(object, 1)?;
    Ok(writer.output)
}

pub(in crate::netplay) fn reply_field(object: &Object) -> io::Result<Vec<u8>> {
    let mut writer = Writer::new(2);
    writer.value(object, 2)?;
    Ok(writer.output)
}

pub(in crate::netplay) fn inline(objects: &[Object]) -> io::Result<Vec<u8>> {
    let mut writer = Writer::new(8);
    // The enclosing GuiEvent always writes an Object[] descriptor at handle 6.
    writer.classes.insert(Class::Array, BASE_HANDLE + 6);
    writer.classes.insert(Class::Enum, BASE_HANDLE + 3);
    writer.values(objects, 2)?;
    Ok(writer.output)
}

impl Writer {
    fn new(reserved: u32) -> Self {
        Self {
            output: Vec::new(),
            classes: HashMap::new(),
            class_objects: HashMap::new(),
            values: HashMap::new(),
            next_handle: BASE_HANDLE + reserved,
            references: reserved as usize,
            cards: Vec::new(),
        }
    }

    fn count_reference(&mut self) -> io::Result<()> {
        self.references += 1;
        if self.references > MAX_REFERENCES {
            return Err(invalid("object stream exceeds reference limit"));
        }
        Ok(())
    }

    fn new_handle(&mut self) -> u32 {
        let current = self.next_handle;
        self.next_handle += 1;
        current
    }

    fn reference(&mut self, id: u32) {
        self.output.push(REFERENCE);
        self.output.extend_from_slice(&id.to_be_bytes());
    }

    fn ensure_space(&self, bytes: usize) -> io::Result<()> {
        if bytes > MAX_PAYLOAD.saturating_sub(self.output.len()) {
            return Err(invalid("object stream exceeds size limit"));
        }
        Ok(())
    }

    fn class(&mut self, class: Class) -> io::Result<()> {
        self.count_reference()?;
        if let Some(&known) = self.classes.get(&class) {
            self.reference(known);
            return Ok(());
        }
        self.output.extend_from_slice(&[CLASS, 1]);
        JavaString::from(class.name()).write_short(&mut self.output)?;
        let handle = self.new_handle();
        self.classes.insert(class, handle);
        self.output.push(END_BLOCK);
        if let Some(parent) = class.parent() {
            self.class(parent)?;
        } else {
            self.output.push(NULL);
        }
        Ok(())
    }

    fn value(&mut self, object: &Object, depth: usize) -> io::Result<()> {
        if depth > MAX_DEPTH {
            return Err(invalid("object stream exceeds depth limit"));
        }
        self.count_reference()?;
        self.ensure_space(1)?;
        let Some(object) = object else {
            self.output.push(NULL);
            return Ok(());
        };
        let pointer = Arc::as_ptr(object);
        if let Some(&known) = self.values.get(&pointer) {
            self.ensure_space(5)?;
            self.reference(known);
            return Ok(());
        }
        let class = match object.as_ref() {
            Value::Text(value) => {
                write_string(&mut self.output, &Some(value.clone()))?;
                let handle = self.new_handle();
                self.values.insert(pointer, handle);
                return Ok(());
            }
            Value::Boolean(_) => Class::Boolean,
            Value::Integer(_) => Class::Integer,
            Value::Byte(_) => Class::Byte,
            Value::Long(_) => Class::Long,
            Value::FloatBits(_) => Class::Float,
            Value::Bytes(_) => Class::Bytes,
            Value::Integers(_) => Class::Integers,
            Value::Array(_) => Class::Array,
            Value::EnumArray(_) => Class::EnumArray,
            Value::SegmentArray(_) => Class::SegmentArray,
            Value::List(_) => Class::List,
            Value::ImmutableList { .. } => Class::CollectionProxy,
            Value::Map(_) => Class::Map,
            Value::CompactMap(_) => Class::CompactMap,
            Value::LinkedMap { .. } => Class::LinkedMap,
            Value::ConcurrentMap { .. } => Class::ConcurrentMap,
            Value::EmptyMap => Class::EmptyMap,
            Value::SetMultimap { .. } => Class::SetMultimap,
            Value::HashMultimap(_) => Class::HashMultimap,
            Value::Multiset(_) => Class::HashMultiset,
            Value::Enum(value) => value.class.class(),
            Value::EnumType(class) => return self.enum_class_object(class.class()),
            Value::EnumMap(_) => Class::EnumMap,
            Value::TrackableCollection(_) => Class::TrackableCollection,
            Value::FCollection(_) => Class::FCollection,
            Value::TrackedView(view) => match view.as_ref() {
                TrackedView::Card { .. } => Class::CardView,
                TrackedView::Player(_) => Class::PlayerView,
            },
            Value::CardState(_) => Class::CardState,
            Value::GameView(_) => Class::GameView,
            Value::CombatView(_) => Class::CombatView,
            Value::StackItem(_) => Class::StackItem,
            Value::SpellAbility(_) => Class::SpellAbility,
            Value::Set { ordered, .. } => {
                if *ordered {
                    Class::LinkedHashSet
                } else {
                    Class::HashSet
                }
            }
            Value::CompactSet { ordered: true, .. } => Class::CompactLinkedSet,
            Value::CompactSet { ordered: false, .. } => Class::CompactSet,
            Value::Record(record) => record.class,
            Value::Reference(reference) => {
                let target = reference
                    .target()
                    .ok_or_else(|| invalid("object reference target has expired"))?;
                if let Some(&known) = self.values.get(&Arc::as_ptr(&target)) {
                    self.ensure_space(5)?;
                    self.reference(known);
                    return Ok(());
                }
                return self.value(&Some(target), depth + 1);
            }
        };
        self.output.push(match object.as_ref() {
            Value::Enum(_) => ENUM,
            _ if class.is_array() => ARRAY,
            _ => OBJECT,
        });
        self.class(class)?;
        let handle = self.new_handle();
        self.values.insert(pointer, handle);
        self.contents(object, depth, handle)?;
        self.ensure_space(0)
    }

    fn count(&mut self, count: usize) -> io::Result<()> {
        if count > MAX_ARRAY {
            return Err(invalid("object stream exceeds array length limit"));
        }
        self.output.extend_from_slice(&(count as u32).to_be_bytes());
        Ok(())
    }

    fn values(&mut self, values: &[Object], depth: usize) -> io::Result<()> {
        for value in values {
            self.value(value, depth)?;
        }
        Ok(())
    }

    fn contents(&mut self, object: &Value, depth: usize, handle: u32) -> io::Result<()> {
        match object {
            Value::Text(_) | Value::EnumType(_) | Value::Reference(_) => {
                unreachable!("value has a dedicated stream token")
            }
            Value::Boolean(value) => self.output.push(u8::from(*value)),
            Value::Integer(value) => self.output.extend_from_slice(&value.to_be_bytes()),
            Value::Byte(value) => self.output.push(*value as u8),
            Value::Long(value) => self.output.extend_from_slice(&value.to_be_bytes()),
            Value::FloatBits(bits) => self.output.extend_from_slice(&bits.to_be_bytes()),
            Value::Bytes(bytes) => {
                self.count(bytes.len())?;
                self.ensure_space(bytes.len())?;
                self.output.extend_from_slice(bytes);
            }
            Value::Integers(values) => {
                self.count(values.len())?;
                self.ensure_space(values.len() * 4)?;
                for value in values {
                    self.output.extend_from_slice(&value.to_be_bytes());
                }
            }
            Value::Array(values) => {
                self.count(values.len())?;
                self.values(values, depth + 1)?;
            }
            Value::EnumArray(values) => {
                if values
                    .iter()
                    .any(|value| !matches!(value.as_deref(), None | Some(Value::Enum(_))))
                {
                    return Err(invalid("expected enum array entries"));
                }
                self.count(values.len())?;
                self.values(values, depth + 1)?;
            }
            Value::SegmentArray(values) => {
                if values.iter().flatten().any(|value| {
                    !matches!(value.as_ref(), Value::Record(record) if record.class == Class::ConcurrentMapSegment)
                }) {
                    return Err(invalid("expected concurrent map segment entries"));
                }
                self.count(values.len())?;
                self.values(values, depth + 1)?;
            }
            Value::List(values) => {
                self.count(values.len())?;
                self.output.extend_from_slice(&[BLOCK, 4]);
                self.count(values.len())?;
                self.values(values, depth + 1)?;
                self.output.push(END_BLOCK);
            }
            Value::ImmutableList {
                permits_null,
                entries,
            } => {
                if !*permits_null && entries.iter().any(Option::is_none) {
                    return Err(invalid("immutable list contains an unexpected null"));
                }
                let tag = if *permits_null { 4_i32 } else { 1_i32 };
                self.output.extend_from_slice(&tag.to_be_bytes());
                self.output.extend_from_slice(&[BLOCK, 4]);
                self.count(entries.len())?;
                self.values(entries, depth + 1)?;
                self.output.push(END_BLOCK);
            }
            Value::Map(entries) => self.map(entries, depth)?,
            Value::CompactMap(entries) => {
                self.output.extend_from_slice(&[BLOCK, 4]);
                self.map_entries(entries, depth)?;
            }
            Value::LinkedMap {
                entries,
                access_order,
            } => {
                self.map(entries, depth)?;
                self.output.push(u8::from(*access_order));
            }
            Value::ConcurrentMap {
                segment_mask,
                segment_shift,
                segments,
                entries,
            } => {
                if !matches!(segments.as_deref(), None | Some(Value::SegmentArray(_))) {
                    return Err(invalid("expected a concurrent map segment array"));
                }
                if entries.len() > MAX_ARRAY {
                    return Err(invalid("object stream exceeds map length limit"));
                }
                self.output.extend_from_slice(&segment_mask.to_be_bytes());
                self.output.extend_from_slice(&segment_shift.to_be_bytes());
                self.value(segments, depth + 1)?;
                for (key, value) in entries {
                    if key.is_none() || value.is_none() {
                        return Err(invalid("invalid concurrent map entry"));
                    }
                    self.value(key, depth + 1)?;
                    self.value(value, depth + 1)?;
                }
                self.output.extend_from_slice(&[NULL, NULL, END_BLOCK]);
            }
            Value::EmptyMap => {}
            Value::SetMultimap {
                factory,
                backing_map,
            } => {
                self.value(factory, depth + 1)?;
                self.value(backing_map, depth + 1)?;
                self.output.push(END_BLOCK);
            }
            Value::HashMultimap(entries) => {
                self.output.extend_from_slice(&[BLOCK, 4]);
                self.count(entries.len())?;
                for (key, values) in entries {
                    if values.is_empty() {
                        return Err(invalid("empty hash multimap entry"));
                    }
                    self.value(key, depth + 1)?;
                    self.output.extend_from_slice(&[BLOCK, 4]);
                    self.count(values.len())?;
                    self.values(values, depth + 1)?;
                }
                self.output.push(END_BLOCK);
            }
            Value::Multiset(entries) => {
                self.output.extend_from_slice(&[BLOCK, 4]);
                self.count(entries.len())?;
                for (value, multiplicity) in entries {
                    if *multiplicity <= 0 {
                        return Err(invalid("invalid multiset multiplicity"));
                    }
                    self.value(value, depth + 1)?;
                    self.ensure_space(6)?;
                    self.output.extend_from_slice(&[BLOCK, 4]);
                    self.output.extend_from_slice(&multiplicity.to_be_bytes());
                }
                self.output.push(END_BLOCK);
            }
            Value::Enum(value) => self.text(&Some(value.name.clone()), depth + 1)?,
            Value::EnumMap(map) => self.enum_map(map, depth)?,
            Value::TrackableCollection(list) | Value::FCollection(list) => {
                if !matches!(list.as_deref(), Some(Value::List(_))) {
                    return Err(invalid(
                        "expected a backing list for the trackable collection",
                    ));
                }
                self.value(list, depth + 1)?;
            }
            Value::TrackedView(view) => match view.as_ref() {
                TrackedView::Card { fields, zone_text } => {
                    self.cards.push((handle, fields.id));
                    let result = self.trackable_fields(fields, depth);
                    self.cards.pop();
                    result?;
                    self.text(zone_text, depth + 1)?;
                }
                TrackedView::Player(fields) => self.trackable_fields(fields, depth)?,
            },
            Value::CardState(state) => self.card_state(state, depth)?,
            Value::GameView(fields)
            | Value::CombatView(fields)
            | Value::StackItem(fields)
            | Value::SpellAbility(fields) => self.trackable_fields(fields, depth)?,
            Value::Set { entries, .. } => self.set(entries, depth)?,
            Value::CompactSet { entries, .. } => {
                self.output.extend_from_slice(&[BLOCK, 4]);
                self.count(entries.len())?;
                self.values(entries, depth + 1)?;
                self.output.push(END_BLOCK);
            }
            Value::Record(record) => self.record(record, depth)?,
        }
        Ok(())
    }

    fn text(&mut self, value: &Option<JavaString>, depth: usize) -> io::Result<()> {
        if depth > MAX_DEPTH {
            return Err(invalid("object stream exceeds depth limit"));
        }
        self.count_reference()?;
        write_string(&mut self.output, value)?;
        if value.is_some() {
            self.new_handle();
        }
        Ok(())
    }

    fn enum_class_object(&mut self, class: Class) -> io::Result<()> {
        if let Some(&known) = self.class_objects.get(&class) {
            self.reference(known);
        } else {
            self.output.push(CLASS_OBJECT);
            self.class(class)?;
            let handle = self.new_handle();
            self.class_objects.insert(class, handle);
        }
        Ok(())
    }

    fn enum_map(&mut self, map: &EnumMap, depth: usize) -> io::Result<()> {
        self.count_reference()?;
        self.enum_class_object(map.class.class())?;
        self.output.extend_from_slice(&[BLOCK, 4]);
        self.count(map.entries.len())?;
        for (key, value) in &map.entries {
            if !map.class.matches(key) {
                return Err(invalid("EnumMap key has the wrong type"));
            }
            self.value(key, depth + 1)?;
            self.value(value, depth + 1)?;
        }
        self.output.push(END_BLOCK);
        Ok(())
    }

    fn trackable_fields(&mut self, fields: &TrackableFields, depth: usize) -> io::Result<()> {
        if !matches!(fields.properties.as_deref(), Some(Value::EnumMap(map)) if map.class == EnumClass::TrackableProperty)
        {
            return Err(invalid("expected a trackable property map"));
        }
        self.output.push(u8::from(fields.copying_properties));
        self.output.extend_from_slice(&fields.id.to_be_bytes());
        self.output.extend_from_slice(&fields.version.to_be_bytes());
        self.value(&fields.properties, depth + 1)
    }

    fn card_state(&mut self, state: &CardState, depth: usize) -> io::Result<()> {
        let Some(&(owner, id)) = self.cards.last() else {
            return Err(invalid("card state has no enclosing card view"));
        };
        if id != state.fields.id || !EnumClass::CardStateName.matches(&state.state) {
            return Err(invalid("card state does not match its enclosing view"));
        }
        self.trackable_fields(&state.fields, depth)?;
        self.output
            .extend_from_slice(&state.foil_index.to_be_bytes());
        self.value(&state.state, depth + 1)?;
        self.count_reference()?;
        self.reference(owner);
        Ok(())
    }

    fn map(&mut self, entries: &[(Object, Object)], depth: usize) -> io::Result<()> {
        if entries.len() > MAX_ARRAY {
            return Err(invalid("object stream exceeds array length limit"));
        }
        let capacity = ((entries.len() * 4).div_ceil(3))
            .next_power_of_two()
            .max(16) as u32;
        self.output.extend_from_slice(&0.75f32.to_be_bytes());
        self.output
            .extend_from_slice(&(capacity * 3 / 4).to_be_bytes());
        self.output.extend_from_slice(&[BLOCK, 8]);
        self.output.extend_from_slice(&capacity.to_be_bytes());
        self.map_entries(entries, depth)
    }

    fn map_entries(&mut self, entries: &[(Object, Object)], depth: usize) -> io::Result<()> {
        self.count(entries.len())?;
        for (key, value) in entries {
            self.value(key, depth + 1)?;
            self.value(value, depth + 1)?;
        }
        self.output.push(END_BLOCK);
        Ok(())
    }

    fn set(&mut self, entries: &[Object], depth: usize) -> io::Result<()> {
        if entries.len() > MAX_ARRAY {
            return Err(invalid("object stream exceeds array length limit"));
        }
        let capacity = ((entries.len() * 4).div_ceil(3))
            .next_power_of_two()
            .max(16) as u32;
        self.output.extend_from_slice(&[BLOCK, 12]);
        self.output.extend_from_slice(&capacity.to_be_bytes());
        self.output.extend_from_slice(&0.75f32.to_be_bytes());
        self.count(entries.len())?;
        self.values(entries, depth + 1)?;
        self.output.push(END_BLOCK);
        Ok(())
    }

    fn record(&mut self, record: &Record, depth: usize) -> io::Result<()> {
        let fields = record
            .class
            .fields()
            .ok_or_else(|| invalid("unexpected record class"))?;
        if fields.len() != record.fields.len() {
            return Err(invalid("incorrect record field count"));
        }
        for ((_, kind), value) in fields.iter().zip(&record.fields) {
            match (kind, value.as_deref()) {
                (Field::Boolean, Some(Value::Boolean(boolean))) => {
                    self.output.push(u8::from(*boolean))
                }
                (Field::Byte, Some(Value::Byte(number))) => self.output.push(*number as u8),
                (Field::Integer, Some(Value::Integer(number))) => {
                    self.output.extend_from_slice(&number.to_be_bytes())
                }
                (Field::Float, Some(Value::FloatBits(bits))) => {
                    self.output.extend_from_slice(&bits.to_be_bytes());
                }
                (Field::Long, Some(Value::Long(number))) => {
                    self.output.extend_from_slice(&number.to_be_bytes())
                }
                (Field::Object, _) => self.value(value, depth + 1)?,
                _ => return Err(invalid("incorrect primitive field in wire record")),
            }
        }
        Ok(())
    }
}
