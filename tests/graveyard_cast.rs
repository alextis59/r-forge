use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Destination, Game, GraveyardCost, Phase, Player,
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
fn player(board: &[&str], hand: &[&str], yard: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.graveyard = yard.iter().map(|n| card(n)).collect();
    p.library = vec![card("Forest"); 5];
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn grave_target(g: &Game, owner: forge_native::game::Seat, index: usize) -> Target {
    Target::Graveyard {
        owner,
        first: g.player(owner).graveyard[index].graveyard_id.unwrap(),
        second: None,
    }
}

fn grave_visit(g: &Game, seat: forge_native::game::Seat, name: &str) -> u64 {
    g.player(seat)
        .graveyard
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .graveyard_id
        .unwrap()
}

fn granted_escape(g: &Game, name: &str) -> CastFrom {
    g.graveyard_casts_for(One, One, grave_visit(g, One, name))
        .find(|cast| matches!(cast, CastFrom::GrantedEscape { .. }))
        .unwrap()
}

#[test]
fn breach_offers_printed_and_granted_costs_and_expires_after_the_end_step_trigger() {
    let mut g = game(
        player(
            &["Underworld Breach", "Mountain"],
            &[],
            &[
                "Polukranos, Unchained",
                "Shock",
                "Ancestral Vision",
                "Forest",
                "Island",
                "Swamp",
                "Plains",
            ],
        ),
        player(&[], &[], &["Shock"]),
    );
    let hydra = grave_visit(&g, One, "Polukranos, Unchained");
    let own_shock = grave_visit(&g, One, "Shock");
    let foreign_shock = grave_visit(&g, Two, "Shock");
    assert_eq!(
        g.graveyard_casts_for(One, One, hydra).collect::<Vec<_>>(),
        [
            CastFrom::Escape {
                owner: One,
                id: hydra
            },
            CastFrom::GrantedEscape {
                owner: One,
                id: hydra,
                exiles: 3
            },
        ]
    );
    for (caster, owner, id) in [
        (One, One, grave_visit(&g, One, "Ancestral Vision")),
        (One, One, grave_visit(&g, One, "Forest")),
        (One, Two, foreign_shock),
        (Two, Two, foreign_shock),
    ] {
        assert_eq!(g.graveyard_casts_for(caster, owner, id).count(), 0);
    }
    let shock = granted_escape(&g, "Shock");
    let forest = grave_visit(&g, One, "Forest");
    let island = grave_visit(&g, One, "Island");
    let swamp = grave_visit(&g, One, "Swamp");
    for payment in [
        [own_shock, forest, island],
        [forest, forest, island],
        [forest, island, u64::MAX],
    ] {
        assert!(
            g.cast_escape_from(One, shock, Target::Player(Two), 0, &payment)
                .is_err()
        );
        assert!(!g.player(One).battlefield[1].tapped);
        assert!(g.player(One).exile.is_empty());
    }
    g.active = Two;
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::End);
    assert_eq!(g.stack_size(), 1);
    println!(
        "TRACE escape|breach-end-queued|{}|{}",
        g.stack_size(),
        g.graveyard_casts_for(One, One, own_shock).count()
    );
    g.cast_escape_from(One, shock, Target::Player(Two), 0, &[forest, island, swamp])
        .unwrap();
    assert!(g.stack_cards().any(|c| c.name == "Shock" && c.escaped));
    g.resolve_top().unwrap();
    let returned = grave_visit(&g, One, "Shock");
    assert_ne!(returned, own_shock);
    assert_eq!(g.player(One).exile.len(), 3);
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.graveyard_casts_for(One, One, returned).count(), 1);
    println!(
        "TRACE escape|breach-end-response|{}|{}|{}",
        g.stack_size(),
        g.player(One).exile.len(),
        g.player(Two).life
    );
    g.resolve_top().unwrap();
    assert_eq!(g.graveyard_casts_for(One, One, returned).count(), 0);
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Underworld Breach")
    );
    println!(
        "TRACE escape|breach-end-resolved|{}|{}",
        g.stack_size(),
        g.graveyard_casts_for(One, One, returned).count()
    );
}

#[test]
fn breach_reuses_diamond_and_brain_freeze_to_mill_an_opponent() {
    use forge_native::{game::Outcome, mana::Color};
    let mut p = player(
        &["Mountain", "Mountain", "Lion's Eye Diamond"],
        &[
            "Underworld Breach",
            "Brain Freeze",
            "Forest",
            "Forest",
            "Forest",
        ],
        &["Forest", "Forest", "Forest"],
    );
    p.library = vec![card("Forest"); 16];
    let mut q = player(&[], &[], &[]);
    q.library = vec![card("Island"); 12];
    let mut g = game(p, q);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    for (round, target) in [(1, One), (2, Two)] {
        let diamond = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Lion's Eye Diamond")
            .unwrap()
            .id;
        g.activate_hand_discard_mana(One, diamond, Color::Blue)
            .unwrap();
        let led = granted_escape(&g, "Lion's Eye Diamond");
        g.cast_from(led, Target::None).unwrap();
        g.resolve_top().unwrap();
        let freeze = granted_escape(&g, "Brain Freeze");
        g.cast_from(freeze, Target::Player(target)).unwrap();
        g.resolve_storm_targets(&vec![Target::Player(target); 2 * round])
            .unwrap();
        assert_eq!(g.stack_size(), 2 * round + 1);
        g.resolve_stack().unwrap();
        assert_eq!(g.storm_count(), 2 * round + 1);
        assert_eq!(g.player(One).exile.len(), 6 * round);
        assert_eq!(g.player(One).library.len(), 7);
        assert_eq!(g.player(Two).library.len(), if round == 1 { 12 } else { 0 });
        println!(
            "TRACE escape|breach-loop-{round}|{}|{}|{}|{}",
            g.storm_count(),
            g.player(One).exile.len(),
            g.player(One).library.len(),
            g.player(Two).library.len()
        );
    }
    g.draw_cards(Two, 1);
    g.check_state_effects();
    assert_eq!(g.outcome, Outcome::Win(One));
    println!("TRACE escape|breach-loop-draw|true");
}

#[test]
fn breach_uses_paid_x_and_printed_mana_instead_of_the_cards_printed_escape_cost() {
    let mut g = game(
        player(
            &[
                "Underworld Breach",
                "Mountain",
                "Swamp",
                "Forest",
                "Island",
                "Island",
                "Island",
                "Island",
            ],
            &[],
            &[
                "Banefire",
                "Polukranos, Unchained",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
            ],
        ),
        player(&[], &[], &[]),
    );
    let fuel: Vec<_> = g
        .player(One)
        .graveyard
        .iter()
        .filter(|c| c.is_land())
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    let banefire = granted_escape(&g, "Banefire");
    g.cast_escape_from(One, banefire, Target::Player(Two), 2, &fuel[..3])
        .unwrap();
    assert_eq!(g.stack_cards().next().unwrap().x_paid, 2);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 18);
    let hydra = granted_escape(&g, "Polukranos, Unchained");
    g.cast_escape_from(One, hydra, Target::None, 0, &fuel[3..])
        .unwrap();
    g.resolve_top().unwrap();
    let counters = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Polukranos, Unchained")
        .unwrap()
        .plus_one_counters;
    assert_eq!(counters, 12);
    assert_eq!(g.player(One).exile.len(), 6);
    println!(
        "TRACE escape|breach-x-and-printed|{}|{counters}|{}",
        g.player(Two).life,
        g.player(One).exile.len()
    );
}

#[test]
fn master_of_keys_mills_twice_the_paid_x_and_grants_escape_only_to_enchantments() {
    let mut p = player(
        &["Plains", "Island", "Swamp", "Swamp", "Swamp"],
        &["The Master of Keys"],
        &["Glorious Anthem", "Shock"],
    );
    p.library = vec![card("Forest"); 10];
    let mut g = game(p, player(&[], &[], &[]));
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 2)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[5].plus_one_counters, 0);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[5].plus_one_counters, 2);
    assert_eq!(g.player(One).library.len(), 6);
    assert_eq!(
        g.graveyard_casts_for(One, One, grave_visit(&g, One, "Shock"))
            .count(),
        0
    );
    assert!(matches!(
        granted_escape(&g, "Glorious Anthem"),
        CastFrom::GrantedEscape { exiles: 3, .. }
    ));
    println!(
        "TRACE escape|master-of-keys|{}|{}|{}|{}",
        g.player(One).battlefield[5].plus_one_counters,
        g.player(One).library.len(),
        g.graveyard_casts_for(One, One, grave_visit(&g, One, "Glorious Anthem"))
            .count(),
        g.graveyard_casts_for(One, One, grave_visit(&g, One, "Shock"))
            .count()
    );
}

#[test]
fn cage_and_runestone_block_graveyard_and_library_spells_before_payment() {
    for (name, label) in [
        ("Grafdigger's Cage", "cage"),
        ("Weathered Runestone", "runestone"),
    ] {
        let mut p = player(
            &["Underworld Breach", "Mystic Forge", "Mountain", "Island"],
            &[],
            &["Shock", "Forest", "Island", "Swamp"],
        );
        p.library.push(card("Sol Ring"));
        let mut g = game(p, player(&[name], &[], &[]));
        let escape = granted_escape(&g, "Shock");
        assert!(g.cast_from(escape, Target::Player(Two)).is_err());
        assert!(g.cast_from(CastFrom::LibraryTop, Target::None).is_err());
        assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
        assert!(g.player(One).exile.is_empty());
        assert_eq!(g.player(One).library.last().unwrap().name, "Sol Ring");
        let source = g.player(Two).battlefield[0].id;
        g.move_from_battlefield(Two, source, Destination::Graveyard)
            .unwrap();
        g.cast_from(escape, Target::Player(Two)).unwrap();
        g.resolve_top().unwrap();
        g.cast_from(CastFrom::LibraryTop, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.player(Two).life, 18);
        assert_eq!(g.player(One).exile.len(), 3);
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Sol Ring")
        );
        println!(
            "TRACE escape|restriction-{label}-cast|false|false|{}|{}",
            g.player(Two).life,
            g.player(One).exile.len()
        );
    }
}

#[test]
fn prohibited_reanimation_keeps_the_card_and_resolves_independent_life_loss() {
    for (name, label, aura_enters) in [
        ("Grafdigger's Cage", "cage", true),
        ("Weathered Runestone", "runestone", false),
    ] {
        let mut g = game(
            player(
                &["Swamp", "Plains", "Plains", "Plains", "Plains"],
                &["Reanimate", "Replenish"],
                &["Grizzly Bears", "Glorious Anthem"],
            ),
            player(&[name], &[], &[]),
        );
        let bear = grave_visit(&g, One, "Grizzly Bears");
        g.cast_main(0, grave_target(&g, One, 0)).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(grave_visit(&g, One, "Grizzly Bears"), bear);
        assert_eq!(g.player(One).life, 18);
        g.cast_main(0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Glorious Anthem"),
            aura_enters
        );
        println!(
            "TRACE escape|restriction-{label}-reanimate|{}|{}|{aura_enters}",
            g.player(One).life,
            g.player(One)
                .graveyard
                .iter()
                .any(|c| c.name == "Grizzly Bears")
        );
    }
}

#[test]
fn cage_and_runestone_block_manifest_and_check_type_for_land_return() {
    for (name, label, arbor_enters) in [
        ("Grafdigger's Cage", "cage", false),
        ("Weathered Runestone", "runestone", true),
    ] {
        let mut p = player(
            &["Forest", "Forest", "Island", "Island", "Island"],
            &["Ethereal Ambush", "Splendid Reclamation"],
            &["Dryad Arbor", "Forest"],
        );
        p.library = ["Island", "Sol Ring", "Grizzly Bears"].map(card).into();
        let mut g = game(p, player(&[name], &[], &[]));
        let bear = g.player(One).library.last().unwrap().game_id;
        g.cast_main(0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).library.last().unwrap().game_id, bear);
        assert!(g.player(One).battlefield.iter().all(|b| !b.card.face_down));
        let remaining: Vec<_> = g.player(One).library.iter().rev().map(|c| c.name).collect();
        assert_eq!(remaining, ["Grizzly Bears", "Sol Ring", "Island"]);
        println!(
            "TRACE escape|restriction-{label}-manifest|false|{}",
            remaining.join(",")
        );
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Dryad Arbor"),
            arbor_enters
        );
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.name == "Forest")
                .count(),
            3
        );
        println!("TRACE escape|restriction-{label}-lands|{arbor_enters}|3");
    }
}

#[test]
fn welder_sacrifices_its_target_when_cage_stops_the_simultaneous_return() {
    use forge_native::game::{
        artifact_recursion::{Action, Method},
        depths::PermanentRef,
    };

    for (index, label) in ["bauble", "cage"].into_iter().enumerate() {
        let p = player(&["Goblin Welder"], &[], &[]);
        let q = player(
            &["Mishra's Bauble", "Grafdigger's Cage"],
            &[],
            &["Ornithopter"],
        );
        let action_source = PermanentRef {
            controller: One,
            id: p.battlefield[0].id,
        };
        let artifact = PermanentRef {
            controller: Two,
            id: q.battlefield[index].id,
        };
        let mut g = game(p, q);
        let graveyard_id = grave_visit(&g, Two, "Ornithopter");
        g.activate_artifact_recursion(Action {
            source: action_source,
            artifact,
            graveyard_id,
            method: Method::Welder,
        })
        .unwrap();
        g.resolve_top().unwrap();
        assert!(
            g.player(Two)
                .battlefield
                .iter()
                .all(|b| b.id != artifact.id)
        );
        assert_eq!(grave_visit(&g, Two, "Ornithopter"), graveyard_id);
        let marker = if label == "cage" {
            "DIVERGENCE"
        } else {
            "TRACE"
        };
        println!("{marker} escape|welder-{label}|true|true");
    }
}

#[test]
fn helm_counts_graveyard_arrivals_and_sacrifices_even_when_cage_blocks_the_creature() {
    for (label, restriction, x, expected) in [
        ("limit", None, 1, (true, false, 2, 1, 0)),
        ("creature", None, 3, (false, true, 1, 1, 0)),
        (
            "cage",
            Some("Grafdigger's Cage"),
            3,
            (false, false, 1, 2, 0),
        ),
        (
            "leyline",
            Some("Leyline of the Void"),
            1,
            (true, false, 0, 0, 3),
        ),
        ("shuffle", None, 1, (true, false, 1, 0, 0)),
    ] {
        let mut p = player(
            &["Helm of Obedience", "Island", "Island", "Island"],
            &[],
            &[],
        );
        if label == "leyline" {
            p.put_in_play(card(restriction.unwrap()));
        }
        let mut q = player(&[], &[], &[]);
        if label == "cage" {
            q.put_in_play(card(restriction.unwrap()));
        }
        q.library = if label == "shuffle" {
            vec![card("Blightsteel Colossus")]
        } else {
            ["Island", "Grizzly Bears", "Forest"].map(card).into()
        };
        let helm = p.battlefield[0].id;
        let mut g = game(p, q);
        assert!(g.activate_player_ability_with_x(One, helm, Two, 0).is_err());
        assert!(g.activate_player_ability_with_x(One, helm, Two, 4).is_err());
        assert!(g.activate_player_ability_with_x(One, helm, One, 1).is_err());
        assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
        g.activate_player_ability_with_x(One, helm, Two, x).unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            usize::from(x) + 1
        );
        g.resolve_top().unwrap();
        let retained = g.player(One).battlefield.iter().any(|b| b.id == helm);
        let stolen = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Grizzly Bears");
        if let Some(body) = stolen {
            assert_eq!(body.card.owner, Some(Two));
        }
        let foe = g.player(Two);
        let (library, graveyard, exiled) =
            (foe.library.len(), foe.graveyard.len(), foe.exile.len());
        assert_eq!(
            (retained, stolen.is_some(), library, graveyard, exiled),
            expected
        );
        println!(
            "TRACE escape|helm-{label}|{retained}|{}|{library}|{graveyard}|{exiled}",
            stolen.is_some()
        );
        if label == "leyline" {
            assert_eq!(g.outcome, forge_native::game::Outcome::InProgress);
            g.draw_cards(Two, 1);
            g.check_state_effects();
            assert_eq!(g.outcome, forge_native::game::Outcome::Win(One));
            println!("TRACE escape|helm-draw|true");
        }
    }
}

#[test]
fn helm_ability_uses_its_original_source_visit_and_ai_chooses_x_at_the_opponents_end_step() {
    use forge_native::game::{
        artifact_recursion::{Action, Method},
        depths::PermanentRef,
    };

    let p = player(
        &[
            "Helm of Obedience",
            "Island",
            "Island",
            "Goblin Welder",
            "Mishra's Bauble",
        ],
        &[],
        &[],
    );
    let mut q = player(&[], &[], &[]);
    q.library.push(card("Grizzly Bears"));
    let helm = p.battlefield[0].id;
    let mut g = Game::with_starting_player([p, q], Two);
    g.phase = Phase::Main2;
    assert!(choose_priority_play(&mut g, One, AiPolicy::default()).is_none());
    g.phase = Phase::End;
    assert!(matches!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::TargetPlayerWithX { source, target: Two, x: 2 }) if source == helm
    ));
    g.activate_player_ability_with_x(One, helm, Two, 1).unwrap();
    g.destroy_permanent(
        PermanentRef {
            controller: One,
            id: helm,
        },
        false,
    )
    .unwrap();
    let board = &g.player(One).battlefield;
    let source = PermanentRef {
        controller: One,
        id: board[2].id,
    };
    let artifact = PermanentRef {
        controller: One,
        id: board[3].id,
    };
    g.activate_artifact_recursion(Action {
        source,
        artifact,
        graveyard_id: grave_visit(&g, One, "Helm of Obedience"),
        method: Method::Welder,
    })
    .unwrap();
    g.resolve_top().unwrap();
    g.resolve_top().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Helm of Obedience")
    );
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears")
    );
}

#[test]
fn runestone_keeps_chosen_library_permanents_in_order_and_allows_unchosen_cards_to_move() {
    let mut p = player(&[], &["Genesis Ultimatum"], &[]);
    p.library = [
        "Lightning Bolt",
        "Shock",
        "Forest",
        "Sol Ring",
        "Grizzly Bears",
    ]
    .map(card)
    .into();
    let mut g = game(p, player(&["Weathered Runestone"], &[], &[]));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_library_permanents(&[0, 1, 2]).unwrap();
    assert_eq!(g.player(One).battlefield[0].card.name, "Forest");
    assert_eq!(
        g.player(One)
            .library
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Sol Ring", "Grizzly Bears"]
    );
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Shock", "Lightning Bolt"]
    );
    assert!(
        g.player(One)
            .exile
            .iter()
            .any(|c| c.name == "Genesis Ultimatum")
    );
}

#[test]
fn ox_discards_on_resolution_and_can_replace_each_draw_with_a_discarded_dredger() {
    let mut p = player(
        &["Mountain"; 5],
        &[
            "Ox of Agonas",
            "Dakmor Salvage",
            "Dakmor Salvage",
            "Dakmor Salvage",
        ],
        &[],
    );
    p.library = vec![card("Forest"); 20];
    let mut g = game(p, player(&["Island"], &["Stifle"], &[]));
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().plus_one_counters,
        0
    );
    assert_eq!(g.player(One).hand.len(), 3);
    assert!(g.player(One).graveyard.is_empty());
    let mut countered = g.clone();
    let trigger = countered.abilities_on_stack().last().unwrap().id;
    countered
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
        .unwrap();
    countered.resolve_top().unwrap();
    assert_eq!(countered.stack_size(), 0);
    assert_eq!(countered.player(One).library.len(), 20);
    assert!(countered.player(One).graveyard.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).library.len(), 14);
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Forest"; 6]
    );
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Dakmor Salvage"; 3]
    );
}

#[test]
fn ox_escapes_for_two_red_and_eight_other_cards_before_its_draw_trigger() {
    let mut yard = vec!["Ox of Agonas"];
    yard.extend(["Forest"; 8]);
    let mut g = game(
        player(&["Mountain"; 2], &["Island"], &yard),
        Player::default(),
    );
    let ids: Vec<_> = g
        .player(One)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    assert!(
        g.cast_escape(One, One, ids[0], Target::None, &ids[..8])
            .is_err()
    );
    assert!(
        g.cast_escape(One, One, ids[0], Target::None, &ids[2..])
            .is_err()
    );
    g.cast_escape(One, One, ids[0], Target::None, &ids[1..])
        .unwrap();
    assert_eq!(g.player(One).exile.len(), 8);
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().plus_one_counters,
        1
    );
    assert_eq!(g.player(One).hand[0].name, "Island");
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Island");
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Forest"; 3]
    );
}

#[test]
fn escape_pays_with_distinct_other_cards_and_counts_only_the_escaped_entry() {
    let yard = [
        "Polukranos, Unchained",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
    ];
    let mut g = game(
        player(
            &["Swamp", "Forest", "Forest", "Forest", "Forest", "Forest"],
            &[],
            &yard,
        ),
        player(&[], &[], &[]),
    );
    let ids: Vec<_> = g
        .player(One)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    for bad in [
        vec![ids[1]; 6],
        ids[..6].to_vec(),
        ids[2..7].to_vec(),
        vec![u64::MAX; 6],
    ] {
        assert!(g.cast_escape(One, One, ids[0], Target::None, &bad).is_err());
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
        assert!(g.player(One).exile.is_empty());
        assert_eq!(g.player(One).graveyard.len(), yard.len());
    }
    let mut automatic = g.clone();
    assert!(
        forge_native::duel::choose_priority_play(&mut automatic, One, AiPolicy::default())
            .is_none()
    );
    automatic.phase = Phase::Main2;
    forge_native::duel::main_phase_with_limit(&mut automatic, AiPolicy::default(), 1).unwrap();
    assert!(
        automatic
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == yard[0] && b.plus_one_counters == 12)
    );
    g.cast_escape(One, One, ids[0], Target::None, &ids[2..])
        .unwrap();
    assert_eq!(g.player(One).exile.len(), 6);
    assert_eq!(g.player(One).graveyard[0].graveyard_id, Some(ids[1]));
    assert!(g.stack_cards().any(|c| c.escaped));
    g.resolve_top().unwrap();
    let body = g.player(One).battlefield.last().unwrap();
    assert_eq!((body.card.name, body.plus_one_counters), (yard[0], 12));
    let hydra = forge_native::game::depths::PermanentRef {
        controller: One,
        id: body.id,
    };
    g.destroy_permanent(hydra, false).unwrap();
    let dead = g.player(One).graveyard.last().unwrap();
    assert_eq!(dead.name, yard[0]);
    assert!(!dead.escaped);
    assert_ne!(dead.graveyard_id, Some(ids[0]));
}

#[test]
fn a_countered_escape_returns_to_the_graveyard_and_keeps_its_payment_exiled() {
    let mut g = game(
        player(
            &["Island"; 3],
            &[],
            &[
                "Glimpse of Freedom",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
            ],
        ),
        player(&["Island"; 2], &["Counterspell"], &[]),
    );
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    g.cast_from(CastFrom::Escape { owner: One, id }, Target::None)
        .unwrap();
    let target = g.stack_targets().last().unwrap().1;
    g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).exile.len(), 5);
    let dead = &g.player(One).graveyard[0];
    assert_eq!(dead.name, "Glimpse of Freedom");
    assert_ne!(dead.graveyard_id, Some(id));
    assert!(!dead.escaped);
}

#[test]
fn players_choose_which_leylines_enter_from_the_kept_hand_before_upkeep() {
    let leyline = "Leyline of Punishment";
    let players = [
        player(&[], &[leyline, "Forest", leyline], &[]),
        player(&[], &[leyline], &[]),
    ];
    assert!(Game::from_kept_hands(players.clone(), Two, [vec![0, 0], vec![]]).is_err());
    assert!(Game::from_kept_hands(players.clone(), Two, [vec![1], vec![]]).is_err());
    let g = Game::from_kept_hands(players, Two, [vec![2, 0], vec![]]).unwrap();
    assert_eq!(g.active, Two);
    assert_eq!(g.phase, Phase::Upkeep);
    assert_eq!(g.stack_size(), 0);
    let p = g.player(One);
    assert_eq!(p.battlefield.len(), 2);
    assert!(p.battlefield[0].card.game_id > p.battlefield[1].card.game_id);
    assert_eq!(p.hand.len(), 1);
    assert_eq!(p.hand[0].name, "Forest");
    assert!(g.player(Two).battlefield.is_empty());
    assert_eq!(g.player(Two).hand[0].name, leyline);
}

#[test]
fn will_replay_shortcuts_rollouts_and_keeps_the_replayed_spells_colored_cost() {
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    for (lands, extra_turns) in [
        (["Swamp"; 5], 0),
        (["Swamp", "Island", "Island", "Island", "Island"], 1),
    ] {
        let mut g = game(
            player(&lands, &["Juggernaut", "Yawgmoth's Will"], &["Time Walk"]),
            player(&[], &[], &[]),
        );
        let id = g.player(One).graveyard[0].graveyard_id.unwrap();
        assert_eq!(
            g.sure_will_replay(One, [CastFrom::Hand(0), CastFrom::Graveyard(id)]),
            None
        );
        assert_eq!(
            choose_priority_play(&mut g, One, policy),
            Some(PriorityPlay::Cast(CastFrom::Hand(1), Target::None))
        );
        assert_eq!(g.player(One).monte_carlo.last_outcome(), None);
        g.cast_main(1, Target::None).unwrap();
        g.resolve_top().unwrap();
        let from = CastFrom::Graveyard(id);
        assert_eq!(
            g.player(One).predicts_payment(&g.player(One).graveyard[0]),
            extra_turns == 1
        );
        assert_eq!(g.player(One).graveyard[0].graveyard_id, Some(id));
        let replay = g.try_ai_cast(from, |_| Target::None);
        assert_eq!(replay.is_ok(), extra_turns == 1);
        if replay.is_ok() {
            g.resolve_top().unwrap();
        }
        assert_eq!(g.pending_extra_turns(One), extra_turns);
        assert!(g.player(One).graveyard.is_empty());
        assert!(g.player(One).exile.iter().any(|c| c.name == "Time Walk"));
    }
}

#[test]
fn trance_expires_and_freezes_other_graveyard_spells_only_after_resolving() {
    let mut owner = player(&["Mountain"; 4], &[], &["Geistflame", "Lightning Bolt"]);
    owner.life = 1;
    let mut g = game(
        player(&["Mountain"; 7], &["Shaman's Trance"], &["Shock"]),
        owner,
    );
    let id = g.player(Two).graveyard[0].graveyard_id.unwrap();
    assert_eq!(g.player(One).graveyard[0].graveyard_id, Some(id));
    let foreign = CastFrom::OtherGraveyard {
        owner: Two,
        id,
        cost: GraveyardCost::FlashbackMana,
    };
    assert!(g.cast_from(foreign, Two).is_err());
    g.cast_main(0, Target::None).unwrap();
    let mut before = g.clone();
    before
        .cast_with_priority(Two, CastFrom::ManaFlashback(0), One.into(), 0)
        .unwrap();
    before.resolve_stack().unwrap();
    assert_eq!(before.player(One).life, 19);
    g.resolve_top().unwrap();
    assert!(
        g.cast_with_priority(Two, CastFrom::ManaFlashback(0), One.into(), 0)
            .is_err()
    );
    assert!(
        g.graveyard_casts_for(One, Two, g.player(Two).graveyard[1].graveyard_id.unwrap())
            .next()
            .is_none()
    );
    let mut end = g.clone();
    end.phase = Phase::End;
    end.advance().unwrap();
    assert!(end.cast_with_priority(One, foreign, Two.into(), 0).is_err());
    end.cast_with_priority(Two, CastFrom::ManaFlashback(0), One.into(), 0)
        .unwrap();

    assert_eq!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::Cast(foreign, Two.into()))
    );
    g.cast_from(foreign, Two).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Shock");
    assert!(g.cast_from(foreign, Two).is_err());
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile[0].name, "Geistflame");
}
#[test]
fn trance_can_spend_the_casters_creature_or_mana_for_a_foreign_spell() {
    let mut g = game(
        player(&["Swamp"; 6], &["Shaman's Trance", "Yawgmoth's Will"], &[]),
        player(&[], &["Shock"], &["Cabal Therapy", "Grizzly Bears"]),
    );
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Raging Goblin"),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let id = g.player(Two).graveyard[0].graveyard_id.unwrap();
    let physical = g.player(Two).graveyard[0].game_id;
    let sacrifice = g.graveyard_casts_for(One, Two, id).next().unwrap();
    g.cast_from(sacrifice, Two).unwrap();
    assert_eq!(
        g.player(One).graveyard.last().unwrap().name,
        "Raging Goblin"
    );
    g.resolve_top_naming(Some(&card("Shock"))).unwrap();
    assert_eq!(g.player(Two).exile[0].game_id, physical);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let bears = g
        .player(Two)
        .graveyard
        .iter()
        .find(|c| c.name == "Grizzly Bears")
        .unwrap()
        .graveyard_id
        .unwrap();
    let from = g.graveyard_casts_for(One, Two, bears).next().unwrap();
    assert!(g.cast_from(from, Target::None).is_err());
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Forest"),
    );
    g.cast_from(from, Target::None).unwrap();
    g.resolve_top().unwrap();
    let permanent = g.player(One).battlefield.last().unwrap();
    assert_eq!(permanent.card.owner, Some(Two));
    let permanent = permanent.id;
    g.move_from_battlefield(One, permanent, Destination::Graveyard)
        .unwrap();
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Grizzly Bears")
    );
    assert!(g.cast_from(from, Target::None).is_err());
}
#[test]
fn trance_needs_a_land_permission_and_uses_the_active_players_land_drop() {
    for source in ["Crucible of Worlds", "Ramunap Excavator"] {
        let mut g = game(
            player(&["Mountain"; 3], &["Shaman's Trance", source], &["Island"]),
            player(&[], &[], &["Forest"]),
        );
        let id = g.player(Two).graveyard[0].graveyard_id.unwrap();
        let physical = g.player(Two).graveyard[0].game_id;
        g.cast_main(0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert!(g.play_land_from_graveyard(Two, id).is_err());
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
        let mut lost = g.clone();
        let grant = lost.player(One).battlefield.last().unwrap().id;
        lost.move_from_battlefield(One, grant, Destination::Hand)
            .unwrap();
        assert!(lost.play_land_from_graveyard(Two, id).is_err());
        g.play_land_from_graveyard(Two, id).unwrap();
        assert_eq!(
            g.player(One).battlefield.last().unwrap().card.game_id,
            physical
        );
        assert_eq!(g.player(One).remaining_land_plays(), 0);
        assert_eq!(g.player(Two).remaining_land_plays(), 1);
        let land = g.player(One).battlefield.last().unwrap().id;
        g.move_from_battlefield(One, land, Destination::Hand)
            .unwrap();
        assert_eq!(g.player(Two).hand.last().unwrap().game_id, physical);
    }
}
#[test]
fn memory_plunder_casts_during_resolution_and_obeys_target_ownership_and_restrictions() {
    let mut g = game(
        player(
            &["Island", "Island", "Swamp", "Swamp"],
            &["Memory Plunder"],
            &["Shock"],
        ),
        player(&[], &[], &["Volcanic Hammer", "Forest"]),
    );
    g.phase = Phase::Combat;
    assert!(
        g.cast_from(CastFrom::Hand(0), grave_target(&g, One, 0))
            .is_err()
    );
    assert!(
        g.cast_from(CastFrom::Hand(0), grave_target(&g, Two, 1))
            .is_err()
    );
    g.cast_from(CastFrom::Hand(0), grave_target(&g, Two, 0))
        .unwrap();
    let mut declined = g.clone();
    declined.resolve_replay(None).unwrap();
    assert_eq!(declined.stack_size(), 0);
    assert_eq!(declined.player(Two).graveyard.len(), 2);
    let mut locked = g.clone();
    locked.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Drannith Magistrate"),
    );
    assert!(locked.resolve_replay(Some(Two.into())).is_err());
    assert_eq!(locked.stack_size(), 1);
    locked.resolve_top().unwrap();
    assert_eq!(locked.player(Two).graveyard.len(), 2);
    assert!(g.resolve_replay(Some(Target::None)).is_err());
    assert_eq!(g.stack_size(), 1);
    let original = g.player(Two).graveyard[0].game_id;
    g.resolve_replay(Some(Two.into())).unwrap();
    assert_eq!(g.stack_cards_of(One).next().unwrap().game_id, original);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(g.player(Two).graveyard.last().unwrap().game_id, original);
    assert_eq!(
        g.player(One).graveyard.last().unwrap().name,
        "Memory Plunder"
    );
}

#[test]
fn betrayal_tracks_exile_visits_and_returns_only_cards_still_exiled_on_resolution() {
    let mut g = game(
        player(
            &["Island", "Swamp", "Island", "Island", "Island"],
            &["Mnemonic Betrayal"],
            &[],
        ),
        player(&[], &[], &["Forest", "Lightning Bolt", "Grizzly Bears"]),
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Mnemonic Betrayal");
    let find = |g: &Game, name: &str| {
        g.granted_exile_sources(One)
            .find(|s| s.card_in(g, One).is_some_and(|c| c.name == name))
            .unwrap()
    };
    assert_eq!(g.granted_exile_sources(One).count(), 2);
    let bear = find(&g, "Grizzly Bears");
    let bolt = find(&g, "Lightning Bolt");
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.abilities_on_stack().count(), 1);
    assert!(g.cast_with_priority(One, bear, Target::None, 0).is_err());
    g.cast_from(bolt, Two).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(g.player(Two).graveyard[0].name, "Lightning Bolt");
    assert_eq!(g.player(Two).exile.len(), 2);
    g.resolve_top().unwrap();
    assert!(g.player(Two).exile.is_empty());
    assert_eq!(g.player(Two).graveyard.len(), 3);
    assert!(bear.card_in(&g, One).is_none());
}
#[test]
fn betrayal_can_spend_colorless_for_red_and_void_mirror_sees_the_actual_mana() {
    let mut g = game(
        player(&["Island", "Swamp", "Island"], &["Mnemonic Betrayal"], &[]),
        player(&["Void Mirror"], &[], &["Lightning Bolt"]),
    );
    // Spend all three colored sources on the original spell.
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Wastes"),
    );
    let bolt = g.granted_exile_sources(One).next().unwrap();
    g.cast_from(bolt, Two).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(Two).graveyard[0].name, "Lightning Bolt");
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn granted_payment_distinguishes_mana_types_and_snow_sources_for_real_exiled_cards() {
    for (name, mana, allowed) in [
        ("Glaring Fleshraker", "Island", true),
        ("Icehide Golem", "Island", false),
        ("Icehide Golem", "Snow-Covered Island", true),
    ] {
        let mut g = game(
            player(
                &["Island", "Island", "Swamp"],
                &["Mnemonic Betrayal", name],
                &[],
            ),
            player(&[], &[], &[name]),
        );
        g.cast_main(0, Target::None).unwrap();
        g.resolve_top().unwrap();
        for _ in 0..3 {
            g.add_card_to_zone(
                One,
                forge_native::game::card_identity::PlayerZone::Battlefield,
                card(mana),
            );
        }
        let from = g.granted_exile_sources(One).next().unwrap();
        assert_eq!(
            g.clone().cast_from(CastFrom::Hand(0), Target::None).is_ok(),
            name == "Icehide Golem" && allowed
        );
        assert_eq!(g.cast_from(from, Target::None).is_ok(), allowed);
        g.resolve_stack().unwrap();
        if allowed {
            let host = g.player(One).battlefield.last().unwrap();
            assert_eq!(host.card.name, name);
            assert_eq!(host.card.owner, Some(Two));
        } else {
            assert_eq!(g.player(Two).exile[0].name, name);
        }
    }
}
#[test]
fn two_mnemonic_betrayals_remember_separate_visits_of_the_same_physical_bolt() {
    let mut g = game(
        player(
            &["Island"; 2],
            &["Mnemonic Betrayal", "Mnemonic Betrayal"],
            &[],
        ),
        player(&["Island"], &["Stifle"], &["Forest", "Lightning Bolt"]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let first = g.granted_exile_sources(One).next().unwrap();
    let physical = first.card_in(&g, One).unwrap().game_id;
    g.cast_from(first, Two).unwrap();
    g.resolve_top().unwrap();
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let second = g.granted_exile_sources(One).next().unwrap();
    assert_ne!(first, second);
    assert!(first.card_in(&g, One).is_none());
    assert_eq!(second.card_in(&g, One).unwrap().game_id, physical);
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.abilities_on_stack().count(), 2);
    let latest = g.abilities_on_stack().last().unwrap().id;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(latest), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).exile.len(), 1);
    assert_eq!(g.player(Two).exile[0].game_id, physical);
    assert!(g.player(Two).graveyard.iter().any(|c| c.name == "Forest"));
    g.advance().unwrap();
    g.cast_with_priority(One, second, Two.into(), 0).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 14);
}

#[test]
fn an_opposing_trance_overrides_crucible_and_two_trances_block_both_players() {
    let mut g = game(
        player(
            &["Crucible of Worlds", "Mountain", "Mountain", "Mountain"],
            &["Forest", "Shaman's Trance"],
            &["Island", "Geistflame"],
        ),
        player(&["Mountain"; 3], &["Shaman's Trance"], &["Geistflame"]),
    );
    let land = g.player(One).graveyard[0].graveyard_id.unwrap();
    g.clone().play_graveyard_land(land).unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.play_graveyard_land(land).is_err());
    g.cast_from(CastFrom::Hand(1), Target::None).unwrap();
    g.resolve_top().unwrap();
    for caster in [One, Two] {
        for owner in [One, Two] {
            let id = g
                .player(owner)
                .graveyard
                .iter()
                .find(|c| c.name == "Geistflame")
                .unwrap()
                .graveyard_id
                .unwrap();
            assert!(g.graveyard_casts_for(caster, owner, id).next().is_none());
        }
    }
    g.play_land(0).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Forest"
    );
}

fn creature_keyword(
    g: &Game,
    owner: forge_native::game::Seat,
    name: &str,
    creature: Option<u64>,
) -> CastFrom {
    let id = g
        .player(owner)
        .graveyard
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .graveyard_id
        .unwrap();
    g.graveyard_casts_for(One, owner, id)
        .find(|s| matches!(s,CastFrom::CreatureGraveyard {cost,..} if cost.creature() == creature))
        .unwrap()
}

#[test]
fn beam_can_return_its_tapped_mana_source_and_a_counter_exiles_the_spell() {
    let mut p = player(
        &["Island", "Forest", "Birds of Paradise"],
        &[],
        &["Open Communications"],
    );
    p.battlefield.last_mut().unwrap().summoning_sick = false;
    let bird = p.battlefield.last().unwrap().id;
    let mut g = game(p, player(&["Island", "Island"], &["Counterspell"], &[]));
    let source = creature_keyword(&g, One, "Open Communications", Some(bird));
    g.cast_from(source, Target::None).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Birds of Paradise");
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Spell(g.top_spell_id().unwrap()),
        0,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Open Communications");
    assert_eq!(g.player(One).hand.len(), 1);
    assert!(source.card_in(&g, One).is_none());
}

#[test]
fn harmonize_reserves_the_creature_and_reduces_generic_taxes_using_its_current_power() {
    let mut p = player(
        &[
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Grizzly Bears",
        ],
        &[],
        &["Channeled Dragonfire"],
    );
    let bears = p.battlefield.last_mut().unwrap();
    bears.summoning_sick = true;
    let id = bears.id;
    let mut g = game(p, player(&["Thorn of Amethyst"], &[], &[]));
    let full = creature_keyword(&g, One, "Channeled Dragonfire", None);
    let reduced = creature_keyword(&g, One, "Channeled Dragonfire", Some(id));
    assert!(g.cast_from(full, Two).is_err());
    g.cast_from(reduced, Two).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(One).exile[0].name, "Channeled Dragonfire");
    let mut p = player(
        &[
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Birds of Paradise",
        ],
        &[],
        &["Channeled Dragonfire"],
    );
    let b = p.battlefield.last_mut().unwrap();
    b.summoning_sick = false;
    let id = b.id;
    let mut g = game(p, player(&[], &[], &[]));
    let tap_bird = creature_keyword(&g, One, "Channeled Dragonfire", Some(id));
    assert!(g.cast_from(tap_bird, Two).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    let full = creature_keyword(&g, One, "Channeled Dragonfire", None);
    g.cast_from(full, Two).unwrap();
}

#[test]
fn foreign_beam_returns_the_casters_creature_and_exiles_to_the_owner() {
    let mut g = game(
        player(
            &["Mountain", "Island", "Island", "Island", "Grizzly Bears"],
            &["Shaman's Trance"],
            &[],
        ),
        player(&["Runeclaw Bear"], &[], &["Open Communications"]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let id = g.player(One).battlefield.last().unwrap().id;
    let src = creature_keyword(&g, Two, "Open Communications", Some(id));
    g.cast_from(src, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Grizzly Bears");
    assert_eq!(g.player(Two).exile[0].name, "Open Communications");
    assert_eq!(g.player(Two).battlefield[0].card.name, "Runeclaw Bear");
}

#[test]
fn deep_analysis_requires_life_only_when_cast_for_flashback() {
    let mut p = player(
        &["Island", "Island", "Island", "Island"],
        &["Deep Analysis"],
        &["Deep Analysis"],
    );
    p.life = 2;
    let mut g = game(p, player(&[], &[], &[]));
    assert!(g.cast_from(CastFrom::ManaFlashback(0), One).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.cast_main(0, One).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 2);
    assert_eq!(g.player(One).graveyard.len(), 2);
    assert!(g.player(One).exile.is_empty());
}

#[test]
fn marooned_phases_with_the_opposing_artifact_and_locks_only_its_untap_step() {
    use forge_native::game::depths::PermanentRef;
    let p = player(
        &["Island", "Island", "Island", "Island"],
        &["Marooned"],
        &[],
    );
    let q = player(&["Sol Ring"], &[], &[]);
    let id = q.battlefield[0].id;
    let host = PermanentRef {
        controller: Two,
        id,
    };
    let target = Target::Creature {
        controller: Two,
        id,
    };
    let mut g = game(p, q);
    g.cast_main(0, target).unwrap();
    g.resolve_top().unwrap();
    g.resolve_aura_tap(true).unwrap();
    assert!(g.player(Two).battlefield[0].tapped);
    let aura = PermanentRef {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    g.phase_out(host).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.id != aura.id));
    assert!(g.phase_in(aura).is_err());
    g.phase_in(host).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().enchanted,
        Some(host)
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    assert!(g.player(Two).battlefield[0].tapped);
    g.move_from_battlefield(Two, id, Destination::Hand).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Marooned");
}

#[test]
fn aura_entry_needs_an_existing_host_and_nontargeted_entry_can_enchant_shroud() {
    let mut g = game(
        player(&[], &["Marooned", "Show and Tell"], &[]),
        player(&[], &["Grizzly Bears"], &[]),
    );
    assert!(g.put_from_hand_onto_battlefield(One, 0).is_err());
    g.cast_without_paying(One, 1, Target::None).unwrap();
    g.resolve_show_and_tell([Some(0), Some(0)]).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Marooned");
    assert_eq!(g.player(Two).battlefield[0].card.name, "Grizzly Bears");
    let mut p = player(&[], &["Marooned"], &[]);
    let mut bear = card("Grizzly Bears");
    bear.keywords.shroud = true;
    p.put_in_play(bear);
    let id = p.battlefield[0].id;
    let mut g = game(p, player(&[], &[], &[]));
    assert!(
        g.cast_without_paying(
            One,
            0,
            Target::Creature {
                controller: One,
                id
            }
        )
        .is_err()
    );
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .last()
            .unwrap()
            .enchanted
            .unwrap()
            .id,
        id
    );
}

#[test]
fn heuristic_discovers_lethal_harmonize_with_only_the_discounted_cost_available() {
    let p = player(
        &[
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Grizzly Bears",
        ],
        &[],
        &["Channeled Dragonfire"],
    );
    let id = p.battlefield.last().unwrap().id;
    let mut q = player(&[], &[], &[]);
    q.life = 2;
    let mut g = game(p, q);
    let src = creature_keyword(&g, One, "Channeled Dragonfire", Some(id));
    assert_eq!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::Cast(src, Two.into()))
    );
    g.cast_from(src, Two).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.outcome, forge_native::game::Outcome::Win(One));
}

#[test]
fn orrery_uses_the_caster_for_permissions_on_opponents_exiled_cards() {
    for caster_has_orrery in [false, true] {
        let mut p = player(
            &["Island", "Swamp", "Island", "Forest", "Forest"],
            &["Mnemonic Betrayal"],
            &[],
        );
        let mut q = player(&[], &[], &["Grizzly Bears"]);
        (if caster_has_orrery { &mut p } else { &mut q }).put_in_play(card("Vedalken Orrery"));
        let mut g = game(p, q);
        g.cast_main(0, Target::None).unwrap();
        g.resolve_top().unwrap();
        let bears = g.granted_exile_sources(One).next().unwrap();
        g.phase = Phase::Main2;
        g.advance().unwrap();
        let play = g.cast_with_priority(One, bears, Target::None, 0);
        assert_eq!(play.is_ok(), caster_has_orrery);
        if caster_has_orrery {
            g.resolve_top().unwrap();
            assert!(
                g.player(One)
                    .battlefield
                    .iter()
                    .any(|b| b.card.name == "Grizzly Bears")
            );
        }
    }
}
