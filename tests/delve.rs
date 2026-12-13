use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{Card, CastFrom, Game, Phase, Player, Seat, Target, card_identity::PlayerZone},
};
use std::sync::OnceLock;

const ONE: Seat = Seat::One;
const TWO: Seat = Seat::Two;
const CRUISE: &str = "Treasure Cruise";
const FODDER: [&str; 8] = [
    "Grizzly Bears",
    "Mountain",
    "Shock",
    "Forest",
    "Swamp",
    "Plains",
    "Opt",
    "Island",
];

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    let db = DB.get_or_init(|| Catalog::installed().unwrap());
    parse_card(db.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, name: &str, count: usize) {
    for _ in 0..count {
        game.add_card_to_zone(seat, zone, card(name));
    }
}

fn fixture(islands: usize, grave: &[&str]) -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    add(&mut game, ONE, PlayerZone::Battlefield, "Island", islands);
    add(&mut game, ONE, PlayerZone::Library, "Forest", 9);
    for &name in grave {
        add(&mut game, ONE, PlayerZone::Graveyard, name, 1);
    }
    game
}

fn cruises(game: &Game, seat: Seat) -> (usize, usize, usize, usize) {
    let player = game.player(seat);
    (
        player
            .battlefield
            .iter()
            .filter(|body| body.tapped && body.card.is_land())
            .count(),
        player.graveyard.len(),
        player.exile.len(),
        player.hand.len(),
    )
}

#[test]
fn cruise_pays_only_generic_mana_after_spell_cost_modifiers() {
    for (name, islands, count, modifier, expected) in [
        ("ordinary", 8, 0, None, (8, 1, 0, 3)),
        ("partial", 4, 4, None, (4, 1, 4, 3)),
        ("full", 1, 8, None, (1, 2, 7, 3)),
        (
            "raised",
            1,
            8,
            Some((TWO, "Sphere of Resistance")),
            (1, 1, 8, 3),
        ),
        (
            "reduced",
            1,
            8,
            Some((ONE, "Goblin Electromancer")),
            (1, 3, 6, 3),
        ),
    ] {
        let mut game = fixture(islands, &FODDER[..count]);
        if let Some((seat, name)) = modifier {
            add(&mut game, seat, PlayerZone::Battlefield, name, 1);
        }
        add(&mut game, ONE, PlayerZone::Hand, CRUISE, 1);
        game.cast_with_priority(ONE, CastFrom::Hand(0), Target::None, 0)
            .unwrap();
        if name == "full" {
            assert_eq!(game.player(ONE).graveyard[0].name, "Grizzly Bears");
            assert_eq!(
                game.stack_cards_of(ONE)
                    .next()
                    .unwrap()
                    .delve_cards
                    .as_ref()
                    .unwrap()
                    .len(),
                7
            );
        }
        game.resolve_top().unwrap();
        let actual = cruises(&game, ONE);
        assert_eq!(actual, expected, "{name}");
        println!(
            "TRACE delve|{name}|{}|{}|{}|{}",
            actual.0, actual.1, actual.2, actual.3
        );
    }
}

#[test]
fn explicit_delve_can_use_fewer_cards_and_illegal_payment_is_atomic() {
    for (name, selected, islands) in [("selected", 2, 6), ("declined", 0, 8)] {
        let mut game = fixture(islands, &FODDER);
        add(&mut game, ONE, PlayerZone::Hand, CRUISE, 1);
        let ids: Vec<_> = game
            .player(ONE)
            .graveyard
            .iter()
            .take(selected)
            .map(|c| c.graveyard_id.unwrap())
            .collect();
        game.cast_with_delve(ONE, CastFrom::Hand(0), Target::None, 0, &ids)
            .unwrap();
        game.resolve_top().unwrap();
        let actual = cruises(&game, ONE);
        assert_eq!(actual, (islands, 9 - selected, selected, 3));
        println!(
            "TRACE delve|{name}|{}|{}|{}|{}",
            actual.0, actual.1, actual.2, actual.3
        );
    }
    let mut game = fixture(1, &FODDER);
    add(&mut game, ONE, PlayerZone::Hand, CRUISE, 1);
    let ids: Vec<_> = game
        .player(ONE)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    for invalid in [&ids[..], &ids[..6], &[ids[0]; 7], &[u64::MAX; 7]] {
        assert!(
            game.cast_with_delve(ONE, CastFrom::Hand(0), Target::None, 0, invalid)
                .is_err()
        );
        assert_eq!(cruises(&game, ONE), (0, 8, 0, 1));
        assert_eq!(game.stack_size(), 0);
    }

    let mut game = fixture(0, &FODDER);
    add(&mut game, ONE, PlayerZone::Battlefield, "Mountain", 1);
    add(&mut game, ONE, PlayerZone::Hand, CRUISE, 1);
    assert!(
        game.cast_with_priority(ONE, CastFrom::Hand(0), Target::None, 0)
            .is_err()
    );
    assert_eq!(cruises(&game, ONE), (0, 8, 0, 1));
}

#[test]
fn delve_and_escape_pay_with_distinct_cards_and_preserve_the_spell() {
    let mut game = fixture(1, &FODDER);
    add(&mut game, ONE, PlayerZone::Graveyard, "Forest", 2);
    add(&mut game, ONE, PlayerZone::Graveyard, CRUISE, 1);
    add(
        &mut game,
        ONE,
        PlayerZone::Battlefield,
        "Underworld Breach",
        1,
    );
    let spell = game
        .player(ONE)
        .graveyard
        .last()
        .unwrap()
        .graveyard_id
        .unwrap();
    let source = CastFrom::GrantedEscape {
        owner: ONE,
        id: spell,
        exiles: 3,
    };
    assert!(
        game.cast_with_delve(ONE, source, Target::None, 0, &[spell])
            .is_err()
    );
    assert_eq!(cruises(&game, ONE), (0, 11, 0, 0));
    game.cast_with_priority(ONE, source, Target::None, 0)
        .unwrap();
    assert_eq!(game.stack_cards_of(ONE).next().unwrap().name, CRUISE);
    game.resolve_top().unwrap();
    let actual = cruises(&game, ONE);
    assert_eq!(actual, (1, 1, 10, 3));
    assert_eq!(game.player(ONE).graveyard[0].name, CRUISE);
    println!(
        "TRACE delve|escape|{}|{}|{}|{}",
        actual.0, actual.1, actual.2, actual.3
    );
}

#[test]
fn dig_through_time_needs_two_colored_mana_and_resolves_after_delve() {
    let mut game = fixture(2, &FODDER);
    add(&mut game, ONE, PlayerZone::Hand, "Dig Through Time", 1);
    game.cast_with_priority(ONE, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    game.resolve_top().unwrap();
    let actual = cruises(&game, ONE);
    assert_eq!(actual, (2, 3, 6, 2));
    assert_eq!(game.player(ONE).library.len(), 7);
    println!(
        "TRACE delve|dig|{}|{}|{}|{}",
        actual.0, actual.1, actual.2, actual.3
    );
}

#[test]
fn delve_pays_generic_cost_for_each_announced_x() {
    let mut game = fixture(0, &FODDER[..5]);
    add(&mut game, ONE, PlayerZone::Battlefield, "Swamp", 4);
    add(&mut game, ONE, PlayerZone::Hand, "Empty the Pits", 1);
    let source = CastFrom::Hand(0);
    assert!(game.can_pay_ai_spell(ONE, source, Target::None, 2));
    assert!(!game.can_pay_ai_spell(ONE, source, Target::None, 3));
    game.cast_with_priority(ONE, source, Target::None, 2)
        .unwrap();
    game.resolve_top().unwrap();
    let actual = cruises(&game, ONE);
    assert_eq!(actual, (4, 2, 4, 0));
    assert_eq!(
        game.player(ONE)
            .battlefield
            .iter()
            .filter(|body| body.tapped && body.card.is_token && body.card.has_type("Zombie"))
            .count(),
        2
    );
    println!(
        "TRACE delve|variable|{}|{}|{}|{}",
        actual.0, actual.1, actual.2, actual.3
    );
}
