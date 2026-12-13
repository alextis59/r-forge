//! Counter placement events and the attack triggers produced by training.
use super::counters::{Counters, Recipient};
use super::{Game, InPlay, Seat, StackItem};
use super::{board_ability::Filter, control::Visit, depths::PermanentRef};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlusCounterTrigger<'a> {
    pub(crate) recipient: Filter<'a>,
    pub(crate) effect: PlusCounterEffect,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PlusCounterEffect {
    AddToSource { amount: u16, optional: bool },
    DamageOpponent,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum StatCounter {
    Plus,
    Minus,
    Charge,
    Depletion,
    Mining,
    Storage,
    Wish,
    Stun,
    Time,
}

impl StatCounter {
    pub(crate) fn mana_counter(name: &str) -> Option<Self> {
        match name {
            "CHARGE" => Some(Self::Charge),
            "DEPLETION" => Some(Self::Depletion),
            "MINING" => Some(Self::Mining),
            "STORAGE" => Some(Self::Storage),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Plus => "P1P1",
            Self::Minus => "M1M1",
            Self::Charge => "CHARGE",
            Self::Depletion => "DEPLETION",
            Self::Mining => "MINING",
            Self::Storage => "STORAGE",
            Self::Wish => "WISH",
            Self::Stun => "STUN",
            Self::Time => "TIME",
        }
    }
}

impl InPlay<'_> {
    pub(super) fn total_counter_count(&self) -> i32 {
        [
            self.plus_one_counters,
            self.minus_one_counters,
            self.charge_counters,
            self.depletion_counters,
            self.mining_counters,
            self.storage_counters,
            self.wish_counters,
            self.ice_counters,
            self.loyalty_counters,
            self.defense_counters,
            self.age_counters,
            self.fade_counters,
            self.stun_counters,
            self.shield_counters,
            self.finality_counters,
            self.lore_counters,
            self.burden_counters,
            self.card.time_counters,
            self.card.silver_counters,
        ]
        .into_iter()
        .map(i32::from)
        .sum()
    }

    pub fn counter_count(&self, kind: StatCounter) -> u16 {
        match kind {
            StatCounter::Plus => self.plus_one_counters,
            StatCounter::Minus => self.minus_one_counters,
            StatCounter::Charge => self.charge_counters,
            StatCounter::Depletion => self.depletion_counters,
            StatCounter::Mining => self.mining_counters,
            StatCounter::Storage => self.storage_counters,
            StatCounter::Wish => self.wish_counters,
            StatCounter::Stun => self.stun_counters,
            StatCounter::Time => self.card.time_counters,
        }
    }

    pub(super) fn counter_mut(&mut self, kind: StatCounter) -> &mut u16 {
        match kind {
            StatCounter::Plus => &mut self.plus_one_counters,
            StatCounter::Minus => &mut self.minus_one_counters,
            StatCounter::Charge => &mut self.charge_counters,
            StatCounter::Depletion => &mut self.depletion_counters,
            StatCounter::Mining => &mut self.mining_counters,
            StatCounter::Storage => &mut self.storage_counters,
            StatCounter::Wish => &mut self.wish_counters,
            StatCounter::Stun => &mut self.stun_counters,
            StatCounter::Time => &mut self.card.time_counters,
        }
    }
}

impl Game<'_> {
    /// The batch has already passed through replacement effects. Check the recipients
    /// together, before state-based actions can remove a counter or a permanent.
    pub(super) fn observe_plus_counters(
        &mut self,
        placer: Seat,
        seat: Seat,
        received: impl Fn(usize, &InPlay) -> u16,
    ) {
        let p = self.player(seat);
        if !p.seen_counter_draw && !p.seen_plus_counter_trigger {
            return;
        }
        let turn = self.turn;
        let mut sources = Vec::new();
        let mut counters = Vec::new();
        let modifiers = p
            .seen_plus_counter_trigger
            .then(|| self.source_trigger_modifiers(&[]));
        for (index, host) in p.battlefield.iter().enumerate() {
            if let Some(kind) = host.card.counter_draw_type
                && host.last_counter_draw != Some(turn)
                && p.battlefield
                    .iter()
                    .enumerate()
                    .any(|(i, b)| b.card.has_type(kind) && received(i, b) > 0)
            {
                sources.push(index);
            }
            if let Some(rule) = host.card.plus_counter_trigger
                && let Some(source) = Visit::of(host)
            {
                let host_ref = PermanentRef {
                    controller: seat,
                    id: host.id,
                };
                for (index, body) in p.battlefield.iter().enumerate() {
                    let placed = received(index, body);
                    if placed == 0
                        || !rule
                            .recipient
                            .matches(body, seat, seat, Some(host_ref), turn)
                    {
                        continue;
                    }
                    let trigger = match rule.effect {
                        PlusCounterEffect::AddToSource { amount, optional } => {
                            StackItem::PutStatCounters {
                                controller: seat,
                                source,
                                counter: StatCounter::Plus,
                                count: amount,
                                optional,
                            }
                        }
                        PlusCounterEffect::DamageOpponent if seat == placer => {
                            StackItem::EntryDamage(super::entry_damage::Pending::new(
                                seat,
                                host,
                                super::entry_damage::Targets::OPPONENT,
                                super::entry_damage::Amount::Fixed(placed),
                            ))
                        }
                        PlusCounterEffect::DamageOpponent => continue,
                    };
                    let copies = modifiers.as_ref().map_or(1, |m| m.count(seat, host));
                    counters.extend(std::iter::repeat_n(trigger, copies));
                }
            }
        }
        for index in sources {
            self.players[seat as usize].battlefield[index].last_counter_draw = Some(turn);
            self.pending_triggers[seat as usize].push(StackItem::Draw(seat, 1));
        }
        self.pending_triggers[seat as usize].extend(counters);
    }

    pub(super) fn observe_placed_plus_counters(
        &mut self,
        placer: Seat,
        seat: Seat,
        placed: &[(u64, u16)],
    ) {
        if !placed.is_empty() {
            self.observe_plus_counters(placer, seat, |_, body| {
                placed
                    .iter()
                    .find(|(id, _)| *id == body.id)
                    .map_or(0, |(_, amount)| *amount)
            });
        }
    }

    pub(super) fn take_optional_counter(&self, source: PermanentRef) -> bool {
        let Some(body) = self.permanent_by_ref(source) else {
            return false;
        };
        let Some(rule) = body.card.plus_counter_trigger else {
            return true;
        };
        let Some((power, _)) = body.power_toughness() else {
            return true;
        };
        let controller = source.controller;
        let desired_power = self
            .opponents(controller)
            .map(|opponent| {
                let player = self.player(opponent);
                player
                    .battlefield
                    .iter()
                    .filter_map(InPlay::power_toughness)
                    .fold(player.life.max(1), |total, (_, toughness)| {
                        total.saturating_add(i32::from(toughness))
                    })
            })
            .max()
            .unwrap_or(1);
        if i32::from(power) < desired_power {
            return true;
        }
        // Devote a finite number of automatic iterations to a reciprocal counter loop.
        !self.player(controller).battlefield.iter().any(|other| {
            let other_ref = PermanentRef {
                controller,
                id: other.id,
            };
            other.card.plus_counter_trigger.is_some_and(|return_rule| {
                matches!(return_rule.effect, PlusCounterEffect::AddToSource { .. })
                    && rule.recipient.matches(
                        other,
                        controller,
                        controller,
                        Some(source),
                        self.turn,
                    )
                    && return_rule.recipient.matches(
                        body,
                        controller,
                        controller,
                        Some(other_ref),
                        self.turn,
                    )
            })
        })
    }

    pub(super) fn apply_stat_counters(
        &mut self,
        seat: Seat,
        id: u64,
        kind: StatCounter,
        n: u16,
    ) -> u16 {
        self.apply_stat_counters_from(seat, id, kind, n, true)
    }

    fn apply_stat_counters_from(
        &mut self,
        seat: Seat,
        id: u64,
        kind: StatCounter,
        n: u16,
        by_effect: bool,
    ) -> u16 {
        let p = self.player(seat);
        let Some(i) = p.battlefield.iter().position(|b| b.id == id) else {
            return 0;
        };
        let delta = self.stat_counter_delta(seat, &p.battlefield[i], kind, n, by_effect);
        let body = &mut self.player_mut(seat).battlefield[i];
        let counter = body.counter_mut(kind);
        let previous = *counter;
        *counter = counter.saturating_add(delta);
        *counter - previous
    }

    pub(super) fn stat_counter_delta(
        &self,
        seat: Seat,
        body: &InPlay,
        kind: StatCounter,
        n: u16,
        by_effect: bool,
    ) -> u16 {
        let mut amounts = Counters::default();
        *amounts.stat_mut(kind) = n;
        self.replace_counters(
            seat,
            Recipient::Card(&body.card, Some(body.id)),
            amounts,
            by_effect,
        )
        .stat(kind)
    }

    pub(super) fn blightable_creature(&self, seat: Seat, id: u64) -> Option<usize> {
        let p = self.player(seat);
        let index = p
            .battlefield
            .iter()
            .position(|b| b.id == id && b.power_toughness().is_some())?;
        self.can_place_counter_cost(seat, &p.battlefield[index], StatCounter::Minus)
            .then_some(index)
    }

    pub(super) fn can_place_counter_cost(
        &self,
        seat: Seat,
        body: &InPlay,
        kind: StatCounter,
    ) -> bool {
        let recipient = Recipient::Card(&body.card, Some(body.id));
        !(kind == StatCounter::Minus
            && body.card.has_type("Creature")
            && self
                .player(seat)
                .battlefield
                .iter()
                .any(|b| b.card.damage_rules.no_minus)
            || self
                .players
                .iter()
                .flat_map(|p| &p.battlefield)
                .any(|b| recipient.prohibited_by(&b.card)))
    }

    pub(super) fn place_counter_cost(
        &mut self,
        seat: Seat,
        id: u64,
        kind: StatCounter,
        count: u16,
    ) {
        let placed = self.apply_stat_counters_from(seat, id, kind, count, false);
        if placed > 0 && kind == StatCounter::Plus {
            self.observe_plus_counters(seat, seat, |_, b| if b.id == id { placed } else { 0 });
        }
    }
    pub(super) fn place_blight_cost(&mut self, seat: Seat, id: u64, count: u16) {
        self.place_counter_cost(seat, id, StatCounter::Minus, count);
    }

    /// Pay the optional blight cost with a creature of the caster's choice.
    pub fn cast_blighting(
        &mut self,
        seat: Seat,
        source: super::CastFrom,
        target: super::Target,
        creature: u64,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            target,
            super::CastCosts {
                blight: Some(creature),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub(super) fn preferred_blight_cost(
        &self,
        seat: Seat,
        source: super::CastFrom,
        target: super::Target,
    ) -> Option<u64> {
        source.card_in(self, seat)?.optional_blight?;
        self.player(seat)
            .battlefield
            .iter()
            .filter(|b| self.blightable_creature(seat, b.id).is_some())
            .filter(|b| {
                self.payment_for_cast(
                    seat,
                    source,
                    target,
                    super::CastCosts {
                        ai: true,
                        blight: Some(b.id),
                        ..Default::default()
                    },
                )
                .is_ok()
            })
            .min_by_key(|b| crate::state_evaluator::sacrifice_value(b))
            .map(|b| b.id)
    }

    pub(super) fn place_stat_counters(
        &mut self,
        placer: Seat,
        seat: Seat,
        id: u64,
        kind: StatCounter,
        n: u16,
    ) {
        let placed = self.apply_stat_counters(seat, id, kind, n);
        if placed > 0 && kind == StatCounter::Plus {
            self.observe_plus_counters(placer, seat, |_, b| if b.id == id { placed } else { 0 });
        }
    }

    /// Training checks power as the attack is declared, even if the stronger
    /// creature leaves or changes power before the trigger resolves.
    pub(crate) fn training_attackers(&self, seat: Seat, attackers: &[usize]) -> Vec<(u64, u16)> {
        let p = self.player(seat);
        if !p.seen_training || attackers.len() < 2 {
            return Vec::new();
        }
        let creatures = attackers.iter().filter_map(|&i| p.battlefield.get(i));
        let strongest = creatures
            .clone()
            .filter_map(|b| b.power_toughness().map(|(power, _)| power))
            .max();
        creatures
            .filter(|b| {
                b.card.keywords.training != 0
                    && b.power_toughness()
                        .is_some_and(|(power, _)| Some(power) < strongest)
            })
            .map(|b| (b.id, b.card.keywords.training))
            .collect()
    }
}
