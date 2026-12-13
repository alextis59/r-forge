use super::{EnumClass, Object, Value};
use crate::netplay::JavaString;
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumValue {
    pub class: EnumClass,
    pub name: JavaString,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumMap {
    pub class: EnumClass,
    pub entries: Vec<(Object, Object)>,
}

impl EnumMap {
    fn properties(entries: Vec<(Object, Object)>) -> Object {
        Some(Arc::new(Value::EnumMap(Self {
            class: EnumClass::TrackableProperty,
            entries,
        })))
    }

    fn named_object(&self, name: &str) -> Option<&Arc<Value>> {
        self.entries.iter().find_map(|(key, value)| {
            let Some(Value::Enum(key)) = key.as_deref() else {
                return None;
            };
            key.name
                .0
                .iter()
                .copied()
                .eq(name.encode_utf16())
                .then_some(value.as_ref())
                .flatten()
        })
    }
}

fn enum_value(class: EnumClass, name: &str) -> Object {
    Some(Arc::new(Value::Enum(EnumValue {
        class,
        name: name.into(),
    })))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackableFields {
    pub id: i32,
    pub version: i32,
    pub copying_properties: bool,
    pub properties: Object,
}

impl TrackableFields {
    pub fn property(&self, name: &str) -> Option<&Value> {
        self.property_object(name).map(AsRef::as_ref)
    }

    pub(in crate::netplay) fn property_object(&self, name: &str) -> Option<&Arc<Value>> {
        let Some(Value::EnumMap(map)) = self.properties.as_deref() else {
            return None;
        };
        map.named_object(name)
    }

    fn new(id: i32, entries: Vec<(Object, Object)>) -> Self {
        Self {
            id,
            version: 0,
            copying_properties: false,
            properties: EnumMap::properties(entries),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CardState {
    pub fields: TrackableFields,
    pub foil_index: i32,
    pub state: Object,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TrackedView {
    Card {
        fields: TrackableFields,
        zone_text: Option<JavaString>,
    },
    Player(TrackableFields),
}

impl TrackedView {
    pub fn card(id: i32, name: JavaString, image: Option<JavaString>) -> Self {
        let key = enum_value(EnumClass::TrackableProperty, "Name");
        let name = Some(Arc::new(Value::Text(name)));
        let mut properties = vec![(key.clone(), name.clone())];
        if let Some(image) = image {
            properties.push((
                enum_value(EnumClass::TrackableProperty, "ImageKey"),
                Some(Arc::new(Value::Text(image))),
            ));
        }
        let state = CardState {
            fields: TrackableFields::new(id, properties),
            foil_index: -1,
            state: enum_value(EnumClass::CardStateName, "Original"),
        };
        Self::Card {
            fields: TrackableFields::new(
                id,
                vec![
                    (
                        enum_value(EnumClass::TrackableProperty, "CurrentState"),
                        Some(Arc::new(Value::CardState(state))),
                    ),
                    (key, name),
                ],
            ),
            zone_text: Some("".into()),
        }
    }

    pub fn player(id: i32, name: JavaString) -> Self {
        Self::Player(TrackableFields::new(
            id,
            vec![
                (
                    enum_value(EnumClass::TrackableProperty, "Name"),
                    Some(Arc::new(Value::Text(name))),
                ),
                (
                    enum_value(EnumClass::TrackableProperty, "Mana"),
                    Some(Arc::new(Value::Map(Vec::new()))),
                ),
            ],
        ))
    }

    pub fn fields(&self) -> &TrackableFields {
        match self {
            Self::Card { fields, .. } | Self::Player(fields) => fields,
        }
    }

    pub fn name(&self) -> Option<&JavaString> {
        match self.fields().property("Name")? {
            Value::Text(name) => Some(name),
            _ => None,
        }
    }

    pub fn card_state(&self) -> Option<&CardState> {
        match self.fields().property("CurrentState")? {
            Value::CardState(state) => Some(state),
            _ => None,
        }
    }
}
