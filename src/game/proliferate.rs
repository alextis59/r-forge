use super::counters::{Counters, Recipient};
use super::{Game, InPlay, Outcome, PaymentPlan, Restrictions, Seat, StackItem};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum CounterRecipient {
    Player(Seat),
    Permanent { controller: Seat, id: u64 },
}

impl InPlay<'_> {
    fn has_counter_of_sign(&self, negative: bool) -> bool {
        [
            ("P1P1", self.plus_one_counters, false),
            ("M1M1", self.minus_one_counters, true),
            ("CHARGE", self.charge_counters, false),
            ("DEPLETION", self.depletion_counters, false),
            ("MINING", self.mining_counters, false),
            ("STORAGE", self.storage_counters, false),
            ("WISH", self.wish_counters, false),
            ("LOYALTY", self.loyalty_counters, false),
            ("DEFENSE", self.defense_counters, false),
            ("ICE", self.ice_counters, false),
            ("AGE", self.age_counters, true),
            ("FADE", self.fade_counters, false),
            ("STUN", self.stun_counters, true),
            ("SHIELD", self.shield_counters, false),
            ("FINALITY", self.finality_counters, true),
            ("LORE", self.lore_counters, false),
            ("BURDEN", self.burden_counters, false),
            ("TIME", self.card.time_counters, false),
        ]
        .into_iter()
        .any(|(name, n, default_negative)| {
            n > 0
                && self
                    .card
                    .script
                    .lines()
                    .filter_map(|line| line.strip_prefix("SVar:AICounterOverride"))
                    .find_map(|line| {
                        line.split_once(':')
                            .filter(|(key, _)| *key == name)
                            .map(|(_, value)| value)
                    })
                    .map_or(default_negative, |category| category == "Negative")
                    == negative
        })
    }

    pub(super) fn has_counters(&self) -> bool {
        self.plus_one_counters != 0
            || self.minus_one_counters != 0
            || self.charge_counters != 0
            || self.depletion_counters != 0
            || self.mining_counters != 0
            || self.storage_counters != 0
            || self.wish_counters != 0
            || self.loyalty_counters != 0
            || self.defense_counters != 0
            || self.ice_counters != 0
            || self.age_counters != 0
            || self.fade_counters != 0
            || self.stun_counters != 0
            || self.shield_counters != 0
            || self.finality_counters != 0
            || self.lore_counters != 0
            || self.burden_counters != 0
            || self.card.time_counters != 0
    }
}

impl Game<'_> {
    fn can_receive_poison(&self, seat: Seat) -> bool {
        self.replace_counters(
            seat,
            Recipient::Player,
            Counters {
                poison: 1,
                ..Default::default()
            },
            true,
        )
        .poison
            > 0
    }

    fn proliferate_payment(
        &self,
        seat: Seat,
        source: u64,
    ) -> Result<(usize, PaymentPlan), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let (index, body) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing proliferate source")?;
        let cost = body
            .card
            .proliferate_cost
            .ok_or("missing proliferate ability")?;
        let taps = body.card.proliferate_taps;
        if taps && !body.can_pay_tap_cost() {
            return Err("cannot tap proliferate source");
        }
        let excluded = [index];
        let payment = p
            .pay_source_ability(
                source,
                cost,
                0,
                if taps {
                    Restrictions::exclude(&excluded)
                } else {
                    Restrictions::default()
                },
            )
            .ok_or("cannot pay proliferate cost")?;
        Ok((index, payment))
    }

    pub fn activate_proliferate(&mut self, seat: Seat, source: u64) -> Result<(), &'static str> {
        let (index, payment) = self.proliferate_payment(seat, source)?;
        let body = &mut self.players[seat as usize].battlefield[index];
        if body.card.proliferate_taps {
            body.set_tapped(true, &mut self.events);
        }
        self.spend_mana_sources(seat, payment);
        self.stack.activate(seat, StackItem::Proliferate(seat));
        self.stack_pending_triggers();
        Ok(())
    }

    pub fn wants_to_proliferate(&self, seat: Seat, source: u64) -> bool {
        let Ok((i, payment)) = self.proliferate_payment(seat, source) else {
            return false;
        };
        let p = self.player(seat);
        let q = self.player(seat.opponent());
        let card = &p.battlefield[i].card;
        if !self.approves_ability_payment(seat, card, &payment) {
            return false;
        }
        let can_poison = q.poison > 0 && self.can_receive_poison(seat.opponent());
        if can_poison && q.poison >= 9 && !self.loss_prevented(seat.opponent()) {
            return true;
        }
        let value = p
            .battlefield
            .iter()
            .filter(|b| b.has_counters())
            .map(|b| {
                if b.is_planeswalker() {
                    3
                } else {
                    usize::from(b.has_counter_of_sign(false))
                }
            })
            .sum::<usize>()
            + q.battlefield
                .iter()
                .filter(|b| !b.is_planeswalker() && b.has_counter_of_sign(true))
                .count()
            + usize::from(p.energy > 0 || p.experience > 0)
            + 2 * usize::from(can_poison);
        let mana = card.proliferate_cost.unwrap().remaining() as usize;
        if mana == 0 { value > 30 } else { value >= mana }
    }

    /// Proliferate is a choice of recipients at resolution. Every existing kind
    /// on each chosen recipient is increased in the same counter-placement event.
    pub fn resolve_proliferate_selection(
        &mut self,
        selected: &[CounterRecipient],
    ) -> Result<(), &'static str> {
        let Some(&StackItem::Proliferate(placer)) = self.stack.last() else {
            return Err("expected proliferate ability");
        };
        self.apply_proliferate(placer, selected)?;
        self.stack.pop();
        self.check_losses();
        Ok(())
    }

    fn apply_proliferate(
        &mut self,
        placer: Seat,
        selected: &[CounterRecipient],
    ) -> Result<(), &'static str> {
        let mut seen = HashSet::new();
        let mut changes = Vec::with_capacity(selected.len());
        for &target in selected {
            if !seen.insert(target) {
                return Err("duplicate proliferate recipient");
            }
            let counts = match target {
                CounterRecipient::Player(seat) => {
                    let p = self.player(seat);
                    if p.energy == 0 && p.experience == 0 && p.poison == 0 && p.tickets == 0 {
                        return Err("player has no counters");
                    }
                    self.replace_counters(
                        seat,
                        Recipient::Player,
                        Counters {
                            energy: u16::from(p.energy > 0),
                            experience: u16::from(p.experience > 0),
                            tickets: u16::from(p.tickets > 0),
                            poison: u16::from(p.poison > 0),
                            ..Default::default()
                        },
                        true,
                    )
                }
                CounterRecipient::Permanent { controller, id } => {
                    let b = self
                        .player(controller)
                        .battlefield
                        .iter()
                        .find(|b| b.id == id && b.has_counters())
                        .ok_or("missing permanent with counters")?;
                    self.replace_counters(
                        controller,
                        Recipient::Card(&b.card, Some(id)),
                        Counters {
                            plus: u16::from(b.plus_one_counters > 0),
                            minus: u16::from(b.minus_one_counters > 0),
                            charge: u16::from(b.charge_counters > 0),
                            depletion: u16::from(b.depletion_counters > 0),
                            mining: u16::from(b.mining_counters > 0),
                            storage: u16::from(b.storage_counters > 0),
                            wish: u16::from(b.wish_counters > 0),
                            ice: u16::from(b.ice_counters > 0),
                            loyalty: u16::from(b.loyalty_counters > 0),
                            defense: u16::from(b.defense_counters > 0),
                            age: u16::from(b.age_counters > 0),
                            fade: u16::from(b.fade_counters > 0),
                            stun: u16::from(b.stun_counters > 0),
                            shield: u16::from(b.shield_counters > 0),
                            finality: u16::from(b.finality_counters > 0),
                            lore: u16::from(b.lore_counters > 0),
                            burden: u16::from(b.burden_counters > 0),
                            time: u16::from(b.card.time_counters > 0),
                            ..Default::default()
                        },
                        true,
                    )
                }
            };
            changes.push((target, counts));
        }
        for &(target, delta) in &changes {
            match target {
                CounterRecipient::Player(seat) => {
                    let p = self.player_mut(seat);
                    p.energy = p.energy.saturating_add(delta.energy);
                    p.experience = p.experience.saturating_add(delta.experience);
                    p.tickets = p.tickets.saturating_add(delta.tickets);
                    self.add_poison(seat, delta.poison);
                }
                CounterRecipient::Permanent { controller, id } => {
                    let index = self
                        .player(controller)
                        .battlefield
                        .iter()
                        .position(|b| b.id == id)
                        .unwrap();
                    self.add_lore(controller, index, delta.lore);
                    let b = &mut self.player_mut(controller).battlefield[index];
                    b.plus_one_counters = b.plus_one_counters.saturating_add(delta.plus);
                    b.minus_one_counters = b.minus_one_counters.saturating_add(delta.minus);
                    b.charge_counters = b.charge_counters.saturating_add(delta.charge);
                    b.depletion_counters = b.depletion_counters.saturating_add(delta.depletion);
                    b.mining_counters = b.mining_counters.saturating_add(delta.mining);
                    b.storage_counters = b.storage_counters.saturating_add(delta.storage);
                    b.wish_counters = b.wish_counters.saturating_add(delta.wish);
                    b.ice_counters = b.ice_counters.saturating_add(delta.ice);
                    b.loyalty_counters = b.loyalty_counters.saturating_add(delta.loyalty);
                    b.defense_counters = b.defense_counters.saturating_add(delta.defense);
                    b.age_counters = b.age_counters.saturating_add(delta.age);
                    b.fade_counters = b.fade_counters.saturating_add(delta.fade);
                    b.stun_counters = b.stun_counters.saturating_add(delta.stun);
                    b.shield_counters = b.shield_counters.saturating_add(delta.shield);
                    b.finality_counters = b.finality_counters.saturating_add(delta.finality);
                    b.burden_counters = b.burden_counters.saturating_add(delta.burden);
                    b.card.time_counters = b.card.time_counters.saturating_add(delta.time);
                }
            }
        }
        for seat in self.turn_order() {
            self.observe_plus_counters(placer, seat, |_, b| {
                let target = CounterRecipient::Permanent {
                    controller: seat,
                    id: b.id,
                };
                changes
                    .iter()
                    .find(|(recipient, _)| *recipient == target)
                    .map_or(0, |(_, delta)| delta.plus)
            });
        }
        Ok(())
    }

    pub(super) fn proliferate_for_ai(&mut self, seat: Seat) -> Result<(), &'static str> {
        let mut selected = Vec::new();
        for controller in [seat, seat.opponent()] {
            let p = self.player(controller);
            let own = seat == controller;
            let has_player_counter =
                p.poison > 0 || p.energy > 0 || p.experience > 0 || p.tickets > 0;
            let select_player = has_player_counter
                && if own {
                    (p.poison == 0 || p.play_aggro && p.poison <= 5)
                        && (p.energy > 0 || p.experience > 0)
                        || !self.can_receive_poison(controller)
                } else {
                    p.poison > 0 && self.can_receive_poison(controller)
                };
            if select_player {
                selected.push(CounterRecipient::Player(controller));
            }
            for b in p.battlefield.iter().filter(|b| b.has_counters()) {
                let choose = if b.is_planeswalker() {
                    own
                } else if b.power_toughness().is_some() {
                    let mut copy = b.clone();
                    copy.plus_one_counters = copy
                        .plus_one_counters
                        .saturating_add(u16::from(copy.plus_one_counters > 0));
                    copy.minus_one_counters = copy
                        .minus_one_counters
                        .saturating_add(u16::from(copy.minus_one_counters > 0));
                    let improves_or_holds = crate::state_evaluator::creature(&copy)
                        >= crate::state_evaluator::creature(b);
                    own == improves_or_holds
                } else {
                    own && !b.has_counter_of_sign(true)
                };
                if choose {
                    selected.push(CounterRecipient::Permanent {
                        controller,
                        id: b.id,
                    });
                }
            }
        }
        self.apply_proliferate(seat, &selected)
    }
}
