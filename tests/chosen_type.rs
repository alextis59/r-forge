use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Destination, Game, InPlay, Phase, Player, Seat,
        Seat::{One, Three, Two},
        Target,
        card_identity::PlayerZone,
        cast_restriction::EntryChoice,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(own: &[&str], other: &[&str]) -> Game<'static> {
    let player = |board: &[&str]| {
        let mut p = Player::default();
        for &name in board {
            p.put_in_play(card(name));
        }
        p.library = vec![card("Island"); 8];
        p
    };
    let mut game = Game::new([player(own), player(other)]);
    game.phase = Phase::Main1;
    game
}

fn enter(game: &mut Game<'static>, seat: Seat, name: &str) {
    let index = game.player(seat).hand.len();
    game.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    game.put_from_hand_onto_battlefield(seat, index).unwrap();
}

fn announce(game: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let index = game.player(seat).hand.len();
    game.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    game.cast_without_paying(seat, index, target).unwrap();
}

fn on_board<'g>(game: &'g Game<'static>, seat: Seat, name: &str) -> &'g InPlay<'static> {
    game.player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap()
}

fn stats(game: &Game<'static>, seat: Seat, name: &str, step: &str, expected: (i64, i64)) {
    let (power, toughness) = on_board(game, seat, name).signed_power_toughness().unwrap();
    assert_eq!((power, toughness), expected, "{name} at {step}");
    println!("TRACE chosen-type|{step}|{name}|{power}|{toughness}");
}

fn charge(game: &Game<'static>, seat: Seat, step: &str, ty: &str, count: u16) {
    let door = on_board(game, seat, "Door of Destinies");
    assert_eq!(
        (door.chosen_creature_type(), door.charge_counters),
        (Some(ty), count)
    );
    println!(
        "TRACE chosen-type|{step}|{}|{}",
        door.chosen_creature_type().unwrap(),
        door.charge_counters
    );
}

fn total(game: &Game, seat: Seat, step: &str, expected: (usize, usize, usize)) {
    let p = game.player(seat);
    let counts = (
        p.battlefield
            .iter()
            .filter(|body| body.card.has_type("Creature"))
            .count(),
        p.hand.len(),
        p.graveyard.len(),
    );
    assert_eq!(counts, expected, "{step}");
    println!(
        "TRACE chosen-type|{step}|{}|{}|{}",
        counts.0, counts.1, counts.2
    );
}

#[test]
fn chosen_type_continuous_effects_and_cast_triggers_follow_the_current_visit() {
    let mut game = fixture(
        &["Grizzly Bears", "Grizzly Bears"],
        &["Grizzly Bears", "Goblin Guide", "Vedalken Orrery"],
    );
    enter(&mut game, One, "Door of Destinies");
    charge(&game, One, "original-choice", "Bear", 0);
    announce(&mut game, One, "Universal Automaton", Target::None);
    assert_eq!(game.stack_size(), 2);
    game.resolve_top().unwrap();
    charge(&game, One, "changeling-on-stack", "Bear", 1);
    game.resolve_top().unwrap();
    stats(
        &game,
        One,
        "Universal Automaton",
        "changeling-on-board",
        (2, 2),
    );
    stats(&game, Two, "Grizzly Bears", "before-control-change", (2, 2));

    announce(&mut game, One, "Universal Automaton", Target::None);
    let id = on_board(&game, One, "Door of Destinies").id;
    announce(
        &mut game,
        Two,
        "Steal Artifact",
        Target::Creature {
            controller: One,
            id,
        },
    );
    game.resolve_top().unwrap();
    charge(&game, Two, "after-control-change", "Bear", 1);
    game.resolve_stack().unwrap();
    charge(&game, Two, "counter-follows-source", "Bear", 2);
    stats(&game, One, "Grizzly Bears", "lost-bonus", (2, 2));
    stats(&game, Two, "Grizzly Bears", "gained-bonus", (4, 4));

    announce(&mut game, Two, "Universal Automaton", Target::None);
    assert_eq!(game.stack_size(), 2);
    let id = on_board(&game, Two, "Door of Destinies").id;
    game.move_from_battlefield(Two, id, Destination::Hand)
        .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.resolve_stack().unwrap();
    charge(&game, One, "stale-trigger", "Bear", 0);
    stats(
        &game,
        Two,
        "Universal Automaton",
        "opponent-cast-resolved",
        (1, 1),
    );

    enter(&mut game, One, "Bloodline Pretender");
    enter(&mut game, Two, "Grizzly Bears");
    enter(&mut game, One, "Goblin Guide");
    assert_eq!(game.stack_size(), 0);
    enter(&mut game, One, "Universal Automaton");
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    stats(&game, One, "Bloodline Pretender", "matching-entry", (3, 3));
}

#[test]
fn chosen_type_spells_draw_destroy_pump_and_return_against_current_types() {
    let mut game = fixture(
        &["Grizzly Bears", "Universal Automaton"],
        &["Goblin Guide", "Darksteel Myr", "Grizzly Bears"],
    );
    announce(&mut game, One, "Distant Melody", Target::None);
    assert!(game.resolve_top_choosing_creature_type("Island").is_err());
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    total(&game, One, "draw-for-bear-and-changeling", (2, 2, 1));

    announce(&mut game, One, "Kindred Dominance", Target::None);
    game.resolve_top_choosing_creature_type("Bear").unwrap();
    total(&game, Two, "destroy-other-types", (2, 0, 1));
    assert_eq!(game.player(Two).graveyard[0].name, "Goblin Guide");
    announce(&mut game, One, "Crippling Fear", Target::None);
    game.resolve_top().unwrap();
    total(&game, Two, "zero-toughness-beats-indestructible", (1, 0, 2));
    assert_eq!(game.player(Two).graveyard[1].name, "Darksteel Myr");

    let mut game = fixture(&[], &[]);
    for (seat, name) in [
        (One, "Grizzly Bears"),
        (One, "Grizzly Bears"),
        (One, "Goblin Guide"),
        (One, "Universal Automaton"),
        (Two, "Grizzly Bears"),
    ] {
        game.add_card_to_zone(seat, PlayerZone::Graveyard, card(name));
    }
    announce(&mut game, One, "Bloodline Bidding", Target::None);
    game.resolve_top().unwrap();
    total(&game, One, "return-matching-graveyard-cards", (3, 0, 2));
    total(&game, Two, "leave-opposing-graveyard-alone", (0, 0, 1));
}

#[test]
fn bloodline_bidding_returns_only_the_casters_creatures_at_a_table() {
    let players = vec![Player::default(); 3];
    let mut game = Game::before_table_play(players, Three, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    for seat in [One, Two, Three] {
        game.add_card_to_zone(seat, PlayerZone::Graveyard, card("Grizzly Bears"));
    }
    announce(&mut game, Three, "Bloodline Bidding", Target::None);
    game.resolve_top_choosing_creature_type("Bear").unwrap();
    assert_eq!(
        on_board(&game, Three, "Grizzly Bears").card.owner,
        Some(Three)
    );
    assert_eq!(game.player(One).graveyard.len(), 1);
    assert_eq!(game.player(Two).graveyard.len(), 1);
    assert_eq!(game.player(Three).graveyard.len(), 1);
    assert_eq!(game.player(Three).graveyard[0].name, "Bloodline Bidding");
}

#[test]
fn the_computer_waits_for_an_opposing_type_while_a_player_can_still_choose() {
    let mut game = fixture(
        &["Grizzly Bears", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp"],
        &[],
    );
    game.phase = Phase::Main2;
    game.add_card_to_zone(One, PlayerZone::Hand, card("Extinction"));
    assert_eq!(
        choose_priority_play(&mut game, One, AiPolicy::default()),
        None
    );
    game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    game.resolve_top_choosing_creature_type("Bear").unwrap();
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|body| body.card.has_type("Creature"))
            .count(),
        0
    );
}

#[test]
fn more_chosen_type_scripts_grant_keywords_and_allow_manual_type_choices() {
    for name in [
        "Adaptive Automaton",
        "Instruments of War",
        "Cover of Darkness",
        "Chronicle of Victory",
        "Harmonized Crescendo",
        "Extinction",
        "Kindred Judgment",
        "Defensive Maneuvers",
    ] {
        card(name);
    }
    let mut game = fixture(
        &["Grizzly Bears", "Goblin Guide"],
        &["Grizzly Bears", "Grizzly Bears"],
    );
    enter(&mut game, One, "Engineered Plague");
    assert_eq!(
        on_board(&game, One, "Engineered Plague").chosen_creature_type(),
        Some("Bear")
    );
    assert_eq!(
        on_board(&game, One, "Grizzly Bears").power_toughness(),
        Some((1, 1))
    );
    game.with_entry_choices(&[(One, EntryChoice::CreatureType("Goblin"))], |game| {
        enter(game, One, "Adaptive Automaton");
        Ok(())
    })
    .unwrap();
    assert!(
        on_board(&game, One, "Adaptive Automaton")
            .card
            .has_type("Goblin")
    );
    assert_eq!(
        on_board(&game, One, "Adaptive Automaton").power_toughness(),
        Some((2, 2))
    );
    assert_eq!(
        on_board(&game, One, "Goblin Guide").power_toughness(),
        Some((3, 3))
    );
    announce(&mut game, One, "And They Shall Know No Fear", Target::None);
    game.resolve_top_choosing_creature_type("Bear").unwrap();
    assert!(on_board(&game, One, "Grizzly Bears").has_indestructible());
    assert!(!on_board(&game, Two, "Grizzly Bears").has_indestructible());
    assert!(!on_board(&game, One, "Goblin Guide").has_indestructible());
}

#[test]
fn discovery_triggers_per_attacker_and_cost_reduction_applies_to_both_players() {
    let mut game = fixture(&["Grizzly Bears", "Universal Automaton", "Gray Ogre"], &[]);
    enter(&mut game, One, "Kindred Discovery");
    let discovery = on_board(&game, One, "Kindred Discovery").id;
    enter(&mut game, Two, "Bear Cub");
    assert_eq!(game.stack_size(), 0);
    enter(&mut game, One, "Bear Cub");
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    total(&game, One, "discovery-matching-entry", (4, 1, 0));

    game.phase = Phase::Combat;
    game.declare_attackers(&[0, 1, 2], |_| true).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.move_from_battlefield(One, discovery, Destination::Graveyard)
        .unwrap();
    game.resolve_stack().unwrap();
    total(
        &game,
        One,
        "discovery-attack-triggers-survive-source",
        (4, 3, 1),
    );

    let mut game = fixture(
        &["Hill Giant", "Mountain", "Wastes"],
        &["Mountain", "Wastes"],
    );
    enter(&mut game, One, "Urza's Incubator");
    assert_eq!(
        on_board(&game, One, "Urza's Incubator").chosen_creature_type(),
        Some("Giant")
    );
    game.add_card_to_zone(One, PlayerZone::Hand, card("Gray Ogre"));
    assert!(
        game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
            .is_err()
    );
    for seat in [One, Two] {
        game.active = seat;
        let index = game.player(seat).hand.len();
        game.add_card_to_zone(seat, PlayerZone::Hand, card("Hill Giant"));
        game.cast_with_priority(seat, CastFrom::Hand(index), Target::None, 0)
            .unwrap();
        game.resolve_stack().unwrap();
        let tapped = game
            .player(seat)
            .battlefield
            .iter()
            .filter(|body| body.tapped && body.card.is_land())
            .count();
        assert_eq!(tapped, 2);
        let side = if seat == One {
            "controller"
        } else {
            "opponent"
        };
        println!("TRACE chosen-type|incubator-{side}-lands-tapped|{tapped}");
    }
}
