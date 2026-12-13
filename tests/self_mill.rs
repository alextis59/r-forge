use forge_native::{
    catalog::Catalog,
    duel::{parse_card, plan_main_casts},
    game::{
        Card, CastFrom, Game, GraveyardTriggerOrder, Outcome, Phase, Player,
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
fn cards(names: &[&str]) -> Vec<Card<'static>> {
    names.iter().map(|s| card(s)).collect()
}
fn board(lands: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for s in lands {
        p.put_in_play(card(s));
    }
    p.hand = cards(hand);
    p
}
fn dig_board() -> Game<'static> {
    let p = board(&["Swamp", "Swamp", "Swamp", "Swamp"], &["Balustrade Spy"]);
    let mut q = board(&["Swamp", "Undercity Informer"], &[]);
    q.library = cards(&[
        "Plains",
        "Island",
        "Narcomoeba",
        "Forest",
        "Narcomoeba",
        "Lightning Bolt",
    ]);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
#[test]
fn a_spy_target_is_set_before_priority_and_the_first_land_is_included() {
    let mut g = dig_board();
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(g.top_mill_target(), None);
    let mut other = g.clone();
    other
        .resolve_top_choosing_mill_targets(|caster| caster)
        .unwrap();
    assert_eq!(other.top_mill_target(), Some(One));
    other.resolve_top().unwrap();
    assert_eq!(other.player(Two).library.len(), 6);
    g.resolve_top().unwrap();
    assert_eq!(g.top_mill_target(), Some(Two));
    assert_eq!(g.player(Two).library.len(), 6);
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(Two)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Lightning Bolt", "Narcomoeba", "Forest"]
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_milled_return(false).unwrap();
    let host = g.player(Two).battlefield[1].id;
    assert!(
        g.activate_mill_outlet(Two, host, g.player(Two).battlefield[0].id, Two)
            .is_err()
    );
    assert!(!g.player(Two).battlefield[0].tapped);
    g.activate_mill_outlet(Two, host, host, Two).unwrap();
    assert_eq!(g.top_mill_target(), Some(Two));
    assert_eq!(g.player(Two).battlefield.len(), 1);
    assert_eq!(g.player(Two).library.len(), 3);
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(Two).library.len(), 1);
    assert_eq!(
        g.player(Two).battlefield.last().unwrap().card.name,
        "Narcomoeba"
    );
}
#[test]
fn the_full_spy_line_survives_an_empty_library_until_the_oracle_win() {
    let mut p = board(&["Swamp", "Swamp", "Swamp", "Swamp"], &["Balustrade Spy"]);
    p.library = cards(&[
        "Balustrade Spy",
        "Balustrade Spy",
        "Lightning Bolt",
        "Lightning Bolt",
        "Lightning Bolt",
        "Undercity Informer",
        "Narcomoeba",
        "Narcomoeba",
        "Dread Return",
        "Bridge from Below",
        "Thassa's Oracle",
    ]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    assert!(plan_main_casts(&g, 1).unwrap().is_empty());
    g.phase = Phase::Main2;
    assert!(g.library_out_plan(One).active());
    assert_eq!(
        plan_main_casts(&g, 3)
            .unwrap()
            .iter()
            .map(|a| a.name)
            .collect::<Vec<_>>(),
        ["Balustrade Spy", "Dread Return"]
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_with_responses().unwrap();
    let me = g.player(One);
    assert!(me.library.is_empty());
    assert_eq!(g.outcome, Outcome::InProgress);
    let sacrifices: Vec<_> = me
        .battlefield
        .iter()
        .filter(|b| b.power_toughness().is_some())
        .map(|b| b.id)
        .collect();
    let i = me
        .graveyard
        .iter()
        .position(|c| c.name == "Dread Return")
        .unwrap();
    let source = CastFrom::FlashbackThree {
        index: i,
        sacrifices: sacrifices.try_into().unwrap(),
    };
    let (_, target) = g.dread_return_win(One, [source]).unwrap();
    g.cast_from(source, target).unwrap();
    assert_eq!(g.stack_size(), 4);
    for count in 1..=3 {
        g.resolve_top().unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.is_token && b.card.has_type("Zombie"))
                .count(),
            count
        );
    }
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
}
#[test]
fn simultaneous_death_trigger_order_changes_the_number_of_zombies() {
    for (order, wanted) in [
        (GraveyardTriggerOrder::TokensFirst, 2),
        (GraveyardTriggerOrder::ExileFirst, 0),
    ] {
        let mut p = board(
            &["Grizzly Bears", "Plains", "Plains", "Plains", "Plains"],
            &["Wrath of God"],
        );
        p.graveyard = cards(&["Bridge from Below", "Bridge from Below"]);
        p.graveyard_trigger_order = order;
        let q = board(&["Grizzly Bears"], &[]);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.stack_size(), 4);
        g.resolve_with_responses().unwrap();
        let p = g.player(One);
        assert_eq!(
            p.exile
                .iter()
                .filter(|c| c.name == "Bridge from Below")
                .count(),
            2
        );
        assert_eq!(
            p.battlefield.iter().filter(|b| b.card.is_token).count(),
            wanted
        );
    }
}
#[test]
fn a_removed_bridge_does_not_trigger_from_exile_or_apply_an_old_graveyard_trigger() {
    let mut p = board(&["Undercity Informer", "Swamp"], &[]);
    p.graveyard = cards(&["Bridge from Below", "Bridge from Below"]);
    let host = p.battlefield[0].id;
    let mut g = Game::new([p, Player::default()]);
    g.activate_mill_outlet(One, host, host, Two).unwrap();
    assert_eq!(g.stack_size(), 3);
    g.exile_from_graveyard(One, 0).unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        1
    );
}
#[test]
fn only_a_nontoken_of_the_bridge_owner_makes_a_zombie_but_an_opposing_token_exiles_it() {
    for owner in [One, Two] {
        let mut p = Player::default();
        p.graveyard = cards(&["Bridge from Below"]);
        let mut q = Player::default();
        let who = if owner == One { &mut p } else { &mut q };
        who.put_in_play(card("Grizzly Bears"));
        let body = who.battlefield.last_mut().unwrap();
        body.card.is_token = true;
        let id = body.id;
        let mut g = Game::new([p, q]);
        g.move_from_battlefield(owner, id, forge_native::game::Destination::Graveyard)
            .unwrap();
        assert_eq!(g.stack_size(), usize::from(owner == Two));
        g.resolve_with_responses().unwrap();
        assert_eq!(g.player(One).exile.len(), usize::from(owner == Two));
        assert!(g.player(One).battlefield.is_empty());
    }
}
#[test]
fn spy_payment_matches_forges_choice_to_keep_one_source_of_each_color() {
    for lands in [
        ["Island", "Island", "Swamp", "Swamp", "Swamp", "Swamp"],
        ["Swamp", "Swamp", "Swamp", "Swamp", "Island", "Island"],
    ] {
        let mut p = board(&lands, &["Balustrade Spy", "Thassa's Oracle"]);
        p.library = cards(&["Undercity Informer"; 3]);
        p.library.extend(cards(&["Lightning Bolt"; 7]));
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        assert!(plan_main_casts(&g, 1).unwrap().is_empty());
        g.phase = Phase::Main2;
        assert!(g.library_out_plan(One).active());
        assert_eq!(
            plan_main_casts(&g, 2)
                .unwrap()
                .iter()
                .map(|step| step.name)
                .collect::<Vec<_>>(),
            ["Balustrade Spy"]
        );
        g.try_ai_cast(CastFrom::Hand(0), |_| Target::None).unwrap();
        g.resolve_with_responses().unwrap();
        assert!(g.player(One).library.is_empty());
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.name == "Island" && !b.tapped)
                .count(),
            1
        );
        assert!(g.try_ai_cast(CastFrom::Hand(0), |_| Target::None).is_err());
        assert_eq!(g.outcome, Outcome::InProgress);
    }
}

#[test]
fn spirit_guides_can_fund_the_full_spy_line_without_lands() {
    let mut p = board(
        &["Lotus Petal"],
        &[
            "Elvish Spirit Guide",
            "Simian Spirit Guide",
            "Balustrade Spy",
            "Simian Spirit Guide",
        ],
    );
    p.library = cards(&[
        "Balustrade Spy",
        "Undercity Informer",
        "Undercity Informer",
        "Narcomoeba",
        "Narcomoeba",
        "Dread Return",
        "Thassa's Oracle",
        "Bridge from Below",
    ]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    assert!(plan_main_casts(&g, 1).unwrap().is_empty());
    g.phase = Phase::Main2;
    assert!(g.library_out_plan(One).active());
    assert_eq!(
        plan_main_casts(&g, 2)
            .unwrap()
            .iter()
            .map(|step| step.name)
            .collect::<Vec<_>>(),
        ["Balustrade Spy", "Dread Return"]
    );
    g.try_ai_cast(CastFrom::Hand(2), |_| Target::None).unwrap();
    let p = g.player(One);
    assert!(p.hand.is_empty() && p.mana_pool.is_empty() && p.battlefield.is_empty());
    assert_eq!(p.exile.len(), 3);
    assert_eq!(p.graveyard[0].name, "Lotus Petal");
    g.resolve_with_responses().unwrap();
    let decisions = plan_main_casts(&g, 1).unwrap();
    g.try_ai_cast(decisions[0].source, |_| decisions[0].target)
        .unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
fn hand_sources_preserve_color_and_cannot_pay_for_their_own_creature_spell() {
    let p = board(
        &["Forest", "Forest"],
        &[
            "Simian Spirit Guide",
            "Elvish Spirit Guide",
            "Lightning Bolt",
        ],
    );
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    assert!(g.cast_main(0, Target::None).is_err());
    assert_eq!(g.player(One).hand.len(), 3);
    g.cast_main(2, Target::Player(Two)).unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Simian Spirit Guide");
    assert_eq!(g.player(One).hand[0].name, "Elvish Spirit Guide");
    assert!(g.cast_main(0, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
}

#[test]
fn activating_a_guide_adds_mana_immediately_and_the_phase_change_empties_it() {
    let p = board(&["Elvish Spirit Guide"], &["Simian Spirit Guide", "Forest"]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    assert!(g.activate_hand_exile_mana(One, 1).is_err());
    g.activate_hand_exile_mana(One, 0).unwrap();
    assert_eq!(g.player(One).mana_pool, [8]);
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).exile[0].name, "Simian Spirit Guide");
    assert_eq!(g.player(One).available_mana_estimate(), 1);
    g.advance().unwrap();
    assert!(g.player(One).mana_pool.is_empty());
    assert_eq!(g.player(One).available_mana_estimate(), 0);
}

#[test]
fn hand_mana_and_an_additional_discard_require_distinct_cards() {
    for explicit in [true, false] {
        let p = board(&["Mountain"], &["Tormenting Voice", "Simian Spirit Guide"]);
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        let result = if explicit {
            g.cast_discarding(One, CastFrom::Hand(0), Target::None, 0, &[1])
        } else {
            g.cast_main(0, Target::None)
        };
        assert!(result.is_err());
        let p = g.player(One);
        assert!(p.exile.is_empty() && p.graveyard.is_empty() && !p.battlefield[0].tapped);
        assert_eq!(p.hand.len(), 2);
    }
    for (hand, spell, discard) in [
        (
            [
                "Elvish Spirit Guide",
                "Tormenting Voice",
                "Simian Spirit Guide",
            ],
            1,
            0,
        ),
        (
            [
                "Elvish Spirit Guide",
                "Simian Spirit Guide",
                "Tormenting Voice",
            ],
            2,
            0,
        ),
        (
            [
                "Tormenting Voice",
                "Simian Spirit Guide",
                "Elvish Spirit Guide",
            ],
            0,
            2,
        ),
    ] {
        let mut p = board(&["Mountain"], &hand);
        p.library = cards(&["Forest", "Island"]);
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.cast_discarding(One, CastFrom::Hand(spell), Target::None, 0, &[discard])
            .unwrap();
        let p = g.player(One);
        assert!(p.hand.is_empty());
        assert_eq!(p.graveyard[0].name, "Elvish Spirit Guide");
        assert_eq!(p.exile[0].name, "Simian Spirit Guide");
        g.resolve_with_responses().unwrap();
        assert_eq!(g.player(One).hand.len(), 2);
    }
}

#[test]
fn cycling_uses_the_right_hand_card_after_exiling_a_guide() {
    let mut p = board(
        &[],
        &[
            "Simian Spirit Guide",
            "Forgotten Cave",
            "Elvish Spirit Guide",
        ],
    );
    p.library = cards(&["Island"]);
    let mut g = Game::new([p, Player::default()]);
    g.cycle(One, 1).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Forgotten Cave");
    assert_eq!(g.player(One).exile.len(), 1);
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
    assert_eq!(g.player(One).hand[1].name, "Island");
}

#[test]
fn automatic_payment_spends_renewable_mana_before_a_guide() {
    let p = board(&["Mountain"], &["Simian Spirit Guide", "Lightning Bolt"]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(1, Target::Player(Two)).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert!(g.player(One).exile.is_empty());
    assert_eq!(g.player(One).hand[0].name, "Simian Spirit Guide");
}

#[test]
fn poxwalkers_returns_from_its_own_flashback_sacrifice_before_the_spell_resolves() {
    let mut p = board(&["Poxwalkers"], &[]);
    p.graveyard = cards(&["Cabal Therapy", "Poxwalkers"]);
    let mut opp = board(&[], &["Island"]);
    opp.graveyard = cards(&["Poxwalkers"]);
    let victim = p.battlefield[0].id;
    let mut g = Game::new([p, opp]);
    g.phase = Phase::Main1;
    g.cast_from(
        CastFrom::Flashback {
            index: 0,
            sacrifice: victim,
        },
        Target::Player(Two),
    )
    .unwrap();
    assert_eq!(g.stack_size(), 3);
    let mut removed = g.clone();
    removed.exile_from_graveyard(One, 0).unwrap();
    removed.resolve_with_responses().unwrap();
    assert_eq!(removed.player(One).battlefield.len(), 1);
    assert!(
        removed
            .player(One)
            .exile
            .iter()
            .any(|c| c.name == "Poxwalkers")
    );
    g.resolve_top().unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(g.player(Two).battlefield.is_empty());
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .all(|b| b.id != victim && b.tapped && b.summoning_sick && b.card.name == "Poxwalkers")
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Cabal Therapy");
}

#[test]
fn the_cast_zone_controls_poxwalkers_even_for_a_free_cast_or_commander() {
    let mut p = board(&["Plains"], &["Memnite"]);
    p.graveyard = cards(&["Poxwalkers"]);
    let mut g = Game::commander_game(
        [p, Player::default()],
        [
            cards(&["Isamaru, Hound of Konda"]),
            cards(&["Yargle, Glutton of Urborg"]),
        ],
    )
    .unwrap();
    g.phase = Phase::Main1;
    g.cast_without_paying(One, 0, Target::None).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Poxwalkers");
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    let returning = g.player(One).battlefield.last().unwrap();
    assert_eq!(returning.card.name, "Poxwalkers");
    assert!(returning.tapped);
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Isamaru, Hound of Konda"
    );
}
