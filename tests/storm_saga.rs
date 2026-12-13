use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CardFace, CastFrom, Destination, Game, LandOrigin, Phase, Player, Seat,
        Seat::{One, Two},
        StatCounter, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

const SAGA: &str = "Urza's Saga";
const WISHCLAW: &str = "Wishclaw Talisman";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(board: &[&str], hand: &[&str], library: &[&str]) -> Game<'static> {
    let mut actor = Player::default();
    for name in board {
        actor.put_in_play(card(name));
    }
    actor.hand = hand.iter().map(|name| card(name)).collect();
    actor.library = library.iter().rev().map(|name| card(name)).collect();
    let mut game = Game::before_first_upkeep([actor, Player::default()], One);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn permanent(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    let id = game
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap()
        .id;
    PermanentRef {
        controller: seat,
        id,
    }
}

fn next_own_chapter(game: &mut Game) {
    for _ in 0..2 {
        game.phase = Phase::End;
        game.advance().unwrap();
    }
    assert_eq!(game.active, One);
    game.phase = Phase::Draw;
    game.advance().unwrap();
}

#[test]
fn urzas_saga_trace() {
    let mut game = game(
        &["Mountain", "Mountain", "Ornithopter"],
        &[SAGA],
        &[
            "Sol Ring",
            "Walking Ballista",
            "Darksteel Citadel",
            "Mountain",
        ],
    );
    game.play_land_face(LandOrigin::Hand(0), CardFace::Front)
        .unwrap();
    let saga = permanent(&game, One, SAGA);
    assert!(
        game.activate_mana(One, saga.id, Color::Colorless, None)
            .is_err()
    );
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    game.activate_mana(One, saga.id, Color::Colorless, None)
        .unwrap();
    println!(
        "TRACE storm-saga|chapter-one|mana|{}",
        game.player(One).mana_pool.len()
    );

    next_own_chapter(&mut game);
    let construct = Play {
        source: saga,
        ability: 0,
        targets: Targets::All,
    };
    assert!(game.activate_board_ability(construct).is_err());
    game.resolve_top().unwrap();
    game.activate_board_ability(construct).unwrap();
    game.resolve_top().unwrap();
    let token = game
        .player(One)
        .battlefield
        .iter()
        .find(|body| body.card.is_token)
        .unwrap();
    assert_eq!(token.power_toughness(), Some((2, 2)));
    println!(
        "TRACE storm-saga|chapter-two|construct|{}",
        token.power_toughness().unwrap().0
    );

    next_own_chapter(&mut game);
    assert!(game.resolve_saga_artifact_search(Some(1)).is_err());
    assert!(game.resolve_saga_artifact_search(Some(2)).is_err());
    assert_eq!(game.stack_size(), 1);
    game.activate_board_ability(construct).unwrap();
    game.resolve_top().unwrap();
    game.resolve_saga_artifact_search(Some(0)).unwrap();
    let controls_ring = game
        .player(One)
        .battlefield
        .iter()
        .any(|body| body.card.name == "Sol Ring");
    let sacrificed = game
        .player(One)
        .graveyard
        .iter()
        .any(|card| card.name == SAGA);
    let constructs: Vec<_> = game
        .player(One)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token)
        .map(|body| body.power_toughness().unwrap().0)
        .collect();
    assert!(controls_ring && sacrificed);
    assert_eq!(constructs, [4, 4]);
    println!(
        "TRACE storm-saga|chapter-three|ring|{controls_ring}|saga-sacrificed|{sacrificed}|constructs|{}|power|{}",
        constructs.len(),
        constructs[0]
    );
}

#[test]
fn saga_grants_follow_control_but_expire_when_it_leaves_play() {
    let mut game = game(&[], &[SAGA], &["Mountain"]);
    game.play_land_face(LandOrigin::Hand(0), CardFace::Front)
        .unwrap();
    let saga = permanent(&game, One, SAGA);
    game.resolve_top().unwrap();
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Confiscate"));
    game.cast_without_paying(Two, 0, saga.target()).unwrap();
    game.resolve_stack().unwrap();
    let stolen = permanent(&game, Two, SAGA);
    game.activate_mana(Two, stolen.id, Color::Colorless, None)
        .unwrap();
    game.move_from_battlefield(Two, stolen.id, Destination::Hand)
        .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let reentered = permanent(&game, One, SAGA);
    assert!(
        game.activate_mana(One, reentered.id, Color::Colorless, None)
            .is_err()
    );
    game.resolve_stack().unwrap();
    game.activate_mana(One, reentered.id, Color::Colorless, None)
        .unwrap();
}

fn wishclaw(game: &Game, seat: Seat) -> Play {
    Play {
        source: permanent(game, seat, WISHCLAW),
        ability: 0,
        targets: Targets::All,
    }
}

#[test]
fn wishclaw_trace() {
    let mut game = game(
        &["Swamp", "Swamp", "Swamp"],
        &[WISHCLAW],
        &["Dark Ritual", "Sol Ring"],
    );
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let play = wishclaw(&game, One);
    let counter_count = |game: &Game, seat: Seat| {
        game.player(seat)
            .battlefield
            .iter()
            .find(|body| body.card.name == WISHCLAW)
            .unwrap()
            .counter_count(StatCounter::Wish)
    };
    assert_eq!(counter_count(&game, One), 3);
    println!("TRACE storm-saga|wish|entry|{}", counter_count(&game, One));
    game.activate_board_ability(play).unwrap();
    assert_eq!(counter_count(&game, One), 2);
    println!(
        "TRACE storm-saga|wish|announced|{}",
        counter_count(&game, One)
    );
    assert!(game.resolve_tutor_then_give_source(Some(1), One).is_err());
    assert!(game.resolve_tutor_then_give_source(Some(2), Two).is_err());
    game.resolve_tutor_then_give_source(Some(1), Two).unwrap();
    assert_eq!(game.player(One).hand[0].name, "Sol Ring");
    assert_eq!(counter_count(&game, Two), 2);
    println!(
        "TRACE storm-saga|wish|resolved|{}|opponent-wishes|{}",
        game.player(One).hand[0].name,
        counter_count(&game, Two)
    );
    assert!(game.activate_board_ability(wishclaw(&game, Two)).is_err());
}

#[test]
fn wishclaw_search_resolves_after_departure_and_stifle_preserves_the_paid_cost() {
    let mut game = game(&[WISHCLAW, "Swamp"], &[], &["Dark Ritual"]);
    let play = wishclaw(&game, One);
    game.activate_board_ability(play).unwrap();
    let mut countered = game.clone();
    countered.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    let ability = countered.abilities_on_stack().next().unwrap().id;
    countered
        .cast_without_paying(Two, 0, Target::Ability(ability))
        .unwrap();
    countered.resolve_stack().unwrap();
    assert!(countered.player(One).hand.is_empty());
    assert_eq!(countered.player(One).battlefield[0].wish_counters, 2);

    game.move_from_battlefield(One, play.source.id, Destination::Hand)
        .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.resolve_tutor_then_give_source(Some(0), Two).unwrap();
    assert_eq!(game.player(One).hand[0].name, "Dark Ritual");
    assert!(game.player(Two).battlefield.is_empty());
    assert_eq!(game.player(One).battlefield[1].wish_counters, 3);
}

#[test]
fn trophy_offers_an_untapped_basic_to_the_destroyed_permanents_controller() {
    let mut game = game(&["Swamp", "Forest"], &["Assassin's Trophy"], &[]);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Sol Ring"));
    game.add_card_to_zone(Two, PlayerZone::Library, card("Island"));
    let ring = permanent(&game, Two, "Sol Ring");
    game.cast_main(0, ring.target()).unwrap();
    let mut declined = game.clone();
    declined.decline_basic_land_search().unwrap();
    assert!(declined.player(Two).battlefield.is_empty());
    assert_eq!(declined.player(Two).library[0].name, "Island");
    game.resolve_basic_land_search(Some(0)).unwrap();
    let basic = &game.player(Two).battlefield[0];
    assert_eq!(basic.card.name, "Island");
    assert!(!basic.tapped);
    assert_eq!(game.player(Two).graveyard[0].name, "Sol Ring");
}

#[test]
fn haywire_mite_exiles_a_noncreature_permanent_and_gains_life_after_sacrifice() {
    let mut game = game(&["Haywire Mite", "Forest"], &[], &[]);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Ornithopter"));
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Sol Ring"));
    let source = permanent(&game, One, "Haywire Mite");
    let invalid = permanent(&game, Two, "Ornithopter");
    let valid = permanent(&game, Two, "Sol Ring");
    let play = |target| Play {
        source,
        ability: 0,
        targets: Targets::One(target),
    };
    assert!(game.activate_board_ability(play(invalid)).is_err());
    game.activate_board_ability(play(valid)).unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Haywire Mite");
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 22);
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).exile[0].name, "Sol Ring");
}

#[test]
fn boomerang_basics_draws_only_when_its_caster_controlled_the_target() {
    let mut game = game(&["Island", "Sol Ring"], &["Boomerang Basics"], &["Forest"]);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Ornithopter"));
    let mut opponent = game.clone();
    game.cast_main(0, permanent(&game, One, "Sol Ring").target())
        .unwrap();
    game.resolve_top().unwrap();
    let hand: Vec<_> = game.player(One).hand.iter().map(|card| card.name).collect();
    assert_eq!(hand, ["Sol Ring", "Forest"]);
    opponent
        .cast_main(0, permanent(&opponent, Two, "Ornithopter").target())
        .unwrap();
    opponent.resolve_top().unwrap();
    assert!(opponent.player(One).hand.is_empty());
    assert_eq!(opponent.player(Two).hand[0].name, "Ornithopter");
}

#[test]
fn debt_to_the_deathless_uses_the_life_actually_lost_by_each_opponent() {
    use Seat::Three;
    let mut caster = Player::default();
    for land in ["Plains", "Plains", "Swamp", "Swamp", "Swamp", "Swamp"] {
        caster.put_in_play(card(land));
    }
    caster.hand.push(card("Debt to the Deathless"));
    let mut frozen = Player::default();
    frozen.put_in_play(card("Platinum Emperion"));
    let mut game = Game::before_table_play(
        vec![caster, Player::default(), frozen],
        One,
        &[None, None, None],
    )
    .unwrap();
    game.phase = Phase::Main1;
    game.check_state_effects();
    game.cast_from_x(CastFrom::Hand(0), Target::None, 2)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 16);
    assert_eq!(game.player(Three).life, 20);
    assert_eq!(game.player(One).life, 24);
}

#[test]
fn nihil_spellbomb_draws_before_exiling_and_allows_the_draw_to_be_declined() {
    let mut game = game(&["Nihil Spellbomb", "Swamp"], &[], &["Mountain"]);
    let victim = card("Sol Ring");
    game.add_card_to_zone(Two, PlayerZone::Graveyard, victim);
    let bomb = permanent(&game, One, "Nihil Spellbomb");
    game.activate_board_ability(Play {
        source: bomb,
        ability: 0,
        targets: Targets::Player(Two),
    })
    .unwrap();
    assert_eq!(game.stack_size(), 2);
    assert_eq!(game.player(One).graveyard[0].name, "Nihil Spellbomb");
    let mut declined = game.clone();
    declined.resolve_paid_death_draw(false).unwrap();
    assert!(declined.player(One).hand.is_empty());
    game.resolve_paid_death_draw(true).unwrap();
    assert_eq!(game.player(One).hand[0].name, "Mountain");
    assert_eq!(game.player(Two).graveyard.len(), 1);
    game.resolve_top().unwrap();
    declined.resolve_top().unwrap();
    for resolved in [game, declined] {
        assert!(resolved.player(Two).graveyard.is_empty());
        assert_eq!(resolved.player(Two).exile[0].name, "Sol Ring");
    }
}
