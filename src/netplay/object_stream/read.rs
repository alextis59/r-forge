use super::{
    ARRAY, BLOCK, CLASS, CLASS_OBJECT, CardState, Class, END_BLOCK, ENUM, EnumClass, EnumMap,
    EnumValue, LONG_STRING, MAX_DEPTH, MAX_REFERENCES, NULL, OBJECT, Object, ObjectReference,
    PROXY, REFERENCE, Record, STRING, TrackableFields, TrackedView, Value, records::Field,
};
use crate::netplay::{
    BASE_HANDLE, JavaString, MAX_ARRAY, invalid, read_array, read_new_string, read_thin_name,
};
use std::{io, sync::Arc};

enum Handle {
    Pending,
    PendingObject(Object),
    Class(Class),
    ClassObject(EnumClass),
    Object(Arc<Value>),
}

struct Reader<'a> {
    input: &'a [u8],
    handles: Vec<Handle>,
    references: usize,
    cards: Vec<(usize, i32)>,
}

pub(super) fn root(input: &[u8], reserved: usize) -> io::Result<Object> {
    let mut reader = Reader {
        input,
        handles: (0..reserved).map(|_| Handle::Pending).collect(),
        references: reserved,
        cards: Vec::new(),
    };
    let value = reader.value(1)?;
    reader.finish()?;
    Ok(value)
}

pub(in crate::netplay) fn inline(
    input: &[u8],
    count: usize,
    plain_array: bool,
    method: &str,
) -> io::Result<Vec<Object>> {
    // The GUI event and protocol enum occupy the first six handles, followed by
    // the outer array's descriptor and the array itself.
    let mut reader = Reader {
        input,
        handles: (0..8).map(|_| Handle::Pending).collect(),
        references: 8,
        cards: Vec::new(),
    };
    reader.handles[5] = Handle::Object(Arc::new(Value::Text(JavaString::from(method))));
    reader.handles[3] = Handle::Class(Class::Enum);
    if plain_array {
        reader.handles[6] = Handle::Class(Class::Array);
    }
    let values = reader.values(count, 2)?;
    reader.finish()?;
    Ok(values)
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> io::Result<u8> {
        Ok(read_array::<1>(&mut self.input)?[0])
    }

    fn expect(&mut self, tag: u8) -> io::Result<()> {
        if self.byte()? != tag {
            return Err(invalid("unexpected object stream token"));
        }
        Ok(())
    }

    fn take(&mut self, length: usize) -> io::Result<&'a [u8]> {
        let (data, rest) = self
            .input
            .split_at_checked(length)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        self.input = rest;
        Ok(data)
    }

    fn finish(&self) -> io::Result<()> {
        if !self.input.is_empty() {
            return Err(invalid("trailing bytes in object stream"));
        }
        Ok(())
    }

    fn count_reference(&mut self) -> io::Result<()> {
        self.references += 1;
        if self.references > MAX_REFERENCES {
            return Err(invalid("object stream exceeds reference limit"));
        }
        Ok(())
    }

    fn reserve_handle(&mut self) -> usize {
        let index = self.handles.len();
        self.handles.push(Handle::Pending);
        index
    }

    fn reserve_object(&mut self) -> usize {
        let index = self.handles.len();
        self.handles.push(Handle::PendingObject(None));
        index
    }

    fn object_reference(&mut self) -> io::Result<Object> {
        let index = self.handle_index()?;
        match &mut self.handles[index] {
            Handle::Object(object) => Ok(Some(Arc::clone(object))),
            Handle::ClassObject(class) => Ok(Some(Arc::new(Value::EnumType(*class)))),
            Handle::PendingObject(reference) => {
                Ok(Some(Arc::clone(reference.get_or_insert_with(|| {
                    Arc::new(Value::Reference(ObjectReference::pending()))
                }))))
            }
            _ => Err(invalid("expected an object reference")),
        }
    }

    fn finish_object(&mut self, slot: usize, value: Value) -> Object {
        let object = Arc::new(value);
        if let Handle::PendingObject(Some(reference)) = &self.handles[slot]
            && let Value::Reference(reference) = reference.as_ref()
        {
            reference.bind(&object);
        }
        self.handles[slot] = Handle::Object(Arc::clone(&object));
        Some(object)
    }

    fn handle_index(&mut self) -> io::Result<usize> {
        let id = u32::from_be_bytes(read_array(&mut self.input)?);
        id.checked_sub(BASE_HANDLE)
            .map(|index| index as usize)
            .filter(|&index| index < self.handles.len())
            .ok_or_else(|| invalid("invalid object stream reference"))
    }

    fn handle(&mut self) -> io::Result<&Handle> {
        let index = self.handle_index()?;
        Ok(&self.handles[index])
    }

    fn class(&mut self, expected: Option<Class>) -> io::Result<Class> {
        self.count_reference()?;
        let check = |class| {
            if expected.is_some_and(|parent| parent != class) {
                Err(invalid("unexpected object class hierarchy"))
            } else {
                Ok(class)
            }
        };
        match self.byte()? {
            REFERENCE => match self.handle()? {
                Handle::Class(class) => check(*class),
                _ => Err(invalid("expected a class descriptor reference")),
            },
            PROXY => Err(invalid(
                "dynamic proxy classes are not permitted on the Forge wire",
            )),
            CLASS => {
                let class = check(Class::from_name(&read_thin_name(&mut self.input)?)?)?;
                let handle = self.reserve_handle();
                self.expect(END_BLOCK)?;
                if let Some(parent) = class.parent() {
                    self.class(Some(parent))?;
                } else {
                    self.expect(NULL)?;
                }
                self.handles[handle] = Handle::Class(class);
                Ok(class)
            }
            _ => Err(invalid("expected an object stream class descriptor")),
        }
    }

    fn value(&mut self, depth: usize) -> io::Result<Object> {
        if depth > MAX_DEPTH {
            return Err(invalid("object stream exceeds depth limit"));
        }
        self.count_reference()?;
        let tag = self.byte()?;
        let (slot, value) = match tag {
            NULL => return Ok(None),
            REFERENCE => return self.object_reference(),
            CLASS_OBJECT => return Ok(Some(Arc::new(Value::EnumType(self.new_class_object()?)))),
            STRING | LONG_STRING => {
                let slot = self.reserve_handle();
                let text = read_new_string(&mut self.input, tag)?;
                (slot, Value::Text(text))
            }
            OBJECT | ARRAY => {
                let class = self.class(None)?;
                if class.is_array() != (tag == ARRAY) {
                    return Err(invalid("object stream token does not match the class"));
                }
                let slot = self.reserve_object();
                (slot, self.contents(class, depth, slot)?)
            }
            ENUM => {
                let class = EnumClass::from_class(self.class(None)?)?;
                let slot = self.reserve_handle();
                let name = self
                    .text(depth + 1)?
                    .ok_or_else(|| invalid("enum name is null"))?;
                (slot, Value::Enum(EnumValue { class, name }))
            }
            _ => return Err(invalid("unexpected object stream value")),
        };
        Ok(self.finish_object(slot, value))
    }

    fn declared_count(&mut self) -> io::Result<usize> {
        let count = u32::from_be_bytes(read_array(&mut self.input)?) as usize;
        if count > MAX_ARRAY {
            return Err(invalid("object stream exceeds array length limit"));
        }
        Ok(count)
    }

    fn values(&mut self, count: usize, depth: usize) -> io::Result<Vec<Object>> {
        if count > self.input.len() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        (0..count).map(|_| self.value(depth)).collect()
    }

    fn contents(&mut self, class: Class, depth: usize, slot: usize) -> io::Result<Value> {
        if let Some(fields) = class.fields() {
            let fields = fields
                .iter()
                .map(|(_, kind)| match kind {
                    Field::Boolean => Ok(Some(Arc::new(Value::Boolean(self.byte()? != 0)))),
                    Field::Byte => Ok(Some(Arc::new(Value::Byte(self.byte()? as i8)))),
                    Field::Integer => Ok(Some(Arc::new(Value::Integer(i32::from_be_bytes(
                        read_array(&mut self.input)?,
                    ))))),
                    Field::Float => Ok(Some(Arc::new(Value::FloatBits(u32::from_be_bytes(
                        read_array(&mut self.input)?,
                    ))))),
                    Field::Long => Ok(Some(Arc::new(Value::Long(i64::from_be_bytes(read_array(
                        &mut self.input,
                    )?))))),
                    Field::Object => self.value(depth + 1),
                })
                .collect::<io::Result<_>>()?;
            return Ok(Value::Record(Record { class, fields }));
        }
        match class {
            Class::Boolean => Ok(Value::Boolean(self.byte()? != 0)),
            Class::Byte => Ok(Value::Byte(self.byte()? as i8)),
            Class::Integer => Ok(Value::Integer(i32::from_be_bytes(read_array(
                &mut self.input,
            )?))),
            Class::Long => Ok(Value::Long(i64::from_be_bytes(read_array(
                &mut self.input,
            )?))),
            Class::Float => Ok(Value::FloatBits(u32::from_be_bytes(read_array(
                &mut self.input,
            )?))),
            Class::Bytes => {
                let count = self.declared_count()?;
                Ok(Value::Bytes(self.take(count)?.to_vec()))
            }
            Class::Integers => {
                let count = self.declared_count()?;
                let bytes = self.take(count * 4)?;
                Ok(Value::Integers(
                    bytes
                        .chunks_exact(4)
                        .map(|int| i32::from_be_bytes(int.try_into().expect("chunk of four bytes")))
                        .collect(),
                ))
            }
            Class::Array => {
                let count = self.declared_count()?;
                Ok(Value::Array(self.values(count, depth + 1)?))
            }
            Class::EnumArray => {
                let count = self.declared_count()?;
                let values = self.values(count, depth + 1)?;
                if values
                    .iter()
                    .any(|value| !matches!(value.as_deref(), None | Some(Value::Enum(_))))
                {
                    return Err(invalid("expected enum array entries"));
                }
                Ok(Value::EnumArray(values))
            }
            Class::SegmentArray => {
                let count = self.declared_count()?;
                let values = self.values(count, depth + 1)?;
                if values.iter().flatten().any(|value| {
                    !matches!(value.as_ref(), Value::Record(record) if record.class == Class::ConcurrentMapSegment)
                }) {
                    return Err(invalid("expected concurrent map segment entries"));
                }
                Ok(Value::SegmentArray(values))
            }
            Class::List => {
                let count = self.declared_count()?;
                self.expect(BLOCK)?;
                self.expect(4)?;
                self.take(4)?; // Legacy capacity field.
                let list = self.values(count, depth + 1)?;
                self.expect(END_BLOCK)?;
                Ok(Value::List(list))
            }
            Class::CollectionProxy => {
                let tag = i32::from_be_bytes(read_array(&mut self.input)?);
                let permits_null = match tag {
                    1 => false,
                    4 => true,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::Unsupported,
                            "unsupported immutable collection tag",
                        ));
                    }
                };
                self.expect(BLOCK)?;
                self.expect(4)?;
                let count = self.declared_count()?;
                let entries = self.values(count, depth + 1)?;
                if !permits_null && entries.iter().any(Option::is_none) {
                    return Err(invalid("immutable list contains an unexpected null"));
                }
                self.expect(END_BLOCK)?;
                Ok(Value::ImmutableList {
                    permits_null,
                    entries,
                })
            }
            Class::Map => self.map(depth).map(Value::Map),
            Class::CompactMap => {
                self.expect(BLOCK)?;
                self.expect(4)?;
                self.map_entries(depth).map(Value::CompactMap)
            }
            Class::LinkedMap => {
                let entries = self.map(depth)?;
                let access_order = self.byte()? != 0;
                Ok(Value::LinkedMap {
                    entries,
                    access_order,
                })
            }
            Class::ConcurrentMap => self.concurrent_map(depth),
            Class::EmptyMap => Ok(Value::EmptyMap),
            Class::SetMultimap => {
                let factory = self.value(depth + 1)?;
                let backing_map = self.value(depth + 1)?;
                self.expect(END_BLOCK)?;
                Ok(Value::SetMultimap {
                    factory,
                    backing_map,
                })
            }
            Class::HashMultimap => {
                self.expect(BLOCK)?;
                self.expect(4)?;
                let keys = self.declared_count()?;
                if keys > self.input.len() / 8 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                let mut entries = Vec::with_capacity(keys);
                for _ in 0..keys {
                    let key = self.value(depth + 1)?;
                    self.expect(BLOCK)?;
                    self.expect(4)?;
                    let count = self.declared_count()?;
                    if count == 0 {
                        return Err(invalid("empty hash multimap entry"));
                    }
                    entries.push((key, self.values(count, depth + 1)?));
                }
                self.expect(END_BLOCK)?;
                Ok(Value::HashMultimap(entries))
            }
            Class::HashMultiset => {
                self.expect(BLOCK)?;
                self.expect(4)?;
                let distinct = self.declared_count()?;
                if distinct > self.input.len() / 7 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                let mut entries = Vec::with_capacity(distinct);
                for _ in 0..distinct {
                    let value = self.value(depth + 1)?;
                    self.expect(BLOCK)?;
                    self.expect(4)?;
                    let count = i32::from_be_bytes(read_array(&mut self.input)?);
                    if count <= 0 {
                        return Err(invalid("invalid multiset multiplicity"));
                    }
                    entries.push((value, count));
                }
                self.expect(END_BLOCK)?;
                Ok(Value::Multiset(entries))
            }
            Class::HashSet | Class::LinkedHashSet => self.set(depth, class == Class::LinkedHashSet),
            Class::CompactSet | Class::CompactLinkedSet => {
                self.expect(BLOCK)?;
                self.expect(4)?;
                let count = self.declared_count()?;
                let entries = self.values(count, depth + 1)?;
                self.expect(END_BLOCK)?;
                Ok(Value::CompactSet {
                    ordered: class == Class::CompactLinkedSet,
                    entries,
                })
            }
            Class::EnumMap => self.enum_map(depth),
            Class::TrackableCollection | Class::FCollection => {
                let list = self.value(depth + 1)?;
                if !matches!(list.as_deref(), Some(Value::List(_))) {
                    return Err(invalid(
                        "expected a backing list for the trackable collection",
                    ));
                }
                Ok(if class == Class::TrackableCollection {
                    Value::TrackableCollection(list)
                } else {
                    Value::FCollection(list)
                })
            }
            Class::CardView => {
                let fields = self.trackable_fields(depth, Some(slot))?;
                let zone_text = self.text(depth + 1)?;
                Ok(Value::TrackedView(Arc::new(TrackedView::Card {
                    fields,
                    zone_text,
                })))
            }
            Class::PlayerView => Ok(Value::TrackedView(Arc::new(TrackedView::Player(
                self.trackable_fields(depth, None)?,
            )))),
            Class::CardState => self.card_state(depth),
            Class::GameView => Ok(Value::GameView(self.trackable_fields(depth, None)?)),
            Class::CombatView => Ok(Value::CombatView(self.trackable_fields(depth, None)?)),
            Class::StackItem => Ok(Value::StackItem(self.trackable_fields(depth, None)?)),
            Class::SpellAbility => Ok(Value::SpellAbility(self.trackable_fields(depth, None)?)),
            _ => Err(invalid("unexpected standalone object class descriptor")),
        }
    }

    fn concurrent_map(&mut self, depth: usize) -> io::Result<Value> {
        let segment_mask = i32::from_be_bytes(read_array(&mut self.input)?);
        let segment_shift = i32::from_be_bytes(read_array(&mut self.input)?);
        let segments = self.value(depth + 1)?;
        if !matches!(segments.as_deref(), None | Some(Value::SegmentArray(_))) {
            return Err(invalid("expected a concurrent map segment array"));
        }
        let mut entries = Vec::new();
        loop {
            let key = self.value(depth + 1)?;
            let value = self.value(depth + 1)?;
            match (&key, &value) {
                (None, None) => break,
                (Some(_), Some(_)) if entries.len() < MAX_ARRAY => entries.push((key, value)),
                _ => return Err(invalid("invalid concurrent map entry")),
            }
        }
        self.expect(END_BLOCK)?;
        Ok(Value::ConcurrentMap {
            segment_mask,
            segment_shift,
            segments,
            entries,
        })
    }

    fn text(&mut self, depth: usize) -> io::Result<Option<JavaString>> {
        match self.value(depth)?.as_deref() {
            None => Ok(None),
            Some(Value::Text(text)) => Ok(Some(text.clone())),
            _ => Err(invalid("expected a string field")),
        }
    }

    fn enum_class_object(&mut self) -> io::Result<EnumClass> {
        self.count_reference()?;
        match self.byte()? {
            REFERENCE => match self.handle()? {
                Handle::ClassObject(class) => Ok(*class),
                _ => Err(invalid("expected an enum class object reference")),
            },
            CLASS_OBJECT => self.new_class_object(),
            _ => Err(invalid("expected an enum class object")),
        }
    }

    fn new_class_object(&mut self) -> io::Result<EnumClass> {
        let class = EnumClass::from_class(self.class(None)?)?;
        self.handles.push(Handle::ClassObject(class));
        Ok(class)
    }

    fn enum_map(&mut self, depth: usize) -> io::Result<Value> {
        let class = self.enum_class_object()?;
        self.expect(BLOCK)?;
        self.expect(4)?;
        let count = self.declared_count()?;
        if count > self.input.len() / 2 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let entries = (0..count)
            .map(|_| {
                let key = self.value(depth + 1)?;
                if !class.matches(&key) {
                    return Err(invalid("EnumMap key has the wrong type"));
                }
                Ok((key, self.value(depth + 1)?))
            })
            .collect::<io::Result<_>>()?;
        self.expect(END_BLOCK)?;
        Ok(Value::EnumMap(EnumMap { class, entries }))
    }

    fn trackable_fields(
        &mut self,
        depth: usize,
        card: Option<usize>,
    ) -> io::Result<TrackableFields> {
        let copying_properties = self.byte()? != 0;
        let id = i32::from_be_bytes(read_array(&mut self.input)?);
        let version = i32::from_be_bytes(read_array(&mut self.input)?);
        if let Some(slot) = card {
            self.cards.push((slot, id));
        }
        let properties = self.value(depth + 1);
        if card.is_some() {
            self.cards.pop();
        }
        let properties = properties?;
        if !matches!(properties.as_deref(), Some(Value::EnumMap(map)) if map.class == EnumClass::TrackableProperty)
        {
            return Err(invalid("expected a trackable property map"));
        }
        Ok(TrackableFields {
            id,
            version,
            copying_properties,
            properties,
        })
    }

    fn card_state(&mut self, depth: usize) -> io::Result<Value> {
        let fields = self.trackable_fields(depth, None)?;
        let foil_index = i32::from_be_bytes(read_array(&mut self.input)?);
        let state = self.value(depth + 1)?;
        if !EnumClass::CardStateName.matches(&state) {
            return Err(invalid("expected a card state name"));
        }
        // The JVM serializes the inner view's implicit owner field last.
        self.count_reference()?;
        self.expect(REFERENCE)?;
        let owner = self.handle_index()?;
        if self.cards.last() != Some(&(owner, fields.id)) {
            return Err(invalid(
                "card state does not refer to its enclosing card view",
            ));
        }
        Ok(Value::CardState(CardState {
            fields,
            foil_index,
            state,
        }))
    }

    fn map(&mut self, depth: usize) -> io::Result<Vec<(Object, Object)>> {
        let factor = f32::from_bits(u32::from_be_bytes(read_array(&mut self.input)?));
        if factor.is_nan() || factor <= 0.0 {
            return Err(invalid("invalid HashMap load factor"));
        }
        self.take(4)?; // Serialized threshold. It does not govern allocation here.
        self.expect(BLOCK)?;
        self.expect(8)?;
        self.take(4)?; // Serialized bucket count.
        self.map_entries(depth)
    }

    fn map_entries(&mut self, depth: usize) -> io::Result<Vec<(Object, Object)>> {
        let count = self.declared_count()?;
        if count > self.input.len() / 2 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let entries = (0..count)
            .map(|_| Ok((self.value(depth + 1)?, self.value(depth + 1)?)))
            .collect::<io::Result<_>>()?;
        self.expect(END_BLOCK)?;
        Ok(entries)
    }

    fn set(&mut self, depth: usize, ordered: bool) -> io::Result<Value> {
        self.expect(BLOCK)?;
        self.expect(12)?;
        self.take(4)?; // Serialized capacity does not govern allocation.
        let load = f32::from_bits(u32::from_be_bytes(read_array(&mut self.input)?));
        if load.is_nan() || load <= 0.0 {
            return Err(invalid("invalid HashSet load factor"));
        }
        let count = self.declared_count()?;
        let entries = self.values(count, depth + 1)?;
        self.expect(END_BLOCK)?;
        Ok(Value::Set { ordered, entries })
    }
}
