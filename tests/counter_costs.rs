use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    let db = DB.get_or_init(|| Catalog::installed().unwrap());
    parse_card(db.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, name: &str) -> CastFrom {
    let index = game.player(seat).hand.len();
    game.add_card_to_zone(seat, zone, card(name));
    CastFrom::Hand(index)
}

fn fixture(one: &[&str], two: &[&str]) -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    for (seat, lands) in [(One, one), (Two, two)] {
        for &land in lands {
            add(&mut game, seat, PlayerZone::Battlefield, land);
        }
        for name in ["Island", "Forest", "Mountain"] {
            add(&mut game, seat, PlayerZone::Library, name);
        }
    }
    game
}

fn cast(game: &mut Game<'static>, seat: Seat, name: &str, target: Target, x: u16) -> Target {
    let source = add(game, seat, PlayerZone::Hand, name);
    game.cast_with_priority(seat, source, target, x).unwrap();
    Target::Spell(game.top_spell_id().unwrap())
}

fn tapped(game: &Game, seat: Seat) -> usize {
    game.player(seat)
        .battlefield
        .iter()
        .filter(|permanent| permanent.card.is_land() && permanent.tapped)
        .count()
}

fn knot_fixture(spare: usize, delve: usize, islands: usize) -> (Game<'static>, Target, CastFrom) {
    let mut lands = vec!["Mountain"];
    lands.extend(std::iter::repeat_n("Island", spare));
    let mut game = fixture(&lands, &vec!["Island"; islands]);
    for _ in 0..delve {
        add(&mut game, Two, PlayerZone::Graveyard, "Forest");
    }
    let target = cast(&mut game, One, "Lightning Bolt", Target::Player(Two), 0);
    let knot = add(&mut game, Two, PlayerZone::Hand, "Logic Knot");
    (game, target, knot)
}

#[test]
fn logic_knot_counts_announced_x_after_delve() {
    for (name, x, spare, pays, expected) in [
        ("paid", 2, 2, Some(true), (3, 17)),
        ("declined", 2, 2, Some(false), (1, 20)),
        ("short", 2, 1, None, (1, 20)),
        ("zero", 0, 0, None, (1, 17)),
    ] {
        let (mut game, target, knot) = knot_fixture(spare, 3, 2);
        game.cast_with_priority(Two, knot, target, x).unwrap();
        if name == "short" {
            assert!(game.resolve_top_paying_counter_fee(true).is_err());
            assert_eq!(game.stack_size(), 2);
            assert_eq!(tapped(&game, One), 1);
        }
        if let Some(pay) = pays {
            game.resolve_top_paying_counter_fee(pay).unwrap();
        }
        game.resolve_stack().unwrap();
        let (used, life) = (tapped(&game, One), game.player(Two).life);
        let exiled = game.player(Two).exile.len();
        assert_eq!((used, life), expected, "{name}");
        assert_eq!(exiled, usize::from(x));
        assert_eq!(tapped(&game, Two), 2);
        println!("TRACE counter-costs|knot-{name}|{used}|{life}|{exiled}");
    }
}

#[test]
fn logic_knot_ai_pays_only_enough_to_make_the_fee_unpayable() {
    for (name, spare, delve, islands, expected) in [
        ("mana", 1, 0, 5, (2, 20, 0)),
        ("delve", 1, 4, 2, (2, 20, 2)),
        ("short", 2, 2, 2, (0, 17, 0)),
    ] {
        let (mut game, target, knot) = knot_fixture(spare, delve, islands);
        let x = game.ai_x_for(Two, knot, target);
        game.resolve_with_responses().unwrap();
        let life = game.player(Two).life;
        let exiled = game.player(Two).exile.len();
        assert_eq!((x, life, exiled), expected);
        let marker = if name == "delve" {
            "DIVERGENCE"
        } else {
            "TRACE"
        };
        println!("{marker} counter-costs|knot-ai-{name}|{x}|{life}|{exiled}");
    }
}

#[test]
fn stack_mana_value_includes_each_announced_x_and_ignores_phyrexian_payment() {
    for (spell, x, mana, responses) in [
        (
            "Walking Ballista",
            1,
            &["Island", "Island"][..],
            [false, false, true, true, false],
        ),
        (
            "Walking Ballista",
            2,
            &["Island"; 4],
            [false, false, false, true, true],
        ),
        ("Memnite", 0, &[], [false, true, false, true, false]),
        ("Gitaxian Probe", 0, &[], [true, true, false, false, false]),
    ] {
        let mut game = fixture(mana, &["Island"; 3]);
        let chosen = if spell == "Gitaxian Probe" {
            Target::Player(Two)
        } else {
            Target::None
        };
        let target = cast(&mut game, One, spell, chosen, x);
        for (counter, legal) in [
            "Mental Misstep",
            "Minor Misstep",
            "Spell Snare",
            "Horribly Awry",
            "Disdainful Stroke",
        ]
        .into_iter()
        .zip(responses)
        {
            let source = add(&mut game, Two, PlayerZone::Hand, counter);
            let actual = game.can_pay_ai_spell(Two, source, target, 0);
            assert_eq!(actual, legal, "{counter} on {spell} with X={x}");
            println!("TRACE counter-costs|target|{spell}|{x}|{counter}|{actual}");
        }
    }
}

#[test]
fn mental_misstep_allows_manual_life_payment_and_ai_uses_blue() {
    for (name, mana, ai, life) in [
        ("blue", &["Island"][..], true, 20),
        ("life", &[][..], false, 18),
    ] {
        let mut game = fixture(&["Mountain"], mana);
        let target = cast(&mut game, One, "Lightning Bolt", Target::Player(Two), 0);
        let source = add(&mut game, Two, PlayerZone::Hand, "Mental Misstep");
        assert_eq!(game.can_pay_ai_spell(Two, source, target, 0), ai, "{name}");
        game.cast_with_priority(Two, source, target, 0).unwrap();
        game.resolve_stack().unwrap();
        assert_eq!(game.player(Two).life, life);
        assert_eq!(tapped(&game, Two), usize::from(ai));
        if ai {
            println!("TRACE counter-costs|misstep-blue|{life}|1");
        }
    }
}

#[test]
fn flusterstorm_copies_keep_separate_targets_and_payments() {
    let mut game = fixture(&["Island", "Island", "Island", "Mountain"], &["Island"]);
    let sorcery = cast(&mut game, One, "Divination", Target::None, 0);
    let instant = cast(&mut game, One, "Shock", Target::Player(Two), 0);
    let storm = cast(&mut game, Two, "Flusterstorm", sorcery, 0);
    assert_eq!(game.stack_size(), 4);
    game.resolve_storm_targets(&[sorcery, instant]).unwrap();
    let copies = game.stack_size() - 3;
    assert_eq!(copies, 2);
    game.resolve_stack().unwrap();
    let life = game.player(Two).life;
    let hand = game.player(One).hand.len();
    assert_eq!((life, hand), (20, 0));
    assert_eq!(game.player(Two).graveyard.len(), 1);
    assert_eq!(game.player(Two).graveyard[0].name, "Flusterstorm");
    assert!(!game.stack_targets().any(|(_, target)| target == storm));
    println!("TRACE counter-costs|flusterstorm|{copies}|{life}|{hand}");

    let mut game = fixture(&["Island"], &["Island"]);
    let creature = cast(&mut game, One, "Memnite", Target::None, 0);
    let source = add(&mut game, Two, PlayerZone::Hand, "Flusterstorm");
    assert!(game.cast_with_priority(Two, source, creature, 0).is_err());

    let mut game = fixture(&["Mountain", "Island"], &["Island"]);
    cast(&mut game, One, "Memnite", Target::None, 0);
    game.resolve_top().unwrap();
    let bolt = cast(&mut game, One, "Lightning Bolt", Target::Player(Two), 0);
    cast(&mut game, Two, "Flusterstorm", bolt, 0);
    game.resolve_storm_targets(&[bolt, bolt]).unwrap();
    game.resolve_top_paying_counter_fee(true).unwrap();
    assert_eq!(tapped(&game, One), 2);
    assert_eq!(game.stack_size(), 3);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 20);
}

#[test]
fn variable_fee_preserves_destinations_and_subabilities() {
    let mut game = fixture(&["Mountain"], &["Island"; 2]);
    let bolt = cast(&mut game, One, "Lightning Bolt", Target::Player(Two), 0);
    cast(&mut game, Two, "Syncopate", bolt, 1);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).exile[0].name, "Lightning Bolt");

    let mut game = fixture(&["Mountain", "Island"], &["Island"; 2]);
    let bolt = cast(&mut game, One, "Lightning Bolt", Target::Player(Two), 0);
    cast(&mut game, Two, "Condescend", bolt, 1);
    let mut declined = game.clone();
    game.resolve_top_paying_counter_fee(true).unwrap();
    declined.resolve_top_paying_counter_fee(false).unwrap();
    assert_eq!((game.stack_size(), declined.stack_size()), (1, 0));
    assert_eq!(game.player(Two).scry_this_turn, 1);
    assert_eq!(declined.player(Two).scry_this_turn, 1);
}
