use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, choose_main_cast, parse_card, play_ai_phase, read_deck_list_with},
    game::{
        Card, CastFrom, Destination, Game, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        modal::ModeChoice,
    },
};
use std::{sync::OnceLock, time::Duration};

const CONSULTATION: &str = "Demonic Consultation";
const COMMAND: &str = "Witherbloom Command";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(lands: &[&str], library_top_first: &[&str], hand: &[&str]) -> Game<'static> {
    let mut one = Player::default();
    one.library
        .extend(library_top_first.iter().rev().map(|name| card(name)));
    one.hand.extend(hand.iter().map(|name| card(name)));
    let mut two = Player::default();
    two.library = vec![card("Island"); 8];
    let mut game = Game::new([one, two]);
    game.phase = Phase::Main1;
    for &land in lands {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card(land));
    }
    game
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, name: &str) {
    game.add_card_to_zone(seat, zone, card(name));
}

fn body(game: &Game, seat: Seat, name: &str) -> Target {
    let id = game
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id;
    Target::Creature {
        controller: seat,
        id,
    }
}

fn hand(game: &Game, seat: Seat) -> String {
    game.player(seat)
        .hand
        .iter()
        .map(|c| c.name)
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn consultation_exiles_six_before_it_searches_even_if_the_named_land_was_in_the_six() {
    let mut game = fixture(
        &["Swamp"],
        &[
            "Forest",
            "Swamp",
            "Plains",
            "Island",
            "Mountain",
            "Grizzly Bears",
            "Hill Giant",
            "Forest",
            "Island",
        ],
        &[CONSULTATION],
    );
    let source = CastFrom::Hand(0);
    assert!(!game.can_pay_ai_spell(One, source, Target::None, 0));
    assert!(
        game.cast_with_priority(One, source, Target::Player(Two), 0)
            .is_err()
    );
    game.cast_with_priority(One, source, Target::None, 0)
        .unwrap();
    game.resolve_top_naming(Some(&card("Forest"))).unwrap();
    let player = game.player(One);
    assert_eq!(hand(&game, One), "Forest");
    assert_eq!(
        player.exile.iter().map(|c| c.name).collect::<Vec<_>>(),
        [
            "Forest",
            "Swamp",
            "Plains",
            "Island",
            "Mountain",
            "Grizzly Bears",
            "Hill Giant",
        ]
    );
    assert_eq!(player.library.len(), 1);
    println!(
        "TRACE scam-spells|consult-found|{}|{}|{}",
        hand(&game, One),
        player.exile.len(),
        player.library.len()
    );
}

#[test]
fn consultation_can_exile_its_entire_library_without_drawing_a_card() {
    for (name, count) in [("short", 4), ("absent", 8)] {
        let mut game = fixture(&["Swamp"], &vec!["Forest"; count], &[CONSULTATION]);
        game.cast_from(CastFrom::Hand(0), Target::None).unwrap();
        game.resolve_top_naming(Some(&card(if count < 6 { "Forest" } else { "Mountain" })))
            .unwrap();
        assert_eq!(game.outcome, Outcome::InProgress);
        let player = game.player(One);
        assert_eq!(
            (player.hand.len(), player.exile.len(), player.library.len()),
            (0, count, 0)
        );
        println!(
            "TRACE scam-spells|consult-{name}|{}|{}|{}",
            player.hand.len(),
            player.exile.len(),
            player.library.len()
        );
    }
}

#[test]
fn consultation_has_the_reference_default_name_when_no_choice_is_supplied() {
    let mut game = fixture(
        &["Swamp"],
        &[
            "Swamp",
            "Swamp",
            "Swamp",
            "Swamp",
            "Swamp",
            "Swamp",
            "Hill Giant",
        ],
        &[CONSULTATION],
    );
    add(&mut game, Two, PlayerZone::Hand, "Hill Giant");
    game.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(hand(&game, One), "Hill Giant");
    println!("TRACE scam-spells|consult-default|{}", hand(&game, One));
}

#[test]
fn the_ai_pays_for_oracle_then_consultation_and_names_a_card_outside_its_library() {
    let mut game = fixture(
        &["Swamp", "Island", "Island"],
        &["Island"; 12],
        &[CONSULTATION, "Thassa's Oracle"],
    );
    let oracle = choose_main_cast(&game).expect("play the Oracle with black mana left available");
    assert_eq!(oracle, CastFrom::Hand(1));
    game.cast_from(oracle, Target::None).unwrap();
    game.resolve_with_responses().unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
    assert!(game.player(One).library.is_empty());
    let exiled = game.player(One).exile.len();
    assert_eq!(exiled, 12);
    println!("TRACE scam-spells|consult-oracle|true|{exiled}");
}

#[test]
fn command_returns_a_land_chosen_after_milling_and_drains_only_an_opponent() {
    let mut game = fixture(
        &["Swamp", "Forest"],
        &["Wasteland", "Grizzly Bears", "Plains", "Island"],
        &[COMMAND],
    );
    add(&mut game, One, PlayerZone::Graveyard, "Forest");
    let source = CastFrom::Hand(0);
    assert!(
        game.cast_modal(
            One,
            source,
            &[
                ModeChoice::targeted(0, Target::Player(One)),
                ModeChoice::targeted(3, Target::Player(One))
            ]
        )
        .is_err()
    );
    game.cast_modal(
        One,
        source,
        &[
            ModeChoice::targeted(3, Target::Player(Two)),
            ModeChoice::targeted(0, Target::Player(One)),
        ],
    )
    .unwrap();
    assert!(game.resolve_modal_returning_land(|_| None).is_err());
    assert_eq!(game.player(One).library.len(), 4);
    game.resolve_modal_returning_land(|lands| lands.iter().position(|c| c.name == "Wasteland"))
        .unwrap();
    assert_eq!(hand(&game, One), "Wasteland");
    assert_eq!((game.player(One).life, game.player(Two).life), (22, 18));
    assert_eq!(game.player(One).library.len(), 1);
    println!(
        "TRACE scam-spells|command-mill-drain|{}|22|18|1",
        hand(&game, One)
    );
}

#[test]
fn command_checks_the_permanent_type_and_mana_value_and_applies_the_creature_penalty() {
    let mut game = fixture(&["Swamp", "Forest"], &["Forest"; 5], &[COMMAND]);
    for name in ["Mind Stone", "Ornithopter", "Vedalken Orrery", "Hill Giant"] {
        add(&mut game, Two, PlayerZone::Battlefield, name);
    }
    let creature = body(&game, Two, "Hill Giant");
    let penalize = ModeChoice::targeted(2, creature);
    for invalid in ["Ornithopter", "Vedalken Orrery"] {
        assert!(
            game.cast_modal(
                One,
                CastFrom::Hand(0),
                &[
                    ModeChoice::targeted(1, body(&game, Two, invalid)),
                    penalize.clone()
                ]
            )
            .is_err()
        );
    }
    let stone = body(&game, Two, "Mind Stone");
    game.cast_modal(
        One,
        CastFrom::Hand(0),
        &[ModeChoice::targeted(1, stone), penalize],
    )
    .unwrap();
    game.resolve_stack().unwrap();
    let giant = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Hill Giant")
        .unwrap();
    assert_eq!(giant.power_toughness(), Some((0, 2)));
    assert_eq!(game.player(Two).graveyard[0].name, "Mind Stone");
    println!("TRACE scam-spells|command-destroy-pump|Mind Stone|0|2");
}

#[test]
fn command_still_resolves_its_legal_mode_when_another_target_leaves() {
    let mut game = fixture(&["Swamp", "Forest"], &["Forest"; 5], &[COMMAND]);
    add(&mut game, One, PlayerZone::Graveyard, "Wasteland");
    add(&mut game, Two, PlayerZone::Battlefield, "Mind Stone");
    let stone = body(&game, Two, "Mind Stone");
    game.cast_modal(
        One,
        CastFrom::Hand(0),
        &[
            ModeChoice::targeted(0, Target::Player(Two)),
            ModeChoice::targeted(1, stone),
        ],
    )
    .unwrap();
    let Target::Creature { id, .. } = stone else {
        unreachable!()
    };
    game.move_from_battlefield(Two, id, Destination::Exile)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(hand(&game, One), "Wasteland");
    assert_eq!(game.player(Two).library.len(), 5);
    println!("TRACE scam-spells|command-partial|{}|5", hand(&game, One));
}

#[test]
fn command_can_return_a_land_when_milling_is_prevented_by_target_protection() {
    let mut game = fixture(&["Swamp", "Forest"], &["Forest"; 5], &[COMMAND]);
    add(&mut game, One, PlayerZone::Graveyard, "Wasteland");
    add(&mut game, One, PlayerZone::Battlefield, "Mind Stone");
    for _ in 0..3 {
        add(&mut game, Two, PlayerZone::Battlefield, "Plains");
    }
    add(&mut game, Two, PlayerZone::Hand, "Teferi's Protection");
    let stone = body(&game, One, "Mind Stone");
    game.cast_modal(
        One,
        CastFrom::Hand(0),
        &[
            ModeChoice::targeted(0, Target::Player(Two)),
            ModeChoice::targeted(1, stone),
        ],
    )
    .unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(hand(&game, One), "Wasteland");
    assert_eq!(game.player(Two).library.len(), 8);
    println!(
        "TRACE scam-spells|command-protected-mill|{}|8",
        hand(&game, One)
    );
}

fn play_vintage_opening(name: &str) {
    let list = include_str!("../fixtures/vintage-noncombo-decks.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find_map(|(deck, list)| (deck == name).then_some(list))
        .unwrap()
        .replace('|', "\n");
    let mut pilot = Player::default();
    pilot.library = read_deck_list_with(&format!("[Main]\n{list}"), |name| Ok(card(name)))
        .unwrap()
        .main;
    let mut game = Game::with_starting_player([Player::default(), pilot], Two);
    game.set_random_seed(42);
    game.shuffle_library(Two);
    game.draw_cards(Two, 7);
    assert_eq!(game.player(Two).hand.len(), 7);
    let actionable = game
        .player(Two)
        .hand
        .iter()
        .any(|card| card.is_land() || card.printed_mana_value() == 0);
    game.phase = Phase::Main1;
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        decision_time: Duration::from_secs(2),
        ..Default::default()
    };
    let sessions = Sessions::default();
    for _ in 0..600 {
        if game.outcome != Outcome::InProgress || game.phase == Phase::End || game.active != Two {
            break;
        }
        play_ai_phase(&mut game, &sessions, &[AiPolicy::default(), policy], 42)
            .unwrap_or_else(|error| panic!("{name} failed to play its turn: {error}"));
    }
    assert!(
        game.phase == Phase::End || game.outcome != Outcome::InProgress,
        "{name} did not finish its turn"
    );
    let pilot = game.player(Two);
    assert!(
        !actionable
            || !pilot.battlefield.is_empty()
            || !pilot.graveyard.is_empty()
            || pilot.hand.len() < 7,
        "{name} took no action with a playable opening hand"
    );
}

#[test]
fn the_five_supported_vintage_lists_play_an_opening_turn_with_flat_monte_carlo() {
    for deck in [
        "Eldrazi",
        "Scam",
        "4c Psychic Frog",
        "Mono-White Initiative",
        "Other Shops",
    ] {
        play_vintage_opening(deck);
    }
}
