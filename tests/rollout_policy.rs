use forge_native::{
    ai_profile::MatchPreferences,
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_attack_with_policy, dedupe_rollout_plays, parse_card},
    game::{
        Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};

#[test]
fn match_preferences_follow_forge_boolean_and_override_rules() {
    let active = |s| MatchPreferences::parse(s).policy().spell_search.is_some();
    assert!(active(
        "# saved preferences\nUI_CURRENT_AI_PROFILE=Default\n"
    ));
    assert!(!active("MATCH_AI_FLAT_MONTE_CARLO=FALSE"));
    assert!(active(
        "MATCH_AI_FLAT_MONTE_CARLO=false\n MATCH_AI_FLAT_MONTE_CARLO=TRUE "
    ));
    assert!(!active("MATCH_AI_FLAT_MONTE_CARLO="));
    assert!(active("MATCH_AI_FLAT_MONTE_CARLO=false=ignored"));
}

#[test]
fn distinct_targets_survive_duplicate_sources_and_full_simulation_skips_attack_rollouts() {
    let db = Catalog::installed().unwrap();
    let card = |n| parse_card(db.get(n).unwrap()).unwrap();
    let mut player = Player::default();
    for _ in 0..2 {
        player.put_in_play(card("Prodigal Sorcerer"));
    }
    for b in &mut player.battlefield {
        b.summoning_sick = false;
    }
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Combat;
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Flying Men"));
    let (a, b) = (
        game.player(One).battlefield[0].id,
        game.player(One).battlefield[1].id,
    );
    let target = Target::Creature {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    let damage = |source, target| PriorityPlay::TapDamage { source, target };
    let first = damage(b, Target::Player(Two));
    let second = damage(a, target);
    let plays = [
        first.clone(),
        damage(a, Target::Player(Two)),
        second.clone(),
        damage(b, target),
    ];
    assert_eq!(dedupe_rollout_plays(&game, One, plays), [first, second]);
    game.set_rollout_override(One, Some(true));
    let policy = AiPolicy {
        full_simulation: true,
        attack_search: Some(Default::default()),
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    choose_attack_with_policy(&mut game, &Sessions::default(), policy, 42);
    assert_eq!(game.player(One).monte_carlo.last_outcome(), None);
}

#[test]
fn match_strength_enables_attack_search_and_simulation_copies_get_fresh_flags() {
    use forge_native::game::SimulationKind;
    let db = Catalog::installed().unwrap();
    let card = |n| parse_card(db.get(n).unwrap()).unwrap();
    let mut p = Player::default();
    p.put_in_play(card("Grizzly Bears"));
    p.put_in_play(card("Air Elemental"));
    for b in &mut p.battlefield {
        b.summoning_sick = false;
    }
    let mut q = Player::default();
    q.put_in_play(card("Hill Giant"));
    p.library = vec![card("Forest"); 10];
    q.library = vec![card("Island"); 10];
    let mut g = Game::new([p, q]);
    g.phase = Phase::Combat;
    g.match_strength.lite = true;
    for kind in [SimulationKind::Standard, SimulationKind::Rollout] {
        assert_eq!(
            g.simulation_copy(kind, true).match_strength,
            Default::default()
        );
    }
    let recorder = g.observe_searches();
    choose_attack_with_policy(&mut g, &Sessions::default(), AiPolicy::default(), 42);
    let s = recorder.snapshot();
    assert_eq!(s.decisions, 1);
    assert!(s.rollouts > 0);
    assert!(s.summary().contains("FLATMC-REASONS "));
    assert!(g.match_strength.lite);
}
