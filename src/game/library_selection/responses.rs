//! Priority windows for instant-speed card draws and library selection.
use crate::game::{
    Card, CastFrom, Effect, Game, LibrarySelection, Outcome, Phase, Seat, StackItem, Target,
};
impl Game<'_> {
    pub(crate) fn selection_in_main(&self, card: &Card, discovery: bool, slot: usize) -> bool {
        let Some(Effect::SelectLibrary(rule)) = card.spell.first() else {
            return true;
        };
        let p = self.player(self.active);
        if p.library.is_empty()
            || matches!(rule, LibrarySelection::Dig{look,graveyard:true,..} if p.library.len()<=look.saturating_add(2))
        {
            return false;
        }
        if discovery {
            return true;
        }
        match rule {
            LibrarySelection::Scry(_) | LibrarySelection::Surveil(_) => {
                if card.has_type("Instant") || self.phase != Phase::Main1 {
                    return false;
                }
                let mut rng = crate::duel::Rng::new(self.search_seed().wrapping_add(slot as u64));
                rng.next() % 1000 < 667
            }
            LibrarySelection::Dig { .. } | LibrarySelection::DigByGraveyardTypes { .. } => {
                self.phase == Phase::Main2
                    || card.script.lines().any(|l| {
                        l.starts_with("SVar:PlayMain1:")
                            || l.starts_with("A:")
                                && crate::ability::field(&l[2..], "DestinationZone").is_some()
                    })
            }
        }
    }

    pub(crate) fn play_upkeep_scry(&mut self) -> Result<(), &'static str> {
        while self.outcome == Outcome::InProgress {
            let seat = self.active;
            let p = self.player(seat);
            let options: Vec<_> = p
                .hand
                .iter()
                .enumerate()
                .filter(|(i, c)| {
                    matches!(
                        c.spell.first(),
                        Some(Effect::SelectLibrary(LibrarySelection::Scry(_)))
                    ) && self.can_draw_or_select(seat, c)
                        && self
                            .payment_from_x(
                                seat,
                                CastFrom::Hand(*i),
                                self.hand_selection_target(seat, *i),
                                0,
                                true,
                            )
                            .is_ok()
                })
                .map(|(i, _)| i)
                .collect();
            let Some(i) = options.into_iter().find(|_| self.rng.next() % 1000 < 400) else {
                break;
            };
            self.cast_with_priority(
                seat,
                CastFrom::Hand(i),
                self.hand_selection_target(seat, i),
                0,
            )?;
            self.resolve_with_responses()?;
        }
        Ok(())
    }

    pub fn accepts_end_step_selection(&self, seat: Seat, card: &Card) -> bool {
        self.end_step_before_untap(seat) && self.can_draw_or_select(seat, card)
    }
    pub(crate) fn end_step_before_untap(&self, seat: Seat) -> bool {
        self.phase == Phase::End
            && self.active != seat
            && self
                .pending_extra
                .last()
                .map_or(self.normal_next, |(seat, _)| *seat)
                == seat
            && self.stack.is_empty()
    }
    pub(in crate::game) fn hand_selection_target(&self, seat: Seat, index: usize) -> Target {
        if self.player(seat).hand[index]
            .spell
            .contains(&Effect::LibraryTutor(super::super::LibraryTutor::Intuition))
        {
            Target::Player(seat.opponent())
        } else {
            Target::None
        }
    }
    fn can_draw_or_select(&self, seat: Seat, card: &Card) -> bool {
        let p = self.player(seat);
        if let Some(tutor) = crate::game::hand_search::TutorAbility::spell(card) {
            return card.has_type("Instant") && tutor.pool(card, &p.library).any(|c| !c.is_land());
        }
        let enough = card
            .spell
            .iter()
            .map(|e| match e {
                Effect::Draw(n) => usize::from(*n),
                _ => 0,
            })
            .sum::<usize>()
            <= p.library.len()
            || self.loss_prevented(seat);
        !p.library.is_empty()
            && enough
            && card.has_type("Instant")
            && matches!(
                card.spell.first(),
                Some(Effect::SelectLibrary(_) | Effect::Draw(_) | Effect::Seek(_, None))
            )
            && card.spell.iter().all(|e| {
                matches!(
                    e,
                    Effect::SelectLibrary(_)
                        | Effect::Draw(_)
                        | Effect::Seek(_, None)
                        | Effect::PutHandOnTop(_)
                        | Effect::PutHandOnBottom(_)
                )
            })
    }

    /// The normal opponent-end-step decision, including rollouts when enabled for this player.
    pub fn choose_end_step_selection(&mut self, seat: Seat) -> Option<usize> {
        if !self.end_step_before_untap(seat) {
            return None;
        }
        self.choose_draw_response(seat, false)
    }
    /// Try a draw spell above an opposing spell, allowing a newly drawn counter to be played.
    pub fn choose_stack_draw(&mut self) -> Option<(Seat, usize)> {
        if self.is_search_simulation() {
            return None;
        }
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return None;
        };
        let seat = spell.caster.opponent();
        let p = self.player(seat);
        if !p.monte_carlo.enabled(p.response_search.0.is_some())
            || p.monte_carlo.is_tripped(self.turn)
        {
            return None;
        }
        self.choose_draw_response(seat, true).map(|i| (seat, i))
    }
    fn choose_draw_response(&mut self, seat: Seat, under_pressure: bool) -> Option<usize> {
        use crate::monte_carlo::{
            ControlFactor, DecisionOutcome, compare_plays, hold_up_bonus, selection_bonus,
        };
        let p = self.player(seat);
        let mut choices: Vec<_> = p
            .hand
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                self.can_draw_or_select(seat, c)
                    && self
                        .payment_from_x(
                            seat,
                            CastFrom::Hand(*i),
                            self.hand_selection_target(seat, *i),
                            0,
                            true,
                        )
                        .is_ok()
            })
            .map(|(i, _)| i)
            .collect();
        choices.sort_by_key(|&i| std::cmp::Reverse(p.hand[i].printed_mana_value()));
        let fallback = choices.first().copied().filter(|_| !under_pressure);
        let (base, strength) = p.response_search;
        if self.is_search_simulation()
            || !p.monte_carlo.enabled(base.is_some())
            || p.monte_carlo.is_tripped(self.turn)
        {
            return fallback;
        }
        let Some(mut cfg) = p
            .monte_carlo
            .config(self.turn, base.unwrap_or_default(), strength)
        else {
            return fallback;
        };
        let mode = if under_pressure {
            "RESPOND"
        } else {
            "END_STEP"
        };
        self.note_search_stats(|s| s.note_reactive_point(mode, !choices.is_empty()));
        if choices.is_empty() {
            return None;
        }
        let start = std::time::Instant::now();
        cfg.control_factor = ControlFactor::for_player(p, cfg.category_hold);
        let mut options: Vec<_> = choices.into_iter().map(Some).collect();
        if under_pressure {
            options.insert(0, None);
        } else if cfg.consider_holding {
            options.insert(1, None);
        }
        if options.len() == 1 {
            return fallback;
        }
        let comparison = compare_plays(&cfg, options.len(), self.search_seed(), |i, seed, cfg| {
            let mut copy = self.sample_hidden_for(seat, seed);
            let mut bonus = 0;
            if let Some(index) = options[i] {
                let card = &copy.player(seat).hand[index];
                bonus = selection_bonus(card, cfg.strategic_weight_percent)
                    + crate::game::hand_search::TutorAbility::spell(card).map_or(0, |t| {
                        copy.tutor_bonus(seat, card, t, cfg.strategic_weight_percent)
                    });
                copy.cast_with_priority(
                    seat,
                    CastFrom::Hand(index),
                    copy.hand_selection_target(seat, index),
                    0,
                )
                .ok()?;
            }
            copy.resolve_with_responses().ok()?;
            let score =
                crate::duel::position_with_weight(&copy, seat, cfg.strategic_weight_percent);
            let score = if copy.outcome == Outcome::InProgress {
                score + bonus + hold_up_bonus(&copy, seat, cfg) / 2
            } else {
                score
            };
            Some((
                score,
                copy.outcome == Outcome::Win(seat) && options[i].is_some(),
            ))
        });
        let (best, samples) = (comparison.best, comparison.samples);
        let outcome = match samples {
            0 => DecisionOutcome::NoTime,
            1 => DecisionOutcome::TooSlow,
            _ => DecisionOutcome::Completed,
        };
        let choice = options[best];
        let elapsed = start.elapsed();
        let decision = comparison.decision(options.len(), choice.is_none());
        self.note_search_stats(|s| {
            s.note_reactive_result(
                mode,
                decision,
                choice != fallback,
                choice.is_none(),
                elapsed,
            );
        });
        self.record_rollouts(seat, outcome, elapsed, decision, 0);
        choice
    }
}
