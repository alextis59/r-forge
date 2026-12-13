//! Cumulative upkeep adds an age counter on resolution, then offers the entire payment.
use super::{
    Game, ManaCost, Outcome, Seat, StackItem,
    counters::{Counters, Recipient},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cost {
    ManaAndLife { mana: ManaCost, life: u16 },
    MinusCounters(u16),
}

impl Cost {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let payment = text.split(':').next().unwrap();
        if let Some(amount) = payment
            .strip_prefix("AddCounter<")
            .and_then(|v| v.strip_suffix("/M1M1>"))
        {
            return Ok(Self::MinusCounters(
                amount.parse().map_err(|_| "invalid upkeep counter cost")?,
            ));
        }
        let (mana, life) = if let Some((mana, life)) = payment.split_once("PayLife<") {
            (
                mana.trim(),
                life.strip_suffix('>')
                    .ok_or("invalid cumulative life payment")?
                    .parse()
                    .map_err(|_| "invalid cumulative life amount")?,
            )
        } else {
            (payment, 0)
        };
        let mana: ManaCost = if mana.is_empty() {
            ManaCost::ZERO
        } else {
            mana.parse()?
        };
        if mana.x_symbols > 0 {
            return Err("unsupported cumulative X cost".into());
        }
        Ok(Self::ManaAndLife { mana, life })
    }
}

impl Game<'_> {
    /// Resolve the upkeep at the top of the stack and choose whether to pay.
    pub fn resolve_cumulative_upkeep(&mut self, pay: bool) -> Result<(), &'static str> {
        let Some(StackItem::CumulativeUpkeep(seat, id, cost)) = self.stack.last().cloned() else {
            return Err("expected cumulative upkeep");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        self.stack.pop();
        self.settle_cumulative_upkeep(seat, id, *cost, Some(pay));
        self.check_losses();
        Ok(())
    }

    pub(super) fn settle_cumulative_upkeep(
        &mut self,
        seat: Seat,
        visit: super::control::Visit,
        cost: Cost,
        choice: Option<bool>,
    ) {
        let Some(object) = visit.find(self) else {
            return;
        };
        let controller = object.controller;
        let id = object.id;
        let Some(i) = self
            .player(controller)
            .battlefield
            .iter()
            .position(|b| b.id == id)
        else {
            return;
        };
        let age = self
            .replace_counters(
                controller,
                Recipient::Card(&self.player(controller).battlefield[i].card, Some(id)),
                Counters {
                    age: 1,
                    ..Default::default()
                },
                true,
            )
            .age;
        let host = &mut self.player_mut(controller).battlefield[i];
        host.age_counters = host.age_counters.saturating_add(age);
        let ages = host.age_counters;
        let paid = choice != Some(false)
            && match cost {
                Cost::MinusCounters(n) => {
                    let delta = self
                        .replace_counters(
                            controller,
                            Recipient::Card(&self.player(controller).battlefield[i].card, Some(id)),
                            Counters {
                                minus: n.saturating_mul(ages),
                                ..Default::default()
                            },
                            true,
                        )
                        .minus;
                    if ages != 0 && n != 0 && delta == 0 {
                        false
                    } else {
                        let host = &mut self.player_mut(controller).battlefield[i];
                        host.minus_one_counters = host.minus_one_counters.saturating_add(delta);
                        true
                    }
                }
                Cost::ManaAndLife { mana, life } => {
                    let life = i32::from(life).saturating_mul(i32::from(ages));
                    if self.player(seat).can_pay_life(life)
                        && (choice.is_some() || life == 0 || self.player(seat).life > life)
                        && let Some(plan) = mana.multiplied(ages).and_then(|total| {
                            self.player(seat).pay_ability(total, 0, Default::default())
                        })
                    {
                        self.spend_mana_sources(seat, plan);
                        self.change_life(seat, -life);
                        true
                    } else {
                        false
                    }
                }
            };
        if !paid && controller == seat {
            self.sacrifice_permanent_id(seat, id);
        }
    }
}
