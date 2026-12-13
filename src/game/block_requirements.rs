//! Combat declarations must satisfy the maximum number of applicable blocking requirements.
use super::{Attack, Game, Seat, control::Visit, depths::PermanentRef};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Requirement {
    pub(super) attacker: Visit,
    pub(super) blocker: Visit,
    pub(super) expires_after_combat: bool,
}

#[derive(Clone, Copy, Debug)]
struct Choice {
    attacker: usize,
    weight: usize,
}

#[derive(Default)]
pub(crate) struct Plan {
    pub(crate) score: usize,
    assignments: Vec<Option<Choice>>,
    menace: Vec<bool>,
    first_block_weights: Vec<usize>,
    capacity: usize,
}

impl Plan {
    pub(crate) fn complete(&self, groups: &mut [Vec<usize>]) {
        let previous = groups.iter_mut().map(std::mem::take).collect::<Vec<_>>();
        let mut available = self.capacity;
        let mut used = vec![false; self.assignments.len()];
        for (index, choice) in self.assignments.iter().enumerate() {
            if let Some(choice) = choice {
                groups[choice.attacker].push(index);
                used[index] = true;
                available -= 1;
            }
        }
        for (attacker, (group, previous)) in groups.iter_mut().zip(previous).enumerate() {
            let extra: Vec<_> = previous
                .into_iter()
                .filter(|&b| used.get(b) == Some(&false))
                .take(available)
                .collect();
            if self.menace[attacker] && group.len() + extra.len() < 2 {
                continue;
            }
            for b in extra {
                group.push(b);
                used[b] = true;
                available -= 1;
            }
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum UseAttacker {
    Open,
    Unblocked,
    Paired,
}

struct Edge {
    to: usize,
    reverse: usize,
    capacity: usize,
    cost: i64,
}

fn connect(graph: &mut [Vec<Edge>], from: usize, to: usize, capacity: usize, cost: i64) -> usize {
    let index = graph[from].len();
    let reverse = graph[to].len();
    graph[from].push(Edge {
        to,
        reverse,
        capacity,
        cost,
    });
    graph[to].push(Edge {
        to: from,
        reverse: index,
        capacity: 0,
        cost: -cost,
    });
    index
}

fn augment(graph: &mut [Vec<Edge>], source: usize, sink: usize) -> bool {
    let mut distance = vec![i64::MAX; graph.len()];
    let mut previous = vec![None; graph.len()];
    let mut enqueued = vec![false; graph.len()];
    let mut queue = VecDeque::from([source]);
    distance[source] = 0;
    while let Some(node) = queue.pop_front() {
        enqueued[node] = false;
        for (index, edge) in graph[node].iter().enumerate() {
            if edge.capacity == 0 {
                continue;
            }
            let next = distance[node] + edge.cost;
            if next < distance[edge.to] {
                distance[edge.to] = next;
                previous[edge.to] = Some((node, index));
                if !enqueued[edge.to] {
                    queue.push_back(edge.to);
                    enqueued[edge.to] = true;
                }
            }
        }
    }
    if distance[sink] >= 0 {
        return false;
    }
    let mut node = sink;
    while let Some((from, index)) = previous[node] {
        let reverse = graph[from][index].reverse;
        graph[from][index].capacity -= 1;
        graph[node][reverse].capacity += 1;
        node = from;
    }
    true
}

fn relaxed(
    choices: &[Vec<Choice>],
    states: &[UseAttacker],
    first_block_weights: &[usize],
    capacity: usize,
) -> Option<Vec<Option<Choice>>> {
    let best: Vec<_> = choices
        .iter()
        .map(|options| {
            options
                .iter()
                .copied()
                .filter(|c| states[c.attacker] != UseAttacker::Unblocked && c.weight > 0)
                .max_by_key(|c| (c.weight, std::cmp::Reverse(c.attacker)))
        })
        .collect();
    let paired: Vec<_> = (0..states.len())
        .filter(|&i| states[i] == UseAttacker::Paired)
        .collect();
    if paired.is_empty() && first_block_weights.iter().all(|&weight| weight == 0) {
        let mut ranked: Vec<_> = best
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.map(|c| (i, c)))
            .collect();
        ranked.sort_by_key(|(_, choice)| std::cmp::Reverse(choice.weight));
        let mut plan = vec![None; choices.len()];
        for (index, choice) in ranked.into_iter().take(capacity) {
            plan[index] = Some(choice);
        }
        return Some(plan);
    }
    if 2 * paired.len() > capacity {
        return None;
    }
    // Reserve two blockers for every required menace group. A quota bonus larger
    // than every real requirement combined makes any feasible quota optimal.
    let quota_bonus = 1
        + best.iter().flatten().map(|c| c.weight as i64).sum::<i64>()
        + first_block_weights
            .iter()
            .map(|&weight| weight as i64)
            .sum::<i64>();
    let source = choices.len() + states.len();
    let sink = source + 1;
    let mut graph: Vec<Vec<Edge>> = (0..=sink).map(|_| Vec::new()).collect();
    let mut quota_edges = Vec::new();
    for (group, (&state, &first_block)) in states.iter().zip(first_block_weights).enumerate() {
        let node = choices.len() + group;
        if state == UseAttacker::Unblocked {
            continue;
        }
        if state == UseAttacker::Paired {
            quota_edges.push((
                node,
                connect(&mut graph, node, sink, 1, -quota_bonus - first_block as i64),
            ));
            quota_edges.push((node, connect(&mut graph, node, sink, 1, -quota_bonus)));
        } else if first_block != 0 {
            connect(&mut graph, node, sink, 1, -(first_block as i64));
        }
        connect(&mut graph, node, sink, capacity, 0);
    }
    let mut edges = vec![Vec::new(); choices.len()];
    for (blocker, options) in choices.iter().enumerate() {
        connect(&mut graph, source, blocker, 1, 0);
        for &choice in options {
            let group = choice.attacker;
            if states[group] != UseAttacker::Unblocked
                && (choice.weight > 0
                    || first_block_weights[group] > 0
                    || states[group] == UseAttacker::Paired)
            {
                let node = choices.len() + group;
                let index = connect(&mut graph, blocker, node, 1, -(choice.weight as i64));
                edges[blocker].push((index, choice));
            }
        }
    }
    for _ in 0..capacity {
        if !augment(&mut graph, source, sink) {
            break;
        }
    }
    if quota_edges
        .into_iter()
        .any(|(node, edge)| graph[node][edge].capacity != 0)
    {
        return None;
    }
    Some(
        edges
            .into_iter()
            .enumerate()
            .map(|(blocker, options)| {
                options
                    .into_iter()
                    .find(|&(index, _)| graph[blocker][index].capacity == 0)
                    .map(|(_, choice)| choice)
            })
            .collect(),
    )
}

fn optimize(choices: &[Vec<Choice>], states: &mut [UseAttacker], best: &mut Plan) {
    let Some(plan) = relaxed(choices, states, &best.first_block_weights, best.capacity) else {
        return;
    };
    let mut counts = vec![0; states.len()];
    let mut score = 0;
    for choice in plan.iter().flatten() {
        score += choice.weight;
        counts[choice.attacker] += 1;
    }
    score += counts
        .iter()
        .zip(&best.first_block_weights)
        .filter_map(|(&count, weight)| (count != 0).then_some(weight))
        .sum::<usize>();
    if score <= best.score {
        return;
    }
    if let Some(group) = counts
        .iter()
        .enumerate()
        .position(|(i, &count)| count == 1 && best.menace[i])
    {
        // Every legal solution has either no blockers or at least two here.
        states[group] = UseAttacker::Paired;
        optimize(choices, states, best);
        if best.score < score {
            states[group] = UseAttacker::Unblocked;
            optimize(choices, states, best);
        }
        states[group] = UseAttacker::Open;
    } else {
        best.score = score;
        best.assignments = plan;
    }
}

impl Game<'_> {
    pub(super) fn first_block_weight(&self, attacker: PermanentRef) -> usize {
        self.permanent_by_ref(attacker)
            .map_or(0, |body| usize::from(body.keywords().must_be_blocked))
    }

    pub(super) fn block_requirement_score(
        &self,
        attacker: PermanentRef,
        blocker: PermanentRef,
    ) -> usize {
        let Some(attacker) = self.permanent_by_ref(attacker) else {
            return 0;
        };
        let lure = usize::from(attacker.keywords().lure);
        if self.block_requirements.is_empty() {
            return lure;
        }
        let visits = Visit::of(attacker).zip(self.permanent_by_ref(blocker).and_then(Visit::of));
        lure + self
            .block_requirements
            .iter()
            .filter(|r| visits == Some((r.attacker, r.blocker)))
            .count()
    }

    pub(super) fn plan_required_blocks(
        &self,
        attackers: &[PermanentRef],
        blockers: &[PermanentRef],
        legal: impl Fn(PermanentRef, PermanentRef) -> bool,
    ) -> Plan {
        if !self.has_block_requirements(attackers.iter().copied()) {
            return Plan::default();
        }
        let mut best = Plan {
            menace: attackers
                .iter()
                .map(|&r| {
                    self.permanent_by_ref(r)
                        .is_some_and(|b| b.keywords().menace)
                })
                .collect(),
            first_block_weights: attackers
                .iter()
                .map(|&r| self.first_block_weight(r))
                .collect(),
            capacity: self
                .combat_limit(|c| c.max_blockers)
                .unwrap_or(usize::MAX)
                .min(blockers.len()),
            ..Plan::default()
        };
        let choices: Vec<Vec<Choice>> = blockers
            .iter()
            .map(|&b| {
                attackers
                    .iter()
                    .enumerate()
                    .filter(|&(_, &a)| legal(a, b))
                    .map(|(index, &a)| Choice {
                        attacker: index,
                        weight: self.block_requirement_score(a, b),
                    })
                    .collect()
            })
            .collect();
        optimize(
            &choices,
            &mut vec![UseAttacker::Open; attackers.len()],
            &mut best,
        );
        best
    }

    pub(super) fn has_block_requirements(
        &self,
        attackers: impl Iterator<Item = PermanentRef>,
    ) -> bool {
        !self.block_requirements.is_empty()
            || attackers
                .filter_map(|r| self.permanent_by_ref(r))
                .any(|body| {
                    let keywords = body.keywords();
                    keywords.lure || keywords.must_be_blocked != 0
                })
    }

    fn duel_attack_ref(&self, seat: Seat, index: usize) -> PermanentRef {
        PermanentRef {
            controller: seat,
            id: self.player(seat).battlefield[index].id,
        }
    }

    pub(crate) fn duel_block_plan(&self, seat: Seat, groups: &[Attack]) -> Plan {
        let attackers = groups
            .iter()
            .map(|g| self.duel_attack_ref(seat, g.attacker));
        if !self.has_block_requirements(attackers.clone()) {
            return Plan::default();
        }
        let defender = seat.opponent();
        let blockers = self
            .player(defender)
            .battlefield
            .iter()
            .map(|b| PermanentRef {
                controller: defender,
                id: b.id,
            })
            .collect::<Vec<_>>();
        let landwalk = self.player(defender).landwalk_qualities();
        let limit = self.blocking_power_limit();
        self.plan_required_blocks(&attackers.collect::<Vec<_>>(), &blockers, |a, b| {
            let a = self.permanent_by_ref(a).expect("combat attacker");
            a.keywords().landwalk & landwalk == 0
                && self
                    .permanent_by_ref(b)
                    .is_some_and(|b| b.legal_blocker_for(a, limit))
        })
    }

    pub(crate) fn declared_duel_block_score(&self, seat: Seat, groups: &[Attack]) -> usize {
        groups
            .iter()
            .map(|g| {
                let attacker = self.duel_attack_ref(seat, g.attacker);
                let pair_score = g
                    .blockers
                    .iter()
                    .map(|&b| {
                        self.block_requirement_score(
                            attacker,
                            self.duel_attack_ref(seat.opponent(), b),
                        )
                    })
                    .sum::<usize>();
                pair_score
                    + if g.blockers.is_empty() {
                        0
                    } else {
                        self.first_block_weight(attacker)
                    }
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brute_force(
        choices: &[Vec<Choice>],
        menace: &[bool],
        first_block_weights: &[usize],
        capacity: usize,
        counts: &mut [usize],
    ) -> Option<usize> {
        let Some((options, remaining)) = choices.split_first() else {
            return (!counts
                .iter()
                .zip(menace)
                .any(|(&n, &has_menace)| has_menace && n == 1))
            .then(|| {
                counts
                    .iter()
                    .zip(first_block_weights)
                    .filter_map(|(&count, weight)| (count != 0).then_some(weight))
                    .sum()
            });
        };
        let mut best = brute_force(remaining, menace, first_block_weights, capacity, counts);
        if capacity > 0 {
            for choice in options {
                counts[choice.attacker] += 1;
                let score =
                    brute_force(remaining, menace, first_block_weights, capacity - 1, counts)
                        .map(|score| score + choice.weight);
                best = best.max(score);
                counts[choice.attacker] -= 1;
            }
        }
        best
    }

    #[test]
    fn weighted_block_solver_matches_exhaustive_search_with_caps_and_menace() {
        let mut seed = 59u32;
        for iteration in 0..192 {
            let choices: Vec<Vec<Choice>> = (0..5)
                .map(|_| {
                    (0..4)
                        .filter_map(|attacker| {
                            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                            let weight = ((seed >> 14) % 6) as usize;
                            (weight < 4).then_some(Choice { attacker, weight })
                        })
                        .collect()
                })
                .collect();
            let menace = (0..4)
                .map(|i| iteration & (1 << i) != 0)
                .collect::<Vec<_>>();
            let first_block_weights: Vec<_> = (0..4)
                .map(|group| {
                    if iteration < 16 {
                        0
                    } else {
                        (iteration >> (group + 2)) % 3
                    }
                })
                .collect();
            for capacity in 0..=choices.len() {
                let mut plan = Plan {
                    menace: menace.clone(),
                    first_block_weights: first_block_weights.clone(),
                    capacity,
                    ..Plan::default()
                };
                optimize(
                    &choices,
                    &mut vec![UseAttacker::Open; menace.len()],
                    &mut plan,
                );
                assert_eq!(
                    plan.score,
                    brute_force(
                        &choices,
                        &menace,
                        &first_block_weights,
                        capacity,
                        &mut [0; 4]
                    )
                    .unwrap()
                );
            }
        }
    }
}
