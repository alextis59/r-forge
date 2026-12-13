use forge_native::{
    catalog::Catalog,
    deck_plan::{DeckPlan, Setting},
    duel::{AiPolicy, main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        depths::{Action, BasicSearch, PermanentRef},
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
    p.library = vec![card("Forest"); 10];
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn object(g: &Game, controller: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller,
        id: g
            .player(controller)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}
fn has(g: &Game, seat: Seat, name: &str) -> bool {
    g.player(seat)
        .battlefield
        .iter()
        .any(|b| b.card.name == name)
}
fn wipe(g: &mut Game) {
    g.activate_permanent_ability(
        object(g, One, "Vampire Hexmage"),
        Action::Wipe(object(g, One, "Dark Depths")),
    )
    .unwrap();
}
#[test]
fn real_land_drop_obeys_counter_replacement_and_no_tap_is_required_for_hexmage() {
    let mut g = game(
        player(&["Doubling Season"], &["Dark Depths", "Vampire Hexmage"]),
        player(&[], &[]),
    );
    g.play_land(0).unwrap();
    assert_eq!(g.player(One).battlefield.last().unwrap().ice_counters, 20);
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert!(g.player(One).battlefield.last().unwrap().summoning_sick);
    wipe(&mut g);
    assert_eq!(g.player(One).graveyard[0].name, "Vampire Hexmage");
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    let tokens: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .collect();
    // Doubling Season creates two legendary copies. The legend rule keeps one.
    assert_eq!(tokens.len(), 1);
    let token = tokens[0];
    assert_eq!(token.power_toughness(), Some((20, 20)));
    assert!(
        token.card.legendary && token.card.keywords.flying && token.card.keywords.indestructible
    );
    assert_eq!(token.card.colors, 4);
    assert!(token.summoning_sick);
}
#[test]
fn targeted_removal_clears_each_counter_kind_and_tracks_the_original_object() {
    let mut q = player(&["Aether Vial"], &[]);
    q.battlefield[0].plus_one_counters = 2;
    q.battlefield[0].charge_counters = 3;
    q.battlefield[0].ice_counters = 4;
    let mut g = game(player(&["Vampire Hexmage"], &[]), q);
    let vial = object(&g, Two, "Aether Vial");
    g.activate_permanent_ability(object(&g, One, "Vampire Hexmage"), Action::Wipe(vial))
        .unwrap();
    let mut returned = g.clone();
    g.resolve_stack().unwrap();
    let b = &g.player(Two).battlefield[0];
    assert_eq!(
        (b.plus_one_counters, b.charge_counters, b.ice_counters),
        (0, 0, 0)
    );
    returned
        .move_from_battlefield(Two, vial.id, Destination::Hand)
        .unwrap();
    returned.put_from_hand_onto_battlefield(Two, 0).unwrap();
    assert_ne!(vial.id, object(&returned, Two, "Aether Vial").id);
    returned.resolve_stack().unwrap();
    assert_eq!(returned.player(One).graveyard[0].name, "Vampire Hexmage");
}
#[test]
fn illegal_targets_leave_activation_costs_available_and_a_hexmage_can_target_itself() {
    let mut p = player(&["Vampire Hexmage", "Wasteland"], &[]);
    let mut q = player(&["Dark Depths", "Forest"], &[]);
    q.battlefield[0].card.keywords.hexproof = true;
    p.battlefield[0].tapped = true;
    let mut g = game(p, q);
    let hex = object(&g, One, "Vampire Hexmage");
    assert!(
        g.activate_permanent_ability(hex, Action::Wipe(object(&g, Two, "Dark Depths")))
            .is_err()
    );
    assert!(
        g.activate_permanent_ability(
            object(&g, One, "Wasteland"),
            Action::DestroyLand(object(&g, Two, "Forest"))
        )
        .is_err()
    );
    assert!(g.player(One).graveyard.is_empty() && g.stack_size() == 0);
    g.activate_permanent_ability(hex, Action::Wipe(hex))
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Vampire Hexmage");
}
#[test]
fn stifling_state_trigger_requeues_once_and_wasteland_can_prevent_the_token() {
    let mut g = game(
        player(&["Dark Depths", "Vampire Hexmage"], &[]),
        player(&["Island", "Wasteland"], &["Stifle"]),
    );
    wipe(&mut g);
    g.resolve_top().unwrap();
    let first = g.abilities_on_stack().next().unwrap().id;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(first), 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_ne!(first, g.abilities_on_stack().next().unwrap().id);
    g.resolve_with_responses().unwrap();
    assert!(!has(&g, One, "Marit Lage") && g.player(One).battlefield.is_empty());
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Wasteland")
    );
}
#[test]
fn stage_preserves_its_identity_across_repeated_copies_and_returns_as_the_printed_card() {
    let mut g = game(
        player(&["Thespian's Stage", "Forest", "Forest"], &[]),
        player(&["Island"], &[]),
    );
    let stage = object(&g, One, "Thespian's Stage");
    g.activate_permanent_ability(stage, Action::CopyLand(object(&g, Two, "Island")))
        .unwrap();
    g.resolve_stack().unwrap();
    let b = &g.player(One).battlefield[0];
    assert_eq!(b.card.name, "Island");
    assert_eq!(b.id, stage.id);
    assert!(b.tapped && b.card.copy_land_cost == Some(2));
    while g.turn < 3 {
        g.advance().unwrap();
    }
    g.activate_permanent_ability(stage, Action::CopyLand(object(&g, One, "Forest")))
        .unwrap();
    g.resolve_stack().unwrap();
    g.move_from_battlefield(One, stage.id, Destination::Hand)
        .unwrap();
    assert!(
        g.player(One)
            .hand
            .iter()
            .any(|c| c.name == "Thespian's Stage" && c.copy_land_cost == Some(2))
    );
}
#[test]
fn removing_target_land_before_stage_resolves_spends_the_mana_and_leaves_stage_intact() {
    let mut g = game(
        player(
            &["Forest", "Forest", "Thespian's Stage", "Dark Depths"],
            &[],
        ),
        player(&["Strip Mine"], &[]),
    );
    let depths = object(&g, One, "Dark Depths");
    g.activate_permanent_ability(
        object(&g, One, "Thespian's Stage"),
        Action::CopyLand(depths),
    )
    .unwrap();
    g.activate_permanent_ability(object(&g, Two, "Strip Mine"), Action::DestroyLand(depths))
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(has(&g, One, "Thespian's Stage") && !has(&g, One, "Marit Lage"));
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
fn crop_rotation_pays_both_costs_before_priority_and_a_counterspell_preserves_the_library() {
    let mut p = player(&["Forest", "Thespian's Stage"], &["Crop Rotation"]);
    p.library = vec![card("Dark Depths")];
    let mut g = game(p, player(&["Island", "Island"], &["Counterspell"]));
    assert!(g.cast_sacrificing_land(One, 0, 450).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    assert_eq!(g.player(One).hand.len(), 1);
    g.cast_sacrificing_land(One, 0, object(&g, One, "Forest").id)
        .unwrap();
    assert!(!has(&g, One, "Forest") && has(&g, One, "Thespian's Stage"));
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Spell(g.top_spell_id().unwrap()),
        0,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).library.len(), 1);
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Forest", "Crop Rotation"]
    );
}
#[test]
fn crop_rotation_accepts_a_tapped_land_and_an_explicit_search_or_failure_to_find() {
    let mut p = player(&["Forest", "Swamp"], &["Crop Rotation"]);
    p.battlefield[1].tapped = true;
    p.library = vec![card("Dark Depths"), card("Murder")];
    let mut g = game(p, player(&[], &[]));
    g.cast_sacrificing_land(One, 0, object(&g, One, "Swamp").id)
        .unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert!(g.resolve_land_tutor(Some(0)).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut fail = g.clone();
    fail.resolve_land_tutor(None).unwrap();
    assert_eq!(fail.player(One).library.len(), 2);
    g.resolve_land_tutor(Some(1)).unwrap();
    assert_eq!(g.player(One).battlefield.last().unwrap().ice_counters, 10);
    assert!(!g.player(One).battlefield.last().unwrap().tapped);
}
#[test]
fn ghost_quarter_allows_a_search_even_when_its_target_survives_destruction() {
    let mut q = player(&["Darksteel Citadel"], &[]);
    q.library = vec![card("Swamp"), card("Dark Depths")];
    let mut g = game(player(&["Ghost Quarter"], &[]), q);
    g.activate_permanent_ability(
        object(&g, One, "Ghost Quarter"),
        Action::DestroyLand(object(&g, Two, "Darksteel Citadel")),
    )
    .unwrap();
    assert!(
        g.resolve_land_destruction_search(BasicSearch::Search(Some(0)))
            .is_err()
    );
    let mut declined = g.clone();
    declined
        .resolve_land_destruction_search(BasicSearch::Decline)
        .unwrap();
    assert_eq!(declined.player(Two).library.len(), 2);
    g.resolve_land_destruction_search(BasicSearch::Search(Some(1)))
        .unwrap();
    assert!(has(&g, Two, "Darksteel Citadel") && has(&g, Two, "Swamp"));
    assert!(!g.player(Two).battlefield.last().unwrap().tapped);
}
#[test]
fn main_phase_ai_completes_the_crop_rotation_and_stage_line_with_two_sources_left() {
    let mut p = player(
        &["Forest", "Forest", "Forest", "Thespian's Stage"],
        &["Crop Rotation"],
    );
    p.library = vec![card("Dark Depths"); 4];
    let mut list = p.library.clone();
    for n in [
        "Thespian's Stage",
        "Vampire Hexmage",
        "Crop Rotation",
        "Dark Ritual",
    ] {
        list.extend(vec![card(n); 4]);
    }
    p.deck_plan = DeckPlan::read(list.iter(), Setting::Auto);
    assert!(p.deck_plan.dark_depths);
    let mut g = game(p, player(&[], &[]));
    main_phase_with_limit(&mut g, AiPolicy::default(), 10).unwrap();
    assert!(has(&g, One, "Marit Lage"));
}

#[test]
fn stage_copies_the_targets_copiable_values_and_tracks_control_since_the_start_of_the_turn() {
    let mut p = player(&["Forest", "Forest"], &["Thespian's Stage"]);
    p.graveyard.push(card("Dryad Arbor"));
    let mut q = player(
        &["Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp"],
        &["Ever After"],
    );
    q.graveyard.push(card("Dryad Arbor"));
    let mut g = game(p, q);
    g.active = Two;
    let grave_id = g.player(Two).graveyard[0].graveyard_id.unwrap();
    g.cast_main(
        0,
        Target::Graveyard {
            owner: Two,
            first: grave_id,
            second: None,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert!(
        g.player(Two)
            .battlefield
            .last()
            .unwrap()
            .card
            .has_type("Zombie")
    );
    g.active = One;
    g.play_land(0).unwrap();
    let stage = object(&g, One, "Thespian's Stage");
    g.activate_permanent_ability(stage, Action::CopyLand(object(&g, Two, "Dryad Arbor")))
        .unwrap();
    g.resolve_stack().unwrap();
    let copied = g.player(One).battlefield.last().unwrap();
    assert_eq!(copied.card.colors, 16);
    assert!(!copied.card.has_type("Zombie"));
    assert!(copied.summoning_sick && copied.tapped && copied.card.copy_land_cost == Some(2));
}

#[test]
fn main_phase_uses_crop_rotation_to_find_stage_before_spending_spare_mana_on_ice() {
    let mut p = player(
        &["Forest", "Forest", "Forest", "Dark Depths"],
        &["Crop Rotation"],
    );
    p.library = vec![card("Thespian's Stage"); 4];
    let mut deck = p.library.clone();
    for n in [
        "Dark Depths",
        "Crop Rotation",
        "Vampire Hexmage",
        "Dark Ritual",
    ] {
        deck.extend(vec![card(n); 4]);
    }
    p.deck_plan = DeckPlan::read(deck.iter(), Setting::Auto);
    let mut g = game(p, player(&[], &[]));
    main_phase_with_limit(&mut g, AiPolicy::default(), 10).unwrap();
    assert!(has(&g, One, "Marit Lage"));
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Crop Rotation")
    );
}

#[test]
fn blood_moon_changes_both_players_nonbasics_and_restores_their_abilities_when_it_leaves() {
    use forge_native::mana::Color;
    let mut g = game(
        player(&["Island", "Wasteland"], &["Dark Depths"]),
        player(&["Glacial Fortress", "Blood Moon"], &[]),
    );
    let wasteland = object(&g, One, "Wasteland");
    let is_red_land = |card: &Card| {
        card.has_type("Mountain")
            && !card.has_type("Basic")
            && card.mana_production().unwrap().colors == 1 << Color::Red as u8
    };
    assert!(is_red_land(&g.player(One).battlefield[1].card));
    assert!(is_red_land(&g.player(Two).battlefield[0].card));
    assert!(!g.player(One).battlefield[0].card.has_type("Mountain"));
    assert!(
        g.activate_permanent_ability(
            wasteland,
            Action::DestroyLand(object(&g, Two, "Glacial Fortress"))
        )
        .is_err()
    );
    g.play_land(0).unwrap();
    let depths = g.player(One).battlefield.last().unwrap();
    assert!(
        is_red_land(&depths.card)
            && depths.card.has_type("Snow")
            && depths.card.has_type("Legendary")
    );
    assert_eq!((depths.ice_counters, g.stack_size()), (0, 0));
    let moon = object(&g, Two, "Blood Moon");
    g.move_from_battlefield(Two, moon.id, Destination::Hand)
        .unwrap();
    assert!(g.player(One).battlefield[1].card.destroy_land.is_some());
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert!(has(&g, One, "Marit Lage"));
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Dark Depths" && !c.has_type("Mountain"))
    );
}
#[test]
fn a_land_copy_on_the_stack_copies_printed_characteristics_through_blood_moon() {
    let mut g = game(
        player(&["Thespian's Stage", "Island", "Island"], &[]),
        player(&["Glacial Fortress"], &["Blood Moon"]),
    );
    let stage = object(&g, One, "Thespian's Stage");
    g.activate_permanent_ability(stage, Action::CopyLand(object(&g, Two, "Glacial Fortress")))
        .unwrap();
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g.resolve_top().unwrap();
    let copied = &g.player(One).battlefield[0];
    assert_eq!(copied.card.name, "Glacial Fortress");
    assert!(copied.card.has_type("Mountain") && copied.card.copy_land_cost.is_none());
    let moon = object(&g, Two, "Blood Moon");
    g.move_from_battlefield(Two, moon.id, Destination::Hand)
        .unwrap();
    let copied = &g.player(One).battlefield[0];
    assert!(!copied.card.has_type("Mountain"));
    assert_eq!(copied.card.copy_land_cost, Some(2));
    g.move_from_battlefield(One, stage.id, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Thespian's Stage");
}

#[test]
fn chosen_mana_color_survives_ability_loss_and_is_chosen_again_after_changing_zones() {
    use forge_native::game::{card_identity::PlayerZone, cast_restriction::EntryChoice};
    use forge_native::mana::Color;

    let mut g = game(player(&[], &["Cliffgate"]), Player::default());
    let play = |g: &mut Game, color| {
        g.with_entry_choices(&[(One, EntryChoice::Color(color))], |g| g.play_land(0))
    };
    assert!(play(&mut g, Color::Red).is_err());
    assert!(g.player(One).battlefield.is_empty());
    play(&mut g, Color::Blue).unwrap();
    let land = object(&g, One, "Cliffgate");
    let colors = |g: &Game, land: PermanentRef| {
        g.player(land.controller)
            .battlefield
            .iter()
            .find(|b| b.id == land.id)
            .unwrap()
            .card
            .mana_production()
            .unwrap()
            .colors
    };
    assert_eq!(colors(&g, land), 8 | 2);
    assert!(g.player(One).battlefield[0].tapped);

    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Blood Moon"));
    let moon = object(&g, Two, "Blood Moon");
    assert_eq!(colors(&g, land), 8);

    let mut suppressed = g.clone();
    suppressed
        .move_from_battlefield(One, land.id, Destination::Hand)
        .unwrap();
    let reenter = |g: &mut Game| g.put_from_hand_onto_battlefield(One, 0);
    assert!(
        suppressed
            .with_entry_choices(&[(One, EntryChoice::Color(Color::Green))], reenter)
            .is_err()
    );
    reenter(&mut suppressed).unwrap();
    assert!(!suppressed.player(One).battlefield[0].tapped);
    suppressed
        .move_from_battlefield(Two, moon.id, Destination::Hand)
        .unwrap();
    assert_eq!(
        colors(&suppressed, object(&suppressed, One, "Cliffgate")),
        8
    );

    g.move_from_battlefield(Two, moon.id, Destination::Hand)
        .unwrap();
    assert_eq!(colors(&g, land), 8 | 2);
    g.move_from_battlefield(One, land.id, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand[0].mana_production().unwrap().colors, 8);
    g.with_entry_choices(&[(One, EntryChoice::Color(Color::Green))], |g| {
        g.put_from_hand_onto_battlefield(One, 0)
    })
    .unwrap();
    assert_eq!(colors(&g, object(&g, One, "Cliffgate")), 8 | 16);
}

#[test]
fn sunken_citadel_supplies_two_mana_only_for_a_land_ability_and_its_choice_is_not_copied() {
    use forge_native::game::card_identity::PlayerZone;

    let mut g = game(
        player(&["Sunken Citadel"], &["Grizzly Bears"]),
        Player::default(),
    );
    let citadel = object(&g, One, "Sunken Citadel");
    let g_mana: Vec<_> = g.player(One).battlefield[0]
        .card
        .mana_abilities()
        .map(|mana| (mana.colors, mana.amount))
        .collect();
    assert_eq!(g_mana, [(16, 1), (16, 2)]);
    assert!(g.cast_main(0, Target::None).is_err());
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Thespian's Stage"));
    let stage = object(&g, One, "Thespian's Stage");
    g.activate_permanent_ability(stage, Action::CopyLand(citadel))
        .unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.resolve_top().unwrap();
    let copied = &g.player(One).battlefield[1].card;
    assert_eq!(copied.name, "Sunken Citadel");
    assert!(copied.mana_abilities().next().is_none());
}

#[test]
fn temple_chooses_mana_color_and_enters_untapped_after_revealing_or_controlling_a_dragon() {
    use forge_native::{game::cast_restriction::EntryChoice, mana::Color};

    for (control, reveal) in [(false, false), (true, false), (false, true)] {
        let board: &[_] = if control { &["Shivan Dragon"] } else { &[] };
        let hand: &[_] = if reveal {
            &["Temple of the Dragon Queen", "Shivan Dragon"]
        } else {
            &["Temple of the Dragon Queen"]
        };
        let mut g = game(player(board, hand), Player::default());
        let dragon = if reveal {
            g.player(One).hand[1].game_id
        } else {
            None
        };
        g.with_entry_choices(
            &[
                (One, EntryChoice::Color(Color::Green)),
                (One, EntryChoice::Reveal(dragon)),
            ],
            |g| g.play_land(0),
        )
        .unwrap();
        let land = g.player(One).battlefield.last().unwrap();
        assert_eq!(land.tapped, !(control || reveal));
        assert_eq!(land.card.mana_production().unwrap().colors, 16);
        if reveal {
            assert_eq!(g.player(One).hand[0].seen_in_hand_by, Some((Two, g.turn)));
        }
    }
}

#[test]
fn clone_uses_the_current_battlefield_and_can_copy_a_creature_with_shroud() {
    let mut g = game(
        player(&["Forest"], &["Clone", "Clone"]),
        player(&["Simic Sky Swallower"], &[]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    assert!(g.resolve_clone(Some(object(&g, One, "Forest"))).is_err());
    g.resolve_clone(Some(object(&g, Two, "Simic Sky Swallower")))
        .unwrap();
    let copy = &g.player(One).battlefield[1];
    assert_eq!(copy.card.name, "Simic Sky Swallower");
    assert!(copy.card.keywords.shroud && copy.summoning_sick);
    let id = copy.id;
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    assert!(g.player(One).hand.iter().all(|c| c.name == "Clone"));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_clone(None).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Clone");
}
#[test]
fn copying_an_animated_forest_preserves_its_basic_land_characteristics_after_animation_ends() {
    use forge_native::mana::Color;
    let mut g = game(
        player(&["Life and Limb"], &["Forest", "Clone"]),
        player(&[], &[]),
    );
    g.play_land(0).unwrap();
    let forest = &g.player(One).battlefield[1];
    assert_eq!(forest.power_toughness(), Some((1, 1)));
    assert!(forest.card.has_type("Saproling") && forest.summoning_sick);
    assert_eq!(
        forest.card.mana_production().unwrap().colors,
        1 << Color::Green as u8
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_clone(Some(object(&g, One, "Forest"))).unwrap();
    let clone = &g.player(One).battlefield[2];
    assert_eq!(clone.card.name, "Forest");
    assert!(clone.card.has_type("Basic") && clone.card.has_type("Creature"));
    let cid = clone.id;
    let limb = object(&g, One, "Life and Limb");
    g.move_from_battlefield(One, limb.id, Destination::Exile)
        .unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .all(|b| b.card.name == "Forest"
                && b.power_toughness().is_none()
                && !b.card.has_type("Saproling"))
    );
    g.move_from_battlefield(One, cid, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Clone");
}
#[test]
fn fading_removes_one_per_upkeep_and_sacrifices_on_the_following_empty_upkeep() {
    let mut g = game(player(&[], &["Skyshroud Ridgeback"]), player(&[], &[]));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].fade_counters, 2);
    for remaining in [Some(1), Some(0), None] {
        loop {
            g.advance().unwrap();
            if g.active == One && g.phase == Phase::Upkeep {
                break;
            }
        }
        assert_eq!(g.stack_size(), 1);
        g.resolve_top().unwrap();
        assert_eq!(
            g.player(One).battlefield.first().map(|b| b.fade_counters),
            remaining
        );
    }
    assert_eq!(g.player(One).graveyard[0].name, "Skyshroud Ridgeback");
}
#[test]
fn parallax_returns_only_cards_exiled_by_that_visit_and_creatures_enter_together() {
    let mut g = game(
        player(&["Impassioned Orator"], &["Parallax Wave"]),
        player(&["Grizzly Bears", "Serra Angel", "Blastoderm"], &[]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let wave = object(&g, One, "Parallax Wave");
    assert!(
        g.activate_fade_exile(wave, object(&g, Two, "Blastoderm"))
            .is_err()
    );
    for name in ["Grizzly Bears", "Serra Angel"] {
        g.activate_fade_exile(wave, object(&g, Two, name)).unwrap();
        g.resolve_top().unwrap();
    }
    assert_eq!(g.player(One).battlefield[1].fade_counters, 3);
    g.activate_fade_exile(wave, object(&g, One, "Impassioned Orator"))
        .unwrap();
    g.resolve_top().unwrap();
    g.move_from_battlefield(One, wave.id, Destination::Hand)
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(
        (g.player(One).exile.len(), g.player(Two).exile.len()),
        (1, 2)
    );
    g.resolve_top().unwrap();
    assert_eq!(
        (
            g.player(One).battlefield.len(),
            g.player(Two).battlefield.len()
        ),
        (1, 3)
    );
    assert!(g.player(One).exile.is_empty() && g.player(Two).exile.is_empty());
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let second = object(&g, One, "Parallax Wave");
    g.activate_fade_exile(second, object(&g, Two, "Serra Angel"))
        .unwrap();
    g.move_from_battlefield(One, second.id, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).exile[0].name, "Serra Angel");
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let third = object(&g, One, "Parallax Wave");
    g.move_from_battlefield(One, third.id, Destination::Graveyard)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).exile.len(), 1);
}
#[test]
fn fading_uses_counter_replacements_and_tide_can_exile_a_noncreature_land() {
    let mut g = game(
        player(&["Doubling Season"], &["Parallax Tide"]),
        player(&["Swamp"], &[]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let tide = object(&g, One, "Parallax Tide");
    assert_eq!(g.player(One).battlefield[1].fade_counters, 10);
    g.activate_fade_exile(tide, object(&g, Two, "Swamp"))
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(Two).battlefield.is_empty());
    g.move_from_battlefield(One, tide.id, Destination::Exile)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(has(&g, Two, "Swamp"));
}

#[test]
fn the_tutor_plan_pays_its_chosen_sacrifice_and_keeps_the_search_choice_on_the_spell() {
    let mut p = player(
        &["Forest", "Thespian's Stage", "Dark Depths"],
        &["Crop Rotation"],
    );
    p.library = vec![card("Swamp"), card("Urborg, Tomb of Yawgmoth")];
    let mut g = game(p, Player::default());
    let board = &g.player(One).battlefield;
    let forest = board[0].card.game_id.unwrap();
    let urborg = g.player(One).library.last().unwrap().game_id.unwrap();
    let swamp = g.player(One).library[0].game_id.unwrap();
    assert!(
        g.cast_with_land_search_plan(One, CastFrom::Hand(0), swamp, urborg)
            .is_err()
    );
    assert!(
        g.cast_with_land_search_plan(One, CastFrom::Hand(0), forest, forest)
            .is_err()
    );
    assert_eq!(g.player(One).hand.len(), 1);
    g.cast_with_land_search_plan(One, CastFrom::Hand(0), forest, urborg)
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].game_id, Some(forest));
    let mut changed = g.simulation_copy(forge_native::game::SimulationKind::Standard, true);
    let mut override_choice = g.clone();
    override_choice.resolve_land_tutor(Some(1)).unwrap();
    assert!(has(&override_choice, One, "Swamp"));
    changed.mill(One, 1);
    changed.resolve_stack().unwrap();
    assert!(has(&changed, One, "Swamp"));
    g.resolve_stack().unwrap();
    assert!(has(&g, One, "Urborg, Tomb of Yawgmoth"));
    g.activate_permanent_ability(
        object(&g, One, "Thespian's Stage"),
        Action::CopyLand(object(&g, One, "Dark Depths")),
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert!(has(&g, One, "Marit Lage"));
}

#[test]
fn dust_bowl_reserves_its_tap_and_allows_the_sacrificed_forest_to_pay_mana() {
    let mut g = game(
        player(
            &["Dust Bowl", "Forest", "Forest", "Forest", "Grizzly Bears"],
            &[],
        ),
        player(&["Tranquil Cove", "Forest"], &[]),
    );
    let bowl = object(&g, One, "Dust Bowl");
    let forest = object(&g, One, "Forest");
    let cove = object(&g, Two, "Tranquil Cove");
    assert!(
        g.destroy_land_sacrificing(bowl, cove, object(&g, One, "Grizzly Bears").id)
            .is_err()
    );
    assert!(
        g.destroy_land_sacrificing(bowl, object(&g, Two, "Forest"), forest.id)
            .is_err()
    );
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    let mut own = g.clone();
    own.destroy_land_sacrificing(bowl, cove, bowl.id).unwrap();
    assert_eq!(own.player(One).graveyard[0].name, "Dust Bowl");
    own.resolve_stack().unwrap();
    assert!(!has(&own, Two, "Tranquil Cove"));
    g.destroy_land_sacrificing(bowl, cove, forest.id).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Forest");
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        3
    );
    assert!(has(&g, Two, "Tranquil Cove"));
    let mut fizzle = g.clone();
    fizzle
        .move_from_battlefield(Two, cove.id, Destination::Hand)
        .unwrap();
    fizzle.put_from_hand_onto_battlefield(Two, 0).unwrap();
    fizzle.resolve_stack().unwrap();
    assert!(has(&fizzle, Two, "Tranquil Cove"));
    g.resolve_stack().unwrap();
    assert!(!has(&g, Two, "Tranquil Cove"));
    assert!(has(&g, One, "Dust Bowl"));
}

#[test]
fn tectonic_edge_checks_opposing_land_count_only_when_activated() {
    let mut g = game(
        player(&["Tectonic Edge", "Forest"], &[]),
        player(&["Tranquil Cove", "Forest", "Forest"], &["Forest"]),
    );
    let edge = object(&g, One, "Tectonic Edge");
    let cove = object(&g, Two, "Tranquil Cove");
    let action = Action::DestroyLand(cove);
    assert!(g.activate_permanent_ability(edge, action).is_err());
    assert!(has(&g, One, "Tectonic Edge"));
    g.put_from_hand_onto_battlefield(Two, 0).unwrap();
    assert!(
        g.destroy_land_sacrificing(edge, cove, object(&g, One, "Forest").id)
            .is_err()
    );
    g.activate_permanent_ability(edge, action).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Tectonic Edge");
    assert!(g.player(One).battlefield[0].tapped);
    g.move_from_battlefield(Two, object(&g, Two, "Forest").id, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(!has(&g, Two, "Tranquil Cove"));
}

#[test]
fn land_removal_tracks_the_last_opposing_land_drop_through_turn_changes() {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    let own = player(
        &[
            "Dust Bowl",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
        ],
        &["Forest"],
    );
    let other = player(&["Tranquil Cove", "Forest"], &["Forest"]);
    let mut g = Game::with_starting_player([own, other], Two);
    g.phase = Phase::Main1;
    let bowl = object(&g, One, "Dust Bowl");
    let cove = object(&g, Two, "Tranquil Cove");
    let mut missed = g.clone();
    g.play_land(0).unwrap();
    for branch in [&mut missed, &mut g] {
        while branch.active != One || branch.phase != Phase::Main1 {
            branch.advance().unwrap();
        }
    }
    assert_eq!(
        missed.land_removal_target(bowl, Default::default()),
        Some(cove)
    );
    let Some(PriorityPlay::Land(index)) =
        choose_priority_play(&mut missed, One, AiPolicy::default())
    else {
        panic!("expected the AI to make its available land drop");
    };
    missed.play_land(index).unwrap();
    assert_eq!(
        choose_priority_play(&mut missed, One, AiPolicy::default()),
        Some(PriorityPlay::PermanentAbility {
            source: bowl,
            action: Action::DestroyLand(cove)
        })
    );
    assert_eq!(g.land_removal_target(bowl, Default::default()), None);
    let no_lock =
        forge_native::ai_profile::Profile::parse("STRIPMINE_MAX_LANDS_TO_ATTEMPT_MANALOCKING=0")
            .unwrap()
            .policy(AiPolicy::default())
            .land_removal;
    assert_eq!(missed.land_removal_target(bowl, no_lock), None);
}
