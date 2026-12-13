use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, choose_attackers, parse_card, play_ai_phase},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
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
fn player(permanents: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in permanents {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library = vec![card("Plains"); 6];
    p
}
fn game(a: Player<'static>, b: Player<'static>) -> Game<'static> {
    let mut g = Game::new([a, b]);
    g.phase = Phase::Main1;
    g
}

#[test]
fn named_restriction_affects_both_players_and_phasing_preserves_the_choice() {
    let mut g = game(
        player(&["Mountain"], &["Lightning Bolt", "Shock"]),
        player(&["Mountain"], &["Meddling Mage", "Lightning Bolt"]),
    );
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    assert!(g.resolve_top_naming(Some(&card("Mountain"))).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_naming(Some(&card("Lightning Bolt"))).unwrap();
    let mage = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    assert!(g.cast_from(CastFrom::Hand(0), Two).is_err());
    assert!(g.cast_without_paying(Two, 0, One).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    g.phase_out(mage).unwrap();
    g.cast_from(CastFrom::Hand(0), Two).unwrap();
    g.phase_in(mage).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert!(g.cast_without_paying(Two, 0, One).is_err());
    g.move_from_battlefield(Two, mage.id, Destination::Hand)
        .unwrap();
    g.cast_without_paying(Two, 0, One).unwrap();
}

#[test]
fn color_restriction_uses_the_spell_on_the_stack_and_only_limits_opponents() {
    let mut g = game(
        player(&["Mountain"; 3], &["Canyon Lurkers", "Lightning Helix"]),
        player(&[], &["Iona, Shield of Emeria", "Lightning Bolt"]),
    );
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    assert!(g.resolve_choosing_color(Color::Colorless).is_err());
    g.resolve_choosing_color(Color::Red).unwrap();
    assert!(g.cast_without_paying(One, 1, Two).is_err());
    assert!(g.cast_from(CastFrom::Hand(0), Target::None).is_err());
    g.cast_morph(One, CastFrom::Hand(0)).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield.last().unwrap().card.face_down);
    g.cast_without_paying(Two, 0, One).unwrap();
}
#[test]
fn silence_leaves_earlier_spells_on_the_stack_and_land_plays_available() {
    let mut g = game(
        player(&["Mountain"; 2], &["Lightning Bolt", "Shock", "Forest"]),
        player(&["Plains"], &["Silence"]),
    );
    g.cast_from(CastFrom::Hand(0), Two).unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.cast_from(CastFrom::Hand(0), Two).is_err());
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 17);
    g.play_land(1).unwrap();
    g.phase = Phase::End;
    g.advance().unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), Two.into(), 0)
        .unwrap();
}
#[test]
fn a_countered_chant_leaves_both_permissions_intact_and_a_kicked_one_stops_even_mandatory_attackers()
 {
    let mut g = game(
        player(
            &["Juggernaut", "Mountain", "Island", "Island"],
            &["Shock", "Counterspell"],
        ),
        player(&["Plains", "Plains"], &["Orim's Chant"]),
    );
    g.cast_kicked(Two, CastFrom::Hand(0), One.into(), 1)
        .unwrap();
    let mut counter = g.clone();
    let chant = counter.top_spell_id().unwrap();
    counter
        .cast_with_priority(One, CastFrom::Hand(1), Target::Spell(chant), 0)
        .unwrap();
    counter.resolve_stack().unwrap();
    counter.cast_from(CastFrom::Hand(0), Two).unwrap();
    counter.resolve_stack().unwrap();
    counter.phase = Phase::Combat;
    counter.declare_attackers(&[0], |_| true).unwrap();
    g.resolve_top().unwrap();
    g.phase = Phase::Combat;
    assert!(g.declare_attackers(&[0], |_| true).is_err());
    assert!(g.player(One).battlefield[0].card.must_attack);
    assert!(choose_attackers(&g, One).is_empty());
    g.declare_attackers(&[], |_| true).unwrap();
}
#[test]
fn upkeep_ai_uses_chant_before_main_and_pays_kicker_only_with_an_attacker() {
    for can_attack in [false, true] {
        let mut a = player(&["Mountain"], &["Shock"]);
        if can_attack {
            a.put_in_play(card("Raging Goblin"));
        }
        let mut g = Game::new([a, player(&["Plains", "Plains"], &["Orim's Chant"])]);
        play_ai_phase(&mut g, &Sessions::default(), &[AiPolicy::default(); 2], 42).unwrap();
        assert!(g.player(Two).hand.is_empty());
        assert_eq!(
            g.player(Two)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            if can_attack { 2 } else { 1 }
        );
        assert!(
            g.cast_with_priority(One, CastFrom::Hand(0), Two.into(), 0)
                .is_err()
        );
    }
}
#[test]
fn per_turn_limits_count_the_casters_earlier_spells_even_if_the_permanent_entered_later() {
    for rule in [
        "Rule of Law",
        "Arcane Laboratory",
        "Deafening Silence",
        "Ethersworn Canonist",
    ] {
        let mut g = game(
            player(
                &[],
                &["Shock", "Lightning Bolt", "Memnite", "Grizzly Bears"],
            ),
            player(&[], &["Shock"]),
        );
        g.cast_without_paying(One, 0, Two).unwrap();
        g.resolve_top().unwrap();
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card(rule));
        assert!(g.cast_without_paying(One, 0, Two).is_err(), "{rule}");
        let mut branch = g.clone();
        assert_eq!(
            branch.cast_without_paying(One, 1, Target::None).is_ok(),
            matches!(rule, "Deafening Silence" | "Ethersworn Canonist"),
            "{rule}"
        );
        let mut branch = g.clone();
        assert_eq!(
            branch.cast_without_paying(One, 2, Target::None).is_ok(),
            rule == "Deafening Silence",
            "{rule}"
        );
        g.cast_without_paying(Two, 0, One).unwrap();
        g.resolve_top().unwrap();
        g.phase = Phase::End;
        g.advance().unwrap();
        g.cast_without_paying(One, 0, Two).unwrap();
    }
}
#[test]
fn drannith_rechecks_exile_permission_when_the_suspend_trigger_resolves() {
    let mut g = game(
        player(&["Mountain"], &["Rift Bolt"]),
        player(&["Drannith Magistrate"], &[]),
    );
    g.suspend(One, 0).unwrap();
    while g.turn < 3 {
        g.advance().unwrap();
        g.resolve_stack().unwrap();
    }
    assert_eq!(g.player(One).exile.len(), 1);
    assert_eq!(g.player(One).exile[0].time_counters, 0);
    assert_eq!(g.player(Two).life, 20);
}

#[test]
fn teferi_grants_its_owners_creatures_flash_and_limits_the_opponents_responses() {
    let mut g = game(
        player(&["Mountain"; 2], &["Shock", "Lightning Bolt"]),
        player(
            &["Teferi, Mage of Zhalfir", "Forest", "Forest"],
            &["Grizzly Bears"],
        ),
    );
    let teferi = g.player(Two).battlefield[0].id;
    g.cast_from(CastFrom::Hand(0), Two).unwrap();
    assert!(g.cast_from(CastFrom::Hand(0), Two).is_err());
    let mut without = g.clone();
    without
        .move_from_battlefield(Two, teferi, Destination::Hand)
        .unwrap();
    assert!(
        without
            .cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
            .is_err()
    );
    without.cast_from(CastFrom::Hand(0), Two).unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|p| p.card.name == "Grizzly Bears")
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::Main1;
    assert_eq!(g.active, Two);
    assert!(
        g.cast_with_priority(One, CastFrom::Hand(0), Two.into(), 0)
            .is_err()
    );
    g.move_from_battlefield(Two, teferi, Destination::Hand)
        .unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), Two.into(), 0)
        .unwrap();
}

#[test]
fn teferi_checks_sorcery_timing_while_a_cast_from_exile_trigger_is_resolving() {
    let mut p = player(&["Forest", "Forest", "Island"], &["Shardless Agent"]);
    p.library = vec![card("Lightning Bolt")];
    let mut g = game(
        p,
        player(
            &["Teferi, Mage of Zhalfir", "Island", "Island"],
            &["Counterspell"],
        ),
    );
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    let agent = g.top_spell_id().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(agent), 0)
        .unwrap();
    g.resolve_top().unwrap();
    // The Agent is gone, leaving only its cascade trigger in the active player's main phase.
    assert_eq!(g.stack_size(), 1);
    assert_eq!(
        g.player(One).graveyard.last().unwrap().name,
        "Shardless Agent"
    );
    let mut unrestricted = g.clone();
    let teferi = g.player(Two).battlefield[0].id;
    unrestricted
        .move_from_battlefield(Two, teferi, Destination::Hand)
        .unwrap();
    unrestricted.resolve_exile_cast(Some(Two.into())).unwrap();
    unrestricted.resolve_top().unwrap();
    assert_eq!(unrestricted.player(Two).life, 17);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).library[0].name, "Lightning Bolt");
    assert_eq!(g.player(Two).life, 20);
    let mut g = game(
        player(&["Mountain"], &["Rift Bolt"]),
        player(&["Teferi, Mage of Zhalfir"], &[]),
    );
    g.suspend(One, 0).unwrap();
    while g.turn < 3 || g.phase != Phase::Upkeep {
        g.advance().unwrap();
    }
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).exile[0].time_counters, 0);
    let mut without = g.clone();
    let teferi = g.player(Two).battlefield[0].id;
    without
        .move_from_battlefield(Two, teferi, Destination::Hand)
        .unwrap();
    without.resolve_exile_cast(Some(Two.into())).unwrap();
    without.resolve_top().unwrap();
    assert_eq!(without.player(Two).life, 17);
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).exile[0].name, "Rift Bolt");
}
#[test]
fn teeg_blocks_expensive_and_x_noncreatures_but_allows_creature_spells_and_artifact_abilities() {
    let mut g = game(
        player(&["Sol Ring"], &["Wrath of God", "Earthquake", "Hill Giant"]),
        player(&["Gaddock Teeg"], &[]),
    );
    assert!(g.cast_without_paying(One, 0, Target::None).is_err());
    assert!(g.cast_without_paying(One, 1, Target::None).is_err());
    g.cast_without_paying(One, 2, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|p| p.card.name == "Hill Giant")
    );
    let ring = g.player(One).battlefield[0].id;
    g.activate_mana(One, ring, Color::Colorless, None).unwrap();
    assert_eq!(g.player(One).mana_pool.len(), 2);
}

#[test]
fn reanimation_and_clone_make_independent_entry_choices_and_reject_unused_answers() {
    use forge_native::game::cast_restriction::{Chosen, EntryChoice};
    let mut a = player(&["Mirror Gallery"], &["Reanimate", "Clone"]);
    a.graveyard.push(card("Iona, Shield of Emeria"));
    let mut g = game(a, player(&[], &["Lightning Bolt", "Ancestral Recall"]));
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    let target = Target::Graveyard {
        owner: One,
        first: id,
        second: None,
    };
    g.cast_without_paying(One, 0, target).unwrap();
    assert!(
        g.with_entry_choices(&[(Two, EntryChoice::Color(Color::Red))], |g| g
            .resolve_top())
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.with_entry_choices(&[(One, EntryChoice::Color(Color::Red))], |g| {
        g.resolve_top()
    })
    .unwrap();
    let iona = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.with_entry_choices(&[(One, EntryChoice::Color(Color::Blue))], |g| {
        g.resolve_clone(Some(iona))
    })
    .unwrap();
    assert_eq!(
        g.player(One).battlefield[1].entry_choice,
        Some(Chosen::Color(Color::Red))
    );
    assert_eq!(
        g.player(One).battlefield[2].entry_choice,
        Some(Chosen::Color(Color::Blue))
    );
    assert!(g.cast_without_paying(Two, 0, One).is_err());
    assert!(g.cast_without_paying(Two, 1, Two).is_err());
}

#[test]
fn time_counters_are_placed_by_a_counterable_upkeep_trigger() {
    let p = player(&["As Foretold", "Doubling Season"], &["Lightning Bolt"]);
    let q = player(&["Island"], &["Stifle"]);
    let g = Game::new([p, q]);
    assert_eq!(g.stack_size(), 1);
    for counter in [true, false] {
        let mut g = g.clone();
        if counter {
            let id = g.abilities_on_stack().last().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)
                .unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One).battlefield[0].card.time_counters,
            if counter { 0 } else { 2 }
        );
        assert_eq!(
            g.spell_mana_options(One, One, CastFrom::Hand(0)).len(),
            if counter { 1 } else { 2 }
        );
    }
}

#[test]
fn an_unsuccessful_kicker_payment_preserves_the_grant_and_a_countered_cast_spends_it() {
    let mut g = Game::new([
        player(&["As Foretold"], &["Orim's Chant", "Orim's Chant"]),
        player(&["Island", "Island"], &["Counterspell"]),
    ]);
    g.resolve_stack().unwrap();
    g.phase = Phase::Main1;
    let source = CastFrom::Hand(0);
    assert!(g.cast_kicked(One, source, Two.into(), 1).is_err());
    assert_eq!(g.spell_mana_options(One, One, source).len(), 2);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains"));
    g.cast_kicked(One, source, Two.into(), 1).unwrap();
    assert!(g.player(One).battlefield[1].tapped);
    let chant = g.top_spell_id().unwrap();
    g.cast_with_priority(Two, source, Target::Spell(chant), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.spell_mana_options(One, One, source).len(), 1);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    assert_eq!(g.spell_mana_options(One, One, source).len(), 2);
    g.cast_with_priority(One, source, Two.into(), 0).unwrap();
}

#[test]
fn heist_chooses_from_distinct_nonlands_and_preserves_library_order_on_resolution_and_retry() {
    let mut opponent = player(&[], &[]);
    opponent.library = [
        "Forest",
        "Grizzly Bears",
        "Island",
        "Shock",
        "Mountain",
        "Sol Ring",
        "Lightning Bolt",
        "Swamp",
        "Flying Men",
    ]
    .map(card)
    .to_vec();
    let initial = Game::new([player(&["Grenzo, Crooked Jailer"], &[]), opponent]);
    let original: Vec<_> = initial
        .player(Two)
        .library
        .iter()
        .map(|c| c.game_id.unwrap())
        .collect();
    let mut samples = std::collections::BTreeSet::new();
    for seed in 0..24 {
        let mut g = initial.clone();
        g.set_random_seed(seed);
        assert!(
            g.resolve_heist_choosing(Two, |_| panic!("wrong player saw the sample"))
                .is_err()
        );
        let mut first = Vec::new();
        assert!(
            g.resolve_heist_choosing(One, |choices| {
                assert_eq!(choices.len(), 3);
                assert!(choices.iter().all(|c| !c.is_land()));
                first.extend(choices.iter().map(|c| c.game_id.unwrap()));
                choices.len()
            })
            .is_err()
        );
        assert_eq!(g.stack_size(), 1);
        g.resolve_heist_choosing(One, |choices| {
            assert_eq!(
                choices
                    .iter()
                    .map(|c| c.game_id.unwrap())
                    .collect::<Vec<_>>(),
                first
            );
            1
        })
        .unwrap();
        assert_eq!(g.player(Two).exile[0].game_id, Some(first[1]));
        assert_eq!(
            g.player(Two)
                .library
                .iter()
                .map(|c| c.game_id.unwrap())
                .collect::<Vec<_>>(),
            original
                .iter()
                .copied()
                .filter(|&id| id != first[1])
                .collect::<Vec<_>>()
        );
        first.sort();
        first.dedup();
        assert_eq!(first.len(), 3);
        samples.insert(first);
    }
    assert!(samples.len() > 1);
}

#[test]
fn heisted_cards_share_grenzos_discount_but_keep_independent_permissions() {
    use forge_native::game::SpellMana;
    let mut q = player(&[], &[]);
    q.library = vec![card("Lightning Bolt"); 5];
    let mut g = Game::new([player(&["Grenzo, Crooked Jailer"], &["Lightning Bolt"]), q]);
    g.resolve_stack().unwrap();
    // Keep the first heist through both cleanups. The second upkeep creates a second permission.
    for _ in 0..2 {
        g.phase = Phase::End;
        g.advance().unwrap();
        g.resolve_stack().unwrap();
    }
    g.phase = Phase::Main1;
    let sources = g.granted_exile_sources(One).collect::<Vec<_>>();
    assert_eq!(sources.len(), 2);
    assert_ne!(sources[0], sources[1]);
    assert_eq!(
        g.spell_mana_options(One, One, CastFrom::Hand(0)),
        vec![SpellMana::Printed]
    );
    let discount = g.spell_mana_options(One, Two, sources[0])[1];
    g.cast_from_with_mana(One, sources[0], Two.into(), 0, discount)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).command_zone.len(), 1);
    assert!(g.spell_mana_options(One, Two, sources[0]).is_empty());
    assert_eq!(
        g.spell_mana_options(One, Two, sources[1]),
        vec![SpellMana::Printed]
    );
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Drannith Magistrate"));
    assert!(g.spell_mana_options(One, Two, sources[1]).is_empty());
    assert!(
        g.cast_from_with_mana(One, sources[1], Two.into(), 0, discount)
            .is_err()
    );
    assert_eq!(g.player(Two).exile.len(), 1);
}

#[test]
fn casting_a_zero_mana_spell_preserves_an_optional_once_per_turn_grant_unless_chosen() {
    let mut initial = Game::new([
        player(&["As Foretold"], &["Memnite", "Lightning Bolt"]),
        player(&[], &[]),
    ]);
    initial.resolve_stack().unwrap();
    initial.phase = Phase::Main1;
    for spend in [false, true] {
        let mut g = initial.clone();
        let source = CastFrom::Hand(0);
        if spend {
            let grant = g.spell_mana_options(One, One, source)[1];
            g.cast_from_with_mana(One, source, Target::None, 0, grant)
                .unwrap();
        } else {
            g.cast_from(source, Target::None).unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(
            g.spell_mana_options(One, One, source).len(),
            if spend { 1 } else { 2 }
        );
        assert_eq!(g.cast_from(source, Two).is_ok(), !spend);
    }
}

#[test]
fn replacing_a_commanders_mana_cost_still_requires_its_commander_tax() {
    let p = player(&["As Foretold", "Island"], &[]);
    let mut g = Game::commander_game(
        [p, player(&[], &[])],
        [
            vec![card("Isamaru, Hound of Konda")],
            vec![card("Yargle, Glutton of Urborg")],
        ],
    )
    .unwrap();
    g.resolve_top().unwrap();
    g.advance().unwrap();
    let source = CastFrom::Command(0);
    let discount = g.spell_mana_options(One, One, source)[1];
    g.cast_from_with_mana(One, source, Target::None, 0, discount)
        .unwrap();
    g.resolve_top().unwrap();
    let dog = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, dog, Destination::Graveyard)
        .unwrap();
    while g.turn < 3 || g.phase != Phase::Main1 {
        g.advance().unwrap();
        g.resolve_stack().unwrap();
    }
    assert!(
        g.cast_from_with_mana(One, source, Target::None, 0, discount)
            .is_err()
    );
    assert!(!g.player(One).battlefield[1].tapped);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    g.cast_from_with_mana(One, source, Target::None, 0, discount)
        .unwrap();
    assert_eq!(g.player(One).commanders[0].command_casts, 2);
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
fn flashback_cannot_combine_a_sacrifice_cost_with_a_second_alternate_cost() {
    use forge_native::game::SpellMana;
    let mut p = player(&["As Foretold", "Grizzly Bears"], &["Lightning Bolt"]);
    p.graveyard.push(card("Cabal Therapy"));
    let mut g = Game::new([p, player(&[], &["Shock"])]);
    g.resolve_stack().unwrap();
    g.phase = Phase::Main1;
    let source = CastFrom::Flashback {
        index: 0,
        sacrifice: g.player(One).battlefield[1].id,
    };
    let discount = g.spell_mana_options(One, One, CastFrom::Hand(0))[1];
    assert!(
        g.cast_from_with_mana(One, source, Two.into(), 0, discount)
            .is_err()
    );
    assert!(
        g.cast_from_with_mana(One, source, Two.into(), 0, SpellMana::WithoutMana)
            .is_err()
    );
    assert_eq!(g.player(One).battlefield.len(), 2);
    g.cast_from(source, Two).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Cabal Therapy");
    assert!(
        g.cast_from_with_mana(One, CastFrom::Hand(0), Two.into(), 0, discount)
            .is_ok()
    );
}
