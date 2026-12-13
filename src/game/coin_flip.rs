//! Resolve coin flips separately from die rolls so each mechanic sees its own modifiers.
use super::{
    Game, GameEvent, Seat,
    phase_trigger::{Action, PlayerFilter, Rule},
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Face {
    Tails,
    #[default]
    Heads,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    Call,
    Keep { called: Option<Face> },
}

pub(super) type ChooseFace<'c> = dyn Fn(Seat, Choice) -> Face + 'c;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Count {
    Fixed(u16),
    UntilLoss,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan<'a> {
    pub(crate) count: Count,
    pub(crate) called: bool,
    pub(crate) positive: Arc<[Action<'a>]>,
    pub(crate) negative: Arc<[Action<'a>]>,
}

impl<'a> Plan<'a> {
    pub(crate) fn branches(&self) -> impl Iterator<Item = &[Action<'a>]> {
        [self.positive.as_ref(), self.negative.as_ref()].into_iter()
    }

    pub(super) fn token_effects(&self) -> impl Iterator<Item = super::TokenEffect<'a>> {
        let mut tokens = Vec::new();
        for branch in self.branches() {
            super::phase_trigger::collect_action_tokens(branch, &mut tokens);
        }
        tokens.into_iter()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Event {
    Result(Option<bool>),
    Batch,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Trigger<'a> {
    pub(crate) event: Event,
    pub(crate) rule: Rule<'a>,
}

impl Game<'_> {
    /// Call a coin and choose which result to keep if a replacement offers both faces.
    pub fn resolve_top_with_coin_choices(
        &mut self,
        choose: impl Fn(Seat, Choice) -> Face,
    ) -> Result<(), &'static str> {
        self.resolve_top_choices(super::ResolutionChoice::Coin(&choose), None)
    }

    pub(super) fn flip_coins(
        &mut self,
        flipper: Seat,
        plan: &Plan,
        choose: Option<&ChooseFace<'_>>,
    ) -> (bool, bool) {
        let doublers = self
            .player(flipper)
            .battlefield
            .iter()
            .filter(|body| {
                body.card.doubles_coin_flips
                    && !body.card.intrinsic_abilities_removed
                    && !body.card.face_down
            })
            .count();
        let candidates = 1u64
            .checked_shl(doublers.try_into().unwrap_or(u32::MAX))
            .unwrap_or(u64::MAX);
        let mut positive = false;
        let mut negative = false;
        let mut remaining = match plan.count {
            Count::Fixed(n) => Some(n),
            Count::UntilLoss => None,
        };
        while remaining != Some(0) {
            let called = plan
                .called
                .then(|| choose.map_or(Face::Heads, |choose| choose(flipper, Choice::Call)));
            let first = self.random_coin_face();
            // Once both faces are available, additional candidates cannot affect the choice.
            let offers_both = (1..candidates).any(|_| self.random_coin_face() != first);
            let face = if offers_both {
                choose.map_or_else(
                    || called.unwrap_or_else(|| self.random_coin_face()),
                    |choose| choose(flipper, Choice::Keep { called }),
                )
            } else {
                first
            };
            let won = face == called.unwrap_or_default();
            self.record_event(GameEvent::CoinFlipped {
                player: flipper,
                face,
                called,
            });
            if called.is_some() {
                self.queue_coin_triggers(flipper, Some(won));
            }
            positive |= won;
            negative |= !won;
            match &mut remaining {
                Some(n) => *n -= 1,
                None if !won => break,
                None => {}
            }
        }
        (positive, negative)
    }

    pub(super) fn queue_coin_triggers(&mut self, flipper: Seat, result: Option<bool>) {
        let modifiers = self.source_trigger_modifiers(&[]);
        for controller in self.turn_order() {
            let mut queue = Vec::new();
            for body in &self.player(controller).battlefield {
                if body.card.intrinsic_abilities_removed || body.card.face_down {
                    continue;
                }
                for trigger in &*body.card.coin_triggers {
                    let matches_result = match trigger.event {
                        Event::Batch => result.is_none(),
                        Event::Result(expected) => {
                            result.is_some_and(|won| expected.is_none_or(|value| value == won))
                        }
                    };
                    let matches_player = match trigger.rule.players {
                        PlayerFilter::Any => true,
                        PlayerFilter::Controller => flipper == controller,
                        PlayerFilter::Opponent => !self.allied(controller, flipper),
                    };
                    if matches_result
                        && matches_player
                        && let Some(item) = trigger.rule.trigger_for(controller, flipper, body)
                    {
                        queue.extend(std::iter::repeat_n(item, modifiers.count(controller, body)));
                    }
                }
            }
            self.pending_triggers[controller as usize].extend(queue);
        }
    }

    fn random_coin_face(&mut self) -> Face {
        if self.rng.below(2) == 0 {
            Face::Tails
        } else {
            Face::Heads
        }
    }
}
