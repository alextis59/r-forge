use forge_native::{
    catalog::Catalog,
    duel::{main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
    },
    token::{TokenArt, TokenDb},
};
use std::{collections::HashSet, sync::OnceLock};
fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn game(board: &[&str], hand: Vec<Card<'static>>, defender: Player<'static>) -> Game<'static> {
    let mut p = Player::default();
    for name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand;
    let mut g = Game::new([p, defender]);
    g.advance().unwrap();
    g
}
#[test]
fn each_warrior_token_can_attack_a_different_defender_and_survives_its_source() {
    let mut defender = Player::default();
    defender.put_in_play(card("Jace Beleren"));
    let walker = defender.battlefield[0].id;
    let mut g = game(
        &["Najeela, the Blade-Blossom", "Doubling Season"],
        vec![],
        defender,
    );
    g.phase = Phase::Combat;
    let id = g.player(One).battlefield[0].id;
    g.declare_attacks_at(&[0], &[(0, walker)], |_| true)
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    assert!(g.resolve_attacking_tokens_at(&[None]).is_err());
    assert!(
        g.resolve_attacking_tokens_at(&[None, Some(u64::MAX)])
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).battlefield.len(), 1);
    g.resolve_attacking_tokens_at(&[Some(walker), None])
        .unwrap();
    assert!(
        g.player(One).battlefield[1..]
            .iter()
            .all(|b| b.is_attacking() && b.tapped && b.summoning_sick)
    );
    assert_eq!(g.stack_size(), 0);
    let assignments: Vec<_> = (1..=2)
        .map(|attacker| forge_native::game::Attack {
            attacker,
            blockers: vec![],
        })
        .collect();
    g.finish_declared_blocks(&assignments).unwrap();
    assert_eq!(g.player(Two).life, 19);
    assert_eq!(g.player(Two).battlefield[0].loyalty_counters, 2);
}

#[test]
fn the_trigger_controller_can_give_an_attacking_opponent_a_warrior() {
    let mut defender = Player::default();
    defender.put_in_play(card("Najeela, the Blade-Blossom"));
    let mut g = game(&["Elvish Warrior", "Grizzly Bears"], vec![], defender);
    g.phase = Phase::Combat;
    g.declare_attackers(&[0, 1], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    let mut declined = g.clone();
    declined.resolve_stack().unwrap();
    assert_eq!(declined.player(One).battlefield.len(), 2);
    g.resolve_optional_tokens(true).unwrap();
    assert_eq!(g.player(Two).battlefield.len(), 1);
    let token = &g.player(One).battlefield[2];
    assert!(token.card.is_token && token.card.has_type("Warrior") && token.is_attacking());
}

#[test]
fn opposing_and_other_creature_bonuses_follow_the_source_and_check_zero_toughness() {
    let mut defender = Player::default();
    defender.put_in_play(card("Elvish Warrior"));
    defender.put_in_play(card("Darksteel Myr"));
    let mut g = game(
        &[
            "Chief of the Edge",
            "Chief of the Scale",
            "Changeling Outcast",
        ],
        vec![card("Elesh Norn, Grand Cenobite")],
        defender,
    );
    g.check_state_effects();
    for (b, stats) in g
        .player(One)
        .battlefield
        .iter()
        .zip([(3, 3), (3, 3), (2, 2)])
    {
        assert_eq!(b.power_toughness(), Some(stats));
    }
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    g.check_state_effects();
    assert_eq!(g.player(Two).battlefield.len(), 1);
    assert_eq!(g.player(Two).graveyard[0].name, "Darksteel Myr");
    assert_eq!(
        g.player(Two).battlefield[0].signed_power_toughness(),
        Some((0, 1))
    );
    assert_eq!(g.player(One).battlefield[2].power_toughness(), Some((4, 4)));
    let source = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, source, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((2, 3)));
    assert_eq!(g.player(One).battlefield[2].power_toughness(), Some((2, 2)));
}

#[test]
fn extra_combats_are_queued_at_resolution_and_resume_main_two_after_the_last_one() {
    use forge_native::game::{
        board_ability::{Play, Targets},
        depths::PermanentRef,
    };
    let mut g = game(
        &[
            "Najeela, the Blade-Blossom",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        vec![],
        Player::default(),
    );
    let play = Play {
        source: PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        },
        ability: 0,
        targets: Targets::All,
    };
    assert!(g.activate_board_ability(play).is_err());
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    assert!(g.preferred_board_ability(One).is_none());
    g.activate_board_ability(play).unwrap();
    g.activate_board_ability(play).unwrap();
    g.resolve_stack().unwrap();
    let token = &g.player(One).battlefield[11];
    assert!(!token.tapped && token.has_haste() && token.keywords().trample);
    assert!(token.lifelink_instances() > 0);
    let blocks = |attackers: &[usize]| {
        attackers
            .iter()
            .map(|&attacker| forge_native::game::Attack {
                attacker,
                blockers: vec![],
            })
            .collect::<Vec<_>>()
    };
    g.finish_declared_blocks(&blocks(&[0, 11])).unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (24, 16));
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::Combat);
    assert!(!g.player(One).battlefield[11].is_attacking());
    g.combat(&[(0, None), (11, None)]).unwrap();
    assert_eq!(g.player(Two).life, 10);
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::Combat);
    g.combat(&[]).unwrap();
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::Main2);
    assert!(g.activate_board_ability(play).is_err());
    g.advance().unwrap();
    g.advance().unwrap();
    let token = &g.player(One).battlefield[11];
    assert!(!token.has_haste() && !token.keywords().trample && token.lifelink_instances() == 0);
}
#[test]
fn a_counter_stops_the_spell_and_an_entry_trigger_survives_its_source() {
    let mut other = Player::default();
    other.hand.push(card("Counterspell"));
    for _ in 0..2 {
        other.put_in_play(card("Island"));
    }
    let mut g = game(&["Plains", "Plains"], vec![card("Raise the Alarm")], other);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_with_responses().unwrap();
    assert!(g.player(One).battlefield.iter().all(|p| !p.card.is_token));
    assert_eq!(g.player(One).graveyard[0].name, "Raise the Alarm");

    let mut host = card("Goblin Instigator");
    host.edition = "GRN";
    let mut g = game(&["Mountain", "Mountain"], vec![host], Player::default());
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let id = g.player(One).battlefield.last().unwrap().id;
    assert_eq!(g.stack_size(), 1);
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    g.resolve_stack().unwrap();
    let token = g.player(One).battlefield.last().unwrap();
    assert!(token.card.is_token && token.summoning_sick && !token.tapped);
    assert_eq!(
        (token.card.name, token.card.edition, token.card.colors),
        ("Goblin Token", "GRN", 8)
    );
}
#[test]
fn trove_creates_one_spendable_treasure_on_its_controllers_end_step() {
    let mut g = game(
        &["Trove of Temptation"],
        vec![card("Shock")],
        Player::default(),
    );
    g.active = Two;
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 0);
    g.active = One;
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 1);
    let trove = g.player(One).battlefield[0].id;
    g.move_from_battlefield(One, trove, Destination::Graveyard)
        .unwrap();
    g.resolve_top().unwrap();
    let treasure = &g.player(One).battlefield[0];
    assert!(treasure.card.is_token && treasure.card.has_type("Treasure"));
    assert!(!treasure.tapped);
    g.cast_main(0, Target::Player(Two)).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(Two).life, 18);
    assert!(g.player(One).graveyard.iter().all(|c| !c.is_token));
}
#[test]
fn token_editions_are_pinned_within_a_game_and_independent_between_games() {
    let mut g = game(&[], vec![], Player::default());
    let get = |game: &mut Game<'static>, set| {
        game.token_prototype("w_1_1_soldier", set, One)
            .unwrap()
            .edition
    };
    assert_eq!(get(&mut g, "M15"), "M15");
    assert_eq!(get(&mut g.clone(), "M20"), "M15");
    assert_eq!(get(&mut g, "M20"), "M15");
    assert_eq!(get(&mut game(&[], vec![], Player::default()), "M20"), "M20");
}
#[test]
fn sacrifice_mana_works_while_sick_and_rolls_back_when_a_target_changes() {
    let mut g = game(
        &["Forest"; 4],
        vec![
            card("Call the Scions"),
            card("Darksteel Myr"),
            card("Giant Growth"),
        ],
        Player::default(),
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 6);
    assert_ne!(g.player(One).graveyard[0].cost.color_profile(), 0);
    assert_eq!(g.player(One).graveyard[0].colors, 0);
    // One Forest and two Scions can pay {3}. An invalid target from a payment callback refunds all three.
    assert!(
        g.try_ai_cast_observing_payment(
            CastFrom::Hand(0),
            |_| Target::None,
            |_, target| *target = Target::Spell(u64::MAX)
        )
        .is_err()
    );
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        3
    );
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        2
    );
    let before = g.clone();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 5);
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Darksteel Myr"
    );
    assert!(g.player(One).battlefield.iter().all(|b| !b.card.is_token));
    assert_eq!(g.player(One).graveyard.len(), 1);
    assert_eq!(before.player(One).battlefield.len(), 6);
}
#[test]
fn variable_cost_tokens_use_the_paid_value_and_receive_different_permanent_ids() {
    let mut g = game(
        &["Plains"; 4],
        vec![card("Secure the Wastes")],
        Player::default(),
    );
    g.cast_from_x(CastFrom::Hand(0), Target::None, 3).unwrap();
    g.resolve_stack().unwrap();
    let ids = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.has_type("Warrior"))
        .map(|b| b.id)
        .collect::<HashSet<_>>();
    assert_eq!(ids.len(), 3);
    for id in ids {
        g.move_from_battlefield(One, id, Destination::Graveyard)
            .unwrap();
    }
    assert_eq!(g.player(One).graveyard.len(), 1);
}
#[test]
fn activation_uses_spare_mana_even_when_the_token_source_is_summoning_sick() {
    let mut g = game(&["Forest"; 9], vec![card("Ant Queen")], Player::default());
    main_phase_with_limit(&mut g, Default::default(), usize::MAX).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Ant Queen");
    g.phase = forge_native::game::Phase::Main2;
    main_phase_with_limit(&mut g, Default::default(), usize::MAX).unwrap();
    let board = &g.player(One).battlefield;
    assert_eq!(
        board
            .iter()
            .filter(|p| p.card.has_type("Insect") && p.card.is_token)
            .count(),
        2
    );
    assert!(
        board
            .iter()
            .any(|p| p.card.name == "Ant Queen" && p.summoning_sick && !p.tapped)
    );
    assert_eq!(board.iter().filter(|p| p.tapped).count(), 9);
}
#[test]
fn a_host_print_overrides_filters_and_fallback_respects_restrictions_and_era() {
    let db = TokenDb::shared().unwrap();
    let id = "w_1_1_soldier";
    let allowed = |ed: &forge_native::printing::Edition| ["M15", "M20"].contains(&ed.code.as_str());
    let restrict = HashSet::from([format!("M15/{id}")]);
    let mut art = TokenArt {
        allowed: Some(&allowed),
        restricted: Some(&restrict),
        match_era: true,
    };
    let get = |set, rules: &TokenArt| db.get(id, set, None, rules, |_| 0).unwrap().edition;
    assert_eq!(get("M15", &art), "M15");
    assert_eq!(get("KTK", &art), "M20");
    art.restricted = None;
    assert_eq!(get("KTK", &art), "M15");
    assert!(db.get("missing_script", "M15", None, &art, |_| 0).is_none());
}

#[test]
fn tapped_spirits_and_temporary_power_survive_a_game_copy() {
    let mut g = game(
        &["Plains", "Swamp", "Forest"],
        vec![card("Shadow Summoning"), card("Giant Growth")],
        Player::default(),
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let spirits: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .collect();
    assert_eq!(spirits.len(), 2);
    assert!(
        spirits
            .iter()
            .all(|b| b.tapped && b.summoning_sick && b.card.keywords.flying)
    );
    let id = spirits[0].id;
    g.cast_main(
        0,
        Target::Creature {
            controller: One,
            id,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let strength = |g: &Game| {
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .unwrap()
            .power_toughness()
    };
    let copy = g.clone();
    assert_eq!(strength(&copy), Some((4, 4)));
    while g.active != Two {
        g.advance().unwrap();
    }
    assert_eq!(strength(&g), Some((1, 1)));
    assert_eq!(strength(&copy), Some((4, 4)));
    assert_eq!(g.phase, Phase::Upkeep);
}

#[test]
fn a_held_shroud_spell_protects_a_friendly_creature_through_resolution() {
    let mut defender = Player::default();
    defender.put_in_play(card("Bear Cub"));
    defender.put_in_play(card("Island"));
    defender.put_in_play(card("Island"));
    defender.hand.push(card("Mage's Guile"));
    let id = defender.battlefield[0].id;
    let mut g = game(&["Swamp"; 5], vec![card("Annihilate")], defender);
    let target = Target::Creature {
        controller: Two,
        id,
    };
    g.cast_main(0, target).unwrap();
    g.resolve_with_responses().unwrap();
    let bear = &g.player(Two).battlefield[0];
    assert_eq!(bear.card.name, "Bear Cub");
    assert!(!bear.targetable_creature());
    assert_eq!(g.player(Two).graveyard[0].name, "Mage's Guile");
    assert!(g.player(One).hand.is_empty());
    while g.active != Two {
        g.advance().unwrap();
    }
    assert!(g.player(Two).battlefield[0].targetable_creature());
}

#[test]
fn cycling_discards_and_pays_before_the_draw_resolves() {
    let mut p = Player::default();
    p.put_in_play(card("Island"));
    p.hand.push(card("Mage's Guile"));
    p.library.push(card("Hill Giant"));
    let mut g = Game::new([p, Player::default()]);
    assert!(g.cycle(Two, 0).is_err());
    g.cycle(One, 0).unwrap();
    assert!(g.player(One).hand.is_empty());
    assert!(g.player(One).battlefield[0].tapped);
    assert_eq!(g.player(One).graveyard[0].name, "Mage's Guile");
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Hill Giant");
}

#[test]
fn the_bundled_goblin_script_still_runs_without_an_installed_catalog() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("forge-offline-goblins-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("goblins.dck");
    std::fs::write(&path, "[Main]\n16 Mountain\n20 Krenko, Mob Boss\n4 Shock\n").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_forge-native"))
        .env("FORGE_HOME", dir.join("absent"))
        .arg(path)
        .arg(root.join("fixtures/decks/meadow.dck"))
        .args(["3", "42"])
        .arg(root.join("fixtures/cards/krenko_mob_boss.txt"))
        .output()
        .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("games=3 "));
}

#[test]
fn a_creature_watches_both_tokens_enter_and_its_triggers_survive_removal() {
    let mut g = game(
        &["Plains", "Plains", "Greenhouse Propagator"],
        vec![card("Raise the Alarm")],
        Player::default(),
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 2);
    let id = g.player(One).battlefield[2].id;
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 22);
}
#[test]
fn treasure_refunds_tap_and_sacrifice_together_after_a_rejected_cast() {
    let mut g = game(
        &["Mountain"; 5],
        vec![card("Rapacious Dragon"), card("Lightning Helix")],
        Player::default(),
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let mut observed = 0;
    assert!(
        g.try_ai_cast_observing_payment(
            CastFrom::Hand(0),
            |_| Two.into(),
            |b, target| {
                assert!(b.card.is_token && b.tapped);
                observed += 1;
                *target = Target::Spell(u64::MAX);
            }
        )
        .is_err()
    );
    assert_eq!(observed, 2);
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && !b.tapped)
            .count(),
        2
    );
    g.cast_main(0, Two).unwrap();
    g.resolve_stack().unwrap();
    assert!(!g.player(One).battlefield.iter().any(|b| b.card.is_token));
    assert_eq!((g.player(One).life, g.player(Two).life), (23, 17));
}

#[test]
fn goblin_shamans_create_treasure_when_declared_as_attackers() {
    let shaman = Game::new([Player::default(), Player::default()])
        .token_prototype("r_2_2_goblin_shaman_treasure", "NEO", One)
        .unwrap();
    let mut attacker = Player::default();
    for _ in 0..3 {
        attacker.put_in_play(shaman.clone());
    }
    let mut defender = Player::default();
    defender.put_in_play(card("Island"));
    defender.hand.push(card("Stifle"));
    let mut g = Game::new([attacker, defender]);
    g.phase = Phase::Combat;
    let ids = g.declare_attackers(&[0, 1], |_| false).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.move_from_battlefield(One, ids[0], Destination::Exile)
        .unwrap();
    let mut copy = g.simulation_copy(forge_native::game::SimulationKind::Standard, true);
    let trigger = g.abilities_on_stack().next().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    copy.resolve_stack().unwrap();
    for (board, expected) in [(g, 1), (copy, 2)] {
        let treasures: Vec<_> = board
            .player(One)
            .battlefield
            .iter()
            .filter(|p| p.card.has_type("Treasure"))
            .collect();
        assert_eq!(treasures.len(), expected);
        assert!(
            treasures
                .iter()
                .all(|p| p.card.is_token && !p.tapped && p.card.owner == Some(One))
        );
    }
}

#[test]
fn attack_energy_is_optional_and_the_heuristic_sees_the_new_power() {
    use forge_native::{duel::choose_attackers, game::Attack};
    let mut p = Player::default();
    p.put_in_play(card("Thriving Turtle"));
    p.energy = 2;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Combat;
    assert_eq!(choose_attackers(&g, One), [0]);
    let attack = [Attack {
        attacker: 0,
        blockers: vec![],
    }];
    let mut decline = g.clone();
    decline
        .combat_groups_paying_energy(&attack, |_| false)
        .unwrap();
    assert_eq!(
        (decline.player(One).energy, decline.player(Two).life),
        (2, 20)
    );
    g.combat_groups(&attack).unwrap();
    assert_eq!((g.player(One).energy, g.player(Two).life), (0, 19));
    assert_eq!(g.player(One).battlefield[0].plus_one_counters, 1);
}

#[test]
fn one_energy_payment_cannot_fund_two_attackers_and_hydra_uses_live_counters() {
    let mut p = Player::default();
    for name in ["Thriving Turtle", "Thriving Grubs", "Kalonian Hydra"] {
        p.put_in_play(card(name));
    }
    p.energy = 2;
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Combat;
    game.combat(&[(0, None), (1, None), (2, None)]).unwrap();
    let p = game.player(One);
    assert_eq!(p.energy, 0);
    assert_eq!(
        p.battlefield
            .iter()
            .map(|b| b.plus_one_counters)
            .collect::<Vec<_>>(),
        [2, 0, 8]
    );
    assert_eq!(game.player(Two).life, 8);
}

#[test]
fn wound_and_player_counters_use_different_replacement_scopes() {
    let mut p = Player::default();
    for name in [
        "Winding Constrictor",
        "Doubling Season",
        "Kitchen Finks",
        "Island",
    ] {
        p.put_in_play(card(name));
    }
    p.hand.push(card("Thriving Turtle"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).energy, 3);
    let id = g.player(One).battlefield[2].id;
    g.move_from_battlefield(One, id, Destination::Graveyard)
        .unwrap();
    g.resolve_stack().unwrap();
    // The Finks returns with (1+1)*2 minus counters, dies to zero toughness,
    // and its enter trigger still gains life.
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Kitchen Finks")
    );
    assert_eq!(g.player(One).life, 22);
}

#[test]
fn opposing_replacements_apply_to_the_token_controller_and_not_to_the_spell_caster() {
    let mut q = Player::default();
    q.put_in_play(card("Parallel Lives"));
    q.put_in_play(card("Primal Vigor"));
    let mut g = game(
        &["Forest", "Forest", "Forest"],
        vec![card("Call the Scions")],
        q,
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        4
    );
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        0
    );
}

fn ever_after_board() -> (Game<'static>, Target) {
    let mut p = Player::default();
    let mut q = Player::default();
    p.put_in_play(card("Grumgully, the Generous"));
    for _ in 0..6 {
        p.put_in_play(card("Swamp"));
    }
    p.graveyard
        .extend([card("Corpsejack Menace"), card("Conclave Mentor")]);
    p.hand.push(card("Ever After"));
    q.hand.push(card("Cremate"));
    q.put_in_play(card("Swamp"));
    q.library.push(card("Forest"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let graveyard = &g.player(One).graveyard;
    let target = Target::Graveyard {
        owner: One,
        first: graveyard[0].graveyard_id.unwrap(),
        second: graveyard[1].graveyard_id,
    };
    (g, target)
}

#[test]
fn reanimated_permanents_gain_black_and_zombie_until_they_leave_play() {
    let (mut g, targets) = ever_after_board();
    let printed = card("Conclave Mentor").colors;
    g.cast_main(0, targets).unwrap();
    g.resolve_stack().unwrap();
    let p = g.player(One);
    assert_eq!(p.library.first().unwrap().name, "Ever After");
    let mentor = p
        .battlefield
        .iter()
        .find(|b| b.card.name == "Conclave Mentor")
        .unwrap();
    assert!(mentor.card.has_type("Zombie") && mentor.card.has_type("Centaur"));
    assert_eq!(mentor.card.colors, printed | 4);
    assert_eq!(mentor.power_toughness(), Some((3, 3)));
    let id = mentor.id;
    g.move_from_battlefield(One, id, Destination::Graveyard)
        .unwrap();
    g.resolve_stack().unwrap();
    let p = g.player(One);
    assert_eq!(p.life, 23);
    assert_eq!(p.graveyard[0].colors, printed);
    assert!(!p.graveyard[0].has_type("Zombie"));
}

#[test]
fn graveyard_responses_recheck_each_chosen_object_on_resolution() {
    let (mut g, targets) = ever_after_board();
    let Target::Graveyard { first, .. } = targets else {
        unreachable!()
    };
    assert!(
        g.cast_main(
            0,
            Target::Graveyard {
                owner: One,
                first,
                second: Some(first)
            }
        )
        .is_err()
    );
    let mut all_illegal = g.clone();
    let single = Target::Graveyard {
        owner: One,
        first,
        second: None,
    };
    all_illegal.cast_main(0, single).unwrap();
    all_illegal
        .cast_with_priority(Two, CastFrom::Hand(0), single, 0)
        .unwrap();
    all_illegal.resolve_stack().unwrap();
    assert!(all_illegal.player(One).library.is_empty());
    assert_eq!(
        all_illegal.player(One).graveyard.last().unwrap().name,
        "Ever After"
    );
    g.cast_main(0, targets).unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Corpsejack Menace");
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Conclave Mentor"
    );
    assert_eq!(g.player(One).library.first().unwrap().name, "Ever After");
    assert_eq!(g.player(Two).hand[0].name, "Forest");
}

#[test]
fn reanimation_can_choose_zero_targets_and_rejects_ineligible_graveyard_cards() {
    let (mut g, _) = ever_after_board();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard.len(), 2);
    assert_eq!(g.player(One).library[0].name, "Ever After");
    let mut p = Player::default();
    p.put_in_play(card("Swamp"));
    p.hand.push(card("Unearth"));
    p.graveyard.extend([
        card("Corpsejack Menace"),
        card("Forest"),
        card("Thriving Turtle"),
    ]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    let grave_ids: Vec<_> = g
        .player(One)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    for &first in &grave_ids[..2] {
        assert!(
            g.cast_main(
                0,
                Target::Graveyard {
                    owner: One,
                    first,
                    second: None
                }
            )
            .is_err()
        );
    }
    g.cast_main(
        0,
        Target::Graveyard {
            owner: One,
            first: grave_ids[2],
            second: None,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).energy, 2);
}

#[test]
fn proliferate_selects_recipients_once_and_updates_each_existing_kind() {
    use forge_native::game::CounterRecipient;
    let mut p = Player::default();
    for name in [
        "Karn's Bastion",
        "Wastes",
        "Wastes",
        "Wastes",
        "Wastes",
        "Winding Constrictor",
        "Runeclaw Bear",
    ] {
        p.put_in_play(card(name));
    }
    p.energy = 3;
    p.experience = 2;
    p.poison = 1;
    p.battlefield[6].plus_one_counters = 1;
    p.battlefield[6].charge_counters = 3;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    let host = g.player(One).battlefield[0].id;
    let bear = CounterRecipient::Permanent {
        controller: One,
        id: g.player(One).battlefield[6].id,
    };
    let selection = [CounterRecipient::Player(One), bear];
    g.activate_proliferate(One, host).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        5
    );
    assert!(g.resolve_proliferate_selection(&[bear, bear]).is_err());
    assert!(
        g.resolve_proliferate_selection(&[bear, CounterRecipient::Player(Two)])
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).battlefield[6].plus_one_counters, 1);
    g.move_from_battlefield(One, host, Destination::Graveyard)
        .unwrap();
    g.resolve_proliferate_selection(&selection).unwrap();
    let p = g.player(One);
    assert_eq!((p.energy, p.poison), (5, 3));
    assert_eq!(p.experience, 4);
    let b = p.battlefield.last().unwrap();
    assert_eq!(
        (b.plus_one_counters, b.charge_counters, b.minus_one_counters),
        (3, 5, 0)
    );
}

#[test]
fn toxic_combat_and_proliferate_win_through_poison_before_life_runs_out() {
    let mut p = Player::default();
    for name in [
        "Karn's Bastion",
        "Wastes",
        "Wastes",
        "Wastes",
        "Wastes",
        "Bilious Skulldweller",
    ] {
        p.put_in_play(card(name));
    }
    let mut q = Player::default();
    q.poison = 8;
    q.put_in_play(card("Runeclaw Bear"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Combat;
    let mut blocked = g.clone();
    blocked.combat(&[(5, Some(0))]).unwrap();
    assert_eq!(blocked.player(Two).poison, 8);
    g.combat(&[(5, None)]).unwrap();
    assert_eq!((g.player(Two).poison, g.player(Two).life), (9, 19));
    g.advance().unwrap();
    main_phase_with_limit(&mut g, Default::default(), 8).unwrap();
    assert_eq!(g.outcome, forge_native::game::Outcome::Win(One));
    assert_eq!(g.player(Two).poison, 10);
    assert_eq!(g.player(Two).life, 19);
}

#[test]
fn proliferate_spell_chooses_at_resolution_and_poison_spell_does_all_linked_effects() {
    let mut p = Player::default();
    for _ in 0..4 {
        p.put_in_play(card("Island"));
    }
    p.energy = 1;
    p.hand
        .extend([card("Prologue to Phyresis"), card("Contentious Plan")]);
    p.library.extend([card("Forest"), card("Forest")]);
    let mut q = Player::default();
    q.put_in_play(card("Winding Constrictor"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).poison, 2);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).energy, g.player(Two).poison), (2, 4));
    assert_eq!(g.player(One).hand.len(), 2);
    assert!(g.player(One).library.is_empty());
}

#[test]
fn the_proliferating_land_cannot_pay_its_own_tap_cost_twice() {
    let mut p = Player::default();
    for name in ["Karn's Bastion", "Wastes", "Wastes", "Wastes"] {
        p.put_in_play(card(name));
    }
    let mut q = Player::default();
    q.poison = 9;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let host = g.player(One).battlefield[0].id;
    assert!(!g.wants_to_proliferate(One, host));
    assert!(g.activate_proliferate(One, host).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn infect_and_toxic_aggregate_at_the_player_before_replacements() {
    let mut p = Player::default();
    for name in ["Glistener Elf", "Bilious Skulldweller"] {
        p.put_in_play(card(name));
    }
    let mut q = Player::default();
    q.put_in_play(card("Winding Constrictor"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Combat;
    g.combat(&[(0, None), (1, None)]).unwrap();
    assert_eq!((g.player(Two).life, g.player(Two).poison), (19, 3));
}
#[test]
fn combat_wither_counters_apply_after_damage_and_enable_effect_only_replacements() {
    for (board, expected) in [
        (vec![], 2),
        (vec!["Doubling Season"], 2),
        (vec!["Doubling Season", "Winding Constrictor"], 6),
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Sickle Ripper"));
        let mut q = Player::default();
        for name in board {
            q.put_in_play(card(name));
        }
        let blocker = q.battlefield.len();
        q.put_in_play(card("Wall of Stone"));
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        g.combat(&[(0, Some(blocker))]).unwrap();
        let wall = &g.player(Two).battlefield[blocker];
        assert_eq!(
            (wall.minus_one_counters, wall.marked_damage()),
            (expected, 0)
        );
    }
    let mut q = Player::default();
    q.put_in_play(card("Darksteel Myr"));
    let mut g = game(&["Glistener Elf"], vec![], q);
    g.phase = Phase::Combat;
    g.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Darksteel Myr");
}

#[test]
fn amass_selects_one_army_on_resolution_and_preserves_a_failed_choice() {
    let board = [
        "Anointed Procession",
        "Glorious Anthem",
        "Changeling Outcast",
        "Island",
        "Island",
        "Island",
        "Island",
    ];
    let mut existing = game(&board, vec![card("Relentless Advance")], Player::default());
    existing.cast_main(0, Target::None).unwrap();
    assert!(existing.resolve_amass(1).is_err());
    assert_eq!(existing.stack_size(), 1);
    existing.resolve_amass(0).unwrap();
    let army = existing
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.has_type("Army"))
        .unwrap();
    assert_eq!(army.plus_one_counters, 3);
    assert!(!army.card.is_token);

    let mut fresh = game(
        &[
            "Anointed Procession",
            "Glorious Anthem",
            "Woodland Champion",
            "Island",
            "Island",
            "Island",
            "Island",
        ],
        vec![card("Relentless Advance")],
        Player::default(),
    );
    fresh.cast_main(0, Target::None).unwrap();
    assert!(fresh.resolve_amass(2).is_err());
    assert_eq!(fresh.stack_size(), 1);
    assert!(
        !fresh
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.card.is_token)
    );
    fresh.resolve_amass(1).unwrap();
    assert_eq!(
        fresh
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .map(|b| b.plus_one_counters)
            .collect::<Vec<_>>(),
        vec![0, 3]
    );
    assert_eq!(fresh.stack_size(), 1);
    fresh.resolve_top().unwrap();
    assert_eq!(
        fresh
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Woodland Champion")
            .unwrap()
            .plus_one_counters,
        2
    );
}

#[test]
fn a_new_army_subtype_survives_control_changes_and_does_not_copy() {
    use forge_native::game::depths::PermanentRef;
    let mut board = vec!["Glorious Anthem", "Mountain", "Mountain"];
    board.extend(["Island"; 8]);
    let mut other = Player::default();
    other.put_in_play(card("Badlands"));
    other.put_in_play(card("Mountain"));
    other.put_in_play(card("Mountain"));
    other.hand.push(card("Act of Treason"));
    other.put_in_play(card("Vedalken Orrery"));
    let mut g = game(
        &board,
        ["Goblin-town Flunkies", "Relentless Advance", "Clone"]
            .map(card)
            .to_vec(),
        other,
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let army = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.is_token)
        .unwrap();
    assert!(army.card.has_type("Zombie") && army.card.has_type("Goblin"));
    let id = army.id;
    assert_eq!(
        g.player(One)
            .command_zone
            .iter()
            .filter(|c| c.name == "Amass Effect")
            .count(),
        1
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_clone(Some(PermanentRef {
        controller: One,
        id,
    }))
    .unwrap();
    let copy = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.has_type("Army") && b.id != id)
        .unwrap();
    assert!(copy.card.has_type("Goblin"));
    assert!(!copy.card.has_type("Zombie"));
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Creature {
            controller: One,
            id,
        },
        0,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let stolen = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.is_token)
        .unwrap();
    assert!(stolen.card.has_type("Zombie"));
    let id = stolen.id;
    g.move_from_battlefield(Two, id, Destination::Exile)
        .unwrap();
    assert!(
        !g.player(One)
            .command_zone
            .iter()
            .any(|c| c.name == "Amass Effect")
    );
}

#[test]
fn proliferating_two_humans_causes_one_draw_and_a_copy_remembers_the_limit() {
    use forge_native::game::{CounterRecipient, SimulationKind};
    let mut p = Player::default();
    for n in [
        "Cloaked Cadet",
        "Elite Vanguard",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
        "Karn's Bastion",
        "Forest",
    ] {
        p.put_in_play(card(n));
    }
    p.library = vec![card("Plains"); 4];
    p.hand.push(card("Battlegrowth"));
    p.battlefield[0].plus_one_counters = 1;
    p.battlefield[1].plus_one_counters = 2;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let ids = [0, 1].map(|i| g.player(One).battlefield[i].id);
    let source = g.player(One).battlefield[6].id;
    let recipients = ids.map(|id| CounterRecipient::Permanent {
        controller: One,
        id,
    });
    g.activate_proliferate(One, source).unwrap();
    g.resolve_proliferate_selection(&recipients).unwrap();
    assert_eq!(g.stack_size(), 1);
    let mut copied = g.simulation_copy(SimulationKind::Standard, true);
    for game in [&mut g, &mut copied] {
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).hand.len(), 2);
        game.cast_main(
            0,
            Target::Creature {
                controller: One,
                id: ids[1],
            },
        )
        .unwrap();
        game.resolve_top().unwrap();
        assert_eq!(game.stack_size(), 0);
        assert_eq!(game.player(One).battlefield[1].plus_one_counters, 4);
        assert_eq!(game.player(One).library.len(), 3);
    }
}

#[test]
fn a_spell_can_create_several_token_kinds_in_one_resolution() {
    let mut g = game(
        &[
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Doubling Season",
            "Impact Tremors",
        ],
        vec![card("Bestial Menace")],
        Player::default(),
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let tokens = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .collect::<Vec<_>>();
    let mut creatures = tokens
        .iter()
        .map(|b| (b.card.name, b.power_toughness().unwrap()))
        .collect::<Vec<_>>();
    creatures.sort();
    assert_eq!(
        creatures,
        vec![
            ("Elephant Token", (3, 3)),
            ("Elephant Token", (3, 3)),
            ("Snake Token", (1, 1)),
            ("Snake Token", (1, 1)),
            ("Wolf Token", (2, 2)),
            ("Wolf Token", (2, 2))
        ]
    );
    assert_eq!(
        tokens
            .iter()
            .map(|b| b.card.game_id.unwrap())
            .collect::<HashSet<_>>()
            .len(),
        6
    );
    assert_eq!(g.stack_size(), 6);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 14);
}

#[test]
fn validation_checks_every_token_script_in_a_list() {
    let script = "Name:Token Test\nManaCost:1 G\nTypes:Sorcery\nA:SP$ Token | TokenScript$ g_1_1_snake,missing_second_token\nOracle:Create two tokens.";
    assert!(
        parse_card(script)
            .unwrap_err()
            .contains("missing_second_token")
    );
}

#[test]
fn tokens_are_created_on_cast_even_when_the_spell_is_countered_and_copies_do_not_trigger_them() {
    let count = |g: &Game, seat| {
        g.player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count()
    };
    let mut defender = Player::default();
    defender.hand.push(card("Counterspell"));
    let mut g = game(
        &["Young Pyromancer", "Talrand, Sky Summoner"],
        vec![card("Shock"), card("Twincast"), card("Grizzly Bears")],
        defender,
    );
    g.cast_without_paying(One, 2, Target::None).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    g.cast_without_paying(One, 0, Target::Player(Two)).unwrap();
    assert_eq!(g.stack_size(), 3);
    while g.stack_size() > 1 {
        g.resolve_top().unwrap();
    }
    let shock = g.stack_targets().next().unwrap().1;
    let mut countered = g.clone();
    countered.cast_without_paying(Two, 0, shock).unwrap();
    countered.resolve_stack().unwrap();
    assert_eq!(
        (
            count(&countered, One),
            count(&countered, Two),
            countered.player(Two).life
        ),
        (2, 0, 20)
    );
    g.cast_without_paying(One, 0, shock).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((count(&g, One), g.player(Two).life), (4, 16));
}
