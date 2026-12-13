//! Predict the opponents' next combat for the two-player Forge AI.
use super::*;

/// Check the declared attack with the defender's actual blockers before spending removal.
pub(super) fn answer_lethal_attack(game: &Game, defender: Seat) -> Option<PriorityPlay> {
    let attacker = game.active;
    if defender == attacker
        || game.phase != Phase::Combat
        || game.combat_step != CombatStep::DeclareAttackers
        || game.stack_size() != 0
        || game.outcome != Outcome::InProgress
    {
        return None;
    }
    let mut spells = game
        .player(defender)
        .hand
        .iter()
        .enumerate()
        .filter(|(_, card)| {
            card.hold.kind == crate::monte_carlo::HoldKind::Removal && card.has_type("Instant")
        })
        .peekable();
    spells.peek()?;
    let targets: Vec<_> = game
        .player(attacker)
        .battlefield
        .iter()
        .filter(|b| b.is_attacking())
        .map(|b| Target::Creature {
            controller: attacker,
            id: b.id,
        })
        .collect();
    if targets.is_empty() {
        return None;
    }
    let combat = |g: &mut Game| {
        let incoming = fighters(g.player(attacker), CombatRole::DeclaredAttacker);
        let blocks = assign_block_groups(g, attacker, incoming, &[]).ok()?;
        g.finish_declared_blocks(&blocks).ok()
    };
    let mut trial = game.simulation_copy(SimulationKind::Standard, true);
    combat(&mut trial)?;
    if trial.outcome != Outcome::Win(attacker) {
        return None;
    }
    let mut best = None;
    for (index, card) in spells {
        let source = CastFrom::Hand(index);
        for &target in &targets {
            if crate::ai_timeout::check().is_err() {
                return best.map(|(_, play)| play);
            }
            if !game.valid_target(defender, card, target) {
                continue;
            }
            let alternatives = game.payable_alternatives(defender, source, card, target);
            let additional = game.additional_cost_plays(defender, source, target, card);
            let printed = card
                .additional_costs
                .is_empty()
                .then_some(PriorityPlay::Cast(source, target));
            for play in printed
                .into_iter()
                .chain(additional)
                .chain(
                    alternatives
                        .into_iter()
                        .map(|cost| PriorityPlay::CastAlternative {
                            source,
                            target,
                            cost,
                        }),
                )
            {
                let mut trial = game.simulation_copy(SimulationKind::Standard, true);
                if apply_priority_play(&mut trial, defender, play.clone()).is_err()
                    || trial.resolve_simulation_stack().is_err()
                    || (trial.outcome == Outcome::InProgress && combat(&mut trial).is_none())
                    || trial.outcome == Outcome::Win(attacker)
                {
                    continue;
                }
                let score = position_value(&trial, defender);
                if best.as_ref().is_none_or(|(current, _)| score > *current) {
                    best = Some((score, play));
                }
            }
        }
    }
    best.map(|(_, play)| play)
}

struct CombatForecast {
    life: i32,
    serious: bool,
    ordinary: bool,
}

/// Both danger questions use the same predicted blockers and combat damage.
pub fn next_combat_danger(game: &Game, defender: Seat) -> u8 {
    match forecast_combat(game, defender, 0, &[], false) {
        Some(f) if f.serious => 2,
        Some(f) if f.ordinary => 1,
        _ => 0,
    }
}

/// Forge uses MIN for danger and MAX when no change in life needs reporting.
/// Exclusions are battlefield IDs of creatures unavailable to block this combat.
pub fn predict_next_combats_remaining_life(
    game: &Game,
    defender: Seat,
    serious: bool,
    check_diff: bool,
    payment: i32,
    excluded_blockers: &[u64],
) -> i32 {
    let Some(f) = forecast_combat(game, defender, payment, excluded_blockers, check_diff) else {
        return i32::MAX;
    };
    let threatened = if serious { f.serious } else { f.ordinary };
    if threatened {
        i32::MIN
    } else if check_diff {
        f.life
    } else {
        i32::MAX
    }
}

fn forecast_combat(
    game: &Game,
    defender: Seat,
    payment: i32,
    excluded: &[u64],
    check_diff: bool,
) -> Option<CombatForecast> {
    let attacker = defender.opponent();
    let attacking = game.player(attacker);
    let defending = game.player(defender);
    if game.loss_prevented(defender) {
        return None;
    }
    let this_combat =
        game.active == attacker && matches!(game.phase, Phase::Upkeep | Phase::Draw | Phase::Main1);
    let role = if this_combat {
        CombatRole::Attacker
    } else {
        CombatRole::NextTurnAttacker
    };
    let incoming = fighters(attacking, role);
    if incoming.is_empty() {
        return None;
    }
    let (low, high) = defending.danger_thresholds;
    let (mut biggest_hit, mut special) = (0i64, false);
    for a in &incoming {
        let c = &attacking.battlefield[a.index].card;
        biggest_hit += i64::from(a.power) * if a.keywords.double_strike { 2 } else { 1 };
        special |= c.commander.is_some()
            || a.keywords.infect
            || c.script.contains("MustBeBlocked:")
            || c.script.lines().any(|line| line.starts_with("T:"));
    }
    let life = i64::from(defending.life);
    if !check_diff
        && !special
        && !attacking.has_damage_replacement
        && !defending.has_damage_replacement
        && life - biggest_hit - i64::from(payment) >= life.min(i64::from(high.max(low))).max(1)
    {
        return None;
    }

    let mut combat = if game.stack_size() == 0 {
        game.clone()
    } else {
        game.simulation_copy(SimulationKind::Standard, false)
    };
    combat.active = attacker;
    combat.phase = Phase::Combat;
    combat.combat_step = CombatStep::Begin;
    if !this_combat {
        for permanent in &mut combat.player_mut(attacker).battlefield {
            permanent.untap(&mut Default::default());
            permanent.summoning_sick = false;
        }
    }
    let mut declared = incoming.iter().map(|a| a.index).collect();
    keep_payable_attackers(&combat, attacker, &mut declared);
    if declared.is_empty() {
        return None;
    }
    let blocks = choose_block_groups_excluding(&combat, attacker, &declared, excluded).ok()?;
    let mut serious_warning = false;
    let mut ordinary_warning = false;
    for group in blocks.iter().filter(|a| a.blockers.is_empty()) {
        let script = attacking.battlefield[group.attacker].card.script;
        if let Some(flag) = script
            .lines()
            .find_map(|s| s.strip_prefix("SVar:MustBeBlocked:"))
        {
            serious_warning |= !flag.is_empty();
            ordinary_warning |= flag.eq_ignore_ascii_case("true")
                || flag.eq_ignore_ascii_case("attackingplayer")
                || flag.eq_ignore_ascii_case("attackingplayerconservative") && {
                    let bodies = |p: &Player| {
                        p.battlefield
                            .iter()
                            .filter(|b| b.power_toughness().is_some())
                            .count()
                    };
                    bodies(defending) >= 3 && bodies(defending) > bodies(attacking)
                };
        }
    }
    combat.forecast_blocked_combat(&blocks).ok()?;
    let after = combat.player(defender);
    let threatened_commander = incoming
        .iter()
        .filter_map(|a| attacking.battlefield[a.index].card.commander)
        .any(|id| defending.damage_from(id) < 21 && after.damage_from(id) >= 21);
    let threshold = game.combat_danger_threshold(defender);
    let paid_life = after.life.saturating_sub(payment);
    let shields_life = defending.battlefield.iter().any(|b| match b.card.name {
        "Worship" => defending
            .battlefield
            .iter()
            .any(|b| b.power_toughness().is_some()),
        "Elderscale Wurm" => defending.life >= 7,
        _ => false,
    });
    Some(CombatForecast {
        life: after.life,
        serious: serious_warning || threatened_commander || after.poison >= 10 || paid_life < 1,
        ordinary: !shields_life
            && (ordinary_warning
                || threatened_commander
                || after.poison > defending.poison.max(7)
                || paid_life < threshold.min(defending.life)),
    })
}
