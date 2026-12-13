use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat, Target, card_identity::PlayerZone,
    },
    mana::Color,
};
use std::sync::OnceLock;

const ONE: Seat = Seat::One;
const TWO: Seat = Seat::Two;
const HOGAAK: &str = "Hogaak, Arisen Necropolis";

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

fn setup(creatures: &[&str], grave: usize, from_grave: bool) -> (Game<'static>, CastFrom) {
    let mut player = Player::default();
    for &creature in creatures {
        player.put_in_play(card(creature));
        player.battlefield.last_mut().unwrap().summoning_sick = true;
    }
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    add(&mut game, ONE, PlayerZone::Battlefield, "Forest", 4);
    add(&mut game, ONE, PlayerZone::Battlefield, "Swamp", 3);
    add(&mut game, ONE, PlayerZone::Graveyard, "Forest", grave);
    if from_grave {
        add(&mut game, ONE, PlayerZone::Graveyard, HOGAAK, 1);
        let id = game
            .player(ONE)
            .graveyard
            .last()
            .unwrap()
            .graveyard_id
            .unwrap();
        (game, CastFrom::Graveyard(id))
    } else {
        add(&mut game, ONE, PlayerZone::Hand, HOGAAK, 1);
        (game, CastFrom::Hand(0))
    }
}

fn counts(game: &Game, name: &str, cast: bool, expected: (usize, usize, usize, usize)) {
    let player = game.player(ONE);
    let land = player
        .battlefield
        .iter()
        .filter(|b| b.tapped && b.card.is_land())
        .count();
    let creatures = player
        .battlefield
        .iter()
        .filter(|b| b.tapped && b.card.has_type("Creature"))
        .count();
    let actual = (land, creatures, player.graveyard.len(), player.exile.len());
    assert_eq!(actual, expected, "{name}");
    assert_eq!(
        player.battlefield.iter().any(|b| b.card.name == HOGAAK),
        cast
    );
    println!(
        "TRACE hogaak|{name}|{cast}|{}|{}|{}|{}",
        actual.0, actual.1, actual.2, actual.3
    );
}

#[test]
fn hogaak_needs_two_black_or_green_creatures_instead_of_mana() {
    for (name, board) in [
        ("mana-only", &[][..]),
        ("wrong-color", &["Grizzly Bears", "Ornithopter"] as &[_]),
    ] {
        let (mut game, source) = setup(board, 5, false);
        assert!(!game.can_pay_ai_spell(ONE, source, Target::None, 0));
        assert!(
            game.cast_with_priority(ONE, source, Target::None, 0)
                .is_err()
        );
        assert_eq!(game.player(ONE).hand[0].name, HOGAAK);
        counts(&game, name, false, (0, 0, 5, 0));
    }
    for (name, board, grave) in [
        ("hand", &["Grizzly Bears", "Gravecrawler"] as &[_], 5),
        (
            "generic-convoke",
            &["Grizzly Bears", "Gravecrawler", "Ornithopter"] as &[_],
            4,
        ),
        (
            "mana-creatures",
            &["Llanowar Elves", "Elvish Mystic"] as &[_],
            5,
        ),
    ] {
        let (mut game, source) = setup(board, grave, false);
        assert!(
            game.player(ONE)
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .all(|b| b.summoning_sick)
        );
        assert!(game.can_pay_ai_spell(ONE, source, Target::None, 0));
        game.cast_with_priority(ONE, source, Target::None, 0)
            .unwrap();
        assert_eq!(
            game.stack_cards_of(ONE).next().unwrap().cast_mana,
            Default::default()
        );
        game.resolve_top().unwrap();
        counts(&game, name, true, (0, board.len(), 0, grave));
    }
}

#[test]
fn hogaak_graveyard_permission_excludes_its_own_card_from_delve() {
    let (mut game, source) = setup(&["Grizzly Bears", "Gravecrawler"], 4, true);
    assert!(source.card_in(&game, ONE).is_some());
    assert!(source.card_in(&game, TWO).is_none());
    assert!(
        game.cast_with_priority(ONE, source, Target::None, 0)
            .is_err()
    );
    counts(&game, "graveyard-low", false, (0, 0, 5, 0));
    add(&mut game, ONE, PlayerZone::Graveyard, "Forest", 1);
    game.cast_with_priority(ONE, source, Target::None, 0)
        .unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(ONE).exile.iter().all(|c| c.name != HOGAAK));
    counts(&game, "graveyard", true, (0, 2, 0, 5));
}

#[test]
fn hogaak_can_use_a_free_cast_but_never_accepts_floating_mana() {
    let (mut game, source) = setup(&[], 0, false);
    add(&mut game, ONE, PlayerZone::Battlefield, "Omniscience", 1);
    game.cast_with_priority(ONE, source, Target::None, 0)
        .unwrap();
    game.resolve_top().unwrap();
    counts(&game, "free", true, (0, 0, 0, 0));

    let (mut game, _) = setup(&["Grizzly Bears", "Gravecrawler"], 5, false);
    let swamp = game
        .player(ONE)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Swamp")
        .unwrap()
        .id;
    let mut payment = game.begin_spell_payment(ONE, 0).unwrap();
    let generated = payment.activate(ONE, swamp, Color::Black, None).unwrap();
    assert!(payment.pay(&generated).is_err());
    assert_eq!(payment.floating(ONE).count(), 1);
    assert!(payment.can_cast(Target::None, 0));
    payment.cast(Target::None, 0).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(ONE).available_mana_estimate(), 7);
    counts(&game, "interactive", true, (1, 2, 0, 5));
}

#[test]
fn hogaak_pays_commander_tax_with_delve_or_convoke() {
    let p = Player::default();
    let mut game = Game::commander_game(
        [p, Player::default()],
        [vec![card(HOGAAK)], vec![card("Isamaru, Hound of Konda")]],
    )
    .unwrap();
    game.phase = Phase::Main1;
    add(&mut game, ONE, PlayerZone::Battlefield, "Swamp", 4);
    let source = CastFrom::Command(0);
    for graveyard in [5, 6] {
        add(&mut game, ONE, PlayerZone::Battlefield, "Grizzly Bears", 2);
        add(&mut game, ONE, PlayerZone::Graveyard, "Forest", graveyard);
        if graveyard == 6 {
            assert!(
                game.cast_with_priority(ONE, source, Target::None, 0)
                    .is_err()
            );
            add(&mut game, ONE, PlayerZone::Battlefield, "Ornithopter", 1);
        }
        game.cast_with_priority(ONE, source, Target::None, 0)
            .unwrap();
        game.resolve_top().unwrap();
        let hogaak = game
            .player(ONE)
            .battlefield
            .iter()
            .find(|b| b.card.name == HOGAAK)
            .unwrap()
            .id;
        game.move_from_battlefield(ONE, hogaak, Destination::Graveyard)
            .unwrap();
    }
    assert_eq!(game.player(ONE).commanders[0].command_casts, 2);
    assert_eq!(game.player(ONE).exile.len(), 11);
    assert!(
        game.player(ONE)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land())
            .all(|b| !b.tapped)
    );
}
