use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, CombatDefender, Game, Phase, Player, Seat,
        Seat::{Four, One, Three, Two},
        TableAttack, TableBlock, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
    sticker::Sheet,
};
use std::sync::{Arc, OnceLock};

fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| Catalog::installed().unwrap())
}

fn card(name: &str) -> Card<'static> {
    parse_card(catalog().get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(own: &[&str], other: &[&str], sheet: &str, owner: Seat) -> Game<'static> {
    let [mut p, mut q] = [own, other].map(|board| {
        let mut player = Player::default();
        for name in board {
            player.put_in_play(card(name));
        }
        player
    });
    let player = if owner == One { &mut p } else { &mut q };
    player.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(catalog().get(sheet).unwrap()).unwrap(),
        )],
        1,
    );
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    game
}

fn permanent(g: &Game, seat: Seat, index: usize) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: g.player(seat).battlefield[index].id,
    }
}

fn apply(g: &mut Game<'static>, owner: Seat, index: usize, slot: &str) {
    let id = g
        .available_stickers(owner, u16::MAX)
        .into_iter()
        .find(|(_, sticker)| sticker.slot == slot)
        .unwrap()
        .0;
    g.place_sticker(owner, id, permanent(g, owner, index), 0, true)
        .unwrap();
}

fn stats(g: &Game, seat: Seat, index: usize) -> (u16, u16) {
    g.player(seat).battlefield[index].power_toughness().unwrap()
}

fn cast_free(g: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let index = g.player(seat).hand.len();
    g.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    g.cast_without_paying(seat, index, target).unwrap();
}

fn blocks(attacker: usize, blockers: &[usize]) -> Attack {
    Attack {
        attacker,
        blockers: blockers.to_vec(),
    }
}

#[test]
fn ward_sticker_checks_activation_time_and_allows_payment() {
    for pay in [false, true] {
        let mut g = fixture(
            &["Mountain"; 3],
            &["Grizzly Bears"],
            "Squishy Sphinx Ninja",
            Two,
        );
        apply(&mut g, Two, 0, "STK7");
        let ward = g.player(Two).battlefield[0]
            .ward_costs()
            .collect::<Vec<_>>();
        assert_eq!(ward.len(), 1);
        assert_eq!(ward[0].mana, 2);
        g.add_card_to_zone(One, PlayerZone::Hand, card("Shock"));
        g.cast_main(0, permanent(&g, Two, 0).target()).unwrap();
        assert_eq!(g.stack_size(), 2);
        g.resolve_ward(pay.then_some(&[][..])).unwrap();
        g.resolve_stack().unwrap();
        let creatures = g.player(Two).battlefield.len();
        assert_eq!(creatures, usize::from(!pay));
        println!("TRACE sticker-trait|ward-{pay}|{creatures}");
    }

    let mut g = fixture(
        &["Mountain"; 3],
        &["Grizzly Bears"],
        "Squishy Sphinx Ninja",
        Two,
    );
    apply(&mut g, Two, 0, "STK7");
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Humility"));
    g.check_state_effects();
    assert_eq!(g.player(Two).battlefield[0].ward_costs().count(), 0);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Shock"));
    g.cast_main(0, permanent(&g, Two, 0).target()).unwrap();
    assert_eq!(g.stack_size(), 1);
}

#[test]
fn heroic_sticker_triggers_on_the_cast_and_resolves_independently() {
    let mut g = fixture(
        &["Grizzly Bears", "Forest", "Island", "Island"],
        &[],
        "Weird Angel Flame",
        One,
    );
    apply(&mut g, One, 0, "STK7");
    g.add_card_to_zone(One, PlayerZone::Hand, card("Giant Growth"));
    g.cast_main(0, permanent(&g, One, 0).target()).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    let body = &g.player(One).battlefield[0];
    assert_eq!(body.plus_one_counters, 2);
    assert_eq!(stats(&g, One, 0), (4, 4));
    g.add_card_to_zone(One, PlayerZone::Hand, card("Twincast"));
    let original = g.top_spell_id().unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), Target::Spell(original), 0)
        .unwrap();
    g.resolve_copy_spell(permanent(&g, One, 0).target())
        .unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    assert_eq!(stats(&g, One, 0), (10, 10));
    println!(
        "TRACE sticker-trait|heroic|{}",
        g.player(One).battlefield[0].plus_one_counters
    );
}

#[test]
fn sticker_static_effects_follow_threshold_and_hellbent() {
    let mut g = fixture(&["Grizzly Bears"], &[], "Trained Blessed Mind", One);
    apply(&mut g, One, 0, "STK8");
    for count in 0..=7 {
        let body = &g.player(One).battlefield[0];
        assert_eq!(body.keywords().trample, count == 7);
        assert_eq!(stats(&g, One, 0), if count == 7 { (6, 2) } else { (2, 2) });
        if count == 6 || count == 7 {
            println!(
                "TRACE sticker-trait|threshold-{count}|{}|{}",
                stats(&g, One, 0).0,
                body.keywords().trample
            );
        }
        if count != 7 {
            g.add_card_to_zone(One, PlayerZone::Graveyard, card("Island"));
            g.check_state_effects();
        }
    }
    let mut g = fixture(&["Grizzly Bears"], &[], "Vampire Champion Fury", One);
    apply(&mut g, One, 0, "STK7");
    assert_eq!(stats(&g, One, 0), (5, 5));
    println!("TRACE sticker-trait|hellbent-empty|{}", stats(&g, One, 0).0);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
    g.check_state_effects();
    assert_eq!(stats(&g, One, 0), (2, 2));
    println!("TRACE sticker-trait|hellbent-card|{}", stats(&g, One, 0).0);
    g.play_land(0).unwrap();
    assert_eq!(stats(&g, One, 0), (5, 5));
}

#[test]
fn entry_stickers_trigger_for_the_correct_permanents() {
    let mut g = fixture(&["Grizzly Bears"], &[], "Werewolf Lightning Mage", One);
    apply(&mut g, One, 0, "STK7");
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Forest"));
    assert_eq!(g.stack_size(), 0);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
    g.play_land(0).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(stats(&g, One, 0), (3, 3));
    println!(
        "TRACE sticker-trait|landfall|{}",
        g.player(One).battlefield[0].plus_one_counters
    );

    let mut g = fixture(
        &["Grizzly Bears", "Forest", "Forest"],
        &[],
        "Familiar Beeble Mascot",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    g.add_card_to_zone(One, PlayerZone::Hand, card("Grizzly Bears"));
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    let powers = (stats(&g, One, 0).0, stats(&g, One, 3).0);
    assert_eq!(powers, (3, 3));
    println!("TRACE sticker-trait|entry-pump|{}|{}", powers.0, powers.1);

    let mut g = fixture(
        &["Grizzly Bears", "Forest", "Forest"],
        &[],
        "Geek Lotus Warrior",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    g.add_card_to_zone(One, PlayerZone::Hand, card("Grizzly Bears"));
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g.choose_entry_damage_target(Target::Player(Two)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
    println!("TRACE sticker-trait|entry-damage|{}", g.player(Two).life);
}

#[test]
fn attack_stickers_resolve_with_live_combatants_and_targets() {
    let mut g = fixture(
        &["Grizzly Bears"; 3],
        &[],
        "Space Fungus Snickerdoodle",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    g.phase = Phase::Combat;
    g.declare_attackers(&[0, 1], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    let (a, b, bench) = (
        stats(&g, One, 0).0,
        stats(&g, One, 1).0,
        stats(&g, One, 2).0,
    );
    assert_eq!((a, b, bench), (2, 3, 2));
    println!("TRACE sticker-trait|battle-cry|{a}|{b}|{bench}");

    let mut g = fixture(
        &["Grizzly Bears", "Forest"],
        &[],
        "Familiar Beeble Mascot",
        One,
    );
    apply(&mut g, One, 0, "STK7");
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.choose_triggered_tap_targets(&[permanent(&g, One, 0)])
        .unwrap();
    g.resolve_stack().unwrap();
    let tapped = g.player(One).battlefield[0].tapped;
    assert!(!tapped);
    println!("TRACE sticker-trait|attack-untap|{tapped}");
}

#[test]
fn bushido_triggers_once_and_a_blocker_shrinks_before_damage() {
    for (sheet, slot, bushido) in [
        ("Slimy Burrito Illusion", "STK7", true),
        ("Werewolf Lightning Mage", "STK8", false),
    ] {
        let mut g = fixture(
            &["Grizzly Bears"],
            &["Hill Giant", "Grizzly Bears"],
            sheet,
            One,
        );
        apply(&mut g, One, 0, slot);
        g.phase = Phase::Combat;
        g.begin_attacks(&[0], |_| true).unwrap();
        g.declare_blocks_with_priority(&[Attack {
            attacker: 0,
            blockers: vec![0, 1],
        }])
        .unwrap();
        assert_eq!(g.stack_size(), if bushido { 1 } else { 2 });
        g.resolve_stack().unwrap();
        let defenders = g.player(Two).battlefield.len();
        let power = stats(&g, One, 0).0;
        assert_eq!((power, defenders), if bushido { (4, 2) } else { (2, 0) });
        println!("TRACE sticker-trait|blocked-{bushido}|{power}|{defenders}");
    }

    let mut g = fixture(
        &["Grizzly Bears"],
        &["Grizzly Bears"],
        "Slimy Burrito Illusion",
        Two,
    );
    apply(&mut g, Two, 0, "STK7");
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    g.declare_blocks_with_priority(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(stats(&g, Two, 0), (4, 4));
}

#[test]
fn mentor_rechecks_power_and_uses_the_departed_mentors_last_power() {
    let mut g = fixture(
        &["Hill Giant", "Grizzly Bears", "Hill Giant"],
        &[],
        "Goblin Coward Parade",
        One,
    );
    apply(&mut g, One, 0, "STK7");
    g.phase = Phase::Combat;
    g.declare_attackers(&[0, 1, 2], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(
        g.choose_triggered_combat_target(permanent(&g, One, 2))
            .is_err()
    );
    g.choose_triggered_combat_target(permanent(&g, One, 1))
        .unwrap();
    for (mode, spell) in [
        ("ordinary", None),
        ("equal-or-higher", Some("Giant Growth")),
        ("departed", Some("Murder")),
    ] {
        let mut game = g.clone();
        if let Some(spell) = spell {
            let target = permanent(&game, One, usize::from(spell != "Murder")).target();
            cast_free(&mut game, One, spell, target);
        }
        game.resolve_stack().unwrap();
        let trainee = game
            .player(One)
            .battlefield
            .iter()
            .find(|body| body.card.name == "Grizzly Bears")
            .unwrap();
        assert_eq!(
            trainee.plus_one_counters,
            u16::from(mode != "equal-or-higher")
        );
        println!(
            "TRACE sticker-combat|mentor-{mode}|{}",
            trainee.plus_one_counters
        );
    }
}

#[test]
fn provoke_untaps_the_target_and_requires_its_block_for_one_combat() {
    let mut g = fixture(
        &["Sentinel Spider"],
        &["Llanowar Elves", "Hill Giant"],
        "Squishy Sphinx Ninja",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    g.activate_mana(Two, permanent(&g, Two, 0).id, Color::Green, None)
        .unwrap();
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true).unwrap();
    g.choose_triggered_combat_target(permanent(&g, Two, 0))
        .unwrap();
    for accept in [false, true] {
        let mut game = g.clone();
        game.resolve_optional_permanent_trigger(accept).unwrap();
        let tapped = game.player(Two).battlefield[0].tapped;
        let blank = game
            .clone()
            .declare_blocks_with_priority(&[blocks(0, &[])])
            .is_ok();
        assert_eq!((tapped, blank), (!accept, !accept));
        if accept {
            assert!(
                game.clone()
                    .declare_blocks_with_priority(&[blocks(0, &[1])])
                    .is_err()
            );
            game.clone()
                .declare_blocks_with_priority(&[blocks(0, &[0])])
                .unwrap();
            game.phase = Phase::CombatEnd;
            game.advance().unwrap();
            game.phase = Phase::Main1;
            game.advance().unwrap();
            game.declare_attackers(&[0], |_| true).unwrap();
            game.resolve_optional_permanent_trigger(false).unwrap();
            game.declare_blocks_with_priority(&[blocks(0, &[])])
                .unwrap();
        }
        println!("TRACE sticker-combat|provoke-{accept}|{tapped}|{blank}");
    }
}

#[test]
fn bolster_is_a_choice_on_resolution_among_creatures_with_least_toughness() {
    let mut g = fixture(
        &["Grizzly Bears", "Llanowar Elves", "Savannah Lions"],
        &[],
        "Unsanctioned Ancient Juggler",
        One,
    );
    apply(&mut g, One, 0, "STK7");
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(
        g.bolster_choices(One),
        [permanent(&g, One, 1), permanent(&g, One, 2)]
    );
    assert!(
        g.resolve_top_choosing_bolster(permanent(&g, One, 0))
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_choosing_bolster(permanent(&g, One, 2))
        .unwrap();
    assert_eq!(stats(&g, One, 2), (3, 2));
    println!(
        "TRACE sticker-combat|bolster|{}|{}",
        stats(&g, One, 1).1,
        stats(&g, One, 2).1
    );
}

#[test]
fn type_count_pump_includes_artifact_and_subtype_and_skips_brushwaggs() {
    for (name, brushwagg) in [("Ornithopter", false), ("Almighty Brushwagg", true)] {
        let mut g = fixture(&[name], &[], "Unique Charmed Pants", One);
        apply(&mut g, One, 0, "STK8");
        let base = stats(&g, One, 0).0;
        g.phase = Phase::Combat;
        g.declare_attackers(&[0], |_| true).unwrap();
        assert_eq!(g.stack_size(), usize::from(!brushwagg));
        g.resolve_stack().unwrap();
        let gain = stats(&g, One, 0).0 - base;
        assert_eq!(gain, if brushwagg { 0 } else { 3 });
        println!("TRACE sticker-combat|types-{brushwagg}|{gain}");
    }
}

#[test]
fn a_required_block_needs_one_blocker_or_two_with_menace() {
    for attackers in ["Hill Giant", "Goblin Trailblazer"] {
        for count in [1, 2] {
            let mut g = fixture(
                &[attackers],
                &vec!["Savannah Lions"; count],
                "Mystic Doom Sandwich",
                One,
            );
            apply(&mut g, One, 0, "STK8");
            let menace = g.player(One).battlefield[0].keywords().menace;
            assert_eq!(g.player(One).battlefield[0].keywords().must_be_blocked, 1);
            let legal_blank = menace && count == 1;
            g.phase = Phase::Combat;
            g.begin_attacks(&[0], |_| true).unwrap();
            assert_eq!(
                g.clone()
                    .declare_blocks_with_priority(&[blocks(0, &[])])
                    .is_ok(),
                legal_blank
            );
            if !menace {
                assert!(
                    g.clone()
                        .declare_blocks_with_priority(&[blocks(0, &[0])])
                        .is_ok()
                );
            }
            if !legal_blank {
                let base = stats(&g, One, 0).0;
                let indices: Vec<_> = (0..count).collect();
                g.declare_blocks_with_priority(&[blocks(0, &indices)])
                    .unwrap();
                assert_eq!(g.stack_size(), 1);
                if count == 2 {
                    let mut remove_one = g.clone();
                    let target = permanent(&remove_one, Two, 0).target();
                    cast_free(&mut remove_one, One, "Shock", target);
                    remove_one.resolve_stack().unwrap();
                    assert_eq!(stats(&remove_one, One, 0).0 - base, 1);
                }
                g.resolve_stack().unwrap();
                let gain = stats(&g, One, 0).0 - base;
                assert_eq!(usize::from(gain), count);
                println!("TRACE sticker-combat|must-block-{menace}-{count}|{gain}");
            }
        }
    }
}

#[test]
fn teammates_can_together_satisfy_a_menace_attackers_required_block() {
    let mut players: [Player<'static>; 4] = Default::default();
    for (seat, name) in [
        (One, "Goblin Trailblazer"),
        (Three, "Savannah Lions"),
        (Four, "Grizzly Bears"),
    ] {
        players[seat as usize].put_in_play(card(name));
    }
    let sheet = Sheet::parse(catalog().get("Mystic Doom Sandwich").unwrap()).unwrap();
    players[One as usize].reveal_sticker_sheets(vec![Arc::new(sheet)], 1);
    let mut game = Game::before_two_headed_giant(players, One, [0, 0, 1, 1]).unwrap();
    let attacker = permanent(&game, One, 0);
    apply(&mut game, One, 0, "STK8");
    game.phase = Phase::Main1;
    game.advance().unwrap();
    game.declare_table_attackers(&[TableAttack {
        attacker,
        defender: CombatDefender::Player(Three),
    }])
    .unwrap();
    assert!(game.declare_table_blockers(&[]).is_err());
    game.declare_table_blockers(&[Three, Four].map(|seat| TableBlock {
        attacker,
        blocker: permanent(&game, seat, 0),
    }))
    .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(stats(&game, One, 0), (4, 3));
}

#[test]
fn cannot_block_sticker_affects_only_the_two_battlefield_visits() {
    let mut g = fixture(
        &["Grizzly Bears", "Hill Giant", "Forest"],
        &["Grizzly Bears", "Plains"],
        "Wrinkly Monkey Shenanigans",
        One,
    );
    apply(&mut g, One, 0, "STK7");
    let play = Play {
        source: permanent(&g, One, 0),
        ability: 0,
        targets: Targets::One(permanent(&g, Two, 0)),
    };
    g.activate_board_ability(play).unwrap();
    g.resolve_stack().unwrap();
    for blink in [false, true] {
        let mut game = g.clone();
        if blink {
            let blocker = permanent(&game, Two, 0).target();
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Cloudshift"));
            game.cast_target_clauses(Two, CastFrom::Hand(0), &[&[blocker]])
                .unwrap();
            game.resolve_stack().unwrap();
        }
        let blocker = game
            .player(Two)
            .battlefield
            .iter()
            .position(|body| body.card.name == "Grizzly Bears")
            .unwrap();
        game.phase = Phase::Combat;
        game.begin_attacks(&[0, 1], |_| true).unwrap();
        let allowed = game
            .clone()
            .declare_blocks_with_priority(&[blocks(0, &[blocker]), blocks(1, &[])])
            .is_ok();
        assert_eq!(allowed, blink);
        game.declare_blocks_with_priority(&[blocks(0, &[]), blocks(1, &[blocker])])
            .unwrap();
        println!("TRACE sticker-combat|blocker-blink-{blink}|{allowed}");
    }
}

#[test]
fn sticker_morbid_checks_death_and_adjusts_stats_before_drawing() {
    for dies in [false, true] {
        let mut g = fixture(
            &["Grizzly Bears"],
            &["Savannah Lions"],
            "Wrinkly Monkey Shenanigans",
            One,
        );
        apply(&mut g, One, 0, "STK8");
        g.add_card_to_zone(One, PlayerZone::Library, card("Forest"));
        if dies {
            let dying = permanent(&g, Two, 0).target();
            cast_free(&mut g, One, "Shock", dying);
            g.resolve_stack().unwrap();
        }
        g.phase = Phase::Main2;
        g.advance().unwrap();
        assert_eq!(g.stack_size(), usize::from(dies));
        g.resolve_stack().unwrap();
        assert_eq!(stats(&g, One, 0).0, if dies { 1 } else { 2 });
        assert_eq!(g.player(One).hand.len(), usize::from(dies));
        println!(
            "TRACE sticker-combat|morbid-{dies}|{}|{}",
            stats(&g, One, 0).0,
            g.player(One).hand.len()
        );
    }
}

#[test]
fn animate_stickers_use_the_ordinary_characteristic_layers() {
    let mut g = fixture(
        &["Grizzly Bears", "Mind Stone"],
        &[],
        "Unglued Pea-Brained Dinosaur",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    g.advance().unwrap();
    g.choose_phase_trigger_targets(&[permanent(&g, One, 1)])
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(stats(&g, One, 1), (4, 4));
    assert!(g.player(One).battlefield[1].keywords().flying);
    println!(
        "TRACE sticker-combat|artifact-animate|{}|{}",
        stats(&g, One, 1).0,
        g.player(One).battlefield[1].keywords().flying
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(!g.player(One).battlefield[1].card.has_type("Creature"));

    let mut g = fixture(&["Sol Ring"], &[], "Cool Fluffy Loxodon", One);
    apply(&mut g, One, 0, "STK8");
    cast_free(&mut g, One, "Grizzly Bears", Target::None);
    g.resolve_stack().unwrap();
    assert_eq!(stats(&g, One, 0), (13, 13));
    assert!(g.player(One).battlefield[0].card.has_type("Artifact"));
    let eldrazi = g.player(One).battlefield[0].card.has_type("Eldrazi");
    assert!(eldrazi);
    println!(
        "TRACE sticker-combat|eldrazi-animate|{}|{eldrazi}",
        stats(&g, One, 0).0
    );
}

#[test]
fn protection_from_mana_value_uses_the_announced_x() {
    for (sheet, protected_x) in [("Squid Fire Knight", 2), ("Weird Angel Flame", 1)] {
        for x in [1, 2] {
            let mut g = fixture(&["Mountain"; 3], &["Grizzly Bears"], sheet, Two);
            apply(&mut g, Two, 0, "STK8");
            g.add_card_to_zone(One, PlayerZone::Hand, card("Banefire"));
            let target = permanent(&g, Two, 0).target();
            assert_eq!(g.ai_x(CastFrom::Hand(0), target), 3 - protected_x);
            let legal = g.cast_from_x(CastFrom::Hand(0), target, x).is_ok();
            assert_eq!(legal, x != protected_x);
            if legal {
                g.resolve_stack().unwrap();
            } else {
                assert!(g.player(One).battlefield.iter().all(|land| !land.tapped));
            }
            println!("TRACE sticker-protection|mana-{sheet}-{x}|{legal}");
        }
    }
}

#[test]
fn protection_from_an_even_source_prevents_untargeted_damage() {
    for (sheet, survives) in [("Squid Fire Knight", false), ("Weird Angel Flame", true)] {
        let mut g = fixture(&[], &["Grizzly Bears"], sheet, Two);
        apply(&mut g, Two, 0, "STK8");
        cast_free(&mut g, One, "Pyroclasm", Target::None);
        g.resolve_stack().unwrap();
        let healthy = g
            .player(Two)
            .battlefield
            .iter()
            .any(|b| b.marked_damage() == 0);
        assert_eq!(healthy, survives);
        println!("TRACE sticker-protection|sweep-{sheet}|{healthy}");
    }
}

#[test]
fn protection_from_two_creature_types_affects_blocking_and_activation_targets() {
    let mut g = fixture(
        &["Grizzly Bears"],
        &["Grizzly Bears", "Boros Challenger", "Prodigal Sorcerer"],
        "Notorious Sliver War",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    let target = permanent(&g, One, 0).target();
    let sorcerer = permanent(&g, Two, 2);
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    let legal_single_type = g
        .clone()
        .declare_blocks_with_priority(&[blocks(0, &[0])])
        .is_ok();
    let legal_multiple_types = g
        .clone()
        .declare_blocks_with_priority(&[blocks(0, &[1])])
        .is_ok();
    let legal_ability = g.activate_damage(Two, sorcerer.id, target).is_ok();
    assert_eq!(
        (legal_single_type, legal_multiple_types, legal_ability),
        (true, false, false)
    );
    assert!(!g.player(Two).battlefield[2].tapped);
    println!(
        "TRACE sticker-protection|types|{legal_single_type}|{legal_multiple_types}|{legal_ability}"
    );
}

#[test]
fn metalcraft_protection_detaches_equipment_and_is_reversible() {
    let mut g = fixture(
        &["Grizzly Bears", "Bonesplitter", "Ornithopter"],
        &[],
        "Wild Ogre Bupkis",
        One,
    );
    let bear = permanent(&g, One, 0);
    let bonesplitter = permanent(&g, One, 1);
    apply(&mut g, One, 0, "STK8");
    g.attach_permanent(bonesplitter, bear).unwrap();
    let before = g.is_equipped(bear);

    cast_free(&mut g, Two, "Pacifism", bear.target());
    g.resolve_stack().unwrap();
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|card| card.card.name == "Pacifism")
    );
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Darksteel Axe"));
    g.check_state_effects();
    let during = g.is_equipped(bear);
    let enchantment = g
        .player(Two)
        .battlefield
        .iter()
        .any(|card| card.card.name == "Pacifism");
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Pacifism"));
    let aura_target = g.cast_without_paying(Two, 0, bear.target()).is_ok();

    let thopter = permanent(&g, One, 2).target();
    cast_free(&mut g, Two, "Shock", thopter);
    g.resolve_stack().unwrap();
    g.attach_permanent(bonesplitter, bear).unwrap();
    let after = g.is_equipped(bear);
    assert_eq!(
        (before, during, enchantment, aura_target, after),
        (true, false, false, false, true)
    );
    println!(
        "TRACE sticker-protection|metalcraft|{before}|{during}|{enchantment}|{aura_target}|{after}"
    );
}

#[test]
fn gaining_protection_after_announcement_makes_the_spell_lose_its_target() {
    let mut g = fixture(&[], &["Grizzly Bears"], "Squid Fire Knight", Two);
    let target = permanent(&g, Two, 0).target();
    cast_free(&mut g, One, "Shock", target);
    apply(&mut g, Two, 0, "STK8");
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 0);
    assert!(g.player(One).graveyard.iter().any(|c| c.name == "Shock"));
}

#[test]
fn the_dice_sticker_lets_its_controller_ignore_one_die_on_the_target_players_next_roll() {
    use forge_native::game::Destination;
    use std::cell::Cell;

    let mut g = fixture(&["Sol Ring"], &["Pixie Guide"], "Squid Fire Knight", One);
    apply(&mut g, One, 0, "STK7");
    let host = permanent(&g, One, 0);
    g.activate_board_ability(Play {
        source: host,
        ability: 0,
        targets: Targets::Player(Two),
    })
    .unwrap();
    let tapped = g.player(One).battlefield[0].tapped;
    assert!(tapped);
    g.move_from_battlefield(One, host.id, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();

    for seat in [One, Two] {
        for _ in 0..6 {
            g.add_card_to_zone(seat, PlayerZone::Library, card("Island"));
        }
    }
    cast_free(&mut g, One, "Contact Other Plane", Target::None);
    g.resolve_top_choosing_ignored_dice(|_, _, _| panic!("the ability targeted player two"))
        .unwrap();
    assert_eq!(g.player(One).dice_results.len(), 1);

    cast_free(&mut g, Two, "Contact Other Plane", Target::None);
    let options = Cell::new([0, 0]);
    let choices = Cell::new(0);
    assert_eq!(
        g.resolve_top_choosing_ignored_dice(|chooser, roller, dice| {
            assert_eq!((chooser, roller), (One, Two));
            options.set(dice.try_into().unwrap());
            dice.len()
        }),
        Err("invalid die to ignore")
    );
    assert_eq!(g.stack_size(), 1);
    assert!(g.player(Two).dice_results.is_empty());
    g.resolve_top_choosing_ignored_dice(|chooser, roller, dice| {
        assert_eq!((chooser, roller), (One, Two));
        assert_eq!(dice, options.get());
        assert!(dice[0] <= dice[1]);
        choices.set(choices.get() + 1);
        1
    })
    .unwrap();
    let kept_lowest = g.player(Two).dice_results == [i32::from(options.get()[0])];
    assert!(kept_lowest);

    cast_free(&mut g, Two, "Contact Other Plane", Target::None);
    g.resolve_top_choosing_ignored_dice(|_, _, _| panic!("the replacement was already used"))
        .unwrap();
    let total_kept = g.player(Two).dice_results.len();
    assert_eq!(total_kept, 2);
    println!(
        "TRACE sticker-activation|dice|{tapped}|0|{}|{kept_lowest}|{}|{total_kept}",
        options.get().len(),
        choices.get()
    );
}

#[test]
fn magecraft_checks_the_caster_of_each_spell_and_the_controller_of_its_copy() {
    let mut g = fixture(&["Grizzly Bears"], &[], "Snazzy Aether Homunculus", One);
    apply(&mut g, One, 0, "STK8");
    for _ in 0..4 {
        g.add_card_to_zone(One, PlayerZone::Library, card("Island"));
    }

    cast_free(&mut g, One, "Shock", Target::Player(Two));
    g.resolve_stack().unwrap();
    let own = g.player(One).hand.len();
    cast_free(&mut g, One, "Mind Stone", Target::None);
    g.resolve_stack().unwrap();
    let artifact = g.player(One).hand.len();

    let aim = Target::Player(One);
    cast_free(&mut g, Two, "Shock", aim);
    let enemy = g.player(One).hand.len();
    let original = g.stack_targets().next().unwrap().1;
    cast_free(&mut g, One, "Reverberate", original);
    g.resolve_top().unwrap();
    let reverberate = g.player(One).hand.len();
    g.resolve_copy_spell(aim).unwrap();
    assert_eq!(g.stack_size(), 3);
    g.resolve_top().unwrap();
    let copy = g.player(One).hand.len();
    g.resolve_stack().unwrap();
    assert_eq!((own, artifact, enemy, reverberate, copy), (1, 1, 1, 2, 3));
    println!("TRACE sticker-cast|draw|{own}|{artifact}|{enemy}|{reverberate}|{copy}");
}

#[test]
fn each_storm_copy_triggers_magecraft_without_retriggering_prowess() {
    let mut g = fixture(
        &["Grizzly Bears", "Archmage Emeritus", "Monastery Swiftspear"],
        &[],
        "Snazzy Aether Homunculus",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    for _ in 0..8 {
        g.add_card_to_zone(One, PlayerZone::Library, card("Island"));
    }
    for _ in 0..2 {
        cast_free(&mut g, One, "Mind Stone", Target::None);
        g.resolve_stack().unwrap();
    }
    let before = stats(&g, One, 2).0;
    let aim = Target::Player(Two);
    cast_free(&mut g, One, "Grapeshot", aim);
    for _ in 0..3 {
        g.resolve_top().unwrap();
    }
    let after_cast = stats(&g, One, 2).0;
    assert_eq!(g.player(One).hand.len(), 2);

    g.resolve_storm_targets(&[aim; 2]).unwrap();
    assert_eq!(g.stack_size(), 7);
    for _ in 0..4 {
        g.resolve_top().unwrap();
    }
    assert_eq!(g.player(Two).life, 20);
    let after_copies = stats(&g, One, 2).0;
    let hand = g.player(One).hand.len();
    let storm = g.storm_count();
    g.resolve_stack().unwrap();
    let life = g.player(Two).life;
    assert_eq!(
        (before, after_cast, after_copies, hand, storm, life),
        (3, 4, 4, 6, 3, 17)
    );
    println!("TRACE sticker-cast|storm|{before}|{after_copies}|{hand}|{storm}|{life}");
}

#[test]
fn generic_cost_pump_uses_the_printed_generic_component() {
    let mut g = fixture(
        &[
            "Grizzly Bears",
            "Goblin Electromancer",
            "Mountain",
            "Mountain",
            "Mountain",
        ],
        &[],
        "Misunderstood Trapeze Elf",
        One,
    );
    apply(&mut g, One, 0, "STK7");
    cast_free(&mut g, One, "Hill Giant", Target::None);
    g.resolve_stack().unwrap();
    let creature = stats(&g, One, 0).0;

    g.add_card_to_zone(One, PlayerZone::Hand, card("Lightning Strike"));
    g.cast_main(0, Target::Player(Two)).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        1
    );
    g.resolve_stack().unwrap();
    let reduced = stats(&g, One, 0).0;

    cast_free(&mut g, One, "Spectral Procession", Target::None);
    g.resolve_stack().unwrap();
    let hybrid = stats(&g, One, 0).0;
    g.add_card_to_zone(One, PlayerZone::Hand, card("Banefire"));
    g.cast_from_x(CastFrom::Hand(0), Target::Player(Two), 2)
        .unwrap();
    g.resolve_stack().unwrap();
    let x = stats(&g, One, 0).0;
    assert_eq!((creature, reduced, hybrid, x), (5, 6, 6, 6));
    println!("TRACE sticker-cast|generic|{creature}|{reduced}|{hybrid}|{x}");
}

#[test]
fn the_generic_cost_pump_does_not_follow_a_source_that_blinks() {
    let mut g = fixture(
        &["Grizzly Bears", "Plains"],
        &[],
        "Misunderstood Trapeze Elf",
        One,
    );
    apply(&mut g, One, 0, "STK7");
    let bear = permanent(&g, One, 0);
    cast_free(&mut g, One, "Hill Giant", Target::None);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Cloudshift"));
    g.cast_target_clauses(One, CastFrom::Hand(0), &[&[bear.target()]])
        .unwrap();
    g.resolve_stack().unwrap();
    let returned = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears")
        .unwrap();
    assert_ne!(returned.id, bear.id);
    assert_eq!(returned.power_toughness(), Some((2, 2)));
    assert_eq!(returned.card.stickers().len(), 1);
}

#[test]
fn printed_magecraft_reuses_self_pump_life_and_token_actions() {
    let mut g = fixture(
        &[
            "Clever Lumimancer",
            "Sedgemoor Witch",
            "Witherbloom Pledgemage",
        ],
        &[],
        "Snazzy Aether Homunculus",
        One,
    );
    let aim = Target::Player(Two);
    cast_free(&mut g, One, "Shock", aim);
    let original = g.stack_targets().next().unwrap().1;
    cast_free(&mut g, One, "Reverberate", original);
    for _ in 0..3 {
        g.resolve_top().unwrap();
    }
    g.resolve_copy_spell(aim).unwrap();
    g.resolve_stack().unwrap();
    let stats = stats(&g, One, 0);
    let tokens = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .count();
    let life = g.player(One).life;
    assert_eq!((stats, tokens, life), ((6, 7), 3, 23));
    let pest = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.is_token)
        .unwrap();
    let target = PermanentRef {
        controller: One,
        id: pest.id,
    }
    .target();
    cast_free(&mut g, Two, "Shock", target);
    g.resolve_stack().unwrap();
    let death = g.player(One).life;
    assert_eq!(death, 24);
    println!(
        "TRACE sticker-cast|printed|{}|{}|{tokens}|{life}|{death}",
        stats.0, stats.1
    );
}

fn grave_target(
    g: &Game,
    owner: Seat,
    index: usize,
) -> forge_native::game::cauldron::GraveyardCard {
    forge_native::game::cauldron::GraveyardCard {
        owner,
        id: g.player(owner).graveyard[index].graveyard_id.unwrap(),
    }
}

#[test]
fn the_graveyard_exile_sticker_tracks_one_visit_after_the_source_leaves() {
    let mut g = fixture(&["Grizzly Bears"], &[], "Trained Blessed Mind", One);
    apply(&mut g, One, 0, "STK7");
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Island"));
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Lightning Bolt"));
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Hill Giant"));
    let target = grave_target(&g, Two, 0);
    let plays = g.graveyard_exile_plays(One);
    assert_eq!(plays.len(), 3);
    let play = plays
        .into_iter()
        .find(|(_, play)| play.target == target)
        .unwrap()
        .1;
    g.activate_graveyard_exile(One, play).unwrap();
    let tapped = g.player(One).battlefield[0].tapped;
    let host = permanent(&g, One, 0).target();
    cast_free(&mut g, Two, "Shock", host);
    g.resolve_stack().unwrap();
    let opponent_graveyard = g
        .player(Two)
        .graveyard
        .iter()
        .any(|c| c.name == "Hill Giant");
    let own_graveyard = g.player(One).graveyard.iter().any(|c| c.name == "Island");
    let exile = g.player(Two).exile[0].name;
    assert_eq!(
        (tapped, exile, own_graveyard, opponent_graveyard),
        (true, "Lightning Bolt", true, true)
    );
    println!(
        "TRACE sticker-activation|exile|{tapped}|{exile}|{own_graveyard}|{opponent_graveyard}"
    );
}

#[test]
fn the_damage_sticker_pays_for_a_player_target_and_resolves_after_its_source_leaves() {
    use forge_native::game::Destination;
    let mut g = fixture(
        &["Sol Ring", "Mountain", "Mountain"],
        &[],
        "Cursed Firebreathing Yogurt",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    let host = permanent(&g, One, 0);
    let play = Play {
        source: host,
        ability: 0,
        targets: Targets::Player(Two),
    };
    assert!(
        g.activate_board_ability(Play {
            targets: Targets::Player(Four),
            ..play
        })
        .is_err()
    );
    assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
    g.activate_board_ability(play).unwrap();
    let num_tapped = g
        .player(One)
        .battlefield
        .iter()
        .filter(|body| body.tapped)
        .count();
    g.move_from_battlefield(One, host.id, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    let life = g.player(Two).life;
    assert_eq!((num_tapped, life), (3, 18));
    assert!(g.player(One).hand[0].stickers().is_empty());
    println!("TRACE sticker-activation|damage|{num_tapped}|{life}");

    let mut no_mana = fixture(&["Sol Ring"], &[], "Cursed Firebreathing Yogurt", One);
    apply(&mut no_mana, One, 0, "STK8");
    assert!(
        no_mana
            .activate_board_ability(Play {
                source: permanent(&no_mana, One, 0),
                ..play
            })
            .is_err()
    );
    assert!(!no_mana.player(One).battlefield[0].tapped);
}

#[test]
fn the_damage_sticker_can_target_a_planeswalker() {
    let mut g = fixture(
        &["Grizzly Bears", "Mountain", "Mountain"],
        &["Jace Beleren"],
        "Cursed Firebreathing Yogurt",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    let walker = permanent(&g, Two, 0);
    let before = g.player(Two).battlefield[0].loyalty_counters;
    g.activate_board_ability(Play {
        source: permanent(&g, One, 0),
        ability: 0,
        targets: Targets::One(walker),
    })
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield[0].loyalty_counters, before - 2);
}

#[test]
fn the_sacrifice_sticker_divides_last_power_among_creatures() {
    let mut g = fixture(
        &["Hill Giant", "Mountain", "Mountain"],
        &["Savannah Lions", "Grizzly Bears", "Plains"],
        "Vampire Champion Fury",
        One,
    );
    apply(&mut g, One, 0, "STK8");
    let source = permanent(&g, One, 0);
    let lion = permanent(&g, Two, 0).target();
    let bear = permanent(&g, Two, 1).target();
    for invalid in [
        vec![(lion, 1), (lion, 2)],
        vec![(lion, 1), (bear, 1)],
        vec![(Target::Player(Two), 3)],
    ] {
        assert!(
            g.activate_board_ability_dividing_damage(source, 0, &invalid)
                .is_err()
        );
        assert_eq!(g.player(One).battlefield.len(), 3);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    let mut empty = g.clone();
    empty
        .activate_board_ability_dividing_damage(source, 0, &[])
        .unwrap();
    empty.resolve_stack().unwrap();
    assert_eq!(empty.player(One).battlefield.len(), 2);
    assert_eq!(empty.player(Two).battlefield.len(), 3);

    for blink in [false, true] {
        let mut game = g.clone();
        game.activate_board_ability_dividing_damage(source, 0, &[(lion, 1), (bear, 2)])
            .unwrap();
        let host_dead = game
            .player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Hill Giant");
        if blink {
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Cloudshift"));
            game.cast_target_clauses(Two, CastFrom::Hand(0), &[&[bear]])
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let lion_dead = game
            .player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Savannah Lions");
        let bear_dead = game
            .player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Grizzly Bears");
        assert_eq!((host_dead, lion_dead, bear_dead), (true, true, !blink));
        println!("TRACE sticker-activation|division-{blink}|{host_dead}|{lion_dead}|{bear_dead}");
    }
}

#[test]
fn exiling_the_stickered_source_grants_one_paid_cast_until_end_of_turn() {
    let mut g = fixture(&["Mountain"], &[], "Elemental Time Flamingo", One);
    cast_free(&mut g, One, "Grizzly Bears", Target::None);
    g.resolve_stack().unwrap();
    apply(&mut g, One, 1, "STK7");
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Lightning Bolt"));
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Hill Giant"));
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Forest"));
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Shock"));
    let host = permanent(&g, One, 1);
    let spell = grave_target(&g, One, 0);
    let source = CastFrom::Graveyard(spell.id);
    let aim = Target::Player(Two);
    assert!(g.player(One).battlefield[1].summoning_sick);
    assert!(source.card_in(&g, One).is_none());
    let plays = g.graveyard_exile_plays(One);
    assert_eq!(plays.len(), 2);
    let play = plays
        .into_iter()
        .find(|(_, play)| play.target == spell)
        .unwrap()
        .1;
    assert_eq!(play.source, host.id);
    g.activate_graveyard_exile(One, play).unwrap();
    let host_exiled = g
        .player(One)
        .exile
        .iter()
        .any(|c| c.name == "Grizzly Bears");
    assert!(source.card_in(&g, One).is_none());
    g.resolve_stack().unwrap();
    let permitted = source.card_in(&g, One).is_some();
    let other_permitted = CastFrom::Graveyard(grave_target(&g, One, 1).id)
        .card_in(&g, One)
        .is_some();
    let mut expired = g.clone();
    expired.phase = Phase::End;
    expired.advance().unwrap();
    assert!(source.card_in(&expired, One).is_none());

    g.cast_from(source, aim).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    g.resolve_stack().unwrap();
    let life = g.player(Two).life;
    let new_visit = g
        .player(One)
        .graveyard
        .iter()
        .find(|c| c.name == "Lightning Bolt")
        .unwrap()
        .graveyard_id
        .unwrap();
    let permit_again = CastFrom::Graveyard(new_visit).card_in(&g, One).is_some();
    assert_ne!(spell.id, new_visit);
    assert_eq!(
        (host_exiled, permitted, other_permitted, life, permit_again),
        (true, true, false, 17, false)
    );
    println!(
        "TRACE sticker-activation|cast|{host_exiled}|{permitted}|{other_permitted}|{life}|{permit_again}"
    );
}
