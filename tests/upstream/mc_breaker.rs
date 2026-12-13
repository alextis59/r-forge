use super::*;
use forge_native::monte_carlo::{Config, DecisionOutcome};
use std::time::Duration;

struct Match {
    game: Game<'static>,
}
impl Match {
    fn new() -> Self {
        let mut game = Game::new([player(), player()]);
        game.turn = 5;
        Self { game }
    }
    fn note(&mut self, outcome: DecisionOutcome, times: usize) {
        for _ in 0..times {
            self.game.record_search(Two, outcome, Duration::ZERO);
        }
    }
    fn slow(&mut self) {
        self.note(DecisionOutcome::TooSlow, 4);
    }
    fn good(&mut self, n: usize) {
        self.note(DecisionOutcome::Completed, n);
    }
    fn config(&self) -> Config {
        self.game
            .player(Two)
            .monte_carlo
            .config(self.game.turn, Config::default(), self.game.match_strength)
            .unwrap()
    }
    fn tripped(&self) -> bool {
        self.game.player(Two).monte_carlo.is_tripped(self.game.turn)
    }
    fn trips(&self) -> usize {
        usize::from(self.game.player(Two).monte_carlo.slow_trips())
    }
}
#[test]
fn threeErrorsSwitchItOffForTheGame() {
    let mut m = Match::new();
    m.note(DecisionOutcome::Error, 2);
    assert!(!m.tripped());
    m.note(DecisionOutcome::Error, 1);
    assert!(m.tripped());
    m.game.turn = 500;
    assert!(m.tripped());
}
#[test]
fn goodDecisionsDoNotForgiveErrors() {
    let mut m = Match::new();
    m.note(DecisionOutcome::Error, 1);
    m.good(100);
    m.note(DecisionOutcome::Error, 2);
    assert!(m.tripped());
}
#[test]
fn threeSlowDecisionsAreNotYetAProblem() {
    let mut m = Match::new();
    m.note(DecisionOutcome::TooSlow, 3);
    assert!(!m.tripped());
}
#[test]
fn noTimeCountsAsSlow() {
    let mut m = Match::new();
    m.note(DecisionOutcome::NoTime, 4);
    assert!(m.tripped());
}
#[test]
fn aGoodDecisionBreaksTheSlowStreak() {
    let mut m = Match::new();
    m.note(DecisionOutcome::TooSlow, 3);
    m.good(1);
    m.note(DecisionOutcome::TooSlow, 3);
    assert!(!m.tripped());
}
#[test]
fn fourSlowDecisionsPauseForThreeTurnsThenItComesBack() {
    let mut m = Match::new();
    m.slow();
    for turn in [5, 6, 7] {
        m.game.turn = turn;
        assert!(m.tripped());
    }
    m.game.turn = 8;
    assert!(!m.tripped());
}
#[test]
fn everyFurtherPauseIsLonger() {
    let mut m = Match::new();
    m.slow();
    m.game.turn = 8;
    m.slow();
    m.game.turn = 13;
    assert!(m.tripped());
    m.game.turn = 14;
    assert!(!m.tripped());
    m.slow();
    m.game.turn = 22;
    assert!(m.tripped());
    m.game.turn = 23;
    assert!(!m.tripped());
}
#[test]
fn slownessNeverSwitchesItOffForGood() {
    let mut m = Match::new();
    for i in 0..8 {
        m.game.turn = 5 + i * 20;
        m.slow();
        m.game.turn += 20;
        assert!(!m.tripped());
    }
}
#[test]
fn thePauseStopsGrowingAtNineTurns() {
    let mut m = Match::new();
    for _ in 0..6 {
        m.slow();
    }
    m.game.turn = 13;
    assert!(m.tripped());
    m.game.turn = 14;
    assert!(!m.tripped());
}
#[test]
fn afterASlowSpellTheSearchIsSmallerAndHasNoLookahead() {
    let mut m = Match::new();
    let base = m.config();
    m.slow();
    m.game.turn = 100;
    let after = m.config();
    assert_eq!(
        after.max_candidates,
        base.max_candidates.saturating_sub(2).max(3)
    );
    assert_eq!(
        after.rollouts_per_candidate,
        base.rollouts_per_candidate.saturating_sub(1).max(2)
    );
    assert!(after.extra_rounds <= 1);
    assert_eq!(after.opponent_lookahead_percent, 0);
}
#[test]
fn everySlowSpellShrinksItFurtherUpToThree() {
    let mut m = Match::new();
    let base = m.config();
    for trips in 1..=5 {
        m.game.turn = 5;
        m.slow();
        m.game.turn = 1000;
        let steps = trips.min(3);
        assert_eq!(m.trips(), steps);
        assert_eq!(
            m.config().max_candidates,
            base.max_candidates.saturating_sub(2 * steps).max(3)
        );
        assert_eq!(
            m.config().rollouts_per_candidate,
            base.rollouts_per_candidate.saturating_sub(steps).max(2)
        );
    }
}
#[test]
fn twentyFiveGoodDecisionsGiveOneStepBack() {
    let mut m = Match::new();
    let base = m.config();
    m.slow();
    m.game.turn = 100;
    m.good(24);
    assert_eq!(m.trips(), 1);
    assert_eq!(
        m.config().max_candidates,
        base.max_candidates.saturating_sub(2).max(3)
    );
    m.good(1);
    assert_eq!(m.trips(), 0);
    assert_eq!(m.config().max_candidates, base.max_candidates);
}
#[test]
fn aNewSlowSpellRestartsTheRecovery() {
    let mut m = Match::new();
    let base = m.config();
    m.slow();
    m.game.turn = 100;
    m.good(20);
    m.slow();
    m.game.turn = 200;
    m.good(24);
    assert_eq!(m.trips(), 2);
    assert_eq!(
        m.config().max_candidates,
        base.max_candidates.saturating_sub(4).max(3)
    );
    m.good(1);
    assert_eq!(m.trips(), 1);
    assert_eq!(
        m.config().max_candidates,
        base.max_candidates.saturating_sub(2).max(3)
    );
}
#[test]
fn goodDecisionsBeforeAnySlowSpellChangeNothing() {
    let mut m = Match::new();
    let base = m.config();
    m.good(200);
    assert_eq!(m.config().max_candidates, base.max_candidates);
}
#[test]
fn lowerStrengthIsTheDefaultOnTheGameFlags() {
    let m = Match::new();
    assert!(!m.game.match_strength.lite);
    assert_eq!(m.config().lookahead_max_candidates, 0);
}
#[test]
fn liteSettingsGiveAPhoneTheCheapLookahead() {
    let mut m = Match::new();
    m.game.match_strength.lite = true;
    let c = m.config();
    assert_eq!(c.lookahead_max_candidates, 3);
    assert!(c.opponent_lookahead_percent >= 35);
    assert!(c.max_candidates >= 5);
    assert!(c.pruning);
}
#[test]
fn maximumSettingsBeatLite() {
    let mut m = Match::new();
    m.game.match_strength.lite = true;
    m.game.match_strength.maximum = true;
    let c = m.config();
    assert!(c.opponent_lookahead_percent >= 50);
    assert_eq!(c.lookahead_max_candidates, 0);
}
#[test]
fn attackSearchIsPartOfLiteAndMax() {
    let mut m = Match::new();
    m.game.match_strength.lite = true;
    assert!(m.game.match_strength.searches_attacks());
    m.game.match_strength.lite = false;
    assert!(!m.game.match_strength.searches_attacks());
    m.game.match_strength.maximum = true;
    assert!(m.game.match_strength.searches_attacks());
}
