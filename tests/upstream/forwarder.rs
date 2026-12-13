use forge_native::netplay::event_forwarder::{EventForwarder, EventKind};
use std::collections::{BTreeMap, BTreeSet};

type Zones = BTreeMap<u32, &'static str>;

#[derive(Clone, Copy)]
struct Event<'a> {
    id: usize,
    class: &'a str,
    detail: &'a str,
}

impl Event<'static> {
    fn is(self, class: &str) -> bool {
        self.class.strip_prefix("forge.game.event.") == Some(class)
    }

    fn movement(self) -> Option<(u32, &'static str, &'static str)> {
        if !self.is("GameEventCardChangeZone") {
            return None;
        }
        let fields: Vec<_> = self.detail.split(':').collect();
        let [card, from, to] = fields.as_slice() else {
            panic!("invalid movement in reference trace");
        };
        Some((card.parse().unwrap(), from, to))
    }
}

struct Batch {
    events: Vec<Event<'static>>,
    zones: Zones,
}

impl Batch {
    fn moves(&self, card: u32) -> bool {
        self.events
            .iter()
            .any(|event| matches!(event.movement(), Some((id, _, _)) if id == card))
    }

    fn on_battlefield(&self, card: u32) -> bool {
        self.zones.get(&card) == Some(&"Battlefield")
    }
}

struct Trace {
    initial_zones: Zones,
    batches: Vec<Batch>,
    fired: usize,
}

impl Trace {
    fn first_batch_with(&self, class: &str) -> usize {
        self.batches
            .iter()
            .position(|batch| batch.events.iter().any(|event| event.is(class)))
            .unwrap_or_else(|| panic!("no batch contains {class}"))
    }
}

fn update_zones(zones: &mut Zones, changes: &'static str) {
    if changes == "-" {
        return;
    }
    for pair in changes.split(',') {
        let (id, zone) = pair
            .split_once(':')
            .expect("card and zone in reference trace");
        let id = id.parse().unwrap();
        if zone == "-" {
            zones.remove(&id);
        } else {
            zones.insert(id, zone);
        }
    }
}

fn zone_fingerprint(zones: &Zones) -> i32 {
    let fold = |hash: i32, word: i32| hash.wrapping_mul(31).wrapping_add(word);
    zones.iter().fold(1, |hash, (&id, zone)| {
        let name = zone.encode_utf16().map(i32::from).fold(0, fold);
        fold(fold(hash, id as i32), name)
    })
}

fn replay(trace: &'static str) -> Trace {
    let mut lines = trace.lines();
    let initial = lines.next().unwrap().strip_prefix("Z\t").unwrap();
    let mut zones = Zones::new();
    update_zones(&mut zones, initial);
    let initial_zones = zones.clone();
    let mut forwarder = EventForwarder::default();
    let mut batches: Vec<Batch> = Vec::new();
    let mut emitted = None;
    let mut fired = 0;
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        let next = match fields.as_slice() {
            ["E", class, detail, changes] => {
                assert!(
                    emitted.is_none(),
                    "Rust emitted an extra batch before {line}"
                );
                update_zones(&mut zones, changes);
                let event = Event {
                    id: fired,
                    class,
                    detail,
                };
                fired += 1;
                forwarder.push(EventKind::from_class(class), event)
            }
            ["F", changes] => {
                assert!(
                    emitted.is_none(),
                    "Rust emitted an extra batch before {line}"
                );
                update_zones(&mut zones, changes);
                forwarder.flush()
            }
            ["B", ids, state] => {
                let expected: Vec<usize> = ids.split(',').map(|id| id.parse().unwrap()).collect();
                assert_eq!(emitted.take(), Some(expected), "batch differs at {line}");
                assert_eq!(
                    zone_fingerprint(&batches.last().unwrap().zones),
                    state.parse::<i32>().unwrap(),
                    "batch state differs at {line}"
                );
                None
            }
            _ => panic!("invalid forwarder fixture row {line:?}"),
        };
        if let Some(events) = next {
            emitted = Some(events.iter().map(|event| event.id).collect());
            batches.push(Batch {
                events,
                zones: zones.clone(),
            });
        }
    }
    assert!(emitted.is_none(), "Rust emitted an extra final batch");
    Trace {
        initial_zones,
        batches,
        fired,
    }
}

macro_rules! replay_case {
    ($name:ident) => {
        replay(include_str!(concat!(
            "../../fixtures/netplay/forwarder/",
            stringify!($name),
            ".tsv"
        )))
    };
}

#[test]
fn aSpellIsSentBeforeItResolves() {
    let trace = replay_case!(aSpellIsSentBeforeItResolves);
    assert!(
        trace.first_batch_with("GameEventSpellAbilityCast")
            < trace.first_batch_with("GameEventSpellResolved")
    );
}

#[test]
fn aLandIsSentBeforeItsPlayersNextAction() {
    let trace = replay_case!(aLandIsSentBeforeItsPlayersNextAction);
    assert!(
        trace.first_batch_with("GameEventLandPlayed")
            < trace.first_batch_with("GameEventSpellAbilityCast")
    );
}

#[test]
fn aCreatureLeavesWithTheDamageThatKilledIt() {
    let trace = replay_case!(aCreatureLeavesWithTheDamageThatKilledIt);
    let damaged = trace.first_batch_with("GameEventCardDamaged");
    let batch = &trace.batches[damaged];
    let card = batch
        .events
        .iter()
        .find(|event| event.is("GameEventCardDamaged"))
        .unwrap()
        .detail
        .parse()
        .unwrap();
    assert!(batch.moves(card));
    assert!(!batch.on_battlefield(card));
    assert!(
        trace.batches[..damaged]
            .iter()
            .all(|earlier| earlier.on_battlefield(card))
    );
}

#[test]
fn anAttackIsSentBeforeItsDamage() {
    let trace = replay_case!(anAttackIsSentBeforeItsDamage);
    assert!(
        trace.first_batch_with("GameEventAttackersDeclared")
            < trace.first_batch_with("GameEventPlayerDamaged")
    );
}

#[test]
fn aResolutionIsSentBeforeTheNextTurn() {
    let trace = replay_case!(aResolutionIsSentBeforeTheNextTurn);
    assert!(
        trace.first_batch_with("GameEventSpellResolved")
            < trace.first_batch_with("GameEventTurnBegan")
    );
}

#[test]
fn aDiscardToHandSizeIsSentBeforeTheNextTurn() {
    let trace = replay_case!(aDiscardToHandSizeIsSentBeforeTheNextTurn);
    let discarded = trace
        .batches
        .iter()
        .position(|batch| {
            batch.events.iter().any(|event| {
                matches!(event.movement(), Some((card, "Hand", "Graveyard"))
            if trace.initial_zones.get(&card) == Some(&"Hand"))
            })
        })
        .expect("an original card in hand was discarded");
    assert!(discarded < trace.first_batch_with("GameEventTurnBegan"));
}

#[test]
fn everyEventIsSentOnceAndInOrder() {
    let trace = replay_case!(everyEventIsSentOnceAndInOrder);
    let sent: Vec<_> = trace
        .batches
        .iter()
        .flat_map(|batch| batch.events.iter().map(|event| event.id))
        .collect();
    assert!(trace.fired > 40);
    assert_eq!(sent.len(), trace.fired);
    assert!(sent.into_iter().eq(0..trace.fired));
}

#[test]
fn aCardChangesZoneOnlyInABatchThatSaysSo() {
    let trace = replay_case!(aCardChangesZoneOnlyInABatchThatSaysSo);
    let mut before = &trace.initial_zones;
    let mut destinations = BTreeSet::new();
    for (index, batch) in trace.batches.iter().enumerate() {
        let cards: BTreeSet<_> = before.keys().chain(batch.zones.keys()).copied().collect();
        for card in cards {
            if before.get(&card) != batch.zones.get(&card) {
                destinations.extend(batch.zones.get(&card).copied());
                assert!(
                    batch.moves(card),
                    "card {card} moved in batch {index} without its event"
                );
            }
        }
        before = &batch.zones;
    }
    for zone in ["Battlefield", "Stack", "Hand", "Graveyard"] {
        assert!(
            destinations.contains(zone),
            "expected a card to arrive in {zone}"
        );
    }
}

#[test]
fn theStackMovesOneStepAtATime() {
    let trace = replay_case!(theStackMovesOneStepAtATime);
    let mut casts = 0;
    let mut resolutions = 0;
    for batch in trace.batches {
        let mut cast_in_batch = false;
        let mut resolved_in_batch = 0;
        for event in batch.events {
            if event.is("GameEventSpellAbilityCast") {
                cast_in_batch = true;
                casts += 1;
            } else if event.is("GameEventSpellResolved") {
                assert!(!cast_in_batch);
                resolved_in_batch += 1;
                resolutions += 1;
            }
        }
        assert!(resolved_in_batch <= 1);
    }
    assert_eq!((casts, resolutions), (2, 2));
}

#[test]
fn combatWithABlockArrivesInSteps() {
    let trace = replay_case!(combatWithABlockArrivesInSteps);
    let blocks = trace.first_batch_with("GameEventBlockersDeclared");
    let damage = trace.first_batch_with("GameEventCardDamaged");
    let blocker = trace.batches[blocks]
        .events
        .iter()
        .find(|event| event.is("GameEventBlockersDeclared") && event.detail != "-")
        .unwrap()
        .detail
        .parse()
        .unwrap();
    assert!(blocks < damage);
    assert!(trace.batches[blocks].on_battlefield(blocker));
    assert!(trace.batches[damage].moves(blocker));
    assert!(!trace.batches[damage].on_battlefield(blocker));
}

#[test]
fn aTurnsDrawIsNotSentBeforeTheTurn() {
    let trace = replay_case!(aTurnsDrawIsNotSentBeforeTheTurn);
    let draw = trace
        .batches
        .iter()
        .position(|batch| {
            batch
                .events
                .iter()
                .any(|event| matches!(event.movement(), Some((_, "Library", "Hand"))))
        })
        .expect("a card was drawn");
    assert!(trace.first_batch_with("GameEventTurnBegan") <= draw);
}
