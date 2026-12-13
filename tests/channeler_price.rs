use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Destination, Game, LibraryChoice, Outcome, Phase, Player, Seat,
        Seat::{One, Three, Two},
        Target,
    },
};
use std::sync::OnceLock;

const CHANNELER: &str = "Dragon's Rage Channeler";
const PRICE: &str = "Price of Progress";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.hand = hand.iter().map(|name| card(name)).collect();
    for name in board {
        player.put_in_play(card(name));
        player.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    player
}

fn cast(game: &mut Game, seat: Seat, name: &str, target: Target) {
    let index = game
        .player(seat)
        .hand
        .iter()
        .position(|c| c.name == name)
        .unwrap();
    game.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap();
}

fn channeler_fixture() -> Game<'static> {
    let mut one = player(&[CHANNELER, "Mountain", "Mountain"], &["Lightning Bolt"]);
    one.graveyard
        .extend(["Forest", "Shock", "Grizzly Bears"].map(card));
    one.library.extend(["Island", "Ornithopter"].map(card));
    let two = player(&["Island", "Island", "Island"], &["Counterspell", "Stifle"]);
    let mut game = Game::new([one, two]);
    game.phase = Phase::Main1;
    game
}

fn channeler(game: &Game, seat: Seat) -> (u16, u16, bool, bool) {
    let body = game
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == CHANNELER)
        .unwrap();
    let (power, toughness) = body.power_toughness().unwrap();
    (power, toughness, body.keywords().flying, body.must_attack())
}

#[test]
fn channeler_surveils_after_a_counterspell_and_delirium_can_turn_off_again() {
    let mut game = channeler_fixture();
    assert_eq!(channeler(&game, One), (1, 1, false, false));
    cast(&mut game, One, "Lightning Bolt", Target::Player(Two));
    let spell = game.top_spell_id().unwrap();
    assert_eq!(game.stack_size(), 2);
    cast(&mut game, Two, "Counterspell", Target::Spell(spell));
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![],
        rest: vec![0],
    }])
    .unwrap();
    let (power, toughness, flying, forced) = channeler(&game, One);
    assert_eq!((power, toughness, flying, forced), (3, 3, true, true));
    let life = game.player(Two).life;
    assert_eq!(life, 20);
    println!(
        "TRACE channeler-price|surveil-after-counter|{power}|{toughness}|{flying}|{life}|{}",
        game.player(One).surveil_this_turn
    );

    game.phase = Phase::Combat;
    assert!(game.declare_attackers(&[], |_| true).is_err());
    let index = game
        .player(One)
        .graveyard
        .iter()
        .position(|c| c.name == "Ornithopter")
        .unwrap();
    game.exile_from_graveyard(One, index).unwrap();
    let (power, toughness, flying, forced) = channeler(&game, One);
    assert_eq!((power, toughness, flying, forced), (1, 1, false, false));
    assert!(game.declare_attackers(&[], |_| true).is_ok());
    println!("TRACE channeler-price|delirium-lost|{power}|{toughness}|{flying}");
}

#[test]
fn channeler_retains_a_surveillance_trigger_after_leaving_but_stifle_can_counter_it() {
    for stifle in [false, true] {
        let mut game = channeler_fixture();
        cast(&mut game, One, "Lightning Bolt", Target::Player(Two));
        if stifle {
            let trigger = game.abilities_on_stack().next_back().unwrap().id;
            cast(&mut game, Two, "Stifle", Target::Ability(trigger));
            game.resolve_top().unwrap();
        } else {
            let id = game.player(One).battlefield[0].id;
            game.move_from_battlefield(One, id, Destination::Hand)
                .unwrap();
            game.resolve_top_with_library_choices(&[LibraryChoice {
                keep: vec![0],
                rest: vec![],
            }])
            .unwrap();
        }
        game.resolve_stack().unwrap();
        let life = game.player(Two).life;
        let surveils = game.player(One).surveil_this_turn;
        assert_eq!((life, surveils), (17, u32::from(!stifle)));
        assert_eq!(game.player(One).library.last().unwrap().name, "Ornithopter");
        println!("TRACE channeler-price|surveil-{stifle}|{life}|{surveils}");
    }
}

#[test]
fn channeler_ignores_a_creature_cast_and_gains_delirium_from_a_multitype_card() {
    let mut one = player(
        &[CHANNELER, "Mountain", "Mountain", "Mountain"],
        &["Grizzly Bears"],
    );
    one.put_in_play(card("Forest"));
    one.graveyard.extend(["Ornithopter", "Forest"].map(card));
    one.library.push(card("Shock"));
    let mut game = Game::new([one, Player::default()]);
    game.phase = Phase::Main1;
    assert_eq!(channeler(&game, One), (1, 1, false, false));
    cast(&mut game, One, "Grizzly Bears", Target::None);
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).surveil_this_turn, 0);
    game.mill(One, 1);
    game.check_state_effects();
    assert_eq!(channeler(&game, One), (3, 3, true, true));
}

#[test]
fn price_counts_nonbasic_lands_at_resolution_through_blood_moon() {
    let mut game = Game::new([
        player(&["Blood Moon", "Taiga", "Mountain"], &[PRICE]),
        player(
            &["Wasteland", "Ancient Tomb", "Island", "Snow-Covered Forest"],
            &[],
        ),
    ]);
    game.phase = Phase::Main1;
    cast(&mut game, One, PRICE, Target::None);
    let tomb = game.player(Two).battlefield[1].id;
    game.move_from_battlefield(Two, tomb, Destination::Hand)
        .unwrap();
    game.resolve_stack().unwrap();
    let (own, other) = (game.player(One).life, game.player(Two).life);
    assert_eq!((own, other), (18, 18));
    println!("TRACE channeler-price|blood-moon|{own}|{other}");
}

#[test]
fn price_is_one_damage_event_for_all_players_and_can_draw_the_game() {
    let mut one = player(&["Taiga", "Mountain", "Forest"], &[PRICE]);
    let mut two = player(&["Tropical Island"], &[]);
    one.life = 2;
    two.life = 2;
    let mut game = Game::new([one, two]);
    game.phase = Phase::Main1;
    cast(&mut game, One, PRICE, Target::None);
    game.resolve_stack().unwrap();
    let (own, other) = (game.player(One).life, game.player(Two).life);
    assert_eq!((own, other, game.outcome), (0, 0, Outcome::Draw));
    println!("TRACE channeler-price|simultaneous-draw|{own}|{other}");
}

#[test]
fn three_player_price_counts_each_board_separately_and_respects_prevention() {
    let mut game = Game::before_table_play(
        vec![
            player(&["Taiga", "Mountain", "Forest"], &[PRICE]),
            player(&["Tropical Island", "High Market", "Island"], &[]),
            player(&["Plains", "Plains"], &[]),
        ],
        One,
        &[None; 3],
    )
    .unwrap();
    game.phase = Phase::Main1;
    cast(&mut game, One, PRICE, Target::None);
    game.resolve_stack().unwrap();
    let lives = [One, Two, Three].map(|seat| game.player(seat).life);
    assert_eq!(lives, [18, 16, 20]);

    let mut game = Game::new([
        player(&["Ancient Tomb", "Mountain", "Forest"], &[PRICE]),
        player(
            &["Tropical Island", "High Market", "Wasteland", "Plains"],
            &["Mending Hands"],
        ),
    ]);
    game.phase = Phase::Main1;
    cast(&mut game, One, PRICE, Target::None);
    cast(&mut game, Two, "Mending Hands", Target::Player(Two));
    game.resolve_stack().unwrap();
    let (own, other) = (game.player(One).life, game.player(Two).life);
    assert_eq!((own, other), (18, 18));
    println!("TRACE channeler-price|prevention|{own}|{other}");
}

#[test]
fn one_repeat_rule_handles_basic_lands_flying_and_entry_damage() {
    for (name, board, theirs, expected) in [
        (
            "Acidic Soil",
            &["Mountain", "Mountain", "Taiga"][..],
            &["Island", "High Market"][..],
            (17, 18),
        ),
        (
            "Wing Storm",
            &["Forest", "Forest", "Forest", "Air Elemental"][..],
            &["Air Elemental", "Air Elemental"][..],
            (18, 16),
        ),
        (
            "Sunspine Lynx",
            &["Mountain", "Mountain", "Mountain", "Taiga"][..],
            &["Island", "High Market", "Tropical Island"][..],
            (19, 18),
        ),
        (
            "Typhoon",
            &["Forest", "Island", "Island"][..],
            &["Island", "High Market", "Tropical Island"][..],
            (20, 18),
        ),
    ] {
        let mut game = Game::new([player(board, &[name]), player(theirs, &[])]);
        game.phase = Phase::Main1;
        cast(&mut game, One, name, Target::None);
        game.resolve_stack().unwrap();
        let (own, other) = (game.player(One).life, game.player(Two).life);
        assert_eq!((own, other), expected);
        println!("TRACE channeler-price|{name}|{own}|{other}");
    }
}

#[test]
fn sunspine_lynx_keeps_its_trigger_after_leaving_and_damage_can_be_prevented() {
    for leaves in [false, true] {
        let mut game = Game::new([
            player(
                &["Mountain", "Mountain", "Mountain", "Taiga"],
                &["Sunspine Lynx"],
            ),
            player(
                &["Plains", "High Market", "Tropical Island"],
                &["Mending Hands"],
            ),
        ]);
        game.phase = Phase::Main1;
        cast(&mut game, One, "Sunspine Lynx", Target::None);
        game.resolve_top().unwrap();
        assert_eq!(game.stack_size(), 1);
        if leaves {
            let id = game
                .player(One)
                .battlefield
                .iter()
                .find(|body| body.card.name == "Sunspine Lynx")
                .unwrap()
                .id;
            game.move_from_battlefield(One, id, Destination::Hand)
                .unwrap();
        }
        cast(&mut game, Two, "Mending Hands", Target::Player(Two));
        game.resolve_stack().unwrap();
        let (own, other) = (game.player(One).life, game.player(Two).life);
        assert_eq!((own, other), (19, if leaves { 20 } else { 18 }));
        let marker = if leaves { "DIVERGENCE" } else { "TRACE" };
        println!("{marker} channeler-price|lynx-leaves-{leaves}|{own}|{other}");
    }
}

#[test]
fn price_ai_waits_for_turn_ten_and_compares_its_damage_to_the_opponents() {
    for (turn, additional, expects) in [
        (9, "High Market", false),
        (10, "Island", false),
        (10, "High Market", true),
    ] {
        let mut one = player(&["Taiga", "Mountain", "Forest", "Wasteland"], &[PRICE]);
        one.life = 15;
        let mut game = Game::new([
            one,
            player(&["Ancient Tomb", "Tropical Island", additional], &[]),
        ]);
        game.phase = Phase::Main1;
        game.turn = turn;
        let decision = choose_priority_play(&mut game, One, AiPolicy::default());
        assert_eq!(
            decision.is_some(),
            expects,
            "{turn}, {additional}: {decision:?}"
        );
        println!(
            "TRACE channeler-price|ai-{turn}-{additional}|{}",
            decision.is_some()
        );
    }
}
