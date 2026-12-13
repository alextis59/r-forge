use super::{card_id, collection, enum_value, obj, player_ref};
use crate::{
    game::{Game, InPlay, Seat},
    netplay::{
        gui::delta::DeltaKey,
        object_stream::{EnumClass, Object, ObjectReference, Value},
    },
};
use std::{collections::HashMap, io, sync::Arc};

pub(super) struct Links {
    pub players: Vec<ObjectReference>,
    cards: HashMap<i32, ObjectReference>,
    parents: HashMap<i32, DeltaKey>,
    children: HashMap<DeltaKey, Vec<i32>>,
}

impl Links {
    pub fn from_game(game: &Game) -> io::Result<Self> {
        let mut links = Self {
            players: game
                .seats()
                .iter()
                .map(|_| ObjectReference::pending())
                .collect(),
            cards: HashMap::new(),
            parents: HashMap::new(),
            children: HashMap::new(),
        };
        for &seat in game.seats() {
            for body in game.player(seat).battlefield_including_phased() {
                let target = if let Some(player) = body.enchanted_player {
                    Some(DeltaKey::Player(player as i32))
                } else if let Some(host) = body.enchanted.or_else(|| body.equipment_target(seat)) {
                    game.player(host.controller)
                        .battlefield_including_phased()
                        .find(|other| other.id == host.id)
                        .map(|host| card_id(&host.card).map(DeltaKey::Card))
                        .transpose()?
                } else if let Some(host) = body.enchanted_graveyard {
                    game.player(host.owner)
                        .graveyard
                        .iter()
                        .find(|other| other.graveyard_id == Some(host.id))
                        .map(|host| card_id(host).map(DeltaKey::Card))
                        .transpose()?
                } else {
                    None
                };
                if let Some(target) = target {
                    let id = card_id(&body.card)?;
                    links
                        .cards
                        .entry(id)
                        .or_insert_with(ObjectReference::pending);
                    if let DeltaKey::Card(host) = target {
                        links
                            .cards
                            .entry(host)
                            .or_insert_with(ObjectReference::pending);
                    }
                    links.parents.insert(id, target);
                    links.children.entry(target).or_default().push(id);
                }
            }
        }
        Ok(links)
    }

    pub fn player(&self, seat: Seat) -> Object {
        player_ref(&self.players, seat)
    }

    pub fn parent(&self, card: i32) -> Object {
        let reference = match self.parents.get(&card)? {
            DeltaKey::Player(id) => &self.players[*id as usize],
            DeltaKey::Card(id) => self.cards.get(id)?,
            _ => return None,
        };
        obj(Value::Reference(reference.clone()))
    }

    pub fn children(&self, key: DeltaKey) -> Object {
        let ids = self.children.get(&key)?;
        collection(
            ids.iter()
                .map(|id| obj(Value::Reference(self.cards[id].clone())))
                .collect(),
        )
    }

    pub fn bind_card(&self, id: i32, view: &Arc<Value>) {
        if let Some(reference) = self.cards.get(&id) {
            reference.bind(view);
        }
    }
}

pub(super) fn counters(body: &InPlay) -> Object {
    let entries: Vec<_> = [
        ("P1P1", body.plus_one_counters),
        ("M1M1", body.minus_one_counters),
        ("CHARGE", body.charge_counters),
        ("DEPLETION", body.depletion_counters),
        ("MINING", body.mining_counters),
        ("STORAGE", body.storage_counters),
        ("ICE", body.ice_counters),
        ("LOYALTY", body.loyalty_counters),
        ("DEFENSE", body.defense_counters),
        ("AGE", body.age_counters),
        ("FADE", body.fade_counters),
        ("STUN", body.stun_counters),
        ("SHIELD", body.shield_counters),
        ("FINALITY", body.finality_counters),
        ("LORE", body.lore_counters),
        ("BURDEN", body.burden_counters),
    ]
    .into_iter()
    .filter(|&(_, count)| count > 0)
    .map(|(name, count)| {
        (
            enum_value(EnumClass::CounterEnumType, name),
            i32::from(count),
        )
    })
    .collect();
    (!entries.is_empty()).then(|| Arc::new(Value::Multiset(entries)))
}
