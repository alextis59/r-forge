use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
        tap_creatures::Activation,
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
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for n in board {
        p.put_in_play(card(n));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library = vec![card("Forest"), card("Plains")];
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
#[test]
fn animated_lands_keep_mana_and_identity_and_lose_their_creature_types_at_cleanup() {
    let mut g = game(player(&["Mutavault", "Wastes"], &[]), Player::default());
    let body = &g.player(One).battlefield[0];
    let id = body.id;
    let physical = body.card.game_id;
    let source = PermanentRef {
        controller: One,
        id,
    };
    g.activate_animation(source).unwrap();
    assert!(!g.player(One).battlefield[0].card.has_type("Creature"));
    assert!(g.player(One).battlefield[1].tapped);
    g.resolve_top().unwrap();
    let b = &g.player(One).battlefield[0];
    assert_eq!(b.power_toughness(), Some((2, 2)));
    assert!(b.card.is_land() && b.card.mana_production().is_some());
    for ty in ["Time Lord", "Zombie", "Assembly-Worker", "Wall", "Bird"] {
        assert!(b.card.has_type(ty));
    }
    for ty in ["Snow", "Forest", "Vehicle", "Artifact"] {
        assert!(!b.card.has_type(ty));
    }
    g.phase = Phase::End;
    g.advance().unwrap();
    let b = &g.player(One).battlefield[0];
    assert_eq!((b.id, b.card.game_id), (id, physical));
    assert_eq!(b.power_toughness(), None);
    assert!(!b.card.has_type("Zombie"));
}
#[test]
fn a_clone_of_an_animated_land_enters_as_the_unanimated_land() {
    let mut g = game(
        player(
            &[
                "Mutavault",
                "Island",
                "Island",
                "Island",
                "Island",
                "Island",
            ],
            &["Clone"],
        ),
        Player::default(),
    );
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.activate_animation(source).unwrap();
    g.resolve_top().unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_clone(Some(source)).unwrap();
    let b = g.player(One).battlefield.last().unwrap();
    assert!(b.card.is_land() && b.card.self_animation.is_some());
    assert_eq!(b.power_toughness(), None);
}
#[test]
fn a_land_played_this_turn_can_animate_but_cannot_attack_without_haste() {
    let mut g = game(player(&["Island"], &["Mutavault"]), Player::default());
    g.play_land(0).unwrap();
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    assert_eq!(g.animation_problem(One, source), Some("manland-wasted"));
    g.activate_animation(source).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield[1].summoning_sick);
    g.phase = Phase::Combat;
    assert!(g.begin_attacks(&[1], |_| true).is_err());
}
#[test]
fn crew_costs_tap_distinct_creatures_and_stifle_leaves_them_tapped() {
    let mut g = game(
        player(&["Smuggler's Copter", "Grizzly Bears", "Island"], &[]),
        player(&["Island"], &["Stifle"]),
    );
    let board = &g.player(One).battlefield;
    let source = PermanentRef {
        controller: One,
        id: board[0].id,
    };
    let bear = board[1].id;
    let land = board[2].id;
    for ids in [vec![], vec![bear, bear], vec![source.id], vec![land]] {
        assert!(
            g.activate_tapping_creatures(&Activation {
                source,
                creatures: ids
            })
            .is_err()
        );
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.activate_tapping_creatures(&Activation {
        source,
        creatures: vec![bear],
    })
    .unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), None);
    let target = g.stack_targets().next_back().unwrap().1;
    g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield[1].tapped);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), None);
}
#[test]
fn attacking_and_blocking_copters_can_decline_the_loot_or_discard_the_drawn_card() {
    for attacking in [true, false] {
        let crew = player(&["Smuggler's Copter", "Grizzly Bears"], &["Island"]);
        let foe = player(&["Centaur Courser"], &[]);
        let (mut g, controller) = if attacking {
            (game(crew, foe), One)
        } else {
            (game(foe, crew), Two)
        };
        let b = &g.player(controller).battlefield;
        let source = PermanentRef {
            controller,
            id: b[0].id,
        };
        g.activate_tapping_creatures(&Activation {
            source,
            creatures: vec![b[1].id],
        })
        .unwrap();
        g.resolve_top().unwrap();
        g.phase = Phase::Combat;
        g.declare_attackers(&[0], |_| true).unwrap();
        if !attacking {
            g.declare_blocks_with_priority(&[Attack {
                attacker: 0,
                blockers: vec![0],
            }])
            .unwrap();
        }
        assert_eq!(g.stack_size(), 1);
        let mut decline = g.clone();
        decline.resolve_combat_loot(false, None).unwrap();
        assert_eq!(decline.player(controller).hand.len(), 1);
        assert!(g.resolve_combat_loot(true, Some(2)).is_err());
        assert_eq!(g.player(controller).library.len(), 2);
        assert_eq!(g.stack_size(), 1);
        g.resolve_combat_loot(true, Some(1)).unwrap();
        assert_eq!(g.player(controller).hand[0].name, "Island");
        assert_eq!(g.player(controller).graveyard[0].name, "Plains");
    }
}
#[test]
fn saddling_creates_a_sheep_only_after_the_saddled_mount_attacks() {
    let mut g = game(
        player(&["Bridled Bighorn", "Grizzly Bears"], &[]),
        Player::default(),
    );
    let b = &g.player(One).battlefield;
    let action = Activation {
        source: PermanentRef {
            controller: One,
            id: b[0].id,
        },
        creatures: vec![b[1].id],
    };
    let mut plain = g.clone();
    plain.phase = Phase::Combat;
    plain.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(plain.stack_size(), 0);
    g.activate_tapping_creatures(&action).unwrap();
    assert!(!g.player(One).battlefield[0].saddled);
    g.resolve_top().unwrap();
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    let token = g.player(One).battlefield.last().unwrap();
    assert!(token.card.is_token && token.card.has_type("Sheep"));
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(!g.player(One).battlefield[0].saddled);
}
#[test]
fn station_uses_a_single_counter_placement_and_keeps_the_creature_across_turns() {
    let mut g = game(
        player(
            &["Wurmwall Sweeper", "Grizzly Bears", "Doubling Season"],
            &[],
        ),
        Player::default(),
    );
    let b = &g.player(One).battlefield;
    let action = Activation {
        source: PermanentRef {
            controller: One,
            id: b[0].id,
        },
        creatures: vec![b[1].id],
    };
    g.phase = Phase::Combat;
    assert!(g.activate_tapping_creatures(&action).is_err());
    g.phase = Phase::Main2;
    g.activate_tapping_creatures(&action).unwrap();
    assert_eq!(g.player(One).battlefield[0].charge_counters, 0);
    g.resolve_top().unwrap();
    let b = &g.player(One).battlefield[0];
    assert_eq!(b.charge_counters, 4);
    assert!(b.card.keywords.flying && b.card.has_type("Spacecraft"));
    assert_eq!(b.power_toughness(), Some((2, 2)));
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
}
#[test]
fn changeling_in_other_zones_confers_every_creature_type() {
    let c = card("Universal Automaton");
    for t in ["Assembly-Worker", "Zombie", "Time Lord"] {
        assert!(c.has_type(t));
    }
    assert!(!c.has_type("Vehicle") && !c.has_type("Plains"));
}

#[test]
fn a_pack_rat_token_can_copy_itself_and_all_copies_count_rats_on_their_side() {
    let mut g = game(
        player(
            &[
                "Pack Rat",
                "Doubling Season",
                "Swamp",
                "Swamp",
                "Swamp",
                "Swamp",
                "Swamp",
                "Swamp",
            ],
            &["Forest", "Plains"],
        ),
        player(&["Pack Rat"], &[]),
    );
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.activate_discard_to_copy(source, 0).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Forest");
    assert_eq!(g.player(One).hand.len(), 1);
    g.resolve_top().unwrap();
    let token = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.is_token)
        .unwrap();
    assert_eq!(token.power_toughness(), Some((3, 3)));
    let token_ref = PermanentRef {
        controller: One,
        id: token.id,
    };
    g.activate_discard_to_copy(token_ref, 0).unwrap();
    g.resolve_top().unwrap();
    let rats: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.name == "Pack Rat")
        .collect();
    assert_eq!(rats.len(), 5);
    assert!(rats.iter().all(|b| b.power_toughness() == Some((5, 5))));
    let distinct_ids: std::collections::HashSet<_> =
        rats.iter().map(|b| b.card.game_id.unwrap()).collect();
    assert_eq!(distinct_ids.len(), 5);
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((1, 1)));
}

#[test]
fn an_unpayable_pack_rat_activation_preserves_the_discard_and_mana() {
    let mut g = game(
        player(&["Pack Rat", "Swamp", "Swamp"], &["Forest"]),
        Player::default(),
    );
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    assert!(g.activate_discard_to_copy(source, 0).is_err());
    assert_eq!(g.player(One).hand[0].name, "Forest");
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn spirit_guide_mana_reserves_the_card_discarded_to_pack_rat() {
    let mut g = game(
        player(
            &["Pack Rat", "Swamp", "Swamp"],
            &["Elvish Spirit Guide", "Forest"],
        ),
        Player::default(),
    );
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    assert!(g.activate_discard_to_copy(source, 0).is_err());
    assert_eq!(g.player(One).hand.len(), 2);
    g.activate_discard_to_copy(source, 1).unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).exile[0].name, "Elvish Spirit Guide");
    assert_eq!(g.player(One).graveyard[0].name, "Forest");
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().power_toughness(),
        Some((2, 2))
    );
}

#[test]
fn a_dragon_pumps_twice_to_trade_for_a_seven_toughness_blocker() {
    use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
    let mut g = game(
        player(
            &[
                "Shivan Dragon",
                "Mountain",
                "Mountain",
                "Mountain",
                "Mountain",
            ],
            &[],
        ),
        player(&["Goliath Sphinx"], &[]),
    );
    g.phase = Phase::Combat;
    let dragon = g.player(One).battlefield[0].id;
    g.begin_attacks(&[0], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    for _ in 0..2 {
        assert_eq!(
            choose_priority_play(&mut g, One, policy),
            Some(PriorityPlay::PumpSelf(dragon))
        );
        g.activate_self_pump(One, dragon).unwrap();
        g.resolve_stack().unwrap();
    }
    assert_eq!(choose_priority_play(&mut g, One, policy), None);
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Shivan Dragon");
    assert_eq!(g.player(Two).graveyard[0].name, "Goliath Sphinx");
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
fn bloodrush_uses_the_attacking_target_and_tramples_only_until_cleanup() {
    use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
    let mut g = game(
        player(
            &["Grizzly Bears", "Mountain", "Forest"],
            &["Ghor-Clan Rampager"],
        ),
        player(&["Hill Giant"], &[]),
    );
    let target = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    assert!(g.activate_bloodrush(One, 0, target).is_err());
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    assert!(g.discovers_bloodrush(One, 0));
    assert_eq!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::Bloodrush { index: 0, target })
    );
    g.activate_bloodrush(One, 0, target).unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).graveyard[0].name, "Ghor-Clan Rampager");
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((6, 6)));
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(g.player(Two).graveyard[0].name, "Hill Giant");
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
}

#[test]
fn granting_first_strike_after_early_damage_still_allows_normal_damage() {
    let mut g = game(
        player(
            &[
                "Grizzly Bears",
                "White Knight",
                "Mountain",
                "Mountain",
                "Forest",
            ],
            &["Viashino Shanktail"],
        ),
        Player::default(),
    );
    g.phase = Phase::Combat;
    g.begin_attacks(&[0, 1], |_| true).unwrap();
    g.declare_blocks(&[
        Attack {
            attacker: 0,
            blockers: vec![],
        },
        Attack {
            attacker: 1,
            blockers: vec![],
        },
    ])
    .unwrap();
    g.advance_combat_damage().unwrap();
    assert_eq!(g.player(Two).life, 18);
    g.activate_bloodrush(
        One,
        0,
        PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    g.advance_combat_damage().unwrap();
    assert_eq!(g.player(Two).life, 13);
}

#[test]
fn the_defender_can_bloodrush_an_opposing_attacker_and_its_discard_survives_stifle() {
    let mut g = game(
        player(&["Grizzly Bears", "Island"], &["Stifle"]),
        player(&["Forest"], &["Wasteland Viper"]),
    );
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    let target = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.activate_bloodrush(Two, 0, target).unwrap();
    let pending = g.stack_targets().next_back().unwrap().1;
    g.cast_with_priority(One, CastFrom::Hand(0), pending, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Wasteland Viper");
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
    assert!(!g.player(One).battlefield[0].has_deathtouch());
}

#[test]
fn pyrewild_shaman_triggers_once_for_two_attackers_and_the_payment_is_optional() {
    for (pay, lands, returned) in [(true, 3, true), (false, 3, false), (true, 2, false)] {
        let mut p = player(&["Grizzly Bears", "Grizzly Bears"], &[]);
        for _ in 0..lands {
            p.put_in_play(card("Mountain"));
        }
        p.graveyard.push(card("Pyrewild Shaman"));
        let mut g = game(p, Player::default());
        g.phase = Phase::Combat;
        g.begin_attacks(&[0, 1], |_| true).unwrap();
        g.declare_blocks(&[
            Attack {
                attacker: 0,
                blockers: vec![],
            },
            Attack {
                attacker: 1,
                blockers: vec![],
            },
        ])
        .unwrap();
        g.advance_combat_damage().unwrap();
        assert_eq!(g.player(Two).life, 16);
        assert_eq!(g.stack_size(), 1);
        g.resolve_combat_graveyard_return(pay).unwrap();
        assert_eq!(g.player(One).hand.len(), usize::from(returned));
        assert_eq!(g.player(One).graveyard.len(), usize::from(!returned));
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            if returned { 5 } else { 2 }
        );
    }
}

#[test]
fn the_ai_keeps_bloodrush_if_the_blocker_already_dies_without_it() {
    use forge_native::duel::{AiPolicy, choose_priority_play};
    let mut g = game(
        player(&["Hill Giant", "Mountain"], &["Rubblebelt Maaka"]),
        player(&["Llanowar Elves"], &[]),
    );
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    assert_eq!(choose_priority_play(&mut g, One, AiPolicy::default()), None);
    assert_eq!(g.player(One).hand[0].name, "Rubblebelt Maaka");
}
