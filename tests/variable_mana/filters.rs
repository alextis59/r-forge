use super::*;
use forge_native::mana::{Color::*, ManaCost};

#[test]
fn reflected_mana_respects_land_type_colorless_and_changes_in_the_opposing_board() {
    use forge_native::game::Destination;
    let mut g = game(
        player(
            &["Reflecting Pool", "Fellwar Stone", "Forest", "Wastes"],
            &[],
        ),
        player(&["Fellwar Stone", "Reflecting Pool", "Island"], &[]),
    );
    let pool = g.player(One).battlefield[0].id;
    let stone = g.player(One).battlefield[1].id;
    let island = g.player(Two).battlefield[2].id;
    for (source, colors) in [(pool, vec![Green, Colorless]), (stone, vec![Blue])] {
        for color in [White, Blue, Black, Red, Green, Colorless] {
            let mut probe = g.clone();
            assert_eq!(
                probe.activate_mana(One, source, color, None).is_ok(),
                colors.contains(&color)
            );
        }
    }
    g.move_from_battlefield(Two, island, Destination::Hand)
        .unwrap();
    assert!(g.activate_mana(One, stone, Green, None).is_err());
    assert!(g.activate_mana(One, stone, Colorless, None).is_err());
    g.activate_mana(One, pool, Colorless, None).unwrap();
    assert_eq!(g.player(One).mana_pool, [32]);
}

#[test]
fn a_signet_uses_its_controllers_commanders_and_spends_the_mana_on_a_spell() {
    let mut g = Game::commander_game(
        [
            player(&["Arcane Signet"], &["Lightning Bolt"]),
            player(&[], &[]),
        ],
        [
            vec![card("Najeela, the Blade-Blossom")],
            vec![card("Isamaru, Hound of Konda")],
        ],
    )
    .unwrap();
    let signet = g.player(One).battlefield[0].id;
    for color in [White, Blue, Black, Red, Green] {
        assert!(g.clone().activate_mana(One, signet, color, None).is_ok());
    }
    assert!(g.activate_mana(One, signet, Colorless, None).is_err());
    g.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 37);
    assert!(g.player(One).battlefield[0].tapped);
}

#[test]
fn explicit_filter_activation_commits_only_a_legal_whole_batch() {
    let mut g = game(player(&["Plains", "Mystic Gate"], &[]), player(&[], &[]));
    let gate = g.player(One).battlefield[1].id;
    for bad in [vec![Black, Blue], vec![White], vec![White, Blue, Blue]] {
        assert!(g.activate_mana_filter(One, gate, 0, &bad).is_err());
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.activate_mana_filter(One, gate, 0, &[White, Blue])
        .unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert_eq!(g.player(One).mana_pool, [1, 2]);
    assert_eq!(g.stack_size(), 0);
    let mut alone = game(
        player(&["Azorius Signet", "Azorius Signet"], &[]),
        player(&[], &[]),
    );
    let signet = alone.player(One).battlefield[0].id;
    assert!(
        alone
            .activate_mana_filter(One, signet, 0, &[Blue, White])
            .is_err()
    );
    assert!(alone.player(One).battlefield.iter().all(|b| !b.tapped));
}

#[test]
fn filters_chain_and_preserve_snow_for_the_spell() {
    let mut p = player(
        &[
            "Snow-Covered Plains",
            "Forest",
            "Azorius Signet",
            "Mystic Gate",
        ],
        &["Sol Ring"],
    );
    p.hand[0].cost = "S U U W".parse().unwrap();
    let mut g = game(p, player(&[], &[]));
    g.pay_spell_cost(One, 0).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert!(g.player(One).mana_pool.is_empty());

    let mut g = game(
        player(
            &["Plains", "Sunken Ruins", "Orzhov Signet", "Crypt Rats"],
            &[],
        ),
        player(&[], &[]),
    );
    let rats = g.player(One).battlefield[3].id;
    g.activate_black_sweep(One, rats, 2).unwrap();
    assert!(g.player(One).battlefield[..3].iter().all(|b| b.tapped));
    assert_eq!(g.player(One).mana_pool, [1]);
}

#[test]
fn orchard_colors_follow_land_entries_removal_and_river_changes_after_a_land_drop() {
    use forge_native::game::{Destination, Phase};
    let mut g = game(
        player(&["Exotic Orchard"], &[]),
        player(&["Exotic Orchard"], &["Forest"]),
    );
    let us = g.player(One).battlefield[0].id;
    let them = g.player(Two).battlefield[0].id;
    assert!(g.activate_mana(One, us, Green, None).is_err());
    assert!(g.activate_mana(Two, them, Colorless, None).is_err());
    while g.active != Two || g.phase != Phase::Main1 {
        g.advance().unwrap();
    }
    g.play_land(0).unwrap();
    let forest = g.player(Two).battlefield[1].id;
    assert!(
        g.player(One)
            .plan_spell_payment(&card("Sol Ring"), "G".parse().unwrap(), 0)
            .is_some()
    );
    g.move_from_battlefield(Two, forest, Destination::Exile)
        .unwrap();
    assert!(g.activate_mana(One, us, Green, None).is_err());

    let mut g = game(player(&["River of Tears"], &["Forest"]), player(&[], &[]));
    let river = g.player(One).battlefield[0].id;
    assert!(g.clone().activate_mana(One, river, Blue, None).is_ok());
    assert!(g.activate_mana(One, river, Black, None).is_err());
    g.play_land(0).unwrap();
    assert!(g.activate_mana(One, river, Blue, None).is_err());
    assert!(g.clone().activate_mana(One, river, Black, None).is_ok());
    while g.active != Two {
        g.advance().unwrap();
    }
    assert!(g.activate_mana(One, river, Blue, None).is_ok());
}

/// Independent oracle on small boards. Each listed activation spends one actual unit
/// (of a permitted color) when applicable, taps the host, then adds the entire output.
#[test]
fn mixed_output_payments_agree_with_enumerated_activation_sequences() {
    use std::collections::HashSet;
    type Mode = (Option<u8>, &'static [u8]);
    let sources: &[(&str, &[Mode])] = &[
        ("Plains", &[(None, &[1])]),
        ("Snow-Covered Island", &[(None, &[66])]),
        ("Forest", &[(None, &[16])]),
        ("Azorius Signet", &[(Some(63), &[1, 2])]),
        ("Orzhov Signet", &[(Some(63), &[1, 4])]),
        (
            "Mystic Gate",
            &[
                (None, &[32]),
                (Some(3), &[1, 1]),
                (Some(3), &[1, 2]),
                (Some(3), &[2, 2]),
            ],
        ),
        (
            "Sunken Ruins",
            &[
                (None, &[32]),
                (Some(6), &[2, 2]),
                (Some(6), &[2, 4]),
                (Some(6), &[4, 4]),
            ],
        ),
        ("Sol Ring", &[(None, &[32, 32])]),
    ];
    let prices = [
        "1 W U B", "U U", "S W U", "W W B", "C C", "3 B", "S S", "1 R", "B U U", "C S",
    ];
    let prices = prices.map(|p| p.parse::<ManaCost>().unwrap());
    fn paid(pool: &[u16], pips: &[u8], generic: usize) -> bool {
        let Some((&pip, rest)) = pips.split_first() else {
            return pool.len() >= generic;
        };
        pool.iter().enumerate().any(|(i, c)| {
            if c & u16::from(pip) == 0 {
                return false;
            }
            let mut left = pool.to_vec();
            left.remove(i);
            paid(&left, rest, generic)
        })
    }
    let mut seed = 0xfdb319u32;
    for trial in 0..320 {
        let board = [(); 4].map(|()| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            sources[(seed >> 16) as usize % sources.len()]
        });
        let names = board.map(|(name, _)| name);
        let mut p = player(&names, &["Sol Ring"]);
        if trial % 3 == 0 {
            p.mana_pool.push(4);
        }
        let mut pending = vec![(0u8, p.mana_pool.clone())];
        let mut seen = HashSet::new();
        let mut reachable = [false; 10];
        while let Some((used, mut pool)) = pending.pop() {
            pool.sort_unstable();
            if !seen.insert((used, pool.clone())) {
                continue;
            }
            for (i, price) in prices.iter().enumerate() {
                let (generic, pips) = price.planned_pips();
                reachable[i] |= paid(&pool, &pips, generic);
            }
            for (i, (_, modes)) in board.iter().enumerate() {
                if used & (1 << i) != 0 {
                    continue;
                }
                for &(fee, output) in *modes {
                    let activate = |mut left: Vec<u16>| {
                        left.extend(output.iter().copied().map(u16::from));
                        (used | (1 << i), left)
                    };
                    if let Some(mask) = fee {
                        for (i, c) in pool.iter().enumerate() {
                            if c & u16::from(mask) != 0 {
                                let mut left = pool.clone();
                                left.remove(i);
                                pending.push(activate(left));
                            }
                        }
                    } else {
                        pending.push(activate(pool.clone()));
                    }
                }
            }
        }
        for (i, price) in prices.iter().enumerate() {
            assert_eq!(
                p.plan_spell_payment(&p.hand[0], *price, 0).is_some(),
                reachable[i],
                "{names:?} {price}"
            );
        }
    }
}

#[test]
fn reserved_signet_payment_expires_in_main_two_and_stays_independent_in_simulations() {
    use forge_native::game::{Phase, ReserveUntil};
    let mut g = game(
        player(
            &["Plains", "Plains", "Azorius Signet"],
            &["Standing Troops"],
        ),
        player(&[], &[]),
    );
    assert!(g.reserve_spell_mana(One, CastFrom::Hand(0), ReserveUntil::Main2, None));
    assert_eq!(
        g.player(One)
            .reserved_mana_sources(ReserveUntil::Main2)
            .count(),
        3
    );
    assert!(!g.player(One).predicts_payment(&g.player(One).hand[0]));
    let mut sim = g.clone();
    while sim.phase != Phase::Main2 {
        sim.advance().unwrap();
    }
    sim.try_ai_cast(CastFrom::Hand(0), |_| Target::None)
        .unwrap();
    sim.resolve_stack().unwrap();
    assert_eq!(
        sim.player(One).battlefield.last().unwrap().card.name,
        "Standing Troops"
    );
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    assert_eq!(
        g.player(One)
            .reserved_mana_sources(ReserveUntil::Main2)
            .count(),
        3
    );
}
