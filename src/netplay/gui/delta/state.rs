use super::{DecodedDelta, DecodedUpdate, checksum::property_ordinal};
use crate::netplay::{
    gui::game_view::{GameSnapshot, collection},
    invalid,
    object_stream::{
        Class, EnumClass, EnumValue, Object, Record, TrackableFields, TrackedView, Value,
    },
};
use std::{
    collections::{HashMap, HashSet, VecDeque, hash_map::Entry},
    io,
    sync::{Arc, OnceLock},
};

const CARD_STATES: &[&str] = &[
    "Original",
    "FaceDown",
    "Flipped",
    "Backside",
    "Meld",
    "LeftSplit",
    "RightSplit",
    "Secondary",
    "PreparedSpell",
    "EmptyRoom",
    "SpecializeW",
    "SpecializeU",
    "SpecializeB",
    "SpecializeR",
    "SpecializeG",
];
pub(super) const STATE_SLOTS: &[&str] = &[
    "CurrentState",
    "AlternateState",
    "LeftSplitState",
    "RightSplitState",
];

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DeltaKey {
    Card(i32),
    Player(i32),
    StackItem(i32),
    Game(i32),
    CardState { card: i32, ordinal: u8 },
}

impl DeltaKey {
    pub(super) fn id(self) -> i32 {
        match self {
            Self::Card(id) | Self::Player(id) | Self::StackItem(id) | Self::Game(id) => id,
            Self::CardState { card, .. } => card,
        }
    }

    pub fn from_wire(packed: i32) -> io::Result<Self> {
        let id = (packed << 4) >> 4;
        match (packed as u32) >> 28 {
            0 => Ok(Self::Card(id)),
            1 => Ok(Self::Player(id)),
            2 => Ok(Self::StackItem(id)),
            3 => Ok(Self::Game(id)),
            4 => card_state_key(id / 16, id % 16),
            _ => Err(invalid("unknown delta view type")),
        }
    }

    /// Encode a composite key without truncating its signed 28-bit ID.
    pub fn to_wire(self) -> io::Result<i32> {
        let (tag, id) = match self {
            Self::Card(id) => (0, id),
            Self::Player(id) => (1, id),
            Self::StackItem(id) => (2, id),
            Self::Game(id) => (3, id),
            Self::CardState { card, ordinal } => (
                4,
                card.checked_mul(16)
                    .and_then(|id| id.checked_add(i32::from(ordinal)))
                    .ok_or_else(|| invalid("card state ID exceeds delta key range"))?,
            ),
        };
        let packed = (tag << 28) | (id & 0x0fff_ffff);
        if Self::from_wire(packed).ok() != Some(self) {
            return Err(invalid(
                "view ID or state cannot be represented in a delta key",
            ));
        }
        Ok(packed)
    }
}

fn card_state_key(card: i32, ordinal: i32) -> io::Result<DeltaKey> {
    if !(0..CARD_STATES.len() as i32).contains(&ordinal) {
        return Err(invalid("unknown card state ordinal"));
    }
    Ok(DeltaKey::CardState {
        card,
        ordinal: ordinal as u8,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StateProperty {
    Data(Arc<Value>),
    Reference(DeltaKey),
    Collection(Vec<DeltaKey>),
    Combat(Vec<CombatBand>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatBand {
    pub attackers: Vec<DeltaKey>,
    pub defender: DeltaKey,
    pub blockers: Vec<DeltaKey>,
    pub planned_blockers: Vec<DeltaKey>,
}

pub(super) struct StoredProperty {
    pub(super) value: StateProperty,
    pub(super) sampled_hash: OnceLock<Option<i32>>,
}

#[derive(Default)]
pub(super) struct Properties {
    pub(super) known: Vec<(usize, StoredProperty)>,
    pub(super) other: HashMap<String, StateProperty>,
}

impl Properties {
    fn get(&self, name: &str) -> Option<&StateProperty> {
        match property_ordinal(name) {
            Some(ordinal) => self.by_ordinal(ordinal).map(|property| &property.value),
            None => self.other.get(name),
        }
    }

    pub(super) fn by_ordinal(&self, ordinal: usize) -> Option<&StoredProperty> {
        let index = self
            .known
            .binary_search_by_key(&ordinal, |(key, _)| *key)
            .ok()?;
        Some(&self.known[index].1)
    }

    fn set(&mut self, name: String, value: Option<StateProperty>) {
        if let Some(ordinal) = property_ordinal(&name) {
            let index = self.known.binary_search_by_key(&ordinal, |(key, _)| *key);
            match (index, value) {
                (Ok(index), None) => {
                    self.known.remove(index);
                }
                (Ok(index), Some(value)) => {
                    self.known[index].1 = StoredProperty {
                        value,
                        sampled_hash: OnceLock::new(),
                    };
                }
                (Err(index), Some(value)) => self.known.insert(
                    index,
                    (
                        ordinal,
                        StoredProperty {
                            value,
                            sampled_hash: OnceLock::new(),
                        },
                    ),
                ),
                (Err(_), None) => {}
            }
        } else if let Some(value) = value {
            self.other.insert(name, value);
        } else {
            self.other.remove(&name);
        }
    }
}

/// State indexed by the same composite keys in the pinned Java delta protocol.
pub struct DeltaState {
    // Keep references contained inside passive wire data alive.
    snapshot: GameSnapshot,
    sequence: i64,
    pub(super) objects: HashMap<DeltaKey, Properties>,
}

impl DeltaState {
    pub fn from_snapshot(snapshot: GameSnapshot) -> io::Result<Self> {
        let mut objects = HashMap::new();
        if let Some(view) = snapshot.view() {
            let key = DeltaKey::Game(view.id);
            objects.insert(key, snapshot_properties(view, key)?);
        }
        for view in snapshot.tracked_views()? {
            install_snapshot_view(&view, &mut objects)?;
        }
        install_stack_snapshot(snapshot.stack()?, &mut objects)?;
        Ok(Self {
            sequence: snapshot.sequence,
            snapshot,
            objects,
        })
    }

    pub fn sequence(&self) -> i64 {
        self.sequence
    }

    pub fn game_key(&self) -> Option<DeltaKey> {
        self.snapshot.view().map(|view| DeltaKey::Game(view.id))
    }

    pub fn property(&self, key: DeltaKey, name: &str) -> Option<&StateProperty> {
        self.objects.get(&key)?.get(name)
    }

    pub(super) fn properties(&self, key: DeltaKey) -> Option<&Properties> {
        self.objects.get(&key)
    }

    /// Validate the packet before changing state. Return the number of skipped object updates.
    pub fn apply(&mut self, delta: &DecodedDelta) -> io::Result<usize> {
        let mut created = delta
            .new_objects
            .iter()
            .map(|update| DeltaKey::from_wire(update.key))
            .collect::<io::Result<HashSet<_>>>()?;
        let orphan_states: Vec<_> = created
            .iter()
            .copied()
            .filter(|key| {
                matches!(key, DeltaKey::CardState { card, .. }
                if !self.objects.contains_key(&DeltaKey::Card(*card))
                    && !created.contains(&DeltaKey::Card(*card)))
            })
            .collect();
        for key in &orphan_states {
            created.remove(key);
        }
        let mut skipped = orphan_states.len();
        let mut new_objects: Vec<_> = delta.new_objects.iter().collect();
        new_objects.sort_by_key(|update| update.key);
        let mut operations = Vec::new();
        for (update, reset) in new_objects
            .into_iter()
            .map(|update| (update, true))
            .chain(delta.updates.iter().map(|update| (update, false)))
        {
            let key = DeltaKey::from_wire(update.key)?;
            if reset && !created.contains(&key) {
                continue;
            }
            if !created.contains(&key) && !self.objects.contains_key(&key) {
                skipped += 1;
                continue;
            }
            operations.push(prepare(update, key, reset)?);
        }
        for operation in &operations {
            for (_, property) in &operation.properties {
                if let Some(StateProperty::Reference(key @ DeltaKey::CardState { .. })) = property {
                    created.insert(*key);
                }
            }
        }
        let known = |key: &DeltaKey| created.contains(key) || self.objects.contains_key(key);
        for operation in &mut operations {
            for (_, property) in &mut operation.properties {
                match property {
                    Some(StateProperty::Reference(key)) if !known(key) => *property = None,
                    Some(StateProperty::Collection(keys)) => keys.retain(known),
                    Some(StateProperty::Combat(bands)) => {
                        bands.retain(|band| {
                            band.defender == DeltaKey::Card(-1) || known(&band.defender)
                        });
                        for band in bands {
                            band.attackers.retain(known);
                            band.blockers.retain(known);
                            band.planned_blockers.retain(known);
                        }
                    }
                    _ => {}
                }
            }
        }
        for key in created {
            self.objects.entry(key).or_default();
        }
        for operation in operations {
            self.apply_update(operation);
        }
        if delta.sequence >= 0 {
            self.sequence = delta.sequence;
        }
        Ok(skipped)
    }

    fn apply_update(&mut self, update: PreparedUpdate) {
        if update.reset {
            self.objects.insert(update.key, Properties::default());
        }
        for (name, value) in update.properties {
            if matches!(update.key, DeltaKey::Player(_))
                && let Some(zone) = physical_zone(&name)
                && let Some(StateProperty::Collection(cards)) = &value
            {
                let zone = StateProperty::Data(Arc::new(Value::Enum(EnumValue {
                    class: EnumClass::ZoneType,
                    name: zone.into(),
                })));
                for card in cards {
                    self.objects
                        .entry(*card)
                        .or_default()
                        .set("Zone".into(), Some(zone.clone()));
                }
            }
            self.objects.entry(update.key).or_default().set(name, value);
        }
    }
}

fn install_snapshot_view(
    view: &TrackedView,
    objects: &mut HashMap<DeltaKey, Properties>,
) -> io::Result<()> {
    let key = view_key(view);
    objects.insert(key, snapshot_properties(view.fields(), key)?);
    if let DeltaKey::Card(card) = key {
        for slot in STATE_SLOTS {
            if let Some(Value::CardState(state)) = view.fields().property(slot) {
                let key = state_key(card, &state.state)?;
                objects.insert(key, snapshot_properties(&state.fields, key)?);
            }
        }
    }
    Ok(())
}

fn install_stack_snapshot(
    items: &[Object],
    objects: &mut HashMap<DeltaKey, Properties>,
) -> io::Result<()> {
    let mut pending = VecDeque::new();
    for item in items {
        pending.push_back(
            item.clone()
                .ok_or_else(|| invalid("missing stack snapshot item"))?,
        );
    }
    while let Some(item) = pending.pop_front() {
        let item = match item.as_ref() {
            Value::Reference(reference) => reference
                .target()
                .ok_or_else(|| invalid("expired stack snapshot reference"))?,
            _ => item,
        };
        let Value::StackItem(fields) = item.as_ref() else {
            return Err(invalid("expected a full snapshot stack item"));
        };
        let key = DeltaKey::StackItem(fields.id);
        let Entry::Vacant(entry) = objects.entry(key) else {
            continue;
        };
        entry.insert(snapshot_properties(fields, key)?);
        // A spell's card can be on the global stack, outside every player's zones.
        if let Some(source) = fields.property_object("SourceCard") {
            let source = match source.as_ref() {
                Value::Reference(reference) => reference
                    .target()
                    .ok_or_else(|| invalid("expired stack source card reference"))?,
                _ => Arc::clone(source),
            };
            let Value::TrackedView(view) = source.as_ref() else {
                return Err(invalid("expected a full source card view"));
            };
            if !objects.contains_key(&view_key(view)) {
                install_snapshot_view(view, objects)?;
            }
        }
        if let Some(sub) = fields.property_object("SubInstance") {
            pending.push_back(Arc::clone(sub));
        }
        for target in collection(fields.property("TargetStackItems"))? {
            pending.push_back(
                target
                    .clone()
                    .ok_or_else(|| invalid("missing targeted stack view"))?,
            );
        }
    }
    Ok(())
}

struct PreparedUpdate {
    key: DeltaKey,
    reset: bool,
    properties: Vec<(String, Option<StateProperty>)>,
}

fn prepare(update: &DecodedUpdate, key: DeltaKey, reset: bool) -> io::Result<PreparedUpdate> {
    let properties = update
        .properties
        .iter()
        .map(|(name, value)| Ok((name.clone(), normalize(key, name, value)?)))
        .collect::<io::Result<_>>()?;
    Ok(PreparedUpdate {
        key,
        reset,
        properties,
    })
}

fn snapshot_properties(fields: &TrackableFields, target: DeltaKey) -> io::Result<Properties> {
    let Some(Value::EnumMap(map)) = fields.properties.as_deref() else {
        return Err(invalid("expected snapshot properties"));
    };
    let mut properties = Properties::default();
    for (name, value) in &map.entries {
        let Some(Value::Enum(name)) = name.as_deref() else {
            return Err(invalid("expected snapshot property name"));
        };
        let name = String::from_utf16(&name.name.0)
            .map_err(|_| invalid("invalid snapshot property name"))?;
        if let Some(property) = normalize(target, &name, value)? {
            properties.set(name, Some(property));
        }
    }
    Ok(properties)
}

#[derive(Clone, Copy)]
enum Kind {
    Card,
    Player,
    StackItem,
}

impl Kind {
    fn key(self, id: i32) -> DeltaKey {
        match self {
            Self::Card => DeltaKey::Card(id),
            Self::Player => DeltaKey::Player(id),
            Self::StackItem => DeltaKey::StackItem(id),
        }
    }
}

enum Relationship {
    One(Kind),
    Many(Kind),
    Entity,
    CardState,
}

fn relationship(name: &str) -> Option<Relationship> {
    use Kind::{Card, Player, StackItem};
    use Relationship::{CardState, Entity, Many, One};
    Some(match name {
        "Owner" | "Controller" | "PlanarPlayer" | "ChosenPlayer" | "PromisedGift"
        | "ProtectingPlayer" | "MindSlaveMaster" | "ActivatingPlayer" | "PlayerTurn" => One(Player),
        "CloneOrigin" | "ExiledWith" | "PreparedSpell" | "Haunting" | "PairedWith" | "HostCard"
        | "SourceCard" => One(Card),
        "SubInstance" => One(StackItem),
        "Players" | "Opponents" | "SharedTeam" | "PlayerMayLook" | "TargetPlayers" => Many(Player),
        "Stack" | "TargetStackItems" => Many(StackItem),
        "AttachedCards"
        | "MergedCardsCollection"
        | "ChosenCards"
        | "EncodedCards"
        | "UntilLeavesBattlefield"
        | "GainControlTargets"
        | "ImprintedCards"
        | "ExiledCards"
        | "HauntedBy"
        | "MustBlockCards"
        | "Commander"
        | "Ante"
        | "Battlefield"
        | "Command"
        | "Exile"
        | "Flashback"
        | "Graveyard"
        | "Hand"
        | "Library"
        | "Sideboard"
        | "PlanarDeck"
        | "SchemeDeck"
        | "AttractionDeck"
        | "ContraptionDeck"
        | "Junkyard"
        | "StickerSheets"
        | "TargetCards" => Many(Card),
        "EntityAttachedTo" => Entity,
        "CurrentState" | "AlternateState" | "LeftSplitState" | "RightSplitState" => CardState,
        _ => return None,
    })
}

fn normalize(target: DeltaKey, name: &str, value: &Object) -> io::Result<Option<StateProperty>> {
    let Some(value) = value else { return Ok(None) };
    if name == "CombatView" {
        let bands = match value.as_ref() {
            Value::CombatView(combat) => snapshot_combat_bands(combat)?,
            Value::Record(record) if record.class_name() == Class::CombatData.name() => {
                read_combat_bands(record)?
            }
            _ => return Err(invalid("expected a combat view or delta")),
        };
        return Ok(Some(StateProperty::Combat(bands)));
    }
    let field = match relationship(name) {
        Some(Relationship::One(kind)) => StateProperty::Reference(reference_key(value, kind)?),
        Some(Relationship::Many(kind)) => {
            let values = match value.as_ref() {
                Value::List(values)
                | Value::ImmutableList {
                    entries: values, ..
                } => values,
                Value::TrackableCollection(list) => match list.as_deref() {
                    Some(Value::List(values)) => values,
                    _ => return Err(invalid("expected a backing list for the referenced views")),
                },
                _ => return Err(invalid("expected a collection of view references")),
            };
            let mut keys = Vec::new();
            let mut seen = HashSet::new();
            for value in values {
                let Some(value) = value else { continue };
                if matches!(value.as_ref(), Value::Integer(-1)) {
                    continue;
                }
                let key = reference_key(value, kind)?;
                if seen.insert(key) {
                    keys.push(key);
                }
            }
            StateProperty::Collection(keys)
        }
        Some(Relationship::Entity) => {
            let key = match value.as_ref() {
                Value::Integers(values) => match values.as_slice() {
                    [0, id] => DeltaKey::Card(*id),
                    [1, id] => DeltaKey::Player(*id),
                    _ => return Err(invalid("invalid delta entity reference")),
                },
                other => snapshot_key(other)?,
            };
            StateProperty::Reference(key)
        }
        Some(Relationship::CardState) => {
            let DeltaKey::Card(card) = target else {
                return Err(invalid("card state assignment has no card"));
            };
            let key = match value.as_ref() {
                Value::Integer(ordinal) => card_state_key(card, *ordinal)?,
                Value::CardState(state) => state_key(card, &state.state)?,
                _ => return Err(invalid("expected a card state or ordinal")),
            };
            StateProperty::Reference(key)
        }
        None => StateProperty::Data(Arc::clone(value)),
    };
    Ok(Some(field))
}

fn read_combat_bands(record: &Record) -> io::Result<Vec<CombatBand>> {
    fn list(value: Option<&Value>) -> io::Result<&[Object]> {
        match value {
            Some(Value::List(list) | Value::ImmutableList { entries: list, .. }) => Ok(list),
            _ => Err(invalid("expected a combat band list")),
        }
    }

    fn cards(value: Option<&Value>) -> io::Result<Vec<DeltaKey>> {
        let mut keys = Vec::new();
        let mut seen = HashSet::new();
        for value in list(value)? {
            let Some(Value::Integer(id)) = value.as_deref() else {
                return Err(invalid("expected a combat card ID"));
            };
            if seen.insert(*id) {
                keys.push(DeltaKey::Card(*id));
            }
        }
        Ok(keys)
    }

    let attackers = list(record.field("bandAttackerIds"))?;
    let defenders = list(record.field("bandDefenderRefs"))?;
    let blockers = list(record.field("bandBlockerIds"))?;
    let planned = list(record.field("bandPlannedBlockerIds"))?;
    if [defenders.len(), blockers.len(), planned.len()]
        .iter()
        .any(|&count| count != attackers.len())
    {
        return Err(invalid("combat band list lengths differ"));
    }
    attackers
        .iter()
        .zip(defenders)
        .zip(blockers)
        .zip(planned)
        .map(|(((attackers, defender), blockers), planned)| {
            let defender = match defender.as_deref() {
                Some(Value::Integers(defender)) => match defender.as_slice() {
                    [0 | 1, -1] => DeltaKey::Card(-1),
                    [0, id] => DeltaKey::Card(*id),
                    [1, id] => DeltaKey::Player(*id),
                    _ => return Err(invalid("invalid combat defender reference")),
                },
                _ => return Err(invalid("expected a combat defender reference")),
            };
            Ok(CombatBand {
                defender,
                attackers: cards(attackers.as_deref())?,
                blockers: blockers
                    .as_deref()
                    .map(|list| cards(Some(list)))
                    .transpose()?
                    .unwrap_or_default(),
                planned_blockers: planned
                    .as_deref()
                    .map(|list| cards(Some(list)))
                    .transpose()?
                    .unwrap_or_default(),
            })
        })
        .collect()
}

fn snapshot_combat_bands(combat: &TrackableFields) -> io::Result<Vec<CombatBand>> {
    fn entries<'a>(combat: &'a TrackableFields, name: &str) -> io::Result<&'a [(Object, Object)]> {
        match combat.property(name) {
            Some(Value::ConcurrentMap { entries, .. }) => Ok(entries),
            _ => Err(invalid("expected a combat view map")),
        }
    }

    fn cards(value: &Object) -> io::Result<Vec<DeltaKey>> {
        let Some(Value::FCollection(list)) = value.as_deref() else {
            return Err(invalid("expected a full combat card collection"));
        };
        let Some(Value::List(list)) = list.as_deref() else {
            return Err(invalid("missing the combat card collection's backing list"));
        };
        list.iter()
            .map(|card| {
                let card = card
                    .as_deref()
                    .ok_or_else(|| invalid("missing combat card"))?;
                match snapshot_key(card)? {
                    key @ DeltaKey::Card(_) => Ok(key),
                    _ => Err(invalid("expected a card in the combat collection")),
                }
            })
            .collect()
    }

    fn blockers(
        combat: &TrackableFields,
        name: &str,
    ) -> io::Result<HashMap<Vec<DeltaKey>, Vec<DeltaKey>>> {
        let mut blockers = HashMap::new();
        for (band, assigned) in entries(combat, name)? {
            if blockers.insert(cards(band)?, cards(assigned)?).is_some() {
                return Err(invalid("duplicate blocking assignment"));
            }
        }
        Ok(blockers)
    }

    let mut declared = blockers(combat, "BandsWithBlockers")?;
    let mut planned = blockers(combat, "BandsWithPlannedBlockers")?;
    let mut bands = Vec::new();
    for (band, defender) in entries(combat, "BandsWithDefenders")? {
        let attackers = cards(band)?;
        let defender = defender
            .as_deref()
            .ok_or_else(|| invalid("missing combat defender"))?;
        let defender = snapshot_key(defender)?;
        bands.push(CombatBand {
            defender,
            blockers: declared
                .remove(&attackers)
                .ok_or_else(|| invalid("missing combat blockers"))?,
            planned_blockers: planned
                .remove(&attackers)
                .ok_or_else(|| invalid("missing planned blockers"))?,
            attackers,
        });
    }
    if !declared.is_empty() || !planned.is_empty() {
        return Err(invalid("blocking assignment has no attacking band"));
    }
    Ok(bands)
}

fn snapshot_key(value: &Value) -> io::Result<DeltaKey> {
    fn key(value: &Value) -> io::Result<DeltaKey> {
        match value {
            Value::TrackedView(view) => Ok(view_key(view)),
            Value::StackItem(item) => Ok(DeltaKey::StackItem(item.id)),
            _ => Err(invalid("expected a snapshot view reference")),
        }
    }
    match value {
        Value::Reference(reference) => {
            let target = reference
                .target()
                .ok_or_else(|| invalid("expired snapshot view reference"))?;
            key(&target)
        }
        _ => key(value),
    }
}

fn reference_key(value: &Value, kind: Kind) -> io::Result<DeltaKey> {
    if let Value::Integer(id) = value {
        return Ok(kind.key(*id));
    }
    let key = snapshot_key(value)?;
    if std::mem::discriminant(&key) != std::mem::discriminant(&kind.key(0)) {
        return Err(invalid("delta reference has the wrong view type"));
    }
    Ok(key)
}

fn view_key(view: &TrackedView) -> DeltaKey {
    match view {
        TrackedView::Card { fields, .. } => DeltaKey::Card(fields.id),
        TrackedView::Player(fields) => DeltaKey::Player(fields.id),
    }
}

fn state_key(card: i32, state: &Object) -> io::Result<DeltaKey> {
    let Some(Value::Enum(state)) = state.as_deref() else {
        return Err(invalid("expected the snapshot card state name"));
    };
    if state.class != EnumClass::CardStateName {
        return Err(invalid("incorrect snapshot card state type"));
    }
    let ordinal = CARD_STATES
        .iter()
        .position(|name| state.name.0.iter().copied().eq(name.encode_utf16()))
        .ok_or_else(|| invalid("unknown snapshot card state name"))?;
    card_state_key(card, ordinal as i32)
}

fn physical_zone(name: &str) -> Option<&'static str> {
    match name {
        "Hand" => Some("Hand"),
        "Library" => Some("Library"),
        "Graveyard" => Some("Graveyard"),
        "Battlefield" => Some("Battlefield"),
        "Exile" => Some("Exile"),
        "Command" => Some("Command"),
        "Ante" => Some("Ante"),
        "Sideboard" => Some("Sideboard"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netplay::{Event, read_wire};

    fn update(key: i32, properties: &[(&str, Value)]) -> DecodedUpdate {
        DecodedUpdate {
            key,
            properties: properties
                .iter()
                .map(|(name, value)| ((*name).into(), Some(Arc::new(value.clone()))))
                .collect(),
        }
    }

    fn ids(values: &[i32]) -> Value {
        Value::List(
            values
                .iter()
                .map(|id| Some(Arc::new(Value::Integer(*id))))
                .collect(),
        )
    }

    #[test]
    fn composite_keys_preserve_signed_ids_and_card_state_ordinals() {
        let cases = [
            (DeltaKey::Card(-1), 0x0fff_ffff),
            (DeltaKey::Player(0x07ff_ffff), 0x17ff_ffff),
            (DeltaKey::StackItem(-0x0800_0000), 0x2800_0000),
            (DeltaKey::Game(29), 0x3000_001d),
            (
                DeltaKey::CardState {
                    card: 23,
                    ordinal: 4,
                },
                0x4000_0174,
            ),
            (
                DeltaKey::CardState {
                    card: -1,
                    ordinal: 0,
                },
                0x4fff_fff0,
            ),
        ];
        for (key, packed) in cases {
            assert_eq!(key.to_wire().unwrap(), packed);
            assert_eq!(DeltaKey::from_wire(packed).unwrap(), key);
        }
        assert!(DeltaKey::Card(0x0800_0000).to_wire().is_err());
        assert!(
            DeltaKey::CardState {
                card: 0,
                ordinal: 15
            }
            .to_wire()
            .is_err()
        );
        assert!(
            DeltaKey::CardState {
                card: -1,
                ordinal: 4
            }
            .to_wire()
            .is_err()
        );
    }

    #[test]
    fn registers_new_views_before_links_and_validates_before_applying() {
        let frame = include_bytes!("../../../../fixtures/netplay/resume.wire");
        let Some(Event::Gui(event)) = read_wire(&mut frame.as_slice(), frame.len()).unwrap() else {
            panic!("expected a Java snapshot");
        };
        let mut state = DeltaState::from_snapshot(event.game_snapshot().unwrap()).unwrap();
        let game = state.game_key().unwrap();
        let DeltaKey::Game(id) = game else {
            panic!("expected the game key")
        };
        let game_wire_key = 0x3000_0000 | id;
        let player = DeltaKey::Player(1);
        let card = DeltaKey::Card(17);
        let player_wire_key = 0x1000_0001;
        let delta = DecodedDelta {
            sequence: 3,
            checksum: 0,
            checksum_properties: None,
            new_objects: vec![
                update(
                    player_wire_key,
                    &[("Battlefield", ids(&[17])), ("Life", Value::Integer(20))],
                ),
                update(
                    17,
                    &[
                        ("Controller", Value::Integer(1)),
                        ("CurrentState", Value::Integer(0)),
                    ],
                ),
            ],
            updates: vec![update(game_wire_key, &[("Players", ids(&[1]))])],
            events: None,
        };
        assert_eq!(state.apply(&delta).unwrap(), 0);
        assert_eq!(state.sequence(), 3);
        assert!(matches!(state.property(card, "Controller"),
            Some(StateProperty::Reference(key)) if *key == player));
        assert!(matches!(state.property(card, "Zone"),
            Some(StateProperty::Data(value)) if matches!(value.as_ref(),
                Value::Enum(zone) if zone.name == "Battlefield".into())));
        assert!(matches!(state.property(game, "Players"),
            Some(StateProperty::Collection(keys)) if keys == &[player]));

        let bad = DecodedDelta {
            sequence: 4,
            new_objects: Vec::new(),
            updates: vec![
                update(player_wire_key, &[("Life", Value::Integer(99))]),
                update(game_wire_key, &[("Players", Value::Text("invalid".into()))]),
            ],
            ..delta
        };
        assert!(state.apply(&bad).is_err());
        assert_eq!(state.sequence(), 3);
        assert!(matches!(state.property(player, "Life"),
            Some(StateProperty::Data(value)) if matches!(value.as_ref(), Value::Integer(20))));
    }
}
