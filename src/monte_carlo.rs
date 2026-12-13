//! Flat Monte Carlo strength settings and paired-sample successive elimination.
use std::{borrow::Cow, time::Duration};
mod controller;
mod hold;
pub mod statistics;
pub use controller::{CircuitBreaker, DecisionOutcome, Strength};
mod strategic;
pub use hold::{ControlFactor, HoldKind, HoldProfile, hold_up_bonus};
pub use strategic::{combat_trick_spell, diversify, selection_bonus, strategic_adjustment};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub max_candidates: usize,
    pub rollouts_per_candidate: usize,
    pub max_playout_plays: usize,
    pub combo_playout_plays: usize,
    pub budget: Duration,
    pub turn_budget: Duration,
    pub heuristic_bonus: i32,
    pub consider_holding: bool,
    pub land_choice: bool,
    pub control_factor: ControlFactor,
    pub hold_mana_weight_percent: u32,
    pub risk_weight_percent: u32,
    pub strategic_weight_percent: u32,
    pub majority_percent: u32,
    pub extra_rounds: usize,
    pub scale_to_device: bool,
    pub pruning: bool,
    pub category_hold: bool,
    pub adaptive_playout: bool,
    pub target_variants: usize,
    pub discovery: bool,
    pub extra_candidates: usize,
    pub broad_discovery: bool,
    pub opponent_lookahead_percent: u32,
    pub lookahead_max_candidates: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            max_candidates: 5,
            rollouts_per_candidate: 4,
            max_playout_plays: 6,
            combo_playout_plays: 14,
            budget: Duration::from_millis(450),
            turn_budget: Duration::from_millis(2000),
            heuristic_bonus: 80,
            consider_holding: true,
            land_choice: true,
            control_factor: ControlFactor::Neutral,
            hold_mana_weight_percent: 100,
            risk_weight_percent: 100,
            strategic_weight_percent: 100,
            majority_percent: 50,
            extra_rounds: 2,
            scale_to_device: true,
            pruning: true,
            category_hold: true,
            adaptive_playout: true,
            target_variants: 2,
            discovery: true,
            extra_candidates: 3,
            broad_discovery: false,
            opponent_lookahead_percent: 0,
            lookahead_max_candidates: 0,
        }
    }
}
/// Forge gives hands with storm, multiple cheap mana abilities, or four cheap spells a longer horizon.
pub fn is_combo_like(player: &crate::game::Player) -> bool {
    let mut cheap = 0;
    let mut rituals = 0;
    for c in player.hand.iter().filter(|c| !c.is_land()) {
        if c.keywords.storm {
            return true;
        }
        if c.cost.remaining() <= 1 {
            cheap += 1;
            if c.mana_ability.is_some()
                || !c.mana_filters.is_empty()
                || c.spell
                    .iter()
                    .any(|e| matches!(e, crate::game::Effect::AddMana { .. }))
            {
                rituals += 1;
            }
        }
    }
    rituals >= 2 || cheap >= 4
}
impl Config {
    pub fn playout_length(&self, player: &crate::game::Player) -> usize {
        if is_combo_like(player)
            || player.deck_plan.long_playouts
            || player.deck_plan.enabled
                && player
                    .commander_plan
                    .as_ref()
                    .is_some_and(|plan| !plan.combos.is_empty())
        {
            return self.max_playout_plays.max(self.combo_playout_plays);
        }
        if !self.adaptive_playout {
            return self.max_playout_plays;
        }
        let spells = player.hand.iter().filter(|c| !c.is_land()).count();
        self.max_playout_plays
            .max(self.combo_playout_plays.min(spells.saturating_add(2)))
    }

    pub fn mobile_lite(mut self) -> Self {
        self.max_candidates = self.max_candidates.max(5);
        self.rollouts_per_candidate = self.rollouts_per_candidate.max(3);
        self.budget = self.budget.max(Duration::from_millis(600));
        self.turn_budget = self.turn_budget.max(Duration::from_millis(2500));
        self.pruning = true;
        self.category_hold = true;
        self.adaptive_playout = true;
        self.opponent_lookahead_percent = self.opponent_lookahead_percent.max(35);
        self.lookahead_max_candidates = 3;
        self
    }
    pub fn maximized(mut self) -> Self {
        self.max_candidates = self.max_candidates.max(8);
        self.rollouts_per_candidate = self.rollouts_per_candidate.max(8);
        self.extra_rounds = self.extra_rounds.max(6);
        self.max_playout_plays = self.max_playout_plays.max(10);
        self.combo_playout_plays = self.combo_playout_plays.max(20);
        self.target_variants = self.target_variants.max(3);
        self.budget = self.budget.max(Duration::from_millis(1500));
        self.turn_budget = self.turn_budget.max(Duration::from_millis(6000));
        self.pruning = true;
        self.category_hold = true;
        self.adaptive_playout = true;
        self.consider_holding = true;
        self.extra_candidates = self.extra_candidates.max(5);
        self.broad_discovery = true;
        self.opponent_lookahead_percent = self.opponent_lookahead_percent.max(50);
        self
    }
    pub fn for_decision(&self, candidates: usize) -> Cow<'_, Self> {
        if self.opponent_lookahead_percent > 0
            && self.lookahead_max_candidates > 0
            && candidates > self.lookahead_max_candidates
        {
            Cow::Owned(Self {
                opponent_lookahead_percent: 0,
                ..*self
            })
        } else {
            Cow::Borrowed(self)
        }
    }
}

pub fn affordable_lines(
    left_nanos: i64,
    rollout_nanos: i64,
    rounds: usize,
    candidates: usize,
) -> usize {
    let fit = (left_nanos.max(0) as u64 / rollout_nanos.max(1) as u64) + 1;
    candidates.min((fit / rounds.max(2) as u64) as usize).max(2)
}
#[derive(Clone, Default)]
pub struct Line {
    pub samples: Vec<i64>,
    pub invalid: bool,
    pub pruned: bool,
}
impl Line {
    fn mean(&self) -> f64 {
        self.samples.iter().map(|&v| v as f64).sum::<f64>() / self.samples.len() as f64
    }
    fn live(&self) -> bool {
        !self.invalid && !self.pruned
    }
}
pub fn prune_behind(lines: &mut [Line], heuristic_bonus: i32) -> usize {
    let bonus = |i: usize| {
        if i == 0 {
            f64::from(heuristic_bonus)
        } else {
            0.
        }
    };
    let mut leader = None;
    let mut best = f64::NEG_INFINITY;
    for (i, line) in lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.live() && l.samples.len() >= 2)
    {
        let value = line.mean() + bonus(i);
        if value > best {
            best = value;
            leader = Some(i);
        }
    }
    let Some(leader) = leader else { return 0 };
    let mut dropped = 0;
    for i in 0..lines.len() {
        let line = &lines[i];
        if i == leader || !line.live() || line.samples.len() < 2 {
            continue;
        }
        let n = line.samples.len().min(lines[leader].samples.len()) as f64;
        let mut sum = 0.;
        let mut squares = 0.;
        for (&a, &b) in lines[leader].samples.iter().zip(&line.samples) {
            let diff = (a as f64 + bonus(leader)) - (b as f64 + bonus(i));
            sum += diff;
            squares += diff * diff;
        }
        let mean = sum / n;
        let variance = ((squares - n * mean * mean) / (n - 1.)).max(0.);
        if mean - 1.5 * (variance / n).sqrt() > 25. {
            lines[i].pruned = true;
            dropped += 1;
        }
    }
    dropped
}

/// Score candidates on matched hidden-card samples. An expired or unusable search keeps candidate zero.
pub fn compare(
    config: &Config,
    candidates: usize,
    seed: u64,
    mut sample: impl FnMut(usize, u64, &Config) -> Option<i64>,
) -> (usize, usize) {
    let result = compare_plays(config, candidates, seed, |i, s, cfg| {
        sample(i, s, cfg).map(|v| (v, false))
    });
    (result.best, result.samples)
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Comparison {
    pub best: usize,
    pub samples: usize,
    pub winning: bool,
    pub heuristic_unsimulatable: bool,
    pub pruned: usize,
    pub evaluated: usize,
}

pub(crate) fn compare_plays(
    config: &Config,
    candidates: usize,
    seed: u64,
    mut sample: impl FnMut(usize, u64, &Config) -> Option<(i64, bool)>,
) -> Comparison {
    use std::time::Instant;
    if candidates < 2 || config.budget.is_zero() {
        return Comparison::default();
    }
    let cfg = config.for_decision(candidates);
    let start = Instant::now();
    let mut limit = candidates.min(cfg.max_candidates.max(2));
    let mut lines = vec![Line::default(); limit];
    let rounds = cfg.rollouts_per_candidate.max(1);
    let mut count = 0;
    let mut pruned = 0;
    let mut evaluated = 0;
    let hard_budget = cfg.budget.saturating_mul(2);
    let mut longest_sample = Duration::ZERO;
    'rounds: for round in 0..rounds.saturating_add(if cfg.pruning { cfg.extra_rounds } else { 0 }) {
        let round_budget = if round == 1 { hard_budget } else { cfg.budget };
        if round > 0 {
            let live = lines[..limit].iter().filter(|line| line.live()).count();
            let remaining_round = longest_sample.saturating_mul(live.min(u32::MAX as usize) as u32);
            if live < 2 || start.elapsed().saturating_add(remaining_round) > round_budget {
                break;
            }
        }
        let seed = seed.wrapping_add((round as u64).wrapping_mul(0x9e3779b97f4a7c15));
        for (i, line) in lines.iter_mut().enumerate() {
            if i >= limit || !line.live() {
                continue;
            }
            let budget = if round == 0 && i == 1 {
                hard_budget
            } else {
                round_budget
            };
            if crate::ai_timeout::check().is_err()
                || count > 0 && start.elapsed().saturating_add(longest_sample) > budget
            {
                break 'rounds;
            }
            evaluated += usize::from(round == 0);
            let before = Instant::now();
            if let Some((value, wins)) = sample(i, seed, &cfg) {
                if wins {
                    return Comparison {
                        best: i,
                        samples: count + 1,
                        winning: true,
                        heuristic_unsimulatable: false,
                        pruned,
                        evaluated,
                    };
                }
                line.samples.push(value)
            } else {
                line.invalid = true
            }
            count += 1;
            longest_sample = longest_sample.max(before.elapsed());
            if count == 1 && cfg.scale_to_device {
                let nanos = |d: Duration| d.as_nanos().min(i64::MAX as u128) as i64;
                limit = affordable_lines(
                    nanos(cfg.budget.saturating_sub(start.elapsed())),
                    nanos(longest_sample),
                    rounds,
                    limit,
                );
            }
        }
        if cfg.pruning {
            pruned += prune_behind(&mut lines[..limit], cfg.heuristic_bonus);
            if lines[..limit].iter().filter(|s| s.live()).count() < 2 {
                break;
            }
        }
    }
    if count < 2 || lines[0].invalid || lines[0].samples.is_empty() {
        return Comparison {
            heuristic_unsimulatable: evaluated >= 2
                && (lines[0].invalid || lines[0].samples.is_empty()),
            samples: count,
            pruned,
            evaluated,
            ..Default::default()
        };
    }
    let mut best = 0;
    let mut value = f64::NEG_INFINITY;
    for (i, l) in lines
        .iter()
        .enumerate()
        .take(limit)
        .filter(|(_, l)| l.live() && !l.samples.is_empty())
    {
        let score = l.mean()
            + if i == 0 {
                f64::from(cfg.heuristic_bonus)
            } else {
                0.
            };
        if score > value {
            value = score;
            best = i
        }
    }
    if best != 0 && !lines[0].invalid && !lines[0].samples.is_empty() {
        let (mut pairs, mut wins, mut losses) = (0usize, 0usize, 0usize);
        let margin = i64::from(cfg.heuristic_bonus / 4);
        for (&base, &other) in lines[0].samples.iter().zip(&lines[best].samples) {
            pairs += 1;
            wins += usize::from(other > base.saturating_add(margin));
            losses += usize::from(other.saturating_add(margin) < base);
        }
        let never_worse = pairs >= 3
            && losses == 0
            && wins > 0
            && lines[best].mean() > lines[0].mean() + f64::from(cfg.heuristic_bonus);
        if pairs >= 2 && !never_worse && wins * 100 <= pairs * cfg.majority_percent as usize
            || pairs < 2
                && lines[best].mean() < lines[0].mean() + 2. * f64::from(cfg.heuristic_bonus)
        {
            best = 0
        }
    }
    Comparison {
        best,
        samples: count,
        winning: false,
        heuristic_unsimulatable: false,
        pruned,
        evaluated,
    }
}

mod discovery;
