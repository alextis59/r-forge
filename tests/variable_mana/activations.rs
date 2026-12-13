use super::*;

#[test]
fn colored_mana_batches_keep_their_choice_and_carry_between_spells() {
    let mut g = game(
        player(
            &["Gilded Lotus"],
            &["Lightning Helix", "Grizzly Bears", "Llanowar Elves"],
        ),
        player(&[], &[]),
    );
    assert!(g.cast_main(0, Two).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    g.cast_from(CastFrom::Hand(1), Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).mana_pool, [16]);
    g.cast_from(CastFrom::Hand(1), Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).mana_pool.is_empty());
    assert_eq!(g.player(One).battlefield.len(), 3);
}
#[test]
fn mana_abilities_resolve_immediately_and_a_failed_cast_preserves_committed_costs() {
    use forge_native::mana::Color::*;
    let mut g = game(
        player(&["Ashnod's Altar", "Grizzly Bears"], &["Lightning Bolt"]),
        player(&["Forest"], &[]),
    );
    let source = g.player(One).battlefield[0].id;
    let victim = g.player(One).battlefield[1].id;
    for (color, id) in [
        (Black, Some(victim)),
        (Colorless, None),
        (Colorless, Some(source)),
    ] {
        assert!(g.activate_mana(One, source, color, id).is_err());
        assert_eq!(g.player(One).battlefield.len(), 2);
        assert!(g.player(One).mana_pool.is_empty());
    }
    g.activate_mana(One, source, Colorless, Some(victim))
        .unwrap();
    g.activate_mana(Two, g.player(Two).battlefield[0].id, Green, None)
        .unwrap();
    assert_eq!(g.stack_size(), 0);
    assert!(g.cast_main(0, Two).is_err());
    assert_eq!(g.player(One).mana_pool, [32, 32]);
    assert_eq!(g.player(Two).mana_pool, [16]);
    assert_eq!(g.player(One).graveyard[0].name, "Grizzly Bears");
    g.advance().unwrap();
    assert!(g.player(One).mana_pool.is_empty() && g.player(Two).mana_pool.is_empty());
}
#[test]
fn sacrificing_a_mana_creature_can_preserve_its_tap_mana_only_when_ready() {
    for sick in [true, false] {
        let mut p = player(&["Phyrexian Altar", "Llanowar Elves"], &["Grizzly Bears"]);
        p.battlefield[1].summoning_sick = sick;
        let mut g = game(p, player(&[], &[]));
        let result = g.cast_from(CastFrom::Hand(0), Target::None);
        assert_eq!(result.is_ok(), !sick);
        if sick {
            assert_eq!(g.player(One).battlefield.len(), 2);
            assert!(g.player(One).graveyard.is_empty());
        } else {
            g.resolve_stack().unwrap();
            assert_eq!(g.player(One).graveyard[0].name, "Llanowar Elves");
            assert!(g.player(One).mana_pool.is_empty());
        }
    }
}
#[test]
fn phyrexian_tower_modes_share_one_tap_and_can_pay_truly_colorless_costs() {
    use forge_native::mana::Color::*;
    let mut g = game(
        player(&["Phyrexian Tower", "Grizzly Bears"], &["Mind Twist"]),
        player(&[], &[]),
    );
    let tower = g.player(One).battlefield[0].id;
    let bears = g.player(One).battlefield[1].id;
    let p = g.player(One);
    for (cost, expected) in [("C", true), ("B B", true), ("C B", false), ("3", false)] {
        assert_eq!(
            p.plan_spell_payment(&p.hand[0], cost.parse().unwrap(), 0)
                .is_some(),
            expected,
            "{cost}"
        );
    }
    assert!(g.activate_mana(One, tower, Black, None).is_err());
    g.activate_mana(One, tower, Black, Some(bears)).unwrap();
    assert!(g.activate_mana(One, tower, Colorless, None).is_err());
    assert_eq!(g.player(One).mana_pool, [4, 4]);
}
#[test]
fn spent_permanents_are_shared_across_convoke_improvise_and_altar_abilities() {
    let p = player(
        &["Phyrexian Altar", "Savannah Lions", "Blood Pet"],
        &["Martyr's Soul"],
    );
    assert!(!p.predicts_payment(&p.hand[0]));
    assert!(
        p.plan_spell_payment(&p.hand[0], p.hand[0].cost, 0)
            .is_none()
    );
    let mut g = game(
        player(
            &["Sol Ring", "Forest", "Forest"],
            &["Bonesplitter", "Runeclaw Bear"],
        ),
        player(&[], &[]),
    );
    g.cast_from(CastFrom::Hand(1), Target::None).unwrap();
    g.resolve_stack().unwrap();
    // At most one renewable source plus one green source is required for the bear.
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        2
    );
}

#[test]
fn persist_and_undying_use_the_card_that_died_and_the_last_counters_on_it() {
    use forge_native::game::Destination;
    for (name, initial, returned, life) in [
        ("Kitchen Finks", (3, 2), (2, 1), 22),
        ("Strangleroot Geist", (2, 1), (3, 2), 20),
    ] {
        let mut g = game(player(&[name, name], &[]), player(&[], &[]));
        let originals = [
            g.player(One).battlefield[0].id,
            g.player(One).battlefield[1].id,
        ];
        for id in originals {
            g.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
        }
        assert_eq!(g.stack_size(), 2);
        g.exile_from_graveyard(One, 1).unwrap();
        g.resolve_top().unwrap();
        assert!(g.player(One).battlefield.is_empty());
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).life, life);
        let b = &g.player(One).battlefield[0];
        assert_eq!(b.power_toughness().unwrap(), returned);
        assert_ne!(initial, returned);
        assert!(b.summoning_sick && !originals.contains(&b.id));
        g.move_from_battlefield(One, b.id, Destination::Graveyard)
            .unwrap();
        assert_eq!(g.stack_size(), 0);
        assert_eq!(g.player(One).graveyard.len(), 1);
    }
}
#[test]
fn persist_from_mana_payment_resolves_above_the_spell_and_returns_to_the_owner() {
    let mut p = player(
        &["Ashnod's Altar", "Serra Angel", "Kitchen Finks", "Wastes"],
        &["Darksteel Myr"],
    );
    p.battlefield[2].card.owner = Some(Two);
    let mut g = game(p, player(&[], &[]));
    g.try_ai_cast(CastFrom::Hand(0), |_| Target::None).unwrap();
    assert_eq!(g.stack_size(), 2);
    assert_eq!(g.player(Two).graveyard[0].name, "Kitchen Finks");
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 2); // Finks's life trigger and the original Darksteel Myr.
    assert_eq!(g.player(Two).battlefield[0].minus_one_counters, 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 22);
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Darksteel Myr"
    );
}

#[test]
fn mana_conversion_keeps_the_original_pool_colors_and_real_colorless_requirement() {
    use forge_native::mana::Color::*;
    let mut g = game(
        player(
            &["Island", "Chromatic Orrery"],
            &["Lightning Helix", "Grizzly Bears"],
        ),
        player(&[], &[]),
    );
    g.activate_mana(One, g.player(One).battlefield[0].id, Blue, None)
        .unwrap();
    g.activate_mana(One, g.player(One).battlefield[1].id, Colorless, None)
        .unwrap();
    assert_eq!(g.player(One).mana_pool, [2, 32, 32, 32, 32, 32]);
    g.cast_main(0, Two).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(g.player(One).mana_pool.len(), 4);
    let mut p = player(&["Chromatic Orrery", "Island"], &["Grizzly Bears"]);
    p.battlefield[0].tapped = true;
    assert!(
        p.plan_spell_payment(&p.hand[0], "C".parse().unwrap(), 0)
            .is_none()
    );
    assert!(
        p.plan_spell_payment(&p.hand[0], "R".parse().unwrap(), 0)
            .is_some()
    );
}
#[test]
fn activated_draw_reserves_its_host_and_counts_colors_on_resolution() {
    use forge_native::game::Destination;
    let mut g = game(player(&["Mind Stone"], &[]), player(&[], &[]));
    let stone = g.player(One).battlefield[0].id;
    assert!(g.activate_draw(One, stone).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    let mut g = game(player(&["Mind Stone", "Island"], &[]), player(&[], &[]));
    g.activate_draw(One, g.player(One).battlefield[0].id)
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Mind Stone");
    assert!(g.player(One).hand.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
    let mut g = game(
        player(
            &[
                "Chromatic Orrery",
                "Sol Ring",
                "Sol Ring",
                "Wastes",
                "Serra Angel",
                "Grizzly Bears",
            ],
            &[],
        ),
        player(&[], &[]),
    );
    g.activate_draw(One, g.player(One).battlefield[0].id)
        .unwrap();
    g.move_from_battlefield(One, g.player(One).battlefield[4].id, Destination::Exile)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
}
#[test]
fn global_haste_spell_restrictions_and_pump_expire_with_their_sources() {
    use forge_native::game::{Destination, Phase};
    let mut p = player(
        &[
            "Fervor",
            "Llanowar Elves",
            "Steel Golem",
            "Shivan Dragon",
            "Mountain",
        ],
        &["Grizzly Bears"],
    );
    p.battlefield[1].summoning_sick = true;
    let mut g = game(p, player(&[], &[]));
    assert!(g.player(One).battlefield[1].has_haste());
    assert!(g.cast_without_paying(One, 0, Target::None).is_err());
    g.move_from_battlefield(One, g.player(One).battlefield[2].id, Destination::Exile)
        .unwrap();
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g.move_from_battlefield(One, g.player(One).battlefield[0].id, Destination::Exile)
        .unwrap();
    assert!(!g.player(One).battlefield[0].has_haste());
    let dragon = g.player(One).battlefield[1].id;
    g.activate_self_pump(One, dragon).unwrap();
    assert_eq!(
        g.player(One).battlefield[1].power_toughness().unwrap(),
        (5, 5)
    );
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield[1].power_toughness().unwrap(),
        (6, 5)
    );
    while g.active == One || g.phase != Phase::Upkeep {
        g.advance().unwrap();
    }
    assert_eq!(
        g.player(One).battlefield[1].power_toughness().unwrap(),
        (5, 5)
    );
}

/// Enumerate each actual activation, with original mana colors, separately from the cast planner.
#[test]
fn compound_payments_agree_with_exhaustive_activation_on_small_boards() {
    use forge_native::mana::{Color::*, SacrificeCost};
    use std::collections::HashSet;
    fn matches(units: &[u16], pips: &[u8], generic: usize, used: u32) -> bool {
        let Some((&pip, rest)) = pips.split_first() else {
            return units.len() >= generic + used.count_ones() as usize;
        };
        units.iter().enumerate().any(|(i, unit)| {
            used & (1 << i) == 0
                && unit & u16::from(pip) != 0
                && matches(units, rest, generic, used | (1 << i))
        })
    }
    let costs: &[(&str, &[u8], usize)] = &[
        ("2", &[], 2),
        ("3 G", &[16], 3),
        ("C W", &[32, 1], 0),
        ("B B", &[4, 4], 0),
        ("G W", &[16, 1], 0),
        ("S W U", &[64, 1, 2], 0),
        ("1 B G/W", &[4, 17], 1),
        ("S S", &[64, 64], 0),
        ("S C", &[64, 32], 0),
    ];
    let cards = [
        "Snow-Covered Plains",
        "Gilded Lotus",
        "Llanowar Elves",
        "Ashnod's Altar",
        "Phyrexian Altar",
        "Blood Pet",
        "Phyrexian Tower",
        "Seafloor Debris",
        "Sol Ring",
        "Island",
    ];
    let mut seed = 2166136261u32;
    for trial in 0..240 {
        let mut names = vec![];
        for _ in 0..3 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            names.push(cards[(seed >> 16) as usize % cards.len()]);
        }
        let mut p = player(&names, &["Sol Ring"]);
        p.battlefield[1].summoning_sick = seed & 1 == 0;
        if trial % 3 == 0 {
            p.mana_pool.push(65);
        }
        let mut g = Game::new([p, player(&[], &[])]);
        g.phase = forge_native::game::Phase::Main1;
        let p = g.player(One);
        let predicted: Vec<_> = costs
            .iter()
            .map(|(c, _, _)| {
                p.plan_spell_payment(&p.hand[0], c.parse().unwrap(), 0)
                    .is_some()
            })
            .collect();
        let mut found = vec![false; costs.len()];
        let mut seen = HashSet::new();
        let mut pending = vec![g];
        while let Some(g) = pending.pop() {
            let p = g.player(One);
            let mut pool = p.mana_pool.clone();
            pool.sort_unstable();
            let field: Vec<_> = p.battlefield.iter().map(|b| (b.id, b.tapped)).collect();
            if !seen.insert((field, pool)) {
                continue;
            }
            for (i, &(_, pips, generic)) in costs.iter().enumerate() {
                found[i] |= matches(&p.mana_pool, pips, generic, 0);
            }
            for b in &p.battlefield {
                for a in b.card.mana_abilities() {
                    let victims = if a.sacrifice == SacrificeCost::Creature {
                        p.battlefield
                            .iter()
                            .filter(|b| b.power_toughness().is_some())
                            .map(|v| Some(v.id))
                            .collect()
                    } else if a.sacrifice == SacrificeCost::Source {
                        vec![Some(b.id)]
                    } else {
                        vec![None]
                    };
                    for &id in &victims {
                        for color in [White, Blue, Black, Red, Green, Colorless] {
                            if a.colors & (1 << color as u8) == 0 {
                                continue;
                            }
                            let mut next = g.clone();
                            if next.activate_mana(One, b.id, color, id).is_ok() {
                                pending.push(next);
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(predicted, found, "trial {trial}: {names:?}");
    }
}

#[test]
fn first_strike_death_triggers_resolve_before_normal_damage_and_leave_combat() {
    let mut g = game(
        player(&["Youthful Knight"], &[]),
        player(&["Kitchen Finks"], &[]),
    );
    g.advance().unwrap();
    g.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(g.player(Two).life, 22);
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((2, 1)));
    assert_eq!(g.player(One).battlefield.len(), 1);
    assert_eq!(g.stack_size(), 0);
    g.advance().unwrap();
}

#[test]
fn spending_as_any_color_cannot_bypass_the_actual_mana_restriction_on_crypt_rats() {
    use forge_native::mana::Color;
    let mut g = game(
        player(&["Crypt Rats", "Chromatic Orrery", "Swamp"], &[]),
        player(&[], &[]),
    );
    let rats = g.player(One).battlefield[0].id;
    g.activate_mana(One, g.player(One).battlefield[1].id, Color::Colorless, None)
        .unwrap();
    assert!(g.activate_black_sweep(One, rats, 2).is_err());
    assert_eq!(g.player(One).mana_pool, [32; 5]);
    g.activate_black_sweep(One, rats, 1).unwrap();
    assert_eq!(g.player(One).mana_pool, [32; 5]);
    assert!(g.player(One).battlefield[2].tapped);
}

#[test]
fn duel_ai_uses_firebreathing_before_combat_and_draws_from_a_spare_mind_stone() {
    use forge_native::duel::{AiPolicy, main_phase_with_limit};
    use forge_native::game::Phase;
    let mut g = game(
        player(&["Shivan Dragon", "Mountain", "Mountain"], &[]),
        player(&[], &[]),
    );
    main_phase_with_limit(&mut g, AiPolicy::default(), 1).unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((7, 5)));
    let mut g = game(
        player(&["Mind Stone", "Forest", "Forest", "Forest"], &[]),
        player(&[], &[]),
    );
    g.phase = Phase::Main2;
    main_phase_with_limit(&mut g, AiPolicy::default(), 1).unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
    assert_eq!(g.player(One).graveyard[0].name, "Mind Stone");
}
