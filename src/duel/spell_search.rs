use super::*;
use crate::monte_carlo::{Config, DecisionOutcome, compare_plays};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpellSearchReason {
    NoPlay,
    SingleCandidate,
    NoTime,
    TooSlow,
    HeuristicUnsimulatable,
    Wins,
    KeptHeuristic,
    Override,
    Hold,
}

impl SpellSearchReason {
    fn label(self) -> &'static str {
        match self {
            Self::NoPlay | Self::SingleCandidate => "single-candidate",
            Self::HeuristicUnsimulatable => "heuristic-unsimulatable",
            Self::NoTime => "no-time",
            Self::TooSlow => "too-slow",
            Self::Wins => "wins",
            Self::KeptHeuristic => "kept-heuristic",
            Self::Override => "override",
            Self::Hold => "hold",
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SpellChoice {
    pub action: Option<(CastFrom, Target)>,
    pub reason: SpellSearchReason,
    pub candidates: usize,
    pub candidates_evaluated: usize,
    pub pruned: usize,
    pub target_variants: usize,
    pub override_target: Option<Target>,
    pub samples: usize,
}
type Action = (CastFrom, Target);

/// Compare paying the printed cost, paying a card's alternative cost, and passing priority.
pub(crate) fn choose_alternative_cast(
    game: &mut Game,
    seat: Seat,
    config: Option<Config>,
    strength: crate::monte_carlo::Strength,
) -> Option<PriorityPlay> {
    let mut plays = game.alternative_plays(seat);
    let p = game.player(seat);
    let profile = strength.apply(config.unwrap_or_default());
    if p.monte_carlo.enabled(config.is_some())
        && !p.monte_carlo.is_tripped(game.turn)
        && let Some((play, _)) =
            game.discard_counter_response(seat, profile.discovery && profile.extra_candidates > 0)
    {
        plays.push(play);
    }
    let reactive = game.stack_size() != 0;
    let rollouts = (!game.is_search_simulation()
        && p.monte_carlo.enabled(config.is_some())
        && !p.monte_carlo.is_tripped(game.turn))
    .then(|| {
        p.monte_carlo
            .config(game.turn, config.unwrap_or_default(), strength)
    })
    .flatten();
    if reactive && rollouts.is_some() {
        game.note_search_stats(|s| s.note_reactive_point("RESPOND", !plays.is_empty()));
    }
    if plays.is_empty() {
        return None;
    }
    let baseline = game.simulate_play(true, |_| Ok(())).ok()?;
    let mut best = position_value(&baseline, seat);
    let mut fallback = None;
    for (i, play) in plays.iter().enumerate() {
        if let PriorityPlay::Cast(source, Target::Spell(id)) | PriorityPlay::CastAlternative { source, target: Target::Spell(id), .. } = *play
            && let Some((threat, _)) = game.spell_on_stack(id)
            && source.card_in(game, seat)?.spell.iter().any(|e| matches!(e, Effect::Counter(rule) if rule.ai_minimum_mana_value.is_some_and(|min| threat.printed_mana_value() + u32::from(threat.x_paid) * u32::from(threat.cost.x_symbols) < min)))
        { continue; }
        let Ok(after) = game.simulate_play(true, |g| apply_priority_play(g, seat, play.clone()))
        else {
            continue;
        };
        let score = position_value(&after, seat);
        if score > best {
            fallback = Some(i);
            best = score;
        }
    }
    let Some(mut cfg) = rollouts else {
        return fallback.map(|i| plays[i].clone());
    };
    cfg.max_playout_plays = cfg.playout_length(p);
    cfg.control_factor = crate::monte_carlo::ControlFactor::for_player(p, cfg.category_hold);
    let mut choices = vec![fallback];
    choices.extend((0..plays.len()).map(Some).filter(|i| *i != fallback));
    if fallback.is_some() {
        choices.push(None);
    } else {
        cfg.heuristic_bonus /= 4;
    }
    let start = Instant::now();
    let comparison = compare_plays(&cfg, choices.len(), game.search_seed(), |i, seed, cfg| {
        let choice = choices[i].map(|i| plays[i].clone());
        if !reactive {
            return priority_sample(game, choice, seed, cfg);
        }
        let mut copy = game.sample_hidden_for(seat, seed);
        let played = choice.is_some();
        if let Some(play) = choice {
            apply_priority_play(&mut copy, seat, play).ok()?;
        }
        copy.resolve_simulation_stack().ok()?;
        Some((
            position_with_weight(&copy, seat, cfg.strategic_weight_percent),
            played && copy.outcome == Outcome::Win(seat),
        ))
    });
    let outcome = match comparison.samples {
        0 => DecisionOutcome::NoTime,
        1 => DecisionOutcome::TooSlow,
        _ => DecisionOutcome::Completed,
    };
    let chosen = choices[comparison.best];
    let decision = comparison.decision(choices.len(), chosen.is_none());
    let elapsed = start.elapsed();
    if reactive {
        game.note_search_stats(|s| {
            s.note_reactive_result(
                "RESPOND",
                decision,
                chosen != fallback,
                chosen.is_none(),
                elapsed,
            );
        });
    }
    game.record_rollouts(seat, outcome, elapsed, decision, 0);
    chosen.map(|i| plays[i].clone())
}

fn play_sample(
    game: &Game,
    action: Option<Action>,
    seed: u64,
    cfg: &Config,
) -> Option<(i64, bool)> {
    priority_sample(
        game,
        action.map(|(source, target)| PriorityPlay::Cast(source, target)),
        seed,
        cfg,
    )
}

fn priority_sample(
    game: &Game,
    action: Option<PriorityPlay>,
    seed: u64,
    cfg: &Config,
) -> Option<(i64, bool)> {
    let seat = game.active;
    let bonus = match &action {
        Some(PriorityPlay::Cast(source, _)) => source.card_in(game, seat).map_or(0, |c| {
            crate::monte_carlo::selection_bonus(c, cfg.strategic_weight_percent)
                + crate::game::hand_search::TutorAbility::spell(c).map_or(0, |t| {
                    game.tutor_bonus(seat, c, t, cfg.strategic_weight_percent)
                })
        }),
        Some(PriorityPlay::HandSearch { index, ability }) => game
            .player(seat)
            .hand
            .get(*index)
            .and_then(|c| {
                c.hand_searches.get(*ability).map(|a| {
                    game.tutor_bonus(
                        seat,
                        c,
                        crate::game::hand_search::TutorAbility::Hand(*a),
                        cfg.strategic_weight_percent,
                    )
                })
            })
            .unwrap_or(0),
        _ => 0,
    };
    let mut copy = game.sample_hidden_for(seat, seed);
    let policy = AiPolicy::default();
    let played = action.is_some();
    if let Some(play) = action {
        match play {
            PriorityPlay::Cast(source, target) => copy.try_ai_cast(source, |_| target).ok()?,
            other => simulation_picker::apply_in_simulator(&mut copy, seat, other).ok()?,
        };

        copy.resolve_with_responses().ok()?;
        if copy.outcome == Outcome::InProgress {
            main_phase_with_limit(&mut copy, policy, cfg.max_playout_plays.saturating_sub(1))
                .ok()?;
        }
    }
    if copy.phase == Phase::Main1 && copy.outcome == Outcome::InProgress {
        copy.advance_with_responses().ok()?;
        let attackers = choose_attackers(&copy, seat);
        fight_rollout(&mut copy, &attackers).ok()?;
        if copy.outcome == Outcome::InProgress {
            copy.advance_with_responses().ok()?;
            main_phase_with_limit(&mut copy, policy, cfg.max_playout_plays).ok()?;
        }
    }
    attack_search::value_after_main2(copy, seat, cfg, bonus)
        .map(|(value, won)| (value, won && played))
}

/// At the last opposing end step, compare bouncing a blocker now with keeping the spell.
pub(super) fn end_step_bounce(
    game: &mut Game,
    seat: Seat,
    policy: AiPolicy,
) -> Option<(CastFrom, Target)> {
    let p = game.player(seat);
    if game.is_search_simulation() || !p.monte_carlo.enabled(policy.spell_search.is_some()) {
        return None;
    }
    let mut cfg = p.monte_carlo.config(
        game.turn,
        policy.spell_search.unwrap_or_default(),
        policy.rollout_strength(game),
    )?;
    // Forge gives passing a quarter of the usual heuristic bonus when all plays
    // were discovered by search and the heuristic approved none.
    cfg.heuristic_bonus /= 4;
    let mut actions = vec![None];
    for (index, card) in p.hand.iter().enumerate() {
        if !card.has_type("Instant")
            || !card.spell.iter().any(|e| {
                matches!(
                    e,
                    Effect::MoveCreature(Destination::Hand) | Effect::ReturnSpellOrPermanent(_)
                )
            })
        {
            continue;
        }
        let source = CastFrom::Hand(index);
        let defender = seat.opponent();
        for b in &game.player(defender).battlefield {
            let target = Target::Creature {
                controller: defender,
                id: b.id,
            };
            if p.battlefield.iter().any(|a| {
                a.power_toughness().is_some_and(|(power, _)| power > 0)
                    && !a.attack_forbidden()
                    && b.legal_blocker_for(a, game.blocking_power_limit())
            }) && game.payment_from_x(seat, source, target, 0, true).is_ok()
            {
                actions.push(Some((source, target)));
            }
        }
    }
    game.note_search_stats(|s| s.note_reactive_point("END_STEP", actions.len() > 1));
    if actions.len() == 1 {
        return None;
    }
    let start = Instant::now();
    let comparison = crate::monte_carlo::compare_plays(
        &cfg,
        actions.len(),
        game.search_seed(),
        |i, seed, cfg| {
            let mut copy = game.sample_hidden_for(seat, seed);
            if let Some((source, target)) = actions[i] {
                copy.cast_with_priority(seat, source, target, copy.ai_x_for(seat, source, target))
                    .ok()?;
                copy.resolve_with_responses().ok()?;
            }
            while copy.outcome == Outcome::InProgress && copy.phase != Phase::Main1 {
                copy.advance_with_responses().ok()?;
            }
            if copy.outcome == Outcome::InProgress {
                if copy.active != seat {
                    return None;
                }
                main_phase_with_limit(&mut copy, AiPolicy::default(), cfg.max_playout_plays)
                    .ok()?;
                if copy.outcome == Outcome::InProgress {
                    copy.advance_with_responses().ok()?;
                    let attackers = choose_attackers(&copy, seat);
                    fight_rollout(&mut copy, &attackers).ok()?;
                }
                if copy.outcome == Outcome::InProgress {
                    copy.advance_with_responses().ok()?;
                    main_phase_with_limit(&mut copy, AiPolicy::default(), cfg.max_playout_plays)
                        .ok()?;
                }
            }
            Some((
                position_with_weight(&copy, seat, cfg.strategic_weight_percent),
                copy.outcome == Outcome::Win(seat) && i > 0,
            ))
        },
    );
    let outcome = match comparison.samples {
        0 => crate::monte_carlo::DecisionOutcome::NoTime,
        1 => crate::monte_carlo::DecisionOutcome::TooSlow,
        _ => crate::monte_carlo::DecisionOutcome::Completed,
    };
    let chosen = actions[comparison.best];
    let decision = comparison.decision(actions.len(), chosen.is_none());
    let elapsed = start.elapsed();
    game.note_search_stats(|s| {
        s.note_reactive_result(
            "END_STEP",
            decision,
            chosen.is_some(),
            chosen.is_none(),
            elapsed,
        );
    });
    game.record_rollouts(seat, outcome, elapsed, decision, 0);
    chosen
}

/// Compare castable spells and passing on private boards. Index zero is the existing heuristic.
pub fn search_main_cast(game: &Game, cfg: &Config, seed: u64) -> Result<SpellChoice, &'static str> {
    let start = Instant::now();
    compare_main_plays(game, main_cast_candidates(game, cfg), cfg, seed, start)
}

/// Main-phase spells the picker can compare, ordered by the heuristic.
pub fn main_cast_candidates(game: &Game, cfg: &Config) -> Vec<(CastFrom, Target)> {
    let mut ranked = Vec::new();
    visit_casts(game, true, true, |action, score| {
        ranked.push((action, score));
        true
    });
    super::cast_order::sort_approved(game, &mut ranked, |(source, _)| *source);
    let mut extras = 0;
    ranked.retain(|((source, _), _)| {
        let c = source
            .card_in(game, game.active)
            .expect("visit_casts only visits present cards");
        if !game.flat_mc_only_play(game.active, c, true) {
            return true;
        }
        if !cfg.discovery
            || extras >= cfg.extra_candidates
            || !(c.discoverable_spell_effects(cfg.broad_discovery)
                || c.discoverable_cost_reducer()
                || c.nonland_mana_permanent())
        {
            return false;
        }
        extras += 1;
        true
    });
    ranked.into_iter().map(|(action, _)| action).collect()
}
/// Compare an explicitly ordered set of approved spell plays, retaining the first as fallback.
pub fn search_main_plays(
    game: &Game,
    plays: &[(CastFrom, Target)],
    cfg: &Config,
    seed: u64,
) -> Result<SpellChoice, &'static str> {
    compare_main_plays(game, plays.iter().copied(), cfg, seed, Instant::now())
}
fn compare_main_plays(
    game: &Game,
    plays: impl IntoIterator<Item = Action>,
    cfg: &Config,
    seed: u64,
    start: Instant,
) -> Result<SpellChoice, &'static str> {
    if game.is_search_simulation() {
        return Err("nested rollouts are disabled");
    }
    if game.outcome != Outcome::InProgress
        || game.stack_size() != 0
        || !matches!(game.phase, Phase::Main1 | Phase::Main2)
    {
        return Err("spell search requires a main phase with priority");
    }
    let mut options = Vec::new();
    let mut unique = std::collections::HashSet::new();
    let mut save_cantrips = None;
    for (source, target) in plays {
        let card = source
            .card_in(game, game.active)
            .ok_or("missing candidate")?;
        if card.is_cantrip()
            && *save_cantrips.get_or_insert_with(|| game.win_likely_soon(game.active))
        {
            continue;
        }

        if game.payment_from(source, target).is_err() {
            continue;
        }
        // Zone and flashback sacrifice are part of a cast. Two copies in hand with the same
        // rules, origin and targets need just one sample, retaining the first physical card.
        let zone = match source {
            CastFrom::Hand(_) => (0, [None; 3]),
            CastFrom::Command(i) => (1, [Some(i as u64), None, None]),
            CastFrom::Flashback { sacrifice, .. } => (2, [Some(sacrifice), None, None]),
            CastFrom::FlashbackThree { sacrifices, .. } => (2, sacrifices.map(Some)),
            CastFrom::Graveyard(_) => (4, [None; 3]),
            CastFrom::Escape { owner, .. } => (16 + owner as u8, [None; 3]),
            CastFrom::GrantedEscape { owner, exiles, .. } => {
                (20 + owner as u8, [Some(u64::from(exiles)), None, None])
            }
            CastFrom::CreatureGraveyard { owner, cost, .. } => {
                (12 + owner as u8, [cost.creature(), None, None])
            }
            CastFrom::OtherGraveyard { cost, .. } => {
                use crate::game::GraveyardCost::*;
                match cost {
                    Printed => (6, [None; 3]),
                    FlashbackMana => (7, [None; 3]),
                    FlashbackSacrifice(id) => (7, [Some(id), None, None]),
                    FlashbackThree(ids) => (7, ids.map(Some)),
                }
            }
            CastFrom::EffectGraveyard(_) => (8, [None; 3]),
            CastFrom::GrantedExile { owner, id } => (9, [Some(owner as u64), Some(id), None]),
            CastFrom::FreeExile { owner, id } => (10, [Some(owner as u64), Some(id), None]),
            CastFrom::LibraryTop | CastFrom::EffectLibrary(_) => (5, [None; 3]),
            CastFrom::EffectSideboard(_) => continue,
            CastFrom::ManaFlashback(_) => (2, [None; 3]),
            CastFrom::EffectExile(_) | CastFrom::Deferred(_) | CastFrom::Airbent(_) => {
                (3, [None; 3])
            }
        };
        if unique.insert((card.name, card.script, zone, target)) {
            options.push(Some((source, target)));
        }
    }
    let rollout_only = |source: CastFrom| {
        source
            .card_in(game, game.active)
            .is_some_and(|c| game.flat_mc_only_play(game.active, c, true))
    };
    options.sort_by_key(|play| play.is_some_and(|(source, _)| rollout_only(source)));
    let all_extra =
        !options.is_empty() && options[0].is_some_and(|(source, _)| rollout_only(source));
    options = crate::monte_carlo::diversify(&options, cfg.max_candidates.max(1), |play| {
        play.expect("only cast candidates")
            .0
            .card_in(game, game.active)
            .expect("source was checked")
    });
    let base = options.len();
    let extras = options
        .iter()
        .flatten()
        .filter(|(source, _)| rollout_only(*source))
        .count();
    game.note_search_stats(|s| s.note_main_point(base - extras, extras, false));
    let p = game.player(game.active);
    let hold = base != 0 && cfg.consider_holding && p.hand.len() <= 7 && {
        let available = p.available_mana_estimate();
        p.hand.iter().any(|c| {
            !c.is_land()
                && (c.has_type("Instant") || game.spell_has_flash(game.active, c))
                && c.cost.remaining() as usize <= available
        })
    };
    let mut variants = Vec::new();
    for (source, target) in options.iter().flatten().copied() {
        if variants.len() >= cfg.target_variants {
            break;
        }
        let card = source
            .card_in(game, game.active)
            .ok_or("missing candidate")?;
        for other in game.alternative_spell_targets(
            game.active,
            card,
            target,
            cfg.target_variants - variants.len(),
        ) {
            if game
                .named_discard_problem(game.active, source, other)
                .is_some()
            {
                continue;
            }
            let play = Some((source, other));
            if !options.contains(&play) && !variants.contains(&play) {
                variants.push(play);
            }
        }
    }
    if hold && !all_extra {
        options.insert(1, None);
    }
    if all_extra {
        options.insert(0, None);
    }
    let first_variant = options.len();
    let target_variants = variants.len();
    options.extend(variants);
    let choice = |i: usize, samples, reason| SpellChoice {
        action: options.get(i).copied().flatten(),
        candidates: options.len(),
        candidates_evaluated: 0,
        pruned: 0,
        target_variants,
        override_target: if i >= first_variant {
            options.get(i).copied().flatten().map(|(_, t)| t)
        } else {
            None
        },
        samples,
        reason,
    };
    match options.len() {
        0 => return Ok(choice(0, 0, SpellSearchReason::NoPlay)),
        1 => return Ok(choice(0, 0, SpellSearchReason::SingleCandidate)),
        _ => {}
    }
    let adjusted = Config {
        max_playout_plays: cfg.playout_length(p),
        budget: cfg.budget.saturating_sub(start.elapsed()),
        // Forge gives passing a quarter of the ordinary heuristic bonus when
        // the picker is comparing it exclusively with discovered spells.
        heuristic_bonus: if all_extra {
            cfg.heuristic_bonus / 4
        } else {
            cfg.heuristic_bonus
        },
        ..*cfg
    };
    if adjusted.budget.is_zero() {
        return Ok(choice(0, 0, SpellSearchReason::NoTime));
    }
    let comparison = compare_plays(&adjusted, options.len(), seed, |i, seed, cfg| {
        let sample = play_sample(game, options[i], seed, cfg);
        if sample.is_none()
            && let Some((source, _)) = options[i]
            && let Some(card) = source.card_in(game, game.active)
        {
            game.note_unsimulatable(card.name);
        }
        sample
    });
    let (best, samples) = (comparison.best, comparison.samples);
    let reason = if comparison.winning {
        SpellSearchReason::Wins
    } else if samples == 0 {
        SpellSearchReason::NoTime
    } else if samples < 2 {
        SpellSearchReason::TooSlow
    } else if comparison.heuristic_unsimulatable {
        SpellSearchReason::HeuristicUnsimulatable
    } else if best == 0 {
        SpellSearchReason::KeptHeuristic
    } else if options[best].is_none() {
        SpellSearchReason::Hold
    } else {
        SpellSearchReason::Override
    };
    Ok(SpellChoice {
        pruned: comparison.pruned,
        candidates_evaluated: comparison.evaluated,
        ..choice(best, samples, reason)
    })
}

pub(super) fn choose_with_policy(game: &mut Game, policy: AiPolicy) -> Option<PriorityPlay> {
    let seat = game.active;
    let controller = &game.player(seat).monte_carlo;
    let flat_mc = !game.is_search_simulation()
        && controller.enabled(policy.spell_search.is_some())
        && !controller.is_tripped(game.turn);
    if flat_mc
        && let Some(play) = game.finishing_draw(
            seat,
            (0..game.player(seat).hand.len())
                .map(CastFrom::Hand)
                .filter(|&s| {
                    !game.holds_high_tide_piece(seat, s) && game.approves_finishing_draw(seat, s)
                }),
        )
    {
        return Some(PriorityPlay::Cast(play.0, play.1));
    }
    if flat_mc
        && let Some(source) = game
            .sure_library_cut(seat, (0..game.player(seat).hand.len()).map(CastFrom::Hand))
            .or_else(|| {
                game.sure_will_replay(seat, (0..game.player(seat).hand.len()).map(CastFrom::Hand))
            })
    {
        return Some(PriorityPlay::Cast(source, Target::None));
    }
    if flat_mc
        && let Some(mut cfg) = controller.config(
            game.turn,
            policy.spell_search.unwrap_or_default(),
            policy.rollout_strength(game),
        )
    {
        if let Some(play) = game.next_storm_cast() {
            return Some(PriorityPlay::Cast(play.0, play.1));
        }
        let candidates: Vec<_> = (0..game.player(seat).hand.len())
            .map(CastFrom::Hand)
            .filter(|&s| !game.holds_high_tide_piece(seat, s))
            .collect();
        let mut ordinary = None;
        if let Some(play) = game.assembly_choice(seat, &candidates, |source| {
            let choices = ordinary.get_or_insert_with(|| {
                let mut choices = Vec::new();
                visit_casts(game, true, true, |action, _| {
                    choices.push(action);
                    true
                });
                choices
            });
            let c = source.card_in(game, seat)?;
            let payable_x = |target| c.cost.x_symbols == 0 || game.ai_x(source, target) > 0;
            if let Some((_, target)) = choices.iter().find(|(s, _)| *s == source)
                && payable_x(*target)
            {
                return Some(PriorityPlay::Cast(source, *target));
            }
            if game.ai_failed_to_cast(source)
                || game.doomsday_cast_problem(seat, c, false).is_some()
                || game.cheat_cast_problem(seat, c).is_some()
                || game.dredge_cast_problem(seat, c).is_some()
                || game.mill_outlet_problem(seat, c, true, None).is_some()
                || !game.valid_target(seat, c, Target::None)
            {
                return None;
            }
            if game.payment_from(source, Target::None).is_ok() && payable_x(Target::None) {
                return Some(PriorityPlay::Cast(source, Target::None));
            }
            game.assembly_fallback_cast(source)
                .map(PriorityPlay::AssemblyCast)
        }) {
            if let PriorityPlay::Cast(_, target) = play.approval {
                game.reserve_combo_mana(seat, (play.source, target), &play.remaining);
            }
            return Some(play.approval);
        }
        let start = Instant::now();
        cfg.control_factor = crate::monte_carlo::ControlFactor::for_player(
            game.player(game.active),
            cfg.category_hold,
        );
        match search_main_cast(game, &cfg, game.search_seed()) {
            Ok(result) if result.reason == SpellSearchReason::NoPlay => return None,
            Ok(result) => {
                let outcome = match result.reason {
                    SpellSearchReason::TooSlow => DecisionOutcome::TooSlow,
                    SpellSearchReason::NoTime => DecisionOutcome::NoTime,
                    _ => DecisionOutcome::Completed,
                };
                game.record_rollouts(
                    seat,
                    outcome,
                    start.elapsed(),
                    crate::monte_carlo::statistics::Decision {
                        reason: result.reason.label(),
                        rollouts: result.samples,
                        pruned: result.pruned,
                        decided_by_rollouts: matches!(
                            result.reason,
                            SpellSearchReason::Wins
                                | SpellSearchReason::KeptHeuristic
                                | SpellSearchReason::Hold
                                | SpellSearchReason::Override
                        ),
                    },
                    result.target_variants,
                );
                return result
                    .action
                    .map(|(source, target)| PriorityPlay::Cast(source, target));
            }
            Err(message) => {
                game.record_search_failure(seat, start.elapsed(), message);
                return best_heuristic_play(game);
            }
        }
    }
    let play = best_heuristic_play(game);
    if flat_mc {
        game.note_search_stats(|s| s.note_main_point(usize::from(play.is_some()), 0, true));
    }
    play
}

#[derive(PartialEq)]
enum SelectedTargets {
    Single(Target),
    Board(crate::game::board_ability::Targets),
    Loyalty(crate::game::loyalty::Targets),
}

/// Keep the first physical copy of an approved play with the same host name,
/// ability description, and selected targets. Distinct ways of paying for a
/// spell in another zone keep their own candidate.
pub fn dedupe_rollout_plays(
    game: &Game,
    seat: Seat,
    plays: impl IntoIterator<Item = PriorityPlay>,
) -> Vec<PriorityPlay> {
    let player = game.player(seat);
    let permanent = |id| {
        player
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .map(|b| &b.card)
    };
    let mut keys = Vec::new();
    let mut distinct = Vec::new();
    for action in plays {
        let candidate = match &action {
            PriorityPlay::Cast(CastFrom::Hand(i), t) => player
                .hand
                .get(*i)
                .map(|c| (c, SelectedTargets::Single(*t))),
            PriorityPlay::Land(i) => player
                .hand
                .get(*i)
                .map(|c| (c, SelectedTargets::Single(Target::None))),
            PriorityPlay::TapDamage { source, target }
            | PriorityPlay::CounterDamage { source, target } => {
                permanent(*source).map(|c| (c, SelectedTargets::Single(*target)))
            }
            PriorityPlay::Loyalty(play) => {
                permanent(play.source).map(|c| (c, SelectedTargets::Loyalty(play.targets)))
            }
            PriorityPlay::BoardAbility(play) => game
                .permanent_by_ref(play.source)
                .map(|b| (&b.card, SelectedTargets::Board(play.targets))),
            PriorityPlay::Room(crate::game::rooms::Action::Unlock { room, .. }) => {
                permanent(*room).map(|c| (c, SelectedTargets::Single(Target::None)))
            }
            PriorityPlay::Room(crate::game::rooms::Action::Key { source, target }) => {
                permanent(*source).map(|c| {
                    (
                        c,
                        SelectedTargets::Single(Target::Creature {
                            controller: seat,
                            id: *target,
                        }),
                    )
                })
            }
            _ => None,
        };
        let key = candidate.and_then(|(card, targets)| {
            let play = PlannedPlay {
                action: action.clone(),
                card: card.game_id?,
            };
            Some((
                card.game_name(),
                play.description_of(game, card, false)?,
                targets,
            ))
        });
        if let Some(key) = key {
            if keys.contains(&key) {
                continue;
            }
            keys.push(key);
        } else if distinct.contains(&action) {
            continue;
        }
        distinct.push(action);
    }
    distinct
}

/// Compare priority actions on the same hidden-information samples, with the heuristic choice first.
pub(super) fn compare_priority_plays(
    game: &mut Game,
    mut cfg: Config,
    cast: Option<PriorityPlay>,
    plays: Vec<PriorityPlay>,
) -> Option<PriorityPlay> {
    let seat = game.active;
    let mut choices: Vec<_> = dedupe_rollout_plays(game, seat, cast.into_iter().chain(plays))
        .into_iter()
        .map(Some)
        .collect();
    if cfg.consider_holding {
        choices.push(None);
    }
    let start = Instant::now();
    cfg.control_factor =
        crate::monte_carlo::ControlFactor::for_player(game.player(seat), cfg.category_hold);
    cfg.max_playout_plays = cfg.playout_length(game.player(seat));
    let comparison = compare_plays(
        &cfg,
        choices.len(),
        game.search_seed(),
        |i, seed, config| priority_sample(game, choices[i].clone(), seed, config),
    );
    let (best, samples) = (comparison.best, comparison.samples);
    let outcome = if choices.len() == 1 || samples >= 2 {
        DecisionOutcome::Completed
    } else if samples == 0 {
        DecisionOutcome::NoTime
    } else {
        DecisionOutcome::TooSlow
    };
    let decision = comparison.decision(choices.len(), choices[best].is_none());
    if choices
        .first()
        .and_then(Option::as_ref)
        .is_some_and(|p| p.land_play().is_some())
    {
        game.note_search_stats(|s| s.note_land_decision(decision.decided_by_rollouts && best != 0));
    }
    game.record_rollouts(seat, outcome, start.elapsed(), decision, 0);
    choices.swap_remove(best)
}
