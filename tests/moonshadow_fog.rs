use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Attack, Card, CastFrom, Destination, Game, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const MOON: &str = "Moonshadow";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str], top_first: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.hand = hand.iter().map(|name| card(name)).collect();
    player.library = top_first.iter().rev().map(|name| card(name)).collect();
    for name in board {
        player.put_in_play(card(name));
        player.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    player
}

fn body(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    let body = game
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: seat,
        id: body.id,
    }
}

fn minus(game: &Game, seat: Seat) -> u16 {
    game.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == MOON)
        .unwrap()
        .minus_one_counters
}

fn cast(game: &mut Game, seat: Seat, name: &str, target: Target) {
    let index = game
        .player(seat)
        .hand
        .iter()
        .position(|c| c.name == name)
        .unwrap();
    game.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap();
}

#[test]
fn moonshadow_counts_a_mill_batch_once_and_ignores_opponents_and_instants() {
    let mut game = Game::new([
        player(&[MOON], &[], &["Forest", "Grizzly Bears", "Shock", "Shock"]),
        player(&[MOON], &[], &["Mountain"]),
    ]);
    assert_eq!((minus(&game, One), minus(&game, Two)), (6, 6));
    game.mill(One, 3);
    game.check_state_effects();
    let triggers = game.stack_size();
    assert_eq!(triggers, 1);
    game.resolve_stack().unwrap();
    game.mill(One, 1);
    game.check_state_effects();
    assert_eq!(game.stack_size(), 0);
    let (own, opposite) = (minus(&game, One), minus(&game, Two));
    assert_eq!((own, opposite), (5, 6));
    println!("TRACE moonshadow-fog|mill|{triggers}|{own}|{opposite}");
}

#[test]
fn moonshadow_combines_two_discard_costs_in_one_payment() {
    let mut game = Game::new([
        player(
            &[MOON, "Mountain", "Mountain"],
            &["Cathartic Reunion", "Island", "Grizzly Bears"],
            &["Mountain"; 4],
        ),
        Player::default(),
    ]);
    game.phase = Phase::Main1;
    game.cast_discarding(One, CastFrom::Hand(0), Target::None, 0, &[1, 2])
        .unwrap();
    let stack = game.stack_size();
    assert_eq!(stack, 2);
    game.resolve_stack().unwrap();
    let counters = minus(&game, One);
    assert_eq!(counters, 5);
    println!("TRACE moonshadow-fog|discard|{stack}|{counters}");
}

#[test]
fn moonshadow_counts_multiple_permanent_deaths_and_respects_death_doublers() {
    for (mode, extra, expected) in [
        ("ordinary", &[][..], 1),
        ("teysa", &["Teysa Karlov"][..], 2),
    ] {
        let board: Vec<_> = [
            MOON,
            "Darksteel Myr",
            "Ornithopter",
            "Memnite",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
        ]
        .into_iter()
        .chain(extra.iter().copied())
        .collect();
        let mut game = Game::new([
            player(&board, &["Shatterstorm"], &[]),
            player(&["Sol Ring"], &[], &[]),
        ]);
        game.phase = Phase::Main1;
        cast(&mut game, One, "Shatterstorm", Target::None);
        game.resolve_top().unwrap();
        let triggers = game.stack_size();
        assert_eq!(triggers, expected);
        assert!(
            game.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Darksteel Myr")
        );
        game.resolve_stack().unwrap();
        let counters = minus(&game, One);
        println!("TRACE moonshadow-fog|deaths-{mode}|{triggers}|{counters}");
    }
}

#[test]
fn moonshadow_ignores_replaced_graveyard_moves() {
    let mut game = Game::new([
        player(&[MOON], &[], &["Forest", "Grizzly Bears"]),
        player(&["Rest in Peace"], &[], &[]),
    ]);
    game.mill(One, 2);
    game.check_state_effects();
    let (exiled, counters) = (game.player(One).exile.len(), minus(&game, One));
    assert_eq!((game.stack_size(), exiled, counters), (0, 2, 6));
    println!("TRACE moonshadow-fog|exile|{exiled}|{counters}");
}

#[test]
fn moonshadow_ignores_tokens_and_leaves_no_trigger_when_it_dies_in_the_batch() {
    let mut game = Game::new([
        player(
            &[
                MOON, "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Mountain",
            ],
            &["Raise the Alarm", "Shock", "Wrath of God"],
            &[],
        ),
        player(&["Grizzly Bears"], &[], &[]),
    ]);
    game.phase = Phase::Main1;
    cast(&mut game, One, "Raise the Alarm", Target::None);
    game.resolve_stack().unwrap();
    let soldier = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.is_token)
        .unwrap()
        .id;
    cast(
        &mut game,
        One,
        "Shock",
        Target::Creature {
            controller: One,
            id: soldier,
        },
    );
    game.resolve_top().unwrap();
    let counters = minus(&game, One);
    assert_eq!((game.stack_size(), counters), (0, 6));
    cast(&mut game, One, "Wrath of God", Target::None);
    game.resolve_top().unwrap();
    let triggers = game.stack_size();
    assert_eq!(triggers, 0);
    assert!(game.player(One).graveyard.iter().any(|c| c.name == MOON));
    println!("TRACE moonshadow-fog|token-and-departure|{counters}|{triggers}");
}

#[test]
fn moonshadow_counts_a_stolen_card_for_its_owner() {
    let mut game = Game::new([
        player(&[MOON, "Grizzly Bears"], &[], &[]),
        player(
            &[MOON, "Mountain", "Mountain", "Mountain", "Mountain"],
            &["Act of Treason", "Shock"],
            &[],
        ),
    ]);
    game.active = Two;
    game.phase = Phase::Main1;
    let bear = body(&game, One, "Grizzly Bears").target();
    cast(&mut game, Two, "Act of Treason", bear);
    game.resolve_stack().unwrap();
    let bear = body(&game, Two, "Grizzly Bears").target();
    cast(&mut game, Two, "Shock", bear);
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    let (own, other) = (minus(&game, One), minus(&game, Two));
    assert_eq!((own, other), (5, 6));
    assert_eq!(game.player(One).graveyard[0].name, "Grizzly Bears");
    println!("TRACE moonshadow-fog|ownership|{own}|{other}");
}

#[test]
fn moonshadow_does_not_apply_an_old_trigger_to_a_new_battlefield_visit() {
    let mut game = Game::new([player(&[MOON], &[], &["Forest"]), Player::default()]);
    game.mill(One, 1);
    game.check_state_effects();
    assert_eq!(game.stack_size(), 1);
    let id = body(&game, One, MOON).id;
    game.move_from_battlefield(One, id, Destination::Hand)
        .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.resolve_stack().unwrap();
    let counters = minus(&game, One);
    assert_eq!(counters, 6);
    println!("TRACE moonshadow-fog|new-visit|{counters}");
}

#[test]
fn fog_prevents_both_combat_steps_and_leaves_noncombat_damage_untouched() {
    let mut game = Game::new([
        player(
            &["Youthful Knight", "Hill Giant", "Mountain"],
            &["Shock"],
            &[],
        ),
        player(&["Grizzly Bears", "Forest"], &["Fog"], &[]),
    ]);
    game.phase = Phase::Combat;
    game.declare_attackers(&[0, 1], |_| true).unwrap();
    game.declare_blocks_with_priority(&[
        Attack {
            attacker: 0,
            blockers: vec![0],
        },
        Attack {
            attacker: 1,
            blockers: vec![],
        },
    ])
    .unwrap();
    cast(&mut game, Two, "Fog", Target::None);
    game.resolve_stack().unwrap();
    game.pass_blocker_priority().unwrap();
    let (life, creatures) = (
        game.player(Two).life,
        game.player(Two).battlefield.len() - 1,
    );
    assert_eq!((life, creatures), (20, 1));
    cast(&mut game, One, "Shock", Target::Player(Two));
    game.resolve_stack().unwrap();
    let shocked = game.player(Two).life;
    assert_eq!(shocked, 18);
    println!("TRACE moonshadow-fog|fog|{life}|{creatures}|{shocked}");
    game.phase = Phase::End;
    game.advance().unwrap();
    assert!(game.player(Two).command_zone.is_empty());
}

#[test]
fn prevention_restrictions_override_fog() {
    let mut game = Game::new([
        player(
            &["Hill Giant", "Mountain", "Mountain"],
            &["Flaring Pain"],
            &[],
        ),
        player(&["Plains"], &["Holy Day"], &[]),
    ]);
    game.phase = Phase::Combat;
    game.declare_attackers(&[0], |_| true).unwrap();
    game.declare_blocks_with_priority(&[Attack {
        attacker: 0,
        blockers: vec![],
    }])
    .unwrap();
    cast(&mut game, Two, "Holy Day", Target::None);
    cast(&mut game, One, "Flaring Pain", Target::None);
    game.resolve_stack().unwrap();
    game.pass_blocker_priority().unwrap();
    let life = game.player(Two).life;
    assert_eq!(life, 17);
    println!("TRACE moonshadow-fog|unpreventable|{life}");
}

#[test]
fn heuristic_defends_with_fog_from_hand_or_moments_peace_from_graveyard() {
    for (name, flashback) in [("Fog", false), ("Moment's Peace", true)] {
        let mut defending = player(&["Forest", "Forest", "Forest"], &[], &["Forest"]);
        defending.life = 3;
        if flashback {
            defending.graveyard.push(card(name));
        } else {
            defending.hand.push(card(name));
        }
        let mut game = Game::new([player(&["Hill Giant"], &[], &["Mountain"]), defending]);
        game.phase = Phase::Combat;
        play_ai_phase(
            &mut game,
            &Sessions::default(),
            &[AiPolicy::default(); 2],
            42,
        )
        .unwrap();
        assert_eq!(game.outcome, Outcome::InProgress);
        let defender = game.player(Two);
        assert_eq!(defender.life, 3);
        let used = if flashback {
            &defender.exile
        } else {
            &defender.graveyard
        };
        assert!(used.iter().any(|c| c.name == name), "{name} was never cast");
    }
}

#[test]
fn heuristic_holds_fog_in_its_main_phase_and_against_a_safe_attack() {
    let mut game = Game::new([
        player(&["Forest"], &["Fog"], &["Forest"]),
        player(&["Hill Giant"], &[], &["Mountain"]),
    ]);
    let policies = [AiPolicy::default(); 2];
    let sessions = Sessions::default();
    game.phase = Phase::Main1;
    play_ai_phase(&mut game, &sessions, &policies, 42).unwrap();
    assert_eq!(game.player(One).hand[0].name, "Fog");
    game.active = Two;
    game.phase = Phase::Combat;
    play_ai_phase(&mut game, &sessions, &policies, 42).unwrap();
    assert_eq!(game.player(One).life, 17);
    assert_eq!(game.player(One).hand[0].name, "Fog");
}
