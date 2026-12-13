use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        SimulationKind,
        card_identity::PlayerZone,
        depths::{Action, PermanentRef},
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

fn stats_game(
    own: &[&str],
    other: &[&str],
    own_hand: &[&str],
    other_hand: &[&str],
) -> Game<'static> {
    let player = |board: &[&str], hand: &[&str]| {
        let mut p = Player::default();
        p.hand.extend(hand.iter().map(|name| card(name)));
        for &name in board {
            p.put_in_play(card(name));
        }
        p
    };
    Game::new([player(own, own_hand), player(other, other_hand)])
}

fn amount_stats(g: &Game, seat: Seat, name: &str, step: &str, expected: (i64, i64)) {
    let (power, toughness) = g
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap()
        .signed_power_toughness()
        .unwrap();
    assert_eq!((power, toughness), expected, "{name} at {step}");
    println!("TRACE characteristic-amount|{name}|{step}|{power}|{toughness}");
}

fn amount_reference(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let id = g
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap()
        .id;
    PermanentRef {
        controller: seat,
        id,
    }
}

fn remove_amount_fixture(g: &mut Game, seat: Seat, name: &str) {
    g.move_from_battlefield(
        seat,
        amount_reference(g, seat, name).id,
        Destination::Graveyard,
    )
    .unwrap();
}

fn cast_amount_fixture(g: &mut Game<'static>, name: &str, target: PermanentRef) {
    let hand = g.player(One).hand.len();
    g.add_card_to_zone(One, PlayerZone::Hand, card(name));
    g.cast_without_paying(One, hand, target.target()).unwrap();
    g.resolve_stack().unwrap();
}

#[test]
fn characteristic_amounts_count_current_types_mana_values_and_names() {
    let mut g = stats_game(
        &["Grizzly Bears", "Beast of Burden", "Ancient Ooze"],
        &["Rumbling Baloth"],
        &[],
        &[],
    );
    amount_stats(&g, One, "Beast of Burden", "all-creatures", (4, 4));
    amount_stats(
        &g,
        One,
        "Ancient Ooze",
        "other-controlled-mana-values",
        (8, 8),
    );
    remove_amount_fixture(&mut g, Two, "Rumbling Baloth");
    amount_stats(&g, One, "Beast of Burden", "opposing-creature-left", (3, 3));
    amount_stats(&g, One, "Ancient Ooze", "opposing-creature-left", (8, 8));
    remove_amount_fixture(&mut g, One, "Grizzly Bears");
    amount_stats(&g, One, "Ancient Ooze", "controlled-creature-left", (6, 6));

    let mut g = stats_game(&["Plague Rats"], &["Plague Rats", "Pack Rat"], &[], &[]);
    amount_stats(&g, One, "Plague Rats", "shared-name", (2, 2));
    remove_amount_fixture(&mut g, Two, "Plague Rats");
    amount_stats(
        &g,
        One,
        "Plague Rats",
        "same-subtype-different-name",
        (1, 1),
    );

    let mut g = stats_game(
        &["Forest", "Forest", "Island", "Awakened Amalgam"],
        &[],
        &[],
        &[],
    );
    amount_stats(&g, One, "Awakened Amalgam", "distinct-land-names", (2, 2));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Snow-Covered Forest"));
    amount_stats(
        &g,
        One,
        "Awakened Amalgam",
        "snow-land-has-different-name",
        (3, 3),
    );

    let mut g = stats_game(&["Yavimaya Kavu"], &["Grizzly Bears"], &[], &[]);
    amount_stats(&g, One, "Yavimaya Kavu", "independent-color-counts", (1, 2));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Goblin Guide"));
    amount_stats(&g, One, "Yavimaya Kavu", "red-creature-entered", (2, 2));
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Llanowar Elves"));
    amount_stats(&g, One, "Yavimaya Kavu", "green-creature-entered", (2, 3));
}

#[test]
fn domain_and_devotion_use_current_mana_symbols_and_land_types() {
    let mut g = stats_game(
        &[
            "Forest",
            "Steam Vents",
            "Overgrown Tomb",
            "Aven Trailblazer",
            "Matca Rioters",
        ],
        &[],
        &[],
        &[],
    );
    amount_stats(&g, One, "Aven Trailblazer", "toughness-only", (2, 4));
    amount_stats(&g, One, "Matca Rioters", "dual-land-types", (4, 4));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains"));
    amount_stats(&g, One, "Aven Trailblazer", "all-five-types", (2, 5));
    remove_amount_fixture(&mut g, One, "Steam Vents");
    amount_stats(&g, One, "Matca Rioters", "dual-land-left", (3, 3));

    let mut g = stats_game(
        &["Primalcrux", "Grizzly Bears"],
        &["Rumbling Baloth"],
        &[],
        &[],
    );
    amount_stats(&g, One, "Primalcrux", "chroma", (7, 7));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Safehold Elite"));
    amount_stats(&g, One, "Primalcrux", "hybrid-symbol", (8, 8));
}

#[test]
fn their_amounts_follow_hidden_zones_zone_visits_and_simulation_copies() {
    let mut g = stats_game(
        &["Maro", "Adamaro, First to Desire"],
        &[],
        &["Forest", "Island"],
        &["Swamp"],
    );
    amount_stats(&g, One, "Maro", "own-hand", (2, 2));
    amount_stats(&g, One, "Adamaro, First to Desire", "opposing-hand", (1, 1));
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Plains"));
    amount_stats(
        &g,
        One,
        "Adamaro, First to Desire",
        "opponent-acquired-card",
        (2, 2),
    );
    amount_stats(&g, One, "Maro", "opponent-acquired-card", (2, 2));

    let mut g = stats_game(&[], &[], &[], &[]);
    for (seat, zone, name) in [
        (One, PlayerZone::Graveyard, "Shock"),
        (One, PlayerZone::Graveyard, "Consider"),
        (One, PlayerZone::Exile, "Lightning Bolt"),
        (Two, PlayerZone::Graveyard, "Ponder"),
        (Two, PlayerZone::Graveyard, "Wall of Omens"),
    ] {
        g.add_card_to_zone(seat, zone, card(name));
    }
    let drake = g.add_card_to_zone(One, PlayerZone::Hand, card("Crackling Drake"));
    let stats = g
        .zone_creature_stats(One, g.card_by_id(drake).unwrap())
        .unwrap();
    assert_eq!(stats, (3, 4));
    println!(
        "TRACE characteristic-amount|Crackling Drake|hand-characteristics|{}|{}",
        stats.0, stats.1
    );
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Crackling Drake"));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Nighthawk Scavenger"));
    amount_stats(&g, One, "Crackling Drake", "graveyard-and-exile", (3, 4));
    amount_stats(
        &g,
        One,
        "Nighthawk Scavenger",
        "only-opposing-graveyard-types",
        (3, 3),
    );
    let copy = g.simulation_copy(SimulationKind::Rollout, true);
    g.move_from_graveyard(One, 0, Destination::Exile).unwrap();
    amount_stats(
        &g,
        One,
        "Crackling Drake",
        "from-graveyard-to-exile",
        (3, 4),
    );
    g.move_from_graveyard(One, 0, Destination::Hand).unwrap();
    amount_stats(&g, One, "Crackling Drake", "from-graveyard-to-hand", (2, 4));
    assert_eq!(
        copy.player(One).battlefield[0].power_toughness(),
        Some((3, 4))
    );
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Memnite"));
    amount_stats(&g, One, "Nighthawk Scavenger", "multitype-artifact", (4, 3));
}

fn granted_traits(g: &Game, seat: Seat, name: &str, step: &str, expected: &[&str]) {
    let b = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    let keywords = b.keywords();
    let active = [
        (keywords.flying, "Flying"),
        (keywords.first_strike, "First Strike"),
        (keywords.vigilance, "Vigilance"),
        (keywords.trample, "Trample"),
        (keywords.haste, "Haste"),
        (keywords.protection_colors & 4 != 0, "Protection from black"),
        (keywords.protection_colors & 8 != 0, "Protection from red"),
        (keywords.lifelink, "Lifelink"),
        (keywords.reach, "Reach"),
        (keywords.indestructible, "Indestructible"),
    ]
    .into_iter()
    .filter_map(|(has, word)| has.then_some(word))
    .collect::<Vec<_>>();
    assert_eq!(active, expected, "{name} at {step}");
    println!(
        "TRACE characteristic-amount|{name}|{step}|{}",
        active.join(",")
    );
}

#[test]
fn grants_use_counter_tap_and_presence_filters_and_combine_keywords() {
    let mut g = stats_game(&["Aeronaut Tinkerer"], &["Sol Ring"], &[], &[]);
    granted_traits(&g, One, "Aeronaut Tinkerer", "opposing-artifact", &[]);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Sol Ring"));
    granted_traits(
        &g,
        One,
        "Aeronaut Tinkerer",
        "controlled-artifact",
        &["Flying"],
    );
    remove_amount_fixture(&mut g, One, "Sol Ring");
    granted_traits(&g, One, "Aeronaut Tinkerer", "artifact-left", &[]);

    let mut g = stats_game(
        &[
            "Abzan Battle Priest",
            "Ainok Artillerist",
            "Vampire Hexmage",
        ],
        &["Grizzly Bears"],
        &[],
        &[],
    );
    let opposite_bears = amount_reference(&g, Two, "Grizzly Bears");
    let artillerist = amount_reference(&g, One, "Ainok Artillerist");
    cast_amount_fixture(&mut g, "Battlegrowth", opposite_bears);
    granted_traits(&g, One, "Ainok Artillerist", "without-counters", &[]);
    granted_traits(&g, Two, "Grizzly Bears", "opposing-counter", &[]);
    cast_amount_fixture(&mut g, "Battlegrowth", artillerist);
    granted_traits(
        &g,
        One,
        "Ainok Artillerist",
        "with-counter",
        &["Lifelink", "Reach"],
    );
    g.activate_permanent_ability(
        amount_reference(&g, One, "Vampire Hexmage"),
        Action::Wipe(artillerist),
    )
    .unwrap();
    g.resolve_stack().unwrap();
    granted_traits(&g, One, "Ainok Artillerist", "counter-removed", &[]);

    let mut g = stats_game(
        &["Adept Watershaper", "Grizzly Bears"],
        &["Grizzly Bears"],
        &[],
        &[],
    );
    let watershaper = amount_reference(&g, One, "Adept Watershaper");
    let own_bears = amount_reference(&g, One, "Grizzly Bears");
    let opposite_bears = amount_reference(&g, Two, "Grizzly Bears");
    for target in [watershaper, own_bears, opposite_bears] {
        cast_amount_fixture(&mut g, "Gigadrowse", target);
    }
    granted_traits(&g, One, "Adept Watershaper", "source-tapped", &[]);
    granted_traits(&g, One, "Grizzly Bears", "tapped", &["Indestructible"]);
    granted_traits(&g, Two, "Grizzly Bears", "opponent-tapped", &[]);
    cast_amount_fixture(&mut g, "Burst of Strength", own_bears);
    granted_traits(&g, One, "Grizzly Bears", "untapped", &[]);

    let mut g = stats_game(&["Grizzly Bears", "Akroma's Memorial"], &[], &[], &[]);
    granted_traits(
        &g,
        One,
        "Grizzly Bears",
        "memorial-grants",
        &[
            "Flying",
            "First Strike",
            "Vigilance",
            "Trample",
            "Haste",
            "Protection from black",
            "Protection from red",
        ],
    );
    remove_amount_fixture(&mut g, One, "Akroma's Memorial");
    granted_traits(&g, One, "Grizzly Bears", "memorial-left", &[]);
}

#[test]
fn etherium_counts_artifacts_and_pumps_the_intersection_of_artifacts_and_creatures() {
    let mut g = stats_game(
        &["Master of Etherium", "Sol Ring", "Memnite", "Grizzly Bears"],
        &["Memnite"],
        &[],
        &[],
    );
    amount_stats(
        &g,
        One,
        "Master of Etherium",
        "counts-itself-without-pumping-itself",
        (3, 3),
    );
    amount_stats(&g, One, "Memnite", "controlled-artifact-creature", (2, 2));
    amount_stats(&g, Two, "Memnite", "opposing-artifact-creature", (1, 1));
    amount_stats(
        &g,
        One,
        "Grizzly Bears",
        "controlled-nonartifact-creature",
        (2, 2),
    );
    remove_amount_fixture(&mut g, One, "Sol Ring");
    amount_stats(
        &g,
        One,
        "Master of Etherium",
        "noncreature-artifact-left",
        (2, 2),
    );
}

#[test]
fn auras_count_each_matching_permanent_once_and_keep_resolved_values_in_copies() {
    let mut g = stats_game(&["Grizzly Bears", "Ornithopter"], &["Sol Ring"], &[], &[]);
    let bears = amount_reference(&g, One, "Grizzly Bears");
    cast_amount_fixture(&mut g, "All That Glitters", bears);
    amount_stats(
        &g,
        One,
        "Grizzly Bears",
        "glitters-artifact-and-aura",
        (4, 4),
    );
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Spear of Heliod"));
    amount_stats(
        &g,
        One,
        "Grizzly Bears",
        "glitters-counts-dual-type-once",
        (6, 6),
    );
    remove_amount_fixture(&mut g, One, "Ornithopter");
    amount_stats(&g, One, "Grizzly Bears", "glitters-artifact-left", (5, 5));

    let aura = g
        .player(One)
        .battlefield
        .iter()
        .find(|body| body.card.name == "All That Glitters")
        .unwrap()
        .card
        .game_id
        .unwrap();
    let mut removed = g.clone();
    removed.detach_scenario_permanent(One, aura).unwrap();
    let copy = removed.simulation_copy(SimulationKind::Standard, true);
    assert_eq!(
        copy.player(One).battlefield[0].power_toughness(),
        Some((5, 5))
    );
    removed.check_state_effects();
    assert_eq!(
        removed.player(One).battlefield[0].power_toughness(),
        Some((3, 3))
    );

    remove_amount_fixture(&mut g, One, "All That Glitters");
    amount_stats(&g, One, "Grizzly Bears", "glitters-aura-left", (3, 3));
}

#[test]
fn equipment_formulas_can_use_the_source_controller_or_the_attached_creature() {
    let mut g = stats_game(
        &["Bearded Axe", "Civic Saber"],
        &["Woolly Thoctar", "Bonesplitter"],
        &[],
        &[],
    );
    let target = amount_reference(&g, Two, "Woolly Thoctar");
    let axe = amount_reference(&g, One, "Bearded Axe");
    let saber = amount_reference(&g, One, "Civic Saber");
    g.attach_permanent(axe, target).unwrap();
    amount_stats(
        &g,
        Two,
        "Woolly Thoctar",
        "axe-counts-source-controllers-equipment",
        (7, 6),
    );
    g.attach_permanent(saber, target).unwrap();
    amount_stats(
        &g,
        Two,
        "Woolly Thoctar",
        "saber-counts-attached-colors",
        (10, 6),
    );
    remove_amount_fixture(&mut g, One, "Civic Saber");
    amount_stats(
        &g,
        Two,
        "Woolly Thoctar",
        "saber-left-and-axe-recounted",
        (6, 5),
    );
}

#[test]
fn coat_of_arms_calculates_a_distinct_bonus_for_each_creature() {
    let mut g = stats_game(
        &["Grizzly Bears", "Bear Cub", "Coat of Arms"],
        &["Universal Automaton", "Pearled Unicorn"],
        &[],
        &[],
    );
    amount_stats(
        &g,
        One,
        "Grizzly Bears",
        "coat-shared-bear-and-changeling",
        (4, 4),
    );
    amount_stats(
        &g,
        Two,
        "Universal Automaton",
        "coat-changeling-matches-all-three",
        (4, 4),
    );
    amount_stats(
        &g,
        Two,
        "Pearled Unicorn",
        "coat-shares-with-only-changeling",
        (3, 3),
    );
    remove_amount_fixture(&mut g, Two, "Universal Automaton");
    amount_stats(&g, One, "Grizzly Bears", "coat-changeling-left", (3, 3));
    amount_stats(&g, Two, "Pearled Unicorn", "coat-changeling-left", (2, 2));
    remove_amount_fixture(&mut g, One, "Coat of Arms");
    amount_stats(&g, One, "Grizzly Bears", "coat-left", (2, 2));
}

#[test]
fn calculated_static_conditions_recheck_after_the_controller_gains_or_spends_a_card() {
    let mut g = stats_game(&["Akki Underling"], &[], &["Mountain"; 6], &["Forest"; 7]);
    amount_stats(&g, One, "Akki Underling", "six-cards-in-hand", (2, 1));
    granted_traits(&g, One, "Akki Underling", "under-seven-cards", &[]);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Mountain"));
    amount_stats(&g, One, "Akki Underling", "seven-cards-in-hand", (4, 2));
    granted_traits(
        &g,
        One,
        "Akki Underling",
        "seven-cards-grants-first-strike",
        &["First Strike"],
    );
    g.phase = Phase::Main1;
    g.play_land(0).unwrap();
    amount_stats(&g, One, "Akki Underling", "after-playing-land", (2, 1));
    granted_traits(
        &g,
        One,
        "Akki Underling",
        "after-spending-seventh-card",
        &[],
    );
}

#[test]
fn graveyard_types_count_multitype_cards_once_and_ignore_supertypes_and_subtypes() {
    let mut p = Player::default();
    for name in ["Tarmogoyf", "Lhurgoyf"] {
        p.put_in_play(card(name));
    }
    p.graveyard
        .extend([card("Forest"), card("Island"), card("Memnite")]);
    let mut q = Player::default();
    q.graveyard.extend([card("Shock"), card("Grizzly Bears")]);
    let mut g = Game::new([p, q]);
    let stats = |g: &Game, i: usize| g.player(One).battlefield[i].power_toughness().unwrap();
    assert_eq!(stats(&g, 0), (4, 5));
    assert_eq!(stats(&g, 1), (2, 3));
    let copy = g.simulation_copy(SimulationKind::Rollout, true);
    g.move_from_graveyard(One, 2, Destination::Exile).unwrap();
    assert_eq!(stats(&g, 0), (3, 4));
    assert_eq!(stats(&g, 1), (1, 2));
    assert_eq!(stats(&copy, 0), (4, 5));
    let tarmogoyf = g.add_card_to_zone(One, PlayerZone::Hand, card("Tarmogoyf"));
    assert_eq!(
        g.zone_creature_stats(One, g.card_by_id(tarmogoyf).unwrap()),
        Some((3, 4))
    );
}

#[test]
fn copy_retains_an_applied_bonus_when_its_source_has_vanished_before_a_state_check() {
    let mut p = Player::default();
    p.put_in_play(card("Glorious Anthem"));
    p.put_in_play(card("Walking Ballista"));
    let mut g = Game::new([p, Player::default()]);
    let anthem = g.player(One).battlefield[0].card.game_id.unwrap();
    g.detach_scenario_permanent(One, anthem).unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((1, 1)));
    let copy = g.simulation_copy(SimulationKind::Standard, true);
    assert_eq!(
        copy.player(One).battlefield[0].power_toughness(),
        Some((1, 1))
    );
    assert!(copy.player(One).graveyard.is_empty());
    g.check_state_effects();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(One).graveyard[0].name, "Walking Ballista");
}

fn combat(exiles: bool) -> Game<'static> {
    let mut p = Player::default();
    p.put_in_play(card("Barrowgoyf"));
    p.battlefield[0].summoning_sick = false;
    p.graveyard.push(card("Forest"));
    p.exile.push(card("Grizzly Bears"));
    p.library
        .extend([card("Plains"), card("Hill Giant"), card("Grizzly Bears")]);
    let mut q = Player::default();
    q.graveyard.push(card("Shock"));
    if exiles {
        q.put_in_play(card("Leyline of the Void"));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![],
    }])
    .unwrap();
    g.advance_combat_damage().unwrap();
    assert_eq!(
        (g.player(One).life, g.player(Two).life, g.stack_size()),
        (22, 18, 1)
    );
    g
}

#[test]
fn combat_mill_uses_the_damage_dealt_and_can_return_a_creature_from_either_destination() {
    for exiles in [false, true] {
        let mut g = combat(exiles);
        let new_bears = g.player(One).library.last().unwrap().game_id;
        let source = g.player(One).battlefield[0].id;
        g.move_from_battlefield(One, source, Destination::Hand)
            .unwrap();
        g.resolve_combat_mill_with(true, |cards| {
            assert_eq!(
                cards.iter().map(|c| c.name).collect::<Vec<_>>(),
                ["Grizzly Bears", "Hill Giant"]
            );
            Some(0)
        })
        .unwrap();
        let p = g.player(One);
        assert_eq!(p.hand.last().unwrap().game_id, new_bears);
        assert_eq!(p.library.len(), 1);
        assert!(
            p.exile
                .iter()
                .any(|c| c.name == "Grizzly Bears" && c.game_id != new_bears)
        );
        assert_eq!(p.exile.iter().any(|c| c.name == "Hill Giant"), exiles);
        assert_eq!(p.graveyard.iter().any(|c| c.name == "Hill Giant"), !exiles);
    }
}

#[test]
fn each_optional_choice_is_independent_and_stifle_stops_the_entire_trigger() {
    let game = combat(false);
    let mut no_mill = game.clone();
    no_mill
        .resolve_combat_mill_with(false, |_| panic!("offered a creature without milling"))
        .unwrap();
    assert_eq!(no_mill.player(One).library.len(), 3);
    let mut no_pick = game.clone();
    no_pick.resolve_combat_mill_with(true, |_| None).unwrap();
    assert!(no_pick.player(One).hand.is_empty());
    assert_eq!(no_pick.player(One).graveyard.len(), 3);
    let mut invalid = game.clone();
    assert!(invalid.resolve_combat_mill_with(true, |_| Some(2)).is_err());
    assert_eq!(
        (invalid.stack_size(), invalid.player(One).library.len()),
        (1, 3)
    );
    invalid.resolve_top().unwrap();
    assert_eq!(invalid.player(One).hand[0].name, "Hill Giant");
    let mut countered = game;
    countered.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island"));
    countered.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    let target = countered.stack_targets().next_back().unwrap().1;
    countered
        .cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    countered.resolve_stack().unwrap();
    assert_eq!(countered.player(One).library.len(), 3);
}

#[test]
fn preloaded_creature_layers_preserve_source_order_and_entry_counters() {
    for grant_first in [true, false] {
        let mut p = Player::default();
        p.put_in_play(card("Arcbound Worker"));
        let effects = if grant_first {
            ["Levitation", "Humility"]
        } else {
            ["Humility", "Levitation"]
        };
        for name in effects {
            p.put_in_play(card(name));
        }
        p.put_in_play(card("Arcbound Worker"));
        let mut g = Game::new([p, Player::default()]);
        g.check_state_effects();
        let workers: Vec<_> = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Arcbound Worker")
            .collect();
        assert_eq!(workers.len(), 2);
        assert_eq!(
            (workers[0].plus_one_counters, workers[1].plus_one_counters),
            (1, 0)
        );
        assert!(workers.iter().all(|b| b.keywords().flying != grant_first));
    }
}
