use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Player,
        Seat::{One, Two},
        Target,
    },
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
#[test]
fn bounceland_chooses_at_resolution_and_returns_the_land_to_its_owner() {
    use forge_native::game::{Destination, Phase, depths::PermanentRef};
    use forge_native::mana::Color::{Blue, Green};
    let mut p = player(&["Island", "Forest"], &["Simic Growth Chamber"]);
    p.battlefield[0].card.owner = Some(Two);
    let mut g = Game::new([p, player(&["Mountain"], &[])]);
    g.phase = Phase::Main1;
    g.play_land(0).unwrap();
    let island = g.player(One).battlefield[0].id;
    let forest = g.player(One).battlefield[1].id;
    let chamber = g.player(One).battlefield[2].id;
    assert!(g.player(One).battlefield[2].tapped);
    assert!(
        g.activate_mana_filter(One, chamber, 0, &[Green, Blue])
            .is_err()
    );
    assert!(g.resolve_return_land(None).is_err());
    assert!(
        g.resolve_return_land(Some(PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[0].id
        }))
        .is_err()
    );
    g.move_from_battlefield(One, forest, Destination::Exile)
        .unwrap();
    assert!(
        g.resolve_return_land(Some(PermanentRef {
            controller: One,
            id: forest
        }))
        .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_return_land(Some(PermanentRef {
        controller: One,
        id: island,
    }))
    .unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Island");
    while g.active != One || g.phase != Phase::Upkeep {
        g.advance().unwrap();
    }
    assert!(
        g.activate_mana_filter(One, chamber, 0, &[Blue, Blue])
            .is_err()
    );
    g.activate_mana_filter(One, chamber, 0, &[Green, Blue])
        .unwrap();
    assert_eq!(g.player(One).mana_pool, [1 << Green as u8, 1 << Blue as u8]);
}

#[test]
fn bounceland_can_return_itself_and_its_trigger_survives_its_departure() {
    use forge_native::game::{Destination, Phase, depths::PermanentRef};
    for start in [&[][..], &["Island"][..]] {
        let mut g = Game::new([player(start, &["Simic Growth Chamber"]), Player::default()]);
        g.phase = Phase::Main1;
        g.play_land(0).unwrap();
        let chamber = g.player(One).battlefield.last().unwrap().id;
        let mut choose_self = g.clone();
        choose_self
            .resolve_return_land(Some(PermanentRef {
                controller: One,
                id: chamber,
            }))
            .unwrap();
        assert_eq!(choose_self.player(One).hand[0].name, "Simic Growth Chamber");
        let mut departed = g.clone();
        departed
            .move_from_battlefield(One, chamber, Destination::Exile)
            .unwrap();
        if start.is_empty() {
            departed.resolve_return_land(None).unwrap();
        } else {
            departed.resolve_stack().unwrap();
            assert_eq!(departed.player(One).hand[0].name, "Island");
        }
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One).hand[0].name,
            start.first().copied().unwrap_or("Simic Growth Chamber")
        );
    }
}
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for n in board {
        p.put_in_play(card(n));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library = vec![card("Plains"); 8];
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.advance().unwrap();
    g
}
#[test]
fn void_mirror_checks_mana_spent_even_when_a_cost_can_be_paid_as_another_color() {
    let mut g = game(
        player(&["Chromatic Orrery"], &["Shock"]),
        player(&["Void Mirror"], &[]),
    );
    g.cast_main(0, Two).unwrap();
    assert_eq!(g.stack_size(), 2);
    assert_eq!(g.player(One).mana_pool, [32; 4]);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(One).graveyard[0].name, "Shock");
    let mut p = player(&["Chromatic Orrery"], &["Shock"]);
    p.battlefield[0].tapped = true;
    p.mana_pool.push(2); // Actual blue mana can pay the red pip.
    let mut g = Game::new([p, player(&["Void Mirror"], &[])]);
    g.phase = forge_native::game::Phase::Main1;
    g.cast_main(0, Two).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
}
#[test]
fn void_mirror_ignores_unspent_mana_and_fully_improvised_costs() {
    let mut p = player(&[], &["Mox Emerald"]);
    p.mana_pool.push(16);
    let mut game = Game::new([p, player(&["Void Mirror"], &[])]);
    game.phase = forge_native::game::Phase::Main1;
    assert_eq!(forge_native::duel::choose_main_cast(&game), None);
    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).mana_pool, [16]);
    let mut game = Game::new([
        player(&["Darksteel Myr"; 5], &["Foundry Assembler"]),
        player(&["Void Mirror"], &[]),
    ]);
    game.phase = forge_native::game::Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert!(game.player(One).mana_pool.is_empty());
    assert!(game.player(One).battlefield.iter().all(|b| b.tapped));
}
#[test]
fn a_flexible_source_pays_the_actual_colored_or_colorless_pip() {
    use forge_native::mana::{ManaCost, ManaSource};
    let sources: Vec<_> = (0..2)
        .map(|index| ManaSource {
            index,
            mana: 34,
            taps: true,
            sacrifices: false,
            convoke: None,
            improvise: false,
        })
        .collect();
    let cost: ManaCost = "C U".parse().unwrap();
    let mut spent: Vec<_> = cost
        .select_payment(&sources, 0, 0)
        .unwrap()
        .iter()
        .map(|p| p.mana_spent)
        .collect();
    spent.sort();
    assert_eq!(spent, [2, 32]);
}
#[test]
fn chalice_uses_double_x_and_counters_matching_spells_from_either_seat() {
    let mut g = game(
        player(
            &["Mountain"; 4],
            &["Chalice of the Void", "Lightning Bolt", "Shock"],
        ),
        player(&["Mountain"], &["Shock"]),
    );
    assert!(g.cast_from_x(CastFrom::Hand(0), Target::None, 3).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.cast_from_x(CastFrom::Hand(0), Target::None, 1).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        2
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield.last().unwrap().charge_counters, 1);
    g.cast_main(0, Two).unwrap();
    let first = g.top_spell_id().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), One.into(), 0)
        .unwrap();
    assert_ne!(g.top_spell_id().unwrap(), first);
    assert_eq!(g.stack_size(), 4);
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 20));
    assert_eq!(g.player(One).graveyard[0].name, "Lightning Bolt");
    assert_eq!(g.player(Two).graveyard[0].name, "Shock");
}
#[test]
fn banefire_threshold_resists_counters_and_prevention_without_consuming_the_shield() {
    for x in [4, 5] {
        let mut g = game(
            player(&["Mountain"; 7], &["Banefire", "Lightning Bolt"]),
            player(
                &["Island", "Island", "Plains"],
                &["Bandage", "Counterspell"],
            ),
        );
        g.cast_from_x(CastFrom::Hand(0), Two.into(), x).unwrap();
        let id = g.top_spell_id().unwrap();
        g.cast_with_priority(Two, CastFrom::Hand(0), Two.into(), 0)
            .unwrap();
        g.resolve_top().unwrap();
        g.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(id), 0)
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).life, if x == 5 { 15 } else { 20 });
        g.cast_main(0, Two).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).life, if x == 5 { 13 } else { 18 });
        assert_eq!(g.player(One).graveyard[0].x_paid, 0);
    }
}
#[test]
fn paid_instant_responses_can_counter_a_counterspell() {
    let mut g = game(
        player(
            &["Mountain", "Island", "Island"],
            &["Lightning Bolt", "Counterspell"],
        ),
        player(&["Island", "Island"], &["Counterspell"]),
    );
    g.cast_main(0, Two).unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert!(g.player(One).hand.is_empty() && g.player(Two).hand.is_empty());
    assert_eq!(g.stack_size(), 0);
}
#[test]
fn crypt_rats_requires_black_mana_and_earthquake_skips_flyers() {
    let mut g = game(
        player(
            &["Swamp", "Mountain", "Crypt Rats", "Serra Angel"],
            &["Earthquake"],
        ),
        player(&["Runeclaw Bear"], &[]),
    );
    let rats = g.player(One).battlefield[2].id;
    assert!(g.activate_black_sweep(One, rats, 2).is_err());
    g.activate_black_sweep(One, rats, 1).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Crypt Rats");
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 1);
    assert_eq!((g.player(One).life, g.player(Two).life), (19, 19));
    let mut g = game(
        player(
            &["Mountain", "Mountain", "Mountain", "Serra Angel"],
            &["Earthquake"],
        ),
        player(&["Runeclaw Bear"], &[]),
    );
    g.cast_from_x(CastFrom::Hand(0), Target::None, 2).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[3].marked_damage(), 0);
    assert!(g.player(Two).battlefield.is_empty());
    assert_eq!((g.player(One).life, g.player(Two).life), (18, 18));
}
#[test]
fn random_discard_is_seeded_and_saves_excess_mana() {
    fn trial(seed: u64) -> Vec<&'static str> {
        let mut g = game(
            player(&["Swamp"; 7], &["Mind Twist"]),
            player(&[], &["Mountain", "Plains", "Island", "Swamp", "Forest"]),
        );
        g.set_random_seed(seed);
        assert_eq!(g.ai_x(CastFrom::Hand(0), Two.into()), 5);
        g.cast_from_x(CastFrom::Hand(0), Two.into(), 2).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).hand.len(), 3);
        g.player(Two).graveyard.iter().map(|c| c.name).collect()
    }
    assert_eq!(trial(42), trial(42));
    assert_ne!(trial(42), trial(123));
}

#[test]
fn the_ai_responds_to_preventable_damage_using_only_as_many_shields_as_needed() {
    let mut g = game(
        player(&["Mountain"; 6], &["Blaze", "Banefire"]),
        player(&["Samite Healer", "Plains"], &["Bandage"]),
    );
    g.cast_from_x(CastFrom::Hand(0), Two.into(), 1).unwrap();
    g.resolve_with_responses().unwrap();
    assert!(g.player(Two).battlefield[0].tapped);
    assert!(!g.player(Two).battlefield[1].tapped);
    assert_eq!(g.player(Two).life, 20);
    let mut g = game(
        player(&["Mountain"; 6], &["Banefire"]),
        player(&["Samite Healer", "Plains"], &["Bandage"]),
    );
    g.cast_from_x(CastFrom::Hand(0), Two.into(), 5).unwrap();
    g.resolve_with_responses().unwrap();
    assert!(g.player(Two).battlefield.iter().all(|b| !b.tapped));
    assert_eq!(g.player(Two).life, 15);
}

#[test]
fn hybrid_payments_agree_with_exhaustive_assignment_from_mixed_sources() {
    use forge_native::mana::{ManaCost, ManaSource};
    fn brute(pips: &[u8], pool: &[(u8, Option<u8>)], used: u8) -> bool {
        let Some((&pip, rest)) = pips.split_first() else {
            return true;
        };
        pool.iter().enumerate().any(|(i, &(mana, creature))| {
            let can = pip == 0
                || pip & mana != 0
                || pip & !31 == 0 && creature.is_some_and(|c| c & pip != 0);
            used & (1 << i) == 0 && can && brute(rest, pool, used | (1 << i))
        })
    }
    let choices = [
        (1, None),
        (2, None),
        (3, None),
        (31, None),
        (32, None),
        (65, None),
        (0, Some(1)),
        (0, Some(2)),
        (0, Some(0)),
        (2, Some(1)),
    ];
    let costs: &[(&str, &[u8])] = &[
        ("0", &[]),
        ("1", &[0]),
        ("U W", &[1, 2]),
        ("C", &[32]),
        ("S", &[64]),
        ("W/U W C", &[1, 32, 3]),
        ("W/U C/W S", &[3, 33, 64]),
        ("1 U C/W", &[2, 33, 0]),
        ("1 W U", &[1, 2, 0]),
        ("C/W C/U C", &[32, 33, 34]),
        ("W W W W", &[1; 4]),
    ];
    for (raw, pips) in costs {
        let cost: ManaCost = raw.parse().unwrap();
        for &a in &choices {
            for &b in &choices {
                for &c in &choices {
                    let pool = [a, b, c];
                    let sources: Vec<_> = pool
                        .iter()
                        .enumerate()
                        .map(|(index, &(mana, convoke))| ManaSource {
                            index,
                            mana,
                            taps: true,
                            sacrifices: false,
                            convoke,
                            improvise: false,
                        })
                        .collect();
                    let answer = cost.select_payment(&sources, 0, 3);
                    assert_eq!(answer.is_some(), brute(pips, &pool, 0), "{raw}: {pool:?}");
                    if let Some(paid) = answer {
                        let mut used = 0;
                        assert_eq!(paid.len(), pips.len());
                        for (part, &pip) in paid.iter().zip(*pips) {
                            assert_eq!(used & (1 << part.index), 0);
                            used |= 1 << part.index;
                            let (mana, creature) = pool[part.index];
                            assert!(if part.convoked {
                                creature.is_some_and(|c| pip == 0 || pip & !31 == 0 && c & pip != 0)
                            } else {
                                mana != 0 && (pip == 0 || pip & mana != 0)
                            });
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn precombat_convoke_spends_sick_creatures_before_ready_attackers() {
    let mut p = player(&["Savannah Lions"; 6], &["Martyr's Soul"]);
    for body in &mut p.battlefield[3..] {
        body.summoning_sick = true;
    }
    let mut g = game(p, Player::default());
    assert_eq!(forge_native::duel::choose_main_spell(&g), Some(0));
    g.try_ai_cast(CastFrom::Hand(0), |_| Target::None).unwrap();
    assert!(g.player(One).battlefield[..3].iter().all(|b| !b.tapped));
    assert!(g.player(One).battlefield[3..].iter().all(|b| b.tapped));
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().plus_one_counters,
        2
    );
}
#[test]
fn a_tapped_land_at_resolution_stops_the_intervening_entry_condition() {
    let mut g = game(
        player(&["Mountain"], &["Martyr's Soul", "Shock"]),
        Player::default(),
    );
    g.cast_without_paying(One, 0, One).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    g.cast_with_priority(One, CastFrom::Hand(0), Two.into(), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 0);
    assert_eq!(g.player(Two).life, 18);
}
#[test]
fn a_dual_land_enters_tapped_and_its_life_trigger_resolves_before_main_phase_casts() {
    let mut g = game(
        player(&["Mountain"], &["Scoured Barrens", "Boros Recruit"]),
        Player::default(),
    );
    forge_native::duel::main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
    assert_eq!(
        (g.player(One).life, g.player(One).hand.len(), g.stack_size()),
        (21, 1, 0)
    );
    g.phase = forge_native::game::Phase::Main2;
    forge_native::duel::main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
    let p = g.player(One);
    assert_eq!((p.life, g.stack_size(), p.hand.len()), (21, 0, 0));
    assert!(
        p.battlefield
            .iter()
            .any(|b| b.card.name == "Scoured Barrens" && b.tapped)
    );
    assert!(
        p.battlefield
            .iter()
            .any(|b| b.card.name == "Boros Recruit" && b.card.colors == 9)
    );

    let tropical = card("Tropical Island");
    assert_eq!(tropical.mana_production().unwrap().colors, 18);
    let mut g = game(player(&[], &["Ice Tunnel"]), Player::default());
    g.play_land(0).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert_eq!(
        g.player(One).battlefield[0]
            .card
            .mana_production()
            .unwrap()
            .colors,
        6
    );
}
#[test]
fn dryad_arbor_uses_the_land_drop_and_obeys_creature_tap_and_convoke_rules() {
    let mut g = game(
        player(
            &["Savannah Lions", "Savannah Lions"],
            &["Dryad Arbor", "Llanowar Elves", "Martyr's Soul"],
        ),
        Player::default(),
    );
    assert!(g.cast_main(0, Target::None).is_err());
    g.play_land(0).unwrap();
    assert!(!g.can_play_land());
    let arbor = &g.player(One).battlefield[2];
    assert!(arbor.card.is_land() && arbor.summoning_sick && !arbor.tapped);
    assert_eq!(arbor.power_toughness(), Some((1, 1)));
    assert!(g.cast_main(0, Target::None).is_err());
    g.cast_main(1, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield[2].tapped);
    // The convoked Arbor is a tapped land, so the Soul's intervening condition fails.
    assert_eq!(g.player(One).battlefield[3].plus_one_counters, 0);
}

#[test]
fn two_or_color_costs_match_a_brute_force_choice_for_every_shard() {
    use forge_native::mana::{ManaCost, ManaSource};
    // Values with the high bit set allow either their printed color or two distinct mana sources.
    fn least(pips: &[u8], sources: &[ManaSource], spent: u8) -> Option<u32> {
        let Some((&symbol, rest)) = pips.split_first() else {
            return Some(spent.count_ones());
        };
        let pip = symbol & 127;
        let mut best = None;
        let mut check = |used| {
            if let Some(n) = least(rest, sources, used) {
                best = Some(best.map_or(n, |prior: u32| prior.min(n)));
            }
        };
        for (i, s) in sources.iter().enumerate() {
            let bit = 1 << i;
            if spent & bit != 0 {
                continue;
            }
            let can_tap = s
                .convoke
                .is_some_and(|c| pip == 0 || pip <= 31 && c & pip != 0);
            if can_tap || s.mana != 0 && (pip == 0 || s.mana & pip != 0) {
                check(spent | bit);
            }
            if symbol & 128 == 0 || s.mana == 0 {
                continue;
            }
            for (j, other) in sources.iter().enumerate().skip(i + 1) {
                if spent & (1 << j) == 0 && other.mana != 0 {
                    check(spent | bit | (1 << j));
                }
            }
        }
        best
    }
    let kinds = [
        (1, None),
        (2, None),
        (3, None),
        (32, None),
        (0, Some(1)),
        (0, Some(2)),
        (0, Some(0)),
        (2, Some(1)),
    ];
    let costs: &[(&str, &[u8])] = &[
        ("2/W U", &[129, 2]),
        ("2W U2", &[129, 130]),
        ("W/U 2/W 2/U", &[3, 129, 130]),
        ("1 2/W 2/B", &[0, 129, 132]),
        ("2W 2W", &[129, 129]),
        ("C/U 2/W 2/U", &[34, 129, 130]),
    ];
    for &(raw, pips) in costs {
        let cost: ManaCost = raw.parse().unwrap();
        for mut board in 0..kinds.len().pow(4) {
            let pool = std::array::from_fn::<_, 4, _>(|index| {
                let (mana, convoke) = kinds[board % kinds.len()];
                board /= kinds.len();
                ManaSource {
                    index,
                    mana,
                    convoke,
                    improvise: false,
                    taps: true,
                    sacrifices: false,
                }
            });
            let payment = cost.select_payment(&pool, 0, 0);
            let expected = least(pips, &pool, 0);
            assert_eq!(
                payment.as_ref().map(|v| v.len() as u32),
                expected,
                "{raw}: {pool:?}"
            );
            if let Some(parts) = payment {
                let mut used = 0;
                let paid: Vec<_> = parts
                    .into_iter()
                    .map(|part| {
                        assert_eq!(used & (1 << part.index), 0);
                        used |= 1 << part.index;
                        let mut source = pool[part.index];
                        if part.convoked {
                            source.mana = 0;
                        } else {
                            source.convoke = None;
                        }
                        source
                    })
                    .collect();
                assert_eq!(least(pips, &paid, 0), expected);
            }
        }
    }
}
#[test]
fn spectral_procession_keeps_mana_value_six_when_three_plains_pay() {
    let mut p = player(&["Plains"; 3], &["Spectral Procession"]);
    p.put_in_play(card("Chalice of the Void"));
    p.battlefield.last_mut().unwrap().charge_counters = 6;
    let mut g = game(p, Player::default());
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| !b.card.is_token));
    assert_eq!(g.player(One).graveyard[0].name, "Spectral Procession");

    let mut g = game(
        player(
            &["Plains", "Island", "Island", "Island"],
            &["Spectral Procession"],
        ),
        Player::default(),
    );
    assert!(g.cast_main(0, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    assert_eq!(g.player(One).hand.len(), 1);
}
#[test]
fn improvise_pays_only_generic_and_never_taps_an_artifact_twice() {
    let mut p = player(
        &[
            "Darksteel Myr",
            "Darksteel Myr",
            "Darksteel Myr",
            "Darksteel Myr",
            "Island",
        ],
        &["Wind-Kin Raiders"],
    );
    for b in &mut p.battlefield[..4] {
        b.summoning_sick = true;
    }
    let mut g = game(p.clone(), Player::default());
    assert!(g.cast_main(0, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    p.put_in_play(card("Island"));
    let mut g = game(p, Player::default());
    // Before attackers Forge reserves artifact creatures. A player can still tap them to improvise.
    assert!(forge_native::duel::choose_main_cast(&g).is_none());
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        6
    );
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Wind-Kin Raiders"
    );
}
#[test]
fn temporary_hexproof_fizzles_hostile_targets_and_expires_during_cleanup() {
    let mut g = game(
        player(
            &["Mountain", "Mountain", "Prodigal Pyromancer"],
            &["Shock", "Shock"],
        ),
        player(&["Forest", "Grizzly Bears"], &["Ranger's Guile"]),
    );
    let bears = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    let pinger = g.player(One).battlefield[2].id;
    g.cast_main(0, bears).unwrap();
    g.resolve_with_responses().unwrap();
    let b = &g.player(Two).battlefield[1];
    assert!(b.has_hexproof() && b.targetable_by(Two, Two) && !b.targetable_by(One, Two));
    assert_eq!((b.power_toughness(), b.marked_damage()), (Some((3, 3)), 0));
    assert!(g.activate_damage(One, pinger, bears).is_err());
    assert!(!g.player(One).battlefield[2].tapped);
    assert!(g.cast_main(0, bears).is_err());
    while g.active != Two {
        g.advance().unwrap();
    }
    assert!(!g.player(Two).battlefield[1].has_hexproof());
    g.activate_damage(One, pinger, bears).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield[1].marked_damage(), 1);
}
#[test]
fn after_combat_the_ai_convokes_while_keeping_its_lands_open() {
    let mut g = game(
        player(
            &[
                "Plains",
                "Plains",
                "Plains",
                "Savannah Lions",
                "Savannah Lions",
                "Savannah Lions",
            ],
            &["Martyr's Soul"],
        ),
        Player::default(),
    );
    g.phase = forge_native::game::Phase::Main2;
    g.try_ai_cast(CastFrom::Hand(0), |_| Target::None).unwrap();
    g.resolve_stack().unwrap();
    let p = g.player(One);
    assert!(p.battlefield[..3].iter().all(|b| !b.tapped));
    assert!(p.battlefield[3..6].iter().all(|b| b.tapped));
    assert_eq!(p.battlefield[6].plus_one_counters, 2);
}
#[test]
fn conditional_land_entry_checks_the_controllers_permanents() {
    for has_walker in [false, true] {
        let mut p = player(&[], &["Formidable Commons"]);
        let mut q = Player::default();
        let walker = Card {
            types: "Legendary Planeswalker Jace",
            ..Card::plain("Jace")
        };
        if has_walker {
            p.put_in_play(walker);
        } else {
            q.put_in_play(walker);
        }
        let mut g = game(p, q);
        g.play_land(0).unwrap();
        let land = g.player(One).battlefield.last().unwrap();
        assert_eq!(land.tapped, !has_walker);
        assert_eq!(land.card.mana_production().unwrap().colors, 20);
    }
}

#[path = "variable_mana/activations.rs"]
mod activations;

#[path = "variable_mana/filters.rs"]
mod filters;

#[test]
fn each_urza_land_checks_its_controllers_three_current_subtypes() {
    use forge_native::game::card_identity::PlayerZone;
    use forge_native::mana::Color;
    let mut g = game(
        player(&["Urza's Tower", "Urza's Mine"], &[]),
        player(&["Urza's Power Plant"], &[]),
    );
    let mut missing = g.clone();
    for i in 0..2 {
        let id = missing.player(One).battlefield[i].id;
        missing
            .activate_mana(One, id, Color::Colorless, None)
            .unwrap();
    }
    assert_eq!(missing.player(One).mana_pool.len(), 2);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Urza's Power Plant"));
    for i in 0..3 {
        let id = g.player(One).battlefield[i].id;
        g.activate_mana(One, id, Color::Colorless, None).unwrap();
    }
    assert_eq!(g.player(One).mana_pool.len(), 7);
}

#[path = "variable_mana/drum.rs"]
mod drum;
#[path = "variable_mana/restricted.rs"]
mod restricted;

#[path = "variable_mana/refunds.rs"]
mod refunds;
