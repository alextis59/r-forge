use super::installed_card;
use forge_native::game::{
    Game, Player,
    Seat::{One, Two},
    card_identity::PlayerZone,
};
use forge_native::netplay::{
    Event,
    gui::{
        GuiEvent,
        delta::{DeltaChecksum, DeltaState},
    },
    match_host::{SnapshotInfo, snapshot_for_viewer},
};

#[test]
fn cardStateCaches_noticeListChangesThatBypassTheManualVersionCounters() {
    use super::PerfPatchRulesTest::trait_edit_fixture;
    use std::sync::Arc;

    let (mut game, target, printed) = trait_edit_fixture();
    let read = |game: &Game<'static>| game.copy_last_state_battlefield()[0].1.card.clone();
    let primed = read(&game);
    let check = |game: &Game<'static>, powers: &[i32], maximums: &[Option<u16>]| {
        let current = read(game);
        assert!(
            current
                .anthems
                .iter()
                .map(|rule| rule.power)
                .eq(powers.iter().copied())
        );
        assert!(
            current
                .self_damage_prevention
                .iter()
                .map(|rule| rule.maximum)
                .eq(maximums.iter().copied())
        );
        assert_eq!(
            game.player(One).battlefield[1].power_toughness(),
            Some((u16::try_from(2 + powers.iter().sum::<i32>()).unwrap(), 2))
        );
    };
    check(&game, &[], &[]);
    game.edit_intrinsic_traits(target, |raw| {
        *raw.anthems = printed.anthems.clone();
    })
    .unwrap();
    check(&game, &[1], &[]);
    game.edit_intrinsic_traits(target, |raw| {
        Arc::make_mut(raw.anthems)[0].power = 2;
        *raw.self_damage_prevention = printed.self_damage_prevention.clone();
    })
    .unwrap();
    check(&game, &[2], &[None]);
    let retained = read(&game);
    game.edit_intrinsic_traits(target, |raw| {
        *raw.anthems = Default::default();
        Arc::make_mut(raw.self_damage_prevention)[0].maximum = Some(3);
    })
    .unwrap();
    check(&game, &[], &[Some(3)]);
    game.edit_intrinsic_traits(target, |raw| {
        *raw.self_damage_prevention = Default::default();
    })
    .unwrap();
    check(&game, &[], &[]);
    assert!(primed.anthems.is_empty() && primed.self_damage_prevention.is_empty());
    assert_eq!(retained.anthems[0].power, 2);
    assert_eq!(retained.self_damage_prevention[0].maximum, None);
}

#[test]
fn cardStateCaches_stillHitWhenNothingChanged() {
    let mut game = Game::new([Player::default(), Player::default()]);
    let lord = game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Lord of Atlantis"),
    );
    let first = game.card_by_id(lord).unwrap().anthems.clone();
    let expected = installed_card("Lord of Atlantis").anthems;
    assert!(!first.is_empty());
    for _ in 0..50 {
        let view = game.copy_last_state_battlefield();
        let (_, card) = view
            .iter()
            .find(|(_, b)| b.card.game_id == Some(lord))
            .unwrap();
        assert_eq!(card.card.anthems, expected);
        assert!(std::sync::Arc::ptr_eq(&first, &card.card.anthems));
    }
}

fn populated() -> Game<'static> {
    use PlayerZone::*;
    let mut g = Game::new([Player::default(), Player::default()]);
    for seat in [One, Two] {
        for i in 0..12 {
            for (zone, name) in [
                (Hand, "Grizzly Bears"),
                (Library, "Forest"),
                (Graveyard, "Serra Angel"),
                (Exile, "Tranquil Cove"),
                (
                    Battlefield,
                    if i % 2 == 0 {
                        "Grizzly Bears"
                    } else {
                        "Forest"
                    },
                ),
            ] {
                g.add_card_to_zone(seat, zone, installed_card(name));
            }
        }
    }
    g
}

fn detail_snapshot(game: &Game, sequence: i64) -> GuiEvent {
    let info = SnapshotInfo {
        id: 1,
        title: &"Card details".into(),
        players: &["Player 1".into(), "Player 2".into()],
        viewer: One,
    };
    let snapshot = snapshot_for_viewer(game, &info, sequence).unwrap();
    GuiEvent::with_game_snapshot(1, &snapshot).unwrap()
}

fn detail_state(game: &Game, sequence: i64) -> DeltaState {
    DeltaState::from_snapshot(detail_snapshot(game, sequence).game_snapshot().unwrap()).unwrap()
}

#[test]
fn composeCardText_isThreadSafe() {
    let mut game = Game::new([Player::default(), Player::default()]);
    let cards = [
        "Grizzly Bears",
        "Serra Angel",
        "Lord of Atlantis",
        "Tranquil Cove",
        "Kalonian Hydra",
        "Jace Beleren",
    ]
    .map(|name| game.add_card_to_zone(One, PlayerZone::Battlefield, installed_card(name)))
    .map(|card| i32::try_from(card.get()).unwrap());
    let state = detail_state(&game, 0);
    let expected = cards.map(|card| state.compose_card_text(card, true));
    assert!(expected[1].contains("Flying"));
    assert!(expected[5].contains("Loyalty counters: 3"));
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        let state = &state;
        let expected = &expected;
        let mut readers = Vec::new();
        for _ in 0..8 {
            let start = &start;
            readers.push(scope.spawn(move || {
                start.wait();
                for round in 0..400 {
                    for (&card, text) in cards.iter().zip(expected) {
                        assert_eq!(
                            &state.compose_card_text(card, true),
                            text,
                            "card {card}, read {round}"
                        );
                    }
                }
            }));
        }
        for reader in readers {
            reader.join().unwrap();
        }
    });
}

#[test]
fn composeCardText_keepsTheMarkupAroundAttachmentLines() {
    use forge_native::game::{Destination, Phase, Target, depths::PermanentRef, rule_counters};

    let mut player = Player::default();
    for name in ["Grizzly Bears", "Plains", "Plains"] {
        player.put_in_play(installed_card(name));
    }
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    let bears = &game.player(One).battlefield[0];
    let bear = PermanentRef {
        controller: One,
        id: bears.id,
    };
    let bear_id = i32::try_from(bears.card.game_id.unwrap().get()).unwrap();
    let target = Target::Creature {
        controller: One,
        id: bears.id,
    };
    let aura = game.add_card_to_zone(One, PlayerZone::Hand, installed_card("Pacifism"));
    let aura_id = i32::try_from(aura.get()).unwrap();
    let hidden = game.add_card_to_zone(Two, PlayerZone::Hand, installed_card("Serra Angel"));
    let hidden_id = i32::try_from(hidden.get()).unwrap();
    let initial = detail_snapshot(&game, 0);
    let mut client = DeltaState::from_snapshot(initial.game_snapshot().unwrap()).unwrap();
    assert!(
        !client
            .compose_card_text(aura_id, true)
            .contains("*Attached to")
    );
    assert!(client.compose_card_text(hidden_id, true).is_empty());

    game.cast_main(0, target).unwrap();
    game.resolve_top().unwrap();
    game.put_rule_counters(bear, rule_counters::Kind::Shield, 1)
        .unwrap();
    let attached = detail_state(&game, 1);
    let current = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(aura))
        .unwrap();
    let body_id = current.id;
    let apply = |client: &mut DeltaState, snapshot: &DeltaState| {
        let frame =
            GuiEvent::with_state_diff(2, client, snapshot, Some(DeltaChecksum::Stable)).unwrap();
        let delta = frame.decoded_delta().unwrap();
        assert_eq!(client.apply(&delta).unwrap(), 0);
        assert_eq!(
            client.stable_checksum().unwrap(),
            snapshot.stable_checksum().unwrap()
        );
        frame
    };
    let attach = apply(&mut client, &attached);
    let line = format!("\n*Attached to Grizzly Bears ({bear_id})*");
    for view in [&attached, &client] {
        assert!(view.compose_card_text(aura_id, true).contains(&line));
        assert!(
            view.compose_card_text(bear_id, true)
                .contains(&format!("=Attached: Pacifism ({aura_id})="))
        );
        assert!(view.compose_card_text(aura_id, false).is_empty());
        assert!(
            view.compose_card_text(bear_id, true)
                .contains("Shield counters: 1")
        );
    }

    game.move_from_battlefield(One, body_id, Destination::Graveyard)
        .unwrap();
    let detach = apply(&mut client, &detail_state(&game, 2));
    if let Some(path) = std::env::var_os("FORGE_CARD_DETAIL_WIRE") {
        let mut output = std::fs::File::create(path).unwrap();
        for frame in [initial, attach, detach] {
            Event::Gui(frame).write_wire(&mut output).unwrap();
        }
    }
    assert!(!client.compose_card_text(aura_id, true).contains(&line));
    assert!(
        !client
            .compose_card_text(bear_id, true)
            .contains("=Attached:")
    );
}

#[test]
fn getCardsInGame_hasTheSameCardsInTheSameOrderAsForEachCardInGame() {
    let g = populated();
    let visited: Vec<_> = g.cards_in_game().map(|c| c.game_id.unwrap()).collect();
    assert!(visited.len() > 64);
    assert_eq!(g.all_card_ids().to_vec(), visited);
    assert_eq!(visited.len(), 120);
    assert_eq!(
        visited
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        120
    );
}

#[test]
fn cardCollectionsFromGameQueries_stayMutableAndFilterable() {
    let g = populated();
    let battlefield = g.card_ids_in_zones(&[PlayerZone::Battlefield]);
    let copy = battlefield.clone();
    let before = copy.len();
    let first = copy.get(0).unwrap();
    assert!(copy.remove(&first));
    assert!(!copy.contains(&first));
    assert!(copy.add(first));
    assert_eq!(copy.len(), before);
    let owned: usize = [One, Two]
        .into_iter()
        .map(|seat| {
            battlefield
                .iter()
                .filter(|&id| g.card_by_id(id).unwrap().owner == Some(seat))
                .count()
        })
        .sum();
    assert_eq!(owned, battlefield.len());
    assert_eq!(owned, 24);
}

#[test]
fn getCardsIn_enumSetMatchesTheDefinition_inOneZoneOrderPass() {
    use PlayerZone::*;
    let mut g = populated();
    let id = g.add_card_to_zone(One, Battlefield, installed_card("Grizzly Bears"));
    let permanent = g.player(One).battlefield.last().unwrap().id;
    g.phase_out(forge_native::game::depths::PermanentRef {
        controller: One,
        id: permanent,
    })
    .unwrap();
    let zones = std::collections::BTreeSet::from([Graveyard, Hand, Battlefield, Exile]);
    let mut expected = Vec::new();
    for zone in [Hand, Library, Graveyard, Battlefield, Exile, Command] {
        if zones.contains(&zone) {
            for seat in [One, Two] {
                expected.extend(g.player(seat).card_ids_in_zone(zone).iter());
            }
        }
    }
    assert_eq!(g.card_ids_in_zone_set(&zones).to_vec(), expected);
    assert!(!expected.contains(&id));
    assert!(g.card_ids_in_zone_set(&Default::default()).is_empty());
    let repeated = g.card_ids_in_zones(&[Hand, Hand, Graveyard]);
    assert_eq!(
        repeated.len(),
        repeated
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
    );
    for id in repeated.iter() {
        assert!(repeated.contains(&id) && !repeated.add(id));
    }
}

#[test]
fn cardCollectionsBuiltWithoutDuplicateChecks_keepTheUniquenessInvariant() {
    use PlayerZone::*;
    use forge_native::fcollection::FCollection;
    use forge_native::game::card_identity::CardId;
    fn unique(cards: FCollection<CardId>, outsider: Option<CardId>) {
        let mut seen = std::collections::HashSet::new();
        for id in cards.iter() {
            assert!(seen.insert(id));
            assert!(cards.contains(&id));
            assert!(!cards.add(id));
        }
        if let Some(out) = outsider {
            assert!(!seen.contains(&out) && !cards.contains(&out));
        }
    }
    let mut g = populated();
    let outsider = g.add_card_to_zone(One, Hand, installed_card("Command Tower"));
    unique(g.all_card_ids(), None);
    for z in [Hand, Library, Graveyard, Exile, Battlefield] {
        let out = (z == Battlefield).then_some(outsider);
        unique(g.card_ids_in_zones(&[z]), out);
        let by_player = FCollection::default();
        for s in [One, Two] {
            by_player.append_unique_collection(&g.player(s).card_ids_in_zone(z));
        }
        unique(by_player, out);
    }
    unique(g.card_ids_including_phased(&[Battlefield]), Some(outsider));
    unique(
        g.card_ids_in_zone_set(&[Hand, Battlefield, Graveyard].into()),
        None,
    );
    unique(
        g.battlefield_ids_matching(|b| b.card.has_type("Creature")),
        Some(outsider),
    );
    unique(
        g.battlefield_ids_matching(|b| b.card.colors & 16 != 0),
        Some(outsider),
    );
    let snapshot = g.copy_last_state_battlefield();
    let ids = FCollection::default();
    ids.add_all_unique(snapshot.iter().map(|(_, b)| b.card.game_id.unwrap()));
    unique(ids, None);
}
