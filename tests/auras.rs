use forge_native::{
    catalog::Catalog,
    duel::{main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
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
fn main1(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::with_starting_player([p, q], One);
    g.phase = Phase::Main1;
    g
}
fn target(g: &Game, controller: Seat, i: usize) -> Target {
    Target::Creature {
        controller,
        id: g.player(controller).battlefield[i].id,
    }
}

#[test]
fn fortify_pays_for_attachment_and_tapping_the_land_triggers_a_pump() {
    let mut game = main1(
        player(
            &[
                "Plains",
                "Plains",
                "Plains",
                "Mountain",
                "Runeclaw Bear",
                "Darksteel Garrison",
            ],
            &["Lightning Bolt"],
        ),
        player(&[], &[]),
    );
    let permanent = |game: &Game, index: usize| PermanentRef {
        controller: One,
        id: game.player(One).battlefield[index].id,
    };
    let bear = permanent(&game, 4);
    let garrison = permanent(&game, 5);
    let mountain = permanent(&game, 3);
    assert!(game.fortify(garrison.id, bear.id).is_err());
    assert!(game.player(One).battlefield.iter().all(|b| !b.tapped));
    game.fortify(garrison.id, mountain.id).unwrap();
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        3
    );
    game.resolve_top().unwrap();
    assert!(game.is_fortified(mountain));
    assert!(game.player(One).battlefield[3].has_indestructible());

    // Use a fresh game to isolate the land's next tap from the fortify payment.
    let mut game = main1(
        player(
            &["Mountain", "Runeclaw Bear", "Darksteel Garrison"],
            &["Lightning Bolt"],
        ),
        player(&[], &[]),
    );
    let bear = permanent(&game, 1);
    let mountain = permanent(&game, 0);
    game.attach_permanent(permanent(&game, 2), permanent(&game, 0))
        .unwrap();
    let mut payment = game.begin_spell_payment(One, 0).unwrap();
    let mana = payment
        .activate(One, mountain.id, forge_native::mana::Color::Red, None)
        .unwrap();
    payment.pay(&mana).unwrap();
    payment.cancel();
    assert!(!game.player(One).battlefield[0].tapped);
    assert_eq!(game.stack_size(), 0);
    game.cast_main(0, Target::Player(Two)).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.choose_entry_pump_target(bear).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((3, 3))
    );
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 17);
}

#[test]
fn lattice_shares_mana_conversion_and_restores_colors_when_it_leaves() {
    use forge_native::game::card_identity::PlayerZone;
    let mut game = Game::with_starting_player(
        [
            player(&["Mycosynth Lattice"], &[]),
            player(&["Island"], &["Lightning Bolt", "Shock"]),
        ],
        Two,
    );
    game.phase = Phase::Main1;
    game.add_card_to_zone(One, PlayerZone::Library, card("Runeclaw Bear"));
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Lifelink"));
    assert_eq!(game.player(Two).hand[0].colors, 0);
    assert_eq!(game.player(One).library[0].colors, 0);
    assert_eq!(game.player(One).graveyard[0].colors, 0);
    assert!(game.player(Two).battlefield[0].card.has_type("Artifact"));

    game.cast_main(0, Target::Player(One)).unwrap();
    assert!(game.player(Two).battlefield[0].tapped);
    let lattice = game.player(One).battlefield[0].id;
    game.move_from_battlefield(One, lattice, Destination::Graveyard)
        .unwrap();
    assert!(!game.player(Two).battlefield[0].card.has_type("Artifact"));
    assert_eq!(game.player(Two).hand[0].colors, 8);
    assert_eq!(game.player(One).library[0].colors, 16);
    assert_eq!(game.player(One).graveyard[0].colors, 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 17);
    assert_eq!(game.player(Two).graveyard[0].colors, 8);
}

#[test]
fn cruel_reality_requires_a_sacrifice_before_it_can_take_life() {
    let mut p = player(&["Swamp"; 7], &["Cruel Reality"]);
    let mut q = player(&["Runeclaw Bear"], &[]);
    p.library = vec![card("Swamp"); 6];
    q.library = vec![card("Forest"); 6];
    let mut game = main1(p, q);
    game.cast_main(0, Target::Player(Two)).unwrap();
    game.resolve_top().unwrap();
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Cruel Reality" && b.enchanted_player == Some(Two))
    );

    let advance_to_enchanted_upkeep = |game: &mut Game| {
        game.advance().unwrap();
        while game.active != Two || game.phase != Phase::Upkeep {
            game.resolve_stack().unwrap();
            game.advance().unwrap();
        }
    };
    advance_to_enchanted_upkeep(&mut game);
    assert!(game.resolve_phase_sacrifice([None, None]).is_err());
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 20);
    assert_eq!(game.player(Two).graveyard[0].name, "Runeclaw Bear");
    advance_to_enchanted_upkeep(&mut game);
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 15);
}

#[test]
fn graveyard_aura_entering_without_being_cast_attaches_before_its_trigger() {
    let mut g = main1(player(&[], &["Animate Dead"]), player(&[], &[]));
    assert!(g.put_from_hand_onto_battlefield(One, 0).is_err());
    g.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Graveyard,
        card("White Knight"),
    );
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(
        g.player(One).battlefield[0]
            .enchanted_graveyard
            .unwrap()
            .owner,
        Two
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Animate Dead");
    assert_eq!(g.player(One).battlefield[0].card.name, "White Knight");
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "White Knight");
}

#[test]
fn graveyard_aura_ai_evaluates_both_graveyards_and_skips_protected_hosts() {
    let mut p = player(&["Swamp", "Swamp"], &["Animate Dead"]);
    p.graveyard
        .extend(["White Knight", "Llanowar Elves"].map(card));
    let mut q = player(&[], &[]);
    q.graveyard.push(card("Shivan Dragon"));
    let mut g = main1(p, q);
    assert!(g.cast_main(0, target(&g, One, 0)).is_err());
    main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
    let dragon = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Shivan Dragon")
        .unwrap();
    assert_eq!(dragon.power_toughness(), Some((4, 5)));
    assert_eq!(dragon.card.owner, Some(Two));
    assert!(g.player(Two).graveyard.is_empty());
}

#[test]
fn reanimation_sacrifice_follows_control_but_expires_if_the_creature_reenters() {
    for blink in [false, true] {
        let p = player(&["Swamp", "Swamp"], &["Animate Dead"]);
        let mut q = player(&["Island"; 5], &["Mind Control"]);
        q.graveyard.push(card("Grizzly Bears"));
        let mut g = main1(p, q);
        let id = g.player(Two).graveyard[0].graveyard_id.unwrap();
        g.cast_main(
            0,
            Target::Graveyard {
                owner: Two,
                first: id,
                second: None,
            },
        )
        .unwrap();
        g.resolve_stack().unwrap();
        g.active = Two;
        g.cast_main(0, target(&g, One, 3)).unwrap();
        g.resolve_stack().unwrap();
        let bear = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Grizzly Bears")
            .unwrap()
            .id;
        let aura = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Animate Dead")
            .unwrap()
            .id;
        g.move_from_battlefield(One, aura, Destination::Exile)
            .unwrap();
        assert_eq!(g.stack_size(), 1);
        if blink {
            g.move_from_battlefield(Two, bear, Destination::Hand)
                .unwrap();
            g.put_from_hand_onto_battlefield(Two, 0).unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Grizzly Bears"),
            blink
        );
        assert_eq!(
            g.player(Two)
                .graveyard
                .iter()
                .any(|c| c.name == "Grizzly Bears"),
            !blink
        );
    }
}

#[test]
fn a_creature_aura_checks_its_host_again_on_resolution_and_refunds_no_mana() {
    let p = player(&["Plains", "Sol Ring", "Runeclaw Bear"], &["Lifelink"]);
    let mut g = main1(p, player(&["Island"], &["Unsummon"]));
    assert!(g.cast_main(0, target(&g, One, 1)).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    let bear = target(&g, One, 2);
    g.cast_main(0, bear).unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), bear, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert_eq!(g.player(One).hand[0].name, "Runeclaw Bear");
    assert_eq!(g.player(One).graveyard[0].name, "Lifelink");
}

#[test]
fn phasing_an_aura_and_copying_its_host_keep_the_granted_abilities_on_the_attachment() {
    let mut g = main1(
        player(
            &[
                "Runeclaw Bear",
                "Plains",
                "Island",
                "Island",
                "Island",
                "Island",
            ],
            &["Lifelink", "Clone"],
        ),
        Player::default(),
    );
    let bear = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.cast_main(0, target(&g, One, 0)).unwrap();
    g.resolve_top().unwrap();
    let aura = PermanentRef {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    g.phase_out(aura).unwrap();
    assert_eq!(g.player(One).battlefield[0].lifelink_instances(), 0);
    g.phase_in(aura).unwrap();
    assert_eq!(g.player(One).battlefield[0].lifelink_instances(), 1);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_clone(Some(bear)).unwrap();
    let copy = g.player(One).battlefield.last().unwrap();
    assert_eq!(copy.card.name, "Runeclaw Bear");
    assert_eq!(copy.lifelink_instances(), 0);
    g.move_from_battlefield(One, bear.id, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Lifelink");
}

#[test]
fn first_strike_double_strike_and_trample_use_combat_damage_steps() {
    for (aura, lands, block, life, bear_lives) in [
        ("Lance", vec!["Plains"], true, 20, true),
        ("Battle Mastery", vec!["Plains"; 3], false, 16, true),
        ("Epic Proportions", vec!["Forest"; 6], true, 15, true),
        ("Arcane Flight", vec!["Island"], false, 17, true),
    ] {
        let mut p = player(&["Runeclaw Bear"], &[aura]);
        for n in lands {
            p.put_in_play(card(n));
        }
        let mut g = main1(p, player(&["Grizzly Bears"], &[]));
        g.cast_main(0, target(&g, One, 0)).unwrap();
        g.resolve_top().unwrap();
        g.phase = Phase::Combat;
        if aura == "Arcane Flight" {
            assert!(g.clone().combat(&[(0, Some(0))]).is_err());
        }
        g.combat(&[(0, block.then_some(0))]).unwrap();
        assert_eq!(g.player(Two).life, life, "{aura}");
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Runeclaw Bear"),
            bear_lives,
            "{aura}"
        );
        assert_eq!(g.player(Two).graveyard.len(), usize::from(block), "{aura}");
    }
}

#[test]
fn deck_ai_enchants_its_attacker_and_uses_a_curse_on_the_opposing_creature() {
    for (aura, land, ours, theirs) in [
        ("Holy Strength", "Plains", Some((3, 4)), Some((2, 2))),
        ("Dead Weight", "Swamp", Some((2, 2)), None),
    ] {
        let mut g = main1(
            player(&["Runeclaw Bear", land], &[aura]),
            player(&["Grizzly Bears"], &[]),
        );
        main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
        assert!(g.player(One).hand.is_empty(), "{aura}");
        assert_eq!(g.player(One).battlefield[0].power_toughness(), ours);
        assert_eq!(
            g.player(Two)
                .battlefield
                .first()
                .and_then(|b| b.power_toughness()),
            theirs
        );
    }
}

#[test]
fn disenchant_can_target_an_indestructible_artifact_and_only_destroys_it_after_its_aura_leaves() {
    let p = player(&["Plains"; 4], &["Indestructibility"]);
    let mut g = main1(
        p,
        player(
            &[
                "Sol Ring", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains",
            ],
            &["Disenchant", "Disenchant", "Disenchant"],
        ),
    );
    let ring = target(&g, Two, 0);
    g.cast_main(0, ring).unwrap();
    g.resolve_top().unwrap();
    for recipient in [ring, target(&g, One, 4), ring] {
        g.cast_with_priority(Two, CastFrom::Hand(0), recipient, 0)
            .unwrap();
        g.resolve_top().unwrap();
        if recipient != ring {
            assert!(!g.player(Two).battlefield[0].has_indestructible());
        }
    }
    assert!(g.player(Two).graveyard.iter().any(|c| c.name == "Sol Ring"));
}

#[test]
fn each_player_can_choose_which_damage_multipliers_apply_before_a_shield() {
    let p = player(
        &["Mountain", "Furnace of Rath", "Fiery Emancipation"],
        &["Lightning Bolt"],
    );
    let q = player(&["Samite Healer"], &[]);
    let mut base = main1(p, q);
    let healer = base.player(Two).battlefield[0].id;
    base.activate_prevention(Two, healer, Two.into()).unwrap();
    base.resolve_top().unwrap();
    let furnace = PermanentRef {
        controller: One,
        id: base.player(One).battlefield[1].id,
    };
    let fiery = PermanentRef {
        controller: One,
        id: base.player(One).battlefield[2].id,
    };
    for (before, damage) in [
        (vec![], 12),
        (vec![furnace], 15),
        (vec![fiery], 16),
        (vec![furnace, fiery], 17),
    ] {
        let mut game = base.clone();
        game.set_multipliers_before_prevention(Two, before);
        game.cast_main(0, Two).unwrap();
        game.resolve_stack().unwrap();
        assert_eq!(game.player(Two).life, 20 - damage);
    }
}

#[test]
fn ignition_targets_its_own_source_and_that_creature_can_damage_hexproof_opponents() {
    let p = player(
        &[
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Runeclaw Bear",
            "Paladin en-Vec",
        ],
        &["Chandra's Ignition"],
    );
    let q = player(&["Paladin en-Vec", "Sacred Wolf"], &[]);
    let mut g = main1(p, q);
    for rejected in [target(&g, One, 6), target(&g, Two, 1)] {
        assert!(g.clone().cast_main(0, rejected).is_err());
    }
    main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .filter(|c| c.name == "Chandra's Ignition")
            .count(),
        1
    );
    assert!(g.player(Two).battlefield.is_empty());
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(One).life, 20);
    let bear = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Runeclaw Bear")
        .unwrap();
    assert_eq!(bear.marked_damage(), 0);
}

#[test]
fn rancor_self_return_tracks_its_own_graveyard_visit_and_only_triggers_from_play() {
    use forge_native::game::{
        Destination,
        Seat::{One, Two},
        Target,
    };
    let mut p = forge_native::game::Player::default();
    p.put_in_play(card("Bear Cub"));
    p.hand.push(card("Rancor"));
    let mut q = forge_native::game::Player::default();
    q.hand.push(card("Lightning Bolt"));
    let mut g = forge_native::game::Game::new([p, q]);
    let bear = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.cast_without_paying(One, 0, bear).unwrap();
    let mut fizzled = g.clone();
    fizzled.cast_without_paying(Two, 0, bear).unwrap();
    fizzled.resolve_stack().unwrap();
    assert!(fizzled.player(One).hand.is_empty());
    assert!(
        fizzled
            .player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Rancor")
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((4, 2)));
    g.cast_without_paying(Two, 0, bear).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(g.decline_self_return().is_err());
    let mut exiled = g.clone();
    let index = exiled
        .player(One)
        .graveyard
        .iter()
        .position(|c| c.name == "Rancor")
        .unwrap();
    exiled
        .move_from_graveyard(One, index, Destination::Exile)
        .unwrap();
    exiled.resolve_top().unwrap();
    assert!(exiled.player(One).hand.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Rancor");
}
