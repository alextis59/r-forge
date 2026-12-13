//! Data-only Forge object streams used inside network messages.
mod event_records;
mod read;
mod records;
mod tracked;
mod write;

use super::{JavaString, MAX_PAYLOAD, invalid};
pub use records::Record;
use std::{
    io,
    sync::{Arc, OnceLock, Weak},
};
pub use tracked::{CardState, EnumMap, EnumValue, TrackableFields, TrackedView};

const HEADER: [u8; 4] = [0xac, 0xed, 0, 5];
const MAX_DEPTH: usize = 100;
const MAX_REFERENCES: usize = 1_000_000;
const NULL: u8 = 0x70;
const REFERENCE: u8 = 0x71;
const CLASS: u8 = 0x72;
const OBJECT: u8 = 0x73;
const STRING: u8 = 0x74;
const ARRAY: u8 = 0x75;
const CLASS_OBJECT: u8 = 0x76;
const BLOCK: u8 = 0x77;
const END_BLOCK: u8 = 0x78;
const PROXY: u8 = 0x7d;
const LONG_STRING: u8 = 0x7c;
const ENUM: u8 = 0x7e;

/// A nullable Java object. References to completed objects share an Arc.
pub type Object = Option<Arc<Value>>;

pub(super) fn wire_record(class: Class, fields: Vec<Object>) -> Object {
    Some(Arc::new(Value::Record(Record { class, fields })))
}

/// A weak link within the current object graph.
#[derive(Clone, Debug)]
pub struct ObjectReference(Arc<OnceLock<Weak<Value>>>);

impl ObjectReference {
    pub(in crate::netplay) fn pending() -> Self {
        Self(Arc::new(OnceLock::new()))
    }

    pub(in crate::netplay) fn bind(&self, target: &Arc<Value>) {
        let _ = self.0.set(Arc::downgrade(target));
    }

    /// Resolve the reference if the caller still owns the target graph.
    pub fn target(&self) -> Object {
        self.0.get().and_then(Weak::upgrade)
    }
}

impl PartialEq for ObjectReference {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ObjectReference {}

/// The supported collection and scalar types. Map entries retain wire order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    Text(JavaString),
    Boolean(bool),
    Integer(i32),
    Byte(i8),
    Long(i64),
    FloatBits(u32),
    Bytes(Vec<u8>),
    Integers(Vec<i32>),
    Array(Vec<Object>),
    EnumArray(Vec<Object>),
    SegmentArray(Vec<Object>),
    List(Vec<Object>),
    ImmutableList {
        permits_null: bool,
        entries: Vec<Object>,
    },
    Map(Vec<(Object, Object)>),
    CompactMap(Vec<(Object, Object)>),
    LinkedMap {
        entries: Vec<(Object, Object)>,
        access_order: bool,
    },
    ConcurrentMap {
        segment_mask: i32,
        segment_shift: i32,
        segments: Object,
        entries: Vec<(Object, Object)>,
    },
    EmptyMap,
    SetMultimap {
        factory: Object,
        backing_map: Object,
    },
    HashMultimap(Vec<(Object, Vec<Object>)>),
    Multiset(Vec<(Object, i32)>),
    Enum(EnumValue),
    EnumType(EnumClass),
    EnumMap(EnumMap),
    TrackableCollection(Object),
    FCollection(Object),
    TrackedView(Arc<TrackedView>),
    CardState(CardState),
    GameView(TrackableFields),
    CombatView(TrackableFields),
    StackItem(TrackableFields),
    SpellAbility(TrackableFields),
    Set {
        ordered: bool,
        entries: Vec<Object>,
    },
    CompactSet {
        ordered: bool,
        entries: Vec<Object>,
    },
    Record(Record),
    Reference(ObjectReference),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnumClass {
    TrackableProperty,
    CardStateName,
    GameType,
    PhaseType,
    ZoneType,
    GamePieceType,
    ColorSet,
    CoreType,
    Supertype,
    ManaCostShard,
    CardRarity,
    CounterEnumType,
    Keyword,
    DamageType,
    EventValueChangeType,
    GameLogEntryType,
    MagicColor,
    PlanarDice,
}

impl EnumClass {
    pub(super) fn wire_name(self) -> &'static str {
        self.class().name()
    }

    fn class(self) -> Class {
        match self {
            Self::TrackableProperty => Class::TrackableProperty,
            Self::CardStateName => Class::CardStateName,
            Self::GameType => Class::GameType,
            Self::PhaseType => Class::PhaseType,
            Self::ZoneType => Class::ZoneType,
            Self::GamePieceType => Class::GamePieceType,
            Self::ColorSet => Class::ColorSet,
            Self::CoreType => Class::CoreType,
            Self::Supertype => Class::Supertype,
            Self::ManaCostShard => Class::ManaCostShard,
            Self::CardRarity => Class::CardRarity,
            Self::CounterEnumType => Class::CounterEnumType,
            Self::Keyword => Class::Keyword,
            Self::DamageType => Class::DamageType,
            Self::EventValueChangeType => Class::EventValueChangeType,
            Self::GameLogEntryType => Class::GameLogEntryType,
            Self::MagicColor => Class::MagicColor,
            Self::PlanarDice => Class::PlanarDice,
        }
    }

    fn from_class(class: Class) -> io::Result<Self> {
        match class {
            Class::TrackableProperty => Ok(Self::TrackableProperty),
            Class::CardStateName => Ok(Self::CardStateName),
            Class::GameType => Ok(Self::GameType),
            Class::PhaseType => Ok(Self::PhaseType),
            Class::ZoneType => Ok(Self::ZoneType),
            Class::GamePieceType => Ok(Self::GamePieceType),
            Class::ColorSet => Ok(Self::ColorSet),
            Class::CoreType => Ok(Self::CoreType),
            Class::Supertype => Ok(Self::Supertype),
            Class::ManaCostShard => Ok(Self::ManaCostShard),
            Class::CardRarity => Ok(Self::CardRarity),
            Class::CounterEnumType => Ok(Self::CounterEnumType),
            Class::Keyword => Ok(Self::Keyword),
            Class::DamageType => Ok(Self::DamageType),
            Class::EventValueChangeType => Ok(Self::EventValueChangeType),
            Class::GameLogEntryType => Ok(Self::GameLogEntryType),
            Class::MagicColor => Ok(Self::MagicColor),
            Class::PlanarDice => Ok(Self::PlanarDice),
            _ => Err(invalid("expected a supported view enum class")),
        }
    }

    fn matches(self, object: &Object) -> bool {
        matches!(object.as_deref(), Some(Value::Enum(value)) if value.class == self)
    }
}

/// Decode one object, using the same class-name and resource checks on nested values.
pub fn decode(bytes: &[u8]) -> io::Result<Object> {
    if bytes.len() > MAX_PAYLOAD {
        return Err(invalid("object stream exceeds size limit"));
    }
    let data = bytes
        .strip_prefix(&HEADER)
        .ok_or_else(|| invalid("expected a Java object stream header"))?;
    read::root(data, 0)
}

/// Encode one object graph with Forge thin descriptors and Java handles.
pub fn encode(object: &Object) -> io::Result<Vec<u8>> {
    write::root(object)
}

pub fn game_event_classes() -> impl ExactSizeIterator<Item = &'static str> {
    event_records::names()
}

pub(super) use read::inline as decode_inline;
pub(super) use write::inline as encode_inline;

pub(super) fn decode_reply_field(input: &[u8]) -> io::Result<Object> {
    // ReplyEvent's class descriptor and instance have already been read.
    read::root(input, 2)
}

pub(super) use write::reply_field as encode_reply_field;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum Class {
    Boolean,
    Integer,
    Byte,
    Long,
    Float,
    Number,
    Bytes,
    Integers,
    Array,
    EnumArray,
    SegmentArray,
    List,
    CollectionProxy,
    Map,
    CompactMap,
    LinkedMap,
    ConcurrentMap,
    ConcurrentMapSegment,
    ReentrantLock,
    NonfairSync,
    ReentrantLockSync,
    AbstractQueuedSynchronizer,
    AbstractOwnableSynchronizer,
    EmptyMap,
    EnumMap,
    Enum,
    TrackableProperty,
    CardStateName,
    GameType,
    PhaseType,
    ZoneType,
    GamePieceType,
    ColorSet,
    CoreType,
    Supertype,
    ManaCostShard,
    CardRarity,
    CounterEnumType,
    Keyword,
    CounterCustomType,
    CounterKeywordType,
    DefaultKeywordView,
    KeywordCollectionView,
    SetMultimap,
    HashMultimap,
    HashMultimapGwt,
    AbstractSetMultimap,
    AbstractMapBasedMultimap,
    LinkedHashSetSupplier,
    HashMultiset,
    AbstractMapBasedMultiset,
    TrackableCollection,
    FCollection,
    TrackableObject,
    GameEntityView,
    CardView,
    PlayerView,
    CardState,
    GameView,
    CombatView,
    StackItem,
    SpellAbility,
    CardType,
    ManaCost,
    EnumSetProxy,
    HashSet,
    LinkedHashSet,
    CompactSet,
    CompactLinkedSet,
    UnmodifiableCollection,
    UnmodifiableList,
    UnmodifiableSet,
    ImmutableMapForm,
    DeltaPacket,
    CombatData,
    WrappedEvent,
    GameEvent(event_records::EventClass),
    EventCardRef,
    ZoneView,
    DamageType,
    EventValueChangeType,
    GameLogEntryType,
    MagicColor,
    PlanarDice,
    IdRef,
    Selection,
}

impl Class {
    fn from_name(name: &str) -> io::Result<Self> {
        match name {
            "java.lang.Boolean" => Ok(Self::Boolean),
            "java.lang.Integer" => Ok(Self::Integer),
            "java.lang.Byte" => Ok(Self::Byte),
            "java.lang.Long" => Ok(Self::Long),
            "java.lang.Float" => Ok(Self::Float),
            "java.lang.Number" => Ok(Self::Number),
            "[B" => Ok(Self::Bytes),
            "[I" => Ok(Self::Integers),
            "[Ljava.lang.Object;" => Ok(Self::Array),
            "[Ljava.lang.Enum;" => Ok(Self::EnumArray),
            "[Ljava.util.concurrent.ConcurrentHashMap$Segment;" => Ok(Self::SegmentArray),
            "java.util.ArrayList" => Ok(Self::List),
            "java.util.CollSer" => Ok(Self::CollectionProxy),
            "java.util.HashMap" => Ok(Self::Map),
            "com.google.common.collect.CompactHashMap" => Ok(Self::CompactMap),
            "java.util.LinkedHashMap" => Ok(Self::LinkedMap),
            "java.util.concurrent.ConcurrentHashMap" => Ok(Self::ConcurrentMap),
            "java.util.concurrent.ConcurrentHashMap$Segment" => Ok(Self::ConcurrentMapSegment),
            "java.util.concurrent.locks.ReentrantLock" => Ok(Self::ReentrantLock),
            "java.util.concurrent.locks.ReentrantLock$NonfairSync" => Ok(Self::NonfairSync),
            "java.util.concurrent.locks.ReentrantLock$Sync" => Ok(Self::ReentrantLockSync),
            "java.util.concurrent.locks.AbstractQueuedSynchronizer" => {
                Ok(Self::AbstractQueuedSynchronizer)
            }
            "java.util.concurrent.locks.AbstractOwnableSynchronizer" => {
                Ok(Self::AbstractOwnableSynchronizer)
            }
            "java.util.Collections$EmptyMap" => Ok(Self::EmptyMap),
            "java.util.EnumMap" => Ok(Self::EnumMap),
            "java.lang.Enum" => Ok(Self::Enum),
            "forge.trackable.TrackableProperty" => Ok(Self::TrackableProperty),
            "forge.card.CardStateName" => Ok(Self::CardStateName),
            "forge.game.GameType" => Ok(Self::GameType),
            "forge.game.phase.PhaseType" => Ok(Self::PhaseType),
            "forge.game.zone.ZoneType" => Ok(Self::ZoneType),
            "forge.card.GamePieceType" => Ok(Self::GamePieceType),
            "forge.card.ColorSet" => Ok(Self::ColorSet),
            "forge.card.CardType$CoreType" => Ok(Self::CoreType),
            "forge.card.CardType$Supertype" => Ok(Self::Supertype),
            "forge.card.mana.ManaCostShard" => Ok(Self::ManaCostShard),
            "forge.card.CardRarity" => Ok(Self::CardRarity),
            "forge.game.card.CounterEnumType" => Ok(Self::CounterEnumType),
            "forge.game.keyword.Keyword" => Ok(Self::Keyword),
            "forge.game.card.CounterCustomType" => Ok(Self::CounterCustomType),
            "forge.game.card.CounterKeywordType" => Ok(Self::CounterKeywordType),
            "forge.game.keyword.DefaultKeywordView" => Ok(Self::DefaultKeywordView),
            "forge.game.keyword.KeywordCollectionView" => Ok(Self::KeywordCollectionView),
            "com.google.common.collect.Multimaps$CustomSetMultimap" => Ok(Self::SetMultimap),
            "com.google.common.collect.HashMultimap" => Ok(Self::HashMultimap),
            "com.google.common.collect.HashMultimapGwtSerializationDependencies" => {
                Ok(Self::HashMultimapGwt)
            }
            "com.google.common.collect.AbstractSetMultimap" => Ok(Self::AbstractSetMultimap),
            "com.google.common.collect.AbstractMapBasedMultimap" => {
                Ok(Self::AbstractMapBasedMultimap)
            }
            "com.google.common.collect.MultimapBuilder$LinkedHashSetSupplier" => {
                Ok(Self::LinkedHashSetSupplier)
            }
            "com.google.common.collect.HashMultiset" => Ok(Self::HashMultiset),
            "com.google.common.collect.AbstractMapBasedMultiset" => {
                Ok(Self::AbstractMapBasedMultiset)
            }
            "forge.trackable.TrackableCollection" => Ok(Self::TrackableCollection),
            "forge.util.collect.FCollection" => Ok(Self::FCollection),
            "forge.trackable.TrackableObject" => Ok(Self::TrackableObject),
            "forge.game.GameEntityView" => Ok(Self::GameEntityView),
            "forge.game.card.CardView" => Ok(Self::CardView),
            "forge.game.player.PlayerView" => Ok(Self::PlayerView),
            "forge.game.card.CardView$CardStateView" => Ok(Self::CardState),
            "forge.game.GameView" => Ok(Self::GameView),
            "forge.game.combat.CombatView" => Ok(Self::CombatView),
            "forge.game.spellability.StackItemView" => Ok(Self::StackItem),
            "forge.game.spellability.SpellAbilityView" => Ok(Self::SpellAbility),
            "forge.card.CardType" => Ok(Self::CardType),
            "forge.card.mana.ManaCost" => Ok(Self::ManaCost),
            "java.util.EnumSet$SerializationProxy" => Ok(Self::EnumSetProxy),
            "java.util.HashSet" => Ok(Self::HashSet),
            "java.util.LinkedHashSet" => Ok(Self::LinkedHashSet),
            "com.google.common.collect.CompactHashSet" => Ok(Self::CompactSet),
            "com.google.common.collect.CompactLinkedHashSet" => Ok(Self::CompactLinkedSet),
            "java.util.Collections$UnmodifiableCollection" => Ok(Self::UnmodifiableCollection),
            "java.util.Collections$UnmodifiableList" => Ok(Self::UnmodifiableList),
            "java.util.Collections$UnmodifiableSet" => Ok(Self::UnmodifiableSet),
            "com.google.common.collect.ImmutableMap$SerializedForm" => Ok(Self::ImmutableMapForm),
            "forge.gamemodes.net.DeltaPacket" => Ok(Self::DeltaPacket),
            "forge.gamemodes.net.DeltaPacket$CombatData" => Ok(Self::CombatData),
            "forge.gamemodes.net.TrackableSerializer$WrappedEvent" => Ok(Self::WrappedEvent),
            "forge.gamemodes.net.TrackableSerializer$EventCardRef" => Ok(Self::EventCardRef),
            "forge.game.zone.ZoneView" => Ok(Self::ZoneView),
            "forge.game.event.GameEventCardDamaged$DamageType" => Ok(Self::DamageType),
            "forge.game.event.EventValueChangeType" => Ok(Self::EventValueChangeType),
            "forge.game.GameLogEntryType" => Ok(Self::GameLogEntryType),
            "forge.card.MagicColor$Color" => Ok(Self::MagicColor),
            "forge.game.PlanarDice" => Ok(Self::PlanarDice),
            _ if name.starts_with("forge.game.event.GameEvent")
                && let Some(class) = event_records::EventClass::from_name(name) =>
            {
                Ok(Self::GameEvent(class))
            }
            "forge.gamemodes.net.TrackableSerializer$IdRef" => Ok(Self::IdRef),
            "forge.gamemodes.match.Selection" => Ok(Self::Selection),
            _ => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("unsupported Forge wire object class {name:?}"),
            )),
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Boolean => "java.lang.Boolean",
            Self::Integer => "java.lang.Integer",
            Self::Byte => "java.lang.Byte",
            Self::Long => "java.lang.Long",
            Self::Float => "java.lang.Float",
            Self::Number => "java.lang.Number",
            Self::Bytes => "[B",
            Self::Integers => "[I",
            Self::Array => "[Ljava.lang.Object;",
            Self::EnumArray => "[Ljava.lang.Enum;",
            Self::SegmentArray => "[Ljava.util.concurrent.ConcurrentHashMap$Segment;",
            Self::List => "java.util.ArrayList",
            Self::CollectionProxy => "java.util.CollSer",
            Self::Map => "java.util.HashMap",
            Self::CompactMap => "com.google.common.collect.CompactHashMap",
            Self::LinkedMap => "java.util.LinkedHashMap",
            Self::ConcurrentMap => "java.util.concurrent.ConcurrentHashMap",
            Self::ConcurrentMapSegment => "java.util.concurrent.ConcurrentHashMap$Segment",
            Self::ReentrantLock => "java.util.concurrent.locks.ReentrantLock",
            Self::NonfairSync => "java.util.concurrent.locks.ReentrantLock$NonfairSync",
            Self::ReentrantLockSync => "java.util.concurrent.locks.ReentrantLock$Sync",
            Self::AbstractQueuedSynchronizer => {
                "java.util.concurrent.locks.AbstractQueuedSynchronizer"
            }
            Self::AbstractOwnableSynchronizer => {
                "java.util.concurrent.locks.AbstractOwnableSynchronizer"
            }
            Self::EmptyMap => "java.util.Collections$EmptyMap",
            Self::EnumMap => "java.util.EnumMap",
            Self::Enum => "java.lang.Enum",
            Self::TrackableProperty => "forge.trackable.TrackableProperty",
            Self::CardStateName => "forge.card.CardStateName",
            Self::GameType => "forge.game.GameType",
            Self::PhaseType => "forge.game.phase.PhaseType",
            Self::ZoneType => "forge.game.zone.ZoneType",
            Self::GamePieceType => "forge.card.GamePieceType",
            Self::ColorSet => "forge.card.ColorSet",
            Self::CoreType => "forge.card.CardType$CoreType",
            Self::Supertype => "forge.card.CardType$Supertype",
            Self::ManaCostShard => "forge.card.mana.ManaCostShard",
            Self::CardRarity => "forge.card.CardRarity",
            Self::CounterEnumType => "forge.game.card.CounterEnumType",
            Self::Keyword => "forge.game.keyword.Keyword",
            Self::CounterCustomType => "forge.game.card.CounterCustomType",
            Self::CounterKeywordType => "forge.game.card.CounterKeywordType",
            Self::DefaultKeywordView => "forge.game.keyword.DefaultKeywordView",
            Self::KeywordCollectionView => "forge.game.keyword.KeywordCollectionView",
            Self::SetMultimap => "com.google.common.collect.Multimaps$CustomSetMultimap",
            Self::HashMultimap => "com.google.common.collect.HashMultimap",
            Self::HashMultimapGwt => {
                "com.google.common.collect.HashMultimapGwtSerializationDependencies"
            }
            Self::AbstractSetMultimap => "com.google.common.collect.AbstractSetMultimap",
            Self::AbstractMapBasedMultimap => "com.google.common.collect.AbstractMapBasedMultimap",
            Self::LinkedHashSetSupplier => {
                "com.google.common.collect.MultimapBuilder$LinkedHashSetSupplier"
            }
            Self::HashMultiset => "com.google.common.collect.HashMultiset",
            Self::AbstractMapBasedMultiset => "com.google.common.collect.AbstractMapBasedMultiset",
            Self::TrackableCollection => "forge.trackable.TrackableCollection",
            Self::FCollection => "forge.util.collect.FCollection",
            Self::TrackableObject => "forge.trackable.TrackableObject",
            Self::GameEntityView => "forge.game.GameEntityView",
            Self::CardView => "forge.game.card.CardView",
            Self::PlayerView => "forge.game.player.PlayerView",
            Self::CardState => "forge.game.card.CardView$CardStateView",
            Self::GameView => "forge.game.GameView",
            Self::CombatView => "forge.game.combat.CombatView",
            Self::StackItem => "forge.game.spellability.StackItemView",
            Self::SpellAbility => "forge.game.spellability.SpellAbilityView",
            Self::CardType => "forge.card.CardType",
            Self::ManaCost => "forge.card.mana.ManaCost",
            Self::EnumSetProxy => "java.util.EnumSet$SerializationProxy",
            Self::HashSet => "java.util.HashSet",
            Self::LinkedHashSet => "java.util.LinkedHashSet",
            Self::CompactSet => "com.google.common.collect.CompactHashSet",
            Self::CompactLinkedSet => "com.google.common.collect.CompactLinkedHashSet",
            Self::UnmodifiableCollection => "java.util.Collections$UnmodifiableCollection",
            Self::UnmodifiableList => "java.util.Collections$UnmodifiableList",
            Self::UnmodifiableSet => "java.util.Collections$UnmodifiableSet",
            Self::ImmutableMapForm => "com.google.common.collect.ImmutableMap$SerializedForm",
            Self::DeltaPacket => "forge.gamemodes.net.DeltaPacket",
            Self::CombatData => "forge.gamemodes.net.DeltaPacket$CombatData",
            Self::WrappedEvent => "forge.gamemodes.net.TrackableSerializer$WrappedEvent",
            Self::GameEvent(class) => class.name(),
            Self::EventCardRef => "forge.gamemodes.net.TrackableSerializer$EventCardRef",
            Self::ZoneView => "forge.game.zone.ZoneView",
            Self::DamageType => "forge.game.event.GameEventCardDamaged$DamageType",
            Self::EventValueChangeType => "forge.game.event.EventValueChangeType",
            Self::GameLogEntryType => "forge.game.GameLogEntryType",
            Self::MagicColor => "forge.card.MagicColor$Color",
            Self::PlanarDice => "forge.game.PlanarDice",
            Self::IdRef => "forge.gamemodes.net.TrackableSerializer$IdRef",
            Self::Selection => "forge.gamemodes.match.Selection",
        }
    }

    fn parent(self) -> Option<Self> {
        match self {
            Self::Integer | Self::Byte | Self::Long | Self::Float => Some(Self::Number),
            Self::TrackableProperty
            | Self::CardStateName
            | Self::GameType
            | Self::PhaseType
            | Self::ZoneType
            | Self::GamePieceType
            | Self::ColorSet
            | Self::CoreType
            | Self::Supertype
            | Self::ManaCostShard
            | Self::CardRarity
            | Self::CounterEnumType
            | Self::Keyword
            | Self::DamageType
            | Self::EventValueChangeType
            | Self::GameLogEntryType
            | Self::MagicColor
            | Self::PlanarDice => Some(Self::Enum),
            Self::HashMultiset => Some(Self::AbstractMapBasedMultiset),
            Self::SetMultimap => Some(Self::AbstractSetMultimap),
            Self::HashMultimap => Some(Self::HashMultimapGwt),
            Self::HashMultimapGwt => Some(Self::AbstractSetMultimap),
            Self::AbstractSetMultimap => Some(Self::AbstractMapBasedMultimap),
            Self::TrackableCollection => Some(Self::FCollection),
            Self::GameEntityView
            | Self::CardState
            | Self::GameView
            | Self::CombatView
            | Self::StackItem
            | Self::SpellAbility => Some(Self::TrackableObject),
            Self::CardView | Self::PlayerView => Some(Self::GameEntityView),
            Self::LinkedHashSet => Some(Self::HashSet),
            Self::CompactLinkedSet => Some(Self::CompactSet),
            Self::LinkedMap => Some(Self::Map),
            Self::ConcurrentMapSegment => Some(Self::ReentrantLock),
            Self::NonfairSync => Some(Self::ReentrantLockSync),
            Self::ReentrantLockSync => Some(Self::AbstractQueuedSynchronizer),
            Self::AbstractQueuedSynchronizer => Some(Self::AbstractOwnableSynchronizer),
            Self::UnmodifiableList | Self::UnmodifiableSet => Some(Self::UnmodifiableCollection),
            _ => None,
        }
    }

    fn is_array(self) -> bool {
        matches!(
            self,
            Self::Array | Self::EnumArray | Self::SegmentArray | Self::Bytes | Self::Integers
        )
    }
}
