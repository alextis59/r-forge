use forge_native::{
    catalog::Catalog,
    duel::{main_phase_with_limit, parse_card},
    game::{
        Card, Destination, Game, InPlay, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

const DRANA: &str = "Drana and Linvala";
const BELL: &str = "Kormus Bell";
const URBORG: &str = "Urborg, Tomb of Yawgmoth";
const SHADE: &str = "Frozen Shade";
const SORCERER: &str = "Prodigal Sorcerer";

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
    player.library = vec![card("Island"); 10];
    player
}

fn fixture(players: [Player<'static>; 2], starting: Seat) -> Game<'static> {
    let mut game = Game::before_first_upkeep(players, starting);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn body<'g>(game: &'g Game<'static>, seat: Seat, name: &str) -> &'g InPlay<'static> {
    game.player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap_or_else(|| panic!("{name} absent for {seat:?}"))
}

fn reference(game: &Game<'static>, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: body(game, seat, name).id,
    }
}

fn produce(
    game: &mut Game<'static>,
    seat: Seat,
    name: &str,
    color: Color,
) -> Result<(), &'static str> {
    let id = reference(game, seat, name).id;
    game.activate_mana(seat, id, color, None)
}

fn remove(game: &mut Game<'static>, seat: Seat, name: &str, destination: Destination) {
    let id = reference(game, seat, name).id;
    game.move_from_battlefield(seat, id, destination).unwrap();
}

fn land_trace(game: &Game<'static>, step: &str) {
    let island = body(game, Two, "Island");
    let swamp = body(game, Two, "Swamp");
    let drana = body(game, One, DRANA);
    let island_power = island.power_toughness().map_or(0, |(power, _)| power);
    let swamp_power = swamp.power_toughness().map_or(0, |(power, _)| power);
    let colors = drana
        .card
        .mana_abilities()
        .fold(0, |mask, a| mask | a.colors);
    let ready_mana = game.player(Two).available_mana_estimate();
    println!(
        "TRACE drana|land|{step}|{}|{}|{island_power}|{swamp_power}|{colors}|{ready_mana}|{}|{}",
        island.card.has_type("Swamp"),
        island.card.has_type("Creature"),
        drana.tapped,
        game.player(One).mana_pool.len(),
    );
}

#[test]
fn drana_trace() {
    let mut game = fixture(
        [
            player(&[DRANA, BELL], &[]),
            player(&["Island", "Swamp"], &[]),
        ],
        One,
    );
    land_trace(&game, "bell");
    assert_eq!(body(&game, Two, "Swamp").power_toughness(), Some((1, 1)));
    assert!(body(&game, Two, "Swamp").card.has_type("Land"));
    assert!(produce(&mut game, Two, "Swamp", Color::Black).is_err());
    game.add_card_to_zone(One, PlayerZone::Battlefield, card(URBORG));
    land_trace(&game, "urborg");
    assert!(produce(&mut game, Two, "Island", Color::Blue).is_err());
    assert!(produce(&mut game, Two, "Island", Color::Black).is_err());
    produce(&mut game, One, DRANA, Color::Blue).unwrap();
    land_trace(&game, "borrowed");
    remove(&mut game, One, URBORG, Destination::Hand);
    land_trace(&game, "urborg-left");
    remove(&mut game, One, BELL, Destination::Graveyard);
    land_trace(&game, "bell-left");
    assert!(
        body(&game, One, DRANA)
            .card
            .mana_abilities()
            .next()
            .is_none()
    );

    let mut pump = fixture(
        [
            player(&[DRANA, "Plains", SHADE], &[]),
            player(&[SHADE], &[]),
        ],
        One,
    );
    let drana = reference(&pump, One, DRANA).id;
    let friendly = reference(&pump, One, SHADE).id;
    let enemy = reference(&pump, Two, SHADE).id;
    assert!(!pump.can_pay_self_pump(One, friendly));
    assert!(pump.activate_self_pump(Two, enemy).is_err());
    pump.activate_self_pump(One, drana).unwrap();
    pump.resolve_top().unwrap();
    let (power, toughness) = body(&pump, One, DRANA).power_toughness().unwrap();
    println!(
        "TRACE drana|pump|converted|{power}|{toughness}|{}",
        body(&pump, One, "Plains").tapped
    );
    assert_eq!((power, toughness), (4, 5));
    remove(&mut pump, Two, SHADE, Destination::Graveyard);
    assert!(body(&pump, One, DRANA).card.self_pump.is_none());
    assert_eq!(body(&pump, One, DRANA).power_toughness(), Some((4, 5)));
    println!(
        "TRACE drana|pump|donor-left|{power}|{toughness}|{}",
        body(&pump, One, DRANA).card.self_pump.is_some()
    );
}

#[test]
fn legal_choices_distinguish_donors_and_keep_a_pending_ability_on_the_stack() {
    let mut game = fixture(
        [
            player(&[DRANA, "Plains", "Plains"], &[]),
            player(&[SHADE, "Flamekin Brawler", SORCERER], &[]),
        ],
        One,
    );
    let host = reference(&game, One, DRANA);
    let brawler = reference(&game, Two, "Flamekin Brawler");
    let shade = reference(&game, Two, SHADE);
    for donor in [brawler, shade] {
        game.choose_battlefield_definition(host, donor).unwrap();
        game.activate_self_pump(One, host.id).unwrap();
        game.resolve_stack().unwrap();
    }
    assert_eq!(body(&game, One, DRANA).power_toughness(), Some((5, 5)));

    let enemy = reference(&game, Two, SORCERER).id;
    assert!(
        game.activate_damage(Two, enemy, Target::Player(One))
            .is_err()
    );
    game.activate_damage(One, host.id, Target::Player(Two))
        .unwrap();
    remove(&mut game, Two, SORCERER, Destination::Graveyard);
    assert!(body(&game, One, DRANA).card.tap_damage.is_none());
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 19);
}

#[test]
fn the_grant_observes_abilities_added_to_an_opposing_creature() {
    let mut game = fixture(
        [
            player(&[DRANA], &[]),
            player(
                &["Island", "Grizzly Bears", "Darksteel Relic"],
                &["Retraction Helix"],
            ),
        ],
        Two,
    );
    let bear = reference(&game, Two, "Grizzly Bears");
    game.cast_main(0, bear.target()).unwrap();
    game.resolve_stack().unwrap();
    let host = reference(&game, One, DRANA);
    let relic = reference(&game, Two, "Darksteel Relic");
    let use_helix = |source| Play {
        source,
        ability: 0,
        targets: Targets::One(relic),
    };
    assert!(game.activate_board_ability(use_helix(bear)).is_err());
    game.activate_board_ability(use_helix(host)).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).hand[0].name, "Darksteel Relic");
    game.phase = Phase::End;
    game.advance().unwrap();
    assert!(body(&game, One, DRANA).card.board_abilities.is_empty());
}

#[test]
fn a_donor_that_changes_controller_leaves_and_reenters_the_grant() {
    let mut game = fixture(
        [
            player(
                &[DRANA, "Island", "Island", "Island", "Island", "Island"],
                &["Mind Control"],
            ),
            player(&[SHADE], &[]),
        ],
        One,
    );
    let host = reference(&game, One, DRANA);
    let donor = reference(&game, Two, SHADE);
    let physical = body(&game, Two, SHADE).card.game_id;
    assert!(body(&game, One, DRANA).card.self_pump.is_some());
    game.cast_main(0, donor.target()).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(body(&game, One, SHADE).card.game_id, physical);
    assert!(body(&game, One, DRANA).card.self_pump.is_none());
    assert!(
        game.choose_battlefield_definition(host, reference(&game, One, SHADE))
            .is_err()
    );
    remove(&mut game, One, "Mind Control", Destination::Graveyard);
    assert_eq!(body(&game, Two, SHADE).card.game_id, physical);
    assert!(body(&game, One, DRANA).card.self_pump.is_some());
}

#[test]
fn animated_lands_respect_summoning_sickness_and_noncreature_mana_stays_legal() {
    let mut game = fixture(
        [
            player(&[DRANA, BELL, URBORG], &["Island"]),
            player(&["Island", "Swamp", "Sol Ring"], &[]),
        ],
        One,
    );
    game.play_land(0).unwrap();
    assert!(body(&game, One, "Island").summoning_sick);
    assert!(produce(&mut game, One, "Island", Color::Blue).is_err());
    produce(&mut game, Two, "Sol Ring", Color::Colorless).unwrap();
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Blood Moon"));
    assert!(!body(&game, Two, "Island").card.has_type("Creature"));
    assert!(body(&game, Two, "Swamp").card.has_type("Creature"));
    produce(&mut game, Two, "Island", Color::Blue).unwrap();
    assert!(produce(&mut game, Two, "Swamp", Color::Black).is_err());
}

#[test]
fn life_and_limb_and_kormus_bell_keep_their_own_timestamps() {
    for latest in [BELL, "Life and Limb"] {
        let older = if latest == BELL {
            "Life and Limb"
        } else {
            BELL
        };
        let mut game = fixture(
            [player(&[URBORG, older], &[]), player(&["Forest"], &[])],
            One,
        );
        game.add_card_to_zone(One, PlayerZone::Battlefield, card(latest));
        let forest = body(&game, Two, "Forest");
        for ty in ["Land", "Creature", "Forest", "Swamp", "Saproling"] {
            assert!(forest.card.has_type(ty));
        }
        let color = if latest == BELL {
            Color::Black
        } else {
            Color::Green
        };
        assert_eq!(forest.card.colors, 1 << color as u8);
        assert_eq!(forest.power_toughness(), Some((1, 1)));
        remove(&mut game, One, latest, Destination::Graveyard);
        let color = if latest == BELL {
            Color::Green
        } else {
            Color::Black
        };
        assert_eq!(body(&game, Two, "Forest").card.colors, 1 << color as u8);
    }
}

#[test]
fn ai_can_assemble_the_three_card_lock_in_a_main_phase() {
    let mut game = fixture(
        [
            player(
                &[
                    "Plains", "Plains", "Swamp", "Swamp", "Forest", "Forest", "Island", "Island",
                ],
                &[DRANA, BELL, URBORG],
            ),
            player(&["Island", "Swamp"], &[]),
        ],
        One,
    );
    main_phase_with_limit(&mut game, Default::default(), 8).unwrap();
    let remaining = game
        .player(One)
        .hand
        .iter()
        .map(|card| card.name)
        .collect::<Vec<_>>();
    assert!(remaining.is_empty(), "cards left in hand: {remaining:?}");
    assert_eq!(body(&game, Two, "Island").power_toughness(), Some((1, 1)));
    assert!(produce(&mut game, Two, "Island", Color::Blue).is_err());
}

#[test]
#[ignore = "local warmed benchmark"]
fn drana_benchmark() {
    for batch in 0..9 {
        let mut game = fixture(
            [
                player(&[DRANA, BELL], &[URBORG]),
                player(&["Island", "Swamp"], &[]),
            ],
            One,
        );
        let start = std::time::Instant::now();
        for _ in 0..100 {
            game.put_from_hand_onto_battlefield(One, 0).unwrap();
            assert_eq!(body(&game, Two, "Island").power_toughness(), Some((1, 1)));
            assert_eq!(game.player(Two).available_mana_estimate(), 0);
            remove(&mut game, One, URBORG, Destination::Hand);
            assert_eq!(body(&game, Two, "Island").power_toughness(), None);
            assert_eq!(game.player(Two).available_mana_estimate(), 1);
        }
        let elapsed = start.elapsed().as_nanos();
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
