use super::installed_card;
use forge_native::{
    duel::{PriorityPlay, simulation_plan},
    game::{
        CastFrom, Game, Phase,
        Seat::{One, Two},
        Target,
    },
};
fn position(board: &[&str], hand: &[&str], opponents: &[&str], life: i32) -> Game<'static> {
    use forge_native::game::{Player, card_identity::PlayerZone};
    let mut opponent = Player::default();
    opponent.life = life;
    let mut g = Game::with_starting_player([opponent, Player::default()], Two);
    for (seat, zone, names) in [
        (Two, PlayerZone::Battlefield, board),
        (Two, PlayerZone::Hand, hand),
        (One, PlayerZone::Battlefield, opponents),
    ] {
        for name in names {
            g.add_card_to_zone(seat, zone, installed_card(name));
        }
    }
    g.phase = Phase::Main2;
    g
}
#[test]
fn testXIsTheLargestPayableCMC() {
    use forge_native::game::card_identity::PlayerZone;
    for tutor in ["Green Sun's Zenith", "Chord of Calling", "Nature's Rhythm"] {
        let mut game = position(
            &[
                "Forest", "Forest", "Forest", "Mountain", "Mountain", "Mountain", "Plains",
                "Plains", "Plains",
            ],
            &[tutor],
            &[],
            20,
        );
        for creature in [
            "Birds of Paradise",
            "Grizzly Bears",
            "Endurance",
            "Apex Devastator",
            "Emrakul, the Aeons Torn",
        ] {
            game.add_card_to_zone(Two, PlayerZone::Library, installed_card(creature));
        }
        game.check_state_effects();
        let plan = simulation_plan(&game, Two);
        let (source, target) = match &plan.decisions.first().expect(tutor).action {
            PriorityPlay::Cast(source, target) => (*source, *target),
            other => panic!("expected a tutor cast, got {other:?}"),
        };
        game.try_ai_cast(source, |_| target).unwrap();
        let spell = game.stack_cards().next().unwrap();
        assert_eq!(spell.name, tutor);
        assert_eq!(spell.x_paid, 3, "{tutor}");
    }
}
#[test]
fn testPickingLethalDamage() {
    let g = position(&["Mountain"], &["Shock"], &["Runeclaw Bear"], 2);
    let p = simulation_plan(&g, Two);
    assert_eq!(
        p.decisions[0].action,
        PriorityPlay::Cast(CastFrom::Hand(0), Target::Player(One))
    );
}
#[test]
fn testChoicesResultingFromRandomEffects() {
    use forge_native::game::card_identity::PlayerZone;
    let mut game = position(
        &["Mountain"; 3],
        &["Chaos Warp"],
        &["Plains", "Mountain", "Forest", "Raving Oni-Slave"],
        20,
    );
    for name in ["Chaos Warp", "Island", "Swamp", "Pilgrim's Eye"] {
        game.add_card_to_zone(One, PlayerZone::Library, installed_card(name));
    }
    let target = Target::Creature {
        controller: One,
        id: game.player(One).battlefield[3].id,
    };
    for seed in 0..100 {
        game.set_random_seed(seed);
        let plan = simulation_plan(&game, Two);
        let play = plan
            .decisions
            .first()
            .expect("the picker should cast Chaos Warp");
        assert_eq!(play.card, game.player(Two).hand[0].game_id.unwrap());
        assert_eq!(
            play.action,
            PriorityPlay::Cast(CastFrom::Hand(0), target),
            "seed {seed}"
        );
    }
}
#[test]
fn testPickingKillingCreature() {
    let g = position(&["Mountain"], &["Shock"], &["Runeclaw Bear"], 20);
    let p = simulation_plan(&g, Two);
    assert_eq!(
        p.decisions[0].action,
        PriorityPlay::Cast(
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id: g.player(One).battlefield[0].id
            }
        )
    );
}
#[test]
fn testNoSimulationsWhenNoTargets() {
    let g = position(&["Forest"; 2], &["Counterspell", "Unsummon"], &[], 20);
    let p = simulation_plan(&g, Two);
    assert!(p.decisions.is_empty());
    assert_eq!(p.simulations, 0);
}
#[test]
fn testLandDropPruning() {
    let g = position(&[], &["Island"; 3], &[], 20);
    let p = simulation_plan(&g, Two);
    assert!(matches!(
        p.decisions.first().map(|d| d.action.clone()),
        Some(PriorityPlay::Land(_))
    ));
    assert_eq!(p.simulations, 1);
}

#[test]
fn playTaplandIfNoPlays() {
    let mut g = position(
        &["Forest"],
        &["Forest", "Simic Guildgate", "Centaur Courser"],
        &[],
        20,
    );
    g.phase = Phase::Main1;
    assert_eq!(
        simulation_plan(&g, Two).decisions[0].card,
        g.player(Two).hand[1].game_id.unwrap()
    );
}

#[test]
fn testSequenceStartingWithPlayingLand() {
    let mut g = position(&[], &["Mountain", "Shock"], &["Runeclaw Bear"], 20);
    g.phase = Phase::Main1;
    let plan = simulation_plan(&g, Two);
    assert_eq!(plan.decisions.len(), 2);
    let first = &plan.decisions[0];
    assert_eq!(first.action, PriorityPlay::Land(0));
    assert_eq!(first.card, g.player(Two).hand[0].game_id.unwrap());
    assert_eq!(
        first.description(&g, true).as_deref(),
        Some("Mountain (1) -> Play land")
    );
    let second = &plan.decisions[1];
    assert_eq!(
        second.description(&g, false).as_deref(),
        Some("Shock deals 2 damage to any target.")
    );
    assert_eq!(
        second.action,
        PriorityPlay::Cast(
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id: g.player(One).battlefield[0].id
            }
        )
    );
}
#[test]
fn testPlayingLandAfterSpell() {
    let mut g = position(
        &["Island", "Island", "Forest", "Forest", "Forest"],
        &["Tatyova, Benthic Druid", "Forest"],
        &[],
        20,
    );
    g.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Library,
        installed_card("Forest"),
    );
    g.phase = Phase::Main1;
    let plan = simulation_plan(&g, Two);
    assert_eq!(plan.decisions.len(), 2);
    assert_eq!(
        plan.decisions[0].card,
        g.player(Two).hand[0].game_id.unwrap()
    );
    assert_eq!(
        plan.decisions[0].description(&g, false).as_deref(),
        Some("Tatyova, Benthic Druid - Creature 3 / 3")
    );
    assert_eq!(
        plan.decisions[1].description(&g, false).as_deref(),
        Some("Play land")
    );
}

#[test]
fn testSpellCantTargetSelf() {
    let g = position(
        &["Forest", "Island"],
        &["Unsubstantiate"],
        &["Flying Men"],
        20,
    );
    let plan = simulation_plan(&g, Two);
    assert_eq!(
        plan.decisions[0].action,
        PriorityPlay::Cast(
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id: g.player(One).battlefield[0].id
            }
        )
    );
    assert_eq!(plan.simulations, 1);
}

#[test]
fn testModalSpellCantTargetSelf() {
    let g = position(
        &["Forest", "Island", "Runeclaw Bear"],
        &["Decisive Denial"],
        &["Flying Men"],
        20,
    );
    let plan = simulation_plan(&g, Two);
    assert_eq!(plan.simulations, 1);
    assert!(
        matches!(&plan.decisions[0].action, PriorityPlay::Modal(_, modes) if modes[0].targets.len() == 2)
    );
}
#[test]
fn testModalSpellNoTargetsForModeWithSubAbility() {
    let g = position(&["Forest", "Island", "Mountain"], &["Temur Charm"], &[], 20);
    assert_eq!(simulation_plan(&g, Two).simulations, 1);
}
#[test]
fn testModalSpellNoTargetsForAnyModes() {
    let g = position(&["Swamp", "Island"], &["Drown in the Loch"], &[], 20);
    let plan = simulation_plan(&g, Two);
    assert_eq!(plan.simulations, 1);
    assert!(plan.decisions.is_empty());
}
fn first_mode(lands: &[&str], name: &str, opponents: &[&str], life: i32) -> String {
    let g = position(lands, &[name], opponents, life);
    let plan = simulation_plan(&g, Two);
    assert_eq!(
        plan.decisions[0].card,
        g.player(Two).hand[0].game_id.unwrap()
    );
    plan.decisions[0].mode_description(&g).unwrap()
}
#[test]
fn testModeSelection() {
    assert_eq!(
        first_mode(
            &["Plains", "Island", "Swamp"],
            "Dromar's Charm",
            &["Runeclaw Bear"],
            20
        ),
        "Dromar's Charm -> Target creature gets -2/-2 until end of turn."
    );
}
#[test]
fn testModeSelection2() {
    assert_eq!(
        first_mode(&["Plains", "Island", "Swamp"], "Dromar's Charm", &[], 20),
        "Dromar's Charm -> You gain 5 life."
    );
}
#[test]
fn testMultipleModes() {
    assert_eq!(
        first_mode(&["Mountain"; 4], "Fiery Confluence", &["Runeclaw Bear"], 20),
        "Fiery Confluence -> Fiery Confluence deals 1 damage to each creature. Fiery Confluence deals 1 damage to each creature. Fiery Confluence deals 2 damage to each opponent."
    );
}
#[test]
fn testMultipleModes2() {
    assert_eq!(
        first_mode(&["Mountain"; 4], "Fiery Confluence", &["Runeclaw Bear"], 6),
        "Fiery Confluence -> Fiery Confluence deals 2 damage to each opponent. Fiery Confluence deals 2 damage to each opponent. Fiery Confluence deals 2 damage to each opponent."
    );
}
#[test]
fn playManalessLands() {
    let mut g = position(&[], &["Maze of Ith"], &[], 20);
    g.phase = Phase::Main1;
    assert_eq!(
        simulation_plan(&g, Two).decisions[0].card,
        g.player(Two).hand[0].game_id.unwrap()
    );
}
#[test]
fn playBasicOverUtility() {
    let mut g = position(&[], &["Rogue's Passage", "Forest"], &[], 20);
    g.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Library,
        installed_card("Grizzly Bears"),
    );
    g.phase = Phase::Main1;
    assert_eq!(
        simulation_plan(&g, Two).decisions[0].card,
        g.player(Two).hand[1].game_id.unwrap()
    );
}
#[test]
fn playBouncelandIfNoPlays() {
    let mut g = position(
        &["Forest"],
        &["Forest", "Simic Growth Chamber", "Centaur Courser"],
        &[],
        20,
    );
    g.phase = Phase::Main1;
    let plan = simulation_plan(&g, Two);
    assert_eq!(
        plan.decisions[0].card,
        g.player(Two).hand[1].game_id.unwrap()
    );
}
#[test]
fn playTronOverBasic() {
    let mut g = position(
        &["Urza's Tower", "Urza's Mine"],
        &["Forest", "Urza's Power Plant", "Opt"],
        &[],
        20,
    );
    g.phase = Phase::Main1;
    let plan = simulation_plan(&g, Two);
    assert_eq!(
        plan.decisions[0].card,
        g.player(Two).hand[1].game_id.unwrap()
    );
}

fn permanent_target(g: &Game, seat: forge_native::game::Seat, name: &str) -> Target {
    Target::Creature {
        controller: seat,
        id: g
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}

fn chosen_clauses(g: &Game, plan: &forge_native::duel::SimulationPlan) -> Vec<Target> {
    let play = &plan.decisions[0];
    assert_eq!(play.card, g.player(Two).hand[0].game_id.unwrap());
    let PriorityPlay::TargetClauses(CastFrom::Hand(0), clauses) = &play.action else {
        panic!("expected a spell with targeted clauses");
    };
    clauses
        .iter()
        .enumerate()
        .map(|(i, c)| {
            assert_eq!(c.index, i);
            let [(target, 1)] = *c.targets.as_slice() else {
                panic!("one target per clause");
            };
            target
        })
        .collect()
}

#[test]
fn testMultipleTargets() {
    let g = position(
        &["Mountain"; 2],
        &["Arc Trail"],
        &["Runeclaw Bear", "Flying Men"],
        20,
    );
    let selected = chosen_clauses(&g, &simulation_plan(&g, Two));
    assert_eq!(
        selected,
        [
            permanent_target(&g, One, "Runeclaw Bear"),
            permanent_target(&g, One, "Flying Men")
        ]
    );
    let clauses = g.player(Two).hand[0].target_clauses.as_ref().unwrap();
    assert_eq!(clauses.damage_per_target(0), Some(2));
    assert_eq!(clauses.damage_per_target(1), Some(1));
}

#[test]
fn threeDistinctTargetSpell() {
    let mut own = vec!["Forest"; 5];
    own.extend(["Forest Bear", "Runeclaw Bear", "Grizzly Bears"]);
    let g = position(
        &own,
        &["Incremental Growth"],
        &["Flying Men", "Water Elemental"],
        20,
    );
    let plan = simulation_plan(&g, Two);
    let selected = chosen_clauses(&g, &plan);
    assert_eq!(selected.len(), 3);
    for name in ["Forest Bear", "Runeclaw Bear", "Grizzly Bears"] {
        assert!(selected.contains(&permanent_target(&g, Two, name)));
    }
    assert_eq!(plan.simulations, 60);
}

#[test]
fn threeDistinctTargetSpellCantBeCast() {
    let mut own = vec!["Forest"; 5];
    own.push("Forest Bear");
    let g = position(&own, &["Incremental Growth"], &["Flying Men"], 20);
    assert!(simulation_plan(&g, Two).decisions.is_empty());
}

#[test]
fn correctTargetChoicesWithTwoTargetSpell() {
    let g = position(
        &[
            "Swamp",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest Bear",
        ],
        &["Rites of Reaping"],
        &["Flying Men", "Water Elemental"],
        20,
    );
    assert_eq!(
        chosen_clauses(&g, &simulation_plan(&g, Two)),
        [
            permanent_target(&g, Two, "Forest Bear"),
            permanent_target(&g, One, "Flying Men")
        ]
    );
}

fn first_main_with_attackers(own: &[&str], spell: &str) -> Game<'static> {
    use forge_native::game::Player;
    let mut p = Player::default();
    let mut q = Player::default();
    q.life = 2;
    q.put_in_play(installed_card("Fugitive Wizard"));
    for name in own {
        p.put_in_play(installed_card(name));
    }
    for b in &mut p.battlefield {
        b.summoning_sick = false;
    }
    p.hand.push(installed_card(spell));
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Main1;
    g
}

#[test]
fn testPlayingPumpSpellsAfterBlocks() {
    use forge_native::game::Attack;
    let mut g =
        first_main_with_attackers(&["Gray Ogre", "Dwarven Trader", "Mountain"], "Brute Force");
    let target = permanent_target(&g, Two, "Dwarven Trader");
    assert!(simulation_plan(&g, Two).decisions.is_empty());
    g.phase = Phase::Combat;
    assert!(simulation_plan(&g, Two).decisions.is_empty());
    g.begin_attacks(&[0, 1], |_| true).unwrap();
    assert!(simulation_plan(&g, Two).decisions.is_empty());
    g.declare_blocks(&[
        Attack {
            attacker: 0,
            blockers: vec![0],
        },
        Attack {
            attacker: 1,
            blockers: vec![],
        },
    ])
    .unwrap();
    let plan = simulation_plan(&g, Two);
    let play = &plan.decisions[0];
    assert_eq!(
        play.description(&g, false).as_deref(),
        Some("Target creature gets +3/+3 until end of turn.")
    );
    assert_eq!(play.action, PriorityPlay::Cast(CastFrom::Hand(0), target));
}

#[test]
fn testPlayingRemovalBeforeBlocks() {
    let g = first_main_with_attackers(&["Dwarven Trader", "Swamp", "Swamp"], "Doom Blade");
    let plan = simulation_plan(&g, Two);
    let play = &plan.decisions[0];
    assert_eq!(
        play.description(&g, false).as_deref(),
        Some("Destroy target nonblack creature.")
    );
    assert_eq!(
        play.action,
        PriorityPlay::Cast(
            CastFrom::Hand(0),
            permanent_target(&g, One, "Fugitive Wizard")
        )
    );
}

#[test]
fn doesNotAnimateTappedManland() {
    use forge_native::game::Player;
    let mut p = Player::default();
    for n in ["Pack Rat", "Swamp", "Swamp", "Mutavault"] {
        p.put_in_play(installed_card(n));
    }
    p.battlefield[3].tapped = true;
    let vault = p.battlefield[3].card.name;
    let mut g = Game::with_starting_player([Player::default(), p], Two);
    g.phase = Phase::Main1;
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((1, 1)));
    let plan = simulation_plan(&g, Two);
    assert!(
        plan.decisions
            .first()
            .is_none_or(|play| g.card_by_id(play.card).unwrap().name != vault)
    );
}

#[test]
fn testPlayRememberedCardsLand() {
    let mut game = position(
        &["Mountain"; 2],
        &["Abbot of Keral Keep", "Lightning Bolt"],
        &[],
        20,
    );
    game.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Library,
        installed_card("Mountain"),
    );
    game.check_state_effects();
    let plan = simulation_plan(&game, Two);
    let first = &plan.decisions[0];
    assert_eq!(
        first.action,
        PriorityPlay::Cast(CastFrom::Hand(0), Target::None)
    );
    assert_eq!(first.card, game.player(Two).hand[0].game_id.unwrap());
    assert_eq!(plan.decisions.len(), 3, "{:?}", plan.decisions);
    assert_eq!(
        plan.decisions[1].description(&game, true).as_deref(),
        Some("Mountain (5) -> Play land by Abbot of Keral Keep (3)")
    );
    assert_eq!(
        plan.decisions[2].description(&game, false).as_deref(),
        Some("Lightning Bolt deals 3 damage to any target.")
    );
}

#[test]
fn testPlayRememberedCardsSpell() {
    let mut game = position(&["Mountain"; 3], &["Abbot of Keral Keep"], &[], 20);
    game.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Library,
        installed_card("Lightning Bolt"),
    );
    game.check_state_effects();
    let plan = simulation_plan(&game, Two);
    let first = &plan.decisions[0];
    assert_eq!(
        first.action,
        PriorityPlay::Cast(CastFrom::Hand(0), Target::None)
    );
    assert_eq!(first.card, game.player(Two).hand[0].game_id.unwrap());
    assert_eq!(plan.decisions.len(), 2, "{:?}", plan.decisions);
    assert!(
        plan.decisions[1]
            .description(&game, false)
            .unwrap()
            .starts_with("Lightning Bolt deals 3 damage to any target.")
    );
}

#[test]
fn testPlayingSorceryPumpSpellsBeforeBlocks() {
    let game = first_main_with_attackers(
        &["Dwarven Trader", "Kird Ape", "Mountain"],
        "Furor of the Bitten",
    );
    let plan = simulation_plan(&game, Two);
    let play = plan.decisions.first().expect("a main-phase aura cast");
    assert_eq!(play.card, game.player(Two).hand[0].game_id.unwrap());
    assert_eq!(
        play.action,
        PriorityPlay::Cast(
            CastFrom::Hand(0),
            permanent_target(&game, Two, "Dwarven Trader")
        )
    );
}

#[test]
fn testLandSearchForCombo() {
    use forge_native::game::{card_identity::PlayerZone, depths::PermanentRef};
    let mut game = position(
        &["Forest", "Thespian's Stage", "Dark Depths"],
        &["Crop Rotation"],
        &[],
        20,
    );
    for name in ["Forest", "Urborg, Tomb of Yawgmoth", "Swamp"] {
        game.add_card_to_zone(Two, PlayerZone::Library, installed_card(name));
    }
    game.check_state_effects();
    let board = &game.player(Two).battlefield;
    assert_eq!(board[2].ice_counters, 10);
    let plan = simulation_plan(&game, Two);
    let first = plan
        .decisions
        .first()
        .expect("Crop Rotation should lead to Marit Lage");
    assert_eq!(first.card, game.player(Two).hand[0].game_id.unwrap());
    assert_eq!(
        first.land_search_choices(&game),
        Some(["Forest", "Urborg, Tomb of Yawgmoth"])
    );
    let second = &plan.decisions[1];
    assert_eq!(
        second.description(&game, false).as_deref(),
        Some(
            "{2}, {T}: Thespian's Stage becomes a copy of target land, except it has this ability."
        )
    );
    assert_eq!(
        second.action,
        PriorityPlay::PermanentAbility {
            source: PermanentRef {
                controller: Two,
                id: board[1].id
            },
            action: forge_native::game::depths::Action::CopyLand(PermanentRef {
                controller: Two,
                id: board[2].id
            }),
        }
    );
}

#[test]
fn targetUtilityLandOverRainbow() {
    use forge_native::game::{
        CombatStep,
        card_identity::PlayerZone,
        depths::{Action, PermanentRef},
    };
    let mut game = position(
        &[],
        &[],
        &["Forest", "Breeding Pool", "Mana Confluence", "Mutavault"],
        20,
    );
    game.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Strip Mine"));
    game.phase = Phase::Combat;
    game.combat_step = CombatStep::DeclareBlockers;
    game.check_state_effects();
    let plan = simulation_plan(&game, Two);
    let play = plan
        .decisions
        .first()
        .expect("Strip Mine should destroy a land");
    assert_eq!(
        play.action,
        PriorityPlay::PermanentAbility {
            source: PermanentRef {
                controller: Two,
                id: game.player(Two).battlefield[0].id
            },
            action: Action::DestroyLand(PermanentRef {
                controller: One,
                id: game.player(One).battlefield[3].id
            }),
        }
    );
}

#[test]
fn testPithingNeedlePreventsAbilitiesFromBeingChosen() {
    use forge_native::game::{
        card_identity::PlayerZone, cast_restriction::EntryChoice, depths::PermanentRef,
    };
    let mut game = position(&["Goblin Bombardment", "Flying Men"], &[], &[], 1);
    let bombardment = game.player(Two).battlefield[0].id;
    let creature = game.player(Two).battlefield[1].id;
    let lethal = PriorityPlay::SacrificeForDamage {
        source: bombardment,
        creature,
        target: Target::Player(One),
    };
    let assert_lethal = |game: &mut Game| {
        game.check_state_effects();
        let plan = simulation_plan(game, Two);
        assert_eq!(plan.decisions.first().map(|d| &d.action), Some(&lethal));
        assert_eq!(
            plan.decisions[0].card,
            game.player(Two).battlefield[0].card.game_id.unwrap()
        );
    };
    assert_lethal(&mut game);
    game.with_entry_choices(
        &[(One, EntryChoice::Name(&installed_card("Flooded Strand")))],
        |g| {
            g.add_card_to_zone(
                One,
                PlayerZone::Battlefield,
                installed_card("Pithing Needle"),
            );
            Ok(())
        },
    )
    .unwrap();
    assert_lethal(&mut game);
    let needle = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    game.add_named_card(needle, &installed_card("Goblin Bombardment"))
        .unwrap();
    game.check_state_effects();
    assert!(simulation_plan(&game, Two).decisions.is_empty());
}
