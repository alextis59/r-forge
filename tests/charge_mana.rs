use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CounterRecipient, Game, Phase, Player,
        Seat::{One, Two},
        StatCounter, Target,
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
    .unwrap()
}

fn setup(battlefield: &[&str]) -> Game<'static> {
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

fn cast(game: &mut Game<'static>, name: &str) -> u64 {
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    game.cast_main(index, Target::None).unwrap();
    game.resolve_stack().unwrap();
    game.player(One).battlefield.last().unwrap().id
}

fn body<'a>(game: &'a Game<'static>, id: u64) -> &'a forge_native::game::InPlay<'static> {
    game.player(One)
        .battlefield
        .iter()
        .find(|b| b.id == id)
        .unwrap()
}

fn next_own_main(game: &mut Game<'_>) {
    let turn = game.turn + 2;
    while (game.turn, game.phase) != (turn, Phase::Main1) {
        assert!(game.turn <= turn);
        game.advance().unwrap();
    }
    assert_eq!(game.active, One);
}

fn trace(game: &Game<'static>, id: u64, step: &str) {
    let source = body(game, id);
    let units = [1, 2, 4, 8, 16, 32].map(|mask| {
        game.player(One)
            .mana_pool
            .iter()
            .filter(|&&mana| mana & 63 == mask)
            .count()
    });
    println!(
        "TRACE charge-mana|{}|{step}|{}|{}|{}/{}/{}/{}/{}/{}|{}|{}",
        source.card.name,
        source.tapped,
        source.charge_counters,
        units[0],
        units[1],
        units[2],
        units[3],
        units[4],
        units[5],
        game.stack_size(),
        source.plus_one_counters
    );
}

fn charge(game: &mut Game<'_>, id: u64) {
    game.activate_board_ability(Play {
        source: PermanentRef {
            controller: One,
            id,
        },
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
}

#[test]
fn vivids_keep_printed_mana_and_spend_one_charge_for_another_color() {
    for (name, printed) in [
        ("Vivid Meadow", Color::White),
        ("Vivid Creek", Color::Blue),
        ("Vivid Marsh", Color::Black),
        ("Vivid Crag", Color::Red),
        ("Vivid Grove", Color::Green),
    ] {
        let off_color = if printed == Color::Blue {
            Color::Red
        } else {
            Color::Blue
        };
        let mut game = setup(&[]);
        let id = play_land(&mut game, name);
        trace(&game, id, "entry");
        assert!(body(&game, id).tapped);
        assert_eq!(body(&game, id).charge_counters, 2);
        assert!(game.activate_mana(One, id, off_color, None).is_err());
        next_own_main(&mut game);
        let mut printed_only = game.clone();
        printed_only.activate_mana(One, id, printed, None).unwrap();
        trace(&printed_only, id, "printed mana");
        assert_eq!(body(&printed_only, id).charge_counters, 2);

        for remaining in [1, 0] {
            game.activate_mana(One, id, off_color, None).unwrap();
            trace(&game, id, &format!("charge leaves {remaining}"));
            assert_eq!(body(&game, id).charge_counters, remaining);
            assert_eq!(game.stack_size(), 0);
            next_own_main(&mut game);
        }
        assert!(game.activate_mana(One, id, off_color, None).is_err());
        game.activate_mana(One, id, printed, None).unwrap();
        trace(&game, id, "depleted printed mana");
    }
}

#[test]
fn charge_entry_and_recharge_use_normal_land_and_spell_actions() {
    let mut game = setup(&[]);
    let bridge = play_land(&mut game, "Tendo Ice Bridge");
    trace(&game, bridge, "entry");
    assert_eq!(body(&game, bridge).charge_counters, 1);
    assert!(!body(&game, bridge).tapped);
    game.activate_mana(One, bridge, Color::Blue, None).unwrap();
    trace(&game, bridge, "charge payment");

    let mut game = setup(&[]);
    let core = play_land(&mut game, "Mirrodin's Core");
    assert!(game.activate_mana(One, core, Color::Blue, None).is_err());
    charge(&mut game, core);
    trace(&game, core, "charging on stack");
    assert_eq!(body(&game, core).charge_counters, 0);
    game.resolve_stack().unwrap();
    trace(&game, core, "charged");
    assert_eq!(body(&game, core).charge_counters, 1);
    next_own_main(&mut game);
    game.activate_mana(One, core, Color::Blue, None).unwrap();
    trace(&game, core, "charge payment");

    let mut game = setup(&["Island", "Island"]);
    let sphere = cast(&mut game, "Sphere of the Suns");
    trace(&game, sphere, "entry");
    assert_eq!(body(&game, sphere).charge_counters, 3);
    assert!(body(&game, sphere).tapped);
    next_own_main(&mut game);
    game.activate_mana(One, sphere, Color::Blue, None).unwrap();
    trace(&game, sphere, "charge payment");

    let mut game = setup(&["Gemstone Array", "Island", "Island"]);
    let array = game.player(One).battlefield[0].id;
    charge(&mut game, array);
    trace(&game, array, "charging on stack");
    game.resolve_stack().unwrap();
    trace(&game, array, "charged");
    game.activate_mana(One, array, Color::Blue, None).unwrap();
    trace(&game, array, "charge payment");
    assert!(!body(&game, array).tapped);
    assert_eq!(body(&game, array).charge_counters, 0);
}

#[test]
fn sunburst_charge_can_pay_twice_from_the_same_source() {
    let mut game = setup(&["Island", "Plains"]);
    let prism = cast(&mut game, "Pentad Prism");
    trace(&game, prism, "two colors spent");
    assert_eq!(body(&game, prism).charge_counters, 2);

    let mut manual = game.clone();
    manual
        .activate_mana(One, prism, Color::White, None)
        .unwrap();
    manual
        .activate_mana(One, prism, Color::Green, None)
        .unwrap();
    trace(&manual, prism, "two charge activations");
    assert!(!body(&manual, prism).tapped);
    assert!(
        manual
            .activate_mana(One, prism, Color::Green, None)
            .is_err()
    );

    let mut impossible = card("Watchwolf");
    impossible.cost = "1 G W".parse().unwrap();
    game.add_card_to_zone(One, PlayerZone::Hand, impossible);
    assert!(game.pay_spell_cost(One, 0).is_err());
    assert_eq!(body(&game, prism).charge_counters, 2);
    assert!(game.player(One).mana_pool.is_empty());
    cast(&mut game, "Watchwolf");
    assert_eq!(body(&game, prism).charge_counters, 0);
    assert!(!body(&game, prism).tapped);
}

#[test]
fn sunburst_creatures_count_each_spent_color_once() {
    for (name, lands, expected) in [
        ("Suntouched Myr", &["Plains", "Plains", "Island"][..], 2),
        (
            "Skyreach Manta",
            &["Plains", "Island", "Swamp", "Mountain", "Forest"][..],
            5,
        ),
    ] {
        let mut game = setup(lands);
        let creature = cast(&mut game, name);
        trace(&game, creature, "creature sunburst");
        assert_eq!(body(&game, creature).plus_one_counters, expected);
        assert_eq!(body(&game, creature).charge_counters, 0);
    }
}

#[test]
fn vivids_use_counter_replacements_and_lose_entry_rules_under_blood_moon() {
    let mut game = setup(&["Doubling Season"]);
    let vivid = play_land(&mut game, "Vivid Grove");
    trace(&game, vivid, "doubled entry");
    assert_eq!(body(&game, vivid).charge_counters, 4);

    let mut game = setup(&["Blood Moon"]);
    let vivid = play_land(&mut game, "Vivid Grove");
    trace(&game, vivid, "blood moon entry");
    assert_eq!(body(&game, vivid).charge_counters, 0);
    assert!(!body(&game, vivid).tapped);
    assert!(game.activate_mana(One, vivid, Color::Green, None).is_err());
    game.activate_mana(One, vivid, Color::Red, None).unwrap();
    trace(&game, vivid, "blood moon mana");
    assert_eq!(game.player(Two).life, 20);
}

fn trace_counter_land(game: &Game<'_>, name: &str, kind: StatCounter, step: &str) {
    let player = game.player(One);
    let source = player.battlefield.iter().find(|b| b.card.name == name);
    let (zone, tapped, counters) = if let Some(source) = source {
        ("battlefield", source.tapped, source.counter_count(kind))
    } else {
        assert!(player.graveyard.iter().any(|card| card.name == name));
        ("graveyard", false, 0)
    };
    let pool = [1, 2, 4, 8, 16, 32].map(|mask| {
        player
            .mana_pool
            .iter()
            .filter(|&&mana| mana & 63 == mask)
            .count()
    });
    println!(
        "TRACE charge-mana|{name}|{step}|{zone}|{tapped}|{counters}|{}/{}/{}/{}/{}/{}|{}",
        pool[0],
        pool[1],
        pool[2],
        pool[3],
        pool[4],
        pool[5],
        game.stack_size()
    );
}

#[test]
fn depletion_lands_produce_two_mana_on_both_activations_and_sacrifice_on_the_second() {
    for (name, color) in [
        ("Remote Farm", Color::White),
        ("Saprazzan Skerry", Color::Blue),
        ("Peat Bog", Color::Black),
        ("Sandstone Needle", Color::Red),
        ("Hickory Woodlot", Color::Green),
    ] {
        let mut game = setup(&[]);
        let id = play_land(&mut game, name);
        trace_counter_land(&game, name, StatCounter::Depletion, "entry");
        assert!(body(&game, id).tapped);
        assert_eq!(body(&game, id).depletion_counters, 2);
        assert!(game.activate_mana(One, id, color, None).is_err());
        next_own_main(&mut game);
        game.activate_mana(One, id, color, None).unwrap();
        trace_counter_land(&game, name, StatCounter::Depletion, "first activation");
        assert_eq!(body(&game, id).depletion_counters, 1);
        next_own_main(&mut game);
        game.activate_mana(One, id, color, None).unwrap();
        trace_counter_land(&game, name, StatCounter::Depletion, "last activation");
        assert!(game.player(One).battlefield.is_empty());
        assert_eq!(game.player(One).mana_pool, vec![1 << color as u8; 2]);
        assert_eq!(game.stack_size(), 0);
    }
}

#[test]
fn gemstone_mine_pays_different_colors_then_uses_its_last_counter_during_a_cast() {
    let name = "Gemstone Mine";
    let mut game = setup(&[]);
    let id = play_land(&mut game, name);
    trace_counter_land(&game, name, StatCounter::Mining, "entry");
    assert!(!body(&game, id).tapped);
    assert_eq!(body(&game, id).mining_counters, 3);
    for (color, step) in [
        (Color::White, "first activation"),
        (Color::Blue, "second activation"),
    ] {
        game.activate_mana(One, id, color, None).unwrap();
        trace_counter_land(&game, name, StatCounter::Mining, step);
        next_own_main(&mut game);
    }
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Watchwolf"));
    assert!(game.pay_spell_cost(One, index).is_err());
    assert_eq!(body(&game, id).mining_counters, 1);
    assert!(!body(&game, id).tapped);

    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Lightning Bolt"));
    let mut history = game.checkpoint_history();
    let before_payment = history
        .capture(&game)
        .expect("record the final mining counter");
    game.cast_main(index, Target::Player(Two)).unwrap();
    trace_counter_land(
        &game,
        name,
        StatCounter::Mining,
        "last counter pays for Lightning Bolt",
    );
    assert!(game.player(One).battlefield.is_empty());
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 17);
    assert!(history.restore(&mut game, &before_payment));
    assert_eq!(body(&game, id).mining_counters, 1);
    assert!(game.player(One).graveyard.is_empty());
    assert_eq!(game.player(One).hand[index].name, "Lightning Bolt");
}

#[test]
fn proliferate_adds_each_mana_counter_to_the_right_land() {
    let mut game = setup(&["Karn's Bastion", "Island", "Island", "Island", "Island"]);
    let bastion = game.player(One).battlefield[0].id;
    let mine = play_land(&mut game, "Gemstone Mine");
    next_own_main(&mut game);
    let skerry = play_land(&mut game, "Saprazzan Skerry");
    game.activate_proliferate(One, bastion).unwrap();
    game.resolve_proliferate_selection(&[mine, skerry].map(|id| CounterRecipient::Permanent {
        controller: One,
        id,
    }))
    .unwrap();
    trace_counter_land(&game, "Gemstone Mine", StatCounter::Mining, "proliferated");
    trace_counter_land(
        &game,
        "Saprazzan Skerry",
        StatCounter::Depletion,
        "proliferated",
    );
    assert_eq!(body(&game, mine).mining_counters, 4);
    assert_eq!(body(&game, mine).depletion_counters, 0);
    assert_eq!(body(&game, skerry).depletion_counters, 3);
    assert_eq!(body(&game, skerry).mining_counters, 0);
}

#[test]
fn lands_without_mining_or_depletion_counters_cannot_activate_or_sacrifice() {
    for (name, kind) in [
        ("Gemstone Mine", StatCounter::Mining),
        ("Saprazzan Skerry", StatCounter::Depletion),
    ] {
        let mut game = setup(&["Solemnity"]);
        let id = play_land(&mut game, name);
        next_own_main(&mut game);
        assert_eq!(body(&game, id).counter_count(kind), 0);
        assert!(game.activate_mana(One, id, Color::Blue, None).is_err());
        assert!(!body(&game, id).tapped);
        assert!(game.player(One).graveyard.is_empty());
        assert!(game.player(One).mana_pool.is_empty());
    }
}

#[test]
fn last_depletion_activation_can_fund_a_filter_and_leave_mana_in_the_pool() {
    let mut game = setup(&["Azorius Signet"]);
    let signet = game.player(One).battlefield[0].id;
    let land = play_land(&mut game, "Saprazzan Skerry");
    next_own_main(&mut game);
    game.activate_mana(One, land, Color::Blue, None).unwrap();
    next_own_main(&mut game);

    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Dovin's Veto"));
    game.pay_spell_cost(One, index).unwrap();
    assert!(body(&game, signet).tapped);
    assert_eq!(game.player(One).battlefield.len(), 1);
    assert_eq!(game.player(One).graveyard[0].name, "Saprazzan Skerry");
    assert_eq!(game.player(One).mana_pool, vec![1 << Color::Blue as u8]);
}
