use super::{DecodedDelta, DeltaKey, DeltaState, StateProperty, state::STATE_SLOTS};
use crate::netplay::{
    JavaString, invalid,
    object_stream::{Class, EnumClass, EnumValue, Object, Record, Value},
};
use std::{collections::HashMap, io, sync::OnceLock};

const LAYOUT: &str = include_str!("../../../../resources/checksum-layout.tsv");
const ZONES: &[&str] = &["Battlefield", "Hand", "Graveyard", "Exile", "Command"];
const STABLE_ZONES: &[&str] = &["Hand", "Battlefield", "Graveyard", "Exile", "Command"];

/// Forge selects this setting on both peers. The packet does not encode the mode.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ChecksumMode {
    #[default]
    Sampled,
    Stable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChecksumStatus {
    NotSent,
    Match { checksum: i32 },
    Mismatch { expected: i32, actual: i32 },
}

#[derive(Clone, Copy)]
enum DefaultValue {
    // The CardType and ManaCost singletons use identity equality. A value
    // deserialized from the wire is a new object, even if its fields match.
    AbsentOrIdentity,
    False,
    Zero,
    FloatZero,
    EmptyText,
    Colorless,
    EmptyKeywords,
}

impl DefaultValue {
    fn matches(self, value: &StateProperty) -> io::Result<bool> {
        let StateProperty::Data(value) = value else {
            return Ok(false);
        };
        Ok(match self {
            Self::AbsentOrIdentity => false,
            Self::False => matches!(value.as_ref(), Value::Boolean(false)),
            Self::Zero => matches!(value.as_ref(), Value::Integer(0)),
            Self::FloatZero => matches!(value.as_ref(), Value::FloatBits(0)),
            Self::EmptyText => matches!(value.as_ref(), Value::Text(value) if value.0.is_empty()),
            Self::Colorless => matches!(value.as_ref(), Value::Enum(value)
                if value.class == EnumClass::ColorSet && java_eq(&value.name, "C")),
            Self::EmptyKeywords => {
                let Value::Record(record) = value.as_ref() else {
                    return Err(invalid("expected a keyword collection"));
                };
                record.keyword_groups()?.is_empty()
            }
        })
    }
}

struct Layout {
    properties: Vec<(&'static str, DefaultValue)>,
    ordinals: HashMap<&'static str, usize>,
    enums: HashMap<&'static str, Vec<&'static str>>,
}

fn layout() -> &'static Layout {
    static PARSED: OnceLock<Layout> = OnceLock::new();
    PARSED.get_or_init(|| {
        let mut layout = Layout {
            properties: Vec::new(),
            ordinals: HashMap::new(),
            enums: HashMap::new(),
        };
        for line in LAYOUT.lines().filter(|line| !line.starts_with('#')) {
            let mut columns = line.split('\t');
            match (
                columns.next(),
                columns.next(),
                columns.next(),
                columns.next(),
            ) {
                (Some("P"), Some(name), Some(default), None) => {
                    use DefaultValue::*;
                    let value = match default {
                        "null" | "empty-type" | "no-cost" => AbsentOrIdentity,
                        "false" => False,
                        "zero" => Zero,
                        "float-zero" => FloatZero,
                        "empty" => EmptyText,
                        "colorless" => Colorless,
                        "empty-keywords" => EmptyKeywords,
                        _ => panic!("unknown pinned checksum default {default}"),
                    };
                    layout.ordinals.insert(name, layout.properties.len());
                    layout.properties.push((name, value));
                }
                (Some("E"), Some(class), Some(name), None) => {
                    layout.enums.entry(class).or_default().push(name);
                }
                _ => panic!("invalid pinned checksum layout row {line:?}"),
            }
        }
        layout
    })
}

pub(in crate::netplay) fn property_ordinal(name: &str) -> Option<usize> {
    layout().ordinals.get(name).copied()
}

pub(super) fn property_name(ordinal: usize) -> &'static str {
    layout().properties[ordinal].0
}

impl DeltaState {
    /// Compare the checksum after applying the packet to this state.
    pub fn verify_checksum(
        &self,
        delta: &DecodedDelta,
        mode: ChecksumMode,
    ) -> io::Result<ChecksumStatus> {
        let Some(ordinals) = &delta.checksum_properties else {
            return Ok(ChecksumStatus::NotSent);
        };
        if delta.sequence >= 0 && self.sequence() != delta.sequence {
            return Err(invalid(
                "checksum requires the matching applied delta sequence",
            ));
        }
        let actual = match mode {
            ChecksumMode::Sampled => self.sampled_checksum(ordinals)?,
            ChecksumMode::Stable => self.stable_checksum()?,
        };
        Ok(if actual == delta.checksum {
            ChecksumStatus::Match { checksum: actual }
        } else {
            ChecksumStatus::Mismatch {
                expected: delta.checksum,
                actual,
            }
        })
    }

    pub fn sampled_checksum(&self, ordinals: &[i32]) -> io::Result<i32> {
        let game = self
            .game_key()
            .ok_or_else(|| invalid("missing checksum game view"))?;
        let players = sorted(self.collection(game, "Players"));
        let mut hash = self.checksum_base(game, &players)?;
        if ordinals.is_empty() {
            return Ok(hash);
        }
        let properties: Vec<_> = ordinals
            .iter()
            .map(|&ordinal| {
                layout()
                    .properties
                    .get(ordinal as usize)
                    .map(|&(name, default)| (ordinal, name, default))
                    .ok_or_else(|| invalid("unknown checksum property ordinal"))
            })
            .collect::<io::Result<_>>()?;

        let mut objects = vec![game];
        objects.extend_from_slice(&players);
        for player in players {
            let mut cards: Vec<_> = ZONES
                .iter()
                .flat_map(|zone| self.collection(player, zone))
                .copied()
                .collect();
            cards.sort_by_key(|card| card.id());
            for card in cards {
                objects.push(card);
                for slot in STATE_SLOTS {
                    if let Some(state @ DeltaKey::CardState { .. }) = self.reference(card, slot) {
                        objects.push(state);
                    }
                }
            }
        }
        objects.extend(sorted(self.collection(game, "Stack")));
        for key in objects {
            let Some(object) = self.properties(key) else {
                continue;
            };
            for &(ordinal, name, default) in &properties {
                let Some(property) = object.by_ordinal(ordinal as usize) else {
                    continue;
                };
                let value_hash = if let Some(cached) = property.sampled_hash.get() {
                    *cached
                } else {
                    let hash = if default.matches(&property.value)? {
                        None
                    } else {
                        Some(property_hash(&property.value).map_err(|error| {
                            io::Error::new(error.kind(), format!("{key:?}.{name}: {error}"))
                        })?)
                    };
                    let _ = property.sampled_hash.set(hash);
                    hash
                };
                if let Some(value_hash) = value_hash {
                    hash = fold(fold(hash, ordinal), value_hash);
                }
            }
        }
        Ok(hash)
    }

    pub fn stable_checksum(&self) -> io::Result<i32> {
        let game = self
            .game_key()
            .ok_or_else(|| invalid("missing checksum game view"))?;
        let players = sorted(self.collection(game, "Players"));
        let mut hash = self.checksum_base(game, &players)?;
        let mut battlefield = Vec::new();
        for player in players {
            for zone in STABLE_ZONES {
                hash = fold(hash, self.collection(player, zone).len() as i32);
            }
            let mut mana = 0i32;
            if let Some(value) = self.data(player, "Mana") {
                visit_map(value, |_, value| {
                    if let Some(Value::Integer(value)) = value {
                        mana = mana.wrapping_add(*value);
                    }
                    Ok(())
                })?;
            }
            hash = fold(hash, mana);
            battlefield.extend_from_slice(self.collection(player, "Battlefield"));
        }
        battlefield.sort_by_key(|card| card.id());
        for card in battlefield {
            hash = fold(hash, card.id());
            hash = fold(hash, self.flag(card, "Tapped"));
            if let Some(state @ DeltaKey::CardState { .. }) = self.reference(card, "CurrentState") {
                hash = fold(hash, self.integer(state, "Power"));
                hash = fold(hash, self.integer(state, "Toughness"));
            }
            hash = fold(
                hash,
                self.enum_field(card, "Zone", EnumClass::ZoneType)?
                    .unwrap_or(-1),
            );
            let controller = match self.reference(card, "Controller") {
                Some(DeltaKey::Player(id)) => id,
                _ => -1,
            };
            hash = fold(hash, controller);
            if let Some(value) = self.data(card, "Counters") {
                let Value::Multiset(counters) = value else {
                    return Err(unsupported(
                        "stable checksum with unknown card counter format",
                    ));
                };
                let size = counters
                    .iter()
                    .map(|(_, count)| *count)
                    .fold(0i32, i32::saturating_add);
                hash = fold(hash, size);
            }
            for flag in [
                "Sickness",
                "Attacking",
                "Blocking",
                "PhasedOut",
                "Facedown",
                "Flipped",
            ] {
                hash = fold(hash, self.flag(card, flag));
            }
        }
        match self.property(game, "CombatView") {
            Some(StateProperty::Combat(bands)) => {
                let mut ids: Vec<_> = bands
                    .iter()
                    .flat_map(|band| &band.attackers)
                    .map(|attacker| attacker.id())
                    .collect();
                ids.sort_unstable();
                ids.dedup();
                hash = ids.iter().copied().fold(fold(hash, ids.len() as i32), fold);
            }
            Some(_) => return Err(unsupported("stable checksum with an opaque combat view")),
            None => {}
        }
        if let Some(StateProperty::Collection(stack)) = self.property(game, "Stack") {
            hash = fold(hash, stack.len() as i32);
        }
        Ok(hash)
    }

    fn checksum_base(&self, game: DeltaKey, players: &[DeltaKey]) -> io::Result<i32> {
        let mut hash = fold(17, self.integer(game, "Turn"));
        if let Some(phase) = self.enum_field(game, "Phase", EnumClass::PhaseType)? {
            hash = fold(hash, phase);
        }
        for &player in players {
            hash = fold(fold(hash, player.id()), self.integer(player, "Life"));
        }
        Ok(hash)
    }

    pub(super) fn collection(&self, key: DeltaKey, name: &str) -> &[DeltaKey] {
        match self.property(key, name) {
            Some(StateProperty::Collection(values)) => values,
            _ => &[],
        }
    }

    pub(super) fn reference(&self, key: DeltaKey, name: &str) -> Option<DeltaKey> {
        match self.property(key, name) {
            Some(StateProperty::Reference(target)) => Some(*target),
            _ => None,
        }
    }

    pub(super) fn data(&self, key: DeltaKey, name: &str) -> Option<&Value> {
        match self.property(key, name) {
            Some(StateProperty::Data(value)) => Some(value),
            _ => None,
        }
    }

    pub(super) fn integer(&self, key: DeltaKey, name: &str) -> i32 {
        match self.data(key, name) {
            Some(Value::Integer(value)) => *value,
            _ => 0,
        }
    }

    fn flag(&self, key: DeltaKey, name: &str) -> i32 {
        i32::from(matches!(self.data(key, name), Some(Value::Boolean(true))))
    }

    fn enum_field(&self, key: DeltaKey, name: &str, class: EnumClass) -> io::Result<Option<i32>> {
        match self.data(key, name) {
            Some(Value::Enum(value)) if value.class == class => enum_ordinal(value).map(Some),
            _ => Ok(None),
        }
    }
}

fn java_eq(value: &JavaString, text: &str) -> bool {
    value.0.iter().copied().eq(text.encode_utf16())
}

fn fold(hash: i32, value: i32) -> i32 {
    hash.wrapping_mul(31).wrapping_add(value)
}

fn text_hash(hash: i32, text: &str) -> i32 {
    text.encode_utf16().map(i32::from).fold(hash, fold)
}

fn java_text_hash(hash: i32, text: &JavaString) -> i32 {
    text.0.iter().copied().map(i32::from).fold(hash, fold)
}

fn sorted(keys: &[DeltaKey]) -> Vec<DeltaKey> {
    let mut keys = keys.to_vec();
    keys.sort_by_key(|key| key.id());
    keys
}

fn enum_ordinal(value: &EnumValue) -> io::Result<i32> {
    let class = value.class.wire_name();
    let ordinal = if value.class == EnumClass::TrackableProperty {
        layout()
            .properties
            .iter()
            .position(|(name, _)| java_eq(&value.name, name))
    } else {
        layout()
            .enums
            .get(class)
            .and_then(|names| names.iter().position(|name| java_eq(&value.name, name)))
    };
    ordinal
        .map(|value| value as i32)
        .ok_or_else(|| invalid("unknown checksum enum value"))
}

fn sorted_list_hash(mut hashes: Vec<i32>) -> i32 {
    hashes.sort_unstable();
    hashes.into_iter().fold(1, fold)
}

fn unsupported(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, reason.to_owned())
}

fn property_hash(value: &StateProperty) -> io::Result<i32> {
    match value {
        StateProperty::Reference(key) => Ok(key.id()),
        StateProperty::Collection(keys) => {
            Ok(sorted_list_hash(keys.iter().map(|key| key.id()).collect()))
        }
        StateProperty::Data(value) => value_hash(value, 0),
        StateProperty::Combat(_) => Err(unsupported(
            "combat views are excluded from sampled checksums",
        )),
    }
}

fn value_hash(value: &Value, depth: u8) -> io::Result<i32> {
    if depth >= 64 {
        return Err(unsupported(
            "checksum property is cyclic or nested too deeply",
        ));
    }
    Ok(match value {
        Value::Enum(value) => enum_ordinal(value)?,
        Value::TrackedView(view) => view.fields().id,
        Value::CardState(view) => view.fields.id,
        Value::GameView(view) | Value::CombatView(view) | Value::StackItem(view) => view.id,
        Value::Reference(reference) => {
            let value = reference
                .target()
                .ok_or_else(|| invalid("expired checksum reference"))?;
            value_hash(&value, depth + 1)?
        }
        Value::TrackableCollection(list) => {
            let Some(Value::List(values)) = list.as_deref() else {
                return Err(invalid("missing checksum collection items"));
            };
            let hashes = values
                .iter()
                .map(|value| match value.as_deref() {
                    Some(
                        value @ (Value::TrackedView(_)
                        | Value::CardState(_)
                        | Value::GameView(_)
                        | Value::CombatView(_)
                        | Value::StackItem(_)
                        | Value::Reference(_)),
                    ) => value_hash(value, depth + 1),
                    other => boxed_hash(other),
                })
                .collect::<io::Result<_>>()?;
            sorted_list_hash(hashes)
        }
        Value::Map(_)
        | Value::CompactMap(_)
        | Value::LinkedMap { .. }
        | Value::ConcurrentMap { .. }
        | Value::EnumMap(_)
        | Value::EmptyMap => map_hash(value, depth)?,
        Value::Record(record) if record.class_name() == Class::ImmutableMapForm.name() => {
            map_hash(value, depth)?
        }
        Value::Record(record) if record.class_name() == Class::ManaCost.name() => {
            let Some(Value::Text(text)) = record.field("stringValue") else {
                return Err(invalid("missing serialized mana cost text"));
            };
            java_text_hash(0, text)
        }
        Value::Record(record) if record.class_name() == Class::CardType.name() => {
            card_type_hash(record)?
        }
        Value::Record(record) if record.class_name() == Class::KeywordCollectionView.name() => {
            keyword_collection_hash(record)?
        }
        Value::Multiset(entries) => multiset_text_hash(entries)?,
        Value::List(entries)
        | Value::ImmutableList { entries, .. }
        | Value::CompactSet { entries, .. }
        | Value::Set {
            ordered: true,
            entries,
        } => sequence_text_hash(entries)?,
        Value::Set { entries, .. } if entries.len() < 2 => sequence_text_hash(entries)?,
        other => scalar_text_hash(0, Some(other))?,
    })
}

fn visit_map(
    map: &Value,
    mut entry: impl FnMut(Option<&Value>, Option<&Value>) -> io::Result<()>,
) -> io::Result<()> {
    let entries = match map {
        Value::Map(entries)
        | Value::CompactMap(entries)
        | Value::LinkedMap { entries, .. }
        | Value::ConcurrentMap { entries, .. } => entries,
        Value::EnumMap(map) => &map.entries,
        Value::EmptyMap => return Ok(()),
        Value::Record(record) if record.class_name() == Class::ImmutableMapForm.name() => {
            let items = |name| match record.field(name) {
                Some(
                    Value::Array(entries)
                    | Value::List(entries)
                    | Value::ImmutableList { entries, .. },
                ) => Ok(entries),
                _ => Err(unsupported("immutable map checksum entries")),
            };
            let keys = items("keys")?;
            let values = items("values")?;
            if keys.len() != values.len() {
                return Err(invalid("immutable map checksum key/value count differs"));
            }
            for (key, value) in keys.iter().zip(values) {
                entry(key.as_deref(), value.as_deref())?;
            }
            return Ok(());
        }
        _ => return Err(unsupported("checksum map type")),
    };
    for (key, value) in entries {
        entry(key.as_deref(), value.as_deref())?;
    }
    Ok(())
}

fn map_hash(map: &Value, depth: u8) -> io::Result<i32> {
    let mut hashes = Vec::new();
    visit_map(map, |key, value| {
        let key = key.map_or(Ok(0), |key| value_hash(key, depth + 1))?;
        hashes.push(fold(key, boxed_hash(value)?));
        Ok(())
    })?;
    Ok(sorted_list_hash(hashes))
}

fn boxed_hash(value: Option<&Value>) -> io::Result<i32> {
    Ok(match value {
        None => 0,
        Some(Value::Integer(value)) => *value,
        Some(Value::Byte(value)) => i32::from(*value),
        Some(Value::Boolean(true)) => 1231,
        Some(Value::Boolean(false)) => 1237,
        Some(Value::Long(value)) => (*value ^ (*value >> 32)) as i32,
        Some(Value::FloatBits(bits)) => {
            if f32::from_bits(*bits).is_nan() {
                0x7fc0_0000
            } else {
                *bits as i32
            }
        }
        Some(Value::Text(value)) => java_text_hash(0, value),
        _ => return Err(unsupported("checksum entry uses an unsupported boxed hash")),
    })
}

fn scalar_text_hash(hash: i32, value: Option<&Value>) -> io::Result<i32> {
    Ok(match value {
        None => text_hash(hash, "null"),
        Some(Value::Text(value)) => java_text_hash(hash, value),
        Some(Value::Integer(value)) => text_hash(hash, &value.to_string()),
        Some(Value::Byte(value)) => text_hash(hash, &value.to_string()),
        Some(Value::Long(value)) => text_hash(hash, &value.to_string()),
        Some(Value::Boolean(value)) => text_hash(hash, if *value { "true" } else { "false" }),
        Some(Value::FloatBits(bits)) => {
            let value = f32::from_bits(*bits);
            let text = if value.is_nan() {
                "NaN"
            } else if value == f32::INFINITY {
                "Infinity"
            } else if value == f32::NEG_INFINITY {
                "-Infinity"
            } else if value == 0.0 {
                if value.is_sign_negative() {
                    "-0.0"
                } else {
                    "0.0"
                }
            } else {
                return Err(unsupported("Java float text checksum"));
            };
            text_hash(hash, text)
        }
        _ => {
            return Err(unsupported(
                "checksum property uses an unsupported Java representation",
            ));
        }
    })
}

fn sequence_text_hash(entries: &[Object]) -> io::Result<i32> {
    let mut hash = text_hash(0, "[");
    for (index, entry) in entries.iter().enumerate() {
        if index > 0 {
            hash = text_hash(hash, ", ");
        }
        hash = scalar_text_hash(hash, entry.as_deref())?;
    }
    Ok(text_hash(hash, "]"))
}

fn keyword_collection_hash(record: &Record) -> io::Result<i32> {
    let mut hash = text_hash(0, "[");
    let mut first = true;
    for (key, values) in record.keyword_groups()? {
        let Some(Value::Enum(key)) = key.as_deref() else {
            return Err(invalid("expected a keyword group key"));
        };
        if key.class != EnumClass::Keyword {
            return Err(invalid("invalid keyword group key"));
        }
        let Some(
            Value::Set {
                ordered: true,
                entries,
            }
            | Value::CompactSet {
                ordered: true,
                entries,
            },
        ) = values.as_deref()
        else {
            return Err(invalid("expected a keyword group's ordered set"));
        };
        for value in entries {
            let Some(Value::Record(keyword)) = value.as_deref() else {
                return Err(invalid("expected a keyword view"));
            };
            if keyword.class_name() != Class::DefaultKeywordView.name()
                || !matches!(keyword.field("keyword"), Some(Value::Enum(value)) if value == key)
            {
                return Err(invalid("invalid keyword view in group"));
            }
            if !first {
                hash = text_hash(hash, ", ");
            }
            first = false;
            hash = scalar_text_hash(hash, keyword.field("title"))?;
            hash = text_hash(hash, " (");
            hash = scalar_text_hash(hash, keyword.field("reminderText"))?;
            hash = text_hash(hash, ")");
        }
    }
    Ok(text_hash(hash, "]"))
}

fn multiset_text_hash(entries: &[(Object, i32)]) -> io::Result<i32> {
    let mut hash = text_hash(0, "[");
    for (index, (element, count)) in entries.iter().enumerate() {
        if index > 0 {
            hash = text_hash(hash, ", ");
        }
        hash = match element.as_deref() {
            Some(Value::Enum(value)) if value.class == EnumClass::CounterEnumType => {
                java_text_hash(hash, &value.name)
            }
            Some(Value::Record(record))
                if record.class_name() == Class::CounterCustomType.name() =>
            {
                let Some(Value::Text(keyword)) = record.field("keyword") else {
                    return Err(invalid("missing custom counter name"));
                };
                java_text_hash(hash, keyword)
            }
            Some(Value::Record(record))
                if record.class_name() == Class::CounterKeywordType.name() =>
            {
                let Some(Value::Record(keyword)) = record.field("keyword") else {
                    return Err(invalid("missing keyword counter record"));
                };
                let Some(Value::Text(original)) = keyword.field("original") else {
                    return Err(invalid("missing keyword counter name"));
                };
                java_text_hash(hash, original)
            }
            other => scalar_text_hash(hash, other)?,
        };
        if *count != 1 {
            hash = text_hash(text_hash(hash, " x "), &count.to_string());
        }
    }
    Ok(text_hash(hash, "]"))
}

fn card_type_hash(record: &Record) -> io::Result<i32> {
    fn enum_names(record: &Record, name: &str) -> io::Result<Vec<&'static str>> {
        let Some(Value::Record(proxy)) = record.field(name) else {
            return Err(invalid("missing card type enum set"));
        };
        let (Some(Value::EnumType(class)), Some(Value::EnumArray(items))) =
            (proxy.field("elementType"), proxy.field("elements"))
        else {
            return Err(invalid("missing card type enum set contents"));
        };
        let names = layout()
            .enums
            .get(class.wire_name())
            .ok_or_else(|| invalid("missing card type enum layout"))?;
        let mut ordinals = items
            .iter()
            .map(|item| match item.as_deref() {
                Some(Value::Enum(value)) if value.class == *class => enum_ordinal(value),
                _ => Err(invalid("invalid card type enum set entry")),
            })
            .collect::<io::Result<Vec<_>>>()?;
        ordinals.sort_unstable();
        ordinals.dedup();
        Ok(ordinals
            .into_iter()
            .map(|ordinal| names[ordinal as usize])
            .collect())
    }

    fn texts<'a>(record: &'a Record, name: &str) -> io::Result<Vec<&'a JavaString>> {
        let Some(Value::Set {
            ordered: true,
            entries,
        }) = record.field(name)
        else {
            return Err(invalid("missing ordered card subtype set"));
        };
        entries
            .iter()
            .map(|entry| match entry.as_deref() {
                Some(Value::Text(text)) => Ok(text),
                _ => Err(invalid("invalid card subtype text")),
            })
            .collect()
    }

    let core = enum_names(record, "coreTypes")?;
    let supertypes = enum_names(record, "supertypes")?;
    let subtypes = texts(record, "subtypes")?;
    let all = core
        .iter()
        .any(|name| matches!(*name, "Creature" | "Kindred"))
        && matches!(record.field("allCreatureTypes"), Some(Value::Boolean(true)));
    let mut hash = 0;
    for (index, name) in supertypes.into_iter().chain(core).enumerate() {
        if index > 0 {
            hash = text_hash(hash, " ");
        }
        hash = text_hash(hash, name);
    }
    if all || !subtypes.is_empty() {
        hash = text_hash(hash, " - ");
    }
    for (index, name) in subtypes.iter().enumerate() {
        if index > 0 {
            hash = text_hash(hash, " ");
        }
        hash = java_text_hash(hash, name);
    }
    if all {
        if !subtypes.is_empty() {
            hash = text_hash(hash, " ");
        }
        hash = text_hash(hash, "(All");
        let exclusions = texts(record, "excludedCreatureSubtypes")?;
        if !exclusions.is_empty() {
            hash = text_hash(hash, " except");
            for name in exclusions {
                hash = java_text_hash(text_hash(hash, " "), name);
            }
        }
        hash = text_hash(hash, ")");
    }
    Ok(hash)
}
