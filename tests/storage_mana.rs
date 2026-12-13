use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player,
        Seat::One,
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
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

fn position(battlefield: &[&str]) -> Game<'static> {
    let mut players = [Player::default(), Player::default()];
    for player in &mut players {
        player.library = vec![card("Island"); 10];
    }
    for name in battlefield {
        players[0].put_in_play(card(name));
    }
    let mut game = Game::new(players);
    game.phase = Phase::Main1;
    game
}

fn play_land(game: &mut Game<'static>, name: &str) -> u64 {
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    game.play_land(index).unwrap();
    game.player(One).battlefield.last().unwrap().id
}

fn body<'a>(game: &'a Game<'static>, id: u64) -> &'a forge_native::game::InPlay<'static> {
    game.player(One)
        .battlefield
        .iter()
        .find(|b| b.id == id)
        .unwrap()
}

fn advance_to(game: &mut Game<'_>, turn: u32, phase: Phase) {
    while (game.turn, game.phase) != (turn, phase) {
        assert!(game.turn <= turn);
        game.resolve_stack().unwrap();
        game.advance().unwrap();
    }
    assert_eq!(game.active, One);
}

fn next_own_main(game: &mut Game<'_>) {
    advance_to(game, game.turn + 2, Phase::Main1);
}

fn deposit(game: &mut Game<'_>, id: u64) {
    game.activate_board_ability(Play {
        source: PermanentRef {
            controller: One,
            id,
        },
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.resolve_stack().unwrap();
}

fn format_units(units: impl Iterator<Item = u16> + Clone) -> String {
    [1, 2, 4, 8, 16, 32]
        .map(|mask| {
            units
                .clone()
                .filter(|&unit| unit & 63 == mask)
                .count()
                .to_string()
        })
        .join("/")
}

fn trace(game: &Game<'static>, id: u64, step: &str) {
    let host = body(game, id);
    let player = game.player(One);
    println!(
        "TRACE storage-mana|{}|{step}|{}|{}|{}|{}|{}",
        host.card.name,
        host.tapped,
        host.storage_counters,
        format_units(player.mana_pool.iter().copied()),
        format_units(player.restricted_mana_pool.iter().map(|unit| unit.mana)),
        game.stack_size()
    );
}

#[test]
fn all_storage_land_scripts_enter_store_and_spend_counters() {
    for row in include_str!("../fixtures/storage-lands.tsv").lines() {
        let [mode, name, output] = row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let mut game = position(&["Island", "Island"]);
        let id = play_land(&mut game, name);
        trace(&game, id, "entry");
        assert_eq!(body(&game, id).storage_counters, 0);
        assert_eq!(body(&game, id).tapped, matches!(mode, "upkeep" | "tap"));
        let mut colors: Vec<_> = output
            .bytes()
            .map(|symbol| match symbol {
                b'W' => Color::White,
                b'U' => Color::Blue,
                b'B' => Color::Black,
                b'R' => Color::Red,
                b'G' => Color::Green,
                b'C' => Color::Colorless,
                _ => panic!("unexpected mana color"),
            })
            .collect();
        if colors.len() == 1 {
            colors.push(colors[0]);
        }
        assert!(game.activate_mana_filter(One, id, 0, &colors).is_err());
        if mode == "upkeep" {
            let source = PermanentRef {
                controller: One,
                id,
            };
            for _ in 0..2 {
                game.choose_storage_untap(source, false).unwrap();
                let turn = game.turn + 2;
                advance_to(&mut game, turn, Phase::Upkeep);
                assert_eq!(game.stack_size(), 1);
                game.resolve_stack().unwrap();
                advance_to(&mut game, turn, Phase::Main1);
            }
            trace(&game, id, "stored");
            game.choose_storage_untap(source, true).unwrap();
            next_own_main(&mut game);
        } else {
            for _ in 0..2 {
                next_own_main(&mut game);
                deposit(&mut game, id);
            }
            trace(&game, id, "stored");
            if mode != "mixed" {
                next_own_main(&mut game);
            }
        }
        assert_eq!(body(&game, id).storage_counters, 2);
        game.activate_mana_filter(One, id, 0, &colors).unwrap();
        trace(&game, id, "withdrawn");
        assert_eq!(body(&game, id).storage_counters, 0);
        assert_eq!(game.stack_size(), 0);
        let player = game.player(One);
        let mut actual = player.mana_pool.clone();
        actual.extend(player.restricted_mana_pool.iter().map(|unit| unit.mana));
        actual.sort_unstable();
        let mut expected = colors
            .iter()
            .map(|&color| 1u16 << color as u8)
            .collect::<Vec<_>>();
        expected.sort_unstable();
        assert_eq!(actual, expected);
        assert_eq!(
            player.restricted_mana_pool.len(),
            if mode == "restricted" { 2 } else { 0 }
        );
    }
}

#[test]
fn a_dual_storage_land_can_tap_for_its_own_fee_in_automatic_payment() {
    let mut game = position(&["Island"]);
    let island = game.player(One).battlefield[0].id;
    let id = play_land(&mut game, "Saltcrusted Steppe");
    for _ in 0..3 {
        deposit(&mut game, id);
        next_own_main(&mut game);
    }
    game.move_from_battlefield(One, island, Destination::Hand)
        .unwrap();
    assert!(
        game.activate_mana_filter(One, id, 0, &[Color::Blue])
            .is_err()
    );
    assert!(!body(&game, id).tapped);
    assert_eq!(body(&game, id).storage_counters, 3);
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Watchwolf"));
    game.cast_main(index, Target::None).unwrap();
    assert_eq!(body(&game, id).storage_counters, 1);
    assert!(body(&game, id).tapped);
    assert_eq!(game.stack_size(), 1);
    assert!(game.player(One).mana_pool.is_empty());
}

#[test]
fn crucible_funds_only_dragon_spells_and_uses_only_the_counters_needed() {
    let mut game = position(&["Island"]);
    let id = play_land(&mut game, "Crucible of the Spirit Dragon");
    for _ in 0..3 {
        deposit(&mut game, id);
        next_own_main(&mut game);
    }
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Goblin Piker"));
    assert!(game.pay_spell_cost(One, index).is_err());
    assert_eq!(body(&game, id).storage_counters, 3);
    assert!(!body(&game, id).tapped);

    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Dragon Hatchling"));
    game.cast_main(index, Target::None).unwrap();
    assert_eq!(body(&game, id).storage_counters, 2);
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    let dragon = game.player(One).battlefield.last().unwrap().id;
    next_own_main(&mut game);
    game.activate_mana_filter(One, id, 0, &[Color::Red])
        .unwrap();
    game.activate_self_pump(One, dragon).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(body(&game, dragon).power_toughness(), Some((1, 1)));
    assert!(game.player(One).restricted_mana_pool.is_empty());
}

#[test]
fn the_storage_upkeep_cannot_add_a_counter_after_the_land_leaves() {
    let mut game = position(&[]);
    let id = play_land(&mut game, "Hollow Trees");
    let turn = game.turn + 2;
    advance_to(&mut game, turn, Phase::Upkeep);
    assert_eq!(game.stack_size(), 1);
    game.move_from_battlefield(One, id, Destination::Hand)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.stack_size(), 0);
    assert!(
        game.player(One)
            .hand
            .iter()
            .any(|c| c.name == "Hollow Trees")
    );
}

#[test]
fn large_storage_batches_find_the_needed_color_without_enumerating_every_distribution() {
    let mut game = position(&[]);
    let land = parse_card(
        "Name:Storage Test\nManaCost:no cost\nTypes:Land\nK:etbCounter:STORAGE:32\nA:AB$ Mana | Cost$ T SubCounter<X/STORAGE> | Produced$ Combo Any | Amount$ X\nSVar:X:Count$xPaid\n",
    ).unwrap();
    game.add_card_to_zone(One, PlayerZone::Hand, land);
    game.play_land(0).unwrap();
    let land = game.player(One).battlefield[0].id;
    let mut spell = card("Grizzly Bears");
    spell.cost = "G ".repeat(24).trim().parse().unwrap();
    game.add_card_to_zone(One, PlayerZone::Hand, spell);
    game.pay_spell_cost(One, 0).unwrap();
    assert_eq!(body(&game, land).storage_counters, 8);
    assert!(body(&game, land).tapped);
}
