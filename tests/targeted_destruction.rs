use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card, simulation_candidates},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::{CardId, PlayerZone},
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const VIGOR: &str = "Force of Vigor";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    let db = DB.get_or_init(|| Catalog::installed().unwrap());
    parse_card(db.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, name: &str) -> CardId {
    game.add_card_to_zone(seat, zone, card(name))
}

fn board(one: &[&str], two: &[&str]) -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    for (seat, names) in [(One, one), (Two, two)] {
        for &name in names {
            add(&mut game, seat, PlayerZone::Battlefield, name);
        }
        add(&mut game, seat, PlayerZone::Library, "Island");
    }
    game
}

fn permanent(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    let body = game
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap_or_else(|| panic!("missing {name}"));
    PermanentRef {
        controller: seat,
        id: body.id,
    }
}

fn has(game: &Game, seat: Seat, name: &str) -> bool {
    game.player(seat)
        .battlefield
        .iter()
        .any(|body| body.card.name == name)
}

fn lands_spent(game: &Game, seat: Seat) -> usize {
    game.player(seat)
        .battlefield
        .iter()
        .filter(|body| body.card.is_land() && body.tapped)
        .count()
}

#[test]
fn force_of_vigor_announces_zero_one_or_two_distinct_eligible_permanents() {
    for count in 0..=2 {
        let mut game = board(
            &["Forest"; 4],
            &[
                "Sol Ring",
                "Glorious Anthem",
                "Ornithopter",
                "Grizzly Bears",
            ],
        );
        add(&mut game, One, PlayerZone::Hand, VIGOR);
        let artifact = permanent(&game, Two, "Sol Ring").target();
        let enchantment = permanent(&game, Two, "Glorious Anthem").target();
        let ornithopter = permanent(&game, Two, "Ornithopter").target();
        let bear = permanent(&game, Two, "Grizzly Bears").target();
        for invalid in [
            &[artifact, artifact][..],
            &[artifact, enchantment, ornithopter],
            &[bear],
        ] {
            assert!(
                game.cast_target_clauses(One, CastFrom::Hand(0), &[invalid])
                    .is_err()
            );
            assert_eq!(lands_spent(&game, One), 0);
            assert_eq!(game.player(One).hand[0].name, VIGOR);
            assert_eq!(game.stack_size(), 0);
        }
        game.cast_target_clauses(One, CastFrom::Hand(0), &[&[artifact, enchantment][..count]])
            .unwrap();
        game.resolve_stack().unwrap();
        let tapped = lands_spent(&game, One);
        let artifact = has(&game, Two, "Sol Ring");
        let enchantment = has(&game, Two, "Glorious Anthem");
        assert_eq!((tapped, artifact, enchantment), (4, count < 1, count < 2));
        println!("TRACE targeted-destruction|vigor-{count}|{tapped}|{artifact}|{enchantment}");
    }
}

#[test]
fn force_of_vigor_pitches_another_green_card_only_on_an_opponents_turn() {
    let mut game = board(&["Sol Ring", "Glorious Anthem"], &[]);
    let this = add(&mut game, Two, PlayerZone::Hand, VIGOR).get();
    let white = add(&mut game, Two, PlayerZone::Hand, "Soul Warden").get();
    let green = add(&mut game, Two, PlayerZone::Hand, "Grizzly Bears").get();
    let targets = [
        permanent(&game, One, "Sol Ring").target(),
        permanent(&game, One, "Glorious Anthem").target(),
    ];
    let source = CastFrom::Hand(0);
    game.active = Two;
    assert!(
        game.cast_target_clauses_paying_alternative(Two, source, &[&targets], 0, &[green])
            .is_err()
    );
    game.active = One;
    for id in [this, white] {
        assert!(
            game.cast_target_clauses_paying_alternative(Two, source, &[&targets], 0, &[id])
                .is_err()
        );
    }
    assert!(
        game.cast_target_clauses_paying_alternative(Two, source, &[&[targets[0]; 2]], 0, &[green])
            .is_err()
    );
    assert_eq!(
        (
            game.player(Two).hand.len(),
            game.player(Two).exile.len(),
            game.stack_size()
        ),
        (3, 0, 0)
    );
    game.cast_target_clauses_paying_alternative(Two, source, &[&targets], 0, &[green])
        .unwrap();
    game.resolve_stack().unwrap();
    let exiled = game.player(Two).exile[0].name;
    let life = game.player(Two).life;
    assert_eq!(
        (exiled, life, game.player(One).graveyard.len()),
        ("Grizzly Bears", 20, 2)
    );
    println!("TRACE targeted-destruction|vigor-pitch|{exiled}|{life}|2");
}

#[test]
fn dead_targets_do_not_prevent_other_targets_resolving_or_lose_life_when_all_gone() {
    for removed in 0..=2 {
        let mut game = board(&["Swamp"; 3], &["Grizzly Bears", "Hill Giant"]);
        add(&mut game, One, PlayerZone::Hand, "Reckless Spite");
        let targets = [
            permanent(&game, Two, "Grizzly Bears"),
            permanent(&game, Two, "Hill Giant"),
        ];
        game.cast_target_clauses(
            One,
            CastFrom::Hand(0),
            &[&targets.map(PermanentRef::target)],
        )
        .unwrap();
        for former in &targets[..removed] {
            game.move_from_battlefield(Two, former.id, Destination::Exile)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let life = game.player(One).life;
        let destroyed = game.player(Two).graveyard.len();
        assert_eq!(destroyed, 2 - removed);
        assert_eq!(life, if removed == 2 { 20 } else { 15 });
        println!("TRACE targeted-destruction|spite-{removed}|{life}|{destroyed}");
    }
}

#[test]
fn simultaneous_artifact_destruction_makes_the_other_artifact_available_to_retrieve() {
    let mut game = board(&["Forest"; 4], &["Myr Retriever", "Ornithopter"]);
    add(&mut game, One, PlayerZone::Hand, VIGOR);
    let targets = [
        permanent(&game, Two, "Myr Retriever").target(),
        permanent(&game, Two, "Ornithopter").target(),
    ];
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&targets])
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).graveyard[0].name, "Myr Retriever");
    assert_eq!(game.player(Two).hand[0].name, "Ornithopter");
    println!("TRACE targeted-destruction|retriever|Myr Retriever|Ornithopter");
}

#[test]
fn regeneration_saves_one_target_and_the_other_is_destroyed() {
    let mut game = board(&["Swamp"; 3], &["Forest", "River Boa", "Hill Giant"]);
    add(&mut game, One, PlayerZone::Hand, "Reckless Spite");
    let boa = permanent(&game, Two, "River Boa");
    let giant = permanent(&game, Two, "Hill Giant");
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&[boa.target(), giant.target()]])
        .unwrap();
    game.resolve_with_responses().unwrap();
    let boa = game
        .player(Two)
        .battlefield
        .iter()
        .find(|body| body.id == boa.id)
        .unwrap();
    let giant = has(&game, Two, "Hill Giant");
    assert!(boa.tapped);
    assert!(!giant);
    assert_eq!(game.player(One).life, 15);
    println!(
        "TRACE targeted-destruction|regeneration|true|{}|{giant}|15",
        boa.tapped
    );
}

#[test]
fn optional_groups_can_choose_a_counter_with_no_destruction_target() {
    let mut game = board(&["Mountain", "Mountain", "Grizzly Bears"], &["Sol Ring"]);
    add(&mut game, One, PlayerZone::Hand, "Explosive Entry");
    let bear = permanent(&game, One, "Grizzly Bears");
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&[], &[bear.target()]])
        .unwrap();
    game.resolve_stack().unwrap();
    assert!(has(&game, Two, "Sol Ring"));
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .find(|body| body.id == bear.id)
            .unwrap()
            .plus_one_counters,
        1,
    );
}

#[test]
fn alternative_and_printed_destruction_are_discoverable_by_the_ai() {
    let mut reactive = board(&["Sol Ring", "Glorious Anthem", "Mountain"], &[]);
    add(&mut reactive, One, PlayerZone::Hand, "Shock");
    add(&mut reactive, Two, PlayerZone::Hand, VIGOR);
    add(&mut reactive, Two, PlayerZone::Hand, "Grizzly Bears");
    let expected = PriorityPlay::CastAlternative {
        source: CastFrom::Hand(0),
        target: Target::None,
        cost: 0,
    };
    reactive
        .cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)
        .unwrap();
    assert!(
        simulation_candidates(&reactive, Two)
            .iter()
            .any(|plan| plan.action == expected)
    );
    assert_eq!(
        choose_priority_play(&mut reactive, Two, AiPolicy::default()),
        Some(expected.clone())
    );
    reactive.resolve_with_responses().unwrap();
    assert_eq!(reactive.player(Two).exile[0].name, "Grizzly Bears");
    assert_eq!(reactive.player(One).graveyard.len(), 3);

    let mut end_step = board(&["Sol Ring", "Glorious Anthem"], &[]);
    end_step.phase = Phase::End;
    add(&mut end_step, Two, PlayerZone::Hand, VIGOR);
    add(&mut end_step, Two, PlayerZone::Hand, "Grizzly Bears");
    assert_eq!(
        choose_priority_play(&mut end_step, Two, AiPolicy::default()),
        Some(expected)
    );

    let mut printed = board(
        &["Forest"; 4],
        &["Sol Ring", "Glorious Anthem", "Darksteel Citadel"],
    );
    add(&mut printed, One, PlayerZone::Hand, VIGOR);
    let choices = printed.choose_hand_modes(One, 0).unwrap();
    assert_eq!(choices[0].targets.len(), 2);
    assert!(
        choices[0]
            .targets
            .iter()
            .all(|&(t, _)| t != permanent(&printed, Two, "Darksteel Citadel").target())
    );
    printed
        .cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    printed.resolve_stack().unwrap();
    assert_eq!(printed.player(Two).graveyard.len(), 2);
    assert_eq!(lands_spent(&printed, One), 4);
}

#[test]
fn copies_keep_the_number_of_targets_and_can_retarget_each_slot() {
    let mut game = board(
        &[
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Sol Ring",
            "Ornithopter",
        ],
        &["Island", "Island", "Glorious Anthem", "Steel Wall"],
    );
    add(&mut game, One, PlayerZone::Hand, VIGOR);
    add(&mut game, Two, PlayerZone::Hand, "Twincast");
    let first = [
        permanent(&game, Two, "Glorious Anthem").target(),
        permanent(&game, Two, "Steel Wall").target(),
    ];
    let second = [
        permanent(&game, One, "Sol Ring").target(),
        permanent(&game, One, "Ornithopter").target(),
    ];
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&first])
        .unwrap();
    let spell = Target::Spell(game.top_spell_id().unwrap());
    game.cast_with_priority(Two, CastFrom::Hand(0), spell, 0)
        .unwrap();
    assert!(game.resolve_copy_spell_targets(&second[..1]).is_err());
    assert!(game.resolve_copy_spell_targets(&[second[0]; 2]).is_err());
    game.resolve_copy_spell_targets(&second).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(
        (
            game.player(One).graveyard.len(),
            game.player(Two).graveyard.len()
        ),
        (3, 3)
    );
}
