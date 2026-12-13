//! Flat Monte Carlo attack selection for the supported two-player engine.
use super::*;
use crate::monte_carlo::{Config, compare_plays};

#[derive(Debug, PartialEq, Eq)]
pub struct AttackChoice {
    pub attackers: Vec<usize>,
    pub candidates: usize,
    pub samples: usize,
    pub(crate) decision: crate::monte_carlo::statistics::Decision<'static>,
    pub(crate) changed: bool,
}

fn candidates(game: &Game, seat: Seat, heuristic: Vec<usize>) -> Vec<Vec<usize>> {
    let mut legal = duel_attackers(game, seat);
    legal.sort_by_key(|a| {
        std::cmp::Reverse((u32::from(a.power) * 2 + u32::from(a.toughness), a.power))
    });
    let mut choices = Vec::new();
    let mut add = |mut c: Vec<usize>| {
        c.sort_unstable();
        if choices.len() < 6
            && !choices.contains(&c)
            && game.meets_attack_requirements(seat, &c)
            && (c.is_empty() || !game.attacks_prohibited())
        {
            choices.push(c);
        }
    };
    add(heuristic.clone());
    add(Vec::new());
    add(legal.iter().map(|a| a.index).collect());
    if heuristic.len() >= 2 {
        for a in legal
            .iter()
            .rev()
            .filter(|a| heuristic.contains(&a.index))
            .take(2)
        {
            add(heuristic
                .iter()
                .copied()
                .filter(|i| *i != a.index)
                .collect());
        }
    }
    for a in legal
        .iter()
        .filter(|a| !heuristic.contains(&a.index))
        .take(2)
    {
        let mut more = heuristic.clone();
        more.push(a.index);
        add(more);
    }
    choices
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PositionScore {
    pub strategic: i64,
    pub available: i64,
}

pub fn position_scores(game: &Game, seat: Seat) -> PositionScore {
    score_with_weight(game, seat, 100)
}

pub fn position_value(game: &Game, seat: Seat) -> i64 {
    position_with_weight(game, seat, 100)
}

pub(crate) fn position_with_weight(game: &Game, seat: Seat, weight: u32) -> i64 {
    score_with_weight(game, seat, weight).strategic
}

fn score_with_weight(game: &Game, seat: Seat, weight: u32) -> PositionScore {
    if game.outcome != Outcome::InProgress {
        let v = match game.outcome {
            Outcome::Win(w) if w == seat => 20000,
            Outcome::Win(_) => -20000,
            _ => 0,
        };
        return PositionScore {
            strategic: v,
            available: v,
        };
    }
    let score = crate::state_evaluator::game_position(game, seat);
    let adjustment = crate::monte_carlo::strategic_adjustment(game, seat, weight);
    PositionScore {
        strategic: score.strategic + adjustment,
        available: score.available + adjustment,
    }
}
/// Estimate the opponent's next attack and the pressure from the evaluating player's next attack.
/// The combat predictor gives the defending AI its normal blocks on an independent board.
pub fn risk_adjustment(game: &Game, seat: Seat, cfg: &Config) -> i64 {
    if cfg.risk_weight_percent == 0 || game.outcome != Outcome::InProgress {
        return 0;
    }
    let danger = match next_combat_danger(game, seat) {
        2 => -700,
        1 => -260,
        _ => 0,
    };
    let pressure = if next_combat_danger(game, seat.opponent()) > 0 {
        120
    } else {
        0
    };
    ((danger + pressure)
        * i64::from(cfg.risk_weight_percent * game.player(seat).deck_plan.risk_percent() / 100)
        + 50)
        .div_euclid(100)
}

fn run_sample(game: &Game, attackers: &[usize], seed: u64, cfg: &Config) -> Option<i64> {
    let seat = game.active;
    let mut rng = Rng::new(seed);
    let mut copy = game.sample_hidden(seat, |cards| rng.shuffle(cards));
    fight_rollout(&mut copy, attackers).ok()?;
    let policy = AiPolicy::default();
    if copy.outcome == Outcome::InProgress {
        copy.advance_with_responses().ok()?;
        main_phase_with_limit(&mut copy, policy, cfg.max_playout_plays).ok()?;
    }
    value_after_main2(copy, seat, cfg, 0).map(|(value, _)| value)
}

pub(super) fn value_after_main2(
    mut copy: Game,
    seat: Seat,
    cfg: &Config,
    selection: i64,
) -> Option<(i64, bool)> {
    const WIN: i64 = 20_000;
    const LOOKAHEAD_LOSS_PENALTY: i64 = 1_500;
    if copy.outcome != Outcome::InProgress {
        let won = copy.outcome == Outcome::Win(seat);
        return Some((if won { WIN } else { -WIN }, won));
    }
    let board_value =
        |g: &Game| position_with_weight(g, seat, cfg.strategic_weight_percent) + selection;
    let own = (board_value(&copy)
        + risk_adjustment(&copy, seat, cfg)
        + crate::monte_carlo::hold_up_bonus(&copy, seat, cfg))
    .clamp(1 - WIN, WIN - 1);
    if cfg.opponent_lookahead_percent == 0 {
        return Some((own, false));
    }
    let policy = AiPolicy::default();
    while copy.outcome == Outcome::InProgress && copy.phase != Phase::Main1 {
        copy.advance_with_responses().ok()?;
    }
    if copy.outcome == Outcome::InProgress && copy.active != seat {
        main_phase_with_limit(&mut copy, policy, cfg.max_playout_plays).ok()?;
        if copy.outcome == Outcome::InProgress {
            copy.advance_with_responses().ok()?;
            let opposite = copy.active;
            let attacks = choose_attackers(&copy, opposite);
            fight_rollout(&mut copy, &attacks).ok()?;
            if copy.outcome == Outcome::InProgress {
                copy.advance_with_responses().ok()?;
                main_phase_with_limit(&mut copy, policy, cfg.max_playout_plays).ok()?;
            }
        }
    }
    let later = match copy.outcome {
        Outcome::InProgress => board_value(&copy).clamp(1 - WIN, WIN - 1),
        Outcome::Win(winner) if winner == seat => own + LOOKAHEAD_LOSS_PENALTY,
        _ => own - LOOKAHEAD_LOSS_PENALTY,
    };
    let weight = i64::from(cfg.opponent_lookahead_percent.min(100));
    Some((
        (own + (later - own) * weight / 100).clamp(1 - WIN, WIN - 1),
        false,
    ))
}
pub fn search_attacks(game: &Game, cfg: &Config, seed: u64) -> Result<AttackChoice, &'static str> {
    if game.is_search_simulation() {
        return Err("nested rollouts are disabled");
    }
    if game.phase != Phase::Combat || game.outcome != Outcome::InProgress {
        return Err("attack search requires live combat");
    }
    let options = candidates(game, game.active, choose_attackers(game, game.active));
    let adjusted = Config {
        max_playout_plays: cfg.playout_length(game.player(game.active)),
        ..*cfg
    };
    let comparison = compare_plays(&adjusted, options.len(), seed, |i, s, cfg| {
        run_sample(game, &options[i], s, cfg).map(|score| (score, false))
    });
    Ok(AttackChoice {
        attackers: options[comparison.best].clone(),
        candidates: options.len(),
        samples: comparison.samples,
        decision: comparison.decision(options.len(), options[comparison.best].is_empty()),
        changed: comparison.best != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rollout_scores_keep_forced_wins_and_losses_outside_live_positions() {
        let p = Player::default();
        let g = Game::new([p.clone(), p]);
        let cfg = Config {
            risk_weight_percent: 0,
            hold_mana_weight_percent: 0,
            ..Default::default()
        };
        for (bonus, score) in [(50_000, 19_999), (-50_000, -19_999)] {
            assert_eq!(
                value_after_main2(g.clone(), Seat::One, &cfg, bonus),
                Some((score, false))
            );
        }
        let mut finished = g;
        finished.outcome = Outcome::Win(Seat::Two);
        assert_eq!(
            value_after_main2(finished.clone(), Seat::Two, &cfg, -50_000),
            Some((20_000, true))
        );
        assert_eq!(
            value_after_main2(finished, Seat::One, &cfg, 50_000),
            Some((-20_000, false))
        );
    }
}
