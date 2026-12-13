use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        AbilityKind, Card, CardFace, CastFrom, Destination, Game, LandOrigin, Outcome, Phase,
        Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::{CardId, PlayerZone},
        cast_restriction::EntryChoice,
    },
};
use std::sync::OnceLock;

const SINK: &str = "Sink into Stupor";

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
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library = vec![card("Forest"); 4];
    for name in board {
        p.put_in_play(card(name));
    }
    for b in &mut p.battlefield {
        b.summoning_sick = false;
    }
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}

#[test]
fn maze_prevents_both_directions_of_combat_damage_but_allows_noncombat_damage() {
    use forge_native::game::{Attack, Destination, depths::PermanentRef, vault::Action};
    let mut g = game(
        player(&["Hill Giant"], &[]),
        player(&["Maze of Ith", "Hill Giant", "Mountain"], &["Shock"]),
    );
    let giant = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let maze = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    let action = Action::PreventAttackerDamage(giant);
    g.phase = Phase::Combat;
    assert!(g.activate_vault_action(maze, action).is_err());
    g.begin_attacks(&[0], |_| false).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    g.activate_vault_action(maze, action).unwrap();
    assert!(g.finish_declared_blocks(&[]).is_err());
    let mut escaped = g.clone();
    escaped
        .move_from_battlefield(One, giant.id, Destination::Hand)
        .unwrap();
    escaped.resolve_top().unwrap();
    assert!(escaped.player(Two).command_zone.is_empty());
    g.move_from_battlefield(Two, maze.id, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(!g.player(One).battlefield[0].tapped);
    let effect = &g.player(Two).command_zone[0];
    assert!(effect.game_name().starts_with("Maze of Ith ("));
    assert!(effect.has_type("Effect"));
    cast(
        &mut g,
        Two,
        "Shock",
        Target::Creature {
            controller: One,
            id: giant.id,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].marked_damage(), 2);
    assert!(g.finish_declared_blocks(&[]).is_err());
    g.finish_declared_blocks(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    assert_eq!(g.player(One).battlefield[0].marked_damage(), 2);
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 0);
    let mut left = g.clone();
    left.move_from_battlefield(One, giant.id, Destination::Hand)
        .unwrap();
    assert!(left.player(Two).command_zone.is_empty());
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(g.player(Two).command_zone.is_empty());
}

#[test]
fn maze_of_shadows_checks_shadow_at_activation_and_normal_blocking_requires_matching_shadow() {
    use forge_native::game::{Attack, depths::PermanentRef, vault::Action};
    let mut g = game(
        player(&["Soltari Foot Soldier", "Hill Giant"], &[]),
        player(&["Maze of Shadows", "Hill Giant"], &[]),
    );
    let maze = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    let target = |id| {
        Action::PreventAttackerDamage(PermanentRef {
            controller: One,
            id,
        })
    };
    g.phase = Phase::Combat;
    g.begin_attacks(&[0, 1], |_| false).unwrap();
    assert!(
        g.activate_vault_action(maze, target(g.player(One).battlefield[1].id))
            .is_err()
    );
    g.activate_vault_action(maze, target(g.player(One).battlefield[0].id))
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(
        g.finish_declared_blocks(&[
            Attack {
                attacker: 0,
                blockers: vec![1]
            },
            Attack {
                attacker: 1,
                blockers: vec![]
            }
        ])
        .is_err()
    );
    g.finish_declared_blocks(&[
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
    assert_eq!(g.player(Two).life, 17);
}

#[test]
fn defending_ai_activates_maze_for_the_largest_unblocked_attacker() {
    use forge_native::{
        ai_timeout::Sessions,
        duel::{AiPolicy, play_ai_phase},
    };
    let mut g = game(
        player(&["Runeclaw Bear", "Hill Giant"], &[]),
        player(&["Maze of Ith"], &[]),
    );
    g.phase = Phase::Combat;
    play_ai_phase(&mut g, &Sessions::default(), &[AiPolicy::default(); 2], 42).unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert!(!g.player(One).battlefield[1].tapped);
    assert!(g.player(Two).battlefield[0].tapped);
}

#[test]
fn return_a_spell_bypasses_counterability_and_matches_forges_flashback_zone_move() {
    let mut g = game(
        player(&["Mountain"; 6], &["Banefire"]),
        player(&["Island"; 2], &["Counterspell", "Unsubstantiate"]),
    );
    g.cast_from_x(CastFrom::Hand(0), Two.into(), 5).unwrap();
    let id = g.top_spell_id().unwrap();
    assert!(cast(&mut g, Two, "Unsubstantiate", Target::Ability(id)).is_err());
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(One).hand[0].name, "Banefire");
    assert_eq!(g.player(Two).hand[0].name, "Counterspell");
    let mut p = player(&["Swamp"; 4], &[]);
    p.graveyard.push(card("Skull Fracture"));
    let mut g = game(p, player(&["Island"; 2], &["Unsubstantiate"]));
    g.cast_from(CastFrom::ManaFlashback(0), Two).unwrap();
    let original = g.top_spell_id().unwrap();
    cast(&mut g, Two, "Unsubstantiate", Target::Spell(original)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Skull Fracture");
    assert!(g.player(One).exile.is_empty());
    assert_eq!(g.player(Two).graveyard[0].name, "Unsubstantiate");
}

fn trace_sink(g: &Game, scenario: &str, step: &str, id: CardId) {
    let location = g.stack_targets().find_map(|(seat, target)| {
        let Target::Spell(spell) = target else {
            return None;
        };
        let (card, _) = g.spell_on_stack(spell)?;
        (card.game_id == Some(id)).then_some(("Stack", seat))
    });
    let (zone, controller) = location
        .or_else(|| {
            [One, Two].into_iter().find_map(|seat| {
                let p = g.player(seat);
                [
                    (
                        "Battlefield",
                        p.battlefield.iter().any(|b| b.card.game_id == Some(id)),
                    ),
                    ("Hand", p.hand.iter().any(|c| c.game_id == Some(id))),
                    (
                        "Graveyard",
                        p.graveyard.iter().any(|c| c.game_id == Some(id)),
                    ),
                ]
                .into_iter()
                .find_map(|(zone, found)| found.then_some((zone, seat)))
            })
        })
        .unwrap();
    println!(
        "TRACE spell-or-permanent|{scenario}|{step}|{}|{zone}|{}|{}|{}|{}",
        g.stack_size(),
        g.card_by_id(id).unwrap().owner.unwrap_or(controller) == One,
        controller == One,
        g.player(One).life,
        g.player(Two).life,
    );
}

#[test]
fn sink_into_stupor_targets_only_opposing_nonland_permanents_and_tracks_control() {
    for (name, legal) in [
        ("Sol Ring", true),
        ("Grizzly Bears", true),
        ("Glorious Anthem", true),
        ("Jace Beleren", true),
        ("Plains", false),
        ("Dryad Arbor", false),
        ("Wall of Denial", false),
        ("Own Sol Ring", false),
    ] {
        let mut g = game(player(&["Island"; 3], &[SINK]), player(&[], &[]));
        let (owner, printed) = name
            .strip_prefix("Own ")
            .map_or((Two, name), |name| (One, name));
        let id = g.add_card_to_zone(owner, PlayerZone::Battlefield, card(printed));
        g.check_state_effects();
        let target = Target::Creature {
            controller: owner,
            id: g.player(owner).battlefield.last().unwrap().id,
        };
        let aimed = g.aim_spell(One, &g.player(One).hand[0], &mut Target::None, target);
        let label = format!("permanent-{name}");
        println!("TRACE spell-or-permanent|{label}|legal|{aimed}");
        assert_eq!(aimed, legal, "{name}");
        let cast = g.cast_main(0, target);
        if legal {
            cast.unwrap();
            g.resolve_top().unwrap();
            trace_sink(&g, &label, "returned", id);
            assert_eq!(g.player(owner).hand[0].game_id, Some(id));
        } else {
            assert!(cast.is_err());
            assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
        }
    }

    for regain in [false, true] {
        let mut g = game(
            player(
                &["Island", "Island", "Island", "Island", "Plains", "Plains"],
                &[SINK, "Disenchant"],
            ),
            player(
                &["Island", "Island", "Island", "Island", "Vedalken Orrery"],
                &["Steal Artifact"],
            ),
        );
        let ring = g.add_card_to_zone(One, PlayerZone::Battlefield, card("Sol Ring"));
        let target = Target::Creature {
            controller: One,
            id: g.player(One).battlefield.last().unwrap().id,
        };
        cast(&mut g, Two, "Steal Artifact", target).unwrap();
        g.resolve_top().unwrap();
        let id = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.game_id == Some(ring))
            .unwrap()
            .id;
        g.cast_main(
            0,
            Target::Creature {
                controller: Two,
                id,
            },
        )
        .unwrap();
        let label = if regain { "regained" } else { "stolen" };
        trace_sink(&g, label, "announced", ring);
        if regain {
            let aura = g
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Steal Artifact")
                .unwrap()
                .id;
            cast(
                &mut g,
                One,
                "Disenchant",
                Target::Creature {
                    controller: Two,
                    id: aura,
                },
            )
            .unwrap();
            g.resolve_top().unwrap();
            trace_sink(&g, label, "control-changed", ring);
        }
        g.resolve_top().unwrap();
        trace_sink(&g, label, "resolved", ring);
        assert_eq!(
            g.player(One).hand.iter().any(|c| c.game_id == Some(ring)),
            !regain
        );
    }
}

#[test]
fn sink_into_stupor_returns_uncounterable_spells_and_removes_copies() {
    let mut g = game(
        player(&["Mountain"; 6], &["Banefire"]),
        player(&["Island"; 5], &["Counterspell", SINK]),
    );
    g.cast_from_x(CastFrom::Hand(0), Target::Player(Two), 5)
        .unwrap();
    let original = g.top_spell_id().unwrap();
    let target = Target::Spell(original);
    let fire = g.spell_on_stack(original).unwrap().0;
    let physical = fire.game_id.unwrap();
    let opposing = g.aim_spell(Two, &g.player(Two).hand[1], &mut Target::None, target);
    let own = g.aim_spell(One, &g.player(Two).hand[1], &mut Target::None, target);
    let counterable = fire
        .uncounterable_from_x
        .is_none_or(|minimum| fire.x_paid < minimum);
    println!("TRACE spell-or-permanent|banefire|legal|{opposing}|{own}|{counterable}");
    assert!(opposing && !own && !counterable);
    assert!(!g.aim_spell(
        Two,
        &g.player(Two).hand[1],
        &mut Target::None,
        Target::Ability(original)
    ));
    cast(&mut g, Two, "Counterspell", target).unwrap();
    g.resolve_top().unwrap();
    trace_sink(&g, "banefire", "counter-failed", physical);
    assert!(g.spell_on_stack(original).is_some());
    cast(&mut g, Two, SINK, target).unwrap();
    g.resolve_top().unwrap();
    trace_sink(&g, "banefire", "returned", physical);
    assert_eq!(g.player(One).hand[0].game_id, Some(physical));

    let mut g = game(
        player(&["Mountain"; 3], &["Shock", "Reverberate"]),
        player(&["Island"; 3], &[SINK]),
    );
    g.cast_main(0, Two).unwrap();
    let original = g.top_spell_id().unwrap();
    let physical = g.spell_on_stack(original).unwrap().0.game_id.unwrap();
    cast(&mut g, One, "Reverberate", Target::Spell(original)).unwrap();
    g.resolve_top().unwrap();
    let copy = g.top_spell_id().unwrap();
    assert_ne!(copy, original);
    cast(&mut g, Two, SINK, Target::Spell(copy)).unwrap();
    g.resolve_top().unwrap();
    trace_sink(&g, "copy", "copy-removed", physical);
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.top_spell_id(), Some(original));
    g.resolve_top().unwrap();
    trace_sink(&g, "copy", "original-resolved", physical);
    assert_eq!(g.player(Two).life, 18);
}

#[test]
fn soporific_springs_offers_three_life_and_restores_the_instant_face() {
    for (mode, pay, life) in [
        ("pay", true, 20),
        ("decline", false, 20),
        ("short", true, 2),
    ] {
        let mut caster = player(&[], &[SINK]);
        caster.life = life;
        let mut g = game(caster, player(&[], &[]));
        let result = g.with_entry_choices(&[(One, EntryChoice::PayLife(pay))], |g| {
            g.play_land_face(LandOrigin::Hand(0), CardFace::Back)
        });
        if mode == "short" {
            assert!(result.is_err());
            assert_eq!(g.player(One).hand[0].name, SINK);
            g.play_land_face(LandOrigin::Hand(0), CardFace::Back)
                .unwrap();
        } else {
            result.unwrap();
        }
        let land = &g.player(One).battlefield[0];
        assert_eq!(land.card.name, "Soporific Springs");
        assert_eq!(land.tapped, mode != "pay");
        println!(
            "TRACE spell-or-permanent|land-{mode}|played|{}|{}|{}|{}",
            g.player(One).life,
            land.card.name,
            land.card.printed_mana_value(),
            land.tapped
        );
        g.move_from_battlefield(One, land.id, Destination::Hand)
            .unwrap();
        let front = &g.player(One).hand[0];
        assert_eq!(front.name, SINK);
        assert!(front.has_type("Instant"));
        println!(
            "TRACE spell-or-permanent|land-{mode}|returned|{}|{}|{}|false",
            g.player(One).life,
            front.name,
            front.printed_mana_value()
        );
    }
}

#[test]
fn sink_into_stupor_is_discoverable_and_distinguishes_teammates() {
    use forge_native::duel::{
        AiPolicy, PriorityPlay, main_phase_with_limit, simulation_candidates,
    };
    let caster = player(&["Island"; 3], &[SINK, "Island"]);
    let opponent = player(&["Sol Ring"], &[]);
    let mut duel = game(caster.clone(), opponent.clone());
    duel.play_land_face(LandOrigin::Hand(1), CardFace::Front)
        .unwrap();
    let ring = Target::Creature {
        controller: Two,
        id: duel.player(Two).battlefield[0].id,
    };
    assert!(
        simulation_candidates(&duel, One)
            .iter()
            .any(|play| { play.action == PriorityPlay::Cast(CastFrom::Hand(0), ring) })
    );
    main_phase_with_limit(&mut duel, AiPolicy::default(), 1).unwrap();
    assert_eq!(duel.player(Two).hand[0].name, "Sol Ring");

    let mut table = Game::before_table_play(
        vec![
            caster,
            player(&["Sol Ring", "Mountain"], &["Shock"]),
            opponent,
        ],
        One,
        &[Some(0), Some(0), Some(1)],
    )
    .unwrap();
    table.phase = Phase::Main1;
    let spell = &table.player(One).hand[0];
    for (controller, allowed) in [(Two, false), (Seat::Three, true)] {
        let target = Target::Creature {
            controller,
            id: table.player(controller).battlefield[0].id,
        };
        assert_eq!(
            table.aim_spell(One, spell, &mut Target::None, target),
            allowed
        );
    }
    table
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Player(Seat::Three), 0)
        .unwrap();
    let allied_spell = Target::Spell(table.top_spell_id().unwrap());
    assert!(!table.aim_spell(
        One,
        &table.player(One).hand[0],
        &mut Target::None,
        allied_spell
    ));
}

#[test]
fn targeted_discard_uses_the_victims_hand_and_restores_the_stack_after_an_invalid_choice() {
    let mut g = game(
        player(&["Swamp"], &["Skull Fracture", "Island"]),
        player(&[], &["Forest", "Runeclaw Bear"]),
    );
    g.cast_main(0, Two).unwrap();
    assert!(g.resolve_top_choosing_discards(|_, _| vec![2]).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_choosing_discards(|hand, n| {
        assert_eq!(n, 1);
        assert_eq!(hand[0].name, "Forest");
        vec![0]
    })
    .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Island");
    assert_eq!(g.player(Two).hand[0].name, "Runeclaw Bear");
    assert_eq!(g.player(Two).graveyard[0].name, "Forest");
}

#[test]
fn simulation_compares_a_response_with_passing_priority_and_preserves_the_live_stack() {
    use forge_native::{
        deck_ai::AiMode,
        duel::{PriorityPlay, simulation_plan},
    };
    let mut p = player(&["Island", "Island"], &["Unsubstantiate"]);
    p.life = 2;
    p.ai_mode = AiMode::FullSimulation;
    let mut g = game(player(&["Mountain"], &["Shock"]), p);
    g.cast_main(0, Two).unwrap();
    let target = Target::Spell(g.top_spell_id().unwrap());
    assert!(simulation_plan(&g, One).decisions.is_empty());
    let plan = simulation_plan(&g, Two);
    assert_eq!(
        plan.decisions[0].action,
        PriorityPlay::Cast(CastFrom::Hand(0), target)
    );
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(Two).hand[0].name, "Unsubstantiate");
    g.resolve_with_responses().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    assert_eq!(g.player(Two).life, 2);
    assert_eq!(g.player(One).hand[0].name, "Shock");
}

#[test]
fn kicker_is_paid_when_cast_and_the_trigger_keeps_its_count_if_the_source_leaves() {
    use forge_native::game::Destination;
    let mut g = game(
        player(&["Forest"; 7], &["Wolfbriar Elemental"]),
        player(&[], &[]),
    );
    let source = CastFrom::Hand(0);
    assert!(g.cast_kicked(One, source, Target::None, 4).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.cast_kicked(One, source, Target::None, 2).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        6
    );
    g.resolve_top().unwrap();
    let wolfbriar = &g.player(One).battlefield[7];
    assert_eq!(wolfbriar.card.times_kicked, 2);
    g.move_from_battlefield(One, wolfbriar.id, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand[0].times_kicked, 0);
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Wolf"))
            .count(),
        2
    );
    let mut g = game(
        player(&["Forest"; 9], &["Citanul Woodreaders"]),
        player(&[], &[]),
    );
    assert!(g.cast_kicked(One, source, Target::None, 2).is_err());
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    assert!(g.player(One).hand.is_empty());
}
fn cast(g: &mut Game, seat: Seat, name: &str, target: Target) -> Result<(), &'static str> {
    let i = g
        .player(seat)
        .hand
        .iter()
        .position(|c| c.name == name)
        .unwrap();
    g.cast_with_priority(seat, CastFrom::Hand(i), target, 0)
}

#[test]
fn decree_still_counts_an_uncounterable_spell_and_resolves_after_leaving() {
    use forge_native::game::{Destination, StatCounter};
    let mut g = game(
        player(&["Decree of Silence", "Mountain"], &["Shock"]),
        player(&["Mountain"; 4], &["Volcanic Fallout", "Shock"]),
    );
    let decree = g.player(One).battlefield[0].id;
    cast(&mut g, One, "Shock", Target::Player(Two)).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    cast(&mut g, Two, "Volcanic Fallout", Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(
        g.player(One).battlefield[0].counter_count(StatCounter::Depletion),
        1
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 18);

    cast(&mut g, Two, "Shock", Target::Player(One)).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.move_from_battlefield(One, decree, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 18);
    assert_eq!(g.player(One).hand[0].name, "Decree of Silence");
    assert_eq!(g.player(Two).graveyard.len(), 2);
}

#[test]
fn cast_counters_match_caster_and_card_type() {
    for (name, spell, caster, countered, sacrificed) in [
        ("Hesitation", "Shock", One, true, true),
        ("Lunar Force", "Shock", One, false, false),
        ("Lunar Force", "Shock", Two, true, true),
        ("Presence of the Master", "Shock", Two, false, false),
        (
            "Presence of the Master",
            "Glorious Anthem",
            One,
            true,
            false,
        ),
    ] {
        let mut g = game(player(&[name], &[]), player(&[], &[]));
        g.add_card_to_zone(
            caster,
            forge_native::game::card_identity::PlayerZone::Hand,
            card(spell),
        );
        let target = if spell == "Shock" {
            Target::Player(Two)
        } else {
            Target::None
        };
        g.cast_without_paying(caster, 0, target).unwrap();
        assert_eq!(
            g.stack_size(),
            if countered { 2 } else { 1 },
            "{name}, {spell}"
        );
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(Two).life,
            if spell == "Shock" && !countered {
                18
            } else {
                20
            }
        );
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == name),
            !sacrificed
        );
        if spell != "Shock" {
            assert!(g.player(One).graveyard.iter().any(|c| c.name == spell));
        }
    }
}

#[test]
fn cycling_a_counter_stacks_the_trigger_above_the_draw_and_allows_payment_or_decline() {
    for (name, accept, fee) in [
        ("Decree of Silence", true, None),
        ("Decree of Silence", false, None),
        ("Complicate", true, Some(false)),
        ("Complicate", true, Some(true)),
    ] {
        let mut g = game(
            player(&["Island"; 6], &[name]),
            player(&["Mountain"; 2], &["Shock"]),
        );
        cast(&mut g, Two, "Shock", Target::Player(One)).unwrap();
        let target = Target::Spell(g.top_spell_id().unwrap());
        assert!(g.cycle_targeting_stack(One, 0, Target::Ability(0)).is_err());
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
        g.cycle_targeting_stack(One, 0, target).unwrap();
        assert_eq!(g.player(One).graveyard[0].name, name);
        assert_eq!(g.player(One).hand.len(), 0);
        assert_eq!(
            g.abilities_on_stack().map(|a| a.kind).collect::<Vec<_>>(),
            [AbilityKind::Activated, AbilityKind::Triggered]
        );
        g.resolve_cycling_counter(accept, fee).unwrap();
        assert_eq!(g.player(One).hand.len(), 0);
        let countered = accept && fee != Some(true);
        assert_eq!(g.top_spell_id().is_none(), countered);
        assert_eq!(
            g.player(Two)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            if fee == Some(true) { 2 } else { 1 }
        );
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).hand[0].name, "Forest");
        assert_eq!(g.player(One).life, if countered { 20 } else { 18 });
    }

    let mut g = game(
        player(&["Island"; 6], &["Decree of Silence"]),
        player(&[], &[]),
    );
    g.cycle(One, 0).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Forest");
}

#[test]
fn nimble_obstructionist_counters_another_players_ability() {
    let mut g = game(
        player(
            &["Island", "Island", "Island", "Prodigal Pyromancer"],
            &["Nimble Obstructionist"],
        ),
        player(&["Prodigal Pyromancer"], &[]),
    );
    for (seat, index) in [(One, 3), (Two, 0)] {
        let id = g.player(seat).battlefield[index].id;
        g.activate_damage(seat, id, Target::Player(seat.opponent()))
            .unwrap();
    }
    let targets: Vec<_> = g.stack_targets().map(|(_, target)| target).collect();
    assert!(g.cycle_targeting_stack(One, 0, targets[0]).is_err());
    g.cycle_targeting_stack(One, 0, targets[1]).unwrap();
    assert!(g.resolve_cycling_counter(false, None).is_err());
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 19));
    assert_eq!(g.player(One).hand[0].name, "Forest");
}

#[test]
fn countering_one_of_two_activations_does_not_refund_costs_or_draw_on_a_fizzle() {
    let mut g = game(
        player(&["Island"; 3], &["Squelch", "Stifle"]),
        player(&["Prodigal Pyromancer"; 2], &[]),
    );
    let first = g.player(Two).battlefield[0].id;
    let second = g.player(Two).battlefield[1].id;
    g.activate_damage(Two, first, Target::Player(One)).unwrap();
    let ability = g.abilities_on_stack().next().unwrap();
    assert_eq!(
        (ability.kind, ability.controller),
        (AbilityKind::Activated, Two)
    );
    g.activate_damage(Two, second, Target::Player(Two)).unwrap();
    let target = Target::Ability(ability.id);
    cast(&mut g, One, "Squelch", target).unwrap();
    cast(&mut g, One, "Stifle", target).unwrap();
    g.resolve_top().unwrap();
    assert!(g.abilities_on_stack().all(|a| a.id != ability.id));
    g.resolve_top().unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).library.len(), 4);
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 19));
    assert!(g.player(Two).battlefield.iter().all(|p| p.tapped));
}
#[test]
fn an_activation_counter_draws_on_resolution_and_cannot_counter_a_trigger() {
    for counter in ["Squelch", "Bind"] {
        let mut g = game(
            player(&["Forest", "Island"], &[counter, "Mox Emerald"]),
            player(&["Prodigal Pyromancer", "Void Mirror"], &[]),
        );
        cast(&mut g, One, "Mox Emerald", Target::None).unwrap();
        let trigger = g.abilities_on_stack().next().unwrap();
        assert_eq!(trigger.kind, AbilityKind::Triggered);
        assert!(cast(&mut g, One, counter, Target::Ability(trigger.id)).is_err());
        g.resolve_stack().unwrap();
        let source = g.player(Two).battlefield[0].id;
        g.activate_damage(Two, source, Target::Player(One)).unwrap();
        let target = Target::Ability(g.abilities_on_stack().next().unwrap().id);
        cast(&mut g, One, counter, target).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).life, 20);
        assert_eq!(g.player(One).hand.last().unwrap().name, "Forest");
    }
}
#[test]
fn stifle_can_save_its_controller_from_a_pact_payment() {
    let mut g = game(
        player(&["Island"], &["Pact of the Titan", "Stifle"]),
        player(&[], &[]),
    );
    g.active = Two;
    cast(&mut g, One, "Pact of the Titan", Target::None).unwrap();
    g.resolve_top().unwrap();
    while g.active != One || g.phase != Phase::Upkeep {
        g.advance().unwrap();
    }
    let trigger = g.abilities_on_stack().next().unwrap();
    assert_eq!(
        (trigger.kind, trigger.controller),
        (AbilityKind::Triggered, One)
    );
    g.resolve_with_responses().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    assert_eq!(g.stack_size(), 0);
    assert!(g.player(One).graveyard.iter().any(|c| c.name == "Stifle"));
}
#[test]
fn an_upkeep_win_uses_the_stack_and_rechecks_life_on_resolution() {
    let mut p = player(
        &["Near-Death Experience", "Plains", "Mountain"],
        &["Lightning Helix"],
    );
    p.life = 1;
    let g = Game::new([p, player(&["Island"], &["Stifle"])]);
    let trigger = g.abilities_on_stack().next().unwrap();
    assert_eq!(
        (trigger.kind, trigger.controller),
        (AbilityKind::Triggered, One)
    );
    let mut won = g.clone();
    won.resolve_top().unwrap();
    assert_eq!(won.outcome, Outcome::Win(One));
    let mut denied = g.clone();
    denied.resolve_with_responses().unwrap();
    assert_eq!(denied.outcome, Outcome::InProgress);
    assert!(
        denied
            .player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Stifle")
    );
    let mut changed = g;
    cast(&mut changed, One, "Lightning Helix", Target::Player(Two)).unwrap();
    changed.resolve_stack().unwrap();
    assert_eq!(changed.player(One).life, 4);
    assert_eq!(changed.outcome, Outcome::InProgress);
}
#[test]
fn mixed_counter_targets_respect_the_stack_objects_type() {
    let mut g = game(
        player(&["Island"; 5], &["Tale's End", "Disallow", "Stifle"]),
        player(&[], &["Grizzly Bears", "Isamaru, Hound of Konda"]),
    );
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    let bears = Target::Spell(g.top_spell_id().unwrap());
    assert!(cast(&mut g, One, "Tale's End", bears).is_err());
    assert!(cast(&mut g, One, "Stifle", bears).is_err());
    cast(&mut g, One, "Disallow", bears).unwrap();
    g.resolve_stack().unwrap();
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    let legendary = Target::Spell(g.top_spell_id().unwrap());
    cast(&mut g, One, "Tale's End", legendary).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).graveyard.len(), 2);
}
#[test]
fn stiflenought_keeps_the_creature_through_its_own_trigger_with_either_answer() {
    for counter in ["Stifle", "Consign to Memory"] {
        let mut g = game(
            player(
                &["Island", "Wastes"],
                &["Phyrexian Dreadnought", counter, "Phyrexian Dreadnought"],
            ),
            player(&[], &[]),
        );
        forge_native::duel::main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.name == "Phyrexian Dreadnought")
                .count(),
            1
        );
        assert!(g.player(One).graveyard.iter().any(|c| c.name == counter));
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.is_land())
                .all(|b| b.tapped)
        );
        assert_eq!(g.stack_size(), 0);
    }
}
#[test]
fn the_dreadnought_sacrifices_only_the_source_on_insufficient_selected_power() {
    let p = player(
        &["Island", "Yargle, Glutton of Urborg", "Hill Giant"],
        &["Phyrexian Dreadnought"],
    );
    let ids = [p.battlefield[1].id, p.battlefield[2].id];
    let mut g = game(p, player(&[], &[]));
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert!(g.resolve_sacrifice_for_power(&[ids[0], ids[0]]).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut paid = g.clone();
    paid.resolve_sacrifice_for_power(&ids).unwrap();
    assert!(
        paid.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Phyrexian Dreadnought")
    );
    assert_eq!(paid.player(One).graveyard.len(), 2);
    g.resolve_sacrifice_for_power(&ids[..1]).unwrap();
    assert_eq!(g.player(One).graveyard.len(), 1);
    assert_eq!(g.player(One).graveyard[0].name, "Phyrexian Dreadnought");
}
#[test]
fn replicate_pays_each_cost_and_each_copy_can_choose_its_own_trigger() {
    let mut g = game(
        player(&["Island"; 2], &["Consign to Memory"]),
        player(&["Void Mirror"; 2], &["Black Lotus"]),
    );
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    let targets: Vec<_> = g
        .abilities_on_stack()
        .map(|a| Target::Ability(a.id))
        .collect();
    assert_eq!(targets.len(), 2);
    assert!(
        g.cast_replicated(One, CastFrom::Hand(0), targets[0], 0, 2)
            .is_err()
    );
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.cast_replicated(One, CastFrom::Hand(0), targets[0], 0, 1)
        .unwrap();
    assert_eq!(g.storm_count(), 2);
    assert!(g.resolve_copy_targets(&[]).is_err());
    g.resolve_copy_targets(&targets[1..]).unwrap();
    assert_eq!(g.storm_count(), 2);
    g.resolve_stack().unwrap();
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Black Lotus")
    );
    assert_eq!(g.player(One).graveyard.len(), 1);
}

#[test]
fn countering_a_bauble_search_keeps_its_sacrifice_paid_and_a_resolved_search_puts_a_basic_in_tapped()
 {
    let mut p = player(&["Wayfarer's Bauble", "Island", "Island"], &[]);
    p.library
        .extend([card("Snow-Covered Mountain"), card("Grizzly Bears")]);
    let source = p.battlefield[0].id;
    let mut g = game(p, player(&["Island"], &["Stifle"]));
    g.activate_basic_land_search(One, source).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Wayfarer's Bauble");
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    let mut countered = g.clone();
    let ability = Target::Ability(countered.abilities_on_stack().next().unwrap().id);
    cast(&mut countered, Two, "Stifle", ability).unwrap();
    countered.resolve_stack().unwrap();
    assert_eq!(countered.player(One).library.len(), 6);
    let mut failed_search = g.clone();
    failed_search.resolve_basic_land_search(None).unwrap();
    assert_eq!(failed_search.player(One).battlefield.len(), 2);
    assert!(g.resolve_basic_land_search(Some(0)).is_err());
    g.resolve_basic_land_search(Some(1)).unwrap();
    let land = g.player(One).battlefield.last().unwrap();
    assert_eq!(land.card.name, "Snow-Covered Mountain");
    assert!(land.tapped);
    assert_eq!(g.player(One).library.len(), 5);
}

#[test]
fn a_vault_extra_turn_can_be_countered_and_voltaic_key_can_target_itself() {
    use forge_native::game::{depths::PermanentRef, vault::Action};
    let mut p = player(
        &[
            "Time Vault",
            "Voltaic Key",
            "Manifold Key",
            "Island",
            "Island",
        ],
        &[],
    );
    p.battlefield[0].tapped = false;
    let ids = p
        .battlefield
        .iter()
        .map(|b| PermanentRef {
            controller: One,
            id: b.id,
        })
        .collect::<Vec<_>>();
    let mut g = Game::new([p, player(&["Island"], &["Stifle"])]);
    g.phase = Phase::Main2;
    assert!(
        g.activate_vault_action(ids[2], Action::Untap(ids[2]))
            .is_err()
    );
    g.activate_vault_action(ids[1], Action::Untap(ids[1]))
        .unwrap();
    g.resolve_top().unwrap();
    assert!(!g.player(One).battlefield[1].tapped);
    g.activate_vault_action(ids[0], Action::ExtraTurn).unwrap();
    let ability = g.abilities_on_stack().next().unwrap().id;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    g.advance().unwrap();
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    assert!(g.player(One).battlefield[0].tapped);
}

#[test]
fn skipping_a_vault_turn_untaps_only_that_vault_and_preserves_the_next_normal_turn() {
    use forge_native::game::{depths::PermanentRef, vault::Action};
    let mut p = player(&["Time Vault"], &[]);
    p.battlefield[0].tapped = false;
    let vault = PermanentRef {
        controller: One,
        id: p.battlefield[0].id,
    };
    let mut g = Game::new([p, player(&["Forest"], &[])]);
    g.phase = Phase::Main2;
    g.activate_vault_action(vault, Action::ExtraTurn).unwrap();
    g.resolve_top().unwrap();
    g.advance().unwrap();
    let mut take = g.clone();
    take.advance().unwrap();
    assert_eq!((take.active, take.turn), (One, 2));
    assert!(take.player(One).battlefield[0].tapped);
    let invalid = PermanentRef {
        controller: Two,
        id: 77,
    };
    assert!(g.advance_skipping_vault_turns(&[vault, invalid]).is_err());
    assert_eq!(g.turn, 1);
    assert!(g.player(One).battlefield[0].tapped);
    g.advance_skipping_vault_turns(&[vault]).unwrap();
    assert_eq!((g.active, g.turn), (Two, 2));
    assert!(!g.player(One).battlefield[0].tapped);
}

#[test]
fn ordinary_extra_turns_and_final_fortune_keep_their_own_end_steps() {
    let p = player(&[], &["Final Fortune", "Time Walk"]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    for _ in 0..2 {
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
    }
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!((g.turn, g.active), (2, One));
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    g.advance().unwrap();
    assert_eq!((g.turn, g.active), (3, One));
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
}

#[test]
fn ring_cast_protection_uses_the_stack_and_expires_as_its_controllers_turn_begins() {
    let mut g = game(
        player(&[], &["The One Ring"]),
        player(&["Mountain", "Prodigal Pyromancer"], &["Lightning Bolt"]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    cast(&mut g, Two, "Lightning Bolt", Target::Player(One)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 17);
    let id = g.player(Two).battlefield[1].id;
    assert!(g.activate_damage(Two, id, Target::Player(One)).is_err());
    assert!(!g.player(Two).battlefield[1].tapped);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(g.player(One).protected_until_next_turn);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(!g.player(One).protected_until_next_turn);
    g.activate_damage(Two, id, Target::Player(One)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 16);
}

#[test]
fn burden_draw_and_upkeep_read_the_count_on_resolution_including_last_known_information() {
    use forge_native::game::depths::PermanentRef;
    let mut p = player(
        &["The One Ring", "Island", "Island", "Island", "Island"],
        &["Paradoxical Outcome"],
    );
    p.library = vec![card("Island"); 8];
    p.battlefield[0].burden_counters = 1;
    let source = PermanentRef {
        controller: One,
        id: p.battlefield[0].id,
    };
    let mut g = Game::new([p, Player::default()]);
    assert_eq!(g.stack_size(), 1);
    g.activate_burden_draw(source).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 3);
    assert_eq!(g.player(One).battlefield[0].burden_counters, 2);
    assert_eq!(g.player(One).life, 20);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 18);
    assert!(!g.player(One).protected_until_next_turn);
    // Untap on a later turn, then remove the Ring in response to its draw.
    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::End;
    g.advance().unwrap();
    g.activate_burden_draw(source).unwrap();
    g.cast_returning_permanents(One, CastFrom::Hand(0), &[source.id])
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).library.len(), 3); // one from Outcome and two from the departed Ring
    assert_eq!(g.player(One).life, 16);
}

#[test]
fn show_and_tell_does_not_grant_cast_protection_and_stifle_can_counter_the_cast_entry_trigger() {
    let mut g = game(
        player(&[], &["Show and Tell", "The One Ring"]),
        player(&[], &[]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_show_and_tell([Some(0), None]).unwrap();
    assert_eq!(g.stack_size(), 0);
    assert!(!g.player(One).protected_until_next_turn);
    let mut g = game(
        player(&[], &["The One Ring"]),
        player(&["Island"], &["Stifle"]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let trigger = g.abilities_on_stack().next().unwrap();
    cast(&mut g, Two, "Stifle", Target::Ability(trigger.id)).unwrap();
    g.resolve_stack().unwrap();
    assert!(!g.player(One).protected_until_next_turn);
}

#[test]
fn protection_prevents_combat_damage_and_manifold_key_evasion_expires() {
    use forge_native::game::{depths::PermanentRef, vault::Action};
    let mut p = player(
        &[
            "Manifold Key",
            "Runeclaw Bear",
            "Mountain",
            "Mountain",
            "Mountain",
        ],
        &[],
    );
    let refer = |id| PermanentRef {
        controller: One,
        id,
    };
    let (key, bear) = (refer(p.battlefield[0].id), refer(p.battlefield[1].id));
    let mut q = player(&["Runeclaw Bear"], &[]);
    q.protected_until_next_turn = true;
    p.battlefield[1].summoning_sick = false;
    let mut g = game(p, q);
    g.activate_vault_action(key, Action::MakeUnblockable(bear))
        .unwrap();
    g.resolve_top().unwrap();
    g.phase = Phase::Combat;
    assert!(g.combat(&[(1, Some(0))]).is_err());
    g.combat(&[(1, None)]).unwrap();
    assert_eq!(g.player(Two).life, 20);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(!g.player(Two).protected_until_next_turn);
    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::Combat;
    g.combat(&[(1, Some(0))]).unwrap();
    assert!(g.player(Two).battlefield.is_empty());
}

#[test]
fn tinker_sacrifices_at_cast_and_searches_for_an_artifact_at_resolution() {
    let mut p = player(
        &["Island", "Island", "Sol Ring", "Mishra's Bauble"],
        &["Tinker"],
    );
    p.library.push(card("The One Ring"));
    let sol = p.battlefield[2].id;
    let mut g = game(p, player(&["Island", "Island"], &["Counterspell"]));
    assert!(
        g.cast_sacrificing_artifact(One, CastFrom::Hand(0), g.player(One).battlefield[0].id)
            .is_err()
    );
    g.cast_sacrificing_artifact(One, CastFrom::Hand(0), sol)
        .unwrap();
    assert!(g.player(One).graveyard.iter().any(|c| c.name == "Sol Ring"));
    assert_eq!(g.player(One).library.len(), 5);
    let mut countered = g.clone();
    let spell = countered.top_spell_id().unwrap();
    cast(&mut countered, Two, "Counterspell", Target::Spell(spell)).unwrap();
    countered.resolve_stack().unwrap();
    assert_eq!(countered.player(One).graveyard.len(), 2);
    assert_eq!(countered.player(One).library.len(), 5);
    let mut declined = g.clone();
    declined.resolve_artifact_search(None).unwrap();
    assert_eq!(declined.player(One).library.len(), 5);
    assert!(g.resolve_artifact_search(Some(1)).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_artifact_search(Some(0)).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "The One Ring"
    );
    assert_eq!(g.stack_size(), 0);
    assert!(!g.player(One).protected_until_next_turn);
}

#[test]
fn bauble_peeks_privately_and_draws_on_the_next_upkeep_even_when_it_is_an_opponents_turn() {
    let mut g = game(
        player(&["Mishra's Bauble"], &[]),
        player(&["Island"], &["Stifle"]),
    );
    let id = g.player(One).battlefield[0].id;
    g.activate_peek(One, id, Two).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Mishra's Bauble");
    assert!(g.resolve_private_peek(Two).is_err());
    let mut denied = g.clone();
    let event = denied.abilities_on_stack().next().unwrap().id;
    cast(&mut denied, Two, "Stifle", Target::Ability(event)).unwrap();
    denied.resolve_stack().unwrap();
    denied.phase = Phase::End;
    denied.advance().unwrap();
    assert_eq!(denied.stack_size(), 0);
    assert_eq!(g.resolve_private_peek(One).unwrap().unwrap().name, "Forest");
    assert!(g.player(One).hand.is_empty());
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    assert_eq!(g.abilities_on_stack().next().unwrap().controller, One);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
    assert!(g.player(Two).hand.iter().all(|c| c.name == "Stifle"));
}

#[test]
fn paradoxical_outcome_requires_distinct_legal_targets_and_counts_only_returns_to_its_controllers_hand()
 {
    let mut p = player(
        &[
            "Island",
            "Island",
            "Island",
            "Island",
            "Runeclaw Bear",
            "Sol Ring",
            "Runeclaw Bear",
        ],
        &["Paradoxical Outcome"],
    );
    p.battlefield[5].card.owner = Some(Two);
    p.battlefield[6].card.is_token = true;
    let ids: Vec<_> = p.battlefield.iter().map(|b| b.id).collect();
    let mut g = game(p, Player::default());
    for invalid in [vec![ids[4], ids[4]], vec![ids[0]], vec![ids[6]]] {
        assert!(
            g.cast_returning_permanents(One, CastFrom::Hand(0), &invalid)
                .is_err()
        );
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.cast_returning_permanents(One, CastFrom::Hand(0), &ids[4..6])
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Sol Ring");
    assert_eq!(g.player(One).library.len(), 3);
    assert_eq!(g.player(One).hand.len(), 2);
}

#[test]
fn welder_rechecks_both_targets_and_can_exchange_an_opponents_artifacts() {
    use forge_native::game::{
        artifact_recursion::{Action, Method},
        depths::PermanentRef,
    };
    let p = player(&["Goblin Welder", "Mountain"], &["Lightning Bolt"]);
    let mut q = player(&["Mishra's Bauble"], &[]);
    q.graveyard.push(card("Time Vault"));
    let source = PermanentRef {
        controller: One,
        id: p.battlefield[0].id,
    };
    let artifact = PermanentRef {
        controller: Two,
        id: q.battlefield[0].id,
    };
    let mut g = game(p, q);
    let graveyard_id = g.player(Two).graveyard[0].graveyard_id.unwrap();
    let action = Action {
        source,
        artifact,
        graveyard_id,
        method: Method::Welder,
    };
    g.activate_artifact_recursion(action).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .all(|c| c.name != "Mishra's Bauble")
    );
    let mut yard_gone = g.clone();
    yard_gone.exile_from_graveyard(Two, 0).unwrap();
    yard_gone.resolve_stack().unwrap();
    assert_eq!(
        yard_gone.player(Two).battlefield[0].card.name,
        "Mishra's Bauble"
    );
    let mut body_gone = g.clone();
    body_gone.activate_peek(Two, artifact.id, One).unwrap();
    body_gone.resolve_stack().unwrap();
    assert!(body_gone.player(Two).battlefield.is_empty());
    assert_eq!(body_gone.player(Two).graveyard.len(), 2);
    cast(
        &mut g,
        One,
        "Lightning Bolt",
        Target::Creature {
            controller: One,
            id: source.id,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield[0].card.name, "Time Vault");
    assert!(g.player(Two).battlefield[0].tapped);
    assert_eq!(g.player(Two).graveyard[0].name, "Mishra's Bauble");
}

#[test]
fn engineer_search_and_recursion_pay_their_costs_and_can_be_countered_separately() {
    use forge_native::game::{
        artifact_recursion::{Action, Method},
        depths::PermanentRef,
    };
    let mut p = player(&["Mountain", "Mishra's Bauble"], &["Goblin Engineer"]);
    p.library.push(card("Time Vault"));
    let mut g = game(p, player(&["Island"], &["Stifle"]));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    let mut decline = g.clone();
    decline.resolve_engineer_search(false, None).unwrap();
    assert_eq!(
        decline.player(One).library.last().unwrap().name,
        "Time Vault"
    );
    assert!(g.resolve_engineer_search(true, Some(1)).is_err());
    g.resolve_engineer_search(true, Some(0)).unwrap();
    let p = g.player(One);
    let action = Action {
        source: PermanentRef {
            controller: One,
            id: p.battlefield[2].id,
        },
        method: Method::Engineer,
        artifact: PermanentRef {
            controller: One,
            id: p.battlefield[1].id,
        },
        graveyard_id: p.graveyard[0].graveyard_id.unwrap(),
    };
    assert!(g.activate_artifact_recursion(action).is_err());
    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::End;
    g.advance().unwrap();
    g.activate_artifact_recursion(action).unwrap();
    assert_eq!(g.player(One).graveyard.len(), 2);
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    let mut stifle = g.clone();
    let id = stifle.abilities_on_stack().next().unwrap().id;
    cast(&mut stifle, Two, "Stifle", Target::Ability(id)).unwrap();
    stifle.resolve_stack().unwrap();
    assert_eq!(stifle.player(One).graveyard.len(), 2);
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Time Vault"
    );
}

#[test]
fn oath_is_optional_rechecks_its_target_and_uses_the_active_players_library() {
    let mut p = player(&["Oath of Druids"], &[]);
    p.library = vec![card("Island"), card("Runeclaw Bear"), card("Mountain")];
    let mut q = player(&["Runeclaw Bear"], &["Unsummon"]);
    q.put_in_play(card("Island"));
    let mut g = Game::new([p, q]);
    let mut declined = g.clone();
    declined.resolve_oath(false).unwrap();
    assert_eq!(declined.player(One).library.len(), 3);
    let mut fizzled = g.clone();
    let id = fizzled.player(Two).battlefield[0].id;
    cast(
        &mut fizzled,
        Two,
        "Unsummon",
        Target::Creature {
            controller: Two,
            id,
        },
    )
    .unwrap();
    fizzled.resolve_stack().unwrap();
    assert_eq!(fizzled.player(One).library.len(), 3);
    g.resolve_oath(true).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Runeclaw Bear"
    );
    assert_eq!(g.player(One).graveyard[0].name, "Mountain");
    assert_eq!(g.player(One).library.last().unwrap().name, "Island");
    // The active opponent chooses even when the enchantment is controlled by the other player.
    let p = player(&["Oath of Druids", "Runeclaw Bear"], &[]);
    let mut q = player(&[], &[]);
    q.library = vec![card("Island"), card("Mountain")];
    let mut g = Game::with_starting_player([p, q], Two);
    assert_eq!(g.abilities_on_stack().next().unwrap().controller, One);
    g.resolve_oath(true).unwrap();
    assert!(g.player(Two).library.is_empty());
    assert_eq!(g.player(Two).graveyard.len(), 2);
    assert_eq!(g.outcome, Outcome::InProgress);
}

#[test]
fn atraxa_reveal_keeps_one_per_type_and_randomizes_only_the_remaining_revealed_cards() {
    let mut p = player(&[], &["Atraxa, Grand Unifier"]);
    p.library = vec![card("Mountain"); 8];
    p.library.extend(
        [
            "Island",
            "Lightning Bolt",
            "Ornithopter",
            "Sol Ring",
            "Runeclaw Bear",
        ]
        .map(card),
    );
    let mut g = game(p, Player::default());
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let mut automatic = g.clone();
    automatic.resolve_stack().unwrap();
    assert_eq!(automatic.player(One).hand.len(), 4);
    for invalid in [
        vec![(1, "Creature")],
        vec![(2, "Artifact"), (2, "Creature")],
        vec![(4, "Land"), (5, "Land")],
        vec![(10, "Land")],
    ] {
        assert!(g.resolve_type_reveal(&invalid).is_err());
        assert_eq!(g.stack_size(), 1);
        assert_eq!(g.player(One).library.len(), 13);
    }
    g.resolve_type_reveal(&[
        (2, "Artifact"),
        (0, "Creature"),
        (3, "Instant"),
        (4, "Land"),
    ])
    .unwrap();
    assert_eq!(g.player(One).hand.len(), 4);
    assert_eq!(g.player(One).hand[1].name, "Ornithopter");
    assert_eq!(g.player(One).library.len(), 9);
    assert!(
        g.player(One)
            .library
            .iter()
            .rev()
            .take(3)
            .all(|c| c.name == "Mountain")
    );
}

#[test]
fn top_can_draw_in_response_to_its_rearrangement_and_rearrange_itself_on_the_library() {
    use forge_native::game::depths::PermanentRef;
    let mut p = player(&["Sensei's Divining Top", "Island", "Mystic Forge"], &[]);
    p.library = ["Mountain", "Forest", "Plains"].map(card).into();
    let top = PermanentRef {
        controller: One,
        id: p.battlefield[0].id,
    };
    let forge = PermanentRef {
        controller: One,
        id: p.battlefield[2].id,
    };
    let mut g = game(p, Player::default());
    g.activate_rearrange(top).unwrap();
    g.activate_top_draw(top).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Plains");
    assert_eq!(
        g.player(One).visible_top().unwrap().name,
        "Sensei's Divining Top"
    );
    assert!(g.resolve_rearrange(&[2, 2, 0]).is_err());
    g.resolve_rearrange(&[2, 0, 1]).unwrap();
    assert_eq!(g.player(One).visible_top().unwrap().name, "Mountain");
    assert!(CastFrom::LibraryTop.card(g.player(One)).is_none());
    g.activate_top_exile(forge).unwrap();
    assert_eq!(g.player(One).life, 19);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Mountain");
    assert_eq!(
        CastFrom::LibraryTop.card(g.player(One)).unwrap().name,
        "Sensei's Divining Top"
    );
}

#[test]
fn fleshraker_uses_the_normal_stack_when_top_is_cast_and_spawn_can_pay_for_the_next_cast() {
    use forge_native::game::{depths::PermanentRef, raker::Action};
    let mut p = player(
        &[
            "Mystic Forge",
            "Glaring Fleshraker",
            "Sensei's Divining Top",
            "Mountain",
        ],
        &[],
    );
    p.library = vec![card("Island"); 10];
    let mut q = Player::default();
    q.life = 2;
    let mut g = game(p, q);
    for remaining in [2, 1] {
        let id = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Sensei's Divining Top")
            .unwrap()
            .id;
        g.activate_top_draw(PermanentRef {
            controller: One,
            id,
        })
        .unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.next_forge_loop(One), Some(Action::CastTop));
        g.cast_from(CastFrom::LibraryTop, Target::None).unwrap();
        assert_eq!(g.stack_size(), 2);
        g.resolve_top().unwrap();
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.is_token && b.card.has_type("Spawn"))
        );
        assert_eq!(g.player(Two).life, remaining);
        g.resolve_top().unwrap();
        assert_eq!(g.player(Two).life, remaining - 1);
        if remaining > 1 {
            g.resolve_top().unwrap();
        }
    }
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
fn forge_offers_a_colorless_or_artifact_spell_only_while_it_is_on_top_and_timing_still_applies() {
    let mut p = player(&["Mystic Forge", "Island", "Island"], &[]);
    p.library = ["Mountain", "Lightning Bolt", "Ornithopter"]
        .map(card)
        .into();
    let mut g = game(p, Player::default());
    assert!(
        g.cast_with_priority(Two, CastFrom::LibraryTop, Target::None, 0)
            .is_err()
    );
    g.phase = Phase::Combat;
    assert!(g.cast_from(CastFrom::LibraryTop, Target::None).is_err());
    g.phase = Phase::Main1;
    g.cast_from(CastFrom::LibraryTop, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).visible_top().unwrap().name, "Lightning Bolt");
    assert!(CastFrom::LibraryTop.card(g.player(One)).is_none());
}

#[test]
fn cauldron_binds_an_opponents_exiled_creature_and_its_counter_trigger_can_be_stifled() {
    use forge_native::game::{cauldron::GraveyardCard, depths::PermanentRef};
    let p = player(
        &[
            "Agatha's Soul Cauldron",
            "Grizzly Bears",
            "Island",
            "Island",
            "Island",
            "Island",
        ],
        &["Paradoxical Outcome"],
    );
    let mut q = player(&["Island"], &["Stifle"]);
    q.graveyard.push(card("Prodigal Pyromancer"));
    let cauldron = PermanentRef {
        controller: One,
        id: p.battlefield[0].id,
    };
    let bear = p.battlefield[1].id;
    let mut g = game(p, q);
    let target = GraveyardCard {
        owner: Two,
        id: g.player(Two).graveyard[0].graveyard_id.unwrap(),
    };
    g.activate_cauldron_exile(cauldron, target).unwrap();
    assert!(g.resolve_cauldron_exile(Some(cauldron.id)).is_err());
    g.resolve_cauldron_exile(Some(bear)).unwrap();
    assert_eq!(g.player(Two).exile[0].exiled_by, Some((One, cauldron.id)));
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 0);
    let mut denied = g.clone();
    let ab = denied.abilities_on_stack().next().unwrap().id;
    cast(&mut denied, Two, "Stifle", Target::Ability(ab)).unwrap();
    denied.resolve_stack().unwrap();
    assert!(
        denied
            .activate_damage(One, bear, Target::Player(Two))
            .is_err()
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 1);
    assert_eq!(
        g.player(One).battlefield[1].card.colors,
        card("Grizzly Bears").colors
    );
    g.activate_damage(One, bear, Target::Player(Two)).unwrap();
    g.cast_returning_permanents(One, CastFrom::Hand(0), &[cauldron.id])
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 19); // the activation survives losing the granting permanent
    assert!(g.player(One).battlefield[0].card.tap_damage.is_none());
    assert_eq!(g.player(Two).exile.len(), 1);
}

#[test]
fn cauldron_converts_mana_for_creature_activations_and_preserves_both_abilities_on_a_host() {
    use forge_native::game::{
        artifact_recursion::{Action, Method},
        depths::PermanentRef,
    };
    let mut p = player(
        &[
            "Agatha's Soul Cauldron",
            "Island",
            "Mishra's Bauble",
            "Prodigal Pyromancer",
        ],
        &["Lightning Bolt"],
    );
    let id = p.battlefield[0].id;
    let host = p.battlefield[3].id;
    p.battlefield[3].plus_one_counters = 1;
    let mut engineer = card("Goblin Engineer");
    engineer.exiled_by = Some((One, id));
    p.exile.push(engineer);
    p.graveyard.push(card("Time Vault"));
    let fodder = p.battlefield[2].id;
    let mut g = game(p, Player::default());
    let r = PermanentRef {
        controller: One,
        id: host,
    };
    assert!(cast(&mut g, One, "Lightning Bolt", Target::Player(Two)).is_err());
    let mut native = g.clone();
    native
        .activate_damage(One, host, Target::Player(Two))
        .unwrap();
    native.resolve_stack().unwrap();
    assert_eq!(native.player(Two).life, 19);
    let a = Action {
        source: r,
        method: Method::Engineer,
        artifact: PermanentRef {
            controller: One,
            id: fodder,
        },
        graveyard_id: g.player(One).graveyard[0].graveyard_id.unwrap(),
    };
    g.activate_artifact_recursion(a).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Time Vault"
    );
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Island")
            .unwrap()
            .tapped
    );
}

#[test]
fn cauldron_allows_selecting_between_two_damage_abilities_without_copying_keywords() {
    use forge_native::game::depths::PermanentRef;
    let mut p = player(&["Agatha's Soul Cauldron", "Grizzly Bears"], &[]);
    let cauldron = p.battlefield[0].id;
    let host = PermanentRef {
        controller: One,
        id: p.battlefield[1].id,
    };
    p.battlefield[1].plus_one_counters = 1;
    for name in ["Prodigal Pyromancer", "Kamahl, Pit Fighter"] {
        let mut c = card(name);
        c.exiled_by = Some((One, cauldron));
        p.exile.push(c);
    }
    let mut g = game(p, Player::default());
    let heavy = g.player(One).exile[1].exile_id.unwrap();
    let mut first = g.clone();
    first
        .activate_damage(One, host.id, Target::Player(Two))
        .unwrap();
    first.resolve_stack().unwrap();
    assert_eq!(first.player(Two).life, 19);
    assert!(
        g.choose_activated_definition(host, Some((Two, heavy)))
            .is_err()
    );
    g.choose_activated_definition(host, Some((One, heavy)))
        .unwrap();
    assert!(!g.player(One).battlefield[1].has_haste());
    g.activate_damage(One, host.id, Target::Player(Two))
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 17);
}

#[test]
fn countering_the_throne_keeps_its_sacrifice_and_its_reserved_mana_paid() {
    let mut g = game(
        player(
            &["Throne of the High City", "Forest", "Forest", "Forest"],
            &[],
        ),
        player(&["Island"], &["Stifle"]),
    );
    let source = forge_native::game::depths::PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    assert!(g.activate_crown(source).is_err());
    assert!(g.player(One).battlefield.iter().all(|c| !c.tapped));

    let mut g = game(
        player(
            &[
                "Throne of the High City",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
            ],
            &[],
        ),
        player(&["Island"], &["Stifle"]),
    );
    g.become_monarch(Two);
    let source = forge_native::game::depths::PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.activate_crown(source).unwrap();
    let ability = g.abilities_on_stack().next().unwrap();
    cast(&mut g, Two, "Stifle", Target::Ability(ability.id)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.monarch(), Some(Two));
    assert_eq!(g.player(One).graveyard[0].name, "Throne of the High City");
    assert!(g.player(One).battlefield.iter().all(|c| c.tapped));
}

#[test]
fn the_monarch_draw_belongs_to_its_original_controller_and_can_be_countered() {
    for counter in [false, true] {
        let mut g = game(
            player(&[], &["Palace Sentinels"]),
            player(&["Island"], &["Stifle"]),
        );
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.monarch(), None);
        assert_eq!(g.abilities_on_stack().count(), 1);
        g.resolve_top().unwrap();
        assert_eq!(g.monarch(), Some(One));
        g.phase = Phase::Main2;
        g.advance().unwrap();
        let draw = g.abilities_on_stack().next().unwrap();
        assert_eq!((draw.controller, draw.kind), (One, AbilityKind::Triggered));
        g.become_monarch(Two);
        if counter {
            cast(&mut g, Two, "Stifle", Target::Ability(draw.id)).unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).hand.len(), usize::from(!counter));
        assert_eq!(g.monarch(), Some(Two));
    }
}

#[test]
fn only_unprevented_creature_combat_damage_transfers_the_crown() {
    for protected in [false, true] {
        let mut defender = player(&[], &[]);
        defender.protected_until_next_turn = protected;
        let mut g = game(
            player(&["Grizzly Bears", "Prodigal Pyromancer"], &[]),
            defender,
        );
        g.become_monarch(Two);
        let pinger = g.player(One).battlefield[1].id;
        let ping = g.activate_damage(One, pinger, Target::Player(Two));
        if protected {
            assert!(ping.is_err());
        } else {
            ping.unwrap();
            g.resolve_stack().unwrap();
        }
        assert_eq!(g.monarch(), Some(Two));
        g.phase = Phase::Combat;
        g.combat(&[(0, None)]).unwrap();
        assert_eq!(g.monarch(), Some(if protected { Two } else { One }));
    }
}

#[test]
fn spell_cost_increases_precede_reductions_and_end_when_the_source_leaves() {
    let mut g = game(
        player(&["Grand Arbiter Augustin IV", "Island", "Plains"], &[]),
        player(&["Sphere of Resistance", "Island"], &[]),
    );
    let spell = card("Absorb");
    let affordable = |g: &Game, seat, spell: &Card, cost: &str| {
        g.player(seat)
            .plan_spell_payment(spell, cost.parse().unwrap(), 0)
            .is_some()
    };
    // A white-blue spell gets two separate reductions. Neither reduction pays a colored symbol.
    assert!(affordable(&g, One, &spell, "1 W U"));
    assert!(!affordable(&g, One, &spell, "W U U"));
    assert!(!affordable(&g, Two, &spell, "0"));
    let orb = g.player(Two).battlefield[0].id;
    g.move_from_battlefield(Two, orb, forge_native::game::Destination::Graveyard)
        .unwrap();
    assert!(affordable(&g, Two, &spell, "0"));
    assert!(!affordable(&g, Two, &spell, "U"));
    let arbiter = g.player(One).battlefield[0].id;
    g.move_from_battlefield(One, arbiter, forge_native::game::Destination::Graveyard)
        .unwrap();
    assert!(affordable(&g, Two, &spell, "U"));
}

#[test]
fn thalia_taxes_an_alternative_free_cast_and_leaves_creature_spells_alone() {
    let mut g = game(
        player(
            &["Omniscience", "Island"],
            &["Grizzly Bears", "Ancestral Recall"],
        ),
        player(&["Thalia, Guardian of Thraben"], &[]),
    );
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert!(!g.player(One).battlefield[1].tapped);
    g.cast_from(CastFrom::Hand(0), Target::Player(One)).unwrap();
    assert!(g.player(One).battlefield[1].tapped);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 3);
}

#[test]
fn two_lords_grant_each_other_islandwalk_and_both_sides_other_merfolk_get_the_bonus() {
    let mut g = game(
        player(
            &[
                "Lord of Atlantis",
                "Lord of Atlantis",
                "Merfolk of the Pearl Trident",
            ],
            &[],
        ),
        player(&["Island", "Merfolk of the Pearl Trident"], &[]),
    );
    for b in &g.player(One).battlefield {
        assert_eq!(b.power_toughness(), Some((3, 3)));
    }
    assert_eq!(g.player(Two).battlefield[1].power_toughness(), Some((3, 3)));
    let mut defender = g.clone();
    defender.phase = Phase::Combat;
    assert!(defender.combat(&[(0, Some(1))]).is_err());
    let first = g.player(One).battlefield[0].id;
    g.move_from_battlefield(One, first, forge_native::game::Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
    assert_eq!(g.player(Two).battlefield[1].power_toughness(), Some((2, 2)));
    g.phase = Phase::Combat;
    g.combat(&[(0, Some(1))]).unwrap();
}

#[test]
fn phasing_saves_the_same_permanent_from_a_spell_and_returns_its_equipment() {
    use forge_native::game::{card_identity::PlayerZone::Battlefield, depths::PermanentRef};
    let mut g = game(
        player(
            &["Grizzly Bears", "Short Sword", "Island", "Island"],
            &["Slip Out the Back"],
        ),
        player(&["Mountain"], &["Lightning Bolt"]),
    );
    let bear = g.player(One).battlefield[0].id;
    let card_id = g.player(One).battlefield[0].card.game_id.unwrap();
    let sword = g.player(One).battlefield[1].id;
    g.equip(sword, bear).unwrap();
    g.resolve_stack().unwrap();
    let target = Target::Creature {
        controller: One,
        id: bear,
    };
    cast(&mut g, Two, "Lightning Bolt", target).unwrap();
    cast(&mut g, One, "Slip Out the Back", target).unwrap();
    assert_eq!(g.stack_card_ids().len(), 2);
    g.resolve_top().unwrap();
    assert!(!g.card_ids_in_zones(&[Battlefield]).contains(&card_id));
    assert!(
        g.card_ids_including_phased(&[Battlefield])
            .contains(&card_id)
    );
    assert!(
        g.phase_in(PermanentRef {
            controller: One,
            id: sword
        })
        .is_err()
    );
    g.resolve_stack().unwrap();
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    assert!(!g.card_ids_in_zones(&[Battlefield]).contains(&card_id));
    g.phase = Phase::End;
    g.advance().unwrap();
    let b = &g.player(One).battlefield[0];
    assert_eq!(b.id, bear);
    assert_eq!(b.card.game_id, Some(card_id));
    assert_eq!(
        (b.plus_one_counters, b.marked_damage(), b.power_toughness()),
        (1, 0, Some((4, 4)))
    );
    assert_eq!(g.player(One).battlefield[1].attached_to, Some(bear));
    assert_eq!(g.player(Two).graveyard[0].name, "Lightning Bolt");
}

#[test]
fn native_phasing_alternates_on_its_controllers_untaps_and_an_artifact_can_be_phased_by_a_spell() {
    use forge_native::game::card_identity::PlayerZone::Battlefield;
    let mut g = game(
        player(
            &["Breezekeeper", "Sol Ring", "Island", "Island"],
            &["Reality Ripple"],
        ),
        player(&[], &[]),
    );
    let ring = g.player(One).battlefield[1].id;
    let id = g.player(One).battlefield[0].card.game_id.unwrap();
    let target = Target::Creature {
        controller: One,
        id: ring,
    };
    cast(&mut g, One, "Reality Ripple", target).unwrap();
    g.resolve_stack().unwrap();
    for expected in [true, false, false, true] {
        g.phase = Phase::End;
        g.advance().unwrap();
        assert_eq!(g.card_ids_in_zones(&[Battlefield]).contains(&id), expected);
        assert!(g.all_card_ids().contains(&id));
    }
    assert_eq!(g.player(One).battlefield[1].id, ring);
}

#[test]
fn simultaneous_phasing_rechecks_targets_and_keeps_equipment_with_the_host() {
    use forge_native::game::{Destination, depths::PermanentRef};
    let mut p = player(
        &[
            "Short Sword",
            "Grizzly Bears",
            "Runeclaw Bear",
            "Plains",
            "Plains",
            "Plains",
            "Plains",
            "Plains",
        ],
        &["Clever Concealment"],
    );
    p.battlefield[2].card.is_token = true;
    let targets = p.battlefield[..3].iter().map(|b| b.id).collect::<Vec<_>>();
    let land = p.battlefield[3].id;
    let mut g = game(p, Player::default());
    g.equip(targets[0], targets[1]).unwrap();
    g.resolve_stack().unwrap();
    for invalid in [vec![land], vec![targets[0]; 2]] {
        assert!(
            g.cast_targeting_controlled_permanents(One, CastFrom::Hand(0), &invalid)
                .is_err()
        );
    }
    g.cast_targeting_controlled_permanents(One, CastFrom::Hand(0), &targets)
        .unwrap();
    let mut removed = g.clone();
    removed
        .move_from_battlefield(One, targets[2], Destination::Hand)
        .unwrap();
    removed.resolve_stack().unwrap();
    assert_eq!(removed.player(One).battlefield.len(), 5);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 5);
    let phase = |id| PermanentRef {
        controller: One,
        id,
    };
    assert!(g.phase_in(phase(targets[0])).is_err());
    g.phase_in(phase(targets[1])).unwrap();
    assert_eq!(g.player(One).battlefield[0].attached_to, Some(targets[1]));
    g.phase_in(phase(targets[2])).unwrap();
    assert!(g.player(One).battlefield[2].card.is_token);
}

#[test]
fn linked_phasing_releases_only_its_remembered_creature_when_the_source_leaves() {
    use forge_native::game::{Destination, depths::PermanentRef};
    let mut g = game(
        player(&["Swamp"; 3], &["Oubliette"]),
        player(&["Grizzly Bears", "Serra Angel"], &[]),
    );
    cast(&mut g, One, "Oubliette", Target::None).unwrap();
    g.resolve_top().unwrap();
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    let bear = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    g.choose_phasing_entry_target(bear).unwrap();
    let mut interrupted = g.clone();
    interrupted
        .move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    interrupted.resolve_stack().unwrap();
    assert_eq!(interrupted.player(Two).battlefield.len(), 2);
    assert!(interrupted.player(One).command_zone.is_empty());
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield.len(), 1);
    assert_eq!(g.player(One).command_zone[0].name, "Oubliette's Effect");
    let mut released = g.clone();
    released.phase_in(bear).unwrap();
    assert!(released.player(One).command_zone.is_empty());
    released.phase_out(bear).unwrap();
    released
        .move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    assert_eq!(released.player(Two).battlefield.len(), 1);
    g.phase_out(source).unwrap();
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(Two).battlefield.len(), 1);
    g.phase_in(source).unwrap();
    g.move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    assert!(g.player(One).command_zone.is_empty());
    assert_eq!(g.player(Two).battlefield[0].id, bear.id);
    assert!(g.player(Two).battlefield[0].tapped);
}

#[test]
fn the_defending_ai_can_convoke_concealment_to_save_a_targeted_creature() {
    let mut g = game(
        player(
            &["Plains", "Plains", "Grizzly Bears", "Serra Angel"],
            &["Clever Concealment"],
        ),
        player(&["Mountain"], &["Lightning Bolt"]),
    );
    let bear = g.player(One).battlefield[2].id;
    cast(
        &mut g,
        Two,
        "Lightning Bolt",
        Target::Creature {
            controller: One,
            id: bear,
        },
    )
    .unwrap();
    g.resolve_with_responses().unwrap();
    assert!(g.player(One).hand.is_empty());
    assert!(!g.player(One).battlefield.iter().any(|b| b.id == bear));
    assert!(
        g.player(One)
            .battlefield_including_phased()
            .find(|b| b.id == bear)
            .unwrap()
            .tapped
    );
    assert_eq!(g.player(Two).graveyard[0].name, "Lightning Bolt");
}

#[test]
fn a_dying_butcher_sees_each_simultaneous_death_and_its_sacrifice_triggers_are_independent() {
    use forge_native::game::Destination;
    let mut g = game(
        player(
            &[
                "Butcher of Malakir",
                "Runeclaw Bear",
                "Plains",
                "Plains",
                "Plains",
                "Plains",
            ],
            &["Wrath of God"],
        ),
        player(
            &["Blightsteel Colossus", "Darksteel Colossus", "Island"],
            &["Stifle"],
        ),
    );
    cast(&mut g, One, "Wrath of God", Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 2);
    let target = g.abilities_on_stack().next().unwrap();
    cast(&mut g, Two, "Stifle", Target::Ability(target.id)).unwrap();
    g.resolve_stack().unwrap();
    let p = g.player(Two);
    assert_eq!(
        p.battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count(),
        1
    );
    assert_eq!(p.library.len(), 5);
    assert!(p.graveyard.iter().all(|c| !c.name.ends_with("Colossus")));
    let survivor = p
        .battlefield
        .iter()
        .find(|b| b.card.has_type("Creature"))
        .unwrap()
        .id;
    g.move_from_battlefield(Two, survivor, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(Two).library.len(), 6);
}

#[test]
fn confidants_upkeep_puts_the_card_in_hand_without_drawing_and_still_resolves_after_it_leaves() {
    use forge_native::game::Destination;
    let mut a = player(&["Dark Confidant"], &[]);
    a.graveyard.push(card("Stinkweed Imp"));
    a.library.push(card("Blightsteel Colossus"));
    let mut g = Game::new([a, Player::default()]);
    assert_eq!(g.stack_size(), 1);
    let source = g.player(One).battlefield[0].id;
    g.move_from_battlefield(One, source, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    let p = g.player(One);
    assert_eq!(p.life, 8);
    assert_eq!(p.hand[1].name, "Blightsteel Colossus");
    assert_eq!(p.hand[1].seen_in_hand_by, Some((Two, g.turn)));
    assert_eq!(p.graveyard[0].name, "Stinkweed Imp");
    assert_eq!(p.library.len(), 4);
}

#[test]
fn xyris_distinguishes_the_first_draw_of_an_opposing_draw_step_from_replaced_and_extra_draws() {
    let mut ai = player(&["Xyris, the Writhing Storm"], &[]);
    ai.library = vec![card("Forest"); 20];
    let mut foe = player(&[], &["Ancestral Recall"]);
    foe.library = vec![card("Island"); 20];
    let mut g = game(ai, foe);
    g.phase = Phase::End;
    g.advance().unwrap();
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::Draw);
    assert_eq!(g.stack_size(), 0);
    g.cast_without_paying(Two, 0, Target::Player(Two)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 3);
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        3
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::Combat;
    let before = [g.player(One).hand.len(), g.player(Two).hand.len()];
    g.combat(&[(0, None)]).unwrap();
    assert_eq!(g.player(One).hand.len(), before[0] + 3);
    assert_eq!(g.player(Two).hand.len(), before[1] + 3);
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        6
    );
    let dredger = g.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Graveyard,
        card("Stinkweed Imp"),
    );
    let id = g.card_by_id(dredger).unwrap().graveyard_id.unwrap();
    g.draw_with_dredge(Two, Some(id)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 7);
}

#[test]
fn divided_damage_keeps_surviving_assignments_when_the_first_target_leaves() {
    let mut g = game(
        player(&["Mountain"; 4], &["Violent Eruption"]),
        player(&["Grizzly Bears", "Island"], &["Unsummon"]),
    );
    let id = g.player(Two).battlefield[0].id;
    let bear = Target::Creature {
        controller: Two,
        id,
    };
    let opponent = Target::Player(Two);
    for shares in [
        vec![(bear, 1), (opponent, 2)],
        vec![(bear, 1), (bear, 3)],
        vec![(bear, 0), (opponent, 4)],
    ] {
        assert!(
            g.cast_dividing_damage(One, CastFrom::Hand(0), &shares)
                .is_err()
        );
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.cast_dividing_damage(One, CastFrom::Hand(0), &[(bear, 1), (opponent, 3)])
        .unwrap();
    cast(&mut g, Two, "Unsummon", bear).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(g.player(Two).hand[0].name, "Grizzly Bears");
    assert_eq!(g.player(One).graveyard[0].name, "Violent Eruption");
}

#[test]
fn a_divided_spell_can_choose_zero_targets_or_be_cast_for_madness_with_multiple_targets() {
    let mut g = game(
        player(&["Mountain"; 4], &["Violent Eruption"]),
        player(&[], &[]),
    );
    g.cast_dividing_damage(One, CastFrom::Hand(0), &[]).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 20);
    let mut g = game(
        player(
            &["Mountain", "Mountain", "Mountain", "Wild Mongrel"],
            &["Violent Eruption"],
        ),
        player(&["Grizzly Bears"], &[]),
    );
    let mongrel = g.player(One).battlefield.last().unwrap().id;
    let bear = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    use forge_native::mana::Color;
    g.activate_discard_pump(One, mongrel, 0, Color::Green)
        .unwrap();
    assert!(g.resolve_madness_dividing_damage(&[(bear, 1)]).is_err());
    assert_eq!(g.stack_size(), 2);
    g.resolve_madness_dividing_damage(&[(Target::Player(Two), 2), (bear, 2)])
        .unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        3
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(
        g.player(Two).graveyard.last().unwrap().name,
        "Grizzly Bears"
    );
    g.resolve_discard_pump_color(Color::Blue).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.colors,
        1 << Color::Blue as u8
    );
}

#[test]
fn psychatog_rejects_invalid_payments_and_spent_cards_stay_in_exile() {
    let mut p = player(&["Psychatog"], &[]);
    p.graveyard.extend(["Island", "Swamp", "Forest"].map(card));
    let mut g = game(p, player(&["Island"], &["Stifle"]));
    let source = g.player(One).battlefield[0].id;
    let ids: Vec<_> = g
        .player(One)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    for payment in [vec![ids[0]], vec![ids[0], ids[0]], vec![ids[1], u64::MAX]] {
        assert!(g.activate_graveyard_pump(One, source, &payment).is_err());
        assert_eq!(g.stack_size(), 0);
        assert_eq!(g.player(One).graveyard.len(), 3);
        assert!(g.player(One).exile.is_empty());
    }
    g.activate_graveyard_pump(One, source, &[ids[2], ids[0]])
        .unwrap();
    assert_eq!(
        g.player(One)
            .exile
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Forest", "Island"]
    );
    assert_eq!(g.player(One).graveyard[0].name, "Swamp");
    let ability = g.abilities_on_stack().last().unwrap().id;
    cast(&mut g, Two, "Stifle", Target::Ability(ability)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((1, 2)));
    assert_eq!(g.player(One).exile.len(), 2);
}

#[test]
fn necratog_can_exile_only_the_top_creature_and_the_bonus_expires() {
    let mut p = player(&["Necratog"], &[]);
    p.graveyard
        .extend(["Grizzly Bears", "Hill Giant", "Forest"].map(card));
    let mut g = game(p, player(&[], &[]));
    let source = g.player(One).battlefield[0].id;
    let ids: Vec<_> = g
        .player(One)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    for i in [0, 2] {
        assert!(g.activate_graveyard_pump(One, source, &[ids[i]]).is_err());
    }
    for i in [1, 0] {
        g.activate_graveyard_pump(One, source, &[ids[i]]).unwrap();
    }
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((5, 6)));
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((1, 2)));
    assert_eq!(g.player(One).exile.len(), 2);
}

#[test]
fn psychatog_combines_discard_and_graveyard_costs_to_win_combat() {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    use forge_native::game::Attack;
    use forge_native::mana::Color;
    let mut p = player(&["Psychatog"], &["Island", "Swamp"]);
    p.graveyard = vec![card("Island"), card("Island")];
    let mut opponent = player(&[], &[]);
    opponent.life = 5;
    let mut g = game(p, opponent);
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![],
    }])
    .unwrap();
    for _ in 0..4 {
        match choose_priority_play(&mut g, One, Default::default()).unwrap() {
            PriorityPlay::DiscardPump { source, discard } => g
                .activate_discard_pump(One, source, discard, Color::Blue)
                .unwrap(),
            PriorityPlay::GraveyardPump { source, cards } => {
                g.activate_graveyard_pump(One, source, &cards).unwrap()
            }
            play => panic!("unexpected Psychatog combat play {play:?}"),
        }
        g.resolve_stack().unwrap();
    }
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
    assert!(g.player(One).hand.is_empty());
    assert!(g.player(One).graveyard.is_empty());
    assert_eq!(g.player(One).exile.len(), 4);
}

#[test]
fn psychatog_answers_lethal_damage_only_when_it_can_survive() {
    for (fuel, survives) in [(2, false), (4, true)] {
        let mut p = player(&["Psychatog"], &[]);
        p.graveyard = vec![card("Island"); fuel];
        let mut g = game(p, player(&["Mountain"], &["Lightning Bolt"]));
        let source = g.player(One).battlefield[0].id;
        cast(
            &mut g,
            Two,
            "Lightning Bolt",
            Target::Creature {
                controller: One,
                id: source,
            },
        )
        .unwrap();
        g.resolve_with_responses().unwrap();
        let p = g.player(One);
        assert_eq!(!p.battlefield.is_empty(), survives);
        if survives {
            assert_eq!(p.battlefield[0].power_toughness(), Some((3, 4)));
            assert_eq!(p.battlefield[0].marked_damage(), 3);
            assert_eq!(p.exile.len(), 4);
        } else {
            assert!(p.exile.is_empty());
            assert_eq!(p.graveyard.len(), 3);
        }
    }
}

#[test]
fn chain_lightning_offers_each_target_its_own_payment_and_copy() {
    let mut g = game(
        player(&["Mountain"; 3], &["Chain Lightning"]),
        player(&["Mountain"; 2], &[]),
    );
    cast(&mut g, One, "Chain Lightning", Target::Player(Two)).unwrap();
    assert!(
        g.resolve_paid_copy(false, Some(Target::Player(One)))
            .is_err()
    );
    g.resolve_paid_copy(true, Some(Target::Player(One)))
        .unwrap();
    assert_eq!((g.player(Two).life, g.stack_size()), (17, 1));
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        2
    );
    g.resolve_paid_copy(true, Some(Target::Player(Two)))
        .unwrap();
    assert_eq!((g.player(One).life, g.stack_size()), (17, 1));
    assert!(
        g.resolve_paid_copy(true, Some(Target::Player(One)))
            .is_err()
    );
    g.resolve_paid_copy(false, None).unwrap();
    assert_eq!((g.player(Two).life, g.stack_size()), (14, 0));
    assert_eq!(g.player(One).graveyard.len(), 1);
    assert!(g.player(Two).graveyard.is_empty());
}

#[test]
fn chain_lightning_lets_the_target_controller_pay_and_decline_the_copy() {
    let mut g = game(
        player(&["Mountain"], &["Chain Lightning"]),
        player(&["Mountain", "Mountain", "Hill Giant"], &[]),
    );
    let id = g.player(Two).battlefield[2].id;
    cast(
        &mut g,
        One,
        "Chain Lightning",
        Target::Creature {
            controller: Two,
            id,
        },
    )
    .unwrap();
    g.resolve_paid_copy(true, None).unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(Two).graveyard[0].name, "Hill Giant");
    assert!(g.player(Two).battlefield.iter().all(|b| b.tapped));
}

#[test]
fn chain_lightning_does_not_offer_a_copy_if_its_only_target_is_gone() {
    let mut g = game(
        player(&["Mountain"], &["Chain Lightning"]),
        player(
            &["Island", "Mountain", "Mountain", "Hill Giant"],
            &["Unsummon"],
        ),
    );
    let victim = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[3].id,
    };
    cast(&mut g, One, "Chain Lightning", victim).unwrap();
    cast(&mut g, Two, "Unsummon", victim).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Hill Giant");
    assert_eq!(g.player(One).graveyard[0].name, "Chain Lightning");
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Mountain")
            .all(|b| !b.tapped)
    );
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 20));
}

#[test]
fn wild_mongrel_still_grows_if_an_opponent_takes_it_in_response() {
    use forge_native::mana::Color;
    let mut g = game(
        player(&["Wild Mongrel"], &["Forest"]),
        player(&["Mountain"; 5], &["Turn Against"]),
    );
    let id = g.player(One).battlefield[0].id;
    g.activate_discard_pump(One, id, 0, Color::Green).unwrap();
    cast(
        &mut g,
        Two,
        "Turn Against",
        Target::Creature {
            controller: One,
            id,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    g.resolve_discard_pump_color(Color::Blue).unwrap();
    let mongrel = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Wild Mongrel")
        .unwrap();
    assert_eq!(mongrel.power_toughness(), Some((3, 3)));
    assert_eq!(mongrel.card.colors, 1 << Color::Blue as u8);
    assert_eq!(g.player(One).graveyard[0].name, "Forest");
}

#[test]
fn triggered_madness_can_be_countered_or_declined() {
    let mut g = game(
        player(&["Wild Mongrel"], &["Basking Rootwalla"]),
        player(&["Island"], &["Stifle"]),
    );
    let source = g.player(One).battlefield[0].id;
    g.activate_discard_pump(One, source, 0, forge_native::mana::Color::Green)
        .unwrap();
    let mut decline = g.clone();
    decline.resolve_madness(None).unwrap();
    decline.resolve_stack().unwrap();
    assert!(decline.player(One).exile.is_empty());
    assert_eq!(decline.player(One).graveyard[0].name, "Basking Rootwalla");
    let trigger = g.abilities_on_stack().last().unwrap().id;
    cast(&mut g, Two, "Stifle", Target::Ability(trigger)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Basking Rootwalla");
    assert!(g.player(One).graveyard.is_empty());
}

#[test]
fn circular_logic_uses_current_graveyard_size_and_the_target_controllers_mana() {
    let p = player(&["Forest"; 3], &["Grizzly Bears"]);
    let mut q = player(&["Island"; 3], &["Circular Logic"]);
    q.graveyard.push(card("Forest"));
    let mut g = game(p, q);
    cast(&mut g, One, "Grizzly Bears", Target::None).unwrap();
    let target = Target::Spell(g.top_spell_id().unwrap());
    cast(&mut g, Two, "Circular Logic", target).unwrap();
    let mut decline = g.clone();
    decline.resolve_top_paying_counter_fee(false).unwrap();
    assert_eq!(decline.player(One).graveyard[0].name, "Grizzly Bears");
    let mut short = g.clone();
    short.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Graveyard,
        card("Island"),
    );
    assert!(short.resolve_top_paying_counter_fee(true).is_err());
    assert_eq!(short.stack_size(), 2);
    short.resolve_top().unwrap();
    assert_eq!(short.player(One).graveyard[0].name, "Grizzly Bears");
    g.resolve_top_paying_counter_fee(true).unwrap();
    g.resolve_stack().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears")
    );
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        3
    );
}

#[test]
fn bombardment_chooses_lethal_damage_and_the_sacrifice_cannot_be_countered() {
    use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
    let p = player(&["Goblin Bombardment", "Flying Men"], &[]);
    let mut q = player(&["Island"], &["Stifle"]);
    q.life = 1;
    let mut g = game(p, q);
    let b = &g.player(One).battlefield;
    let (source, creature) = (b[0].id, b[1].id);
    for policy in [
        AiPolicy::default(),
        AiPolicy {
            spell_search: Some(Default::default()),
            attack_search: Some(Default::default()),
            ..Default::default()
        },
    ] {
        assert_eq!(
            choose_priority_play(&mut g, One, policy),
            Some(PriorityPlay::SacrificeForDamage {
                source,
                creature,
                target: Two.into()
            })
        );
    }
    assert!(
        g.sacrifice_for_damage(One, source, source, Two.into())
            .is_err()
    );
    assert!(
        g.sacrifice_for_damage(One, source, creature, Target::None)
            .is_err()
    );
    assert!(g.player(One).graveyard.is_empty());
    g.sacrifice_for_damage(One, source, creature, Two.into())
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Flying Men");
    let t = g.stack_targets().next_back().unwrap().1;
    g.cast_with_priority(Two, CastFrom::Hand(0), t, 0).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 1);
    assert_eq!(g.player(One).battlefield.len(), 1);
}

#[test]
fn clique_exchanges_the_chosen_physical_card_and_preserves_its_public_position() {
    let mut g = game(
        player(&["Island"; 3], &["Vendilion Clique"]),
        player(&[], &["Plains", "Hill Giant", "Grizzly Bears"]),
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let land = g.player(Two).hand[0].game_id;
    let giant = g.player(Two).hand[1].game_id;
    let bear = g.player(Two).hand[2].game_id;
    assert!(g.resolve_entry_hand_choice(land).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut declined = g.clone();
    declined.resolve_entry_hand_choice(None).unwrap();
    assert_eq!(declined.player(Two).hand.len(), 3);
    assert_eq!(declined.player(Two).public_library_bottom().len(), 0);
    for seed in 1..8 {
        assert_eq!(
            declined.sample_hidden_for(One, seed).player(Two).hand[1].game_id,
            giant
        );
    }
    g.resolve_entry_hand_choice(giant).unwrap();
    let q = g.player(Two);
    assert_eq!(q.public_library_bottom()[0].game_id, giant);
    assert_eq!(q.hand.last().unwrap().name, "Forest");
    for seed in 1..10 {
        let view = g.sample_hidden_for(One, seed);
        assert_eq!(view.player(Two).library[0].game_id, giant);
        assert!(view.player(Two).hand.iter().any(|c| c.game_id == bear));
    }
    g.shuffle_library(Two);
    assert!(g.player(Two).public_library_bottom().is_empty());
}

#[test]
fn gravedigger_checks_its_chosen_target_and_allows_its_controller_to_decline() {
    let mut p = player(&["Swamp"; 4], &["Gravedigger"]);
    p.graveyard = ["Shock", "Hill Giant", "Grizzly Bears"].map(card).into();
    let mut g = game(p, Player::default());
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let target = |i: usize| Target::Graveyard {
        owner: One,
        first: g.player(One).graveyard[i].graveyard_id.unwrap(),
        second: None,
    };
    let (shock, bear) = (target(0), target(2));
    assert!(g.choose_entry_card_target(shock).is_err());
    g.choose_entry_card_target(bear).unwrap();
    let mut declined = g.clone();
    declined.resolve_entry_return(false).unwrap();
    assert!(declined.player(One).hand.is_empty());
    g.resolve_entry_return(true).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Grizzly Bears");
    assert_eq!(g.player(One).hand[0].seen_in_hand_by, Some((Two, g.turn)));
}

#[test]
fn terror_checks_color_and_artifact_type_while_disfigure_can_kill_an_indestructible_creature() {
    let mut g = game(
        player(&["Swamp"; 3], &["Terror", "Disfigure"]),
        player(&[], &[]),
    );
    for n in ["Darksteel Myr", "Vampire Nighthawk", "Grizzly Bears"] {
        g.add_card_to_zone(
            Two,
            forge_native::game::card_identity::PlayerZone::Battlefield,
            card(n),
        );
    }
    let target = |i: usize| Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[i].id,
    };
    let (myr, vampire, bear) = (target(0), target(1), target(2));
    for t in [myr, vampire] {
        assert!(cast(&mut g, One, "Terror", t).is_err());
    }
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    cast(&mut g, One, "Disfigure", myr).unwrap();
    g.resolve_stack().unwrap();
    cast(&mut g, One, "Terror", bear).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield.len(), 1);
    assert_eq!(g.player(Two).battlefield[0].card.name, "Vampire Nighthawk");
}

#[test]
fn the_defending_ai_aims_disfigure_at_an_opposing_attacker() {
    use forge_native::game::Engagement;
    let mut g = game(
        player(&["Grizzly Bears"], &[]),
        player(&["Swamp", "Grizzly Bears"], &["Disfigure"]),
    );
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| false).unwrap();
    let attacker = g.player(One).battlefield[0].id;
    let fight = Engagement {
        attacker,
        blockers: vec![],
    };
    let target = g
        .single_combat_pump_target(Two, &g.player(Two).hand[0], &[fight])
        .unwrap();
    assert_eq!(
        target,
        Target::Creature {
            controller: One,
            id: attacker
        }
    );
    cast(&mut g, Two, "Disfigure", target).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(Two).battlefield.len(), 2);
}

#[test]
fn naming_a_source_preserves_its_stack_object_and_reentry_allows_a_new_name() {
    let mut g = game(
        player(
            &[
                "Goblin Bombardment",
                "Flying Men",
                "Flying Men",
                "Flooded Strand",
            ],
            &[],
        ),
        player(
            &["Plains", "Island", "Leyline of Anticipation"],
            &["Pithing Needle"],
        ),
    );
    let ids = g
        .player(One)
        .battlefield
        .iter()
        .map(|b| b.id)
        .collect::<Vec<_>>();
    g.sacrifice_for_damage(One, ids[0], ids[1], Two.into())
        .unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_top_naming(Some(&card("Goblin Bombardment")))
        .unwrap();
    assert!(
        g.sacrifice_for_damage(One, ids[0], ids[2], Two.into())
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 19);
    let needle_id = g
        .player(Two)
        .battlefield
        .last()
        .unwrap()
        .card
        .game_id
        .unwrap();
    g.move_scenario_permanent_to_hand(Two, needle_id).unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_top_naming(Some(&card("Flooded Strand"))).unwrap();
    assert_eq!(
        g.player(Two).battlefield.last().unwrap().card.game_id,
        Some(needle_id)
    );
    assert!(g.activate_basic_land_search(One, ids[3]).is_err());
    assert_eq!(g.player(One).life, 20);
    assert!(g.player(One).battlefield.iter().any(|b| b.id == ids[3]));
    g.sacrifice_for_damage(One, ids[0], ids[2], Two.into())
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
}

#[test]
fn spyglass_looks_at_the_opponents_hand_on_entry_even_with_an_explicit_land_name() {
    use forge_native::game::{GameLogEntry, GameLogVerbosity};
    let mut g = game(
        player(&["Plains", "Plains"], &["Sorcerous Spyglass"]),
        player(&["Flooded Strand"], &["Flying Men"]),
    );
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(g.player(Two).hand[0].seen_in_hand_by, None);
    g.resolve_top_naming(Some(&card("Flooded Strand"))).unwrap();
    let fetch = g.player(Two).battlefield[0].id;
    assert!(g.activate_basic_land_search(Two, fetch).is_err());
    assert_eq!(g.player(Two).hand[0].seen_in_hand_by, Some((One, g.turn)));
    assert!(
        g.player(Two)
            .library
            .iter()
            .all(|c| c.seen_in_hand_by.is_none())
    );
    assert!(
        !g.game_log(GameLogVerbosity::High)
            .any(|e| matches!(e, GameLogEntry::Revealed { .. }))
    );
}
