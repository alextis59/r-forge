//! Evaluate a proposed action and its immediate consequences on a private copy.
use super::{Game, Outcome, Seat, card_identity::CardId};
use crate::{duel::PositionScore, state_evaluator::game_position};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FreeCastDecision {
    WillPlay,
    RejectedBySimulation,
}

impl<'a> Game<'a> {
    /// Resolve a candidate and its triggered actions on a private simulation.
    pub fn after_one_play(
        &self,
        play: impl FnOnce(&mut Game<'a>) -> Result<(), &'static str>,
    ) -> Result<Game<'a>, &'static str> {
        self.simulate_play(false, play)
    }
    /// Apply an announced action to a private game and resolve its spells and triggers.
    pub fn simulate_play(
        &self,
        copy_stack: bool,
        play: impl FnOnce(&mut Game<'a>) -> Result<(), &'static str>,
    ) -> Result<Game<'a>, &'static str> {
        let mut copy = self.simulation_copy(super::SimulationKind::Standard, copy_stack);
        copy.checking_one_play = true;
        play(&mut copy)?;
        copy.resolve_simulation_stack()?;
        Ok(copy)
    }
    pub fn resolve_simulation_stack(&mut self) -> Result<(), &'static str> {
        loop {
            crate::ai_timeout::check().map_err(|_| "AI deadline expired")?;
            if self.stack_size() == 0 || self.outcome != Outcome::InProgress {
                return Ok(());
            }
            self.resolve_top_with_ai_targets()?;
        }
    }

    pub fn score_one_play(
        &self,
        seat: Seat,
        play: impl FnOnce(&mut Game<'a>) -> Result<(), &'static str>,
    ) -> Result<PositionScore, &'static str> {
        Ok(game_position(&self.after_one_play(play)?, seat))
    }

    pub(crate) fn ai_land_acceptable(
        &self,
        seat: Seat,
        index: Option<usize>,
        play: impl FnOnce(&mut Game<'a>) -> Result<(), &'static str>,
    ) -> bool {
        let player = self.player(seat);
        let damage_on_play = player.seen_land_play_trigger
            && player.battlefield.iter().any(|b| {
                b.card.land_play_triggers.iter().any(|trigger| {
                    matches!(
                        trigger.effect,
                        super::land_play::Effect::DamageController(1..)
                    ) && trigger.player != super::land_play::PlayerMatch::Opponent
                        && (!trigger.after_first || player.lands_played_this_turn > 0)
                })
            });
        let damage_on_entry = self.players.iter().flat_map(|p| &p.battlefield).any(|b| {
            b.card.entry_triggers().any(|t| {
                t.subject == super::EntrySubject::Land
                    && matches!(t.action, super::EntryAction::DamageEnteringController(_))
            })
        });
        if !damage_on_play && !damage_on_entry {
            return true;
        }
        let source = index.and_then(|i| player.hand.get(i)?.game_id);
        self.one_play_acceptable(seat, source, false, play)
    }

    pub fn free_cast_decision(
        &self,
        seat: Seat,
        source: super::CastFrom,
        target: super::Target,
        mandatory: bool,
        during_resolution: bool,
    ) -> FreeCastDecision {
        if mandatory {
            return FreeCastDecision::WillPlay;
        }
        let card_id = source.card_in(self, seat).and_then(|c| c.game_id);
        let safe =
            self.one_play_acceptable(seat, card_id, during_resolution, |copy| match source {
                super::CastFrom::Hand(i) => copy.cast_without_paying(seat, i, target),
                super::CastFrom::EffectExile(_) => copy.cast_with_priority(seat, source, target, 0),
                super::CastFrom::EffectLibrary(_) | super::CastFrom::EffectSideboard(_) => {
                    copy.commit_cast(seat, source, target, super::CastCosts::default(), |_, _| {})
                }
                _ => Err("expected a hand or exiled card offered for free"),
            });
        if safe {
            FreeCastDecision::WillPlay
        } else {
            FreeCastDecision::RejectedBySimulation
        }
    }

    pub fn one_play_acceptable(
        &self,
        seat: Seat,
        source: Option<CardId>,
        during_resolution: bool,
        play: impl FnOnce(&mut Game<'a>) -> Result<(), &'static str>,
    ) -> bool {
        if self.checking_one_play || (self.stack_size() != 0 && !during_resolution) {
            return true;
        }
        let Ok(after) = self.after_one_play(play) else {
            // Forge's simulator reports its minimum-score sentinel for a play it cannot perform.
            return true;
        };
        let held =
            |g: &Game| source.is_some() && g.player(seat).hand.iter().any(|c| c.game_id == source);
        let allowance = if held(self) && !held(&after) {
            if self.player(seat).hand.len() > 7 {
                1
            } else {
                5
            }
        } else {
            0
        };
        game_position(&after, seat).strategic >= game_position(self, seat).strategic - allowance
    }
}
