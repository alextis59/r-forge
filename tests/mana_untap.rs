use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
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

fn color(symbol: &str) -> Color {
    match symbol {
        "C" => Color::Colorless,
        "W" => Color::White,
        "U" => Color::Blue,
        "B" => Color::Black,
        "R" => Color::Red,
        "G" => Color::Green,
        _ => panic!("unexpected mana symbol {symbol}"),
    }
}

fn fixture(name: &str) -> Game<'static> {
    let mut actor = Player::default();
    actor.put_in_play(card(name));
    actor.library.push(card("Forest"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    game
}

fn permanent(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let body = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: seat,
        id: body.id,
    }
}

fn tapped(g: &Game, seat: Seat, name: &str) -> bool {
    g.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .tapped
}

fn has_haste(game: &Game, name: &str) -> bool {
    game.player(One)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap()
        .has_haste()
}

fn next_upkeep(game: &mut Game, seat: Seat) {
    game.resolve_stack().unwrap();
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, seat);
    assert_eq!(game.phase, Phase::Upkeep);
}

fn next_own_upkeep(game: &mut Game) {
    next_upkeep(game, Two);
    next_upkeep(game, One);
}

#[test]
fn arena_mana_grants_temporary_haste_and_exerts_the_land() {
    let name = "Arena of Glory";
    let mut without_mountain = fixture("Forest");
    without_mountain.add_card_to_zone(One, PlayerZone::Hand, card(name));
    without_mountain.play_land(0).unwrap();
    assert!(tapped(&without_mountain, One, name));

    let mut game = fixture("Mountain");
    game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    game.play_land(0).unwrap();
    let arena = permanent(&game, One, name);
    assert!(!tapped(&game, One, name));
    assert!(
        game.activate_mana_filter(One, arena.id, 0, &[Color::Red])
            .is_err()
    );
    assert!(!tapped(&game, One, "Mountain"));
    assert!(!tapped(&game, One, name));

    let mut cancelled = game.clone();
    cancelled.add_card_to_zone(One, PlayerZone::Hand, card("Goblin Piker"));
    let mut payment = cancelled.begin_spell_payment(One, 0).unwrap();
    let mana = payment
        .activate_filter(One, arena.id, 0, &[Color::Red, Color::Red])
        .unwrap();
    payment.pay(&mana).unwrap();
    payment.cancel();
    assert_eq!(cancelled.player(One).mana_pool.len(), 2);
    assert!(tapped(&cancelled, One, "Mountain"));
    next_own_upkeep(&mut cancelled);
    assert!(tapped(&cancelled, One, name));

    let mut ordinary = game.clone();
    ordinary
        .activate_mana(One, arena.id, Color::Red, None)
        .unwrap();
    ordinary.add_card_to_zone(One, PlayerZone::Hand, card("Goblin Piker"));
    ordinary.cast_main(0, Target::None).unwrap();
    ordinary.resolve_stack().unwrap();
    assert!(!has_haste(&ordinary, "Goblin Piker"));
    next_own_upkeep(&mut ordinary);
    assert!(!tapped(&ordinary, One, name));

    game.activate_mana_filter(One, arena.id, 0, &[Color::Red, Color::Red])
        .unwrap();
    assert_eq!(game.stack_size(), 0);
    let units = game.player(One).mana_pool.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Goblin Piker"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let temporary_haste = has_haste(&game, "Goblin Piker");
    next_own_upkeep(&mut game);
    let expired = !has_haste(&game, "Goblin Piker");
    let first = tapped(&game, One, name);
    next_own_upkeep(&mut game);
    let second = tapped(&game, One, name);
    assert_eq!(
        (units, temporary_haste, expired, first, second),
        (2, true, true, true, false)
    );
    println!("TRACE mana-untap|arena|{units}|{temporary_haste}|{expired}|{first}|{second}");
}

#[test]
fn hall_mana_haste_survives_cleanup_and_expires_on_a_zone_change() {
    let name = "Hall of the Bandit Lord";
    let mut game = fixture(name);
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Forest"));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Grizzly Bears"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let life = game.player(One).life;
    let granted = has_haste(&game, "Grizzly Bears");
    next_upkeep(&mut game, Two);
    let kept = has_haste(&game, "Grizzly Bears");
    game.move_from_battlefield(
        One,
        permanent(&game, One, "Grizzly Bears").id,
        Destination::Hand,
    )
    .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let returned = has_haste(&game, "Grizzly Bears");
    assert_eq!((life, granted, kept, returned), (17, true, true, false));
    println!("TRACE mana-untap|hall|{life}|{granted}|{kept}|{returned}");
}

#[test]
fn orb_mana_grants_haste_only_to_dragon_creatures() {
    let name = "Carnelian Orb of Dragonkind";
    for (spell, mountains, dragon) in [("Goblin Piker", 1, false), ("Shivan Dragon", 5, true)] {
        let mut game = fixture(name);
        for _ in 0..mountains {
            game.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
        }
        game.add_card_to_zone(One, PlayerZone::Hand, card(spell));
        game.cast_main(0, Target::None).unwrap();
        game.resolve_stack().unwrap();
        let granted = has_haste(&game, spell);
        assert_eq!(granted, dragon);
        next_upkeep(&mut game, Two);
        let expired = !has_haste(&game, spell);
        assert!(expired);
        println!("TRACE mana-untap|orb|{spell}|{granted}|{expired}");
    }
}

#[test]
fn the_remaining_mana_from_a_sacrificed_servant_keeps_its_haste_grant() {
    let name = "Generator Servant";
    let mut game = fixture(name);
    let servant = permanent(&game, One, name);
    game.activate_mana(One, servant.id, Color::Colorless, None)
        .unwrap();
    assert_eq!(game.player(One).graveyard[0].name, name);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Springleaf Drum"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let artifact_haste = has_haste(&game, "Springleaf Drum");
    let remaining = game.player(One).mana_pool.len();
    assert!(!artifact_haste);
    assert_eq!(remaining, 1);

    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Goblin Piker"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let creature_haste = has_haste(&game, "Goblin Piker");
    assert!(creature_haste);
    println!("TRACE mana-untap|servant|{remaining}|{artifact_haste}|{creature_haste}");
}

#[test]
fn only_the_colored_mana_locks_the_land_for_one_untap() {
    for row in include_str!("../fixtures/slow-mana-lands.tsv").lines() {
        let [name, first, second]: [&str; 3] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        for symbol in ["C", first, second] {
            let mut game = fixture(name);
            let source = permanent(&game, One, name);
            game.activate_mana(One, source.id, color(symbol), None)
                .unwrap();
            let produced = game.player(One).mana_pool.len();
            assert_eq!(
                game.player(One).mana_pool.as_slice(),
                [1 << color(symbol) as u8]
            );
            assert_eq!(game.stack_size(), 0);
            next_own_upkeep(&mut game);
            let first_untap = tapped(&game, One, name);
            next_own_upkeep(&mut game);
            let second_untap = tapped(&game, One, name);
            assert_eq!(
                (produced, first_untap, second_untap),
                (1, symbol != "C", false)
            );
            println!(
                "TRACE mana-untap|slow|{name}|{symbol}|{produced}|{first_untap}|{second_untap}"
            );
        }
    }
}

#[test]
fn paying_for_a_spell_records_the_untap_lock_and_ordinary_untap_effects_still_work() {
    let name = "Cloudcrest Lake";
    let mut game = fixture(name);
    let land = permanent(&game, One, name);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Opt"));
    game.cast_main(0, Target::None).unwrap();
    assert!(tapped(&game, One, name));

    let mut untapped = game.clone();
    untapped.resolve_stack().unwrap();
    let index = untapped.player(One).hand.len();
    untapped.add_card_to_zone(One, PlayerZone::Hand, card("Peregrine Drake"));
    untapped
        .cast_without_paying(One, index, Target::None)
        .unwrap();
    untapped.resolve_top().unwrap();
    untapped.resolve_untap_lands(&[land]).unwrap();
    let by_spell = tapped(&untapped, One, name);
    assert!(!by_spell);
    untapped
        .activate_mana(One, land.id, Color::Colorless, None)
        .unwrap();
    next_own_upkeep(&mut untapped);
    let after_colorless = tapped(&untapped, One, name);
    assert!(after_colorless);

    next_own_upkeep(&mut game);
    let after_payment = tapped(&game, One, name);
    assert!(after_payment);
    println!("TRACE mana-untap|payment|{by_spell}|{after_colorless}|{after_payment}");
}

#[test]
fn the_lock_waits_for_an_untap_step_after_stasis_skips_one() {
    let name = "Cinder Marsh";
    let mut game = fixture(name);
    game.activate_mana(One, permanent(&game, One, name).id, Color::Red, None)
        .unwrap();
    next_upkeep(&mut game, Two);
    let stasis = game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Stasis"));
    next_upkeep(&mut game, One);
    let skipped = tapped(&game, One, name);
    let id = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(stasis))
        .unwrap()
        .id;
    game.move_from_battlefield(Two, id, Destination::Graveyard)
        .unwrap();
    next_own_upkeep(&mut game);
    let first_untap = tapped(&game, One, name);
    next_own_upkeep(&mut game);
    let subsequent = tapped(&game, One, name);
    assert_eq!((skipped, first_untap, subsequent), (true, true, false));
    println!("TRACE mana-untap|skip|{skipped}|{first_untap}|{subsequent}");
}

#[test]
fn the_activators_lock_survives_phasing_and_does_not_follow_the_card_between_zones() {
    let name = "Rootwater Depths";
    let mut game = fixture(name);
    let land = permanent(&game, One, name);
    game.activate_mana(One, land.id, Color::Blue, None).unwrap();
    let mut phased = game.clone();
    phased.phase_out(land).unwrap();
    next_own_upkeep(&mut phased);
    let phased_tapped = tapped(&phased, One, name);
    assert!(phased_tapped);
    next_own_upkeep(&mut phased);
    let phased_after = tapped(&phased, One, name);
    assert!(!phased_after);
    game.move_from_battlefield(One, land.id, Destination::Hand)
        .unwrap();
    game.play_land(0).unwrap();
    let new_visit = permanent(&game, One, name);
    game.activate_mana(One, new_visit.id, Color::Colorless, None)
        .unwrap();
    next_own_upkeep(&mut game);
    let returned_tapped = tapped(&game, One, name);
    assert!(!returned_tapped);
    println!("TRACE mana-untap|visits|{phased_tapped}|{phased_after}|{returned_tapped}");
}

#[test]
fn an_opponent_can_untap_a_land_that_the_activator_used_for_colored_mana() {
    let name = "Mogg Hollows";
    let mut game = fixture(name);
    let land = permanent(&game, One, name);
    game.activate_mana(One, land.id, Color::Red, None).unwrap();
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Confiscate"));
    game.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: land.id,
        },
    )
    .unwrap();
    game.resolve_stack().unwrap();
    let controlled = tapped(&game, Two, name);
    next_upkeep(&mut game, Two);
    let after_untap = tapped(&game, Two, name);
    assert_eq!((controlled, after_untap), (true, false));
    println!("TRACE mana-untap|control|{controlled}|{after_untap}");
}

#[test]
fn undiscovered_paradise_returns_during_untap_without_using_the_stack() {
    let name = "Undiscovered Paradise";
    let mut game = fixture(name);
    let source = permanent(&game, One, name);
    game.activate_mana(One, source.id, Color::Green, None)
        .unwrap();
    assert_eq!(game.stack_size(), 0);
    next_upkeep(&mut game, Two);
    let during_opponents_turn = tapped(&game, One, name);
    next_upkeep(&mut game, One);
    let in_hand = game.player(One).hand.iter().any(|c| c.name == name);
    assert_eq!(game.stack_size(), 0);
    assert!(during_opponents_turn && in_hand && game.player(One).battlefield.is_empty());
    println!(
        "TRACE mana-untap|paradise|{during_opponents_turn}|{in_hand}|{}",
        game.stack_size()
    );

    let mut game = fixture(name);
    let source = permanent(&game, One, name);
    game.activate_mana(One, source.id, Color::Green, None)
        .unwrap();
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Confiscate"));
    game.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: source.id,
        },
    )
    .unwrap();
    game.resolve_stack().unwrap();
    assert!(tapped(&game, Two, name));
    next_upkeep(&mut game, Two);
    let owners_hand = game.player(One).hand.iter().any(|c| c.name == name);
    let controllers_hand = game.player(Two).hand.iter().any(|c| c.name == name);
    assert!(owners_hand && !controllers_hand);
    println!("TRACE mana-untap|paradise-control|{owners_hand}|{controllers_hand}");
}

#[test]
fn noxious_bayou_applies_poison_as_part_of_mana_production() {
    for (name, amount) in [("Noxious Bayou", 1), ("Mox Poison", 2)] {
        for blocked in [false, true] {
            let mut game = fixture(name);
            if blocked {
                game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Solemnity"));
            }
            game.activate_mana(One, permanent(&game, One, name).id, Color::Black, None)
                .unwrap();
            let poison = game.player(One).poison;
            let stack = game.stack_size();
            assert_eq!(poison, if blocked { 0 } else { amount });
            assert_eq!(stack, 0);
            println!("TRACE mana-untap|poison|{name}|{blocked}|{poison}|{stack}");
        }
    }
    let name = "Noxious Bayou";
    let mut game = fixture(name);
    game.put_poison_counters(One, 9);
    game.activate_mana(One, permanent(&game, One, name).id, Color::Green, None)
        .unwrap();
    assert_eq!(game.outcome, Outcome::Win(Two));
}

#[test]
fn shared_turns_use_the_team_leads_end_of_untap_commands() {
    let name = "Cloudcrest Lake";
    let mut players: [Player; 4] = std::array::from_fn(|_| Player::default());
    for seat in [One, Two] {
        players[seat as usize].put_in_play(card(name));
    }
    let mut game = Game::before_two_headed_giant(players, One, [0, 0, 1, 1]).unwrap();
    game.phase = Phase::Main1;
    for seat in [One, Two] {
        game.activate_mana(seat, permanent(&game, seat, name).id, Color::Blue, None)
            .unwrap();
    }
    for (number, expected) in [(1, [true, true]), (2, [false, true])] {
        next_upkeep(&mut game, Seat::Three);
        next_upkeep(&mut game, One);
        let [lead, partner] = [tapped(&game, One, name), tapped(&game, Two, name)];
        assert_eq!([lead, partner], expected);
        println!("TRACE mana-untap|team|{number}|{lead}|{partner}");
    }
}

#[test]
fn god_spells_prevent_the_next_untap_of_currently_controlled_lands() {
    for (name, basic, fizzle) in [
        ("Bontu's Last Reckoning", "Swamp", false),
        ("Kefnet's Last Word", "Island", false),
        ("Kefnet's Last Word", "Island", true),
        ("Oketra's Last Mercy", "Plains", false),
        ("Rhonas's Last Stand", "Forest", false),
    ] {
        let mut actor = Player::default();
        actor.starting_life = 40;
        actor.life = 9;
        actor.put_in_play(card("Command Tower"));
        actor.put_in_play(card("Sol Ring"));
        for _ in 0..4 {
            actor.put_in_play(card(basic));
        }
        let mut opponent = Player::default();
        for name in ["Grizzly Bears", "Darksteel Citadel", "Mountain"] {
            opponent.put_in_play(card(name));
        }
        let mut game = Game::new([actor, opponent]);
        game.phase = Phase::Main1;
        let citadel = permanent(&game, Two, "Darksteel Citadel");
        for (seat, name, mana) in [
            (One, "Sol Ring", Color::Colorless),
            (Two, "Darksteel Citadel", Color::Colorless),
            (Two, "Mountain", Color::Red),
        ] {
            game.activate_mana(seat, permanent(&game, seat, name).id, mana, None)
                .unwrap();
        }
        game.add_card_to_zone(One, PlayerZone::Hand, card(name));
        let target = if name.starts_with("Kefnet") {
            Target::Creature {
                controller: Two,
                id: citadel.id,
            }
        } else {
            Target::None
        };
        game.cast_main(0, target).unwrap();
        if fizzle {
            game.move_from_battlefield(Two, citadel.id, Destination::Exile)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let has = |game: &Game, seat, name| {
            game.player(seat)
                .battlefield
                .iter()
                .any(|b| b.card.name == name)
        };
        let bears_alive = has(&game, Two, "Grizzly Bears");
        let controls_citadel = has(&game, One, "Darksteel Citadel");
        let snake = game.player(One).battlefield.iter().any(|b| {
            b.card.is_token && b.card.has_type("Snake") && b.power_toughness() == Some((5, 4))
        });
        let life = game.player(One).life;
        assert_eq!(bears_alive, !name.starts_with("Bontu"));
        assert_eq!(controls_citadel, name.starts_with("Kefnet") && !fizzle);
        assert_eq!(snake, name.starts_with("Rhonas"));
        assert_eq!(life, if name.starts_with("Oketra") { 40 } else { 9 });

        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
        game.activate_mana(One, permanent(&game, One, "Mountain").id, Color::Red, None)
            .unwrap();
        next_own_upkeep(&mut game);
        let late = tapped(&game, One, "Mountain");
        let artifact = tapped(&game, One, "Sol Ring");
        let opposing = tapped(&game, Two, "Mountain");
        let stolen = controls_citadel && tapped(&game, One, "Darksteel Citadel");
        assert_eq!(
            [late, artifact, opposing, stolen],
            [!fizzle, false, false, controls_citadel]
        );
        next_own_upkeep(&mut game);
        let expired = !tapped(&game, One, "Mountain");
        assert!(expired);
        println!(
            "TRACE mana-untap|land-lock|{name}|{fizzle}|{bears_alive}|{controls_citadel}|{snake}|{life}|{late}|{artifact}|{opposing}|{stolen}|{expired}"
        );
    }
}

#[test]
fn the_land_lock_allows_other_untap_effects_and_waits_during_stasis() {
    let mut game = fixture("Forest");
    game.add_card_to_zone(One, PlayerZone::Hand, card("Rhonas's Last Stand"));
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let land = permanent(&game, One, "Forest");
    game.activate_mana(One, land.id, Color::Green, None)
        .unwrap();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Peregrine Drake"));
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game.resolve_untap_lands(&[land]).unwrap();
    let manual = tapped(&game, One, "Forest");
    game.activate_mana(One, land.id, Color::Green, None)
        .unwrap();

    next_upkeep(&mut game, Two);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Stasis"));
    next_upkeep(&mut game, One);
    let skipped = tapped(&game, One, "Forest");
    let stasis = permanent(&game, Two, "Stasis");
    game.move_from_battlefield(Two, stasis.id, Destination::Graveyard)
        .unwrap();
    next_own_upkeep(&mut game);
    let locked = tapped(&game, One, "Forest");
    next_own_upkeep(&mut game);
    let subsequent = tapped(&game, One, "Forest");
    assert_eq!(
        [manual, skipped, locked, subsequent],
        [false, true, true, false]
    );
    println!("TRACE mana-untap|land-lock-skipped|{manual}|{skipped}|{locked}|{subsequent}");
}
