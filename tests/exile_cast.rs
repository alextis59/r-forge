use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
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
fn cascade_board(top_first: &[&str], with_creatures: bool) -> Game<'static> {
    let mut p = Player::default();
    for n in ["Island", "Forest", "Forest"] {
        p.put_in_play(card(n));
    }
    p.hand.push(card("Shardless Agent"));
    p.library.extend(top_first.iter().rev().map(|n| card(n)));
    let mut q = Player::default();
    if with_creatures {
        for side in [&mut p, &mut q] {
            side.put_in_play(card("Darksteel Myr"));
            side.graveyard
                .extend(["Impassioned Orator", "Grizzly Bears"].map(card));
        }
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(g.stack_size(), 2);
    g
}
#[test]
fn cascade_casts_living_end_above_agent_and_sacrificed_creatures_stay_dead() {
    let mut g = cascade_board(
        &["Forest", "Serra Angel", "Living End", "Swamp", "Island"],
        true,
    );
    g.resolve_top().unwrap();
    assert_eq!(g.storm_count(), 2);
    assert_eq!(
        g.stack_cards().map(|c| c.name).collect::<Vec<_>>(),
        ["Shardless Agent", "Living End"]
    );
    assert_eq!(g.player(One).library.last().unwrap().name, "Swamp");
    assert!(g.player(One).exile.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 3);
    for s in [One, Two] {
        assert!(
            g.player(s)
                .graveyard
                .iter()
                .any(|c| c.name == "Darksteel Myr")
        );
        assert!(
            g.player(s)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Grizzly Bears")
        );
    }
    g.resolve_top().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 21));
    while g.stack_size() > 0 {
        g.resolve_top().unwrap();
    }
    assert_eq!((g.player(One).life, g.player(Two).life), (22, 21));
}
#[test]
fn declining_cascade_puts_only_exiled_cards_on_the_bottom() {
    let mut g = cascade_board(&["Island", "Living End", "Swamp", "Forest"], false);
    g.resolve_exile_cast(None).unwrap();
    assert_eq!(g.storm_count(), 1);
    assert_eq!(g.stack_size(), 1);
    let names: Vec<_> = g.player(One).library.iter().rev().map(|c| c.name).collect();
    assert_eq!(&names[..2], ["Swamp", "Forest"]);
    assert!(names[2..].contains(&"Living End") && names[2..].contains(&"Island"));
}
#[test]
fn cascade_pays_additional_cost_and_rejects_impossible_targets_without_consuming_the_trigger() {
    let mut g = cascade_board(&["Crop Rotation", "Island", "Swamp"], false);
    g.resolve_exile_cast(Some(Target::None)).unwrap();
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert_eq!(g.storm_count(), 2);
    let mut g = cascade_board(&["Serra Angel", "Murder", "Doom Blade", "Swamp"], false);
    assert!(g.resolve_exile_cast(Some(Target::None)).is_err());
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).library.last().unwrap().name, "Swamp");
}
fn suspend_board(name: &str, mana: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    let mut q = Player::default();
    for n in mana {
        p.put_in_play(card(n));
    }
    p.hand.push(card(name));
    for side in [&mut p, &mut q] {
        side.library.extend(std::iter::repeat_n(card("Forest"), 20));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn next_upkeep(g: &mut Game, seat: forge_native::game::Seat) {
    loop {
        g.advance().unwrap();
        if g.active == seat && g.phase == Phase::Upkeep {
            break;
        }
    }
}
#[test]
fn suspend_is_a_special_action_and_counts_only_its_owners_upkeeps() {
    let mut g = suspend_board("Living End", &["Swamp"; 4]);
    assert!(g.cast_main(0, Target::None).is_err());
    g.suspend(One, 0).unwrap();
    assert_eq!(g.storm_count(), 0);
    assert_eq!(g.stack_size(), 0);
    for before in (1..=3).rev() {
        next_upkeep(&mut g, Two);
        assert_eq!(g.stack_size(), 0);
        next_upkeep(&mut g, One);
        assert_eq!(g.player(One).exile[0].time_counters, before);
        assert_eq!(g.stack_size(), 1);
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).exile[0].time_counters, before - 1);
    }
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.stack_cards().next().unwrap().name, "Living End");
    assert_eq!(g.storm_count(), 1);
    g.resolve_top().unwrap();
    assert!(g.player(One).exile.is_empty());
}
#[test]
fn choosing_to_leave_a_suspended_spell_exiled_ends_its_upkeep_triggers() {
    let mut g = suspend_board("Rift Bolt", &["Mountain"]);
    g.suspend(One, 0).unwrap();
    next_upkeep(&mut g, One);
    g.resolve_top().unwrap();
    g.resolve_exile_cast(None).unwrap();
    assert_eq!(g.player(One).exile[0].time_counters, 0);
    next_upkeep(&mut g, One);
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn epochrasite_cast_from_hand_dies_and_returns_from_suspend_with_three_counters() {
    use forge_native::game::Destination;
    let mut g = suspend_board("Epochrasite", &["Island"; 2]);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let original = g.player(One).battlefield.last().unwrap();
    assert_eq!(original.plus_one_counters, 0);
    g.move_from_battlefield(One, original.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Epochrasite");
    g.resolve_top().unwrap();
    assert!(g.player(One).exile[0].is_suspended());
    for before in (1..=3).rev() {
        next_upkeep(&mut g, Two);
        assert_eq!(g.stack_size(), 0);
        next_upkeep(&mut g, One);
        assert_eq!(g.player(One).exile[0].time_counters, before);
        g.resolve_top().unwrap();
    }
    g.resolve_exile_cast(Some(Target::None)).unwrap();
    assert!(!g.stack_cards().next().unwrap().gained_suspend);
    g.resolve_top().unwrap();
    let returned = g.player(One).battlefield.last().unwrap();
    assert_eq!(returned.power_toughness(), Some((4, 4)));
    assert_eq!(returned.plus_one_counters, 3);
    assert!(returned.has_haste());
}

#[test]
fn epochrasite_put_into_play_from_hand_gets_counters_and_death_tracks_its_graveyard_visit() {
    use forge_native::game::Destination;
    let mut g = suspend_board("Epochrasite", &[]);
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let original = g.player(One).battlefield.last().unwrap();
    assert_eq!(original.plus_one_counters, 3);
    g.move_from_battlefield(One, original.id, Destination::Graveyard)
        .unwrap();
    g.exile_from_graveyard(One, 0).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).exile[0].time_counters, 0);
    assert!(!g.player(One).exile[0].is_suspended());
}

#[test]
fn countering_the_cascade_spell_and_countering_the_trigger_have_different_outcomes() {
    use forge_native::game::CastFrom;
    for original in [true, false] {
        let mut p = Player::default();
        let mut q = Player::default();
        for n in ["Island", "Forest", "Forest"] {
            p.put_in_play(card(n));
        }
        q.put_in_play(card("Island"));
        q.put_in_play(card("Island"));
        p.hand.push(card("Shardless Agent"));
        p.library.push(card("Living End"));
        p.graveyard.push(card("Serra Angel"));
        q.hand
            .push(card(if original { "Counterspell" } else { "Stifle" }));
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None).unwrap();
        let target = if original {
            Target::Spell(0)
        } else {
            Target::Ability(g.abilities_on_stack().last().unwrap().id)
        };
        g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
            .unwrap();
        while g.stack_size() > 0 {
            g.resolve_top().unwrap();
        }
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Serra Angel"),
            original
        );
        // If the Agent was countered, it was already in the graveyard when Living End resolved.
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Shardless Agent")
        );
        assert_eq!(g.storm_count(), if original { 3 } else { 2 });
        assert_eq!(g.player(One).library.len(), usize::from(!original));
    }
}
#[test]
fn suspended_creature_gets_haste_for_this_visit_to_the_battlefield() {
    use forge_native::game::Destination;
    let mut g = suspend_board("Errant Ephemeron", &["Island"; 2]);
    g.suspend(One, 0).unwrap();
    for _ in 0..4 {
        next_upkeep(&mut g, One);
        g.resolve_top().unwrap();
    }
    g.resolve_top().unwrap();
    g.resolve_top().unwrap();
    let body = g.player(One).battlefield.last().unwrap();
    assert!(body.summoning_sick && body.has_haste());
    let id = body.id;
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    let i = g
        .player(One)
        .hand
        .iter()
        .position(|c| c.name == "Errant Ephemeron")
        .unwrap();
    g.put_from_hand_onto_battlefield(One, i).unwrap();
    assert!(!g.player(One).battlefield.last().unwrap().has_haste());
}
#[test]
fn outburst_pumps_reanimated_creatures_after_its_cascade_and_dread_can_lose_its_target() {
    for name in ["Violent Outburst", "Demonic Dread"] {
        let mut p = Player::default();
        let mut q = Player::default();
        for n in ["Forest", "Swamp", "Mountain"] {
            p.put_in_play(card(n));
        }
        p.hand.push(card(name));
        p.library.push(card("Living End"));
        p.graveyard.push(card("Serra Angel"));
        q.put_in_play(card("Grizzly Bears"));
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let target = if name == "Violent Outburst" {
            Target::None
        } else {
            Target::Creature {
                controller: Two,
                id: g.player(Two).battlefield[0].id,
            }
        };
        g.cast_main(0, target).unwrap();
        g.resolve_top().unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.stack_size(), 1);
        assert_eq!(
            g.player(One).battlefield.last().unwrap().power_toughness(),
            Some((4, 4))
        );
        g.resolve_top().unwrap();
        let power = if name == "Violent Outburst" { 5 } else { 4 };
        assert_eq!(
            g.player(One).battlefield.last().unwrap().power_toughness(),
            Some((power, 4))
        );
    }
}

#[test]
fn will_uses_normal_costs_timing_and_land_allowance_and_expires_at_cleanup() {
    use forge_native::game::{CastFrom, Destination};
    let mut p = Player::default();
    p.hand.extend(["Yawgmoth's Will", "Swamp"].map(card));
    p.library.extend(["Narcomoeba", "Narcomoeba"].map(card));
    p.graveyard
        .extend(["Swamp", "Dark Ritual", "Grizzly Bears", "Gaea's Will"].map(card));
    p.put_in_play(card("Kitchen Finks"));
    let finks = p.battlefield.last().unwrap().id;
    for _ in 0..4 {
        p.put_in_play(card("Swamp"));
    }
    let mut q = Player::default();
    q.library.push(card("Forest"));
    q.put_in_play(card("Grizzly Bears"));
    let bear = q.battlefield[0].id;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let id = |g: &Game, n: &str| {
        g.player(One)
            .graveyard
            .iter()
            .find(|c| c.name == n)
            .unwrap()
            .graveyard_id
            .unwrap()
    };
    let ritual = CastFrom::Graveyard(id(&g, "Dark Ritual"));
    assert!(g.cast_from(ritual, Target::None).is_err());
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Yawgmoth's Will");
    assert!(
        g.cast_from(CastFrom::Graveyard(id(&g, "Gaea's Will")), Target::None)
            .is_err()
    );
    g.play_graveyard_land(id(&g, "Swamp")).unwrap();
    assert!(g.play_land(0).is_err());
    g.cast_from(ritual, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.cast_from(ritual, Target::None).is_err());
    g.mill(One, 1);
    assert_eq!(g.stack_size(), 0);
    g.move_from_battlefield(One, finks, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.stack_size(), 0);
    g.move_from_battlefield(Two, bear, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
    for n in ["Dark Ritual", "Kitchen Finks", "Narcomoeba"] {
        assert!(g.player(One).exile.iter().any(|c| c.name == n));
    }
    while g.active == One {
        g.advance().unwrap();
    }
    g.mill(One, 1);
    assert_eq!(g.player(One).graveyard.last().unwrap().name, "Narcomoeba");
    assert_eq!(g.stack_size(), 1);
}

#[test]
fn bargain_reserves_its_sacrifice_and_exposes_the_free_spell_on_the_stack() {
    use forge_native::game::CastFrom;
    let mut p = Player::default();
    p.hand.push(card("Beseech the Mirror"));
    p.library.extend(["Living End", "Serra Angel"].map(card));
    for _ in 0..3 {
        p.put_in_play(card("Swamp"));
    }
    p.put_in_play(card("Lotus Petal"));
    p.put_in_play(card("Bonesplitter"));
    let (swamp, petal, bones) = (
        p.battlefield[0].id,
        p.battlefield[3].id,
        p.battlefield[4].id,
    );
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    for invalid in [swamp, petal] {
        assert!(
            g.cast_bargained(One, CastFrom::Hand(0), Target::None, invalid)
                .is_err()
        );
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.cast_bargained(One, CastFrom::Hand(0), Target::None, bones)
        .unwrap();
    assert_eq!(g.player(One).graveyard.len(), 2);
    assert!(g.resolve_beseech(Some(0), Some(Target::None)).is_err()); // Serra Angel costs five.
    assert_eq!(g.player(One).library.len(), 2);
    assert!(g.resolve_beseech(Some(1), Some(Two.into())).is_err()); // Living End has no targets.
    g.resolve_beseech(Some(1), Some(Target::None)).unwrap();
    assert_eq!(
        g.stack_cards().map(|c| c.name).collect::<Vec<_>>(),
        ["Living End"]
    );
    assert_eq!(g.storm_count(), 2);
    assert_eq!(
        g.player(One).graveyard.last().unwrap().name,
        "Beseech the Mirror"
    );
    g.resolve_stack().unwrap();
}

#[test]
fn a_declined_bargain_cast_puts_the_chosen_card_in_hand() {
    use forge_native::game::CastFrom;
    let mut p = Player::default();
    p.hand.push(card("Beseech the Mirror"));
    p.library.push(card("Gaea's Will"));
    for _ in 0..4 {
        p.put_in_play(card("Swamp"));
    }
    p.put_in_play(card("Bonesplitter"));
    let fodder = p.battlefield.last().unwrap().id;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_bargained(One, CastFrom::Hand(0), Target::None, fodder)
        .unwrap();
    assert!(g.resolve_beseech(None, None).is_err());
    g.resolve_beseech(Some(0), None).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Gaea's Will");
    assert!(g.player(One).exile.is_empty());
    assert_eq!(g.stack_size(), 0);
}

fn abbot_with_trigger(prize: &str) -> Game<'static> {
    let mut p = Player::default();
    for _ in 0..3 {
        p.put_in_play(card("Mountain"));
    }
    p.library.push(card(prize));
    p.hand.extend(["Abbot of Keral Keep", "Mountain"].map(card));
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main2;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    game
}

#[test]
fn an_exiled_land_uses_a_normal_land_play_and_its_own_permission() {
    let mut game = abbot_with_trigger("Mountain");
    game.resolve_stack().unwrap();
    let grant = game.granted_exile_lands(One).next().unwrap().0;
    assert!(game.granted_exile_lands(Two).next().is_none());
    assert!(game.granted_exile_sources(One).next().is_none());
    let mut spent = game.clone();
    spent.play_land(0).unwrap();
    assert!(spent.play_land_from_exile(grant).is_err());
    assert_eq!(spent.player(One).exile.len(), 1);
    let mut expired = game.clone();
    expired.advance().unwrap();
    assert!(expired.play_land_from_exile(grant).is_err());
    expired.advance().unwrap();
    assert_eq!(expired.player(One).exile.len(), 1);
    assert!(expired.granted_exile_lands(One).next().is_none());
    game.play_land_from_exile(grant).unwrap();
    assert!(game.player(One).exile.is_empty());
    assert!(game.granted_exile_lands(One).next().is_none());
    assert!(game.play_land_from_exile(grant).is_err());
    assert!(game.play_land(0).is_err());
}

#[test]
fn an_exile_permission_survives_its_source_and_requires_the_spells_colors() {
    use forge_native::game::{Destination, card_identity::PlayerZone};
    let mut game = abbot_with_trigger("Counterspell");
    let id = game.player(One).battlefield.last().unwrap().id;
    game.move_from_battlefield(One, id, Destination::Hand)
        .unwrap();
    game.resolve_stack().unwrap();
    let source = game.granted_exile_sources(One).next().unwrap();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Shock"));
    game.cast_main(2, Target::Player(Two)).unwrap();
    let target = game.stack_targets().next_back().unwrap().1;
    assert!(game.cast_with_priority(One, source, target, 0).is_err());
    for _ in 0..2 {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    }
    game.cast_with_priority(One, source, target, 0).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 20);
    assert!(game.granted_exile_sources(One).next().is_none());
}

#[test]
fn prowess_uses_the_stack_and_expires_at_cleanup() {
    let mut game = abbot_with_trigger("Lightning Bolt");
    game.resolve_stack().unwrap();
    let source = game.granted_exile_sources(One).next().unwrap();
    game.cast_with_priority(One, source, Target::Player(Two), 0)
        .unwrap();
    let stats = |g: &Game| {
        g.player(One)
            .battlefield
            .last()
            .unwrap()
            .power_toughness()
            .unwrap()
    };
    assert_eq!(game.stack_size(), 2);
    assert_eq!(stats(&game), (2, 1));
    game.resolve_top().unwrap();
    assert_eq!(stats(&game), (3, 2));
    assert_eq!(game.player(Two).life, 20);
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 17);
    game.advance().unwrap();
    game.advance().unwrap();
    assert_eq!(stats(&game), (2, 1));
}
