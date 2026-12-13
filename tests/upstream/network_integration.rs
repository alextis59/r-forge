use forge_native::{
    deck::{
        DeckList,
        precons::{PreconCard, QuestPrecons},
    },
    duel::{AiPolicy, parse_card, prepare_deck_match, read_deck_list_with},
    game::{Card, Outcome, Seat},
    netplay::{
        Event,
        client::{Client, Login, MatchNotice, MatchView, Notice},
        gui::delta::{ChecksumMode, ChecksumStatus, DeltaKey, DeltaState, StateProperty},
        harness::{Harness, Observer},
        match_host::{MatchInfo, stream_ai_match},
        metrics::WireStats,
        object_stream::Value,
        read_wire,
        server::{Receive, Server},
    },
};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    net::{SocketAddr, TcpStream},
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn testDeckLoaderHasPrecons() {
    let names = QuestPrecons::installed().names().unwrap();
    assert!(!names.is_empty());
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn testDeckLoaderCanLoadDeck() {
    let precons = QuestPrecons::installed();
    for seed in 0..10 {
        let deck = precons.select(seed, super::print_database()).unwrap();
        assert!(deck.main.len() >= 40, "{}", deck.name);
        assert!(
            deck.main
                .iter()
                .any(|card| matches!(card, PreconCard::Printed(_)))
        );
    }
}

#[test]
fn testServerStartAndStop() {
    let mut server = Server::default();
    let loopback = SocketAddr::from(([127, 0, 0, 1], 0));
    assert!(!server.is_hosting());
    let bound = server.start(loopback).unwrap();
    assert!(server.is_hosting());
    assert!(server.accept().unwrap().is_none());

    let mut peer = TcpStream::connect(bound).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let (id, remote) = server.accept().unwrap().unwrap();
    assert_eq!(remote, peer.local_addr().unwrap());

    let mut frame = Vec::new();
    Event::Heartbeat.write_wire(&mut frame).unwrap();
    peer.write_all(&frame[..2]).unwrap();
    assert_eq!(server.receive(id).unwrap(), Receive::Idle);
    peer.write_all(&frame[2..]).unwrap();
    assert_eq!(
        server.receive(id).unwrap(),
        Receive::Event(Event::Heartbeat)
    );
    server.send(id, &Event::Heartbeat).unwrap();
    assert_eq!(
        server.byte_tracker().stats().total_bytes,
        frame.len() as u64
    );
    assert_eq!(read_wire(&mut peer, 1024).unwrap(), Some(Event::Heartbeat));

    server.stop();
    assert!(!server.is_hosting());
    assert_eq!(read_wire(&mut peer, 1024).unwrap(), None);
    assert_eq!(
        server.accept().unwrap_err().kind(),
        io::ErrorKind::NotConnected
    );
    assert!(TcpStream::connect(bound).is_err());
}

#[test]
fn testTrueNetworkTraffic() {
    let decks = ["Mountain", "Forest"].map(|name| {
        let land = parse_card(super::card_database().get(name).unwrap()).unwrap();
        DeckList::new(name, vec![land; 10])
    });
    let policies = [AiPolicy::default(); 2];
    let seed = 59;
    let mut game = prepare_deck_match(decks, seed, policies).unwrap();
    let mut server = Server::default();
    let address = server.start(SocketAddr::from(([127, 0, 0, 1], 0))).unwrap();
    let mut client = Client::connect(
        address,
        Login {
            username: "Remote AI".into(),
            version: Some("2.0.16".into()),
            avatar: 0,
            sleeve: 0,
            mobile: false,
        },
    )
    .unwrap();
    let (peer, _) = server.accept().unwrap().unwrap();
    assert!(
        matches!(server.receive(peer).unwrap(), Receive::Event(Event::Login { username: Some(name), .. }) if name == "Remote AI".into())
    );
    let host = std::thread::spawn(move || {
        let result = stream_ai_match(
            &mut server,
            peer,
            &mut game,
            &MatchInfo {
                id: 1,
                title: "Local vs Remote".into(),
                players: ["Local AI".into(), "Remote AI".into()],
                viewer: Seat::Two,
            },
            policies,
            seed,
        );
        (result, server.byte_tracker().stats(), game.turn)
    });

    let mut view = MatchView::default();
    let mut snapshots = 0;
    let mut deltas = 0;
    let mut opened = false;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        assert!(
            Instant::now() < deadline,
            "network game exceeded its timeout"
        );
        match client.poll() {
            Some(Notice::Received(Event::Gui(event))) => match view
                .receive(&mut client, event, ChecksumMode::Sampled)
                .unwrap()
            {
                MatchNotice::Snapshot => {
                    snapshots += 1;
                    assert!(view.game_log().is_some());
                    assert_consistent_zones(view.state().unwrap());
                }
                MatchNotice::Opened => {
                    opened = true;
                    assert_eq!(view.opened_for(), &[Seat::Two as i32]);
                }
                MatchNotice::Delta { skipped, checksum } => {
                    assert_eq!(skipped, 0);
                    assert!(matches!(checksum, ChecksumStatus::Match { .. }));
                    assert!(opened && snapshots > 0);
                    deltas += 1;
                    assert_consistent_zones(view.state().unwrap());
                }
                MatchNotice::Ended => break,
                MatchNotice::Other => {}
            },
            Some(Notice::ConnectionClosed) => {
                panic!("the client disconnected before the game ended")
            }
            _ => {}
        }
    }
    let (outcome, traffic, turn) = host.join().unwrap();
    let Outcome::Win(winner) = outcome.expect("no server pipeline send errors") else {
        panic!("minimal decks should play to a winner");
    };
    assert!(snapshots > 0 && opened && deltas > 0);
    assert_eq!(traffic.full_state_frames, snapshots);
    assert_eq!(traffic.delta_frames, deltas);
    let state = view.state().unwrap();
    let key = state.game_key().unwrap();
    assert!(
        matches!(state.property(key, "GameOver"), Some(StateProperty::Data(value)) if **value == Value::Boolean(true))
    );
    assert!(
        matches!(state.property(key, "Turn"), Some(StateProperty::Data(value)) if **value == Value::Integer(turn as i32))
    );
    let name = ["Local AI", "Remote AI"][winner as usize];
    assert!(
        matches!(state.property(key, "WinningPlayerName"), Some(StateProperty::Data(value)) if **value == Value::Text(name.into()))
    );
}

fn harness_decks() -> [DeckList<Card<'static>>; 2] {
    [
        include_str!("../../fixtures/decks/goblin_burn.dck"),
        include_str!("../../fixtures/decks/boros_lifelink.dck"),
    ]
    .map(|text| {
        let deck = read_deck_list_with(text, |name| {
            parse_card(
                super::card_database()
                    .get(name)
                    .ok_or_else(|| format!("missing {name}"))?,
            )
        })
        .unwrap();
        assert_eq!(deck.main.len(), 60);
        deck
    })
}

#[test]
fn testUnifiedHarnessLocalMode() {
    let [burn, lifelink] = harness_decks();
    let names = [burn.name.clone(), burn.name.clone()];
    let policy = [AiPolicy::default(); 2];
    let harness = Harness {
        timeout: Duration::from_secs(30),
        ..Default::default()
    };
    let local = harness
        .run([burn.clone(), burn.clone()], policy, 59)
        .unwrap();
    assert!(local.port > 0);
    assert_eq!(local.decks, names);
    assert_eq!(local.remote_clients, 0);
    assert_eq!(local.traffic, WireStats::default());
    assert_eq!(local.verified_deltas, 0);
    assert_eq!(local.tap_stats, Default::default());
    assert!(local.turns > 0);
    assert_ne!(local.outcome, Outcome::InProgress);

    let varied = [burn, lifelink];
    let baseline = harness.run(varied.clone(), policy, 59).unwrap();
    let tcp = Harness {
        observer: Observer::Tcp,
        ..harness
    }
    .run(varied, policy, 59)
    .unwrap();
    assert_eq!(tcp.remote_clients, 1);
    assert_eq!(tcp.decks, baseline.decks);
    assert_eq!((tcp.outcome, tcp.turns), (baseline.outcome, baseline.turns));
    assert_eq!(tcp.traffic.full_state_frames, 1);
    assert_eq!(tcp.traffic.delta_frames, tcp.verified_deltas);
    assert!(tcp.verified_deltas > 0 && tcp.traffic.delta_bytes > 0);
    assert!(tcp.tap_stats.checked_tap_events > 0);
    assert_eq!(tcp.tap_stats.event_state_mismatches, 0);
}

fn network_batch(flags: &[&str], include_commander: bool) -> serde_json::Value {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/decks");
    let burn = fixtures.join("goblin_burn.dck");
    let najeela = fixtures.join("najeela_warriors.dck");
    let mut command = Command::new(env!("CARGO_BIN_EXE_forge-native"));
    command
        .arg("--network-batch")
        .arg(&burn)
        .arg(&burn)
        .arg("--seed=59");
    if include_commander {
        command.arg("--commander-decks").arg(&najeela).arg(&najeela);
    }
    let output = command.args(flags).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn assert_default_batch(report: &serde_json::Value) -> HashSet<u64> {
    let entries = report["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(report["completed"], 3, "{report}");
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry["format"] == "commander")
            .count(),
        1
    );
    let mut workers = HashSet::new();
    for (index, entry) in entries.iter().enumerate() {
        assert_eq!(entry["index"], index);
        assert_eq!(entry["players"], 2);
        assert_eq!(entry["seed"], 59 + index);
        assert_eq!(entry["status"], "completed", "{entry}");
        workers.insert(entry["worker_pid"].as_u64().unwrap());
        let result = &entry["result"];
        assert_eq!(result["remote_clients"], 1);
        assert_eq!(result["traffic"]["full_state_frames"], 1);
        assert_eq!(result["traffic"]["delta_frames"], result["verified_deltas"]);
        assert!(result["verified_deltas"].as_u64().unwrap() > 0);
        assert!(result["turns"].as_u64().unwrap() > 0);
        assert_ne!(result["outcome"], "InProgress");
    }
    workers
}

#[test]
fn testConfigurableSequential() {
    let report = network_batch(&["--sequential"], true);
    assert_eq!(report["mode"], "sequential");
    assert_eq!(assert_default_batch(&report).len(), 1);

    let failed = network_batch(&["--sequential"], false);
    assert_eq!(failed["completed"], 2);
    let entries = failed["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    let commander = entries
        .iter()
        .find(|entry| entry["format"] == "commander")
        .unwrap();
    assert_eq!(commander["status"], "failed");
}

#[test]
fn testConfigurableParallel() {
    let parallel = network_batch(&["--jobs=2"], true);
    assert_eq!(parallel["mode"], "parallel");
    assert_eq!(assert_default_batch(&parallel).len(), 3);
    let sequential = network_batch(&["--sequential"], true);
    let a = parallel["entries"].as_array().unwrap();
    let b = sequential["entries"].as_array().unwrap();
    for (concurrent, serial) in a.iter().zip(b) {
        for field in ["index", "players", "format", "seed", "status"] {
            assert_eq!(
                concurrent[field], serial[field],
                "different schedule field {field}"
            );
        }
        for field in [
            "outcome",
            "turns",
            "decks",
            "verified_deltas",
            "checked_tap_events",
            "event_state_mismatches",
        ] {
            assert_eq!(
                concurrent["result"][field], serial["result"][field],
                "different match field {field}"
            );
        }
    }

    let mixed = network_batch(
        &[
            "--jobs=2",
            "--2p-games=2",
            "--3p-games=1",
            "--4p-games=1",
            "--commander-percent=0",
            "--timeout-ms=1",
        ],
        false,
    );
    assert_eq!(mixed["completed"], 0);
    let entries = mixed["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 4);
    for entry in entries {
        assert_eq!(entry["format"], "constructed");
        assert_eq!(entry["status"], "timed_out");
    }
}

#[test]
#[ignore = "network stress test exercised by the full parity audit"]
fn runQuickDeltaSyncTest() {
    let report = network_batch(
        &["--jobs=10", "--2p-games=5", "--3p-games=3", "--4p-games=2"],
        true,
    );
    assert_stress_schedule(&report, [5, 3, 2], 3, 8);
}

#[test]
#[ignore = "network stress test exercised by the full parity audit"]
fn runComprehensiveDeltaSyncTest() {
    let report = network_batch(
        &[
            "--jobs=10",
            "--2p-games=50",
            "--3p-games=30",
            "--4p-games=20",
        ],
        true,
    );
    let entries = assert_stress_schedule(&report, [50, 30, 20], 30, 90);
    for (players, count) in [2, 3, 4].into_iter().zip([50, 30, 20]) {
        let successes = entries
            .iter()
            .filter(|entry| entry["players"] == players && entry["status"] == "completed")
            .count();
        assert!(
            successes * 100 >= count * 80,
            "{players}-player successes: {successes}/{count}"
        );
    }
    let completed = report["completed"].as_u64().unwrap();
    let mut total_deltas = 0;
    let mut total_checksums = 0;
    let mut event_mismatches = 0;
    for entry in entries
        .iter()
        .filter(|entry| entry["status"] == "completed")
    {
        let result = &entry["result"];
        let checked = result["checked_tap_events"].as_u64().unwrap();
        let received = result["tap_events"].as_u64().unwrap();
        assert!(checked > 0 && checked <= received, "{entry}");
        total_deltas += result["traffic"]["delta_frames"].as_u64().unwrap();
        total_checksums += result["verified_deltas"].as_u64().unwrap();
        event_mismatches += result["event_state_mismatches"].as_u64().unwrap();
    }
    // The host sends a checksum in every delta, which the observer must verify to complete the match.
    assert_eq!(total_checksums, total_deltas);
    assert!(total_checksums >= total_deltas / (20 * 5 / 4));
    assert!(
        event_mismatches < completed * 2,
        "{event_mismatches} mismatches in {completed} completed games"
    );
}

fn assert_stress_schedule(
    report: &serde_json::Value,
    counts: [usize; 3],
    commanders: usize,
    required: u64,
) -> &[serde_json::Value] {
    let entries = report["entries"].as_array().unwrap();
    assert_eq!(entries.len(), counts.iter().sum::<usize>());
    for (players, count) in [2, 3, 4].into_iter().zip(counts) {
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry["players"] == players)
                .count(),
            count
        );
    }
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry["format"] == "commander")
            .count(),
        commanders
    );
    assert!(
        report["completed"].as_u64().unwrap() >= required,
        "{report}"
    );
    for entry in entries
        .iter()
        .filter(|entry| entry["status"] == "completed")
    {
        let players = entry["players"].as_u64().unwrap();
        let result = &entry["result"];
        assert_eq!(result["decks"].as_array().unwrap().len(), players as usize);
        assert_eq!(result["remote_clients"], players - 1);
        assert_eq!(result["traffic"]["full_state_frames"], players - 1);
        assert_eq!(result["traffic"]["delta_frames"], result["verified_deltas"]);
        assert!(result["verified_deltas"].as_u64().unwrap() >= players - 1);
        assert_ne!(result["outcome"], "InProgress");
    }
    entries
}

#[test]
fn analyzeLog() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/netplay/network-logs");
    let work = std::env::temp_dir().join(format!("forge-network-report-{}", std::process::id()));
    fs::create_dir_all(work.join("nested")).unwrap();
    let first = fixture.join("game0-2p.txt");
    let second = fixture.join("game1-3p-cmdr.txt");
    fs::copy(&first, work.join("game0-2p.txt")).unwrap();
    fs::copy(&second, work.join("nested/game1-3p-cmdr.txt")).unwrap();
    let run = |args: &[&Path]| {
        let output = Command::new(env!("CARGO_BIN_EXE_forge-native"))
            .arg("--analyze-net-log")
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let output = work.join("combined.md");
    run(&[Path::new("-o"), &output, &fixture]);
    let report = fs::read_to_string(&output).unwrap();
    for measurement in [
        "| 2 | 1 | 1 | 0 |",
        "| 1 | 1 | 1 | 1 |",
        "**Unique Decks Used:** 3",
        "| Total Turns | 20 |",
        "| Total Send Errors | 2 |",
        "| Saturation Episodes | 1 |",
        "| Delta | 40 |",
        "| FullState | 480 |",
        "**Savings (overall):** 91.7%",
        "**Savings (state only):** 91.6%",
        "| 3 | Commander | Timeout | 8 |",
        "Checksum mismatch at sequence 12 (server -42, client 99)",
        "Server breakdown base=10 afterCards=-42 final=-42",
    ] {
        assert!(
            report.contains(measurement),
            "missing {measurement} in {report}"
        );
    }
    run(&[&work]);
    let default_output = work.join("network-log-analysis.md");
    assert!(
        fs::read_to_string(&default_output)
            .unwrap()
            .contains("| 1 | 1 | 0 | 0 |")
    );
    run(&[&work, Path::new("-r")]);
    assert!(
        fs::read_to_string(&default_output)
            .unwrap()
            .contains("| 2 | 1 | 1 | 0 |")
    );
    fs::remove_dir_all(work).unwrap();
}

fn members<'a>(state: &'a DeltaState, key: DeltaKey, property: &str) -> &'a [DeltaKey] {
    match state.property(key, property) {
        Some(StateProperty::Collection(members)) => members,
        _ => panic!("missing collection {key:?}.{property}"),
    }
}

fn assert_consistent_zones(state: &DeltaState) {
    let players = members(state, state.game_key().unwrap(), "Players");
    assert_eq!(players.len(), 2);
    let mut card_ids = HashSet::new();
    for &player in players {
        for zone in ["Hand", "Library", "Battlefield", "Graveyard", "Exile"] {
            for &card in members(state, player, zone) {
                assert!(card_ids.insert(card), "card should occupy one zone");
                assert!(
                    matches!(state.property(card, "Zone"), Some(StateProperty::Data(value)) if matches!(value.as_ref(), Value::Enum(kind) if kind.name == zone.into()))
                );
                assert_eq!(
                    state.property(card, "Owner"),
                    Some(&StateProperty::Reference(player))
                );
                let expected_visible = matches!(zone, "Battlefield" | "Graveyard" | "Exile")
                    || zone == "Hand" && player == DeltaKey::Player(Seat::Two as i32);
                assert!(
                    matches!(state.property(card, "Name"), Some(StateProperty::Data(value)) if matches!(value.as_ref(), Value::Text(name) if name.0.is_empty() != expected_visible))
                );
            }
        }
    }
    assert_eq!(card_ids.len(), 20);
}
