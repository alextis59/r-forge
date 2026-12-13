use forge_native::{
    catalog::Catalog,
    duel::{choose_main_cast, parse_card},
    game::{
        Card, CastFrom, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
    mana::Color,
};
use std::sync::OnceLock;

const ENDING: &str = "Prismatic Ending";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    let db = DB.get_or_init(|| Catalog::installed().unwrap());
    parse_card(db.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, name: &str) {
    game.add_card_to_zone(seat, zone, card(name));
}

fn fixture(one: &[&str], two: &[&str]) -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    for (seat, lands) in [(One, one), (Two, two)] {
        for &land in lands {
            add(&mut game, seat, PlayerZone::Battlefield, land);
        }
        for _ in 0..8 {
            add(&mut game, seat, PlayerZone::Library, "Island");
        }
    }
    game
}

fn permanent(game: &Game, seat: Seat, name: &str) -> Target {
    let body = game
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap();
    Target::Creature {
        controller: seat,
        id: body.id,
    }
}

fn colors(game: &Game) -> u16 {
    let spell = game.top_spell_id().unwrap();
    game.spell_on_stack(spell)
        .unwrap()
        .0
        .cast_mana
        .color_count()
}

fn cast(game: &mut Game<'static>, seat: Seat, name: &str, target: Target, x: u16) -> u16 {
    let source = CastFrom::Hand(game.player(seat).hand.len());
    add(game, seat, PlayerZone::Hand, name);
    game.cast_with_priority(seat, source, target, x).unwrap();
    colors(game)
}

fn present(game: &Game, seat: Seat, name: &str) -> bool {
    game.player(seat)
        .battlefield
        .iter()
        .any(|b| b.card.name == name)
}

#[test]
fn prismatic_ending_uses_physical_colors_on_resolution_and_can_target_an_expensive_permanent() {
    for (name, lands, target_name, x, want, exile) in [
        (
            "one",
            &["Plains", "Plains", "Wastes"][..],
            "Grizzly Bears",
            2,
            1,
            false,
        ),
        (
            "two",
            &["Plains", "Plains", "Forest"],
            "Grizzly Bears",
            1,
            2,
            true,
        ),
        (
            "three",
            &["Plains", "Island", "Mountain"],
            "Glorious Anthem",
            2,
            3,
            true,
        ),
        ("zero-mv", &["Plains"], "Memnite", 0, 1, true),
    ] {
        let mut game = fixture(lands, &[target_name, "Darksteel Citadel"]);
        let target = permanent(&game, Two, target_name);
        let land = permanent(&game, Two, "Darksteel Citadel");
        add(&mut game, One, PlayerZone::Hand, ENDING);
        let source = CastFrom::Hand(0);
        assert!(game.cast_with_priority(One, source, land, x).is_err());
        assert_eq!(game.can_pay_ai_spell(One, source, target, x), exile);
        game.cast_with_priority(One, source, target, x).unwrap();
        let spent = colors(&game);
        game.resolve_stack().unwrap();
        let exiled = game.player(Two).exile.iter().any(|c| c.name == target_name);
        assert_eq!((spent, exiled), (want, exile), "{name}");
        println!("TRACE converge|ending-{name}|{spent}|{exiled}");
    }
}

#[test]
fn ai_picks_the_smallest_ending_x_that_can_exile_its_chosen_target() {
    let mut game = fixture(
        &["Plains", "Forest", "Island", "Mountain"],
        &["Grizzly Bears", "Serra Angel"],
    );
    add(&mut game, One, PlayerZone::Hand, ENDING);
    let source = CastFrom::Hand(0);
    let bear = permanent(&game, Two, "Grizzly Bears");
    let angel = permanent(&game, Two, "Serra Angel");
    assert_eq!(game.ai_x_for(One, source, bear), 1);
    assert_eq!(game.ai_x_for(One, source, angel), 0);
    assert_eq!(choose_main_cast(&game), Some(source));

    let mut taxed = fixture(
        &["Plains", "Forest"],
        &["Grizzly Bears", "Sphere of Resistance"],
    );
    add(&mut taxed, One, PlayerZone::Hand, ENDING);
    let bear = permanent(&taxed, Two, "Grizzly Bears");
    let x = taxed.ai_x_for(One, source, bear);
    assert_eq!(x, 0);
    assert!(taxed.can_pay_ai_spell(One, source, bear, x));
    taxed.cast_with_priority(One, source, bear, x).unwrap();
    assert_eq!(colors(&taxed), 2);
}

#[test]
fn explicit_payment_can_spend_fewer_colors_and_as_though_mana_counts_its_actual_color() {
    let mut game = fixture(&["Plains", "Plains", "Forest"], &["Grizzly Bears"]);
    add(&mut game, One, PlayerZone::Hand, ENDING);
    let target = permanent(&game, Two, "Grizzly Bears");
    let first = game.player(One).battlefield[0].id;
    let second = game.player(One).battlefield[1].id;
    let mut payment = game.begin_spell_payment(One, 0).unwrap();
    payment.activate(One, first, Color::White, None).unwrap();
    payment.activate(One, second, Color::White, None).unwrap();
    let white: Vec<_> = payment.floating(One).collect();
    payment.pay(&white).unwrap();
    payment.cast(target, 1).unwrap();
    assert_eq!(colors(&game), 1);
    game.resolve_stack().unwrap();
    assert!(present(&game, Two, "Grizzly Bears"));

    let mut game = fixture(&["Plains"; 3], &["Mycosynth Lattice"]);
    let spent = cast(&mut game, One, "Painful Truths", Target::None, 0);
    assert_eq!(spent, 1);
    game.resolve_stack().unwrap();
    assert_eq!(
        (game.player(One).life, game.player(One).hand.len()),
        (19, 1)
    );
}

#[test]
fn a_spell_copy_keeps_x_but_has_no_colors_spent() {
    let mut game = fixture(
        &["Plains", "Forest"],
        &[
            "Island",
            "Island",
            "Grizzly Bears",
            "Glorious Anthem",
            "Memnite",
        ],
    );
    let bear = permanent(&game, Two, "Grizzly Bears");
    let anthem = permanent(&game, Two, "Glorious Anthem");
    let memnite = permanent(&game, Two, "Memnite");
    cast(&mut game, One, ENDING, bear, 1);
    let original = Target::Spell(game.top_spell_id().unwrap());
    cast(&mut game, Two, "Twincast", original, 0);
    let mut against_anthem = game.clone();
    against_anthem
        .resolve_copy_spell_targets(&[anthem])
        .unwrap();
    let copy = against_anthem
        .spell_on_stack(against_anthem.top_spell_id().unwrap())
        .unwrap()
        .0;
    assert_eq!((copy.x_paid, copy.cast_mana.color_count()), (1, 0));
    against_anthem.resolve_stack().unwrap();
    assert!(present(&against_anthem, Two, "Glorious Anthem"));
    assert!(!present(&against_anthem, Two, "Grizzly Bears"));
    game.resolve_copy_spell_targets(&[memnite]).unwrap();
    game.resolve_stack().unwrap();
    assert!(!present(&game, Two, "Memnite"));
}

#[test]
fn converge_drives_draw_life_loss_and_follow_up_discard() {
    let mut game = fixture(&["Swamp", "Forest", "Island", "Swamp"], &[]);
    let spent = cast(&mut game, One, "Painful Truths", Target::None, 0);
    game.resolve_stack().unwrap();
    assert_eq!(
        (spent, game.player(One).hand.len(), game.player(One).life),
        (3, 3, 17)
    );
    println!("TRACE converge|painful|{spent}|3|17");

    let mut game = fixture(&["Island", "Forest", "Swamp", "Mountain"], &[]);
    let spent = cast(&mut game, One, "Brilliant Spectrum", Target::None, 0);
    game.resolve_stack().unwrap();
    assert_eq!(
        (
            spent,
            game.player(One).hand.len(),
            game.player(One).graveyard.len()
        ),
        (4, 2, 3)
    );
    println!("TRACE converge|brilliant|{spent}|2|3");

    let mut game = fixture(&["Island", "Forest", "Swamp", "Swamp", "Mountain"], &[]);
    for _ in 0..5 {
        add(&mut game, Two, PlayerZone::Hand, "Island");
    }
    let spent = cast(&mut game, One, "Arcane Omens", Target::Player(Two), 0);
    game.resolve_stack().unwrap();
    assert_eq!((spent, game.player(Two).hand.len()), (4, 1));
    println!("TRACE converge|omens|{spent}|1");
}

#[test]
fn converge_sets_damage_and_token_count_for_the_announced_payment() {
    let mut game = fixture(
        &["Mountain", "Island", "Forest", "Serra Angel"],
        &["Hill Giant", "Grizzly Bears"],
    );
    let spent = cast(&mut game, One, "Radiant Flames", Target::None, 0);
    game.resolve_stack().unwrap();
    assert_eq!(spent, 3);
    assert!(present(&game, One, "Serra Angel"));
    assert_eq!(game.player(Two).graveyard.len(), 2);
    assert_eq!(game.player(Two).life, 20);
    println!("TRACE converge|flames|{spent}|2|20");

    let mut game = fixture(&["Mountain", "Island", "Forest", "Swamp", "Plains"], &[]);
    for _ in 0..2 {
        add(&mut game, One, PlayerZone::Battlefield, "Mountain");
    }
    let spent = cast(&mut game, One, "Kaleidoscorch", Target::Player(Two), 0);
    game.resolve_stack().unwrap();
    let visit = game.player(One).graveyard[0].graveyard_id.unwrap();
    let flashback = game.graveyard_casts_for(One, One, visit).next().unwrap();
    game.cast_with_priority(One, flashback, Target::Player(Two), 0)
        .unwrap();
    let flashed = colors(&game);
    game.resolve_stack().unwrap();
    assert_eq!((spent, flashed, game.player(Two).life), (2, 4, 14));
    assert_eq!(game.player(One).exile[0].name, "Kaleidoscorch");

    let mut game = fixture(&["Island", "Island", "Island", "Forest"], &[]);
    let spent = cast(&mut game, One, "Sweep the Skies", Target::None, 2);
    game.resolve_stack().unwrap();
    let tokens = game
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .count();
    assert_eq!((spent, tokens), (2, 2));
    println!("TRACE converge|sweep|{spent}|{tokens}");
}

#[test]
fn exert_influence_rechecks_current_power_and_sunburst_can_scale_the_paid_colors() {
    for grows in [false, true] {
        let mut game = fixture(
            &["Island", "Island", "Island", "Forest", "Mountain"],
            &["Forest", "Hill Giant"],
        );
        let giant = permanent(&game, Two, "Hill Giant");
        let spent = cast(&mut game, One, "Exert Influence", giant, 0);
        if grows {
            cast(&mut game, Two, "Giant Growth", giant, 0);
        }
        game.resolve_stack().unwrap();
        let stolen = present(&game, One, "Hill Giant");
        assert_eq!((spent, stolen), (3, !grows));
        println!("TRACE converge|exert-{grows}|{spent}|{stolen}");
    }
    for (name, lands, x, expected) in [
        ("Skyrider Elf", &["Forest", "Island"][..], 0, 2),
        ("Skyrider Elf", &["Forest", "Island", "Plains"], 1, 3),
        (
            "Glinting Creeper",
            &["Forest", "Forest", "Swamp", "Mountain", "Island"],
            0,
            8,
        ),
    ] {
        let mut game = fixture(lands, &[]);
        let spent = cast(&mut game, One, name, Target::None, x);
        game.resolve_stack().unwrap();
        let counters = game
            .player(One)
            .battlefield
            .last()
            .unwrap()
            .plus_one_counters;
        assert_eq!(counters, expected, "{name}");
        println!("TRACE converge|etb|{name}|{x}|{spent}|{counters}");
    }
}

#[test]
fn glinting_creeper_can_be_blocked_only_by_creatures_with_power_above_two() {
    let mut game = fixture(
        &["Forest", "Forest", "Swamp", "Mountain", "Island", "Fervor"],
        &["Grizzly Bears", "Hill Giant"],
    );
    cast(&mut game, One, "Glinting Creeper", Target::None, 0);
    game.resolve_stack().unwrap();
    game.phase = Phase::Combat;
    let attacker = game.player(One).battlefield.len() - 1;
    assert_eq!(game.combat(&[(attacker, Some(0))]), Err("illegal blocker"));
    game.combat(&[(attacker, Some(1))]).unwrap();
    assert_eq!(game.player(Two).life, 20);
}
