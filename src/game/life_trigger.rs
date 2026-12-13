//! Battlefield triggers that use the amount of an individual life change.
use super::{Game, Seat, StackItem, StatCounter, Target, card_identity::CardId, control::Visit};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Event {
    Gain,
    Loss,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Player {
    Controller,
    Opponent,
    Any,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Amount {
    Fixed(u16),
    Changed(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Effect<'a> {
    Gain,
    TargetLoses,
    OpponentsLose,
    Draw,
    Mill,
    CounterSource,
    CounterGroup(&'a str),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub(crate) event: Event,
    pub(crate) player: Player,
    pub(crate) own_turn: bool,
    pub(crate) first_only: bool,
    pub(crate) amount: Amount,
    pub(crate) effect: Effect<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Pending<'a> {
    controller: Seat,
    source: Visit,
    changed_player: Seat,
    effect: Effect<'a>,
    amount: i64,
    target: Option<Seat>,
}

impl<'a> Pending<'a> {
    pub(super) fn source_card(self) -> CardId {
        self.source.card_id()
    }

    fn legal(self, game: &Game, target: Seat) -> bool {
        game.opponents(self.controller).any(|p| p == target)
            && game.damage_target_legal(self.controller, Target::Player(target), 0)
    }

    pub(super) fn announce(mut self, game: &Game) -> Option<StackItem<'a>> {
        if self.effect == Effect::TargetLoses {
            self.target = Some(
                game.opponents(self.controller)
                    .filter(|&p| self.legal(game, p))
                    .min_by_key(|&p| {
                        (
                            game.player(p).life_total_frozen(),
                            game.loss_prevented(p),
                            game.player(p).life,
                        )
                    })?,
            );
        }
        Some(StackItem::LifeChange(self))
    }

    pub(super) fn resolve(self, game: &mut Game) {
        let controller = self.controller;
        let change = |game: &mut Game, seat, delta: i64| {
            let total = i64::from(game.player(seat).life) + delta;
            game.set_life_from(
                seat,
                total.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                Some(controller),
            );
        };
        match self.effect {
            Effect::Gain => change(game, controller, self.amount),
            Effect::TargetLoses => {
                if let Some(target) = self.target.filter(|&p| self.legal(game, p)) {
                    change(game, target, -self.amount);
                }
            }
            Effect::OpponentsLose => {
                for target in game.seat_order_from(controller).skip(1) {
                    if game.opponents(controller).any(|p| p == target) {
                        change(game, target, -self.amount);
                    }
                }
            }
            Effect::Draw => game.draw_many(controller, self.amount as usize),
            Effect::Mill => game.mill(self.changed_player, self.amount as usize),
            Effect::CounterSource => {
                if let Some(source) = self.source.find(game) {
                    game.put_plus_counters(
                        controller,
                        source.controller,
                        source.id,
                        self.amount.min(i64::from(u16::MAX)) as u16,
                    );
                }
            }
            Effect::CounterGroup(selectors) => {
                let recipients = game
                    .player(controller)
                    .battlefield
                    .iter()
                    .filter(|body| {
                        selectors.split(',').any(|selector| {
                            selector.strip_suffix(".YouCtrl").is_some_and(|kind| {
                                matches!(kind, "Card" | "Permanent") || body.card.has_type(kind)
                            })
                        })
                    })
                    .map(|body| body.id)
                    .collect::<Vec<_>>();
                let count = self.amount.min(i64::from(u16::MAX)) as u16;
                let placed: Vec<_> = recipients
                    .into_iter()
                    .map(|id| {
                        (
                            id,
                            game.apply_stat_counters(controller, id, StatCounter::Plus, count),
                        )
                    })
                    .collect();
                game.observe_placed_plus_counters(controller, controller, &placed);
            }
        }
    }
}

impl Game<'_> {
    pub(super) fn queue_life_change_triggers(
        &mut self,
        changed_player: Seat,
        delta: i64,
        first: bool,
    ) {
        if delta == 0 || !self.players.iter().any(|p| p.seen_life_change_trigger) {
            return;
        }
        let event = if delta > 0 { Event::Gain } else { Event::Loss };
        let modifiers = self.source_trigger_modifiers(&[]);
        for controller in self.turn_order() {
            if !self.player(controller).seen_life_change_trigger {
                continue;
            }
            let allied = self.allied(controller, changed_player);
            let own_turn = self.is_player_turn(controller);
            let player = self.player_mut(controller);
            for body in &player.battlefield {
                if body.card.life_change_triggers.is_empty()
                    || body.card.intrinsic_abilities_removed
                    || body.card.face_down
                {
                    continue;
                }
                let Some(source) = Visit::of(body) else {
                    continue;
                };
                for rule in body.card.life_change_triggers.iter() {
                    let matching_player = match rule.player {
                        Player::Controller => changed_player == controller,
                        Player::Opponent => !allied,
                        Player::Any => true,
                    };
                    if rule.event != event
                        || !matching_player
                        || rule.own_turn && !own_turn
                        || rule.first_only && !first
                    {
                        continue;
                    }
                    let amount = match rule.amount {
                        Amount::Fixed(n) => i64::from(n),
                        Amount::Changed(multiplier) => delta.abs() * i64::from(multiplier),
                    };
                    player.pending_life_triggers.extend(std::iter::repeat_n(
                        super::counters::PendingLifeTrigger::Changed(Pending {
                            controller,
                            source,
                            changed_player,
                            effect: rule.effect,
                            amount,
                            target: None,
                        }),
                        modifiers.count(controller, body),
                    ));
                }
            }
        }
    }

    /// Set the target of an announced life-loss trigger before any response.
    pub fn choose_life_loss_trigger_target(&mut self, target: Seat) -> Result<(), &'static str> {
        let Some(&StackItem::LifeChange(pending)) = self.stack.announced() else {
            return Err("expected a targeted life-loss trigger");
        };
        if pending.effect != Effect::TargetLoses || !pending.legal(self, target) {
            return Err("invalid life-loss trigger target");
        }
        self.stack.revise_targets(|item| {
            let StackItem::LifeChange(pending) = item else {
                unreachable!()
            };
            pending.target = Some(target);
        });
        Ok(())
    }
}
