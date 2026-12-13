use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, CommanderId, DamageReplacement as Replace, Destination, Game, Phase,
        Player, Seat,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
    },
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
    .unwrap()
}
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for n in board {
        p.put_in_play(card(n));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    game
}
fn host(g: &Game, seat: Seat, name: &str) -> u64 {
    g.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id
}

#[test]
fn the_controller_orders_competing_graveyard_replacements_and_the_owner_receives_the_card() {
    for token_first in [false, true] {
        let p = player(&["Kalitas, Traitor of Ghet"], &[]);
        let mut q = Player::default();
        let mut stolen = card("Darksteel Colossus");
        stolen.owner = Some(One);
        q.put_in_play(stolen);
        let mut g = game(p, q);
        g.prefer_death_token_replacement(Two, token_first);
        let id = host(&g, Two, "Darksteel Colossus");
        g.move_from_battlefield(Two, id, Destination::Graveyard)
            .unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.is_token)
                .count(),
            usize::from(token_first)
        );
        let owner = g.player(One);
        assert!(
            if token_first {
                &owner.exile
            } else {
                &owner.library
            }
            .iter()
            .any(|c| c.name == "Darksteel Colossus")
        );
        assert!(g.revolt(Two));
        assert!(!g.revolt(One));
    }
}

#[test]
fn paying_for_growth_checks_the_victim_before_spending_mana_and_sacrifices_as_a_cost() {
    let mut g = game(
        player(
            &[
                "Kalitas, Traitor of Ghet",
                "Gravecrawler",
                "Walking Corpse",
                "Grizzly Bears",
                "Swamp",
                "Swamp",
                "Swamp",
            ],
            &[],
        ),
        player(&["Island"], &["Unsummon"]),
    );
    let source = host(&g, One, "Kalitas, Traitor of Ghet");
    for id in [source, host(&g, One, "Grizzly Bears"), 999] {
        assert!(g.activate_sacrifice_counters(One, source, id).is_err());
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    let victim = host(&g, One, "Gravecrawler");
    g.activate_sacrifice_counters(One, source, victim).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Gravecrawler");
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    assert!(g.graveyard_casts_for(One, One, id).next().is_some());
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Creature {
            controller: One,
            id: source,
        },
        0,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Kalitas, Traitor of Ghet");
    g.move_from_battlefield(One, host(&g, One, "Walking Corpse"), Destination::Exile)
        .unwrap();
    assert!(g.graveyard_casts_for(One, One, id).next().is_none());
}

#[test]
fn revolt_expires_at_the_turn_boundary_and_an_ineffective_fatal_push_remains_legal() {
    let mut p = player(&["Swamp", "Grizzly Bears"], &["Fatal Push"]);
    p.library.push(card("Swamp"));
    let mut q = player(&["Hill Giant"], &[]);
    q.library.push(card("Mountain"));
    let mut g = game(p, q);
    let id = host(&g, One, "Grizzly Bears");
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    assert!(g.revolt(One));
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(!g.revolt(One));
    let id = host(&g, Two, "Hill Giant");
    g.cast_with_priority(
        One,
        CastFrom::Hand(0),
        Target::Creature {
            controller: Two,
            id,
        },
        0,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(host(&g, Two, "Hill Giant"), id);
}

#[test]
fn a_redirected_unblocked_commander_gains_life_without_dealing_commander_damage_to_the_player() {
    let mut p = player(&["Kalitas, Traitor of Ghet"], &[]);
    let commander = CommanderId {
        owner: One,
        index: 0,
    };
    p.battlefield[0].card.commander = Some(commander);
    p.battlefield[0].summoning_sick = false;
    let mut g = game(p, player(&["Palisade Giant"], &[]));
    g.phase = Phase::Combat;
    g.combat(&[(0, None)]).unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (23, 20));
    assert_eq!(g.player(Two).damage_from(commander), 0);
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 3);
}

#[test]
fn prevention_applies_to_the_current_damage_recipient_and_cannot_reduce_unpreventable_damage() {
    for redirection_first in [false, true] {
        let mut q = player(&["Palisade Giant", "Samite Healer"], &[]);
        q.battlefield[1].summoning_sick = false;
        let mut g = game(player(&["Mountain"], &["Lightning Bolt"]), q);
        let healer = host(&g, Two, "Samite Healer");
        let giant = PermanentRef {
            controller: Two,
            id: host(&g, Two, "Palisade Giant"),
        };
        g.activate_prevention(Two, healer, Two.into()).unwrap();
        g.resolve_stack().unwrap();
        if redirection_first {
            g.set_damage_replacement_order(Two, vec![Replace::Permanent(giant)]);
        }
        g.cast_main(0, Two).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).life, 20);
        assert_eq!(
            g.player(Two).battlefield[0].marked_damage(),
            if redirection_first { 3 } else { 2 }
        );
    }
    let mut g = game(
        player(&["Mountain"; 6], &["Banefire"]),
        player(&["Gisela, Blade of Goldnight", "Palisade Giant"], &[]),
    );
    g.cast_from_x(CastFrom::Hand(0), Two.into(), 5).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(Two).battlefield[1].marked_damage(), 5);
}

#[test]
fn cumulative_upkeep_can_be_declined_with_mana_available_or_after_the_source_leaves() {
    let p = player(&["Illusionary Forces", "Island"], &[]);
    let mut g = Game::new([p, Player::default()]);
    g.resolve_cumulative_upkeep(false).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Illusionary Forces");
    assert!(!g.player(One).battlefield[0].tapped);
    let mut g = Game::new([
        player(&["Gallowbraid", "Island"], &["Unsummon"]),
        Player::default(),
    ]);
    let id = host(&g, One, "Gallowbraid");
    g.cast_with_priority(
        One,
        CastFrom::Hand(0),
        Target::Creature {
            controller: One,
            id,
        },
        0,
    )
    .unwrap();
    g.resolve_top().unwrap();
    g.resolve_cumulative_upkeep(true).unwrap();
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.player(One).hand[0].name, "Gallowbraid");
}

#[test]
fn the_ai_can_save_kalitas_in_response_to_burn_or_after_blockers_are_declared() {
    let board = [
        "Kalitas, Traitor of Ghet",
        "Gravecrawler",
        "Swamp",
        "Swamp",
        "Swamp",
    ];
    let mut g = game(
        player(&["Mountain"; 4], &["Electrify"]),
        player(&board, &[]),
    );
    let kalitas = host(&g, Two, "Kalitas, Traitor of Ghet");
    g.cast_main(
        0,
        Target::Creature {
            controller: Two,
            id: kalitas,
        },
    )
    .unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((5, 6)));
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 4);
    assert_eq!(g.player(Two).graveyard[0].name, "Gravecrawler");
    let mut p = player(&board, &[]);
    p.battlefield[0].summoning_sick = false;
    let mut g = game(p, player(&["Air Elemental"], &[]));
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| false).unwrap();
    g.declare_blocks_with_priority(&[forge_native::game::Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    let action = forge_native::duel::choose_priority_play(&mut g, One, Default::default()).unwrap();
    assert!(matches!(
        action,
        forge_native::duel::PriorityPlay::SacrificeCounters { .. }
    ));
}

#[test]
fn melira_continuously_removes_infect_and_prevents_the_persist_counter_on_return() {
    let board = ["Melira, Sylvok Outcast", "Kitchen Finks"];
    for phased in [false, true] {
        let mut p = player(&["Glistener Elf"], &[]);
        p.battlefield[0].summoning_sick = false;
        let mut g = game(p, player(&board, &[]));
        let melira = PermanentRef {
            controller: Two,
            id: host(&g, Two, board[0]),
        };
        if phased {
            g.phase_out(melira).unwrap();
        }
        g.phase = Phase::Combat;
        g.combat(&[(0, None)]).unwrap();
        assert_eq!(
            (g.player(Two).life, g.player(Two).poison),
            if phased { (20, 1) } else { (19, 0) }
        );
        if phased {
            g.phase_in(melira).unwrap();
        }
        for _ in 0..2 {
            let finks = host(&g, Two, board[1]);
            g.move_from_battlefield(Two, finks, Destination::Graveyard)
                .unwrap();
            g.resolve_stack().unwrap();
            let body = g
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == board[1])
                .unwrap();
            assert_ne!(body.id, finks);
            assert_eq!(body.minus_one_counters, 0);
        }
    }
}

#[test]
fn torment_preserves_a_prevention_shield_for_use_after_it_leaves() {
    let mut q = player(&["Everlasting Torment", "Samite Healer"], &[]);
    q.battlefield[1].summoning_sick = false;
    let mut g = game(
        player(
            &["Soulfire Grand Master", "Mountain", "Mountain"],
            &["Shock", "Shock"],
        ),
        q,
    );
    let healer = host(&g, Two, "Samite Healer");
    g.activate_prevention(Two, healer, Two.into()).unwrap();
    g.resolve_stack().unwrap();
    g.cast_main(0, Two).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 18));
    g.move_from_battlefield(
        Two,
        host(&g, Two, "Everlasting Torment"),
        Destination::Exile,
    )
    .unwrap();
    g.cast_main(0, Two).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (21, 17));
}

#[test]
fn the_heuristic_buys_back_a_payable_burn_spell_and_leaves_mana_to_cast_it() {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    for mountains in [4, 5] {
        let mut board = vec!["Mountain"; mountains];
        board.push("Soulfire Grand Master");
        let mut g = game(player(&board, &["Shock"]), Player::default());
        let action = choose_priority_play(&mut g, One, Default::default());
        assert_eq!(
            matches!(action, Some(PriorityPlay::ReturnNextSpell(_))),
            mountains == 5
        );
        if let Some(PriorityPlay::ReturnNextSpell(source)) = action {
            g.activate_spell_return(One, source).unwrap();
            g.resolve_stack().unwrap();
            g.cast_main(0, Two).unwrap();
            g.resolve_stack().unwrap();
            assert_eq!(g.player(One).hand[0].name, "Shock");
            assert_eq!((g.player(One).life, g.player(Two).life), (22, 18));
        }
    }
}

#[test]
fn the_heuristic_saves_an_en_kor_with_multiple_activations_and_a_full_simulation_can_save_razia() {
    use forge_native::deck_ai::AiMode;
    for (name, mode) in [
        ("Spirit en-Kor", AiMode::Heuristic),
        ("Razia, Boros Archangel", AiMode::FullSimulation),
    ] {
        let mut q = player(&[name, "Air Elemental"], &[]);
        q.ai_mode = mode;
        let mut g = game(player(&["Mountain"], &["Lightning Bolt"]), q);
        let target = PermanentRef {
            controller: Two,
            id: host(&g, Two, name),
        };
        g.cast_main(0, target.target()).unwrap();
        g.resolve_with_responses().unwrap();
        let host = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.id == target.id)
            .unwrap();
        let dest = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Air Elemental")
            .unwrap();
        assert_eq!(host.marked_damage() + dest.marked_damage(), 3);
        assert!(dest.marked_damage() >= if name == "Spirit en-Kor" { 2 } else { 1 });
        assert!(g.player(Two).graveyard.is_empty());
    }
}

#[test]
fn split_damage_validation_precedes_payment_and_an_installed_effect_tracks_both_permanents() {
    let mut g = game(
        player(
            &["Razia, Boros Archangel", "Runeclaw Bear", "Hill Giant"],
            &[],
        ),
        player(&["Grizzly Bears"], &[]),
    );
    let host = PermanentRef {
        controller: One,
        id: host(&g, One, "Razia, Boros Archangel"),
    };
    let own = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    let foreign = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    for (from, to) in [(foreign, own), (own, own)] {
        assert!(g.activate_damage_redirection(host, from, to).is_err());
    }
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.activate_damage_redirection(host, own, foreign).unwrap();
    assert!(g.activate_damage_redirection(host, own, foreign).is_err());
    g.resolve_stack().unwrap();
    g.move_from_battlefield(One, host.id, Destination::Hand)
        .unwrap();
    assert!(g.player(One).command_zone.iter().any(|c| matches!(
        c.player_effect,
        Some(forge_native::game::player_effect::PlayerEffect::SplitDamage(_))
    )));
    g.move_from_battlefield(Two, foreign.id, Destination::Hand)
        .unwrap();
    assert!(!g.player(One).command_zone.iter().any(|c| matches!(
        c.player_effect,
        Some(forge_native::game::player_effect::PlayerEffect::SplitDamage(_))
    )));
}

#[test]
fn the_defending_agent_uses_its_removal_after_combat_damage_is_dealt() {
    use forge_native::game::Attack;
    for name in ["Spear of Heliod", "Reciprocate", "Retaliate"] {
        let mut p = player(&["Hill Giant", "Grizzly Bears", "River Boa"], &[]);
        for body in &mut p.battlefield {
            body.summoning_sick = false;
        }
        let mut q = player(&["Plains"; 4], &[]);
        if name == "Spear of Heliod" {
            q.put_in_play(card(name));
        } else {
            q.hand.push(card(name));
        }
        let mut g = game(p, q);
        g.phase = Phase::Combat;
        g.begin_attacks(&[0, 2], |_| false).unwrap();
        let blocks = [
            Attack {
                attacker: 0,
                blockers: vec![],
            },
            Attack {
                attacker: 2,
                blockers: vec![],
            },
        ];
        g.declare_blocks_with_priority(&blocks).unwrap();
        let mut before_damage = g.clone();
        let innocent = PermanentRef {
            controller: One,
            id: host(&g, One, "Grizzly Bears"),
        };
        let giant = PermanentRef {
            controller: One,
            id: host(&g, One, "Hill Giant"),
        };
        if name == "Spear of Heliod" {
            let spear = PermanentRef {
                controller: Two,
                id: host(&g, Two, name),
            };
            assert!(before_damage.activate_retaliation(spear, giant).is_err());
        } else if name == "Reciprocate" {
            assert!(
                before_damage
                    .cast_with_priority(Two, CastFrom::Hand(0), giant.target(), 0)
                    .is_err()
            );
        }
        let mut after_damage = g.clone();
        after_damage.advance_combat_damage().unwrap();
        if name == "Spear of Heliod" {
            let spear = PermanentRef {
                controller: Two,
                id: host(&g, Two, name),
            };
            assert!(after_damage.activate_retaliation(spear, innocent).is_err());
            assert!(
                after_damage
                    .player(Two)
                    .battlefield
                    .iter()
                    .all(|b| !b.tapped)
            );
        }
        g.pass_blocker_priority().unwrap();
        assert_eq!(g.player(Two).life, 15);
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.id == innocent.id)
        );
        let p = g.player(One);
        if name == "Retaliate" {
            assert_eq!(p.graveyard.len(), 2);
            assert!(p.battlefield.iter().all(|b| b.id == innocent.id));
        } else if name == "Reciprocate" {
            assert!(p.graveyard.is_empty());
            assert_eq!(p.exile.len(), 1);
        } else {
            assert_eq!(p.graveyard.len(), 1);
            let host = g
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .unwrap();
            assert!(host.tapped);
        }
    }
}

#[test]
fn a_new_spear_can_destroy_an_earlier_damage_dealer_but_leaving_play_resets_the_target() {
    let mut q = player(&["Prodigal Pyromancer", "Island"], &["Unsummon"]);
    q.battlefield[0].summoning_sick = false;
    let mut g = game(player(&["Plains"; 6], &["Spear of Heliod"]), q);
    let mut mage = PermanentRef {
        controller: Two,
        id: host(&g, Two, "Prodigal Pyromancer"),
    };
    g.activate_damage(Two, mage.id, Target::Player(One))
        .unwrap();
    g.resolve_top().unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let spear = PermanentRef {
        controller: One,
        id: host(&g, One, "Spear of Heliod"),
    };
    let mut returned = g.clone();
    returned
        .cast_with_priority(Two, CastFrom::Hand(0), mage.target(), 0)
        .unwrap();
    returned.resolve_top().unwrap();
    returned.put_from_hand_onto_battlefield(Two, 0).unwrap();
    let returned_id = host(&returned, Two, "Prodigal Pyromancer");
    assert_ne!(returned_id, mage.id);
    g.activate_retaliation(spear, mage).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(Two).graveyard.last().unwrap().name,
        "Prodigal Pyromancer"
    );
    mage.id = returned_id;
    assert!(returned.activate_retaliation(spear, mage).is_err());
}

#[test]
fn modular_allows_declining_and_opposing_targets_and_rechecks_the_battlefield_visit() {
    for mode in ["decline", "enemy", "blink"] {
        let p = player(&["Arcbound Worker", "Ornithopter", "Grizzly Bears"], &[]);
        let mut g = game(p, player(&["Ornithopter"], &[]));
        let source = host(&g, One, "Arcbound Worker");
        g.move_from_battlefield(One, source, Destination::Graveyard)
            .unwrap();
        let bears = PermanentRef {
            controller: One,
            id: host(&g, One, "Grizzly Bears"),
        };
        assert!(g.choose_modular_target(bears).is_err());
        let target = PermanentRef {
            controller: Two,
            id: host(&g, Two, "Ornithopter"),
        };
        g.choose_modular_target(target).unwrap();
        if mode == "blink" {
            g.move_from_battlefield(Two, target.id, Destination::Hand)
                .unwrap();
            g.put_from_hand_onto_battlefield(Two, 0).unwrap();
        }
        g.resolve_modular(mode != "decline").unwrap();
        assert_eq!(
            g.player(Two).battlefield[0].plus_one_counters,
            u16::from(mode == "enemy")
        );
        assert_eq!(g.stack_size(), 0);
    }
}

#[test]
fn an_edict_targets_the_player_who_chooses_the_creature_and_finality_replaces_its_death() {
    use forge_native::game::rule_counters::Kind;
    let mut g = game(
        player(&["Swamp", "Swamp"], &["Diabolic Edict"]),
        player(
            &["Forest", "Grizzly Bears", "Arcbound Worker", "Ornithopter"],
            &[],
        ),
    );
    let source = host(&g, Two, "Arcbound Worker");
    g.put_rule_counters(
        PermanentRef {
            controller: Two,
            id: source,
        },
        Kind::Finality,
        1,
    )
    .unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)
        .unwrap();
    assert!(
        g.resolve_creature_sacrifice(host(&g, Two, "Forest"))
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_creature_sacrifice(source).unwrap();
    assert!(
        g.player(Two)
            .exile
            .iter()
            .any(|c| c.name == "Arcbound Worker")
    );
    assert_eq!(g.stack_size(), 0);
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears")
    );
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Ornithopter")
            .unwrap()
            .plus_one_counters,
        0
    );
}

#[test]
fn arcbound_ravager_follows_its_card_after_its_ability_is_activated() {
    let mut g = game(
        player(&["Arcbound Ravager", "Ancient Den"], &[]),
        player(&["Mountain"; 5], &["Act of Aggression"]),
    );
    let ravager = host(&g, One, "Arcbound Ravager");
    let land = host(&g, One, "Ancient Den");
    g.activate_sacrifice_counters(One, ravager, land).unwrap();
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Creature {
            controller: One,
            id: ravager,
        },
        0,
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    g.resolve_top().unwrap();
    let stolen = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Arcbound Ravager")
        .unwrap();
    assert_eq!(stolen.plus_one_counters, 2);
}
