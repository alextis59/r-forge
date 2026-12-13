//! Observations of completed searches. A game can also record a separate set of measurements.
use std::collections::BTreeMap;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decision<'a> {
    pub reason: &'a str,
    pub decided_by_rollouts: bool,
    pub rollouts: usize,
    pub pruned: usize,
}

impl super::Comparison {
    pub(crate) fn decision(self, candidates: usize, held: bool) -> Decision<'static> {
        let reason = if self.winning {
            "wins"
        } else if candidates < 2 {
            "single-candidate"
        } else if self.samples == 0 {
            "no-time"
        } else if self.samples == 1 {
            "too-slow"
        } else if self.heuristic_unsimulatable {
            "heuristic-unsimulatable"
        } else if self.best == 0 {
            "kept-heuristic"
        } else if held {
            "hold"
        } else {
            "override"
        };
        Decision {
            reason,
            decided_by_rollouts: self.winning || self.samples >= 2 && !self.heuristic_unsimulatable,
            rollouts: self.samples,
            pruned: self.pruned,
        }
    }
}

const MAX_KEYS: usize = 500;
type Counts = BTreeMap<String, u64>;
fn bump(counts: &mut Counts, key: &str, bounded: bool) -> bool {
    if let Some(n) = counts.get_mut(key) {
        *n += 1;
    } else if !bounded || counts.len() < MAX_KEYS {
        counts.insert(key.to_owned(), 1);
    } else {
        return false;
    }
    true
}
fn render(counts: &Counts, limit: usize) -> String {
    let mut entries: Vec<_> = counts.iter().collect();
    entries.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    entries
        .into_iter()
        .take(limit)
        .map(|(key, n)| format!("{key}={n}"))
        .collect::<Vec<_>>()
        .join("; ")
}

const MAX_LATENCIES: usize = 20_000;
static PROCESS: Mutex<Statistics> = Mutex::new(Statistics::new());

#[derive(Clone, Debug, Default)]
pub struct Statistics {
    pub decisions: u64,
    pub decisions_with_rollouts: u64,
    pub rollouts: u64,
    pub failures: u64,
    pub pruned: u64,
    reasons: Counts,
    unsimulatable: Counts,
    failure_messages: Counts,
    approved: [u64; 4],
    out_of_budget: u64,
    target_variants: u64,
    extras: u64,
    land_decisions: u64,
    land_changes: u64,
    reactive: BTreeMap<&'static str, Reactive>,
    plans: Counts,
    elapsed: Duration,
    longest: Duration,
    latencies: Vec<Duration>,
}

#[derive(Clone, Debug, Default)]
struct Reactive {
    points: u64,
    empty: u64,
    decisions: u64,
    changed: u64,
    passes: u64,
    rollouts: u64,
    elapsed: Duration,
}

impl Statistics {
    const fn new() -> Self {
        Self {
            decisions: 0,
            decisions_with_rollouts: 0,
            rollouts: 0,
            failures: 0,
            pruned: 0,
            reasons: Counts::new(),
            unsimulatable: Counts::new(),
            failure_messages: Counts::new(),
            approved: [0; 4],
            out_of_budget: 0,
            target_variants: 0,
            extras: 0,
            land_decisions: 0,
            land_changes: 0,
            reactive: BTreeMap::new(),
            plans: Counts::new(),
            elapsed: Duration::ZERO,
            longest: Duration::ZERO,
            latencies: Vec::new(),
        }
    }
    pub fn record(&mut self, decision: Decision, elapsed: Duration) {
        self.decisions += 1;
        self.decisions_with_rollouts += u64::from(decision.decided_by_rollouts);
        self.rollouts += decision.rollouts as u64;
        self.pruned += decision.pruned as u64;
        bump(&mut self.reasons, decision.reason, false);
        self.elapsed = self.elapsed.saturating_add(elapsed);
        self.longest = self.longest.max(elapsed);
        if self.latencies.len() < MAX_LATENCIES {
            self.latencies.push(elapsed);
        }
    }
    pub fn reason_count(&self, reason: &str) -> u64 {
        self.reasons.get(reason).copied().unwrap_or(0)
    }
    pub(crate) fn note_main_point(&mut self, approved: usize, extras: usize, out_of_budget: bool) {
        self.approved[approved.min(3)] += 1;
        self.extras += extras as u64;
        self.out_of_budget += u64::from(out_of_budget);
    }
    pub(crate) fn note_target_variants(&mut self, count: usize) {
        self.target_variants += count as u64;
    }
    pub(crate) fn note_land_decision(&mut self, changed: bool) {
        self.land_decisions += 1;
        self.land_changes += u64::from(changed);
    }
    pub(crate) fn note_reactive_point(&mut self, mode: &'static str, has_plays: bool) {
        let report = self.reactive.entry(mode).or_default();
        report.points += u64::from(has_plays);
        report.empty += u64::from(!has_plays);
    }
    pub(crate) fn note_reactive_result(
        &mut self,
        mode: &'static str,
        decision: Decision,
        changed: bool,
        passed: bool,
        elapsed: Duration,
    ) {
        let report = self.reactive.entry(mode).or_default();
        report.decisions += 1;
        report.changed += u64::from(decision.decided_by_rollouts && changed);
        report.passes += u64::from(passed);
        report.rollouts += decision.rollouts as u64;
        report.elapsed = report.elapsed.saturating_add(elapsed);
    }
    pub(crate) fn note_deck_plan(&mut self, plan: &crate::deck_plan::DeckPlan) {
        if plan.archetype != crate::opening_hand::Archetype::Midrange || !plan.combos.is_empty() {
            bump(
                &mut self.plans,
                &format!("{:?}", plan.archetype).to_ascii_uppercase(),
                false,
            );
        }
        for (kind, _) in plan.combos.iter() {
            bump(&mut self.plans, &format!("combo:{}", kind.label()), false);
        }
    }
    pub fn unsimulatable_cards(&self) -> usize {
        self.unsimulatable.len()
    }
    pub fn note_unsimulatable(&mut self, card: &str) {
        bump(&mut self.unsimulatable, card, true);
    }
    pub fn note_failure(&mut self, message: &str) {
        let end = message
            .char_indices()
            .nth(160)
            .map_or(message.len(), |(offset, _)| offset);
        if bump(&mut self.failure_messages, &message[..end], true) {
            self.failures += 1;
        }
    }
    pub fn reset(&mut self) {
        *self = Self::new();
    }
    pub fn percentile(&self, percentile: f64) -> Duration {
        if self.latencies.is_empty() {
            return Duration::ZERO;
        }
        let mut latencies = self.latencies.clone();
        let rank = ((percentile.clamp(0., 100.) / 100. * latencies.len() as f64).ceil() as usize)
            .saturating_sub(1);
        *latencies.select_nth_unstable(rank).1
    }
    pub fn summary(&self) -> String {
        let ms = |d: Duration| d.as_secs_f64() * 1000.;
        let n = self.decisions.max(1) as f64;
        let rate = if self.elapsed.is_zero() {
            0.
        } else {
            self.rollouts as f64 / self.elapsed.as_secs_f64()
        };
        let mut summary = format!(
            "FLATMC-STATS decisions={} byRollouts={} rollouts={} rolloutsPerDecision={:.2} rolloutsPerSec={rate:.1} pruned={} avgMs={:.2} p50Ms={:.2} p95Ms={:.2} p99Ms={:.2} maxMs={:.2} failures={} unsimulatableCards={}",
            self.decisions,
            self.decisions_with_rollouts,
            self.rollouts,
            self.rollouts as f64 / n,
            self.pruned,
            ms(self.elapsed) / n,
            ms(self.percentile(50.)),
            ms(self.percentile(95.)),
            ms(self.percentile(99.)),
            ms(self.longest),
            self.failures,
            self.unsimulatable.len()
        );
        let [zero, one, two, many] = self.approved;
        summary.push_str(&format!(
            "\nFLATMC-POINTS approved0={zero} approved1={one} approved2={two} approved3plus={many} outOfBudget={} targetVariants={} extras={}\nFLATMC-LANDS decisions={} changed={}",
            self.out_of_budget, self.target_variants, self.extras, self.land_decisions, self.land_changes,
        ));
        for (mode, r) in &self.reactive {
            summary.push_str(&format!(
                "\nFLATMC-REACTIVE mode={mode} points={} empty={} decisions={} changed={} passes={} rollouts={} avgMs={:.2}",
                r.points, r.empty, r.decisions, r.changed, r.passes, r.rollouts,
                ms(r.elapsed) / r.decisions.max(1) as f64,
            ));
        }
        summary.push_str(&format!(
            "\nFLATMC-REASONS {}",
            render(&self.reasons, usize::MAX)
        ));
        for (label, counts, limit) in [
            ("UNSIMULATABLE", &self.unsimulatable, 15),
            ("FAILURES", &self.failure_messages, 10),
            ("PLANS", &self.plans, 10),
        ] {
            if !counts.is_empty() {
                summary.push_str(&format!("\nFLATMC-{label} {}", render(counts, limit)));
            }
        }
        summary
    }
    pub fn process_snapshot() -> Self {
        PROCESS.lock().unwrap().clone()
    }
    pub fn reset_process() {
        *PROCESS.lock().unwrap() = Self::default();
    }
}

#[derive(Clone, Debug, Default)]
pub struct StatisticsRecorder(Arc<Mutex<Statistics>>);
impl StatisticsRecorder {
    pub fn snapshot(&self) -> Statistics {
        self.0.lock().unwrap().clone()
    }
}
pub(crate) fn update(
    recorder: Option<&StatisticsRecorder>,
    mut update: impl FnMut(&mut Statistics),
) {
    update(&mut PROCESS.lock().unwrap());
    if let Some(local) = recorder {
        update(&mut local.0.lock().unwrap());
    }
}

#[test]
fn an_unsimulatable_heuristic_line_leaves_the_choice_with_the_heuristic() {
    let cfg = super::Config {
        rollouts_per_candidate: 2,
        budget: Duration::from_secs(2),
        ..Default::default()
    };
    let result = super::compare_plays(
        &cfg,
        2,
        42,
        |i, _, _| if i == 0 { None } else { Some((100, false)) },
    );
    assert_eq!(result.best, 0);
    assert!(result.samples >= 2);
    let mut stats = Statistics::default();
    stats.record(result.decision(2, false), Duration::from_millis(1));
    assert_eq!(stats.reason_count("heuristic-unsimulatable"), 1);
    assert_eq!(stats.decisions_with_rollouts, 0);
}
