//! Bounded best-first search for cast sequences that win the current main phase.
use crate::game::{CastFrom, Game, Outcome, Phase, Target};
use std::{
    collections::{HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Step<'a> {
    pub name: &'a str,
    pub source: CastFrom,
    pub target: Target,
}
#[derive(Debug)]
pub struct Line<'a> {
    pub steps: Vec<Step<'a>>,
    pub nodes: usize,
}
struct Node<'a> {
    board: Game<'a>,
    steps: Vec<Step<'a>>,
    score: i64,
}
fn key(g: &Game) -> u64 {
    let mut h = DefaultHasher::new();
    g.storm_count().hash(&mut h);
    for s in [g.active, g.active.opponent()] {
        let p = g.player(s);
        p.life.hash(&mut h);
        p.play_from_graveyard.hash(&mut h);
        p.graveyard_cast_permissions.hash(&mut h);
        let mut mana = p.mana_pool.clone();
        mana.sort_unstable();
        mana.hash(&mut h);
        for zone in [&p.hand, &p.graveyard, &p.exile] {
            let mut names: Vec<_> = zone.iter().map(|c| c.name).collect();
            names.sort_unstable();
            names.hash(&mut h);
        }
        let mut board: Vec<_> = p
            .battlefield
            .iter()
            .map(|b| {
                (
                    b.card.name,
                    b.tapped,
                    b.plus_one_counters,
                    b.charge_counters,
                )
            })
            .collect();
        board.sort_unstable();
        board.hash(&mut h);
        for c in &p.library {
            c.name.hash(&mut h);
        }
    }
    h.finish()
}
impl<'a> Game<'a> {
    pub fn solve_storm(&self, max_nodes: usize, budget: Duration) -> Option<Line<'a>> {
        let seat = self.active;
        if !matches!(self.phase, Phase::Main1 | Phase::Main2)
            || self.stack_size() != 0
            || self.outcome != Outcome::InProgress
            || self.player(seat).deck_plan.engines.tutor_storm.strength == 0
            || max_nodes == 0
            || budget.is_zero()
        {
            return None;
        }
        let start = Instant::now();
        let mut open = vec![Node {
            board: self.sample_hidden_for(seat, u64::from(self.turn)),
            steps: Vec::new(),
            score: 0,
        }];
        let mut seen = HashSet::new();
        for nodes in 1..=max_nodes {
            if start.elapsed() >= budget || crate::ai_timeout::check().is_err() {
                return None;
            }
            let best = open
                .iter()
                .enumerate()
                .max_by_key(|(i, n)| {
                    (
                        n.score,
                        std::cmp::Reverse(n.steps.len()),
                        std::cmp::Reverse(*i),
                    )
                })?
                .0;
            let node = open.swap_remove(best);
            let p = node.board.player(seat);
            let mut unique = HashSet::new();
            let moves: Vec<_> = (0..p.hand.len())
                .map(CastFrom::Hand)
                .chain(
                    p.graveyard
                        .iter()
                        .filter(|c| p.may_recast(c))
                        .filter_map(|c| c.graveyard_id.map(CastFrom::Graveyard)),
                )
                .chain(node.board.foreign_graveyard_casts(seat))
                .chain(node.board.graveyard_keyword_casts(seat))
                .chain(node.board.granted_exile_sources(seat))
                .filter_map(|source| {
                    let c = source.card_in(&node.board, seat)?;
                    if !c.is_castable_spell()
                        || !unique.insert((c.name, matches!(source, CastFrom::Hand(_))))
                    {
                        return None;
                    }
                    let target = node.board.exile_target(seat, c)?;
                    node.board.payment_from(source, target).ok()?;
                    Some(Step {
                        name: c.name,
                        source,
                        target,
                    })
                })
                .collect();
            for step in &moves {
                let c = step.source.card_in(&node.board, seat)?;
                if c.storm_role().finisher && node.board.storm_is_lethal(seat, c) {
                    let mut child = node.board.clone();
                    if child.try_ai_cast(step.source, |_| step.target).is_ok()
                        && child.resolve_with_responses().is_ok()
                        && child.outcome == Outcome::Win(seat)
                    {
                        let mut steps = node.steps;
                        steps.push(*step);
                        return Some(Line { steps, nodes });
                    }
                }
            }
            for step in moves {
                if start.elapsed() >= budget || crate::ai_timeout::check().is_err() {
                    return None;
                }
                let c = step.source.card_in(&node.board, seat)?;
                if c.storm_role().finisher || c.name == "Infernal Tutor" && p.hand.len() > 1 {
                    continue;
                }
                let mut board = node.board.clone();
                if board.try_ai_cast(step.source, |_| step.target).is_err()
                    || board.resolve_with_responses().is_err()
                    || board.outcome != Outcome::InProgress
                    || !seen.insert(key(&board))
                {
                    continue;
                }
                let mut steps = node.steps.clone();
                steps.push(step);
                let score = board.storm_progress(seat) + steps.len() as i64;
                open.push(Node {
                    board,
                    steps,
                    score,
                });
            }
        }
        None
    }
    pub fn next_storm_cast(&self) -> Option<(CastFrom, Target)> {
        if self.is_search_simulation() {
            return None;
        }
        let line = self.solve_storm(200, Duration::from_millis(120))?;
        let step = line.steps.first()?;
        Some((step.source, step.target))
    }
}
