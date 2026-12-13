use forge_native::{
    catalog::Catalog,
    duel::{parse_card, read_deck_list_with},
    game::{
        CastFrom, CombatDefender, Game, Phase, Player, Seat,
        Seat::{One, Three, Two},
        TableAttack, Target,
        depths::PermanentRef,
        table_match::{self, Mode},
    },
    netplay::{
        JavaString,
        gui::{
            GuiEvent,
            delta::{CombatBand, DeltaKey, DeltaState, StateProperty},
        },
        match_host::{SnapshotInfo, snapshot_for_viewer},
    },
};
use serde_json::Value;
use std::process::Command;

#[test]
fn headless_batches_rotate_the_starting_seat_and_finish_every_game() {
    let decks = [
        "fixtures/decks/goblin_burn.dck",
        "fixtures/decks/boros_lifelink.dck",
        "fixtures/decks/goblin_burn.dck",
        "fixtures/decks/boros_lifelink.dck",
    ];
    for (count, giant, first) in [
        (3, false, ["One", "Two", "Three", "One"]),
        (4, false, ["One", "Two", "Three", "Four"]),
        (4, true, ["One", "Three", "One", "Three"]),
    ] {
        let run = || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_forge-native"));
            command
                .args(["--table-batch", "--games=4", "--seed=59"])
                .args(&decks[..count]);
            if giant {
                command.arg("--two-headed-giant");
            }
            let output = command.output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        };
        let report = run();
        assert_eq!(
            report,
            run(),
            "the same seeds and decks must reproduce the batch"
        );
        let games = report["games"].as_array().unwrap();
        assert_eq!(games.len(), 4);
        for (index, game) in games.iter().enumerate() {
            assert_eq!(game["first"], first[index]);
            assert_eq!(game["seed"], 59 + index as u64);
            assert_ne!(game["outcome"], "InProgress");
            assert!(game["turns"].as_u64().unwrap() > 1);
            let results = game["players"].as_array().unwrap();
            assert_eq!(results.len(), count);
            if game["outcome"] != "Draw" {
                assert_eq!(
                    results.iter().filter(|&value| *value == "Won").count(),
                    if giant { 2 } else { 1 }
                );
            }
        }
    }
}

#[test]
fn commanders_keep_their_owners_and_start_with_variant_life() {
    let catalog = Catalog::installed().unwrap();
    let read = |script| {
        read_deck_list_with(script, |name| parse_card(catalog.get(name).unwrap())).unwrap()
    };
    let isamaru = read(include_str!("../fixtures/decks/isamaru.dck"));
    let yargle = read(include_str!("../fixtures/decks/yargle.dck"));
    let game = table_match::prepare(
        vec![isamaru.clone(), yargle.clone(), isamaru.clone()],
        Three,
        59,
        Mode::FreeForAll,
    )
    .unwrap();
    assert_eq!(game.active, Three);
    for &seat in game.seats() {
        assert_eq!(game.player(seat).life, 40);
        assert_eq!(
            game.player(seat).command_zone[0].commander.unwrap().owner,
            seat
        );
    }
    let game = table_match::prepare(
        vec![isamaru.clone(), yargle.clone(), isamaru, yargle],
        Seat::Four,
        59,
        Mode::TwoHeadedGiant([0, 0, 1, 1]),
    )
    .unwrap();
    assert_eq!(game.active, Three);
    for &seat in game.seats() {
        assert_eq!(game.player(seat).life, 50);
        assert_eq!(
            game.player(seat).command_zone[0].commander.unwrap().owner,
            seat
        );
    }
}

#[test]
fn goblin_guides_attack_trigger_reveals_the_actual_defenders_library() {
    let catalog = Catalog::installed().unwrap();
    let card = |name| parse_card(catalog.get(name).unwrap()).unwrap();
    let mut players = vec![Player::default(); 3];
    players[One as usize].library.push(card("Plains"));
    players[Three as usize].library.push(card("Forest"));
    players[Two as usize].put_in_play(card("Goblin Guide"));
    let mut game = Game::before_table_play(players, Two, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    game.advance().unwrap();
    let guide = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    game.declare_table_attackers(&[TableAttack {
        attacker: guide,
        defender: CombatDefender::Player(Three),
    }])
    .unwrap();
    let names = ["One", "Two", "Three"].map(JavaString::from);
    let snapshot = snapshot_for_viewer(
        &game,
        &SnapshotInfo {
            id: 1,
            title: &"Goblin Guide".into(),
            players: &names,
            viewer: Three,
        },
        0,
    )
    .unwrap();
    let wire_snapshot = GuiEvent::with_game_snapshot(0, &snapshot)
        .unwrap()
        .game_snapshot()
        .unwrap();
    let state = DeltaState::from_snapshot(wire_snapshot).unwrap();
    let guide_id = game.player(Two).battlefield[0].card.game_id.unwrap().get() as i32;
    assert_eq!(
        state.property(DeltaKey::Game(1), "CombatView"),
        Some(&StateProperty::Combat(vec![CombatBand {
            attackers: vec![DeltaKey::Card(guide_id)],
            defender: DeltaKey::Player(Three as i32),
            blockers: Vec::new(),
            planned_blockers: Vec::new(),
        }]))
    );
    assert_eq!(game.stack_size(), 1);
    for _ in 0..3 {
        table_match::step(&mut game).unwrap();
    }
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(Three).hand[0].name, "Forest");
    assert!(game.player(One).hand.is_empty());
}

#[test]
fn vendilion_clique_can_target_the_third_player() {
    let catalog = Catalog::installed().unwrap();
    let card = |name| parse_card(catalog.get(name).unwrap()).unwrap();
    let mut players = vec![Player::default(); 3];
    players[One as usize].protected_until_next_turn = true;
    players[Two as usize].hand.push(card("Vendilion Clique"));
    for _ in 0..3 {
        players[Two as usize].put_in_play(card("Island"));
    }
    players[Three as usize].hand.push(card("Hill Giant"));
    players[Three as usize].library.push(card("Forest"));
    let mut game = Game::before_table_play(players, Two, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    for seat in [Two, Three, One, Two, Three, One] {
        game.pass_priority(seat).unwrap();
    }
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(Three).hand[0].name, "Forest");
    assert_eq!(
        game.player(Three).public_library_bottom()[0].name,
        "Hill Giant"
    );
}

#[test]
fn shock_land_life_payment_considers_every_opponent() {
    let catalog = Catalog::installed().unwrap();
    let card = |name| parse_card(catalog.get(name).unwrap()).unwrap();
    for (second_is_protected, expected_life) in [(false, 18), (true, 20)] {
        let mut players = vec![Player::default(); 3];
        players[One as usize].protected_until_next_turn = true;
        players[Two as usize].protected_until_next_turn = second_is_protected;
        players[Three as usize].hand = vec![card("Steam Vents"), card("Lightning Bolt")];
        let mut game = Game::before_table_play(players, Three, &[None; 3]).unwrap();
        game.phase = Phase::Main1;
        game.play_land(0).unwrap();
        assert_eq!(game.player(Three).life, expected_life);
        assert_eq!(
            game.player(Three).battlefield[0].tapped,
            second_is_protected
        );
    }
}
