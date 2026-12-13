use forge_native::monte_carlo::{Config, Line, prune_behind};
use std::time::Duration;
#[test]
fn gameDoesNotStartMaximized() {
    let game = forge_native::game::Game::new([super::player(), super::player()]);
    assert!(!game.match_strength.maximum);
}

#[test]
fn maximizedConfigRaisesSearchButKeepsJudgement() {
    let c = Config {
        max_candidates: 3,
        rollouts_per_candidate: 2,
        heuristic_bonus: 123,
        hold_mana_weight_percent: 77,
        ..Default::default()
    }
    .maximized();
    assert_eq!(
        (c.max_candidates, c.rollouts_per_candidate, c.extra_rounds),
        (8, 8, 6)
    );
    assert!(
        c.budget >= Duration::from_millis(1500)
            && c.turn_budget >= Duration::from_secs(6)
            && c.pruning
            && c.target_variants >= 3
    );
    assert_eq!((c.heuristic_bonus, c.hold_mana_weight_percent), (123, 77));
}
#[test]
fn maximizedConfigNeverLowersAProfileThatAsksForMore() {
    let c = Config {
        max_candidates: 8,
        rollouts_per_candidate: 10,
        budget: Duration::from_secs(5),
        ..Default::default()
    }
    .maximized();
    assert_eq!(
        (c.rollouts_per_candidate, c.budget),
        (10, Duration::from_secs(5))
    );
}
fn lines<const N: usize>(values: [&[i64]; N]) -> [Line; N] {
    values.map(|values| Line {
        samples: values.to_vec(),
        ..Line::default()
    })
}
#[test]
fn testClearlyWorseLinesArePrunedAndCloseOnesStay() {
    let mut l = lines([
        &[100, 110, 90, 100],
        &[400, 410, 390, 400],
        &[395, 405, 385, 395],
    ]);
    assert_eq!(prune_behind(&mut l, 80), 1);
    assert_eq!(l.map(|s| s.pruned), [true, false, false]);
}
#[test]
fn testNoisyLinesAreNotPrunedOnEqualMeans() {
    let mut l = lines([&[0, 1000], &[500, 500]]);
    assert_eq!(prune_behind(&mut l, 0), 0);
    assert!(l.iter().all(|s| !s.pruned));
}
#[test]
fn testHighVarianceGapIsNotPrunedButTheSameGapWithLowVarianceIs() {
    let mut l = lines([&[500, 800, 200], &[400, 100, 300]]);
    prune_behind(&mut l, 0);
    assert!(!l[1].pruned);
    let mut l = lines([&[500; 3], &[400; 3]]);
    prune_behind(&mut l, 0);
    assert!(l[1].pruned);
}
#[test]
fn testHeuristicBonusProtectsTheHeuristicLine() {
    for (bonus, expected) in [
        (0, [true, false]),
        (80, [false, true]),
        (60, [false, false]),
    ] {
        let mut l = lines([&[100; 3], &[150; 3]]);
        prune_behind(&mut l, bonus);
        assert_eq!(l.map(|s| s.pruned), expected);
    }
}
#[test]
fn testPruningNeedsTwoSamplesAndIgnoresInvalidAndPrunedLines() {
    let mut l = lines([&[0], &[1000]]);
    assert_eq!(prune_behind(&mut l, 0), 0);
    let mut l = lines([&[0; 3], &[1000; 3], &[100; 3]]);
    l[1].invalid = true;
    assert_eq!(prune_behind(&mut l, 0), 1);
    assert!(!l[1].pruned && !l[2].pruned);
    assert_eq!(prune_behind(&mut l, 0), 0);
}
#[test]
fn testPruningNeverLeavesFewerThanOneLine() {
    let mut l: Vec<_> = (0..6)
        .map(|i| Line {
            samples: vec![i * 10; 4],
            ..Line::default()
        })
        .collect();
    prune_behind(&mut l, 0);
    assert!(l.iter().any(|s| !s.pruned));
    assert!(!l[5].pruned);
}
#[test]
fn testAdaptivePlayoutGrowsWithTheHandAndCanBeSwitchedOff() {
    let mut ai = super::player();
    let bear = super::installed_card("Grizzly Bears");
    ai.hand.push(super::installed_card("Mountain"));
    ai.hand.extend(vec![bear.clone(); 2]);
    let mut cfg = Config {
        adaptive_playout: true,
        max_playout_plays: 6,
        combo_playout_plays: 14,
        ..Default::default()
    };
    assert_eq!(cfg.playout_length(&ai), 6);
    ai.hand.extend(vec![bear.clone(); 6]);
    assert!(!forge_native::monte_carlo::is_combo_like(&ai));
    assert_eq!(cfg.playout_length(&ai), 10);
    cfg.adaptive_playout = false;
    assert_eq!(cfg.playout_length(&ai), 6);
    ai.hand.extend(vec![bear; 12]);
    cfg.adaptive_playout = true;
    assert_eq!(cfg.playout_length(&ai), 14);
}

#[test]
fn testNewKnobsReadFromTheProfileAndDefaultToTheEnhancedBehaviour() {
    let cfg = forge_native::ai_profile::Profile::installed("Default")
        .unwrap()
        .search_config();
    assert!(cfg.pruning && cfg.category_hold && cfg.adaptive_playout);
    assert!((1..=10).contains(&cfg.extra_rounds));
}

#[test]
fn testProfilesDefineTheNewKnobsAndHarderMeansMoreExtraRounds() {
    let counts = ["Default", "Hard", "Hardest"].map(|name| {
        let p = forge_native::ai_profile::Profile::installed(name).unwrap();
        for key in [
            "FLAT_MC_PRUNING",
            "FLAT_MC_CATEGORY_HOLD",
            "FLAT_MC_ADAPTIVE_PLAYOUT",
        ] {
            assert!(
                matches!(p.overrides()[key].as_str(), "true" | "false"),
                "{name}: {key}"
            );
        }
        p.overrides()["FLAT_MC_EXTRA_ROUNDS"]
            .trim()
            .parse::<i32>()
            .unwrap()
    });
    assert!(counts[0] <= counts[1] && counts[1] <= counts[2]);
}

use super::{evaluation_card, installed_card, player};
use forge_native::{
    game::{
        Game, Player,
        Seat::{One, Two},
    },
    monte_carlo::{ControlFactor, HoldKind, hold_up_bonus},
};
#[test]
fn testHoldKindIsDecidedByWhatTheCardDoesNotByItsName() {
    use HoldKind::*;
    for (n, expected) in [
        ("Counterspell", Counter),
        ("Remove Soul", Counter),
        ("Lightning Bolt", Removal),
        ("Doom Blade", Removal),
        ("Disfigure", Removal),
        ("Giant Growth", Trick),
        ("Ambush Viper", FlashCreature),
        ("Brineborn Cutthroat", FlashCreature),
        ("Tishana's Tidebinder", FlashInteraction),
        ("Sister of Silence", FlashInteraction),
        ("Ertai Resurrected", FlashInteraction),
        ("Frilled Mystic", FlashInteraction),
        ("Mystic Snake", FlashInteraction),
        ("Spell Queller", FlashInteraction),
        ("Venser, Shaper Savant", FlashInteraction),
        ("Brainstorm", Other),
        ("Opt", Other),
    ] {
        assert_eq!(evaluation_card(n).hold.kind, expected, "{n}");
    }
}
fn held(
    name: &str,
    lands: (&str, usize),
    own: &[&str],
    opposing: &[&str],
    opp_hand: bool,
    categories: bool,
) -> i64 {
    let mut ai = player();
    let mut opp = player();
    for _ in 0..lands.1 {
        ai.put_in_play(installed_card(lands.0));
    }
    ai.hand.push(evaluation_card(name));
    for (p, board) in [(&mut ai, own), (&mut opp, opposing)] {
        for n in board {
            p.put_in_play(evaluation_card(n));
        }
    }
    if opp_hand {
        opp.hand.push(evaluation_card("Runeclaw Bear"));
    }
    let g = Game::with_starting_player([opp, ai], One);
    hold_up_bonus(
        &g,
        Two,
        &Config {
            category_hold: categories,
            ..Default::default()
        },
    )
}
#[test]
fn testHeldRemovalIsWorthMoreWhenThereIsSomethingToUseItOn() {
    let value =
        |opps: &[&str], cats| held("Lightning Bolt", ("Mountain", 2), &[], opps, false, cats);
    let no_target = value(&[], true);
    assert!(no_target > 0 && value(&["Runeclaw Bear"], true) > no_target);
    assert!(value(&["Runeclaw Bear"], false) > 0);
}
#[test]
fn testCounterspellIsOnlyWorthHoldingWhenTheOpponentHasCards() {
    let value = |hand| held("Counterspell", ("Island", 2), &[], &[], hand, true);
    assert_eq!(value(false), 0);
    assert!(value(true) > 0);
}
#[test]
fn testFlashEtbAbilityInteractionIsWorthHoldingAgainstNonManaAbilities() {
    let value = |opps: &[&str]| {
        held(
            "Tishana's Tidebinder",
            ("Island", 3),
            &[],
            opps,
            false,
            true,
        )
    };
    let empty = value(&[]);
    assert_eq!(value(&["Llanowar Elves"]), empty);
    assert!(value(&["Llanowar Elves", "Eladamri, Korvecdal"]) > empty);
}
#[test]
fn testFlashEtbAbilityInteractionIsWorthHoldingAgainstTriggeredAbilities() {
    let value = |opps: &[&str]| {
        held(
            "Tishana's Tidebinder",
            ("Island", 3),
            &[],
            opps,
            false,
            true,
        )
    };
    assert!(value(&["Soul Warden"]) > value(&[]));
}
#[test]
fn testSpellCounterFlashCreatureIsWorthHoldingWhenOpponentHasCards() {
    let value = |hand| held("Frilled Mystic", ("Island", 4), &[], &[], hand, true);
    assert!(value(true) > value(false));
}
#[test]
fn testHeldTrickNeedsACreatureToCast() {
    let value = |own: &[&str]| held("Giant Growth", ("Forest", 1), own, &[], false, true);
    assert!(value(&["Runeclaw Bear"]) > value(&[]));
}
fn library(cards: &[(&str, usize)]) -> Player<'static> {
    let mut p = player();
    for &(name, qty) in cards {
        p.library.extend(vec![evaluation_card(name); qty]);
    }
    p
}
#[test]
fn testBurnDeckIsNotMistakenForAControlDeck() {
    let p = library(&[
        ("Mountain", 16),
        ("Lightning Bolt", 4),
        ("Shock", 4),
        ("Goblin Guide", 4),
        ("Raging Goblin", 4),
        ("Hill Giant", 4),
    ]);
    assert_eq!(ControlFactor::for_player(&p, true).percent(), 100);
    assert_eq!(ControlFactor::for_player(&p, false).percent(), 175);
}
#[test]
fn testCounterspellDeckIsControl() {
    let p = library(&[
        ("Island", 16),
        ("Counterspell", 4),
        ("Mana Leak", 4),
        ("Air Elemental", 4),
    ]);
    for refined in [true, false] {
        assert_eq!(ControlFactor::for_player(&p, refined).percent(), 175);
    }
}
#[test]
fn testRemovalHeavyDeckWithFewCreaturesIsControl() {
    let p = library(&[
        ("Swamp", 16),
        ("Terror", 5),
        ("Doom Blade", 5),
        ("Disfigure", 5),
        ("Air Elemental", 5),
    ]);
    assert_eq!(ControlFactor::for_player(&p, true).percent(), 175);
}
#[test]
fn testCreatureOnlyDeckHoldsLessAndAnEmptyDeckIsNeutral() {
    assert_eq!(ControlFactor::for_player(&player(), true).percent(), 100);
    let p = library(&[
        ("Mountain", 16),
        ("Raging Goblin", 8),
        ("Goblin Guide", 8),
        ("Hill Giant", 8),
    ]);
    assert_eq!(ControlFactor::for_player(&p, true).percent(), 50);
}

fn strategic_board(land: &str, count: usize, hand: &[&str]) -> [Player<'static>; 2] {
    let mut p = player();
    for _ in 0..count {
        p.put_in_play(installed_card(land));
    }
    p.hand.extend(hand.iter().map(|n| installed_card(n)));
    [player(), p]
}
fn strategic(g: &[Player<'static>; 2]) -> i64 {
    forge_native::monte_carlo::strategic_adjustment(
        &Game::new(g.clone()),
        Two,
        Config::default().strategic_weight_percent,
    )
}
#[test]
fn extraCardInHandIsAGainAndAnExtraCardForTheOpponentADebt() {
    let mut g = strategic_board("Island", 4, &["Divination"]);
    let one = strategic(&g);
    g[1].hand.push(installed_card("Air Elemental"));
    let two = strategic(&g);
    assert!(two > one);
    g[0].hand.push(installed_card("Grizzly Bears"));
    assert!(strategic(&g) < two);
}
#[test]
fn cantripCostsLessThanItDraws() {
    let mut g = strategic_board("Island", 3, &["Opt"]);
    let before = strategic(&g);
    g[1].hand[0] = installed_card("Island");
    assert!(strategic(&g) >= before - 10);
}
#[test]
fn answerInHandIsWorthMoreWhenThereIsAThreatButNeverMoreThanTheCap() {
    let mut g = strategic_board("Swamp", 3, &["Doom Blade"]);
    let before = strategic(&g);
    g[0].put_in_play(installed_card("Serra Angel"));
    let gain = strategic(&g) - before;
    assert!(gain > 0 && gain <= 100);
}
#[test]
fn plainSmallCreatureOutclassedByTheOpponentIsWorthLessThanItsStats() {
    let mut g = strategic_board("Island", 0, &[]);
    g[1].put_in_play(installed_card("Merfolk of the Pearl Trident"));
    let open = strategic(&g);
    g[0].put_in_play(installed_card("Serra Angel"));
    assert!(strategic(&g) < open);
}
#[test]
fn selectionBonusOnlyForScryAndSurveilAndDig() {
    let g = strategic_board("Island", 0, &["Opt", "Shock"]);
    for c in &g[1].hand {
        let bonus = forge_native::monte_carlo::selection_bonus(
            c,
            Config::default().strategic_weight_percent,
        );
        if c.name == "Opt" {
            assert!(bonus > 0)
        } else {
            assert_eq!(bonus, 0)
        }
    }
}
#[test]
fn strategicTermsCanBeSwitchedOff() {
    let g = strategic_board("Island", 0, &["Divination"]);
    assert_eq!(
        forge_native::monte_carlo::strategic_adjustment(&Game::new(g), Two, 0),
        0
    );
}
#[test]
fn diversifyKeepsTheHeuristicChoiceAndMixesKinds() {
    let g = strategic_board(
        "Island",
        6,
        &[
            "Grizzly Bears",
            "Hill Giant",
            "Runeclaw Bear",
            "Divination",
            "Doom Blade",
        ],
    );
    let plays: Vec<_> = g[1].hand.iter().collect();
    let chosen = forge_native::monte_carlo::diversify(&plays, 3, |c| c);
    assert_eq!(chosen.len(), 3);
    assert!(std::ptr::eq(plays[0], chosen[0]));
    assert!(
        chosen.iter().any(|c| c.name == "Divination")
            && chosen.iter().any(|c| c.name == "Doom Blade")
    );
}

fn record_stats(
    s: &mut forge_native::monte_carlo::statistics::Statistics,
    reason: &str,
    rollouts: usize,
    millis: u64,
    decided_by_rollouts: bool,
    pruned: usize,
) {
    use forge_native::monte_carlo::statistics::Decision;
    s.record(
        Decision {
            reason,
            rollouts,
            decided_by_rollouts,
            pruned,
        },
        Duration::from_millis(millis),
    );
}

#[test]
fn testStatsCountDecisionsReasonsRolloutsAndPruning() {
    let mut s = forge_native::monte_carlo::statistics::Statistics::default();
    s.reset();
    record_stats(&mut s, "override", 12, 100, true, 2);
    record_stats(&mut s, "kept-heuristic", 8, 50, true, 0);
    record_stats(&mut s, "kept-heuristic", 0, 1, false, 0);
    assert_eq!(s.decisions, 3);
    assert_eq!(s.rollouts, 20);
    assert_eq!(s.pruned, 2);
    assert_eq!(s.reason_count("override"), 1);
    assert_eq!(s.reason_count("kept-heuristic"), 2);
    assert_eq!(s.reason_count("hold"), 0);
}
#[test]
fn testStatsPercentilesFollowTheDecisionTimes() {
    let mut s = forge_native::monte_carlo::statistics::Statistics::default();
    assert_eq!(s.percentile(95.), Duration::ZERO);
    for millis in 1..=100 {
        record_stats(&mut s, "kept-heuristic", 4, millis, true, 0);
    }
    for n in [50u32, 95, 100] {
        assert_eq!(
            s.percentile(f64::from(n)),
            Duration::from_millis(u64::from(n))
        );
    }
    assert!(s.percentile(0.) >= Duration::from_micros(999));
}
#[test]
fn testStatsTrackUnsimulatableCardsAndFailuresAndSummariseThem() {
    let mut s = forge_native::monte_carlo::statistics::Statistics::default();
    s.note_unsimulatable("Some Weird Card");
    s.note_unsimulatable("Some Weird Card");
    s.note_unsimulatable("Another Card");
    s.note_failure("java.lang.IllegalStateException: boom");
    assert_eq!(s.unsimulatable_cards(), 2);
    assert_eq!(s.failures, 1);
    record_stats(&mut s, "override", 4, 10, true, 1);
    let summary = s.summary();
    assert!(summary.starts_with("FLATMC-STATS decisions=1 "));
    for part in [
        "failures=1",
        "unsimulatableCards=2",
        "FLATMC-UNSIMULATABLE Some Weird Card=2",
        "FLATMC-FAILURES java.lang.IllegalStateException: boom=1",
        "FLATMC-REASONS override=1",
    ] {
        assert!(summary.contains(part), "{summary}");
    }
    s.reset();
    assert_eq!(s.decisions, 0);
    assert_eq!(s.failures, 0);
}
#[test]
fn testStatsHandleAnEmptyRunWithoutDividingByZero() {
    let mut s = forge_native::monte_carlo::statistics::Statistics::default();
    s.reset();
    let summary = s.summary();
    assert!(summary.starts_with("FLATMC-STATS decisions=0 "));
    assert!(!summary.contains("NaN"));
    assert!(!summary.contains("Infinity"));
}
