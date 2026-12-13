use super::*;
use forge_native::monte_carlo::DecisionOutcome::*;
use std::time::Duration;

#[test]
fn testSettingDefaultsToTrue() {
    assert!(forge_native::ai_profile::MatchPreferences::default().flat_monte_carlo);
}

#[test]
fn testIdenticalPlaysAreSampledOnlyOnce() {
    use forge_native::duel::{PriorityPlay, dedupe_rollout_plays};
    use forge_native::game::{Destination, card_identity::PlayerZone};
    let mut game = main_game(
        participant(&["Prodigal Sorcerer"; 2], &[], &[]),
        participant(&[], &[], &[]),
    );
    let plays: Vec<_> = game
        .player(Two)
        .battlefield
        .iter()
        .map(|b| {
            assert_eq!(b.card.tap_damage, Some(1));
            PriorityPlay::TapDamage {
                source: b.id,
                target: Target::None,
            }
        })
        .collect();
    assert_eq!(plays.len(), 2);
    assert_eq!(
        dedupe_rollout_plays(&game, Two, plays.clone()),
        vec![plays[0].clone()]
    );
    game.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Runeclaw Bear"),
    );
    // Expose the Bear's ordinary cast ability using its legal Rust source.
    let id = game.player(Two).battlefield.last().unwrap().id;
    game.move_from_battlefield(Two, id, Destination::Hand)
        .unwrap();
    let cast = PriorityPlay::Cast(CastFrom::Hand(0), Target::None);
    let mixed = plays.iter().cloned().chain([cast.clone()]);
    assert_eq!(
        dedupe_rollout_plays(&game, Two, mixed),
        vec![plays[0].clone(), cast]
    );
}

#[test]
fn testSimulationModesAreNotCombinedWithRollouts() {
    let mut g = main_game(
        participant(&["Mountain"; 2], &["Shock", "Runeclaw Bear"], &["Mountain"]),
        participant(&[], &[], &["Mountain"]),
    );
    let policy = AiPolicy {
        full_simulation: true,
        ..forge_native::ai_profile::MatchPreferences::default().policy()
    };
    let sessions = forge_native::ai_timeout::Sessions::default();
    let turn = g.turn;
    while g.turn == turn {
        forge_native::duel::play_ai_phase(&mut g, &sessions, &[AiPolicy::default(), policy], 42)
            .unwrap();
    }
    assert!(g.player(Two).monte_carlo.last_outcome().is_none());
}
#[test]
fn testCircuitBreakerSwitchesMonteCarloOffAfterRepeatedErrors() {
    let mut game = Game::new([player(), player()]);
    assert!(!game.player(Two).monte_carlo.is_tripped(game.turn));
    for _ in 0..2 {
        game.record_search(Two, Error, Duration::ZERO);
    }
    assert!(!game.player(Two).monte_carlo.is_tripped(game.turn));
    game.record_search(Two, Error, Duration::ZERO);
    assert!(game.player(Two).monte_carlo.is_tripped(game.turn));
}
#[test]
fn testCircuitBreakerTripsOnlyOnConsecutiveSlowDecisions() {
    let mut game = Game::new([player(), player()]);
    for reason in [TooSlow, TooSlow, TooSlow, Completed, NoTime, NoTime, NoTime] {
        game.record_search(Two, reason, Duration::ZERO);
    }
    assert!(!game.player(Two).monte_carlo.is_tripped(game.turn));
    game.record_search(Two, NoTime, Duration::ZERO);
    assert!(game.player(Two).monte_carlo.is_tripped(game.turn));
}

use forge_native::duel::{AiPolicy, SpellSearchReason, main_phase_with_limit, search_main_cast};
use forge_native::game::{CastFrom, Target};
use forge_native::monte_carlo::Config;

fn participant(board: &[&str], hand: &[&str], library: &[&str]) -> Player<'static> {
    let mut p = player();
    for name in board {
        p.put_in_play(installed_card(name));
    }
    p.hand = hand.iter().map(|n| installed_card(n)).collect();
    for _ in 0..12 {
        for name in library {
            p.library.push(installed_card(name));
        }
    }
    p
}
fn main_game(ai: Player<'static>, opp: Player<'static>) -> Game<'static> {
    let mut g = Game::with_starting_player([opp, ai], Two);
    g.phase = Phase::Main1;
    g
}
#[test]
fn testRolloutsNeverChangeTheRealGame() {
    let g = main_game(
        participant(
            &["Island"; 3],
            &[
                "Counterspell",
                "Divination",
                "Air Elemental",
                "Merfolk of the Pearl Trident",
            ],
            &["Island"],
        ),
        participant(&["Runeclaw Bear"], &["Shock"], &["Mountain"]),
    );
    let before = format!("{g:?}");
    let choice = search_main_cast(&g, &Config::default(), 83).unwrap();
    assert!(choice.samples > 0);
    assert_eq!(before, format!("{g:?}"));
    assert_eq!(g.outcome, Outcome::InProgress);
    if let Some((source, _)) = choice.action {
        assert!(matches!(source, CastFrom::Hand(1 | 3)));
    }
}
#[test]
fn testNoTimeLeftKeepsTheHeuristicChoice() {
    let g = main_game(
        participant(&["Mountain"; 2], &["Shock", "Runeclaw Bear"], &[]),
        participant(&["Runeclaw Bear"], &[], &[]),
    );
    let cfg = Config {
        budget: Duration::from_nanos(1),
        ..Default::default()
    };
    let start = std::time::Instant::now();
    let choice = search_main_cast(&g, &cfg, 11).unwrap();
    assert_eq!(
        choice.action,
        Some((CastFrom::Hand(0), Target::Player(One)))
    );
    assert!(start.elapsed() < Duration::from_secs(5));
}
#[test]
fn testDecisionStaysInsideItsBudget() {
    let g = main_game(
        participant(
            &[
                "Island", "Island", "Island", "Island", "Mountain", "Mountain",
            ],
            &[
                "Counterspell",
                "Divination",
                "Air Elemental",
                "Shock",
                "Runeclaw Bear",
            ],
            &["Island", "Mountain"],
        ),
        participant(&["Runeclaw Bear"; 2], &[], &["Mountain", "Runeclaw Bear"]),
    );
    let cfg = Config::default();
    let start = std::time::Instant::now();
    let result = search_main_cast(&g, &cfg, 42).unwrap();
    assert!(result.candidates > 0);
    assert!(start.elapsed() < cfg.budget * 6 + Duration::from_secs(3));
}
#[test]
fn testLethalLineEndsTheSearchEarly() {
    let mut opp = participant(&[], &[], &["Mountain"]);
    opp.life = 2;
    let g = main_game(participant(&["Mountain"], &["Shock"], &["Mountain"]), opp);
    let r = search_main_cast(&g, &Config::default(), 53).unwrap();
    assert_eq!(r.reason, SpellSearchReason::Wins);
    assert_eq!(r.action, Some((CastFrom::Hand(0), Target::Player(One))));
    assert_eq!(r.samples, 1);
}
#[test]
fn testPerPlayerOverrideBeatsTheGameSetting() {
    let mut g = main_game(
        participant(
            &["Island"; 3],
            &["Divination", "Merfolk of the Pearl Trident"],
            &["Island"],
        ),
        participant(&[], &[], &["Mountain"]),
    );
    g.set_rollout_override(Two, Some(false));
    let before = g.player(Two).monte_carlo.total_rollouts();
    let policy = AiPolicy {
        spell_search: Some(Config::default()),
        ..Default::default()
    };
    let turn = g.turn;
    while g.turn == turn {
        if matches!(g.phase, Phase::Main1 | Phase::Main2) {
            main_phase_with_limit(&mut g, policy, usize::MAX).unwrap();
        }
        g.advance().unwrap();
    }
    assert_eq!(g.player(Two).monte_carlo.total_rollouts(), before);
}
#[test]
fn testMajorityRuleKeepsTheHeuristicWhenNoLineClearlyWins() {
    let g = main_game(
        participant(&["Mountain"; 2], &["Raging Goblin", "Shock"], &["Mountain"]),
        participant(&[], &[], &["Mountain"]),
    );
    let cfg = Config {
        heuristic_bonus: 100000,
        ..Default::default()
    };
    let r = search_main_cast(&g, &cfg, 71).unwrap();
    assert!(r.candidates >= 2);
    assert_ne!(r.reason, SpellSearchReason::Override);
}

#[test]
fn testHiddenInfoShufflerKeepsKnownCardsAndZoneSizes() {
    let mut ai = participant(&[], &["Shock", "Mountain"], &[]);
    let mut opp = participant(&[], &["Island", "Counterspell", "Divination"], &[]);
    ai.library = vec![installed_card("Mountain"); 6];
    opp.library = vec![installed_card("Runeclaw Bear"); 6];
    let mut copy = main_game(ai, opp);
    let hand = |p: &Player<'static>| {
        p.hand
            .iter()
            .map(|c| c.name)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let known = hand(copy.player(Two));
    let hidden = hand(copy.player(One));
    let mut changed = false;
    for seed in 1..=30 {
        copy = copy.sample_hidden_for(Two, seed);
        assert_eq!(hand(copy.player(Two)), known);
        assert_eq!(copy.player(One).hand.len(), 3);
        assert_eq!(copy.player(One).library.len(), 6);
        assert_eq!(copy.player(Two).library.len(), 6);
        changed |= hand(copy.player(One)) != hidden;
    }
    assert!(changed);
}

#[test]
fn testProfileDefaultsAreSaneAndParse() {
    use forge_native::ai_profile::{Profile, defaults};
    for key in [
        "FLAT_MC_MAX_CANDIDATES",
        "FLAT_MC_ROLLOUTS_PER_CANDIDATE",
        "FLAT_MC_MAX_PLAYOUT_PLAYS",
        "FLAT_MC_DECISION_BUDGET_MS",
        "FLAT_MC_TURN_BUDGET_MS",
        "FLAT_MC_HEURISTIC_BONUS",
        "FLAT_MC_HOLD_MANA_WEIGHT",
    ] {
        defaults()[key].parse::<i32>().unwrap();
    }
    let cfg = Profile::installed("Default").unwrap().search_config();
    assert!(cfg.max_candidates >= 4);
    assert!(cfg.rollouts_per_candidate >= 3);
    assert!(cfg.budget <= Duration::from_millis(500));
    assert!(cfg.turn_budget <= Duration::from_secs(2));
}

#[test]
fn testHarderProfilesAreValidAndStrongerThanDefault() {
    use forge_native::ai_profile::{Profile, defaults};
    let profiles = ["Default", "Hard", "Hardest"].map(|name| Profile::installed(name).unwrap());
    for p in &profiles {
        for key in p.overrides().keys() {
            assert!(defaults().contains_key(key.as_str()), "{key}");
        }
        for (&key, &default) in defaults().iter().filter(|(k, _)| k.starts_with("FLAT_MC_")) {
            let val = p.value(key).unwrap().trim();
            if matches!(default, "true" | "false") {
                assert!(matches!(val, "true" | "false"), "{key}={val}");
            } else if default.parse::<i32>().is_ok() {
                val.parse::<i32>().unwrap();
            }
        }
    }
    for key in [
        "FLAT_MC_ROLLOUTS_PER_CANDIDATE",
        "FLAT_MC_DECISION_BUDGET_MS",
        "FLAT_MC_MAX_CANDIDATES",
    ] {
        let [default, hard, hardest] = profiles
            .each_ref()
            .map(|p| p.overrides()[key].parse::<i32>().unwrap());
        assert!(
            hard > default && hardest > hard,
            "{key}: {default}, {hard}, {hardest}"
        );
    }
}

fn matchup_player(land: &str, hand: &[&str], draws: &[&str], repeats: usize) -> Player<'static> {
    let mut p = participant(&[land; 2], hand, &[]);
    // Forge appends each test card to the bottom of the library; Rust draws by popping.
    p.library = draws
        .iter()
        .cycle()
        .take(draws.len() * repeats)
        .map(|name| installed_card(name))
        .collect();
    p.library.reverse();
    p
}

fn play_control_match(search: bool) {
    use forge_native::{ai_timeout::Sessions, duel::play_ai_phase};
    let control = matchup_player(
        "Island",
        &["Island", "Counterspell", "Divination"],
        &["Island", "Counterspell", "Divination", "Air Elemental"],
        10,
    );
    let beatdown = matchup_player(
        "Mountain",
        &["Mountain", "Raging Goblin", "Shock"],
        &["Mountain", "Raging Goblin", "Shock"],
        10,
    );
    let mut g = Game::with_starting_player([beatdown, control], Two);
    let sessions = Sessions::default();
    let policy = AiPolicy {
        spell_search: search.then(Config::default),
        ..Default::default()
    };
    let mut started = 0;
    for _ in 0..12 {
        if g.outcome != Outcome::InProgress {
            break;
        }
        let turn = g.turn;
        started += 1;
        while g.outcome == Outcome::InProgress && g.turn == turn {
            play_ai_phase(&mut g, &sessions, &[policy; 2], 42).unwrap();
        }
    }
    assert!(started > 0 && (g.turn >= 2 || g.outcome != Outcome::InProgress));
    let brains = [One, Two].map(|seat| &g.player(seat).monte_carlo);
    assert!(brains.iter().all(|b| b.errors() == 0));
    let samples: u64 = brains.iter().map(|b| b.total_rollouts()).sum();
    if search {
        assert!(samples > 0);
    } else {
        assert_eq!(samples, 0);
        assert!(brains.iter().all(|b| b.last_outcome().is_none()));
    }
}

#[test]
fn testControlDeckAgainstCreatureDeckPlaysWithoutErrors() {
    play_control_match(true);
}

#[test]
fn testSameMatchupStillWorksWithTheSettingOff() {
    play_control_match(false);
}

#[test]
fn testCopiedGamesNeverRunRollouts() {
    let g = main_game(participant(&["Mountain"], &[], &[]), player());
    let mut copy = g.sample_hidden_for(Two, 7);
    assert!(copy.is_search_simulation());
    assert!(!g.is_search_simulation());
    assert!(search_main_cast(&copy, &Config::default(), 7).is_err());
    copy.set_rollout_override(Two, Some(true));
    main_phase_with_limit(
        &mut copy,
        AiPolicy {
            spell_search: Some(Config::default()),
            ..Default::default()
        },
        1,
    )
    .unwrap();
    assert!(copy.player(Two).monte_carlo.last_outcome().is_none());
    assert_eq!(copy.player(Two).monte_carlo.total_rollouts(), 0);
}

#[test]
fn testBurnFinishWinsTheGame() {
    let mut opp = participant(&["Runeclaw Bear"], &[], &["Mountain"]);
    opp.life = 2;
    let mut g = main_game(participant(&["Mountain"], &["Shock"], &["Mountain"]), opp);
    let policy = AiPolicy {
        spell_search: Some(Config::default()),
        ..Default::default()
    };
    let sessions = forge_native::ai_timeout::Sessions::default();
    while g.outcome == Outcome::InProgress && g.phase != Phase::End {
        forge_native::duel::play_ai_phase(&mut g, &sessions, &[policy; 2], 79).unwrap();
    }
    assert_eq!(g.outcome, Outcome::Win(Two));
}

#[test]
fn testRiskAdjustmentPenalisesAnOpenCrackBack() {
    let mut ai = participant(&["Island"], &[], &[]);
    ai.life = 3;
    let mut g = main_game(ai, participant(&["Runeclaw Bear"; 3], &[], &[]));
    g.phase = Phase::Main2;
    let cfg = Config {
        risk_weight_percent: 100,
        ..Default::default()
    };
    assert!(forge_native::duel::risk_adjustment(&g, Two, &cfg) < 0);
    assert_eq!(
        forge_native::duel::risk_adjustment(
            &g,
            Two,
            &Config {
                risk_weight_percent: 0,
                ..cfg
            }
        ),
        0
    );
}
#[test]
fn testRiskAdjustmentIsZeroWhenNothingThreatens() {
    let mut g = main_game(participant(&["Island"], &[], &[]), player());
    g.phase = Phase::Main2;
    assert_eq!(
        forge_native::duel::risk_adjustment(&g, Two, &Config::default()),
        0
    );
}

#[test]
fn testComboHandsGetLongerPlayouts() {
    let mut p = participant(&[], &["Counterspell", "Divination", "Air Elemental"], &[]);
    assert!(!forge_native::monte_carlo::is_combo_like(&p));
    p.hand.extend(vec![installed_card("Dark Ritual"); 3]);
    assert!(forge_native::monte_carlo::is_combo_like(&p));
    assert_eq!(
        Config::default().playout_length(&p),
        Config::default().combo_playout_plays
    );
}
#[test]
fn testStormCardMakesAHandComboLike() {
    let p = participant(&[], &["Grapeshot"], &[]);
    assert!(forge_native::monte_carlo::is_combo_like(&p));
}
#[test]
fn testComboHandPlaysOutWithoutErrors() {
    let ai = participant(
        &["Swamp"; 3],
        &[
            "Dark Ritual",
            "Dark Ritual",
            "Dark Ritual",
            "Grapeshot",
            "Lightning Bolt",
        ],
        &["Swamp"],
    );
    let opp = participant(&["Runeclaw Bear"], &[], &["Mountain"]);
    let mut g = Game::with_starting_player([opp, ai], Two);
    let sessions = forge_native::ai_timeout::Sessions::default();
    let policy = AiPolicy {
        spell_search: Some(Config::default()),
        ..Default::default()
    };
    while g.outcome == Outcome::InProgress && g.turn <= 4 {
        forge_native::duel::play_ai_phase(&mut g, &sessions, &[policy; 2], 13).unwrap();
    }
    assert!(
        [One, Two]
            .iter()
            .all(|&s| g.player(s).monte_carlo.errors() == 0)
    );
}
#[test]
fn testBenchmarkMonteCarloVersusHeuristics() {
    let games: usize = std::env::var("FORGE_MC_BENCHMARK_GAMES")
        .map(|s| s.parse().expect("expected game count"))
        .unwrap_or(2);
    assert!(games > 0);
    let mut wins = [0; 2];
    for i in 0..games {
        let control = matchup_player(
            "Island",
            &[],
            &[
                "Island",
                "Counterspell",
                "Divination",
                "Air Elemental",
                "Cancel",
            ],
            12,
        );
        let beatdown = matchup_player(
            "Mountain",
            &[],
            &["Mountain", "Raging Goblin", "Shock", "Lightning Bolt"],
            12,
        );
        let mut g = Game::with_starting_player([beatdown, control], Two);
        let mc = if i % 2 == 0 { Two } else { One };
        g.set_rollout_override(mc, Some(true));
        g.set_rollout_override(mc.opponent(), Some(false));
        let policy = AiPolicy {
            decision_time: Duration::from_secs(5),
            ..Default::default()
        };
        let sessions = forge_native::ai_timeout::Sessions::default();
        while g.outcome == Outcome::InProgress && g.turn <= 40 {
            forge_native::duel::play_ai_phase(&mut g, &sessions, &[policy; 2], 42 + i as u64)
                .unwrap();
        }
        if let Outcome::Win(w) = g.outcome {
            wins[usize::from(w != mc)] += 1;
        }
        assert!(
            [One, Two]
                .iter()
                .all(|&s| g.player(s).monte_carlo.errors() == 0)
        );
        assert_eq!(g.player(mc.opponent()).monte_carlo.total_rollouts(), 0);
    }
    println!(
        "Monte Carlo {} – heuristics {} in {games} games",
        wins[0], wins[1]
    );
}
