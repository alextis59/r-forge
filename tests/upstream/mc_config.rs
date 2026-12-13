use forge_native::monte_carlo::{Config, affordable_lines};
use std::{borrow::Cow, time::Duration};
fn limited() -> Config {
    Config {
        opponent_lookahead_percent: 35,
        lookahead_max_candidates: 3,
        max_candidates: 7,
        ..Default::default()
    }
}
#[test]
fn liteRaisesASmallProfileToThePhoneMinimums() {
    let c = Config {
        max_candidates: 1,
        rollouts_per_candidate: 1,
        budget: Duration::ZERO,
        turn_budget: Duration::ZERO,
        opponent_lookahead_percent: 0,
        ..Default::default()
    }
    .mobile_lite();
    assert_eq!((c.max_candidates, c.rollouts_per_candidate), (5, 3));
    assert_eq!(
        (c.budget, c.turn_budget),
        (Duration::from_millis(600), Duration::from_millis(2500))
    );
    assert_eq!(
        (c.opponent_lookahead_percent, c.lookahead_max_candidates),
        (35, 3)
    );
    assert!(c.pruning);
}
#[test]
fn liteNeverLowersWhatTheProfileAlreadyHas() {
    let c = Config {
        max_candidates: 9,
        rollouts_per_candidate: 12,
        budget: Duration::from_secs(10),
        turn_budget: Duration::from_secs(30),
        opponent_lookahead_percent: 80,
        ..Default::default()
    }
    .mobile_lite();
    assert_eq!(
        (
            c.max_candidates,
            c.rollouts_per_candidate,
            c.budget.as_secs(),
            c.turn_budget.as_secs(),
            c.opponent_lookahead_percent
        ),
        (9, 12, 10, 30, 80)
    );
}
#[test]
fn liteTimeLimitsStayBelowTheDesktopLimits() {
    let lite = Config::default().mobile_lite();
    let desk = Config::default().maximized();
    assert!(
        lite.budget < desk.budget
            && lite.turn_budget < desk.turn_budget
            && lite.opponent_lookahead_percent < desk.opponent_lookahead_percent
    );
}
#[test]
fn maximizedLooksAtTheOpponentsTurnOnEveryDecision() {
    let c = Config::default().maximized();
    assert!(c.opponent_lookahead_percent >= 50);
    assert_eq!(c.lookahead_max_candidates, 0);
}
#[test]
fn maximizedKeepsALargerLookahead() {
    assert_eq!(
        Config {
            opponent_lookahead_percent: 90,
            ..Default::default()
        }
        .maximized()
        .opponent_lookahead_percent,
        90
    );
}
#[test]
fn smallDecisionsKeepTheLookahead() {
    let c = limited();
    for n in 1..=3 {
        assert!(matches!(c.for_decision(n),Cow::Borrowed(p) if std::ptr::eq(p,&c)));
    }
}
#[test]
fn bigDecisionsDropTheLookaheadOnACopy() {
    let c = limited();
    let copy = c.for_decision(4);
    assert!(matches!(copy, Cow::Owned(_)));
    assert_eq!(
        (
            copy.opponent_lookahead_percent,
            copy.max_candidates,
            c.opponent_lookahead_percent
        ),
        (0, 7, 35)
    );
}
#[test]
fn everyLineOfOneDecisionGetsTheSameSetting() {
    let c = limited();
    assert_eq!(
        c.for_decision(5).opponent_lookahead_percent,
        c.for_decision(5).opponent_lookahead_percent
    );
}
#[test]
fn noLimitMeansAlways() {
    let c = Config {
        lookahead_max_candidates: 0,
        ..limited()
    };
    assert!(matches!(c.for_decision(50),Cow::Borrowed(p) if std::ptr::eq(p,&c)));
}
#[test]
fn noLookaheadMeansNothingToDrop() {
    let c = Config {
        opponent_lookahead_percent: 0,
        ..limited()
    };
    assert!(matches!(c.for_decision(50),Cow::Borrowed(p) if std::ptr::eq(p,&c)));
}
#[test]
fn aSlowDeviceKeepsAtLeastTwoLines() {
    for left in [0, -5, 10] {
        assert_eq!(affordable_lines(left, 1_000_000, 4, 10), 2);
    }
}
#[test]
fn aFastDeviceKeepsEveryLine() {
    assert_eq!(affordable_lines(10_000_000_000, 1_000_000, 4, 6), 6);
    assert_eq!(affordable_lines(1_000_000, 0, 4, 6), 6);
}
#[test]
fn everyLineGetsTheRoundsItNeeds() {
    for (rounds, n) in [(2, 5), (3, 3), (4, 2)] {
        assert_eq!(affordable_lines(10_000_000, 1_000_000, rounds, 10), n);
    }
}
#[test]
fn oneRoundIsTreatedAsTwo() {
    assert_eq!(
        affordable_lines(10_000_000, 1_000_000, 1, 10),
        affordable_lines(10_000_000, 1_000_000, 2, 10)
    );
}
#[test]
fn neverMoreLinesThanThereAre() {
    assert_eq!(affordable_lines(3_600_000_000_000, 1, 2, 3), 3);
}
#[test]
fn deviceScalingIsOnByDefault() {
    assert!(Config::default().scale_to_device);
}
