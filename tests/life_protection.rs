use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        SpellMana, Target,
        card_identity::PlayerZone,
        land_entry_sacrifice::LandEntryChoice,
    },
};
use std::sync::OnceLock;
fn card(name: &str) -> Card<'static> {
    static C: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        C.get_or_init(|| Catalog::installed().unwrap())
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
    p.library = vec![card("Plains"); 4];
    p
}
#[test]
fn protection_phases_all_permanents_and_freezes_life_until_the_controllers_next_turn() {
    let p = player(
        &["Plains", "Plains", "Plains", "Grizzly Bears", "Sol Ring"],
        &["Teferi's Protection", "Gitaxian Probe"],
    );
    let q = player(&["Mountain"], &["Lightning Bolt"]);
    let mut g = Game::with_starting_player([p, q], Two);
    g.phase = Phase::Main2;
    let ids: Vec<_> = g.player(One).battlefield.iter().map(|b| b.id).collect();
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).protected_until_next_turn);
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.left_battlefield_this_turn().count(), 0);
    assert_eq!(g.player(One).exile[0].name, "Teferi's Protection");
    assert!(
        g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
            .is_err()
    );
    g.set_life_total(One, 45);
    g.set_life_total(One, 8);
    assert_eq!(g.player(One).life, 20);
    while g.active == Two {
        g.advance().unwrap();
    }
    assert!(!g.player(One).protected_until_next_turn);
    assert_eq!(
        ids,
        g.player(One)
            .battlefield
            .iter()
            .map(|b| b.id)
            .collect::<Vec<_>>()
    );
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.set_life_total(One, 8);
    assert_eq!(g.player(One).life, 8);
}
#[test]
fn the_emperion_keeps_damage_from_changing_life_and_stops_phyrexian_life_payments() {
    let p = player(&["Platinum Emperion", "Island"], &["Gitaxian Probe"]);
    let q = player(&["Mountain", "Plains"], &["Lightning Helix"]);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 23));
    let cast = |g: &mut Game, shards: &str| {
        g.cast_paying_phyrexian(
            One,
            CastFrom::Hand(0),
            Target::Player(Two),
            0,
            SpellMana::Printed,
            shards.parse().unwrap(),
        )
    };
    assert!(cast(&mut g, "UP").is_err());
    let mut paid_mana = g.clone();
    cast(&mut paid_mana, "0").unwrap();
    assert_eq!(paid_mana.player(One).life, 20);
    let id = g.player(One).battlefield[0].id;
    g.move_from_battlefield(One, id, Destination::Exile)
        .unwrap();
    cast(&mut g, "UP").unwrap();
    assert_eq!(g.player(One).life, 18);
}
#[test]
fn heuristic_can_save_its_board_from_a_sweeper() {
    let p = player(&["Plains", "Plains", "Plains", "Plains"], &["Wrath of God"]);
    let q = player(
        &["Plains", "Plains", "Plains", "Grizzly Bears"],
        &["Teferi's Protection"],
    );
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(Two).exile[0].name, "Teferi's Protection");
    assert!(g.player(Two).battlefield.is_empty());
    assert!(g.player(Two).graveyard.is_empty());
}
#[test]
fn fetch_lands_sacrifice_as_a_cost_and_search_for_a_tapped_basic_on_resolution() {
    for name in ["Evolving Wilds", "Terramorphic Expanse"] {
        let p = player(&[name], &[]);
        let q = player(&["Island"], &["Stifle"]);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.add_card_to_zone(One, PlayerZone::Library, card("Azorius Guildgate"));
        let id = g.player(One).battlefield[0].id;
        g.activate_basic_land_search(One, id).unwrap();
        assert_eq!(g.player(One).graveyard[0].name, name);
        assert!(g.resolve_basic_land_search(Some(4)).is_err());
        let mut stifled = g.clone();
        let top = stifled.abilities_on_stack().last().unwrap().id;
        stifled
            .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)
            .unwrap();
        stifled.resolve_stack().unwrap();
        assert!(stifled.player(One).battlefield.is_empty());
        g.resolve_basic_land_search(Some(0)).unwrap();
        assert_eq!(g.player(One).battlefield[0].card.name, "Plains");
        assert!(g.player(One).battlefield[0].tapped);
    }
}

#[test]
fn capenna_fetch_lands_put_their_sacrifice_and_search_on_the_stack_separately() {
    for (name, land) in [
        ("Brokers Hideout", "Plains"),
        ("Cabaretti Courtyard", "Mountain"),
        ("Maestros Theater", "Island"),
        ("Obscura Storefront", "Swamp"),
        ("Riveteers Overlook", "Forest"),
    ] {
        let mut p = player(&[], &[name]);
        p.library = [land, "Wastes"].map(card).into();
        let mut g = Game::new([p, player(&["Island"], &["Stifle"])]);
        g.phase = Phase::Main1;
        g.play_land(0).unwrap();
        let source = g.player(One).battlefield[0].id;
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(One).graveyard.is_empty());
        assert!(g.resolve_basic_land_search(Some(1)).is_err());

        let stifle = |g: &mut Game| {
            let ability = g.abilities_on_stack().next_back().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)
                .unwrap();
            g.resolve_stack().unwrap();
        };
        let mut stopped = g.clone();
        stifle(&mut stopped);
        assert_eq!(stopped.player(One).battlefield[0].card.name, name);

        let mut moved = g.clone();
        moved
            .move_from_battlefield(One, source, Destination::Hand)
            .unwrap();
        moved.resolve_top().unwrap();
        assert_eq!(moved.stack_size(), 0);
        assert_eq!(moved.player(One).life, 20);

        g.resolve_top().unwrap();
        assert_eq!(g.stack_size(), 1);
        assert_eq!(g.player(One).graveyard[0].name, name);
        assert_eq!(g.player(One).life, 20);
        assert!(g.resolve_basic_land_search(Some(0)).is_err());

        let mut stopped = g.clone();
        stifle(&mut stopped);
        assert!(stopped.player(One).battlefield.is_empty());
        assert_eq!(stopped.player(One).life, 20);
        let mut failed_to_find = g.clone();
        failed_to_find.resolve_basic_land_search(None).unwrap();
        assert_eq!(failed_to_find.player(One).library.len(), 2);
        assert_eq!(failed_to_find.player(One).life, 21);

        g.resolve_basic_land_search(Some(1)).unwrap();
        assert_eq!(g.player(One).battlefield[0].card.name, land);
        assert!(g.player(One).battlefield[0].tapped);
        assert_eq!(g.player(One).life, 21);
    }
}

#[test]
fn entering_lands_allow_a_mana_payment_or_a_voluntary_sacrifice() {
    let mut g = Game::new([player(&["Island"], &["Archway Commons"]), Player::default()]);
    g.phase = Phase::Main1;
    g.play_land(0).unwrap();
    assert!(g.player(One).battlefield[1].tapped);
    assert!(!g.player(One).battlefield[0].tapped);
    let mut decline = g.clone();
    decline
        .resolve_land_entry_sacrifice(LandEntryChoice::Decline)
        .unwrap();
    assert_eq!(decline.player(One).graveyard[0].name, "Archway Commons");
    assert!(!decline.player(One).battlefield[0].tapped);
    g.resolve_land_entry_sacrifice(LandEntryChoice::PayMana)
        .unwrap();
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
}

#[test]
fn land_entry_permanent_payments_apply_tap_and_return_requirements() {
    for (name, may_tap_creature) in [("Command Bridge", true), ("Public Thoroughfare", false)] {
        let mut g = Game::new([
            player(&["Island"], &[name, "Grizzly Bears"]),
            Player::default(),
        ]);
        g.phase = Phase::Main1;
        g.put_from_hand_onto_battlefield(One, 1).unwrap();
        g.play_land(0).unwrap();
        let creature = &g.player(One).battlefield[1];
        assert!(creature.summoning_sick);
        let tapped = g.resolve_land_entry_sacrifice(LandEntryChoice::UsePermanent(creature.id));
        if may_tap_creature {
            tapped.unwrap();
            assert!(g.player(One).battlefield[1].tapped);
        } else {
            assert!(tapped.is_err());
            assert_eq!(g.stack_size(), 1);
            let island = g.player(One).battlefield[0].id;
            g.resolve_land_entry_sacrifice(LandEntryChoice::UsePermanent(island))
                .unwrap();
            assert!(g.player(One).battlefield[0].tapped);
        }
        assert_eq!(g.player(One).battlefield.len(), 3);
    }
    for (name, returns_tapped) in [("Karoo", false), ("Rith's Grove", true)] {
        let mut p = player(&["Plains", "Plains"], &[name]);
        p.battlefield[0].tapped = true;
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.play_land(0).unwrap();
        let first = g.player(One).battlefield[0].id;
        let use_first = g.resolve_land_entry_sacrifice(LandEntryChoice::UsePermanent(first));
        if returns_tapped {
            use_first.unwrap();
            assert_ne!(g.player(One).battlefield[0].id, first);
        } else {
            assert!(use_first.is_err());
            let second = g.player(One).battlefield[1].id;
            g.resolve_land_entry_sacrifice(LandEntryChoice::UsePermanent(second))
                .unwrap();
            assert_eq!(g.player(One).battlefield[0].id, first);
        }
        assert_eq!(g.player(One).hand[0].name, "Plains");
    }
}

#[test]
fn lotus_field_sacrifices_two_distinct_lands_together_or_as_many_as_available() {
    let mut g = Game::new([
        player(
            &["Titania, Voice of Gaea", "Forest", "Plains"],
            &["Lotus Field"],
        ),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    g.play_land(0).unwrap();
    let board = &g.player(One).battlefield;
    let [first, second] = [board[1].id, board[2].id];
    assert!(
        g.resolve_land_entry_sacrifice(LandEntryChoice::SacrificeLands(&[first, first]))
            .is_err()
    );
    assert!(
        g.resolve_land_entry_sacrifice(LandEntryChoice::SacrificeLands(&[first]))
            .is_err()
    );
    assert_eq!(g.player(One).battlefield.len(), 4);
    g.resolve_land_entry_sacrifice(LandEntryChoice::SacrificeLands(&[first, second]))
        .unwrap();
    assert_eq!(g.player(One).graveyard.len(), 2);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 22);

    let mut g = Game::new([player(&[], &["Lotus Field"]), Player::default()]);
    g.phase = Phase::Main1;
    g.play_land(0).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(One).graveyard[0].name, "Lotus Field");
}

#[test]
fn panorama_and_landscape_search_any_of_their_three_basic_types() {
    for (name, types, fee) in [
        ("Bant Panorama", ["Forest", "Plains", "Island"], true),
        (
            "Bountiful Landscape",
            ["Forest", "Island", "Mountain"],
            false,
        ),
    ] {
        let mut p = player(&[name, "Forest"], &[]);
        p.library = types
            .into_iter()
            .chain(["Wastes", "Tropical Island"])
            .map(card)
            .collect();
        let mut g = Game::new([p, Player::default()]);
        let id = g.player(One).battlefield[0].id;
        g.activate_basic_land_search(One, id).unwrap();
        assert_eq!(g.player(One).graveyard[0].name, name);
        assert_eq!(g.player(One).battlefield[0].tapped, fee);
        assert!(g.resolve_basic_land_search(Some(0)).is_err());
        assert!(g.resolve_basic_land_search(Some(1)).is_err());
        for (i, expected) in types.into_iter().rev().enumerate() {
            let mut found = g.clone();
            found.resolve_basic_land_search(Some(i + 2)).unwrap();
            let land = &found.player(One).battlefield[1];
            assert_eq!(land.card.name, expected);
            assert!(land.tapped);
        }
    }
}

#[test]
fn urzas_cave_can_find_a_nonbasic_land_but_cannot_pay_for_its_own_search() {
    let mut p = player(&["Urza's Cave", "Forest", "Island"], &[]);
    p.library = ["Tropical Island", "Grizzly Bears"].map(card).into();
    let mut g = Game::new([p, Player::default()]);
    let id = g.player(One).battlefield[0].id;
    assert!(g.activate_basic_land_search(One, id).is_err());
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Swamp"));
    g.activate_basic_land_search(One, id).unwrap();
    assert!(g.resolve_basic_land_search(Some(0)).is_err());
    g.resolve_basic_land_search(Some(1)).unwrap();
    let land = &g.player(One).battlefield[3];
    assert_eq!(land.card.name, "Tropical Island");
    assert!(land.tapped);
}

#[test]
fn verge_finds_distinct_cards_and_landscape_requires_a_shared_type() {
    for (name, library, choices) in [
        (
            "Krosan Verge",
            ["Forest", "Savannah", "Wastes"],
            [Some(2), Some(1)],
        ),
        (
            "Myriad Landscape",
            ["Forest", "Forest", "Plains"],
            [Some(2), Some(1)],
        ),
    ] {
        let mut p = player(&[name, "Island", "Island"], &[]);
        p.library = library.map(card).into();
        let mut game = Game::new([p, Player::default()]);
        let id = game.player(One).battlefield[0].id;
        game.activate_basic_land_search(One, id).unwrap();
        assert!(game.resolve_fetch_land_choices([Some(1), Some(1)]).is_err());
        assert!(game.resolve_fetch_land_choices([Some(2), Some(0)]).is_err());
        assert_eq!(game.stack_size(), 1);
        assert_eq!(game.player(One).library.len(), 3);

        let mut one = game.clone();
        one.resolve_fetch_land_choices([None, Some(1)]).unwrap();
        assert_eq!(one.player(One).library.len(), 2);

        let mut auto = game.clone();
        auto.resolve_top().unwrap();
        game.resolve_fetch_land_choices(choices).unwrap();
        for resolved in [&auto, &game] {
            let p = resolved.player(One);
            assert_eq!(p.library[0].name, library[2]);
            assert_eq!(p.graveyard[0].name, name);
            assert_eq!(p.battlefield.len(), 4);
            for (land, expected) in p.battlefield[2..].iter().zip(library) {
                assert_eq!(land.card.name, expected);
                assert!(land.tapped);
            }
        }
    }
}

#[test]
fn turbulent_lands_count_only_lands_controlled_by_opponents() {
    for (opposing, allied, tapped) in [(7, false, true), (8, false, false), (8, true, true)] {
        let p = player(&["Plains"], &["Turbulent Crater"]);
        let q = player(&["Island"; 4], &[]);
        let r = player(&vec!["Mountain"; opposing - 4], &[]);
        let teams = [Some(0), Some(1), Some(if allied { 0 } else { 2 })];
        let mut g = Game::before_table_play(vec![p, q, r], One, &teams).unwrap();
        g.phase = Phase::Main1;
        g.play_land(0).unwrap();
        let land = &g.player(One).battlefield[1];
        assert_eq!(land.tapped, tapped);
        assert_eq!(land.card.mana_ability.unwrap().colors, 4 | 8);
    }
}

#[test]
fn each_life_payment_fetch_finds_both_printed_types_and_rejects_an_unrelated_land() {
    for (name, a, b) in [
        ("Flooded Strand", "Plains", "Island"),
        ("Polluted Delta", "Island", "Swamp"),
        ("Bloodstained Mire", "Swamp", "Mountain"),
        ("Wooded Foothills", "Mountain", "Forest"),
        ("Windswept Heath", "Forest", "Plains"),
        ("Marsh Flats", "Plains", "Swamp"),
        ("Scalding Tarn", "Island", "Mountain"),
        ("Verdant Catacombs", "Swamp", "Forest"),
        ("Arid Mesa", "Mountain", "Plains"),
        ("Misty Rainforest", "Forest", "Island"),
    ] {
        let mut p = player(&[name], &[]);
        p.library = ["Wastes", a, b].map(card).into();
        let mut g = Game::new([p, Player::default()]);
        let id = g.player(One).battlefield[0].id;
        g.activate_basic_land_search(One, id).unwrap();
        assert_eq!(g.player(One).life, 19);
        assert_eq!(g.player(One).graveyard[0].name, name);
        assert!(g.resolve_basic_land_search(Some(2)).is_err());
        assert_eq!(g.stack_size(), 1);
        for (depth, expected) in [b, a].into_iter().enumerate() {
            let mut found = g.clone();
            found.resolve_basic_land_search(Some(depth)).unwrap();
            let land = &found.player(One).battlefield[0];
            assert_eq!(land.card.name, expected);
            assert!(!land.tapped);
        }
        g.resolve_basic_land_search(None).unwrap();
        assert_eq!(g.player(One).library.len(), 3);
    }
}

#[test]
fn fetch_costs_survive_stifle_and_nonbasic_lands_obey_their_own_entry_rules() {
    let mut p = player(&["Flooded Strand"], &[]);
    p.library = vec![card("Tundra"), card("Sejiri Refuge")];
    let mut g = Game::new([p, player(&["Island"], &["Stifle"])]);
    let id = g.player(One).battlefield[0].id;
    g.activate_basic_land_search(One, id).unwrap();
    let mut stopped = g.clone();
    let ability = stopped.abilities_on_stack().next_back().unwrap().id;
    stopped
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)
        .unwrap();
    stopped.resolve_stack().unwrap();
    assert_eq!(stopped.player(One).life, 19);
    assert!(stopped.player(One).battlefield.is_empty());
    assert!(g.resolve_basic_land_search(Some(0)).is_err());
    g.resolve_basic_land_search(Some(1)).unwrap();
    assert_eq!(g.player(One).battlefield[0].card.name, "Tundra");
    let mut p = player(&["Flooded Strand"], &[]);
    p.library = vec![card("Glacial Floodplain")];
    let mut g = Game::new([p, Player::default()]);
    g.activate_basic_land_search(One, g.player(One).battlefield[0].id)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    let mut p = player(&["Flooded Strand", "Platinum Emperion"], &[]);
    p.life = 7;
    let mut frozen = Game::new([p, Player::default()]);
    assert!(
        frozen
            .activate_basic_land_search(One, frozen.player(One).battlefield[0].id)
            .is_err()
    );
    assert_eq!(frozen.player(One).battlefield.len(), 2);
    let mut p = player(&["Flooded Strand"], &[]);
    p.life = 1;
    let mut last = Game::new([p, Player::default()]);
    last.activate_basic_land_search(One, last.player(One).battlefield[0].id)
        .unwrap();
    assert_eq!(last.outcome, forge_native::game::Outcome::Win(Two));
}

#[test]
fn gitaxian_probe_is_a_private_look_and_the_ai_respects_its_mana_payment_instruction() {
    use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
    let p = player(&[], &["Gitaxian Probe"]);
    let q = player(&[], &["Hill Giant", "Island"]);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    assert!(!matches!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::Cast(CastFrom::Hand(0), _))
    ));
    g.cast_paying_phyrexian(
        One,
        CastFrom::Hand(0),
        Target::Player(Two),
        0,
        SpellMana::Printed,
        "UP".parse().unwrap(),
    )
    .unwrap();
    assert_eq!(g.player(One).life, 18);
    g.resolve_stack().unwrap();
    assert!(
        g.player(Two)
            .hand
            .iter()
            .all(|c| c.seen_in_hand_by == Some((One, g.turn)))
    );
    assert_eq!(g.player(One).hand[0].name, "Plains");
}

#[test]
fn confluence_uses_life_for_colored_mana_and_preserves_a_free_source_preference() {
    use forge_native::mana::Color;
    let mut game = Game::new([
        player(
            &["Mana Confluence", "Mountain"],
            &["Lightning Bolt", "Shock"],
        ),
        Player::default(),
    ]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::Player(Two)).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 20);
    assert!(!game.player(One).battlefield[0].tapped);
    game.cast_main(0, Target::Player(Two)).unwrap();
    game.resolve_top().unwrap();
    assert_eq!((game.player(One).life, game.player(Two).life), (19, 15));
    let mut frozen = Game::new([
        player(
            &["Platinum Emperion", "Mana Confluence"],
            &["Lightning Bolt"],
        ),
        Player::default(),
    ]);
    frozen.phase = Phase::Main1;
    let mana = frozen.player(One).battlefield[1].id;
    assert!(frozen.activate_mana(One, mana, Color::Red, None).is_err());
    assert!(frozen.cast_main(0, Target::Player(Two)).is_err());
    assert!(!frozen.player(One).battlefield[1].tapped);
}

#[test]
fn automatic_payment_reserves_life_for_both_a_phyrexian_symbol_and_a_mana_source() {
    let mut p = player(&["Plains", "Mana Confluence"], &["Dismember"]);
    p.life = 2;
    let q = player(&["Grizzly Bears"], &[]);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let target = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    assert!(g.cast_main(0, target).is_err());
    assert_eq!(g.player(One).life, 2);
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    let mut p = player(&["Plains", "Mana Confluence"], &["Dismember"]);
    p.life = 4;
    let mut g = Game::new([p, player(&["Grizzly Bears"], &[])]);
    g.phase = Phase::Main1;
    g.cast_main(0, target).unwrap();
    assert_eq!(g.player(One).life, 1);
    g.resolve_top().unwrap();
    assert!(g.player(Two).battlefield.is_empty());
}

#[test]
fn channel_leaves_life_available_to_activate_a_required_colored_source() {
    let mut p = player(
        &["Forest", "Forest", "Mana Confluence", "Platinum Angel"],
        &["Channel", "Grizzly Bears"],
    );
    p.life = 2;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 0);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears")
    );
}
