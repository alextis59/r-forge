use super::{Class, Object, Value};
use crate::netplay::invalid;
use std::io;

#[derive(Clone, Copy)]
pub(super) enum Field {
    Boolean,
    Byte,
    Integer,
    Float,
    Long,
    Object,
}

/// Default-serialized reference data with the field order of the pinned Java class.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub(super) class: Class,
    pub(super) fields: Vec<Object>,
}

impl Record {
    pub fn class_name(&self) -> &'static str {
        self.class.name()
    }

    pub fn field_names(&self) -> impl Iterator<Item = &'static str> {
        self.class
            .fields()
            .into_iter()
            .flatten()
            .map(|(name, _)| *name)
    }

    pub(in crate::netplay) fn is_game_event(&self) -> bool {
        matches!(self.class, Class::GameEvent(_))
    }

    pub fn field(&self, name: &str) -> Option<&Value> {
        let fields = self.class.fields()?;
        let index = fields.iter().position(|(field, _)| *field == name)?;
        self.fields.get(index)?.as_deref()
    }

    /// The sender's keyword groups in their serialized iteration order.
    pub fn keyword_groups(&self) -> io::Result<&[(Object, Object)]> {
        if self.class != Class::KeywordCollectionView {
            return Err(invalid("expected a keyword collection"));
        }
        let Some(Value::SetMultimap { backing_map, .. }) = self.field("map") else {
            return Err(invalid("missing the keyword collection's multimap"));
        };
        match backing_map.as_deref() {
            Some(Value::Map(entries) | Value::CompactMap(entries)) => Ok(entries),
            _ => Err(invalid("expected the keyword collection's backing map")),
        }
    }
}

impl Class {
    pub(super) fn fields(self) -> Option<&'static [(&'static str, Field)]> {
        use Field::{Boolean, Byte, Float, Integer, Long, Object};
        match self {
            Self::CardType => Some(&[
                ("allCreatureTypes", Boolean),
                ("incomplete", Boolean),
                ("coreTypes", Object),
                ("excludedCreatureSubtypes", Object),
                ("subtypes", Object),
                ("supertypes", Object),
            ]),
            Self::ManaCost => Some(&[
                ("genericCost", Integer),
                ("hasNoCost", Boolean),
                ("compareWeight", Object),
                ("shards", Object),
                ("stringValue", Object),
            ]),
            Self::EnumSetProxy => Some(&[("elementType", Object), ("elements", Object)]),
            Self::CounterCustomType | Self::CounterKeywordType => Some(&[("keyword", Object)]),
            Self::DefaultKeywordView => Some(&[
                ("keyword", Object),
                ("original", Object),
                ("reminderText", Object),
                ("title", Object),
            ]),
            Self::KeywordCollectionView => Some(&[("map", Object)]),
            Self::LinkedHashSetSupplier => Some(&[("expectedValuesPerKey", Integer)]),
            Self::UnmodifiableCollection | Self::UnmodifiableSet => Some(&[("c", Object)]),
            Self::UnmodifiableList => Some(&[("c", Object), ("list", Object)]),
            Self::ImmutableMapForm => Some(&[("keys", Object), ("values", Object)]),
            // The compatibility segment inherits its sync field from ReentrantLock.
            Self::ConcurrentMapSegment => Some(&[("sync", Object), ("loadFactor", Float)]),
            Self::NonfairSync => Some(&[("state", Integer)]),
            Self::DeltaPacket => Some(&[
                ("checksum", Integer),
                ("sequenceNumber", Long),
                ("checksumProperties", Object),
                ("events", Object),
                ("newObjects", Object),
                ("objectDeltas", Object),
            ]),
            Self::CombatData => Some(&[
                ("bandAttackerIds", Object),
                ("bandBlockerIds", Object),
                ("bandDefenderRefs", Object),
                ("bandPlannedBlockerIds", Object),
            ]),
            Self::WrappedEvent => Some(&[("data", Object)]),
            Self::GameEvent(class) => Some(class.fields()),
            Self::EventCardRef => Some(&[
                ("id", Integer),
                ("preserveSnapshot", Boolean),
                ("imageKey", Object),
                ("name", Object),
            ]),
            Self::ZoneView => Some(&[("player", Object), ("zoneType", Object)]),
            Self::IdRef => Some(&[("id", Integer), ("typeTag", Byte)]),
            Self::Selection => Some(&[
                ("max", Integer),
                ("min", Integer),
                ("actionable", Object),
                ("cards", Object),
                ("chosen", Object),
                ("targets", Object),
            ]),
            _ => None,
        }
    }
}
