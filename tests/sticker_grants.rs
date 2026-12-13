use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
        modal::ModeChoice,
        phase_trigger::StickerReward,
        stickers::Placement,
    },
    mana::Color,
    sticker::Sheet,
};
use std::sync::{Arc, OnceLock};

fn script(name: &str) -> &'static str {
    static DB: OnceLock<Catalog> = OnceLock::new();
    DB.get_or_init(|| Catalog::installed().unwrap())
        .get(name)
        .unwrap_or_else(|| panic!("missing card {name}"))
}

fn card(name: &str) -> Card<'static> {
    parse_card(script(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(sheet: &str, board: &[&str], hand: Option<&str>, counters: u16) -> Game<'static> {
    let mut p = Player::default();
    for &name in board {
        p.put_in_play(card(name));
        p.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    if counters > 0 {
        p.battlefield[0].plus_one_counters = counters;
    }
    if let Some(name) = hand {
        p.hand.push(card(name));
    }
    p.library.extend([card("Island"), card("Forest")]);
    p.reveal_sticker_sheets(vec![Arc::new(Sheet::parse(script(sheet)).unwrap())], 1);
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    game
}

fn place(game: &mut Game<'static>, id: u64, slot: &str) {
    let sticker = game
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.slot == slot)
        .unwrap()
        .0;
    game.place_sticker(
        One,
        sticker,
        PermanentRef {
            controller: One,
            id,
        },
        0,
        true,
    )
    .unwrap();
}

type AttackResult = (u16, u16, u16, u16, i32, u16, usize, usize, u32);

fn attack_result(game: &Game, sheet: &str, step: &str) -> AttackResult {
    let p = game.player(One);
    let (own_power, own_toughness) = p.battlefield[0].power_toughness().unwrap();
    let (other_power, other_toughness) = p.battlefield[1].power_toughness().unwrap();
    let tokens = p.battlefield.iter().filter(|b| b.card.is_token).count();
    println!(
        "TRACE sticker-grant|attack|{sheet}|{step}|{own_power}/{own_toughness}|{other_power}/{other_toughness}|{}|{}|{}|{tokens}|{}|{}",
        p.life,
        p.tickets,
        p.hand.len(),
        p.scry_this_turn,
        game.stack_size()
    );
    (
        own_power,
        own_toughness,
        other_power,
        other_toughness,
        p.life,
        p.tickets,
        p.hand.len(),
        tokens,
        p.scry_this_turn,
    )
}

#[test]
fn each_supported_attack_sticker_resolves_its_printed_effect() {
    for row in include_str!("../fixtures/sticker-attacks.tsv").lines() {
        let [
            sheet,
            slot,
            power,
            toughness,
            other_power,
            other_toughness,
            life,
            tickets,
            cards,
            tokens,
            scry,
        ] = row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let expected = (
            power.parse().unwrap(),
            toughness.parse().unwrap(),
            other_power.parse().unwrap(),
            other_toughness.parse().unwrap(),
            life.parse().unwrap(),
            tickets.parse().unwrap(),
            cards.parse().unwrap(),
            tokens.parse().unwrap(),
            scry.parse().unwrap(),
        );
        let mut game = game(
            sheet,
            &["Grizzly Bears", "Grizzly Bears"],
            None,
            u16::from(sheet == "Carnival Elephant Meteor"),
        );
        let source = game.player(One).battlefield[0].id;
        place(&mut game, source, slot);
        attack_result(&game, sheet, "before");
        game.phase = Phase::Combat;
        game.declare_attackers(&[0], |_| true).unwrap();
        attack_result(&game, sheet, "queued");
        assert_eq!(game.stack_size(), 1, "{sheet}");
        game.resolve_stack().unwrap();
        assert_eq!(attack_result(&game, sheet, "resolved"), expected, "{sheet}");
    }
}

fn combat_hit_state(game: &Game, original_ally: u64) -> String {
    let player = game.player(One);
    let opponent = game.player(Two);
    let returned = player
        .battlefield
        .iter()
        .any(|b| b.card.name == "Llanowar Visionary" && b.id != original_ally);
    let tokens = player
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .count();
    format!(
        "{}|{}|{}|{}|{}|{}|{tokens}|{returned}|{}",
        player.life,
        opponent.life,
        player.hand.len(),
        player.library.len(),
        opponent.library.len(),
        opponent.graveyard.len(),
        game.stack_size()
    )
}

fn declare_for_damage(game: &mut Game, blockers: Vec<usize>) {
    game.phase = Phase::Combat;
    game.declare_attackers(&[0], |_| true).unwrap();
    game.declare_blocks(&[Attack {
        attacker: 0,
        blockers,
    }])
    .unwrap();
}

#[test]
fn each_supported_combat_hit_sticker_uses_the_damage_dealt() {
    for row in include_str!("../fixtures/sticker-combat-hits.tsv").lines() {
        let [sheet, slot, expected] = row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let mut game = game(sheet, &["Grizzly Bears", "Llanowar Visionary"], None, 1);
        for _ in 0..4 {
            game.add_card_to_zone(One, PlayerZone::Library, card("Forest"));
        }
        for _ in 0..8 {
            game.add_card_to_zone(Two, PlayerZone::Library, card("Forest"));
        }
        let source = game.player(One).battlefield[0].id;
        let ally = game.player(One).battlefield[1].id;
        place(&mut game, source, slot);
        let checkpoint = |game: &Game, step| {
            let result = combat_hit_state(game, ally);
            println!("TRACE sticker-grant|combat-hit|{sheet}|{slot}|{step}|{result}");
            result
        };
        checkpoint(&game, "before");
        declare_for_damage(&mut game, vec![]);
        game.advance_combat_damage().unwrap();
        checkpoint(&game, "queued");
        assert_eq!(game.stack_size(), 1, "{sheet}");
        game.resolve_stack().unwrap();
        assert_eq!(checkpoint(&game, "resolved"), expected, "{sheet}");
        if sheet == "Trendy Circus Pirate" {
            assert!(
                game.player(One)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.is_token)
                    .all(|b| b.card.has_type("Squirrel") && b.power_toughness() == Some((1, 1)))
            );
        }
    }
}

#[test]
fn printed_combat_hit_effects_share_the_damage_trigger_path() {
    for row in include_str!("../fixtures/printed-combat-hits.tsv").lines() {
        let (name, expected) = row.split_once('\t').unwrap();
        let mut player = Player::default();
        player.put_in_play(card(name));
        player.battlefield[0].plus_one_counters = 1;
        player.battlefield[0].summoning_sick = false;
        player.library.extend([(); 6].map(|()| card("Forest")));
        let mut opponent = Player::default();
        opponent.hand.extend([card("Forest"), card("Mountain")]);
        opponent.library.extend([(); 8].map(|()| card("Forest")));
        let mut game = Game::new([player, opponent]);
        let checkpoint = |game: &Game, step| {
            let player = game.player(One);
            let opponent = game.player(Two);
            let state = format!(
                "{}|{}|{}|{}|{}|{}|{}",
                opponent.life,
                player.hand.len(),
                opponent.hand.len(),
                opponent.library.len(),
                opponent.graveyard.len(),
                player.battlefield[0].plus_one_counters,
                game.stack_size()
            );
            println!("TRACE sticker-grant|printed-combat-hit|{name}|{step}|{state}");
            state
        };
        checkpoint(&game, "before");
        declare_for_damage(&mut game, vec![]);
        game.advance_combat_damage().unwrap();
        checkpoint(&game, "queued");
        assert_eq!(game.stack_size(), 1, "{name}");
        if name == "Cold-Eyed Selkie" {
            let mut decline = game.clone();
            decline.resolve_optional_combat_draw(false).unwrap();
            assert!(decline.player(One).hand.is_empty());
        }
        if name == "Blazing Specter" {
            game.resolve_top_choosing_discards(|hand, n| {
                assert_eq!(n, 1);
                assert_eq!(hand[0].name, "Forest");
                vec![0]
            })
            .unwrap();
            assert_eq!(game.player(Two).hand[0].name, "Mountain");
        }
        game.resolve_stack().unwrap();
        assert_eq!(checkpoint(&game, "resolved"), expected, "{name}");
    }
}

#[test]
fn combat_hit_stickers_trigger_at_each_damage_step_but_only_for_player_damage() {
    let mut double = game("Zombie Cheese Magician", &["Boros Swiftblade"], None, 0);
    place(&mut double, 0, "STK8");
    declare_for_damage(&mut double, vec![]);
    for expected in [1, 2] {
        double.advance_combat_damage().unwrap();
        assert_eq!(double.stack_size(), 1);
        assert_eq!(double.player(Two).life, 20 - expected);
        double.resolve_top().unwrap();
        assert_eq!(double.player(One).hand.len() as i32, expected);
    }

    let mut blocked = game("Zombie Cheese Magician", &["Grizzly Bears"], None, 0);
    blocked.add_card_to_zone(Two, PlayerZone::Battlefield, card("Hill Giant"));
    place(&mut blocked, 0, "STK8");
    declare_for_damage(&mut blocked, vec![0]);
    blocked.advance_combat_damage().unwrap();
    assert_eq!(blocked.stack_size(), 0);
    assert_eq!(blocked.player(Two).life, 20);
}

#[test]
fn combat_hit_trigger_survives_the_sources_simultaneous_death() {
    let mut game = game("Zombie Cheese Magician", &["Colossal Dreadmaw"], None, 0);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Greater Basilisk"));
    place(&mut game, 0, "STK8");
    declare_for_damage(&mut game, vec![0]);
    game.advance_combat_damage().unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Colossal Dreadmaw");
    assert_eq!(game.player(Two).life, 19);
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand.len(), 1);
}

#[test]
fn mandatory_combat_blink_returns_a_borrowed_creature_to_its_owner() {
    let mut game = game(
        "Eternal Acrobat Toast",
        &["Grizzly Bears", "Mountain", "Mountain", "Mountain"],
        Some("Act of Treason"),
        0,
    );
    let borrowed = game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Hill Giant"));
    let opposing = game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Runeclaw Bear"));
    let old = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    game.cast_main(0, old.target()).unwrap();
    game.resolve_stack().unwrap();
    let stolen = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(borrowed))
        .map(|b| PermanentRef {
            controller: One,
            id: b.id,
        })
        .unwrap();
    let enemy = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(opposing))
        .map(|b| PermanentRef {
            controller: Two,
            id: b.id,
        })
        .unwrap();
    place(&mut game, 0, "STK7");
    declare_for_damage(&mut game, vec![]);
    game.advance_combat_damage().unwrap();
    assert!(game.resolve_blink(false).is_err());
    assert!(game.choose_blink_target(enemy).is_err());
    game.choose_blink_target(stolen).unwrap();
    game.resolve_stack().unwrap();
    assert!(
        game.player(Two)
            .card_ids_in_zone(PlayerZone::Battlefield)
            .contains(&borrowed)
    );
    assert!(
        !game
            .player(One)
            .card_ids_in_zone(PlayerZone::Battlefield)
            .contains(&borrowed)
    );
}

fn departure_result(game: &Game, owner: Seat, target: &str) -> String {
    let player = game.player(One);
    let opponent = game.player(Two);
    let watched = game.player(owner);
    let zone = if target == "-" {
        "-".to_owned()
    } else if let Some(body) = watched.battlefield.iter().find(|b| b.card.name == target) {
        body.power_toughness().map_or_else(
            || "Battlefield".to_owned(),
            |(power, _)| format!("Battlefield/{power}"),
        )
    } else if watched.graveyard.iter().any(|c| c.name == target) {
        "Graveyard".to_owned()
    } else if watched.hand.iter().any(|c| c.name == target) {
        "Hand".to_owned()
    } else {
        panic!("missing watched card {target}");
    };
    let tokens = player
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .count();
    format!(
        "{}|{}|{}|{}|{}|{tokens}|{zone}|{}",
        player.life,
        opponent.life,
        player.tickets,
        player.hand.len(),
        opponent.hand.len(),
        game.stack_size()
    )
}

#[test]
fn each_supported_departure_sticker_resolves_its_printed_effect() {
    for row in include_str!("../fixtures/sticker-departures.tsv").lines() {
        let [sheet, slot, moves_to, target, setup, expected] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let counters = if setup == "ally" { 2 } else { 0 };
        let mut game = game(sheet, &["Grizzly Bears"], None, counters);
        let source = game.player(One).battlefield[0].id;
        game.add_card_to_zone(Two, PlayerZone::Hand, card("Forest"));
        let owner = match setup {
            "ally" => {
                game.add_card_to_zone(One, PlayerZone::Battlefield, card(target));
                One
            }
            "enemy" => {
                game.add_card_to_zone(Two, PlayerZone::Battlefield, card(target));
                Two
            }
            "graveyard" => {
                game.add_card_to_zone(One, PlayerZone::Graveyard, card(target));
                game.add_card_to_zone(One, PlayerZone::Graveyard, card("Forest"));
                game.add_card_to_zone(One, PlayerZone::Graveyard, card("Runeclaw Bear"));
                One
            }
            _ => Two,
        };
        let destination = match moves_to {
            "Hand" => Destination::Hand,
            "Exile" => Destination::Exile,
            "Graveyard" => Destination::Graveyard,
            _ => unreachable!(),
        };
        place(&mut game, source, slot);
        let checkpoint = |game: &Game, step| {
            let result = departure_result(game, owner, target);
            println!("TRACE sticker-grant|departure|{sheet}|{slot}|{step}|{result}");
            result
        };
        checkpoint(&game, "before");
        game.move_from_battlefield(One, source, destination)
            .unwrap();
        checkpoint(&game, "queued");
        assert_eq!(game.stack_size(), 1, "{sheet} {slot}");
        game.resolve_stack().unwrap();
        assert_eq!(checkpoint(&game, "resolved"), expected, "{sheet} {slot}");
        if (sheet, slot) == ("Giant Mana Cake", "STK7") {
            assert!(
                game.player(One)
                    .battlefield
                    .iter()
                    .all(|b| b.card.has_type("Food"))
            );
        }
        if (sheet, slot) == ("Yawgmoth Merfolk Soul", "STK8") {
            assert!(game.player(One).battlefield.iter().all(|b| {
                b.card.has_type("Clown")
                    && b.card.has_type("Robot")
                    && b.power_toughness() == Some((1, 1))
            }));
        }
    }
}

#[test]
fn departure_stickers_distinguish_exile_replacement_from_dying() {
    for (sheet, slot, expected_draws) in [
        ("Demonic Tourist Laser", "STK8", 0),
        ("Cool Fluffy Loxodon", "STK7", 1),
    ] {
        let mut game = game(sheet, &["Grizzly Bears"], None, 0);
        let source = game.player(One).battlefield[0].id;
        game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Rest in Peace"));
        place(&mut game, source, slot);
        game.move_from_battlefield(One, source, Destination::Graveyard)
            .unwrap();
        assert_eq!(game.stack_size(), expected_draws);
        game.resolve_stack().unwrap();
        let p = game.player(One);
        assert_eq!(p.exile[0].name, "Grizzly Bears");
        assert_eq!(p.hand.len(), expected_draws);
        assert_eq!(p.tickets, 0);
    }
}

#[test]
fn sticker_death_watcher_uses_the_battlefield_before_a_board_wipe() {
    for (modifier, controller, triggers) in [
        (None, One, 2),
        (Some("Teysa Karlov"), One, 6),
        (Some("Hushbringer"), Two, 0),
        (Some("Humility"), Two, 0),
    ] {
        let mut game = game(
            "Elemental Time Flamingo",
            &[
                "Grizzly Bears",
                "Runeclaw Bear",
                "Plains",
                "Plains",
                "Plains",
                "Plains",
            ],
            Some("Wrath of God"),
            0,
        );
        let source = game.player(One).battlefield[0].id;
        place(&mut game, source, "STK8");
        game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Runeclaw Bear"));
        if let Some(name) = modifier {
            game.add_card_to_zone(controller, PlayerZone::Battlefield, card(name));
        }
        game.cast_main(0, Target::None).unwrap();
        game.resolve_top().unwrap();
        assert_eq!(game.stack_size(), triggers as usize, "{modifier:?}");
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).life, 20 + triggers);
        assert_eq!(game.player(Two).life, 20 - triggers);
    }
}

#[test]
fn optional_sticker_trigger_locks_its_target_and_can_be_declined() {
    let mut game = game("Sticky Kavu Daredevil", &["Grizzly Bears"], None, 0);
    let source = game.player(One).battlefield[0].id;
    let target = game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Runeclaw Bear"));
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Forest"));
    place(&mut game, source, "STK7");
    game.move_from_battlefield(One, source, Destination::Graveyard)
        .unwrap();
    let marked = game.triggered_zone_change_targets().unwrap();
    assert_eq!(marked.len(), 1);
    assert_eq!(game.player(Two).battlefield[0].id, marked[0].id);
    let land = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[1].id,
    };
    assert!(game.choose_triggered_return_targets(&[land]).is_err());
    let mut decline = game.clone();
    decline.resolve_optional_permanent_trigger(false).unwrap();
    assert!(
        decline
            .player(Two)
            .card_ids_in_zone(PlayerZone::Battlefield)
            .contains(&target)
    );

    game.resolve_optional_permanent_trigger(true).unwrap();
    assert!(
        game.player(Two)
            .card_ids_in_zone(PlayerZone::Hand)
            .contains(&target)
    );
}

#[test]
fn targeted_departure_discard_allows_the_target_to_choose_the_card() {
    let mut game = game(
        "Yawgmoth Merfolk Soul",
        &["Grizzly Bears"],
        Some("Forest"),
        0,
    );
    let source = game.player(One).battlefield[0].id;
    let discard = game.add_card_to_zone(One, PlayerZone::Hand, card("Island"));
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Forest"));
    place(&mut game, source, "STK7");
    game.move_from_battlefield(One, source, Destination::Exile)
        .unwrap();
    assert_eq!(game.triggered_discard_target(), Some(Two));
    game.choose_triggered_discard_target(One).unwrap();
    assert!(game.resolve_top_choosing_discards(|_, _| vec![2]).is_err());
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(One).hand.len(), 2);
    game.resolve_top_choosing_discards(|hand, n| {
        assert_eq!(n, 1);
        assert_eq!(hand[1].name, "Island");
        vec![1]
    })
    .unwrap();
    assert!(
        game.player(One)
            .card_ids_in_zone(PlayerZone::Graveyard)
            .contains(&discard)
    );
    assert_eq!(game.player(Two).hand.len(), 1);
}

fn activation_game(sheet: &str, slot: &str, hand: Option<&str>) -> (Game<'static>, Play) {
    let mut game = game(
        sheet,
        &[
            "Horned Turtle",
            "Runeclaw Bear",
            "Forest",
            "Forest",
            "Forest",
        ],
        hand,
        0,
    );
    let id = game.player(One).battlefield[0].id;
    place(&mut game, id, slot);
    let play = Play {
        source: PermanentRef {
            controller: One,
            id,
        },
        ability: 0,
        targets: Targets::All,
    };
    (game, play)
}

fn activation_state(game: &Game) -> String {
    let player = game.player(One);
    let source = player
        .battlefield
        .iter()
        .find(|b| b.card.name == "Horned Turtle");
    let own = source.map_or_else(
        || "-".to_owned(),
        |body| {
            let (p, t) = body.power_toughness().unwrap();
            format!("{p}/{t},{},{}", body.tapped, body.monstrous)
        },
    );
    let target = player
        .battlefield
        .iter()
        .find(|b| b.card.name == "Runeclaw Bear")
        .unwrap();
    let (p, t) = target.power_toughness().unwrap();
    let tapped_lands = player
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    format!(
        "{own}|{p}/{t},{},{}|{tapped_lands}|{}|{}|{}|{}",
        target.keywords().flying,
        target.card.has_type("Dragon"),
        player.hand.len(),
        player.graveyard.len(),
        player.library.len(),
        game.stack_size()
    )
}

#[test]
fn each_supported_activation_sticker_pays_the_printed_cost_and_resolves() {
    for row in include_str!("../fixtures/sticker-activations.tsv").lines() {
        let [sheet, slot, recipient, expected] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let (mut game, mut play) = activation_game(sheet, slot, None);
        if recipient == "Friend" {
            play.targets = Targets::One(PermanentRef {
                controller: One,
                id: game.player(One).battlefield[1].id,
            });
        }
        let checkpoint = |game: &Game, step| {
            let result = activation_state(game);
            println!("TRACE sticker-grant|activation|{sheet}|{slot}|{step}|{result}");
            result
        };
        checkpoint(&game, "before");
        game.activate_board_ability(play)
            .unwrap_or_else(|e| panic!("{sheet}: {e}"));
        checkpoint(&game, "paid");
        assert_eq!(game.stack_size(), 1);
        game.resolve_stack().unwrap();
        assert_eq!(checkpoint(&game, "resolved"), expected, "{sheet}");
        game.phase = Phase::End;
        game.advance().unwrap();
        let player = game.player(One);
        let target = player
            .battlefield
            .iter()
            .find(|b| b.card.name == "Runeclaw Bear")
            .unwrap();
        assert!(!target.keywords().flying && !target.card.has_type("Dragon"));
        if let Some(source) = player
            .battlefield
            .iter()
            .find(|b| b.card.name == "Horned Turtle")
        {
            let counters = source.plus_one_counters;
            assert_eq!(source.power_toughness(), Some((1 + counters, 4 + counters)));
        }
    }
}

#[test]
fn outlast_sticker_checks_timing_and_monstrosity_only_applies_once() {
    let (mut game, play) = activation_game("Demonic Tourist Laser", "STK7", None);
    game.phase = Phase::Combat;
    assert!(game.activate_board_ability(play).is_err());
    assert!(!game.player(One).battlefield[0].tapped);
    assert_eq!(game.stack_size(), 0);

    let (mut game, play) = activation_game("Jetpack Death Seltzer", "STK8", None);
    for _ in 0..3 {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Forest"));
    }
    game.activate_board_ability(play).unwrap();
    game.activate_board_ability(play).unwrap();
    game.resolve_stack().unwrap();
    let body = &game.player(One).battlefield[0];
    assert!(body.monstrous);
    assert_eq!(body.plus_one_counters, 3);
}

#[test]
fn ai_does_not_reverse_a_useful_switch_or_spend_mana_on_a_lethal_pump() {
    let (mut game, play) = activation_game("Unstable Robot Dragon", "STK7", None);
    assert_eq!(game.preferred_board_ability(One), Some(play));
    game.activate_board_ability(play).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.preferred_board_ability(One), None);

    let (mut game, play) = activation_game("Primal Elder Kitty", "STK7", None);
    for _ in 0..4 {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Forest"));
    }
    for _ in 0..3 {
        game.activate_board_ability(play).unwrap();
        game.resolve_stack().unwrap();
    }
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((4, 1))
    );
    assert_eq!(game.preferred_board_ability(One), None);
}

#[test]
fn loot_sticker_discard_choice_sees_the_card_drawn_during_resolution() {
    let (mut game, play) =
        activation_game("Playable Delusionary Hydra", "STK7", Some("Lightning Bolt"));
    game.activate_board_ability(play).unwrap();
    assert!(game.resolve_top_choosing_discards(|_, _| vec![2]).is_err());
    assert_eq!(game.player(One).hand.len(), 1);
    assert_eq!(game.player(One).library.len(), 2);
    game.resolve_top_choosing_discards(|hand, n| {
        assert_eq!(n, 1);
        assert_eq!(hand[0].name, "Lightning Bolt");
        assert_eq!(hand[1].name, "Forest");
        vec![0]
    })
    .unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Lightning Bolt");
    assert_eq!(game.player(One).hand[0].name, "Forest");
}

#[test]
fn mana_stickers_obey_their_spending_restrictions() {
    for (sheet, color, spell, legal) in [
        ("Happy Dead Squirrel", Color::Colorless, "Mind Stone", true),
        ("Happy Dead Squirrel", Color::Colorless, "Leaden Myr", false),
        (
            "Unglued Pea-Brained Dinosaur",
            Color::Colorless,
            "Leaden Myr",
            true,
        ),
        (
            "Unglued Pea-Brained Dinosaur",
            Color::Colorless,
            "Mind Stone",
            false,
        ),
        ("Unique Charmed Pants", Color::Green, "Llanowar Elves", true),
    ] {
        let mut game = game(sheet, &["Grizzly Bears"], Some(spell), 0);
        let source = game.player(One).battlefield[0].id;
        place(&mut game, source, "STK7");
        let mut automatic = game.clone();
        assert_eq!(automatic.cast_main(0, Target::None).is_ok(), legal);
        assert_eq!(automatic.player(One).battlefield[0].tapped, legal);

        let mut blue = game.clone();
        assert_eq!(
            blue.activate_mana(One, source, Color::Blue, None).is_ok(),
            color == Color::Green
        );
        game.activate_mana(One, source, color, None).unwrap();
        let p = game.player(One);
        let unrestricted = p.mana_pool.len();
        let restricted = p.restricted_mana_pool.len();
        assert_eq!(
            (unrestricted, restricted),
            if color == Color::Colorless {
                (0, 2)
            } else {
                (1, 0)
            }
        );
        assert_eq!(game.cast_main(0, Target::None).is_ok(), legal);
        let paid = game.player(One);
        assert_eq!(
            (paid.mana_pool.len(), paid.restricted_mana_pool.len()),
            if legal {
                (0, 0)
            } else {
                (unrestricted, restricted)
            }
        );
        println!("TRACE sticker-grant|mana|{sheet}|{spell}|{unrestricted}|{restricted}|{legal}");
    }
}

#[test]
fn a_mana_sticker_follows_zone_rules_and_respects_summoning_sickness() {
    let mut game = game(
        "Happy Dead Squirrel",
        &["Forest", "Forest"],
        Some("Grizzly Bears"),
        0,
    );
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    let body = &game.player(One).battlefield[2];
    let card_id = body.card.game_id.unwrap();
    let id = body.id;
    assert!(body.summoning_sick);
    place(&mut game, id, "STK7");
    assert!(game.activate_mana(One, id, Color::Colorless, None).is_err());
    let mut returned = game.clone();
    returned
        .move_from_battlefield(One, id, Destination::Hand)
        .unwrap();
    let hand = returned.card_by_id(card_id).unwrap();
    assert!(hand.stickers().is_empty());
    assert_eq!(hand.mana_abilities().count(), 0);

    game.move_from_battlefield(One, id, Destination::Graveyard)
        .unwrap();
    let dead = game.card_by_id(card_id).unwrap();
    assert_eq!(dead.stickers().len(), 1);
    assert_eq!(dead.mana_abilities().count(), 1);
}

#[test]
fn a_granted_mana_ability_is_retained_and_rebuilt_once_from_the_graveyard() {
    let mut game = game(
        "Happy Dead Squirrel",
        &["Grizzly Bears", "Clandestine Chameleon"],
        Some("Mind Stone"),
        0,
    );
    let bears = game.player(One).battlefield[0].id;
    let chameleon = game.player(One).battlefield[1].id;
    place(&mut game, bears, "STK7");
    for zone in ["battlefield", "graveyard"] {
        let body = game
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == chameleon)
            .unwrap();
        assert_eq!(body.card.mana_abilities().count(), 1, "{zone}");
        let mut pay = game.clone();
        pay.activate_mana(One, chameleon, Color::Colorless, None)
            .unwrap();
        assert_eq!(pay.player(One).restricted_mana_pool.len(), 2);
        pay.cast_main(0, Target::None).unwrap();
        if zone == "battlefield" {
            game.move_from_battlefield(One, bears, Destination::Graveyard)
                .unwrap();
        }
    }
}

#[test]
fn losing_creature_abilities_suppresses_mana_and_attack_stickers() {
    let mut position = game("Happy Dead Squirrel", &["Grizzly Bears"], None, 0);
    let source = position.player(One).battlefield[0].id;
    place(&mut position, source, "STK7");
    let humility = position.add_card_to_zone(Two, PlayerZone::Battlefield, card("Humility"));
    let body = position
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(humility))
        .unwrap()
        .id;
    assert!(
        position
            .activate_mana(One, source, Color::Colorless, None)
            .is_err()
    );
    position
        .move_from_battlefield(Two, body, Destination::Graveyard)
        .unwrap();
    position
        .activate_mana(One, source, Color::Colorless, None)
        .unwrap();

    let mut position = game("Phyrexian Midway Bamboozle", &["Grizzly Bears"], None, 0);
    let source = position.player(One).battlefield[0].id;
    place(&mut position, source, "STK7");
    position.add_card_to_zone(Two, PlayerZone::Battlefield, card("Humility"));
    position.phase = Phase::Combat;
    position.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(position.stack_size(), 0);
    assert_eq!(position.player(One).tickets, 0);
}

#[test]
fn a_sticker_grants_two_separate_prowess_triggers() {
    let mut game = game(
        "Cursed Firebreathing Yogurt",
        &["Grizzly Bears", "Mountain"],
        Some("Shock"),
        0,
    );
    let source = game.player(One).battlefield[0].id;
    place(&mut game, source, "STK7");
    game.cast_main(0, Target::Player(Two)).unwrap();
    for (stack, power) in [(3, 2), (2, 3), (1, 4), (0, 4)] {
        assert_eq!(game.stack_size(), stack);
        assert_eq!(
            game.player(One).battlefield[0].power_toughness(),
            Some((power, power))
        );
        println!(
            "TRACE sticker-grant|prowess|{stack}|{power}|{}",
            game.player(Two).life
        );
        if stack > 0 {
            game.resolve_top().unwrap();
        }
    }
}

#[test]
fn attack_planning_sees_the_pump_a_sticker_grants() {
    let mut game = game("Unstable Robot Dragon", &["Grizzly Bears"], None, 0);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Hill Giant"));
    game.phase = Phase::Combat;
    assert!(forge_native::duel::choose_attackers(&game, One).is_empty());
    let attacker = game.player(One).battlefield[0].id;
    place(&mut game, attacker, "STK8");
    assert_eq!(forge_native::duel::choose_attackers(&game, One), [0]);
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((2, 2))
    );
}

#[test]
fn park_bleater_gains_tickets_and_stickers_only_a_recently_entered_creature() {
    let mut g = game(
        "Ancestral Hot Dog Minotaur",
        &["Park Bleater", "Silvercoat Lion", "Plains"],
        Some("Grizzly Bears"),
        0,
    );
    g.turn = 2;
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).tickets, 0);
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).tickets, 1);
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let old = PermanentRef {
        id: g.player(One).battlefield[1].id,
        ..source
    };
    let new = PermanentRef {
        id: g.player(One).battlefield[3].id,
        ..source
    };
    let name = g
        .available_stickers(One, 0)
        .into_iter()
        .find(|(_, s)| s.kind == forge_native::sticker::Kind::Name)
        .unwrap()
        .0;
    g.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(
        g.resolve_sticker_entry(
            &[Some(Placement {
                id: name,
                target: old,
                position: 0
            })],
            None
        )
        .is_err()
    );
    g.resolve_sticker_entry(
        &[Some(Placement {
            id: name,
            target: new,
            position: 0,
        })],
        None,
    )
    .unwrap();
    assert_eq!(g.player(One).battlefield[3].card.stickers().len(), 1);
    assert!(g.player(One).battlefield[1].card.stickers().is_empty());
    println!(
        "TRACE sticker-grant|park-entry|{}|{}",
        g.player(One).tickets,
        g.stack_size()
    );
}

#[test]
fn tusk_and_whiskers_gains_a_ticket_and_queues_a_counter_for_an_ability_sticker() {
    let mut g = game(
        "Ancestral Hot Dog Minotaur",
        &[
            "Tusk and Whiskers",
            "Grizzly Bears",
            "Forest",
            "Plains",
            "Plains",
            "Forest",
        ],
        None,
        0,
    );
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    g.resolve_sticker_entry(&[None], None).unwrap();
    assert_eq!(g.player(One).tickets, 1);
    println!(
        "TRACE sticker-grant|tusk-tickets|{}|{}",
        g.player(One).tickets,
        g.stack_size()
    );
    let bear = g.player(One).battlefield[1].id;
    place(&mut g, bear, "STK1");
    assert_eq!(g.stack_size(), 0);
    place(&mut g, bear, "STK8");
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 0);
    assert_eq!(g.stack_size(), 1);
    println!("TRACE sticker-grant|tusk-queued|0|{}", g.stack_size());
    g.move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].plus_one_counters, 1);
    println!("TRACE sticker-grant|tusk-resolved|1|{}", g.stack_size());
}

#[test]
fn roxi_counts_cards_with_art_in_play_and_the_graveyard() {
    let mut g = game(
        "Ancestral Hot Dog Minotaur",
        &["Grizzly Bears"],
        Some("Roxi, Publicist to the Stars"),
        0,
    );
    let bear = g.player(One).battlefield[0].id;
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let cards = g
        .available_stickers(One, 0)
        .into_iter()
        .filter(|(_, s)| s.kind == forge_native::sticker::Kind::Art)
        .take(2)
        .map(|(id, _)| {
            Some(Placement {
                id,
                target: PermanentRef {
                    controller: One,
                    id: bear,
                },
                position: 0,
            })
        })
        .collect::<Vec<_>>();
    g.resolve_sticker_entry(&cards, None).unwrap();
    assert_eq!(g.player(One).battlefield[1].power_toughness(), Some((1, 4)));
    println!("TRACE sticker-grant|roxi|battlefield|1");
    g.move_from_battlefield(One, bear, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((1, 4)));
    println!("TRACE sticker-grant|roxi|graveyard|1");
    g.exile_from_graveyard(One, 0).unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((0, 4)));
    println!("TRACE sticker-grant|roxi|exile|0");
}

fn permanent(g: &Game, controller: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller,
        id: g
            .player(controller)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}

fn name_sticker(g: &Game, target: PermanentRef, slot: &str) -> Placement {
    let id = g
        .available_stickers(One, 0)
        .into_iter()
        .find(|(_, s)| s.slot == slot)
        .unwrap()
        .0;
    Placement {
        id,
        target,
        position: 0,
    }
}

#[test]
fn wolf_sticker_queues_a_separate_trigger_with_one_target_per_unique_vowel() {
    let mut g = game(
        "Ancestral Hot Dog Minotaur",
        &[],
        Some("Wolf in _____ Clothing"),
        0,
    );
    for name in ["Memnite", "Savannah Lions", "Spark Elemental"] {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card(name));
    }
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let wolf = permanent(&g, One, "Wolf in _____ Clothing");
    let mut decline = g.clone();
    decline.resolve_sticker_entry(&[None], None).unwrap();
    assert_eq!(decline.stack_size(), 0);
    assert!(
        decline.player(One).battlefield[0]
            .card
            .stickers()
            .is_empty()
    );
    println!("TRACE sticker-grant|wolf|declined|0");
    let placement = name_sticker(&g, wolf, "STK1");
    g.resolve_sticker_entry(&[Some(placement)], None).unwrap();
    assert_eq!(g.stack_size(), 1);
    let memnite = permanent(&g, Two, "Memnite");
    let lions = permanent(&g, Two, "Savannah Lions");
    let spark = permanent(&g, Two, "Spark Elemental");
    assert!(
        g.choose_sticker_trigger_targets(&[memnite, lions, spark])
            .is_err()
    );
    assert!(
        g.choose_sticker_trigger_targets(&[memnite, memnite])
            .is_err()
    );
    let mut no_targets = g.clone();
    no_targets.choose_sticker_trigger_targets(&[]).unwrap();
    no_targets.resolve_top().unwrap();
    assert_eq!(no_targets.player(Two).battlefield.len(), 3);
    g.choose_sticker_trigger_targets(&[memnite, lions]).unwrap();
    println!("TRACE sticker-grant|wolf|announced|{}", g.stack_size());
    g.move_from_battlefield(Two, memnite.id, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Savannah Lions");
    assert_eq!(g.player(Two).battlefield[0].card.name, "Spark Elemental");
    assert_eq!(g.player(Two).hand[0].name, "Memnite");
    println!(
        "TRACE sticker-grant|wolf|resolved|{}|{}|{}",
        g.player(Two).battlefield.len(),
        g.player(Two).graveyard.len(),
        g.player(Two).hand.len()
    );
    place(&mut g, wolf.id, "STK2");
    assert_eq!(g.stack_size(), 0);
    println!("TRACE sticker-grant|wolf|later-sticker|0");
}

#[test]
fn fight_aura_uses_name_length_and_preserves_a_queued_fight() {
    let mut g = game(
        "Ancestral Hot Dog Minotaur",
        &["Grizzly Bears"],
        Some("Fight the _____ Fight"),
        0,
    );
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Grizzly Bears"));
    let our_bear = permanent(&g, One, "Grizzly Bears");
    let their_bear = permanent(&g, Two, "Grizzly Bears");
    assert!(g.cast_without_paying(One, 0, their_bear.target()).is_err());
    g.cast_without_paying(One, 0, our_bear.target()).unwrap();
    g.resolve_top().unwrap();
    let aura = permanent(&g, One, "Fight the _____ Fight");
    let sticker = name_sticker(&g, aura, "STK1");
    g.resolve_sticker_entry(&[Some(sticker)], None).unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 4)));
    assert!(g.choose_sticker_trigger_targets(&[our_bear]).is_err());
    g.choose_sticker_trigger_targets(&[their_bear]).unwrap();
    println!("TRACE sticker-grant|fight|announced|4|{}", g.stack_size());
    let mut stolen = g.clone();
    stolen.add_card_to_zone(Two, PlayerZone::Hand, card("Control Magic"));
    stolen
        .cast_without_paying(Two, 0, our_bear.target())
        .unwrap();
    stolen.resolve_top().unwrap();
    assert!(stolen.player(One).battlefield.is_empty());
    assert_eq!(
        stolen.player(One).graveyard[0].name,
        "Fight the _____ Fight"
    );
    for zone in [Destination::Hand, Destination::Graveyard] {
        let mut removed = g.clone();
        removed.move_from_battlefield(One, aura.id, zone).unwrap();
        removed.resolve_top().unwrap();
        assert!(removed.player(One).battlefield.is_empty());
        assert!(removed.player(Two).battlefield.is_empty());
    }
    println!("TRACE sticker-grant|fight|aura-removed|0|0");
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].marked_damage(), 2);
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
    println!(
        "TRACE sticker-grant|fight|resolved|{}|{}",
        g.player(One).battlefield[0].marked_damage(),
        g.player(Two).graveyard.len()
    );
    place(&mut g, aura.id, "STK2");
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 4)));
    place(&mut g, aura.id, "STK3");
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 6)));
    println!("TRACE sticker-grant|fight|later-stickers|6|0");
}

#[test]
fn robo_pinata_announces_one_mode_when_it_dies() {
    let game = game(
        "Ancestral Hot Dog Minotaur",
        &["Robo-Piñata", "Grizzly Bears"],
        None,
        0,
    );
    let pinata = permanent(&game, One, "Robo-Piñata");
    let bear = permanent(&game, One, "Grizzly Bears");
    let mut bounced = game.clone();
    bounced
        .move_from_battlefield(One, pinata.id, Destination::Hand)
        .unwrap();
    assert_eq!(bounced.stack_size(), 0);
    println!("TRACE sticker-grant|pinata|bounced|0");

    let mut died = game;
    died.move_from_battlefield(One, pinata.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(died.stack_size(), 1);
    assert_eq!(died.player(One).tickets, 0);
    assert!(died.choose_triggered_modes(&[]).is_err());
    assert!(
        died.choose_triggered_modes(&[ModeChoice::untargeted(0), ModeChoice::untargeted(1)])
            .is_err()
    );
    let mut ticket_mode = died.clone();
    ticket_mode
        .choose_triggered_modes(&[ModeChoice::untargeted(0)])
        .unwrap();
    ticket_mode.resolve_top().unwrap();
    assert_eq!(ticket_mode.player(One).tickets, 2);
    assert!(
        ticket_mode.player(One).battlefield[0]
            .card
            .stickers()
            .is_empty()
    );
    assert_eq!(ticket_mode.stack_size(), 0);
    println!("TRACE sticker-grant|pinata|tickets|2|0|0");

    died.choose_triggered_modes(&[ModeChoice::untargeted(1)])
        .unwrap();
    let sticker = name_sticker(&died, bear, "STK1");
    died.resolve_triggered_sticker(Some(sticker)).unwrap();
    assert_eq!(died.player(One).tickets, 0);
    assert_eq!(died.player(One).battlefield[0].card.stickers().len(), 1);
    assert_eq!(died.stack_size(), 0);
    println!("TRACE sticker-grant|pinata|sticker|0|1|0");
}

#[test]
fn done_for_the_day_rechecks_its_trigger_and_sticker_conditions_separately() {
    for (name, board, removed, reward, expected) in [
        ("empty", &[][..], None, StickerReward::Neither, (0, 0, 0)),
        (
            "one-type",
            &["Park Bleater"][..],
            None,
            StickerReward::Token,
            (0, 1, 0),
        ),
        (
            "none-on-resolution",
            &["Park Bleater"][..],
            Some("Park Bleater"),
            StickerReward::Token,
            (0, 0, 0),
        ),
        (
            "two-on-resolution",
            &["Park Bleater", "Tusk and Whiskers", "Robo-Piñata"][..],
            Some("Robo-Piñata"),
            StickerReward::Ticket,
            (1, 0, 0),
        ),
        (
            "all-types",
            &["Park Bleater", "Tusk and Whiskers", "Robo-Piñata"][..],
            None,
            StickerReward::Neither,
            (0, 0, 1),
        ),
        (
            "default-ticket",
            &["Park Bleater"][..],
            None,
            StickerReward::Ticket,
            (1, 0, 0),
        ),
    ] {
        let board: Vec<_> = std::iter::once("Done for the Day")
            .chain(board.iter().copied())
            .collect();
        let mut g = game("Ancestral Hot Dog Minotaur", &board, None, 0);
        let done = permanent(&g, One, "Done for the Day");
        g.phase = Phase::Main2;
        g.advance().unwrap();
        assert_eq!(g.phase, Phase::End);
        let initial_stack = g.stack_size();
        if board.len() == 1 {
            assert_eq!(initial_stack, 0);
        } else {
            assert_eq!(initial_stack, 1);
            if let Some(removed) = removed {
                let target = permanent(&g, One, removed);
                g.move_from_battlefield(One, target.id, Destination::Hand)
                    .unwrap();
            }
            if name == "default-ticket" {
                g.resolve_top().unwrap();
            } else {
                let sticker = name_sticker(&g, done, "STK1");
                g.resolve_phase_sticker_reward(reward, Some(sticker))
                    .unwrap();
            }
        }
        let p = g.player(One);
        let tickets = p.tickets;
        let tokens = p
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Treasure"))
            .count();
        let stickers = p
            .battlefield
            .iter()
            .map(|b| b.card.stickers().len())
            .sum::<usize>();
        assert_eq!((tickets, tokens, stickers), expected, "{name}");
        assert_eq!(g.stack_size(), 0);
        println!(
            "TRACE sticker-grant|done-for-day|{name}|{initial_stack}|{tickets}|{tokens}|{stickers}"
        );
    }
}

#[test]
fn last_voyage_becomes_an_aura_and_links_the_creature_it_returns() {
    let voyage_name = "Last Voyage of the _____";
    let mut g = game("Ancestral Hot Dog Minotaur", &[], Some(voyage_name), 0);
    for (owner, name) in [(One, "Grizzly Bears"), (One, "Forest"), (Two, "Hill Giant")] {
        g.add_card_to_zone(owner, PlayerZone::Graveyard, card(name));
    }
    let bear = g.player(One).graveyard[0].graveyard_id.unwrap();
    let forest = g.player(One).graveyard[1].graveyard_id.unwrap();
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let voyage = permanent(&g, One, voyage_name);
    assert!(!g.player(One).battlefield[0].card.has_type("Aura"));
    let sticker = name_sticker(&g, voyage, "STK2");
    assert!(
        g.resolve_sticker_reanimation(Some(sticker), Some(forest))
            .is_err()
    );
    assert!(g.player(One).battlefield[0].card.stickers().is_empty());
    g.resolve_sticker_reanimation(Some(sticker), Some(bear))
        .unwrap();
    let p = g.player(One);
    assert!(p.battlefield[0].card.has_type("Aura"));
    assert_eq!(p.battlefield[1].card.name, "Grizzly Bears");
    assert_eq!(p.battlefield[1].power_toughness(), Some((4, 2)));
    assert_eq!(g.player(Two).graveyard[0].name, "Hill Giant");
    println!("TRACE sticker-grant|voyage|attached|4|1|{}", g.stack_size());

    g.move_from_battlefield(One, voyage.id, Destination::Hand)
        .unwrap();
    let hand = &g.player(One).hand[0];
    assert!(!hand.has_type("Aura"));
    assert!(hand.stickers().is_empty());
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
    assert_eq!(g.stack_size(), 1);
    println!(
        "TRACE sticker-grant|voyage|aura-left|2|0|{}",
        g.stack_size()
    );
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(
        g.player(One).graveyard.last().unwrap().name,
        "Grizzly Bears"
    );
    println!(
        "TRACE sticker-grant|voyage|sacrificed|0|2|{}",
        g.stack_size()
    );
}

#[test]
fn last_voyage_handles_a_missing_source_missing_creature_and_protection() {
    let voyage_name = "Last Voyage of the _____";
    for (case, candidate, remove_aura) in [
        ("source-left", Some("Grizzly Bears"), true),
        ("empty-graveyard", None, false),
        ("protection", Some("White Knight"), false),
        ("declined-sticker", Some("Grizzly Bears"), false),
    ] {
        let mut g = game("Ancestral Hot Dog Minotaur", &[], Some(voyage_name), 0);
        if let Some(name) = candidate {
            g.add_card_to_zone(One, PlayerZone::Graveyard, card(name));
        }
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
        let voyage = permanent(&g, One, voyage_name);
        if remove_aura {
            g.move_from_battlefield(One, voyage.id, Destination::Hand)
                .unwrap();
        }
        g.resolve_sticker_reanimation(None, None).unwrap();
        let p = g.player(One);
        let (auras, creatures) = (
            p.battlefield
                .iter()
                .filter(|b| b.card.has_type("Aura"))
                .count(),
            p.battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .count(),
        );
        assert_eq!(creatures, usize::from(candidate.is_some()), "{case}");
        assert_eq!(auras, usize::from(case == "declined-sticker"), "{case}");
        assert_eq!(g.stack_size(), 0, "{case}");
        if matches!(case, "source-left" | "protection") {
            println!(
                "DIVERGENCE sticker-grant|voyage-{case}|{auras}|{creatures}|{}",
                g.stack_size()
            );
        } else {
            println!(
                "TRACE sticker-grant|voyage|{case}|{auras}|{creatures}|{}",
                g.stack_size()
            );
        }
    }
}

#[test]
fn lineprancers_gets_tickets_then_requires_the_chosen_pair_to_block() {
    let mut g = game(
        "Ancestral Hot Dog Minotaur",
        &[
            "Grizzly Bears",
            "Hill Giant",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
        ],
        Some("Lineprancers"),
        0,
    );
    for defender in ["Silvercoat Lion", "Memnite"] {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card(defender));
    }
    let bear = permanent(&g, One, "Grizzly Bears");
    let lion = permanent(&g, Two, "Silvercoat Lion");
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).tickets, 0);
    let sticker = g
        .available_stickers(One, 2)
        .into_iter()
        .find(|(_, s)| s.slot == "STK9")
        .unwrap()
        .0;
    g.resolve_sticker_entry(
        &[Some(Placement {
            id: sticker,
            target: bear,
            position: 0,
        })],
        None,
    )
    .unwrap();
    assert_eq!(g.player(One).tickets, 0);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((1, 4)));
    println!("TRACE sticker-grant|lineprancers|entry|0|1|4");

    let source = permanent(&g, One, "Lineprancers");
    let play = |first, second| Play {
        source,
        ability: 0,
        targets: Targets::Two(first, second),
    };
    assert!(g.activate_board_ability(play(lion, bear)).is_err());
    assert!(g.activate_board_ability(play(source, lion)).is_err());
    assert!(
        g.activate_board_ability(play(permanent(&g, One, "Hill Giant"), lion))
            .is_err()
    );
    g.activate_board_ability(play(bear, lion)).unwrap();
    let mut changed_control = g.clone();
    changed_control.add_card_to_zone(One, PlayerZone::Hand, card("Control Magic"));
    changed_control
        .cast_without_paying(One, 0, lion.target())
        .unwrap();
    changed_control.resolve_top().unwrap();
    changed_control.resolve_top().unwrap();
    let control = permanent(&changed_control, One, "Control Magic");
    changed_control
        .move_from_battlefield(One, control.id, Destination::Hand)
        .unwrap();
    changed_control.phase = Phase::Combat;
    assert!(
        changed_control
            .combat_groups(&[Attack {
                attacker: 0,
                blockers: vec![]
            }])
            .is_ok()
    );
    g.resolve_top().unwrap();
    g.phase = Phase::Combat;
    let wrong = [
        Attack {
            attacker: 0,
            blockers: vec![1],
        },
        Attack {
            attacker: 1,
            blockers: vec![0],
        },
    ];
    let right = [
        Attack {
            attacker: 0,
            blockers: vec![0],
        },
        Attack {
            attacker: 1,
            blockers: vec![1],
        },
    ];
    assert!(g.clone().combat_groups(&wrong).is_err());
    assert!(g.clone().combat_groups(&right).is_ok());
    let selected = forge_native::duel::choose_block_groups(&g, One, &[0, 1]).unwrap();
    assert!(
        selected
            .iter()
            .any(|a| a.attacker == 0 && a.blockers.contains(&0))
    );
    println!("TRACE sticker-grant|lineprancers|block-choice|false|true");

    let mut expires = g.clone();
    expires.phase = Phase::End;
    expires.advance().unwrap();
    expires.active = One;
    expires.phase = Phase::Combat;
    assert!(expires.combat_groups(&wrong).is_ok());
}

#[test]
fn lineprancers_requires_a_second_blocker_only_when_menace_can_be_satisfied() {
    for (mode, helper) in [("alone", false), ("assisted", true)] {
        let mut g = game(
            "Ancestral Hot Dog Minotaur",
            &[
                "Lineprancers",
                "Boggart Brute",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
            ],
            None,
            0,
        );
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Silvercoat Lion"));
        if helper {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Memnite"));
        }
        let source = permanent(&g, One, "Lineprancers");
        let attacker = permanent(&g, One, "Boggart Brute");
        let blocker = permanent(&g, Two, "Silvercoat Lion");
        place(&mut g, attacker.id, "STK9");
        g.activate_board_ability(Play {
            source,
            ability: 0,
            targets: Targets::Two(attacker, blocker),
        })
        .unwrap();
        g.resolve_top().unwrap();
        g.phase = Phase::Combat;
        let passed = g
            .clone()
            .combat_groups(&[Attack {
                attacker: 1,
                blockers: vec![],
            }])
            .is_ok();
        assert_eq!(passed, !helper);
        if helper {
            let completed = forge_native::duel::choose_block_groups(&g, One, &[1]).unwrap();
            assert_eq!(completed[0].blockers.len(), 2);
            assert!(g.combat_groups(&completed).is_ok());
        }
        println!("TRACE sticker-grant|lineprancers|menace-{mode}|{passed}");
    }
}

#[test]
fn specific_blocking_requirements_follow_the_defending_player_at_a_table() {
    use forge_native::game::{CombatDefender, TableAttack, TableBlock};
    let mut players = vec![Player::default(); 3];
    let attacker = &mut players[One as usize];
    for name in [
        "Grizzly Bears",
        "Lineprancers",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
    ] {
        attacker.put_in_play(card(name));
        attacker.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    attacker.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(script("Ancestral Hot Dog Minotaur")).unwrap(),
        )],
        1,
    );
    for defender in [Two, Seat::Three] {
        players[defender as usize].put_in_play(card("Silvercoat Lion"));
    }
    let mut base = Game::before_table_play(players, One, &[None; 3]).unwrap();
    base.phase = Phase::Main1;
    let bear = permanent(&base, One, "Grizzly Bears");
    let source = permanent(&base, One, "Lineprancers");
    place(&mut base, bear.id, "STK9");
    for controller in [Two, Seat::Three] {
        let mut game = base.clone();
        let blocker = permanent(&game, controller, "Silvercoat Lion");
        game.activate_board_ability(Play {
            source,
            ability: 0,
            targets: Targets::Two(bear, blocker),
        })
        .unwrap();
        game.resolve_top().unwrap();
        game.advance().unwrap();
        game.declare_table_attackers(&[TableAttack {
            attacker: bear,
            defender: CombatDefender::Player(Two),
        }])
        .unwrap();
        if controller == Two {
            assert!(game.declare_table_blockers(&[]).is_err());
            game.declare_table_blockers(&[TableBlock {
                attacker: bear,
                blocker,
            }])
            .unwrap();
        } else {
            game.declare_table_blockers(&[]).unwrap();
        }
    }
}
