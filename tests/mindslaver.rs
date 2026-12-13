use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, main_phase_with_limit, parse_card, play_ai_phase},
    game::{
        Card, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    },
    netplay::{
        gui::{
            GuiEvent,
            delta::{DeltaKey, DeltaState, StateProperty},
        },
        match_host::{SnapshotInfo, snapshot_for_viewer},
        object_stream::Value,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for name in board {
        player.put_in_play(card(name));
    }
    player.hand = hand.iter().map(|name| card(name)).collect();
    player.library = vec![card("Island"); 12];
    player
}

fn mindslaver_play(game: &Game<'static>, owner: Seat, target: Seat) -> Play {
    let id = game
        .player(owner)
        .battlefield
        .iter()
        .find(|body| body.card.name == "Mindslaver")
        .unwrap()
        .id;
    Play {
        source: PermanentRef {
            controller: owner,
            id,
        },
        ability: 0,
        targets: Targets::Player(target),
    }
}

fn activate(game: &mut Game<'static>, owner: Seat, target: Seat) {
    game.activate_board_ability(mindslaver_play(game, owner, target))
        .unwrap();
}

fn advance_to(game: &mut Game<'static>, seat: Seat, phase: Phase) {
    for _ in 0..64 {
        if (game.active, game.phase) == (seat, phase) {
            return;
        }
        game.resolve_stack().unwrap();
        game.advance().unwrap();
    }
    panic!("did not reach {seat:?} {phase:?}");
}

#[test]
fn mindslaver_trace() {
    let controller = player(&["Mindslaver", "Island", "Island", "Island", "Island"], &[]);
    let target = player(&[], &["Lightning Bolt"]);
    let mut game = Game::before_first_upkeep([controller, target], One);
    game.phase = Phase::Main1;

    activate(&mut game, One, Two);
    assert_eq!(game.stack_size(), 1);
    assert!(matches!(
        game.stack_targets().last(),
        Some((One, Target::Ability(_)))
    ));
    assert_eq!(game.decision_controller(Two), Two);
    assert_eq!(game.player(One).graveyard[0].name, "Mindslaver");
    println!("TRACE mindslaver|sacrificed|true");
    game.resolve_top().unwrap();
    assert_eq!(game.decision_controller(Two), Two);
    println!("TRACE mindslaver|resolved-before-turn|false");

    let mut history = game.checkpoint_history();
    let checkpoint = history
        .capture(&game)
        .expect("checkpoint before the controlled turn");
    advance_to(&mut game, Two, Phase::Upkeep);
    assert_eq!(game.decision_controller(Two), One);
    assert_eq!(
        game.visible_hand(One, Two).unwrap()[0].name,
        "Lightning Bolt"
    );
    assert_eq!(
        game.sample_hidden_for(One, 43).player(Two).hand[0].name,
        "Lightning Bolt"
    );
    println!("TRACE mindslaver|incoming-turn|true");
    advance_to(&mut game, Two, Phase::End);
    assert_eq!(game.decision_controller(Two), One);
    println!("TRACE mindslaver|end-step|true");
    advance_to(&mut game, One, Phase::Upkeep);
    assert_eq!(game.decision_controller(Two), Two);
    assert!(game.visible_hand(One, Two).is_none());
    println!("TRACE mindslaver|following-turn|false");
    assert!(history.restore(&mut game, &checkpoint));
    advance_to(&mut game, Two, Phase::Upkeep);
    assert_eq!(game.decision_controller(Two), One);
}

#[test]
fn wire_snapshots_reveal_the_hand_only_to_the_owner_and_current_controller() {
    use Seat::Three;
    let caster = player(&["Mindslaver", "Island", "Island", "Island", "Island"], &[]);
    let target = player(&[], &["Lightning Bolt"]);
    let mut game = Game::before_table_play(
        vec![caster, target, player(&[], &[])],
        One,
        &[None, None, None],
    )
    .unwrap();
    game.phase = Phase::Main1;
    activate(&mut game, One, Two);
    let key = DeltaKey::Card(game.player(Two).hand[0].game_id.unwrap().get() as i32);
    let read = |game: &Game, viewer: Seat| {
        let snapshot = snapshot_for_viewer(
            game,
            &SnapshotInfo {
                id: 1,
                title: &"Mindslaver".into(),
                players: &["One".into(), "Two".into(), "Three".into()],
                viewer,
            },
            0,
        )
        .unwrap();
        let decoded = GuiEvent::with_game_snapshot(0, &snapshot)
            .unwrap()
            .game_snapshot()
            .unwrap();
        DeltaState::from_snapshot(decoded).unwrap()
    };
    let check = |game: &Game, viewer, name: &str| {
        let state = read(game, viewer);
        assert!(
            matches!(state.property(key, "Name"), Some(StateProperty::Data(value))
            if matches!(value.as_ref(), Value::Text(value) if *value == name.into()))
        );
    };
    check(&game, One, "");
    advance_to(&mut game, Two, Phase::Upkeep);
    check(&game, One, "Lightning Bolt");
    check(&game, Two, "Lightning Bolt");
    check(&game, Three, "");
    advance_to(&mut game, Three, Phase::Upkeep);
    check(&game, One, "");
}

#[test]
fn controlling_ai_removes_the_targets_creature_and_holds_their_other_creature_back() {
    let controller = player(&["Mindslaver", "Island", "Island", "Island", "Island"], &[]);
    let target = player(
        &["Mountain", "Grizzly Bears", "Silvercoat Lion"],
        &["Lightning Bolt", "Mountain"],
    );
    let mut game = Game::before_first_upkeep([controller, target], One);
    game.phase = Phase::Main1;
    activate(&mut game, One, Two);
    advance_to(&mut game, Two, Phase::Main1);

    let policy = AiPolicy::default();
    main_phase_with_limit(&mut game, policy, 8).unwrap();
    assert!(
        game.player(Two)
            .graveyard
            .iter()
            .any(|c| matches!(c.name, "Grizzly Bears" | "Silvercoat Lion"))
    );
    assert_eq!(game.player(One).life, 20);
    assert_eq!(game.player(Two).battlefield.len(), 2);
    game.advance().unwrap();
    play_ai_phase(&mut game, &Sessions::default(), &[policy; 2], 42).unwrap();
    assert_eq!(game.player(One).life, 20);
}

#[test]
fn mindslaver_and_academy_ruins_repeat_the_lock_through_the_normal_ai_turn_driver() {
    let mut mana = vec!["Island"; 12];
    mana.push("Academy Ruins");
    let controller = player(&mana, &["Mindslaver"]);
    let target = player(&["Grizzly Bears"], &[]);
    let mut game = Game::before_first_upkeep([controller, target], One);
    game.phase = Phase::Main1;
    let sessions = Sessions::default();
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };

    let mut controlled_turns = 0;
    for _ in 0..50 {
        play_ai_phase(&mut game, &sessions, &[policy; 2], 42).unwrap();
        if game.active == Two && game.phase == Phase::Upkeep {
            assert_eq!(game.decision_controller(Two), One);
            controlled_turns += 1;
            if controlled_turns == 3 {
                break;
            }
        }
    }
    assert_eq!(controlled_turns, 3);
    assert_eq!(game.player(One).life, 20);
}

#[test]
fn stifle_or_new_target_protection_stops_control_without_refunding_the_cost() {
    let controller = player(&["Mindslaver", "Island", "Island", "Island", "Island"], &[]);
    let target = player(&["Island"], &["Stifle", "Teferi's Protection"]);
    let mut protected = target.clone();
    protected.protected_until_next_turn = true;
    let mut protected = Game::before_first_upkeep([controller.clone(), protected], One);
    protected.phase = Phase::Main1;
    assert!(
        protected
            .activate_board_ability(mindslaver_play(&protected, One, Two))
            .is_err()
    );
    assert_eq!(
        protected
            .player(One)
            .battlefield
            .iter()
            .filter(|body| body.tapped)
            .count(),
        0
    );
    let mut game = Game::before_first_upkeep([controller, target], One);
    game.phase = Phase::Main1;
    activate(&mut game, One, Two);
    let mut countered = game.clone();
    let ability = countered.abilities_on_stack().next().unwrap().id;
    countered
        .cast_without_paying(Two, 0, Target::Ability(ability))
        .unwrap();
    game.cast_without_paying(Two, 1, Target::None).unwrap();
    for mut game in [game, countered] {
        advance_to(&mut game, Two, Phase::Upkeep);
        assert_eq!(game.decision_controller(Two), Two);
        assert_eq!(game.player(One).graveyard[0].name, "Mindslaver");
    }
}

#[test]
fn a_skipped_turn_preserves_pending_control() {
    let controller = player(&["Mindslaver", "Island", "Island", "Island", "Island"], &[]);
    let mut target = player(&["Time Vault"], &[]);
    target.battlefield[0].tapped = true;
    let mut game = Game::before_first_upkeep([controller, target], One);
    game.phase = Phase::Main1;
    activate(&mut game, One, Two);
    advance_to(&mut game, One, Phase::End);
    let vault = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    game.advance_skipping_vault_turns(&[vault]).unwrap();
    assert_eq!(game.active, One);
    assert_eq!(game.decision_controller(Two), Two);
    advance_to(&mut game, Two, Phase::Upkeep);
    assert_eq!(game.decision_controller(Two), One);
}

#[test]
fn worst_fears_exiles_itself_and_applies_to_the_next_extra_turn() {
    let caster = player(&["Swamp"; 8], &["Worst Fears"]);
    let mut target = player(&["Time Vault"], &[]);
    target.battlefield[0].tapped = false;
    let mut game = Game::before_first_upkeep([caster, target], One);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::Player(Two)).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).exile[0].name, "Worst Fears");
    let vault = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    game.activate_vault_action(vault, forge_native::game::vault::Action::ExtraTurn)
        .unwrap();
    advance_to(&mut game, Two, Phase::Upkeep);
    assert_eq!(game.decision_controller(Two), One);
    advance_to(&mut game, Two, Phase::End);
    advance_to(&mut game, Two, Phase::Upkeep);
    assert_eq!(game.decision_controller(Two), Two);
}

#[test]
fn the_controlling_ai_discards_the_targets_strongest_card_at_cleanup() {
    let caster = player(&["Mindslaver", "Island", "Island", "Island", "Island"], &[]);
    let target = player(
        &[],
        &[
            "Lightning Bolt",
            "Island",
            "Island",
            "Island",
            "Island",
            "Island",
            "Island",
        ],
    );
    let mut game = Game::before_first_upkeep([caster, target], One);
    game.phase = Phase::Main1;
    activate(&mut game, One, Two);
    advance_to(&mut game, Two, Phase::End);
    assert_eq!(game.player(Two).hand.len(), 8);
    advance_to(&mut game, One, Phase::Upkeep);
    assert_eq!(game.player(Two).hand.len(), 7);
    assert_eq!(game.player(Two).graveyard[0].name, "Lightning Bolt");
}

#[test]
fn the_latest_effect_controls_priority_until_its_controller_leaves() {
    use Seat::Three;
    let controller = player(&["Mindslaver", "Island", "Island", "Island", "Island"], &[]);
    let target = player(&[], &["Mountain"]);
    let mut game = Game::before_table_play(
        vec![controller.clone(), target, controller],
        One,
        &[None, None, None],
    )
    .unwrap();
    game.phase = Phase::Main1;
    activate(&mut game, One, Two);
    game.resolve_top().unwrap();
    activate(&mut game, Three, Two);
    advance_to(&mut game, Two, Phase::Main1);

    assert_eq!(game.decision_controller(Two), Three);
    assert_eq!(game.priority_player(), Some(Two));
    assert!(game.pass_priority_by(Two, Two).is_err());
    assert!(
        game.play_priority_action_by(One, Two, PriorityPlay::Land(0))
            .is_err()
    );
    assert_eq!(game.visible_hand(Three, Two).unwrap()[0].name, "Mountain");
    assert!(game.visible_hand(One, Two).is_none());
    game.concede(Three);
    assert_eq!(game.decision_controller(Two), One);
    game.play_priority_action_by(One, Two, PriorityPlay::Land(0))
        .unwrap();
    assert_eq!(game.player(Two).battlefield[0].card.name, "Mountain");
}

#[test]
#[ignore = "timed comparison against Java Forge"]
fn mindslaver_benchmark() {
    let caster = player(&["Mindslaver", "Island", "Island", "Island", "Island"], &[]);
    let target = player(&[], &[]);
    for batch in 0..9 {
        let boards = (0..100)
            .map(|_| {
                let mut board = Game::before_first_upkeep([caster.clone(), target.clone()], One);
                board.phase = Phase::Main1;
                board
            })
            .collect::<Vec<_>>();
        let start = std::time::Instant::now();
        for mut board in boards {
            activate(&mut board, One, Two);
            board.resolve_top().unwrap();
            board.phase = Phase::End;
            advance_to(&mut board, Two, Phase::Upkeep);
            assert_eq!(board.decision_controller(Two), One);
            board.phase = Phase::End;
            advance_to(&mut board, One, Phase::Upkeep);
            assert_eq!(board.decision_controller(Two), Two);
        }
        if batch >= 2 {
            println!("BENCH {}", start.elapsed().as_nanos());
        }
    }
}
