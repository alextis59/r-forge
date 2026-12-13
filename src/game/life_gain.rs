//! Replacement effects for individual life-gain events.
use super::{Game, Seat, depths::PermanentRef};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Recipient {
    Any,
    Controller,
    Opponent,
    AbilityController,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Change {
    Prevent,
    LoseLife,
    Draw,
    Double,
    Add(u16),
}

pub(super) enum Result {
    Life(i64),
    Draw(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Replacement {
    pub(crate) recipient: Recipient,
    pub(crate) change: Change,
    pub(crate) life_at_most: Option<i32>,
    pub(crate) ai_priority: u8,
}

impl Replacement {
    fn applies(
        self,
        game: &Game,
        owner: Seat,
        affected: Seat,
        ability_controller: Option<Seat>,
    ) -> bool {
        self.life_at_most
            .is_none_or(|limit| game.player(owner).life <= limit)
            && match self.recipient {
                Recipient::Any => true,
                Recipient::Controller => affected == owner,
                Recipient::Opponent => !game.allied(owner, affected),
                Recipient::AbilityController => ability_controller == Some(affected),
            }
    }
}

impl Game<'_> {
    /// Choose the affected player's order when more than one replacement applies.
    /// Unlisted effects use the same priorities as Forge's AI.
    pub fn set_life_gain_replacement_order(&mut self, seat: Seat, order: Vec<PermanentRef>) {
        self.player_mut(seat).life_gain_replacement_order = order;
    }

    pub(super) fn replace_life_gain(
        &self,
        seat: Seat,
        mut amount: i64,
        ability_controller: Option<Seat>,
    ) -> Result {
        if self.players.iter().all(|p| !p.seen_life_gain_replacement) {
            return Result::Life(amount);
        }
        let mut applied = Vec::new();
        loop {
            let order = &self.player(seat).life_gain_replacement_order;
            let next = self
                .seats()
                .iter()
                .copied()
                .filter(|&owner| self.player(owner).seen_life_gain_replacement)
                .flat_map(|owner| {
                    self.player(owner)
                        .battlefield
                        .iter()
                        .filter_map(move |body| {
                            Some((
                                PermanentRef {
                                    controller: owner,
                                    id: body.id,
                                },
                                body.card.life_gain_replacement?,
                            ))
                        })
                })
                .filter(|(source, rule)| {
                    !applied.contains(source)
                        && rule.applies(self, source.controller, seat, ability_controller)
                })
                .min_by_key(|(source, rule)| {
                    (
                        order.iter().position(|v| v == source).unwrap_or(usize::MAX),
                        rule.ai_priority,
                    )
                });
            let Some((source, rule)) = next else {
                return Result::Life(amount);
            };
            match rule.change {
                Change::Prevent => return Result::Life(0),
                Change::LoseLife => return Result::Life(-amount),
                Change::Draw => return Result::Draw(usize::try_from(amount).unwrap_or(usize::MAX)),
                Change::Double => amount = amount.saturating_mul(2),
                Change::Add(extra) => amount = amount.saturating_add(i64::from(extra)),
            }
            applied.push(source);
        }
    }
}
