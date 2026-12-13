use super::*;
use forge_native::mana::Color::{Black, Blue, Green, White};

#[test]
fn canceling_a_fixed_filter_undoes_its_fee_and_preserves_preexisting_mana() {
    for prefloated in [false, true] {
        let mut g = game(
            player(&["Swamp", "Dimir Signet"], &["Walking Corpse"]),
            player(&[], &[]),
        );
        if prefloated {
            g.activate_mana(One, 0, Black, None).unwrap();
        }
        let mut pay = g.begin_spell_payment(One, 0).unwrap();
        let mana = pay.activate_filter(One, 1, 0, &[Blue, Black]).unwrap();
        assert!(mana.iter().all(|&u| pay.from_undoable_ability(u)));
        pay.pay(&mana).unwrap();
        assert!(pay.can_cast(Target::None, 0));
        drop(pay);
        assert_eq!(g.player(One).battlefield[0].tapped, prefloated);
        assert!(!g.player(One).battlefield[1].tapped);
        assert_eq!(g.player(One).mana_pool.len(), usize::from(prefloated));
    }
}

#[test]
fn irreversible_fees_keep_only_the_activations_they_used() {
    let board = ["Swamp", "Swamp", "Cabal Coffers", "Island", "Dimir Signet"];
    let mut g = game(player(&board, &["Walking Corpse"]), player(&[], &[]));
    let mut pay = g.begin_spell_payment(One, 0).unwrap();
    let black = pay.activate(One, 2, Black, None).unwrap();
    let blue = pay.activate(One, 3, Blue, None).unwrap();
    pay.pay(&[black[0], blue[0]]).unwrap();
    assert!(pay.can_cast(Target::None, 0));
    pay.cancel();
    assert_eq!(g.player(One).mana_pool, [4, 4]);
    assert!(g.player(One).battlefield[..3].iter().all(|b| b.tapped));
    assert!(g.player(One).battlefield[3..].iter().all(|b| !b.tapped));

    let mut pay = g.begin_spell_payment(One, 0).unwrap();
    let mana = pay.activate_filter(One, 4, 0, &[Blue, Black]).unwrap();
    pay.pay(&mana).unwrap();
    pay.cast(Target::None, 0).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Walking Corpse"
    );
    assert_eq!(g.player(One).mana_pool, [4]);
}

#[test]
fn assist_can_pay_generic_mana_and_returns_each_players_mana_on_failure() {
    let build = || {
        game(
            player(&["Forest"], &["Charging Binox"]),
            player(&["Island"], &[]),
        )
    };
    let mut g = build();
    let mut pay = g.begin_spell_payment(One, 0).unwrap();
    let foreign = pay.activate(Two, 0, Blue, None).unwrap();
    pay.pay(&foreign).unwrap();
    assert!(!pay.can_cast(Target::None, 0));
    assert!(pay.cast(Target::None, 0).is_err());
    assert!(!g.player(Two).battlefield[0].tapped);
    let mut p = player(&["Forest"], &["Charging Binox"]);
    for _ in 0..6 {
        p.put_in_play(card("Wastes"));
    }
    let mut g = game(p, player(&["Island", "Forest"], &[]));
    for id in 1..=6 {
        g.activate_mana(One, id, forge_native::mana::Color::Colorless, None)
            .unwrap();
    }
    let mut pay = g.begin_spell_payment(One, 0).unwrap();
    assert!(pay.pay(&foreign).is_err());
    let mut own: Vec<_> = pay.floating(One).collect();
    let helper_blue = pay.activate(Two, 0, Blue, None).unwrap();
    let helper_green = pay.activate(Two, 1, Green, None).unwrap();
    own.extend(helper_blue);
    own.extend(helper_green);
    pay.pay(&own).unwrap();
    assert!(!pay.can_cast(Target::None, 0));
    pay.cancel();
    assert_eq!(g.player(One).mana_pool, [32; 6]);
    assert!(g.player(Two).battlefield.iter().all(|b| !b.tapped));
    let mut pay = g.begin_spell_payment(One, 0).unwrap();
    let mut selected: Vec<_> = pay.floating(One).collect();
    selected.extend(pay.activate(One, 0, Green, None).unwrap());
    selected.extend(pay.activate(Two, 0, Blue, None).unwrap());
    pay.pay(&selected).unwrap();
    assert!(pay.can_cast(Target::None, 0));
    pay.cast(Target::None, 0).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Charging Binox"
    );
    assert!(g.player(Two).mana_pool.is_empty());
    assert!(g.player(Two).battlefield[0].tapped);
}

#[test]
fn fixed_and_opponent_only_random_discard_use_the_hand_at_resolution() {
    for (name, loss) in [
        ("Hymn to Tourach", 2),
        ("Specter's Wail", 1),
        ("Mind Knives", 1),
        ("Stupor", 2),
    ] {
        let mut g = game(
            player(&["Swamp"; 4], &[name]),
            player(&[], &["Plains", "Island", "Forest"]),
        );
        if matches!(name, "Mind Knives" | "Stupor") {
            assert!(g.cast_main(0, One).is_err());
        }
        g.cast_main(0, Two).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).hand.len(), 3 - loss);
        assert_eq!(g.player(Two).graveyard.len(), loss);
    }
    let mut g = game(
        player(&["Swamp"; 2], &["Hymn to Tourach", "Island"]),
        player(&[], &[]),
    );
    g.cast_main(0, One).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Island", "Hymn to Tourach"]
    );
}

#[test]
fn overpayment_invalid_filters_and_reusing_a_unit_are_atomic() {
    let mut g = game(
        player(&["Plains", "Dimir Signet", "Swamp"], &["Dark Ritual"]),
        player(&[], &[]),
    );
    let mut pay = g.begin_spell_payment(One, 0).unwrap();
    assert!(pay.activate_filter(One, 1, 0, &[White, White]).is_err());
    assert!(pay.game().player(One).battlefield.iter().all(|b| !b.tapped));
    let black = pay.activate(One, 2, Black, None).unwrap()[0];
    assert!(pay.pay(&[black, black]).is_err());
    let white = pay.activate(One, 0, White, None).unwrap()[0];
    pay.pay(&[black, white]).unwrap();
    assert!(!pay.can_cast(Target::None, 0));
    assert!(pay.cast(Target::None, 0).is_err());
    assert!(g.player(One).mana_pool.is_empty());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    assert_eq!(g.player(One).hand[0].name, "Dark Ritual");
}

#[test]
fn the_target_can_pay_to_prevent_only_the_optional_discard() {
    fn flay(lands: &[&str]) -> Game<'static> {
        let mut g = game(
            player(&["Swamp"; 4], &["Flay"]),
            player(lands, &["Forest"; 3]),
        );
        g.cast_main(0, Two).unwrap();
        g
    }
    let mut g = flay(&[]);
    assert!(g.resolve_discard_payment(true).is_err());
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(Two).hand.len(), 3);
    g.resolve_discard_payment(false).unwrap();
    assert_eq!(g.player(Two).hand.len(), 1);
    let mut g = flay(&["Plains"]);
    g.resolve_discard_payment(true).unwrap();
    assert!(g.player(Two).battlefield[0].tapped);
    assert_eq!(g.player(Two).hand.len(), 2);

    let mut g = game(
        player(&["Mountain"; 2], &["Skullscorch"]),
        player(&["Plains"], &["Forest", "Forest", "Forest"]),
    );
    g.cast_main(0, Two).unwrap();
    let mut decline = g.clone();
    decline.resolve_discard_payment(false).unwrap();
    assert_eq!(decline.player(Two).life, 20);
    assert_eq!(decline.player(Two).hand.len(), 1);
    // Bandage uses a one-damage prevention shield and draws a card.
    use forge_native::game::card_identity::PlayerZone;
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Bandage"));
    g.cast_hand_with_mana(
        Two,
        3,
        Target::Player(Two),
        0,
        forge_native::game::SpellMana::Printed,
    )
    .unwrap();
    g.resolve_top().unwrap();
    g.resolve_discard_payment(true).unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(g.player(Two).hand.len(), 4);
}

#[test]
fn delirium_uses_distinct_types_in_the_casters_graveyard_at_resolution() {
    use forge_native::game::card_identity::PlayerZone;
    for threshold in [false, true] {
        let mut p = player(&["Swamp"; 2], &["Whispers of Emrakul"]);
        p.graveyard
            .extend(["Ornithopter", "Swamp", "Forest"].map(card));
        let mut g = game(p, player(&[], &["Plains"; 3]));
        assert!(g.cast_main(0, One).is_err());
        g.cast_main(0, Two).unwrap();
        g.add_card_to_zone(
            if threshold { One } else { Two },
            PlayerZone::Graveyard,
            card("Shock"),
        );
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).hand.len(), if threshold { 1 } else { 2 });
    }
}

#[test]
fn resounding_screams_cycling_trigger_can_be_countered_independently_of_the_draw() {
    let board = [
        "Swamp", "Island", "Mountain", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp",
    ];
    for which in [0, 1] {
        let mut g = game(
            player(&board, &["Resounding Scream"]),
            player(&[], &["Stifle", "Forest", "Plains", "Island"]),
        );
        g.cycle_targeting(One, 0, Two).unwrap();
        assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
        assert_eq!(g.player(One).graveyard[0].name, "Resounding Scream");
        let ids: Vec<_> = g.abilities_on_stack().map(|a| a.id).collect();
        assert_eq!(ids.len(), 2);
        g.cast_without_paying(Two, 0, Target::Ability(ids[which]))
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).hand.len(), which);
        assert_eq!(g.player(Two).hand.len(), if which == 0 { 1 } else { 3 });
    }
    let mut g = game(
        player(&board, &["Resounding Scream", "Island", "Mountain"]),
        player(&[], &[]),
    );
    g.cycle_targeting(One, 0, One).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).hand.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Plains");
}

#[test]
fn restricted_mana_remembers_its_type_and_lions_eye_diamond_requires_priority() {
    use forge_native::game::{Phase, cast_restriction::EntryChoice};
    let p = player(
        &["Mountain", "Lion's Eye Diamond"],
        &["Cavern of Souls", "Grizzly Bears", "Shock"],
    );
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.with_entry_choices(&[(One, EntryChoice::CreatureType("Bear"))], |g| {
        g.play_land(0)
    })
    .unwrap();
    g.activate_mana(One, 2, Green, None).unwrap();
    let mut pay = g.begin_spell_payment(One, 1).unwrap();
    assert!(pay.activate(One, 1, Black, None).is_err());
    let restricted = pay.floating(One).next().unwrap();
    pay.pay(&[restricted]).unwrap();
    assert!(!pay.can_cast(Target::Player(Two), 0));
    pay.cancel();
    assert_eq!(g.player(One).restricted_mana_pool.len(), 1);
    let mut pay = g.begin_spell_payment(One, 0).unwrap();
    let mut mana: Vec<_> = pay.floating(One).collect();
    mana.extend(
        pay.activate(One, 0, forge_native::mana::Color::Red, None)
            .unwrap(),
    );
    pay.pay(&mana).unwrap();
    pay.cast(Target::None, 0).unwrap();
    assert!(
        !g.spell_on_stack(g.top_spell_id().unwrap())
            .unwrap()
            .0
            .can_be_countered()
    );
}
