use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        modal::ModeChoice,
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
fn player(lands: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in lands {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library.push(card("Island"));
    p
}
fn mode(c: &Card, prefix: &str) -> usize {
    c.modal
        .as_ref()
        .unwrap()
        .modes
        .iter()
        .position(|m| m.description.starts_with(prefix))
        .unwrap()
}

#[test]
fn losing_the_only_target_of_cryptic_command_also_skips_the_draw() {
    let mut g = Game::new([
        player(&["Island"; 4], &["Cryptic Command"]),
        player(
            &["Mountain", "Island", "Island"],
            &["Shock", "Unsubstantiate"],
        ),
    ]);
    g.phase = Phase::Main2;
    g.cast_with_priority(Two, CastFrom::Hand(0), One.into(), 0)
        .unwrap();
    let shock = Target::Spell(g.top_spell_id().unwrap());
    let command = &g.player(One).hand[0];
    let draw = ModeChoice::untargeted(mode(command, "Draw"));
    let counter = ModeChoice::targeted(mode(command, "Counter"), shock);
    assert!(
        g.cast_modal(One, CastFrom::Hand(0), &[draw.clone(), draw.clone()])
            .is_err()
    );
    g.cast_modal(One, CastFrom::Hand(0), &[draw, counter])
        .unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), shock, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.player(One).library.len(), 1);
    assert_eq!(g.player(Two).hand[0].name, "Shock");
}

#[test]
fn divided_modal_counters_keep_the_announced_shares_when_one_recipient_leaves() {
    let mut g = Game::new([
        player(
            &[
                "Plains",
                "Swamp",
                "Forest",
                "Runeclaw Bear",
                "Raging Goblin",
            ],
            &["Abzan Charm"],
        ),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    let index = mode(&g.player(One).hand[0], "Distribute");
    let id = g.player(One).battlefield[3].id;
    let bear = Target::Creature {
        controller: One,
        id,
    };
    let goblin = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[4].id,
    };
    for targets in [
        vec![(bear, 1)],
        vec![(bear, 0), (goblin, 2)],
        vec![(bear, 1), (bear, 1)],
    ] {
        assert!(
            g.cast_modal(One, CastFrom::Hand(0), &[ModeChoice { index, targets }])
                .is_err()
        );
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.cast_modal(
        One,
        CastFrom::Hand(0),
        &[ModeChoice {
            index,
            targets: vec![(bear, 1), (goblin, 1)],
        }],
    )
    .unwrap();
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[3].plus_one_counters, 1);
}

fn body(g: &Game, seat: forge_native::game::Seat, index: usize) -> Target {
    Target::Creature {
        controller: seat,
        id: g.player(seat).battlefield[index].id,
    }
}

#[test]
fn hunt_the_hunter_checks_both_creatures_colors_and_controllers_before_payment() {
    let mut game = Game::new([
        player(
            &["Forest", "Grizzly Bears", "Hill Giant"],
            &["Hunt the Hunter"],
        ),
        player(&["Runeclaw Bear", "Hill Giant"], &[]),
    ]);
    game.phase = Phase::Main1;
    let [bear, giant, enemy_bear, enemy_giant] = [
        body(&game, One, 1),
        body(&game, One, 2),
        body(&game, Two, 0),
        body(&game, Two, 1),
    ];
    for (first, second) in [(giant, enemy_bear), (bear, enemy_giant), (enemy_bear, bear)] {
        assert!(
            game.cast_target_clauses(One, CastFrom::Hand(0), &[&[first], &[second]])
                .is_err()
        );
        assert!(!game.player(One).battlefield[0].tapped);
        assert_eq!(game.player(One).hand.len(), 1);
        assert_eq!(game.stack_size(), 0);
    }
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&[bear], &[enemy_bear]])
        .unwrap();
    game.resolve_stack().unwrap();
    let survivor = &game.player(One).battlefield[1];
    assert_eq!(survivor.power_toughness(), Some((4, 4)));
    assert_eq!(survivor.marked_damage(), 2);
    assert_eq!(game.player(Two).graveyard[0].name, "Runeclaw Bear");
}

#[test]
fn pit_fight_allows_two_distinct_creatures_with_the_same_controller() {
    let mut game = Game::new([
        player(
            &["Forest", "Forest", "Hill Giant", "Grizzly Bears"],
            &["Pit Fight"],
        ),
        Player::default(),
    ]);
    game.phase = Phase::Main1;
    let giant = body(&game, One, 2);
    let bear = body(&game, One, 3);
    assert!(
        game.cast_target_clauses(One, CastFrom::Hand(0), &[&[giant], &[giant]])
            .is_err()
    );
    assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&[giant], &[bear]])
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield[2].marked_damage(), 2);
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|card| card.name == "Grizzly Bears")
    );
}

#[test]
fn fight_requires_both_creatures_but_the_pump_can_still_resolve() {
    for leaves in [None, Some(One), Some(Two)] {
        let mut g = Game::new([
            player(
                &["Forest", "Island", "Mountain", "Runeclaw Bear"],
                &["Temur Charm"],
            ),
            player(&["Runeclaw Bear"], &[]),
        ]);
        let choice = ModeChoice {
            index: 0,
            targets: vec![(body(&g, One, 3), 1), (body(&g, Two, 0), 1)],
        };
        g.cast_modal(One, CastFrom::Hand(0), &[choice]).unwrap();
        if let Some(seat) = leaves {
            let id = g.player(seat).battlefield.last().unwrap().id;
            g.move_from_battlefield(seat, id, Destination::Hand)
                .unwrap();
        }
        g.resolve_stack().unwrap();
        if leaves == Some(One) {
            let other = &g.player(Two).battlefield[0];
            assert_eq!(other.power_toughness(), Some((2, 2)));
            assert_eq!(other.marked_damage(), 0);
        } else {
            let mine = &g.player(One).battlefield[3];
            assert_eq!(mine.power_toughness(), Some((3, 3)));
            assert_eq!(mine.marked_damage(), if leaves.is_none() { 2 } else { 0 });
            assert!(g.player(Two).battlefield.is_empty());
        }
    }
}

#[test]
fn temur_block_restriction_checks_current_power_including_new_creatures() {
    use forge_native::game::card_identity::PlayerZone;
    let mut p = player(
        &["Forest", "Island", "Mountain", "Runeclaw Bear"],
        &["Temur Charm"],
    );
    p.battlefield[3].summoning_sick = false;
    let mut g = Game::new([p, player(&["Forest"], &["Giant Growth"])]);
    g.phase = Phase::Combat;
    g.cast_modal(One, CastFrom::Hand(0), &[ModeChoice::untargeted(2)])
        .unwrap();
    g.resolve_stack().unwrap();
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Runeclaw Bear"));
    let mut after_turn = g.clone();
    after_turn.phase = Phase::End;
    after_turn.advance().unwrap();
    assert!(after_turn.player(One).command_zone.is_empty());
    assert_eq!(g.combat(&[(3, Some(1))]), Err("illegal blocker"));
    g.cast_with_priority(Two, CastFrom::Hand(0), body(&g, Two, 1), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    g.combat(&[(3, Some(1))]).unwrap();
    assert_eq!(g.player(Two).life, 20);
}

#[test]
fn drown_in_the_loch_rechecks_the_target_controllers_graveyard_and_stack_x() {
    use forge_native::game::card_identity::PlayerZone;
    let mut p = player(&["Mountain"; 5], &["Banefire"]);
    p.graveyard = vec![card("Mountain"); 4];
    let mut g = Game::new([p, player(&["Island", "Swamp"], &["Drown in the Loch"])]);
    g.phase = Phase::Main2;
    g.cast_from_x(CastFrom::Hand(0), Two.into(), 4).unwrap();
    let counter = ModeChoice::targeted(0, Target::Spell(g.top_spell_id().unwrap()));
    assert!(
        g.cast_modal(Two, CastFrom::Hand(0), std::slice::from_ref(&counter))
            .is_err()
    );
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Mountain"));
    g.cast_modal(Two, CastFrom::Hand(0), &[counter]).unwrap();
    let mut legal = g.clone();
    legal.resolve_stack().unwrap();
    assert_eq!(legal.player(Two).life, 20);
    g.exile_from_graveyard(One, 0).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 16);
}

#[test]
fn decisive_denial_collects_its_fee_from_the_target_caster() {
    let mut g = Game::new([
        player(&["Mountain"; 4], &["Shock"]),
        player(&["Forest", "Island"], &["Decisive Denial"]),
    ]);
    g.phase = Phase::Main2;
    g.cast_from_x(CastFrom::Hand(0), Two.into(), 0).unwrap();
    let target = ModeChoice::targeted(1, Target::Spell(g.top_spell_id().unwrap()));
    g.cast_modal(Two, CastFrom::Hand(0), &[target]).unwrap();
    let mut declined = g.clone();
    declined.resolve_top_paying_counter_fee(false).unwrap();
    assert_eq!(declined.stack_size(), 0);
    assert_eq!(
        declined
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        1
    );
    g.resolve_top_paying_counter_fee(true).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
}

#[test]
fn a_copy_keeps_its_modes_and_the_original_division_when_targets_change() {
    let mut g = Game::new([
        player(
            &[
                "Plains",
                "Swamp",
                "Forest",
                "Runeclaw Bear",
                "Grizzly Bears",
            ],
            &["Abzan Charm"],
        ),
        player(
            &["Island", "Island", "Raging Goblin", "Hill Giant"],
            &["Twincast"],
        ),
    ]);
    g.phase = Phase::Main1;
    let body = |g: &Game, seat, i: usize| Target::Creature {
        controller: seat,
        id: g.player(seat).battlefield[i].id,
    };
    let bear = body(&g, One, 3);
    let goblin = body(&g, Two, 2);
    let index = mode(&g.player(One).hand[0], "Distribute");
    g.cast_modal(
        One,
        CastFrom::Hand(0),
        &[ModeChoice {
            index,
            targets: vec![(bear, 2)],
        }],
    )
    .unwrap();
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Spell(g.top_spell_id().unwrap()),
        0,
    )
    .unwrap();
    assert!(g.resolve_copy_spell_targets(&[]).is_err());
    assert!(g.resolve_copy_spell_targets(&[goblin, bear]).is_err());
    assert!(
        g.resolve_copy_spell_targets(&[Target::Player(Two)])
            .is_err()
    );
    g.resolve_copy_spell_targets(&[goblin]).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).battlefield[2].plus_one_counters, 2);
    assert_eq!(g.player(One).battlefield[3].plus_one_counters, 0);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[3].plus_one_counters, 2);
}

#[test]
fn copied_violent_eruption_changes_recipients_without_redistributing_damage() {
    let mut g = Game::new([
        player(&["Mountain"; 4], &["Violent Eruption"]),
        player(&["Island", "Island", "Hill Giant"], &["Twincast"]),
    ]);
    g.phase = Phase::Main1;
    let giant = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[2].id,
    };
    g.cast_dividing_damage(
        One,
        CastFrom::Hand(0),
        &[(Target::Player(Two), 3), (giant, 1)],
    )
    .unwrap();
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Spell(g.top_spell_id().unwrap()),
        0,
    )
    .unwrap();
    assert!(g.resolve_copy_spell_targets(&[giant, giant]).is_err());
    g.resolve_copy_spell_targets(&[giant, Target::Player(One)])
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (19, 17));
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Hill Giant")
    );
}

#[test]
fn a_copied_paradoxical_outcome_keeps_the_original_controller_on_each_target() {
    let mut g = Game::new([
        player(
            &[
                "Sol Ring",
                "Mind Stone",
                "Island",
                "Island",
                "Island",
                "Island",
            ],
            &["Paradoxical Outcome"],
        ),
        player(
            &["Sol Ring", "Mind Stone", "Island", "Island"],
            &["Twincast"],
        ),
    ]);
    g.phase = Phase::Main1;
    let sources: Vec<_> = g.player(One).battlefield[..2]
        .iter()
        .map(|b| b.id)
        .collect();
    g.cast_targeting_controlled_permanents(One, CastFrom::Hand(0), &sources)
        .unwrap();
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Spell(g.top_spell_id().unwrap()),
        0,
    )
    .unwrap();
    let mut keep = g.clone();
    keep.resolve_top().unwrap();
    keep.resolve_top().unwrap();
    assert!(keep.player(Two).hand.is_empty());
    assert!(
        keep.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Sol Ring")
    );
    let original = Target::Creature {
        controller: One,
        id: sources[0],
    };
    let new = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    g.resolve_copy_spell_targets(&[original, new]).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(Two).hand.iter().any(|c| c.name == "Mind Stone"));
    assert_eq!(g.player(One).battlefield.len(), 6);
}

#[test]
fn convoke_pays_for_appeal_and_target_counts_are_checked_before_payment() {
    let mut g = Game::new([
        player(
            &["Savannah Lions", "Forest", "Mountain", "Island"],
            &["Appeal to Eirdu"],
        ),
        player(&["Grizzly Bears"], &[]),
    ]);
    g.phase = Phase::Main2;
    let lion = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let bear = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    for invalid in [
        &[][..],
        &[lion, lion],
        &[lion, bear, Target::Player(Two)],
        &[Target::Player(Two)],
    ] {
        assert!(
            g.cast_target_clauses(One, CastFrom::Hand(0), &[invalid])
                .is_err()
        );
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
        assert_eq!(g.stack_size(), 0);
    }
    g.cast_target_clauses(One, CastFrom::Hand(0), &[&[lion, bear]])
        .unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((4, 2)));
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((4, 3)));
    g.advance().unwrap();
    g.advance().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 1)));
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((2, 2)));
}

#[test]
fn arc_trail_copies_keep_order_and_reject_a_repeated_target_without_spending_the_copy() {
    let mut g = Game::new([
        player(&["Mountain", "Mountain", "Hill Giant"], &["Arc Trail"]),
        player(&["Island", "Island", "Hill Giant"], &["Twincast"]),
    ]);
    g.phase = Phase::Main2;
    let giant = |s, i: usize| Target::Creature {
        controller: s,
        id: g.player(s).battlefield[i].id,
    };
    let (mine, theirs) = (giant(One, 2), giant(Two, 2));
    assert!(
        g.cast_target_clauses(One, CastFrom::Hand(0), &[&[mine], &[mine]])
            .is_err()
    );
    g.cast_target_clauses(One, CastFrom::Hand(0), &[&[theirs], &[Target::Player(Two)]])
        .unwrap();
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Spell(g.top_spell_id().unwrap()),
        0,
    )
    .unwrap();
    for bad in [&[mine, mine][..], &[mine], &[Target::None, mine]] {
        assert!(g.resolve_copy_spell_targets(bad).is_err());
        assert_eq!(g.stack_size(), 2);
    }
    g.resolve_copy_spell_targets(&[mine, Target::Player(One)])
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 19);
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(One).battlefield[2].marked_damage(), 2);
    assert_eq!(g.player(Two).battlefield[2].marked_damage(), 0);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).battlefield[2].marked_damage(), 2);
    assert_eq!(g.player(Two).life, 19);
}

#[test]
fn crush_contraband_can_choose_one_or_both_modes_and_rechecks_each_target() {
    let mut g = Game::new([
        player(&["Plains"; 4], &["Crush Contraband"]),
        player(&["Sol Ring", "Honor of the Pure"], &[]),
    ]);
    g.phase = Phase::Main2;
    let artifact_id = g.player(Two).battlefield[0].id;
    let enchantment_id = g.player(Two).battlefield[1].id;
    let artifact = ModeChoice::targeted(
        0,
        Target::Creature {
            controller: Two,
            id: artifact_id,
        },
    );
    let enchantment = ModeChoice::targeted(
        1,
        Target::Creature {
            controller: Two,
            id: enchantment_id,
        },
    );
    assert!(g.cast_modal(One, CastFrom::Hand(0), &[]).is_err());
    assert!(
        g.cast_modal(
            One,
            CastFrom::Hand(0),
            &[artifact.clone(), artifact.clone()]
        )
        .is_err()
    );
    let mut single = g.clone();
    single
        .cast_modal(One, CastFrom::Hand(0), std::slice::from_ref(&enchantment))
        .unwrap();
    single.resolve_stack().unwrap();
    assert_eq!(single.player(Two).exile.len(), 1);
    assert_eq!(single.player(Two).battlefield[0].card.name, "Sol Ring");
    g.cast_modal(One, CastFrom::Hand(0), &[artifact, enchantment])
        .unwrap();
    g.move_from_battlefield(Two, artifact_id, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Sol Ring");
    assert_eq!(g.player(Two).exile[0].name, "Honor of the Pure");
}

#[test]
fn escalate_and_spree_charge_each_extra_mode_and_reject_unaffordable_casts_atomically() {
    for (spell, sources) in [
        ("Collective Resistance", vec!["Forest", "Wastes"]),
        ("Requisition Raid", vec!["Plains", "Wastes"]),
    ] {
        let mut g = Game::new([
            player(&sources, &[spell]),
            player(&["Sol Ring", "Honor of the Pure"], &[]),
        ]);
        g.phase = Phase::Main1;
        let choices: Vec<_> = g
            .player(Two)
            .battlefield
            .iter()
            .enumerate()
            .map(|(i, b)| {
                ModeChoice::targeted(
                    i,
                    Target::Creature {
                        controller: Two,
                        id: b.id,
                    },
                )
            })
            .collect();
        assert!(g.cast_modal(One, CastFrom::Hand(0), &choices).is_err());
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
        g.cast_modal(One, CastFrom::Hand(0), &choices[..1]).unwrap();
        assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).battlefield[0].card.name, "Honor of the Pure");
    }
}
#[test]
fn a_free_spree_spell_requires_mode_payments_and_can_target_either_player_for_counters() {
    let mut g = Game::new([
        player(&[], &["Requisition Raid"]),
        player(&["Grizzly Bears"], &[]),
    ]);
    g.phase = Phase::Main1;
    assert!(g.cast_without_paying(One, 0, Target::None).is_err());
    assert_eq!(g.player(One).hand.len(), 1);
    let mut g = Game::new([
        player(
            &["Plains", "Wastes", "Grizzly Bears", "Doubling Season"],
            &["Requisition Raid"],
        ),
        player(&["Grizzly Bears"], &[]),
    ]);
    g.phase = Phase::Main1;
    let mut other = g.clone();
    g.cast_without_paying(One, 0, Target::None).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        1
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[2].plus_one_counters, 2);
    other
        .cast_modal(
            One,
            CastFrom::Hand(0),
            &[ModeChoice::targeted(2, Two.into())],
        )
        .unwrap();
    other.resolve_stack().unwrap();
    assert_eq!(other.player(Two).battlefield[0].plus_one_counters, 1);
}
#[test]
fn collective_resistance_protects_a_creature_through_cleanup_and_honor_checks_both_color_and_controller()
 {
    let mut g = Game::new([
        player(
            &[
                "Forest",
                "Forest",
                "Savannah Lions",
                "Grizzly Bears",
                "Honor of the Pure",
            ],
            &["Collective Resistance"],
        ),
        player(&["Savannah Lions", "Swamp", "Swamp"], &["Doom Blade"]),
    ]);
    g.phase = Phase::Main1;
    let target = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[2].id,
    };
    assert_eq!(g.player(One).battlefield[2].power_toughness(), Some((3, 2)));
    assert_eq!(g.player(One).battlefield[3].power_toughness(), Some((2, 2)));
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((2, 1)));
    g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    g.cast_modal(One, CastFrom::Hand(0), &[ModeChoice::targeted(2, target)])
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield[2].has_hexproof());
    assert!(g.player(One).battlefield[2].has_indestructible());
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(!g.player(One).battlefield[2].has_hexproof());
    assert!(!g.player(One).battlefield[2].has_indestructible());
}
#[test]
fn entwine_pays_once_searches_for_chosen_basics_and_adds_two_land_plays_for_this_turn() {
    let mut p = player(
        &["Forest"; 6],
        &["Journey of Discovery", "Forest", "Forest"],
    );
    p.library = ["Plains", "Wastes", "Hill Giant", "Tropical Island"]
        .into_iter()
        .map(card)
        .collect();
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.play_land(1).unwrap();
    assert_eq!(g.player(One).remaining_land_plays(), 0);
    g.cast_modal(
        One,
        CastFrom::Hand(0),
        &[ModeChoice::untargeted(1), ModeChoice::untargeted(0)],
    )
    .unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        6
    );
    assert!(g.resolve_basic_lands_to_hand(&[0]).is_err());
    assert!(g.resolve_basic_lands_to_hand(&[2, 2]).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut decline = g.clone();
    decline.resolve_basic_lands_to_hand(&[]).unwrap();
    assert_eq!(decline.player(One).library.len(), 4);
    g.resolve_basic_lands_to_hand(&[2, 3]).unwrap();
    assert_eq!(g.player(One).remaining_land_plays(), 2);
    assert_eq!(g.player(One).library.len(), 2);
    assert!(g.player(One).hand.iter().any(|c| c.name == "Wastes"));
    g.play_land(0).unwrap();
    g.play_land(0).unwrap();
    assert!(g.play_land(0).is_err());
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).remaining_land_plays(), 1);
}

#[test]
fn pact_upkeep_estimate_counts_the_lands_allowed_by_journey_of_discovery() {
    let mut g = Game::new([
        player(
            &["Forest"; 3],
            &["Journey of Discovery", "Island", "Island"],
        ),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    let pact = card("Pact of Negation");
    assert!(g.pact_problem(One, &pact, false).is_some());
    g.cast_modal(One, CastFrom::Hand(0), &[ModeChoice::untargeted(1)])
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.pact_problem(One, &pact, false).is_none());
}

#[test]
fn main_phase_plays_lands_fetched_by_entwined_journey() {
    use forge_native::duel::{AiPolicy, main_phase_with_limit};
    let mut p = player(&["Forest"; 6], &["Journey of Discovery", "Forest"]);
    p.library = vec![card("Plains"), card("Forest")];
    let mut g = Game::new([p, player(&[], &[])]);
    g.phase = Phase::Main1;
    main_phase_with_limit(&mut g, AiPolicy::default(), usize::MAX).unwrap();
    assert_eq!(g.player(One).battlefield.len(), 9);
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).remaining_land_plays(), 0);
    assert_eq!(g.player(One).graveyard[0].name, "Journey of Discovery");
}

#[test]
fn successive_land_searches_validate_each_choice_after_the_previous_shuffle() {
    let spell = parse_card(concat!("Name:Repeated Search\nManaCost:0\nTypes:Sorcery\n",
        "A:SP$ Charm | Choices$ Search,Life | CharmNum$ 2 | CanRepeatModes$ True\n",
        "SVar:Search:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Land.Basic | ChangeNum$ 1 | SpellDescription$ Find a basic land.\n",
        "SVar:Life:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Gain a life.")).unwrap();
    let mut p = player(&[], &[]);
    p.library = vec![card("Forest"); 3];
    p.hand.push(spell);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_modal(
        One,
        CastFrom::Hand(0),
        &[ModeChoice::untargeted(0), ModeChoice::untargeted(0)],
    )
    .unwrap();
    assert!(g.resolve_basic_lands_to_hand(&[2]).is_err());
    assert!(g.resolve_basic_land_searches(&[&[2], &[2]]).is_err());
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).library.len(), 3);
    assert!(g.player(One).hand.is_empty());
    g.resolve_basic_land_searches(&[&[2], &[1]]).unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
    assert_eq!(g.player(One).library.len(), 1);
}

#[test]
fn healing_salve_answers_preventable_burn_and_treats_modes_as_distinct_targets() {
    for preventable in [true, false] {
        let p = player(&["Mountain"], &["Lightning Bolt"]);
        let mut q = player(&["Plains", "Runeclaw Bear"], &["Healing Salve"]);
        if !preventable {
            q.put_in_play(card("Everlasting Torment"));
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let bear = body(&g, Two, 1);
        assert!(
            g.cast_modal(Two, CastFrom::Hand(0), &[ModeChoice::targeted(0, bear)])
                .is_err()
        );
        assert!(!g.player(Two).battlefield[0].tapped);
        g.cast_main(0, bear).unwrap();
        g.resolve_with_responses().unwrap();
        assert_eq!(g.player(Two).hand.is_empty(), preventable);
        assert_eq!(
            g.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Runeclaw Bear"),
            preventable
        );
    }
}

#[test]
fn lava_spike_rejects_an_ordinary_creature_before_spending_mana() {
    let mut g = Game::new([
        player(&["Mountain"], &["Lava Spike"]),
        player(&["Runeclaw Bear"], &[]),
    ]);
    g.phase = Phase::Main1;
    let creature = body(&g, Two, 0);
    assert!(g.cast_main(0, creature).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    g.cast_main(0, One).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 17);
}
