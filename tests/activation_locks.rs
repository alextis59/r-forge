use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, EquipPayment, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
        loyalty,
    },
    mana::Color,
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(names: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = vec![card("Forest"); 4];
    for &name in names {
        player.put_in_play(card(name));
    }
    player
}

fn fixture(own: &[&str], other: &[&str]) -> Game<'static> {
    let mut game = Game::new([player(own), player(other)]);
    game.phase = Phase::Main1;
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

fn enter(game: &mut Game<'static>, seat: Seat, name: &str) {
    let index = game.player(seat).hand.len();
    game.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    game.put_from_hand_onto_battlefield(seat, index).unwrap();
}

fn availability(game: &Game, case: &str) -> [bool; 7] {
    let mana = |seat, name, color| {
        let host = permanent(game, seat, name);
        game.clone()
            .activate_mana(seat, host.id, color, None)
            .is_ok()
    };
    let gear = permanent(game, One, "Vulshok Morningstar");
    let target = permanent(game, One, "Grizzly Bears");
    let star = permanent(game, One, "Chromatic Star");
    let karn = permanent(game, One, "Karn, Scion of Urza");
    let chosen = [
        mana(One, "Sol Ring", Color::Colorless),
        mana(One, "Darksteel Citadel", Color::Colorless),
        mana(One, "Llanowar Elves", Color::Green),
        game.clone()
            .equip_with_payment(One, gear.id, target.id, EquipPayment::Printed)
            .is_ok(),
        game.clone()
            .activate_mana_filter(One, star.id, 0, &[Color::Blue])
            .is_ok(),
        game.can_activate_loyalty(
            One,
            loyalty::Play {
                source: karn.id,
                ability: 2,
                x: 0,
                targets: loyalty::Targets::None,
            },
        ),
        mana(Two, "Llanowar Elves", Color::Green),
    ];
    let flags = chosen.map(|value| value.to_string()).join(",");
    println!("TRACE activation-lock|{case}|{flags}");
    chosen
}

#[test]
fn restrictions_check_the_source_type_controller_and_ability_kind() {
    for (name, expected) in [
        ("Null Rod", [false, false, true, false, false, true, true]),
        (
            "Collector Ouphe",
            [false, false, true, false, false, true, true],
        ),
        (
            "Stony Silence",
            [false, false, true, false, false, true, true],
        ),
        ("Cursed Totem", [true, true, false, true, true, true, false]),
        (
            "Damping Matrix",
            [true, true, true, false, true, true, true],
        ),
        (
            "Linvala, Keeper of Silence",
            [true, true, false, true, true, true, true],
        ),
        (
            "Clarion Conqueror",
            [false, false, false, false, false, false, false],
        ),
        (
            "The Immortal Sun",
            [true, true, true, true, true, false, true],
        ),
    ] {
        let mut game = fixture(
            &[
                "Forest",
                "Forest",
                "Sol Ring",
                "Darksteel Citadel",
                "Llanowar Elves",
                "Vulshok Morningstar",
                "Grizzly Bears",
                "Chromatic Star",
                "Karn, Scion of Urza",
            ],
            &[name, "Llanowar Elves"],
        );
        assert_eq!(availability(&game, name), expected, "{name}");
        let source = permanent(&game, Two, name);
        game.move_from_battlefield(Two, source.id, Destination::Hand)
            .unwrap();
        assert_eq!(availability(&game, &format!("{name}-removed")), [true; 7]);
    }
}

#[test]
fn attachment_and_turn_based_restrictions_follow_the_game_state() {
    let mut game = fixture(&["Plains", "Llanowar Elves"], &["Llanowar Elves"]);
    let own = permanent(&game, One, "Llanowar Elves");
    let enchanted = permanent(&game, Two, "Llanowar Elves");
    game.add_card_to_zone(One, PlayerZone::Hand, card("Demotion"));
    game.cast_main(0, enchanted.target()).unwrap();
    game.resolve_top().unwrap();
    let can_tap = |game: &Game, source: PermanentRef, color| {
        game.clone()
            .activate_mana(source.controller, source.id, color, None)
            .is_ok()
    };
    let allowed = can_tap(&game, own, Color::Green);
    let blocked = can_tap(&game, enchanted, Color::Green);
    println!("TRACE activation-lock|aura|{allowed},{blocked}");
    assert!(allowed);
    assert!(!blocked);
    let aura = permanent(&game, One, "Demotion");
    game.move_from_battlefield(One, aura.id, Destination::Hand)
        .unwrap();
    let restored = can_tap(&game, enchanted, Color::Green);
    println!("TRACE activation-lock|aura-removed|{restored}");
    assert!(restored);

    let mut game = fixture(&["Grand Abolisher"], &["Sol Ring"]);
    let ring = permanent(&game, Two, "Sol Ring");
    let on_abolisher_turn = can_tap(&game, ring, Color::Colorless);
    println!("TRACE activation-lock|abolisher-turn|{on_abolisher_turn}");
    assert!(!on_abolisher_turn);
    for _ in 0..24 {
        if game.active == Two {
            break;
        }
        game.advance().unwrap();
    }
    assert_eq!(game.active, Two);
    let on_opponent_turn = can_tap(&game, ring, Color::Colorless);
    println!("TRACE activation-lock|abolisher-opponent-turn|{on_opponent_turn}");
    assert!(on_opponent_turn);
}

fn spell_checkpoint(game: &Game, case: &str, phase: &str, spell: &str) {
    let p = game.player(One);
    let board = p
        .battlefield
        .iter()
        .filter(|body| body.card.name == spell)
        .count();
    let graveyard = p.graveyard.iter().filter(|card| card.name == spell).count();
    let tapped = p.battlefield.iter().filter(|body| body.tapped).count();
    println!(
        "TRACE activation-lock|{case}|{phase}|{}|{}|{board}|{graveyard}|{tapped}",
        game.stack_size(),
        p.life,
    );
}

#[test]
fn counters_distinguish_zero_mana_from_colorless_payment() {
    for (case, wall, mana, spell, countered) in [
        ("bauble-zero", "Vexing Bauble", "", "Ornithopter", true),
        (
            "bauble-colorless",
            "Vexing Bauble",
            "Wastes",
            "Sol Ring",
            false,
        ),
        (
            "bauble-colored",
            "Vexing Bauble",
            "Forest",
            "Sol Ring",
            false,
        ),
        (
            "bauble-phyrexian",
            "Vexing Bauble",
            "Grizzly Bears",
            "Mutagenic Growth",
            true,
        ),
        (
            "bauble-convoke",
            "Vexing Bauble",
            "Grizzly Bears",
            "Gather Courage",
            true,
        ),
        ("bauble-removed", "Vexing Bauble", "", "Ornithopter", true),
        (
            "mirror-colorless",
            "Void Mirror",
            "Wastes",
            "Sol Ring",
            true,
        ),
        ("mirror-colored", "Void Mirror", "Forest", "Sol Ring", false),
    ] {
        let sources: Vec<_> = (!mana.is_empty()).then_some(mana).into_iter().collect();
        let sources_on_two = if case == "bauble-convoke" {
            vec!["Cursed Totem", wall]
        } else {
            vec![wall]
        };
        let mut game = fixture(&sources, &sources_on_two);
        game.add_card_to_zone(One, PlayerZone::Hand, card(spell));
        let target = match spell {
            "Gather Courage" | "Mutagenic Growth" => permanent(&game, One, mana).target(),
            _ => Target::None,
        };
        game.cast_main(0, target)
            .unwrap_or_else(|error| panic!("{case}: {error}"));
        assert_eq!(game.stack_size(), 1 + usize::from(countered), "{case}");
        spell_checkpoint(&game, case, "announced", spell);
        if case == "bauble-removed" {
            let source = permanent(&game, Two, wall);
            game.move_from_battlefield(Two, source.id, Destination::Hand)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        spell_checkpoint(&game, case, "resolved", spell);
        if matches!(spell, "Sol Ring" | "Ornithopter") {
            assert_eq!(
                game.player(One)
                    .battlefield
                    .iter()
                    .any(|b| b.card.name == spell),
                !countered
            );
        }
    }
}

#[test]
fn a_creature_with_a_blocked_mana_ability_can_still_convoke() {
    let mut game = fixture(&["Llanowar Elves"], &["Cursed Totem", "Vexing Bauble"]);
    let elves = permanent(&game, One, "Llanowar Elves");
    game.add_card_to_zone(One, PlayerZone::Hand, card("Gather Courage"));
    game.cast_main(0, elves.target()).unwrap();
    assert!(game.player(One).battlefield[0].tapped);
    assert_eq!(game.stack_size(), 2);
}

#[test]
fn null_rod_preserves_floating_mana_and_mana_abilities_outside_the_battlefield() {
    let mut game = fixture(&["Sol Ring"], &[]);
    let ring = permanent(&game, One, "Sol Ring");
    game.activate_mana(One, ring.id, Color::Colorless, None)
        .unwrap();
    enter(&mut game, Two, "Null Rod");
    game.add_card_to_zone(One, PlayerZone::Hand, card("Sol Ring"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 1);
    enter(&mut game, Two, "Clarion Conqueror");
    game.add_card_to_zone(One, PlayerZone::Hand, card("Simian Spirit Guide"));
    game.activate_hand_exile_mana(One, 0).unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 2);
}
