use super::Config;
use std::time::Duration;

/// Match strength flags. Forge applies maximum strength first when both flags are set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strength {
    pub lite: bool,
    pub maximum: bool,
}
impl Strength {
    pub fn searches_attacks(self) -> bool {
        self.lite || self.maximum
    }
    pub fn apply(self, base: Config) -> Config {
        if self.maximum {
            base.maximized()
        } else if self.lite {
            base.mobile_lite()
        } else {
            base
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionOutcome {
    Completed,
    Deadline,
    TooSlow,
    NoTime,
    Error,
}

/// One AI controller's record for this game. A sampled game receives an independent copy.
#[derive(PartialEq, Clone, Debug, Default)]
pub struct CircuitBreaker {
    override_enabled: Option<bool>,
    last_outcome: Option<DecisionOutcome>,
    pub(crate) samples: u64,
    pub(crate) variants: u64,
    errors: u8,
    slow_streak: u8,
    good_streak: u8,
    slow_trips: u8,
    paused_until: u32,
    spent_turn: u32,
    spent: Duration,
}
impl CircuitBreaker {
    pub fn set_enabled_override(&mut self, enabled: Option<bool>) {
        self.override_enabled = enabled;
    }
    pub fn enabled(&self, match_setting: bool) -> bool {
        self.override_enabled.unwrap_or(match_setting)
    }
    pub fn target_variant_candidates(&self) -> u64 {
        self.variants
    }
    pub fn last_outcome(&self) -> Option<DecisionOutcome> {
        self.last_outcome
    }
    pub fn errors(&self) -> u8 {
        self.errors
    }
    pub fn total_rollouts(&self) -> u64 {
        self.samples
    }
    pub fn slow_trips(&self) -> u8 {
        self.slow_trips
    }
    pub fn is_tripped(&self, turn: u32) -> bool {
        self.errors >= 3 || turn < self.paused_until
    }
    pub fn record(&mut self, turn: u32, outcome: DecisionOutcome, elapsed: Duration) {
        self.last_outcome = Some(outcome);
        if self.spent_turn != turn {
            self.spent_turn = turn;
            self.spent = Duration::ZERO;
        }
        self.spent = self.spent.saturating_add(elapsed);
        match outcome {
            DecisionOutcome::Error => self.errors = self.errors.saturating_add(1),
            DecisionOutcome::TooSlow | DecisionOutcome::NoTime => {
                self.slow_streak += 1;
                if self.slow_streak == 4 {
                    self.slow_streak = 0;
                    self.good_streak = 0;
                    self.slow_trips = (self.slow_trips + 1).min(3);
                    self.paused_until = turn.saturating_add(3 * u32::from(self.slow_trips));
                }
            }
            DecisionOutcome::Completed | DecisionOutcome::Deadline => {
                self.slow_streak = 0;
                if self.slow_trips > 0 {
                    self.good_streak += 1;
                    if self.good_streak == 25 {
                        self.good_streak = 0;
                        self.slow_trips -= 1;
                    }
                }
            }
        }
    }
    pub fn config(&self, turn: u32, base: Config, strength: Strength) -> Option<Config> {
        let mut cfg = strength.apply(base);
        let steps = usize::from(self.slow_trips);
        if steps > 0 {
            cfg.max_candidates = cfg.max_candidates.saturating_sub(2 * steps).max(3);
            cfg.rollouts_per_candidate = cfg.rollouts_per_candidate.saturating_sub(steps).max(2);
            cfg.extra_rounds = cfg.extra_rounds.min(1);
            cfg.opponent_lookahead_percent = 0;
        }
        let spent = if turn == self.spent_turn {
            self.spent
        } else {
            Duration::ZERO
        };
        cfg.budget = cfg.budget.min(cfg.turn_budget.saturating_sub(spent));
        (!cfg.budget.is_zero()).then_some(cfg)
    }
}
