use forge_native::{
    catalog::Catalog,
    duel::{choose_main_cast, parse_card},
    game::{
        Card, CastFrom, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};
use std::sync::OnceLock;

const HOLLOW: &str = "Hollow One";

fn loaded(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, name: &str) {
    game.add_card_to_zone(seat, zone, loaded(name));
}

fn fixture(lands: &[&str]) -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    for &land in lands {
        add(&mut game, One, PlayerZone::Battlefield, land);
    }
    for seat in [One, Two] {
        for _ in 0..10 {
            add(&mut game, seat, PlayerZone::Library, "Island");
        }
    }
    game
}

fn cycle(game: &mut Game<'static>, seat: Seat, name: &str) {
    let index = game.player(seat).hand.len();
    add(game, seat, PlayerZone::Hand, name);
    game.cycle(seat, index).unwrap();
    game.resolve_stack().unwrap();
}

fn cast(game: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let index = game.player(seat).hand.len();
    add(game, seat, PlayerZone::Hand, name);
    game.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap();
}

fn tapped(game: &Game, seat: Seat) -> usize {
    game.player(seat)
        .battlefield
        .iter()
        .filter(|body| body.tapped)
        .count()
}

#[test]
fn hollow_one_counts_cycling_once_and_other_players_separately() {
    for (name, actor, cards, expected) in [
        ("none", One, 0, 5),
        ("cycled", One, 1, 3),
        ("other-player", Two, 1, 5),
        ("zero", One, 3, 0),
    ] {
        let mut game = fixture(&["Swamp"; 5]);
        for _ in 0..cards {
            cycle(&mut game, actor, "Street Wraith");
        }
        add(&mut game, One, PlayerZone::Graveyard, "Forest");
        cast(&mut game, One, HOLLOW, Target::None);
        game.resolve_stack().unwrap();
        let used = tapped(&game, One);
        assert_eq!(used, expected);
        println!("TRACE discard-count|hollow-{name}|{used}");
    }
}

#[test]
fn hollow_one_reads_the_discard_cost_even_before_cycling_resolves() {
    let mut game = fixture(&["Swamp"; 5]);
    add(&mut game, One, PlayerZone::Battlefield, "Vedalken Orrery");
    add(&mut game, One, PlayerZone::Hand, HOLLOW);
    add(&mut game, One, PlayerZone::Hand, HOLLOW);
    game.cycle(One, 1).unwrap();
    assert_eq!(tapped(&game, One), 2);
    game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(tapped(&game, One), 5);
    assert_eq!(game.player(One).graveyard[0].name, HOLLOW);
    assert_eq!(
        game.player(One).battlefield.last().unwrap().card.name,
        HOLLOW
    );
    println!("TRACE discard-count|hollow-cycle-cost|2|3");
}

#[test]
fn hollow_one_counts_each_paid_discard_including_madness_and_resets_each_turn() {
    let mut game = fixture(&["Mountain", "Mountain", "Swamp"]);
    for name in ["Cathartic Reunion", "Fiery Temper", "Mountain", HOLLOW] {
        add(&mut game, One, PlayerZone::Hand, name);
    }
    game.cast_discarding(One, CastFrom::Hand(0), Target::None, 0, &[1, 2])
        .unwrap();
    assert_eq!(game.player(One).exile[0].name, "Fiery Temper");
    game.resolve_madness(None).unwrap();
    game.resolve_stack().unwrap();
    game.phase = Phase::Main2;
    let pick = choose_main_cast(&game).expect("Hollow One costs one mana after the two discards");
    assert_eq!(pick, CastFrom::Hand(0));
    game.cast_from(pick, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(tapped(&game, One), 3);

    let mut game = fixture(&["Swamp"; 3]);
    cycle(&mut game, One, "Street Wraith");
    add(&mut game, One, PlayerZone::Hand, HOLLOW);
    game.phase = Phase::Main2;
    assert_eq!(choose_main_cast(&game), Some(CastFrom::Hand(1)));
    while game.active != Two {
        game.advance().unwrap();
        game.resolve_stack().unwrap();
    }
    while game.active != One {
        game.advance().unwrap();
        game.resolve_stack().unwrap();
    }
    while game.phase != Phase::Main2 {
        game.advance().unwrap();
        game.resolve_stack().unwrap();
    }
    assert!(choose_main_cast(&game).is_none());
    println!("TRACE discard-count|reset|false");
}

#[test]
fn restoring_a_checkpoint_also_restores_discard_discounts() {
    let mut game = fixture(&["Swamp"; 3]);
    game.phase = Phase::Main2;
    add(&mut game, One, PlayerZone::Hand, HOLLOW);
    game.set_undo_enabled(true);
    let mut history = game.checkpoint_history();
    let mark = history.capture(&game).unwrap();
    cycle(&mut game, One, "Street Wraith");
    assert!(choose_main_cast(&game).is_some());
    assert!(history.restore(&mut game, &mark));
    assert!(choose_main_cast(&game).is_none());
}

#[test]
fn change_of_fortune_draws_after_discarding_its_controllers_remaining_hand() {
    let mut game = fixture(&["Mountain"; 4]);
    cycle(&mut game, One, "Street Wraith");
    add(&mut game, One, PlayerZone::Hand, "Forest");
    add(&mut game, Two, PlayerZone::Hand, "Swamp");
    cast(&mut game, One, "Change of Fortune", Target::None);
    game.resolve_stack().unwrap();
    let hand = game.player(One).hand.len();
    let graveyard = game.player(One).graveyard.len();
    let other_hand = game.player(Two).hand.len();
    assert_eq!((hand, graveyard, other_hand), (3, 4, 1));
    println!("TRACE discard-count|fortune|{hand}|{graveyard}|{other_hand}");
}

#[test]
fn dream_salvage_counts_the_target_opponents_discards_at_resolution() {
    let mut game = fixture(&["Swamp"]);
    add(&mut game, One, PlayerZone::Hand, "Dream Salvage");
    let source = CastFrom::Hand(0);
    assert!(
        game.cast_with_priority(One, source, Target::Player(One), 0)
            .is_err()
    );
    assert!(choose_main_cast(&game).is_none());
    game.cast_with_priority(One, source, Target::Player(Two), 0)
        .unwrap();
    add(&mut game, Two, PlayerZone::Hand, "Street Wraith");
    game.cycle(Two, 0).unwrap();
    game.resolve_stack().unwrap();
    let (own, other) = (game.player(One).hand.len(), game.player(Two).hand.len());
    assert_eq!((own, other), (1, 1));
    println!("TRACE discard-count|salvage|{own}|{other}");
}

#[test]
fn recalibrate_draws_only_when_its_controller_discarded_this_turn() {
    for discard in [false, true] {
        let mut game = fixture(&["Island"; 2]);
        if discard {
            cycle(&mut game, One, "Street Wraith");
        }
        add(&mut game, Two, PlayerZone::Battlefield, "Grizzly Bears");
        let target = Target::Creature {
            controller: Two,
            id: game.player(Two).battlefield[0].id,
        };
        cast(&mut game, One, "Recalibrate", target);
        game.resolve_stack().unwrap();
        let own = game.player(One).hand.len();
        let other = game.player(Two).hand.len();
        assert_eq!((own, other), (usize::from(discard) * 2, 1));
        println!("TRACE discard-count|recalibrate-{discard}|{own}|{other}");
    }
}
