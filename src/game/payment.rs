//! Plan mana activations without changing the board. Resolve each activation in full, so every
//! unspent unit retains its chosen color and snow origin until the phase ends.
use super::{
    Card, Color, Controller, Game, ManaCost, ManaSource, Outcome, Payment, PermanentMana, Player,
    SacrificeCost, Seat, StatCounter,
};
use crate::mana::{
    AbilityManaSource, CounterCost, MANA_GRANTS, ManaEffect, ManaGrant, ManaLifeCondition,
    ManaLifeRecipient, PoolMana, RestrictedMana, SpentMana, TREASURE_ORIGIN,
};
use std::collections::HashSet;

pub(super) fn treasure_origin(source: &Card) -> PoolMana {
    if source.has_type("Treasure") {
        TREASURE_ORIGIN
    } else {
        0
    }
}

#[derive(Debug, Default)]
pub(crate) struct PaymentPlan {
    pub(super) tendered: usize,
    pub(super) additional_choice: Option<usize>,
    pub actions: Vec<Payment>,
    pub(super) spent_mana: SpentMana,
    pub(super) phyrexian_life_paid: u32,
    channel_life: i32,
    source_life: i32,
    source_counters: Vec<(usize, StatCounter, u16)>,
    mana_effects: Vec<(usize, ManaEffect)>,
    pub(super) limited_grant: Option<super::depths::PermanentRef>,
    pub(super) hand_exiles: Vec<usize>,
    pub(super) beheld: Option<super::card_identity::CardId>,
    pub(super) land_cost: Option<(super::Destination, Vec<u64>)>,
    pub(super) discount_sacrifices: Vec<u64>,
    pub(super) delve_exiles: Vec<u64>,
    pool_after: Option<Vec<PoolMana>>,
    restricted_after: Option<Vec<RestrictedMana>>,
}
impl PaymentPlan {
    pub(super) fn with_delve(mut self, cards: Vec<u64>) -> Self {
        self.delve_exiles = cards;
        self
    }
    pub(super) fn has_mana_effects(&self) -> bool {
        !self.mana_effects.is_empty()
    }
}

pub(super) fn choose_cost_objects<T>(
    candidates: &[usize],
    remaining: usize,
    selected: &mut Vec<usize>,
    pay: &mut impl FnMut(&[usize]) -> Option<T>,
) -> Option<T> {
    if remaining == 0 {
        return pay(selected);
    }
    let last = candidates.len().checked_sub(remaining)?;
    for (offset, &index) in candidates[..=last].iter().enumerate() {
        selected.push(index);
        if let Some(payment) =
            choose_cost_objects(&candidates[offset + 1..], remaining - 1, selected, pay)
        {
            return Some(payment);
        }
        selected.pop();
    }
    None
}
impl std::ops::Deref for PaymentPlan {
    type Target = [Payment];
    fn deref(&self) -> &Self::Target {
        &self.actions
    }
}
#[derive(Default, Clone, Copy)]
pub(crate) struct Restrictions<'a> {
    pub(super) tender: Option<super::mana_refund::Tender<'a>>,
    pub spell: Option<&'a super::Card<'a>>,
    pub protected_hand_card: Option<usize>,
    pub protected_discards: &'a [usize],
    pub protected_exile_count: usize,
    pub extra_cards_to_keep: usize,
    pub creature_activation: bool,
    pub mana_ability: bool,
    pub battlefield_ability: Option<usize>,
    pub zone_ability: Option<&'a Card<'a>>,
    pub no_tap: &'a [usize],
    pub no_sacrifice: &'a [usize],
    pub(super) reserved_counters: Option<(usize, StatCounter, u16)>,
    pub single_use_outlets: bool,
    pub respect_reservations: bool,
    pub max_victim_value: Option<i64>,
    pub spend_only: Option<Color>,
    pub require_printed_colors: bool,
    pub spend_as_any_type: bool,
    pub cost_reduction: u32,
    pub(super) delve_exiles: Option<&'a [u64]>,
    pub(super) delve_reserved: [&'a [u64]; 2],
    pub own_graveyard_or_exile: bool,
    pub cast_from_outside_hand: bool,
    pub spell_mana: super::SpellMana,
    pub opponents_turn: bool,
    pub phyrexian_choice: Option<&'a ManaCost>,
    pub reserved_life: i32,
    pub ai_channel: Option<bool>,
}
impl<'a> Restrictions<'a> {
    pub fn exclude(indices: &[usize]) -> Restrictions<'_> {
        Restrictions {
            no_tap: indices,
            no_sacrifice: indices,
            ..Default::default()
        }
    }

    pub(super) fn ability_source<'p>(
        &self,
        player: &'p Player<'a>,
    ) -> Option<AbilityManaSource<'p, 'a>>
    where
        'a: 'p,
    {
        self.battlefield_ability
            .map(|index| AbilityManaSource::Battlefield(&player.battlefield[index].card))
            .or_else(|| self.zone_ability.map(AbilityManaSource::OtherZone))
    }
    fn allows(&self, s: ManaSource) -> bool {
        (!self.no_tap.contains(&s.index) || !(s.taps || s.improvise || s.convoke.is_some()))
            && (!s.sacrifices || !self.no_sacrifice.contains(&s.index))
    }
}

#[derive(Clone)]
struct State {
    source_life: i32,
    source_counters: Vec<(usize, StatCounter, u16)>,
    mana_effects: Vec<(usize, ManaEffect)>,
    flags: Vec<u8>,
    pool: Vec<PoolMana>,
    restricted: Vec<RestrictedMana>,
    actions: Vec<Payment>,
}
const TAPPED: u8 = 1;
const GONE: u8 = 2;
const USED_OUTLET: u8 = 4;
const USED_STORAGE: u8 = 8;
impl State {
    fn counters_spent(&self, index: usize, kind: StatCounter) -> u16 {
        self.source_counters
            .binary_search_by_key(&(index, kind), |&(source, kind, _)| (source, kind))
            .map_or(0, |i| self.source_counters[i].2)
    }

    fn spend_counters(&mut self, index: usize, cost: CounterCost) {
        match self
            .source_counters
            .binary_search_by_key(&(index, cost.kind), |&(source, kind, _)| (source, kind))
        {
            Ok(i) => self.source_counters[i].2 += cost.amount,
            Err(i) => self
                .source_counters
                .insert(i, (index, cost.kind, cost.amount)),
        }
    }

    fn act(&mut self, index: usize, taps: bool, sacrifices: bool) {
        self.actions.push(Payment {
            sacrifice_outlet: None,
            index,
            taps,
            untaps: false,
            sacrifices,
            convoked: false,
            improvised: false,
            mana_spent: 0,
        });
        if taps {
            self.flags[index] |= TAPPED;
        }
        if sacrifices {
            self.flags[index] |= GONE;
        }
    }
    fn untap(&mut self, index: usize) {
        self.act(index, false, false);
        self.actions.last_mut().unwrap().untaps = true;
        self.flags[index] &= !TAPPED;
    }

    fn produce(&mut self, color: PoolMana, amount: u16) {
        self.pool
            .extend(std::iter::repeat_n(color, usize::from(amount)));
    }
}
#[derive(Eq, Hash, PartialEq)]
struct SearchKey {
    flags: Vec<u8>,
    pool: Vec<PoolMana>,
    restricted: Vec<RestrictedMana>,
    source_life: i32,
    source_counters: Vec<(usize, StatCounter, u16)>,
    mana_effects: Vec<(usize, ManaEffect)>,
}
struct Search<'p, 'a> {
    player: &'p Player<'a>,
    base: &'p [ManaSource],
    producers: Vec<(usize, PermanentMana)>,
    filters: Vec<(usize, &'p crate::mana::ManaFilter)>,
    victims: Vec<usize>,
    cost: ManaCost,
    extra: u32,
    held: u8,
    prefer_convoke: bool,
    spend_as_any_color: bool,
    renewable_only: bool,
    limits: Restrictions<'p>,
    demand: [usize; 6],
    seen: HashSet<SearchKey>,
}
impl Search<'_, '_> {
    fn filter_cost(&self, index: usize, filter: &crate::mana::ManaFilter) -> ManaCost {
        self.player.battlefield[index]
            .adjusted_activation_mana(filter.fee, 0)
            .0
    }

    fn filter_output<'f>(
        &self,
        filter: &'f crate::mana::ManaFilter,
        state: &State,
    ) -> std::borrow::Cow<'f, crate::mana::ManaOutput> {
        filter.output_for(
            self.player
                .battlefield
                .iter()
                .zip(&state.flags)
                .filter_map(|(b, flags)| (flags & GONE == 0).then_some(b)),
        )
    }
    fn spendable(&self, mana: u8) -> u8 {
        if let Some(color) = self.limits.spend_only {
            let chosen = 1 << color as u8;
            return if mana & chosen == 0 {
                0
            } else {
                mana & (chosen | 64)
            };
        }
        if self.limits.spend_as_any_type && mana != 0 {
            mana | 63
        } else if self.spend_as_any_color && mana != 0 {
            mana | 31
        } else {
            mana
        }
    }
    fn bonus_mana(&self, index: usize, taps: bool) -> impl Iterator<Item = u8> + '_ {
        self.player
            .bonus_mana(&self.player.battlefield[index].card, taps)
    }
    fn produce(&self, state: &mut State, index: usize, ability: PermanentMana, color: u8) {
        let mana = PoolMana::from(color)
            | treasure_origin(&self.player.battlefield[index].card)
            | ability.grant.map_or(0, ManaGrant::provenance);
        state.source_life += i32::from(ability.life);
        if let Some(cost) = ability.counter_cost {
            state.spend_counters(index, cost);
        }
        if let Some(effect) = ability.effect.filter(|&effect| {
            self.player
                .mana_effect_applies(index, effect, |i| state.flags[i] & GONE == 0)
        }) {
            state.mana_effects.push((index, effect));
        }
        if let Some(rule) = ability.spending {
            let unit = RestrictedMana {
                mana,
                rule,
                chosen_type: self.player.battlefield[index].chosen_creature_type(),
            };
            state
                .restricted
                .extend(std::iter::repeat_n(unit, usize::from(ability.amount)));
        } else {
            state.produce(mana, ability.amount);
        }
        state
            .pool
            .extend(self.bonus_mana(index, ability.taps).map(PoolMana::from));
    }
    fn tap_choices(
        &self,
        state: &State,
        source: usize,
        ability: PermanentMana,
    ) -> std::borrow::Cow<'static, [Option<usize>]> {
        if ability.tap_helper.is_none() {
            return std::borrow::Cow::Borrowed(&[None]);
        }
        let mut choices: Vec<_> = self
            .tap_helpers(state, source, ability)
            .map(|(i, b)| (b.power_toughness().map_or(0, |(power, _)| power), i))
            .collect();
        // Forge's chooseTapType sorts eligible helpers by power.
        choices.sort_unstable();
        std::borrow::Cow::Owned(choices.into_iter().map(|(_, i)| Some(i)).collect())
    }

    fn tap_helpers(
        &self,
        state: &State,
        source: usize,
        ability: PermanentMana,
    ) -> impl Iterator<Item = (usize, &super::InPlay<'_>)> {
        self.player
            .battlefield
            .iter()
            .enumerate()
            .filter(move |&(i, b)| {
                ability.accepts_tap_helper(b, i == source)
                    && state.flags[i] & (TAPPED | GONE) == 0
                    && !self.limits.no_tap.contains(&i)
                    && (!self.limits.respect_reservations || !self.player.holds_mana_source(b.id))
            })
    }
    fn activate_producer(
        &self,
        state: &State,
        index: usize,
        a: PermanentMana,
        helper: Option<usize>,
        color: u8,
    ) -> State {
        let mut next = state.clone();
        let body = &self.player.battlefield[index];
        let sacrifices = a.sacrifices_source(body, self.remaining_counters(state, index, a));
        next.act(index, a.taps, sacrifices);
        if let Some(i) = helper {
            next.act(i, true, false);
        }
        self.produce(&mut next, index, a, color);
        next
    }
    fn remaining_counters(&self, state: &State, index: usize, a: PermanentMana) -> u16 {
        a.counter_cost.map_or(0, |cost| {
            self.remaining_counter_kind(state, index, cost.kind)
        })
    }

    fn remaining_counter_kind(&self, state: &State, index: usize, kind: StatCounter) -> u16 {
        let count =
            self.player.battlefield[index].counter_count(kind) - state.counters_spent(index, kind);
        match self.limits.reserved_counters {
            Some((owner, reserved_kind, reserved)) if index == owner && kind == reserved_kind => {
                count.saturating_sub(reserved)
            }
            _ => count,
        }
    }

    fn available(&self, state: &State, index: usize, a: PermanentMana) -> bool {
        let b = &self.player.battlefield[index];
        let remaining_counters = self.remaining_counters(state, index, a);
        let sacrifices_source = a.sacrifices_source(b, remaining_counters);
        let can_spend = a.spending.is_none_or(|rule| {
            let unit = RestrictedMana {
                mana: PoolMana::from(a.colors),
                rule,
                chosen_type: b.chosen_creature_type(),
            };
            unit.pays_for(self.limits.spell, self.limits.ability_source(self.player))
                || self.filters.iter().any(|(i, f)| {
                    self.filter_cost(*i, f).remaining() > 0
                        && unit.pays_for(
                            None,
                            Some(AbilityManaSource::Battlefield(
                                &self.player.battlefield[*i].card,
                            )),
                        )
                })
        });
        (can_spend
            || self
                .bonus_mana(index, a.taps)
                .any(|unit| self.spendable(unit) != 0))
            && self
                .player
                .meets_mana_artifact_requirement(a, |i| state.flags[i] & GONE == 0)
            && (a.life == 0
                || self
                    .limits
                    .reserved_life
                    .checked_add(state.source_life)
                    .and_then(|total| total.checked_add(i32::from(a.life)))
                    .is_some_and(|cost| self.player.can_pay_life(cost)))
            && (!self.limits.respect_reservations || !self.player.holds_mana_source(b.id))
            && a.counter_cost
                .is_none_or(|cost| cost.amount <= remaining_counters)
            && (self.spendable(a.colors) != 0
                || !self.filters.is_empty()
                || self
                    .bonus_mana(index, a.taps)
                    .any(|unit| self.spendable(unit) != 0))
            && (!self.renewable_only || a.sacrifice == SacrificeCost::None && !sacrifices_source)
            && (a.sacrifice != SacrificeCost::Source || b.can_be_sacrificed())
            && state.flags[index] & GONE == 0
            && (!a.taps
                || state.flags[index] & TAPPED == 0
                    && b.can_use_tap_symbol()
                    && !self.limits.no_tap.contains(&index))
            && (!sacrifices_source || !self.limits.no_sacrifice.contains(&index))
            && !(a.sacrifice.chooses_permanent()
                && self.limits.single_use_outlets
                && state.flags[index] & USED_OUTLET != 0)
    }
    fn colors(&self, state: &State, index: usize, ability: PermanentMana) -> Vec<u8> {
        let mut colors: Vec<_> = (0..6)
            .filter(|&i| {
                ability.colors & (1 << i) != 0
                    && (!self.filters.is_empty()
                        || self
                            .bonus_mana(index, ability.taps)
                            .any(|unit| self.spendable(unit) != 0)
                        || self.limits.spend_only.is_none_or(|c| i == c as usize))
            })
            .collect();
        // Plain units already covering a color can be left for that pip. A snow unit may
        // instead be needed for {S}, so it cannot rule out producing its color again.
        let mut missing = [0usize; 6];
        for &color in &colors {
            missing[color] = self.demand[color].saturating_sub(
                state
                    .pool
                    .iter()
                    .filter(|&&mask| mask as u8 == 1 << color)
                    .count(),
            );
        }
        colors.sort_by_key(|&i| (std::cmp::Reverse(missing[i]), self.held & (1 << i) == 0, i));
        if self.filters.is_empty() && ability.spending.is_none() {
            if colors.iter().any(|&i| missing[i] > 0) {
                colors.retain(|&i| missing[i] > 0);
            } else {
                colors.truncate(1);
            }
        }
        let snow = if self.player.battlefield[index].card.has_type("Snow") {
            64
        } else {
            0
        };
        colors.into_iter().map(|i| (1 << i) | snow).collect()
    }
    fn filter_ready(&self, state: &State, index: usize, filter: &crate::mana::ManaFilter) -> bool {
        let body = &self.player.battlefield[index];
        let tap_cost = if filter.taps() || filter.untaps_source {
            !self.limits.no_tap.contains(&index)
                && body.can_use_tap_symbol()
                && (state.flags[index] & TAPPED != 0) == filter.untaps_source
        } else {
            true
        };
        (!self.limits.respect_reservations
            || !self
                .player
                .holds_mana_source(self.player.battlefield[index].id))
            && state.flags[index] & GONE == 0
            && tap_cost
            && (filter.storage.is_none()
                || state.flags[index] & USED_STORAGE == 0
                    && self.remaining_counter_kind(state, index, StatCounter::Storage) != 0)
            && filter.spending().is_none_or(|rule| {
                let unit = RestrictedMana {
                    mana: PoolMana::from(filter.output.colors()),
                    rule,
                    chosen_type: None,
                };
                unit.pays_for(self.limits.spell, self.limits.ability_source(self.player))
                    || self.filters.iter().any(|(i, f)| {
                        self.filter_cost(*i, f).remaining() > 0
                            && unit.pays_for(
                                None,
                                Some(AbilityManaSource::Battlefield(
                                    &self.player.battlefield[*i].card,
                                )),
                            )
                    })
            })
            && (!filter.sacrifice_source
                || !self.renewable_only
                    && self.player.battlefield[index].can_be_sacrificed()
                    && !self.limits.no_sacrifice.contains(&index))
    }
    fn activate_filters(&mut self, state: &State, outlets: bool) -> Option<PaymentPlan> {
        for n in 0..self.filters.len() {
            let (i, filter) = self.filters[n];
            if !self.filter_ready(state, i, filter) {
                continue;
            }
            let (generic, mut pips) = self.filter_cost(i, filter).planned_pips();
            pips.extend(std::iter::repeat_n(0, generic));
            // Only actual mana producers can fund the fee. Other batch abilities must be activated
            // in an earlier search step and will already be present in this pool.
            if pips.len() > state.pool.len() + state.restricted.len() + self.base.len() {
                continue;
            }
            let mut reserved = state.clone();
            reserved.act(i, filter.taps(), filter.sacrifice_source);
            if let Some(plan) = self.fund_filter(&reserved, n, &pips, 0, outlets) {
                return Some(plan);
            }
        }
        None
    }
    /// Reserve the host, then pay its activation from floating units or independent single-unit
    /// producers. Earlier filter and sacrifice activations feed this same pool. Convoke and
    /// improvise are spell payments and cannot supply an activation. Spending as another color
    /// applies here, while restrictions on the final spell's mana apply only in finish().
    fn fund_filter(
        &mut self,
        state: &State,
        n: usize,
        pips: &[u8],
        from: usize,
        outlets: bool,
    ) -> Option<PaymentPlan> {
        let Some((&pip, rest)) = pips.split_first() else {
            return self.produce_filter_batch(state, n, outlets);
        };
        let any_color = self.spend_as_any_color;
        let payable = |unit: PoolMana| {
            let mana = unit as u8;
            let usable = if any_color { mana | 31 } else { mana };
            mana != 0 && (pip == 0 || usable & pip != 0)
        };
        // Pay equal successive shards in resource order to avoid permuting the same payment.
        let same_pip = rest.first() == Some(&pip);
        const POOL_MASK: PoolMana = TREASURE_ORIGIN | MANA_GRANTS | u8::MAX as PoolMana;
        let mut pool_colors = [0u64; POOL_MASK as usize / 64 + 1];
        for (i, &mana) in state.pool.iter().enumerate() {
            let slot = state.flags.len() + i;
            let key = usize::from(mana & POOL_MASK);
            let seen = &mut pool_colors[key / 64];
            let bit = 1u64 << (key % 64);
            if slot < from || !payable(mana) || *seen & bit != 0 {
                continue;
            }
            *seen |= bit;
            let mut next = state.clone();
            next.pool.remove(i);
            // The next pool unit slides into this slot.
            if let Some(plan) =
                self.fund_filter(&next, n, rest, if same_pip { slot } else { 0 }, outlets)
            {
                return Some(plan);
            }
        }
        // A typed source can pay the fee of its own mana ability with floating restricted mana.
        let filter_host =
            AbilityManaSource::Battlefield(&self.player.battlefield[self.filters[n].0].card);
        for (i, &unit) in state.restricted.iter().enumerate() {
            let slot = state.flags.len() + state.pool.len() + i;
            if slot < from || !payable(unit.mana) || !unit.pays_for(None, Some(filter_host)) {
                continue;
            }
            let mut next = state.clone();
            next.restricted.remove(i);
            if let Some(plan) =
                self.fund_filter(&next, n, rest, if same_pip { slot } else { 0 }, outlets)
            {
                return Some(plan);
            }
        }
        for &unit in self.base {
            let i = unit.index;
            if i < from
                || !payable(PoolMana::from(unit.mana))
                || state.flags[i] & GONE != 0
                || !self.limits.allows(unit)
                || unit.taps && state.flags[i] & TAPPED != 0
                || self.renewable_only && unit.sacrifices
            {
                continue;
            }
            let mut next = state.clone();
            next.act(i, unit.taps, unit.sacrifices);
            if let Some(plan) =
                self.fund_filter(&next, n, rest, if same_pip { i + 1 } else { 0 }, outlets)
            {
                return Some(plan);
            }
        }
        None
    }

    fn produce_filter_batch(
        &mut self,
        state: &State,
        n: usize,
        outlets: bool,
    ) -> Option<PaymentPlan> {
        let (index, filter) = self.filters[n];
        let player = self.player;
        let source = &player.battlefield[index];
        let snow = if source.card.has_type("Snow") { 64 } else { 0 };
        let provenance = PoolMana::from(snow)
            | treasure_origin(&source.card)
            | filter.grant.map_or(0, ManaGrant::provenance);
        let resolve = |search: &mut Self, state: &State, output: &[u8]| {
            let mut next = state.clone();
            if filter.exerts_source {
                next.mana_effects.push((index, ManaEffect::Exert));
            }
            if filter.untaps_source {
                if search.remaining_counter_kind(state, index, StatCounter::Stun) != 0 {
                    next.spend_counters(
                        index,
                        CounterCost {
                            kind: StatCounter::Stun,
                            amount: 1,
                            sacrifice_when_empty: false,
                        },
                    );
                } else {
                    next.untap(index);
                }
            }
            if let Some(rule) = filter.spending() {
                next.restricted
                    .extend(output.iter().map(|color| RestrictedMana {
                        mana: PoolMana::from(*color) | provenance,
                        rule,
                        chosen_type: source.chosen_creature_type(),
                    }));
            } else {
                next.pool
                    .extend(output.iter().map(|&c| PoolMana::from(c) | provenance));
            }
            next.pool
                .extend(search.bonus_mana(index, filter.taps()).map(PoolMana::from));
            search.search(&next, outlets)
        };
        if filter.storage.is_none() {
            return self
                .filter_output(filter, state)
                .find(|output| resolve(self, state, output));
        }
        let available = self.remaining_counter_kind(state, index, StatCounter::Storage);
        // One activation per land suffices for a payment: any colors needed from that
        // land can come from the same batch, which also pays the activation fee once.
        let mut reserved = state.clone();
        reserved.flags[index] |= USED_STORAGE;
        let upper = self.filters.iter().fold(
            self.cost.remaining().saturating_add(self.extra),
            |sum, (i, f)| sum.saturating_add(self.filter_cost(*i, f).remaining()),
        );
        for amount in 1..=available.min(upper.min(u32::from(u16::MAX)) as u16) {
            let mut next = reserved.clone();
            next.spend_counters(
                index,
                CounterCost {
                    kind: StatCounter::Storage,
                    amount,
                    sacrifice_when_empty: false,
                },
            );
            let output = filter.storage_output(amount);
            let colors = output.colors();
            let first = next.flags.len() + next.pool.len() + next.restricted.len();
            let mut units = self.units(&next);
            units.extend(
                (first..first + usize::from(amount)).map(|index| ManaSource {
                    index,
                    mana: self.spendable(colors | snow),
                    taps: false,
                    sacrifices: false,
                    convoke: None,
                    improvise: false,
                }),
            );
            if !self.could_pay(&next, units.clone(), outlets) {
                continue;
            }
            if matches!(output, crate::mana::ManaOutput::Combination { .. })
                && filter.spending().is_none_or(|rule| {
                    RestrictedMana {
                        mana: PoolMana::from(colors),
                        rule,
                        chosen_type: source.chosen_creature_type(),
                    }
                    .pays_for(self.limits.spell, self.limits.ability_source(self.player))
                })
                && let Some(paid) = self.cost.select_with_convoke_priority(
                    &units,
                    self.extra,
                    self.held,
                    self.prefer_convoke,
                )
            {
                // Solve the distribution as flexible mana first, then assign each
                // unit its actual color before committing the activation.
                let mut batch = vec![crate::mana::physical_mana(colors, 0); usize::from(amount)];
                for part in paid.into_iter().filter(|part| part.index >= first) {
                    batch[part.index - first] = crate::mana::physical_mana(colors, part.mana_spent);
                }
                if let Some(result) = resolve(self, &next, &batch) {
                    return Some(result);
                }
            }
            if let Some(result) = output.find(|output| resolve(self, &next, output)) {
                return Some(result);
            }
        }
        None
    }

    /// Find a producer that can tap the filter's host and fund the entire untap
    /// cost without consuming another resource. The filter supplies the net mana.
    fn untap_cycle_source(
        &self,
        state: &State,
        index: usize,
        filter: &crate::mana::ManaFilter,
    ) -> Option<usize> {
        let body = &self.player.battlefield[index];
        if !filter.untaps_source
            || filter.spending().is_some()
            || !matches!(
                filter.output,
                crate::mana::ManaOutput::OneColor { amount: 1, .. }
            )
            || state.flags[index] & GONE != 0
            || !body.can_use_tap_symbol()
            || self.limits.no_tap.contains(&index)
            || self.limits.respect_reservations && self.player.holds_mana_source(body.id)
        {
            return None;
        }
        let fee = self.filter_cost(index, filter);
        self.producers.iter().find_map(|&(source, ability)| {
            if ability.taps
                || ability.life != 0
                || ability.counter_cost.is_some()
                || ability.effect.is_some()
                || ability.sacrifice != SacrificeCost::None
                || fee.remaining() != u32::from(ability.amount)
                || ability.colors.count_ones() != 1
                || !ability.accepts_tap_helper(body, source == index)
                || !self.available(state, source, ability)
            {
                return None;
            }
            let producer = &self.player.battlefield[source];
            let colors = ability.colors
                | if producer.card.has_type("Snow") {
                    64
                } else {
                    0
                };
            if ability.spending.is_some_and(|rule| {
                !RestrictedMana {
                    mana: PoolMana::from(colors),
                    rule,
                    chosen_type: producer.chosen_creature_type(),
                }
                .pays_for(None, Some(AbilityManaSource::Battlefield(&body.card)))
            }) {
                return None;
            }
            let usable = if self.spend_as_any_color {
                colors | 31
            } else {
                colors
            };
            let units: Vec<_> = (0..usize::from(ability.amount))
                .map(|index| ManaSource {
                    index,
                    mana: usable,
                    taps: false,
                    sacrifices: false,
                    convoke: None,
                    improvise: false,
                })
                .collect();
            fee.select_payment(&units, 0, 0).is_some().then_some(source)
        })
    }

    fn pay_from_untap_cycle(&self, state: &State, units: &[ManaSource]) -> Option<PaymentPlan> {
        self.filters.iter().find_map(|&(index, filter)| {
            if state.flags[index] & TAPPED != 0
                || self.remaining_counter_kind(state, index, StatCounter::Stun) != 0
            {
                return None;
            }
            let producer = self.untap_cycle_source(state, index, filter)?;
            let card = &self.player.battlefield[index].card;
            let colors = filter.output.colors();
            let snow = if card.has_type("Snow") { 64 } else { 0 };
            let provenance = PoolMana::from(snow) | treasure_origin(card);
            let first = state.flags.len() + state.pool.len() + state.restricted.len();
            let count = self.cost.remaining().saturating_add(self.extra) as usize;
            let mask = self.spendable(colors | snow);
            let mut possible = units.to_vec();
            possible.extend((first..first + count).map(|index| ManaSource {
                index,
                mana: mask,
                taps: false,
                sacrifices: false,
                convoke: None,
                improvise: false,
            }));
            let chosen = self.cost.select_with_convoke_priority(
                &possible,
                self.extra,
                self.held,
                self.prefer_convoke,
            )?;
            // Each batch pays for its own untap. Record the actual tap transitions
            // and keep only the chosen output, without searching through permutations of cycles.
            let mut next = state.clone();
            for part in chosen.into_iter().filter(|part| part.index >= first) {
                next.act(producer, false, false);
                next.act(index, true, false);
                next.untap(index);
                let mana = crate::mana::physical_mana(colors, part.mana_spent);
                next.produce(PoolMana::from(mana) | provenance, 1);
            }
            self.finish(&next, &self.units(&next))
        })
    }
    fn units(&self, state: &State) -> Vec<ManaSource> {
        let mut units = Vec::with_capacity(state.pool.len() + self.base.len());
        for (i, &mana) in state.pool.iter().enumerate() {
            if self.spendable(mana as u8) == 0 {
                continue;
            }
            units.push(ManaSource {
                index: state.flags.len() + i,
                mana: self.spendable(mana as u8),
                taps: false,
                sacrifices: false,
                convoke: None,
                improvise: false,
            });
        }
        for (i, &unit) in state.restricted.iter().enumerate() {
            if unit.pays_for(self.limits.spell, self.limits.ability_source(self.player))
                && self.spendable(unit.mana as u8) != 0
            {
                units.push(ManaSource {
                    index: state.flags.len() + state.pool.len() + i,
                    mana: self.spendable(unit.mana as u8),
                    taps: false,
                    sacrifices: false,
                    convoke: None,
                    improvise: false,
                });
            }
        }
        for &s in self.base {
            let flags = state.flags[s.index];
            if flags & GONE != 0 || !self.limits.allows(s) {
                continue;
            }
            let mut s = s;
            if self.renewable_only && s.sacrifices {
                s.mana = 0;
            }
            if flags & TAPPED != 0 {
                s.improvise = false;
                s.convoke = None;
                if s.taps {
                    s.mana = 0;
                }
            }
            s.mana = self.spendable(s.mana);
            if s.mana != 0 || s.improvise || s.convoke.is_some() {
                units.push(s);
            }
        }
        units
    }
    fn finish(&self, state: &State, units: &[ManaSource]) -> Option<PaymentPlan> {
        let paid = self.cost.select_with_convoke_priority(
            units,
            self.extra,
            self.held,
            self.prefer_convoke,
        )?;
        let mut actions = state.actions.clone();
        let mut spent = vec![false; state.pool.len()];
        let mut restricted_spent = vec![false; state.restricted.len()];
        let mut spent_mana = SpentMana::default();
        for mut p in paid {
            if p.index < state.flags.len() {
                if (self.spend_as_any_color || self.limits.spend_as_any_type) && p.mana_spent != 0 {
                    let raw = self.base.iter().find(|s| s.index == p.index)?.mana;
                    p.mana_spent = crate::mana::physical_mana(raw, p.mana_spent);
                }
                spent_mana.record(
                    PoolMana::from(p.mana_spent)
                        | treasure_origin(&self.player.battlefield[p.index].card),
                );
                actions.push(p);
            } else {
                let i = p.index - state.flags.len();
                if let Some(&mana) = state.pool.get(i) {
                    spent_mana.record(mana);
                    spent[i] = true;
                } else {
                    let i = i - state.pool.len();
                    let unit = state.restricted[i];
                    spent_mana.record(unit.mana);
                    spent_mana.prevents_countering |= unit.rule.prevents_countering;
                    restricted_spent[i] = true;
                }
            }
        }
        let pool_after = state
            .pool
            .iter()
            .zip(spent)
            .filter_map(|(&m, used)| (!used).then_some(m))
            .collect();
        Some(PaymentPlan {
            additional_choice: None,
            tendered: 0,
            actions,
            limited_grant: None,
            phyrexian_life_paid: 0,
            channel_life: 0,
            source_life: state.source_life,
            source_counters: state.source_counters.clone(),
            mana_effects: state.mana_effects.clone(),
            spent_mana,
            pool_after: Some(pool_after),
            restricted_after: Some(
                state
                    .restricted
                    .iter()
                    .zip(restricted_spent)
                    .filter_map(|(&unit, used)| (!used).then_some(unit))
                    .collect(),
            ),
            hand_exiles: Vec::new(),
            beheld: None,
            land_cost: None,
            discount_sacrifices: Vec::new(),
            delve_exiles: Vec::new(),
        })
    }
    // This optimistic bound deliberately permits competing outlets to use the same permanent.
    // Failure even with those extra options safely rules out all actual activation sequences.
    fn could_pay(&self, state: &State, mut units: Vec<ManaSource>, outlets: bool) -> bool {
        let add_bonus = |units: &mut Vec<ManaSource>, index, taps| {
            units.extend(self.bonus_mana(index, taps).map(|unit| ManaSource {
                index,
                mana: self.spendable(unit),
                taps: false,
                sacrifices: false,
                convoke: None,
                improvise: false,
            }));
        };
        let mut fodder_output = 0;
        let mut fodder_colors = 0;
        for &(i, a) in &self.producers {
            if !self.available(state, i, a) {
                continue;
            }
            add_bonus(&mut units, i, a.taps);
            let colors = a.colors
                | if self.player.battlefield[i].card.has_type("Snow") {
                    64
                } else {
                    0
                };
            if a.sacrifice.chooses_permanent() {
                if outlets {
                    fodder_output = fodder_output.max(a.amount);
                    fodder_colors |= colors;
                }
            } else {
                let activations = if a.tap_helper.is_some() && !a.taps {
                    self.tap_helpers(state, i, a).count()
                } else {
                    a.activations_with_counters(self.remaining_counters(state, i, a))
                };
                units.extend(std::iter::repeat_n(
                    ManaSource {
                        index: i,
                        mana: self.spendable(colors),
                        taps: false,
                        sacrifices: false,
                        convoke: None,
                        improvise: false,
                    },
                    usize::from(a.amount) * activations,
                ));
            }
        }
        for &(i, filter) in &self.filters {
            let repeatable = self.untap_cycle_source(state, i, filter).is_some();
            if repeatable || self.filter_ready(state, i, filter) {
                add_bonus(&mut units, i, filter.taps());
                let snow = if self.player.battlefield[i].card.has_type("Snow") {
                    64
                } else {
                    0
                };
                let output = if filter.storage.is_some() {
                    std::borrow::Cow::Owned(filter.storage_output(self.remaining_counter_kind(
                        state,
                        i,
                        StatCounter::Storage,
                    )))
                } else {
                    self.filter_output(filter, state)
                };
                let mana = self.spendable(output.colors() | snow);
                units.extend(std::iter::repeat_n(
                    ManaSource {
                        index: i,
                        mana,
                        taps: false,
                        sacrifices: false,
                        convoke: None,
                        improvise: false,
                    },
                    if repeatable {
                        self.cost.remaining().saturating_add(self.extra) as usize
                    } else {
                        output.amount()
                    },
                ));
            }
        }
        if fodder_output > 0 {
            for &i in &self.victims {
                if state.flags[i] & GONE == 0 {
                    units.extend(std::iter::repeat_n(
                        ManaSource {
                            index: i,
                            mana: self.spendable(fodder_colors),
                            taps: false,
                            sacrifices: false,
                            convoke: None,
                            improvise: false,
                        },
                        usize::from(fodder_output),
                    ));
                }
            }
        }
        self.cost.select_payment(&units, self.extra, 0).is_some()
    }
    fn search(&mut self, state: &State, outlets: bool) -> Option<PaymentPlan> {
        let units = self.units(state);
        if let Some(mut best) = self.finish(state, &units) {
            // Prefer a renewable batch to consuming permanents or tapping several lands.
            // Compare complete payments so an all-one-color activation stays indivisible.
            let rank = |p: &PaymentPlan| {
                (
                    p.actions.iter().filter(|a| a.sacrifices).count(),
                    i64::from(p.source_life)
                        + p.mana_effects
                            .iter()
                            .map(|&(_, effect)| i64::from(effect.life_cost_for_ai()))
                            .sum::<i64>(),
                    !p.spent_mana.prevents_countering,
                    p.actions.len(),
                    std::cmp::Reverse(p.pool_after.as_ref().map_or(0, Vec::len)),
                )
            };
            // Forge uses Cavern's colored ability for a matching spell even when the
            // land was originally selected to pay a generic shard.
            let can_protect = !best.spent_mana.prevents_countering
                && self.producers.iter().any(|&(i, a)| {
                    a.spending.is_some_and(|rule| rule.prevents_countering)
                        && self.available(state, i, a)
                        && best.actions.iter().any(|p| p.index == i && p.taps)
                });
            if best.actions.len() > state.actions.len()
                && (can_protect
                    || rank(&best).0 > 0
                    || best.actions.len() > state.actions.len() + 1)
            {
                for &(index, a) in &self.producers {
                    if a.sacrifice != SacrificeCost::None || !self.available(state, index, a) {
                        continue;
                    }
                    let colors = self.colors(state, index, a);
                    for &helper in self.tap_choices(state, index, a).iter() {
                        for &color in &colors {
                            let next = self.activate_producer(state, index, a, helper, color);
                            if let Some(plan) = self.finish(&next, &self.units(&next))
                                && rank(&plan) < rank(&best)
                            {
                                best = plan;
                            }
                        }
                    }
                }
            }
            return Some(best);
        }
        if let Some(plan) = self.pay_from_untap_cycle(state, &units) {
            return Some(plan);
        }
        if !self.could_pay(state, units, outlets) {
            return None;
        }
        let mut key = state.pool.clone();
        key.sort_unstable();
        let mut restricted = state.restricted.clone();
        restricted.sort_unstable();
        if !self.seen.insert(SearchKey {
            flags: state.flags.clone(),
            pool: key,
            restricted,
            source_life: state.source_life,
            source_counters: state.source_counters.clone(),
            mana_effects: state.mana_effects.clone(),
        }) {
            return None;
        }
        if !self.filters.is_empty()
            && let Some(plan) = self.activate_filters(state, outlets)
        {
            return Some(plan);
        }
        for n in 0..self.producers.len() {
            let (index, a) = self.producers[n];
            if !self.available(state, index, a) {
                continue;
            }
            let colors = self.colors(state, index, a);
            if !a.sacrifice.chooses_permanent() {
                for &helper in self.tap_choices(state, index, a).iter() {
                    for &color in &colors {
                        let next = self.activate_producer(state, index, a, helper, color);
                        if let Some(plan) = self.search(&next, outlets) {
                            return Some(plan);
                        }
                    }
                }
            } else if outlets {
                let mut equivalent = HashSet::new();
                for v in 0..self.victims.len() {
                    let victim = self.victims[v];
                    let b = &self.player.battlefield[victim];
                    if state.flags[victim] & GONE != 0 || !a.sacrifice.accepts(b) {
                        continue;
                    }
                    let same = (
                        b.card.name,
                        b.tapped,
                        b.summoning_sick,
                        state.flags[victim],
                        victim == index,
                        self.limits.no_tap.contains(&victim),
                        self.base
                            .iter()
                            .find(|s| s.index == victim)
                            .map(|s| (s.mana, s.convoke, s.improvise)),
                    );
                    if !equivalent.insert(same) {
                        continue;
                    }
                    for &color in &colors {
                        let mut next = state.clone();
                        if a.taps && victim != index {
                            next.act(index, true, false);
                        }
                        next.act(victim, a.taps && victim == index, true);
                        next.actions.last_mut().unwrap().sacrifice_outlet = Some(index);
                        next.flags[index] |= USED_OUTLET;
                        self.produce(&mut next, index, a, color);
                        let units = self.units(&next);
                        if let Some(plan) = self.finish(&next, &units) {
                            return Some(plan);
                        }
                        // A mana source can tap before it is sacrificed, but cannot use
                        // a second sacrifice ability or convoke after leaving the battlefield.
                        if !a.taps || victim != index {
                            for tap in self.player.effective_abilities(&b.card) {
                                if !tap.taps
                                    || tap.sacrifice != SacrificeCost::None
                                    || tap.sacrifices_source(
                                        &self.player.battlefield[victim],
                                        self.remaining_counters(state, victim, tap),
                                    )
                                    || !self.available(state, victim, tap)
                                {
                                    continue;
                                }
                                for mana in self.colors(&next, victim, tap) {
                                    let mut tapped = next.clone();
                                    tapped.actions.last_mut().unwrap().taps = true;
                                    tapped.flags[victim] |= TAPPED;
                                    self.produce(&mut tapped, victim, tap, mana);
                                    if let Some(plan) = self.search(&tapped, outlets) {
                                        return Some(plan);
                                    }
                                }
                            }
                        }
                        if let Some(plan) = self.search(&next, outlets) {
                            return Some(plan);
                        }
                    }
                }
            }
        }
        None
    }
}
impl Player<'_> {
    fn considers_black_lotus(&self, price: u32) -> bool {
        if price != 3 {
            return price > 3;
        }
        let sources = self
            .battlefield
            .iter()
            .filter(|b| {
                self.effective_abilities(&b.card)
                    .chain(
                        b.card
                            .hand_discard_mana
                            .filter(|_| self.mana_ability_allowed(&b.card)),
                    )
                    .any(|a| {
                        (!a.taps || b.can_pay_tap_cost())
                            && a.can_pay_counters(b)
                            && self.has_expendable_fodder(a)
                    })
                    || b.can_pay_tap_cost() && self.effective_mana_filters(&b.card).next().is_some()
            })
            .count()
            + self
                .hand
                .iter()
                .filter(|c| c.hand_exile_mana.is_some())
                .count();
        if sources < 3 {
            return true;
        }
        let (mut expensive, mut cheap) = (0, 0);
        for c in self.deck_cards().filter(|c| !c.is_token && !c.is_land()) {
            let value = c.printed_mana_value();
            expensive += usize::from(value > 5);
            cheap += usize::from(value < 3);
        }
        expensive <= 6 && cheap >= 25
    }
    pub(super) fn plan_sources(
        &self,
        cost: ManaCost,
        extra: u32,
        held: u8,
        prefer_convoke: bool,
        base: &[ManaSource],
        mut limits: Restrictions,
    ) -> Option<PaymentPlan> {
        let surcharge = if !limits.mana_ability && !self.named_costs.is_empty() {
            let source = match limits.ability_source(self) {
                Some(AbilityManaSource::Battlefield(card) | AbilityManaSource::OtherZone(card)) => {
                    Some(card)
                }
                None => None,
            };
            source.map_or(0, |source| self.named_activation_fee(source))
        } else {
            0
        };
        let extra = extra.checked_add(surcharge)?;
        // A named-card surcharge adds generic mana. A printed color requirement still
        // applies to the original pips, while any color can fund the additional fee.
        if surcharge != 0 && limits.spend_only.take().is_some() {
            limits.require_printed_colors = true;
            limits.spend_as_any_type = false;
        }
        let (cost, extra) = limits.battlefield_ability.map_or((cost, extra), |index| {
            self.battlefield[index].adjusted_activation_mana(cost, extra)
        });
        cost.phyrexian_payment(
            if self.life_total_frozen() {
                0
            } else {
                self.life.saturating_sub(limits.reserved_life)
            },
            limits.phyrexian_choice,
            |mana, life| {
                if let Some(spell) = limits.spell.filter(|card| card.prohibits_mana_for_cast) {
                    if limits.tender.is_some_and(|tender| tender.len() != 0) {
                        return None;
                    }
                    let sources: Vec<_> = self
                        .payment_sources(spell.convoke, spell.improvise)
                        .filter(|s| s.convoke.is_some() || s.improvise)
                        .map(|s| ManaSource {
                            mana: 0,
                            taps: false,
                            sacrifices: false,
                            ..s
                        })
                        .filter(|s| limits.allows(*s))
                        .collect();
                    return Some(PaymentPlan {
                        actions: mana.select_with_convoke_priority(&sources, extra, 0, true)?,
                        phyrexian_life_paid: life,
                        ..Default::default()
                    });
                }
                if let Some(tender) = limits.tender {
                    return Some(PaymentPlan {
                        spent_mana: tender.spend(self, mana, extra, limits)?,
                        phyrexian_life_paid: life,
                        tendered: tender.len(),
                        ..Default::default()
                    });
                }
                let pay = |pool: &[PoolMana], channel: i32| {
                    let reserved = limits
                        .reserved_life
                        .saturating_add(i32::try_from(life).ok()?)
                        .saturating_add(channel);
                    self.plan_with_pool(
                        (mana, extra),
                        held,
                        prefer_convoke,
                        base,
                        Restrictions {
                            reserved_life: reserved,
                            ..limits
                        },
                        pool,
                    )
                };
                let mut plan = pay(&self.mana_pool, 0)
                    .or_else(|| self.plan_hand_mana(limits, |pool| pay(pool, 0)))
                    .or_else(|| {
                        self.plan_with_channel(
                            mana.remaining().saturating_add(extra),
                            life,
                            limits,
                            pay,
                        )
                    })?;
                plan.phyrexian_life_paid = life;
                Some(plan)
            },
        )
    }
    fn plan_with_channel(
        &self,
        required: u32,
        phyrexian_life: u32,
        limits: Restrictions,
        pay: impl Fn(&[PoolMana], i32) -> Option<PaymentPlan>,
    ) -> Option<PaymentPlan> {
        let ai_floor = self.channel_life_floor()?;
        if self.life_total_frozen() {
            return None;
        }
        let floor = match limits.ai_channel {
            Some(false) => return None,
            // Spell payment already reserves one life for AI decisions.
            Some(true) => i32::from(ai_floor.saturating_sub(1)),
            None => 0,
        };
        let available = self
            .life
            .saturating_sub(limits.reserved_life)
            .saturating_sub(i32::try_from(phyrexian_life).ok()?)
            .saturating_sub(floor);
        // Colorless mana can pay for filtering into a required color.
        let limit = self.battlefield.iter().fold(required, |total, b| {
            total.saturating_add(
                self.effective_mana_filters(&b.card)
                    .filter(|f| !f.taps() || b.can_pay_tap_cost())
                    .map(|f| b.adjusted_activation_mana(f.fee, 0).0.remaining())
                    .max()
                    .unwrap_or(0),
            )
        });
        let maximum = u32::try_from(available).ok()?.min(limit);
        if maximum == 0 {
            return None;
        }
        let with_life = |n: u32| {
            let activate = |pool: &[PoolMana]| {
                let mut total = pool.to_vec();
                total.extend(std::iter::repeat_n(1 << Color::Colorless as u8, n as usize));
                pay(&total, n as i32)
            };
            let mut plan =
                activate(&self.mana_pool).or_else(|| self.plan_hand_mana(limits, activate))?;
            plan.channel_life = n as i32;
            Some(plan)
        };
        let Some(mut best) = with_life(maximum) else {
            // Channel and a colored mana source can compete for the same life. Buying
            // fewer colorless units can leave just enough to pay for a required color.
            if self
                .battlefield
                .iter()
                .any(|b| self.effective_abilities(&b.card).any(|a| a.life > 0))
            {
                return (1..maximum).find_map(with_life);
            }
            return None;
        };
        let (mut low, mut high) = (1, maximum);
        while low < high {
            let mid = low + (high - low) / 2;
            if let Some(plan) = with_life(mid) {
                high = mid;
                best = plan;
            } else {
                low = mid + 1;
            }
        }
        Some(best)
    }
    fn plan_with_pool(
        &self,
        price: (ManaCost, u32),
        held: u8,
        prefer_convoke: bool,
        base: &[ManaSource],
        limits: Restrictions,
        pool: &[PoolMana],
    ) -> Option<PaymentPlan> {
        let (cost, extra) = price;
        let unreserved;
        let has_reservations = limits.respect_reservations && !self.mana_reservations.is_empty();
        let base = if has_reservations
            || !limits.no_tap.is_empty()
            || !limits.no_sacrifice.is_empty()
        {
            unreserved = base
                .iter()
                .filter_map(|&s| {
                    if !limits.allows(s) {
                        return None;
                    }
                    if has_reservations && self.holds_mana_source(self.battlefield[s.index].id) {
                        (s.convoke.is_some() || s.improvise).then_some(ManaSource { mana: 0, ..s })
                    } else {
                        Some(s)
                    }
                })
                .collect::<Vec<_>>();
            &unreserved[..]
        } else {
            base
        };
        let announced = limits.spell.and(limits.protected_hand_card);
        let mut producers: Vec<_> = self
            .battlefield
            .iter()
            .enumerate()
            .flat_map(|(i, b)| {
                self.planned_abilities(&b.card, announced)
                    .map(move |a| (i, a))
            })
            .collect();
        if limits.respect_reservations
            && producers
                .iter()
                .any(|&(i, _)| self.battlefield[i].card.black_lotus_ai)
            && !self.considers_black_lotus(cost.remaining().saturating_add(extra))
        {
            producers.retain(|&(i, _)| !self.battlefield[i].card.black_lotus_ai);
        }
        let filters: Vec<_> = self
            .battlefield
            .iter()
            .enumerate()
            .flat_map(|(i, b)| self.effective_mana_filters(&b.card).map(move |f| (i, f)))
            .collect();
        let spend_as_any_color = !limits.require_printed_colors
            && (self.lattice_mana
                || limits.battlefield_ability.is_some_and(|source| {
                    self.battlefield[source]
                        .card
                        .gains_opposing_creature_abilities
                })
                || self.battlefield.iter().any(|b| {
                    b.card.spend_as_any_color
                        || limits.creature_activation && b.card.cauldron.convert
                }));
        if producers.is_empty()
            && filters.is_empty()
            && pool.is_empty()
            && self.restricted_mana_pool.is_empty()
            && !limits.spend_as_any_type
            && !spend_as_any_color
            && limits.spend_only.is_none()
        {
            let actions = cost.select_with_convoke_priority(base, extra, held, prefer_convoke)?;
            let mut spent_mana = SpentMana::default();
            for payment in &actions {
                let origin = self
                    .battlefield
                    .get(payment.index)
                    .map_or(0, |source| treasure_origin(&source.card));
                spent_mana.record(PoolMana::from(payment.mana_spent) | origin);
            }
            return Some(PaymentPlan {
                additional_choice: None,
                tendered: 0,
                spent_mana,
                actions,
                limited_grant: None,
                phyrexian_life_paid: 0,
                channel_life: 0,
                source_life: 0,
                source_counters: Vec::new(),
                mana_effects: Vec::new(),
                pool_after: None,
                restricted_after: None,
                hand_exiles: Vec::new(),
                beheld: None,
                land_cost: None,
                discount_sacrifices: Vec::new(),
                delve_exiles: Vec::new(),
            });
        }
        producers.sort_by_key(|&(index, a)| {
            let body = &self.battlefield[index];
            (
                a.sacrifice != SacrificeCost::None
                    || a.sacrifices_source(body, a.available_counters(body)),
                a.life,
                a.counter_cost.map_or(0, |cost| cost.amount),
                a.effect.map_or(0, ManaEffect::life_cost_for_ai),
                std::cmp::Reverse(a.amount),
                a.colors.count_ones(),
            )
        });
        let mut victims = Vec::new();
        let outlets = [SacrificeCost::Creature, SacrificeCost::Artifact]
            .into_iter()
            .filter(|&cost| producers.iter().any(|(_, a)| a.sacrifice == cost));
        if outlets.clone().next().is_some() {
            victims.extend(self.battlefield.iter().enumerate().filter_map(|(i, b)| {
                (outlets.clone().any(|cost| cost.accepts(b))
                    && !limits.no_sacrifice.contains(&i)
                    && limits
                        .max_victim_value
                        .is_none_or(|limit| crate::state_evaluator::sacrifice_value(b) <= limit))
                .then_some(i)
            }));
            victims.sort_by_key(|&i| crate::state_evaluator::sacrifice_value(&self.battlefield[i]));
        }
        let state = State {
            source_life: 0,
            source_counters: Vec::new(),
            mana_effects: Vec::new(),
            flags: self
                .battlefield
                .iter()
                .map(|b| if b.tapped { TAPPED } else { 0 })
                .collect(),
            pool: pool.to_vec(),
            restricted: self.restricted_mana_pool.clone(),
            actions: Vec::new(),
        };
        let demand = cost.color_demand();
        let compare_renewables = (!filters.is_empty()
            || producers
                .iter()
                .any(|(_, a)| a.sacrifice == SacrificeCost::None))
            && (filters.iter().any(|(_, f)| f.sacrifice_source)
                || base.iter().any(|s| s.sacrifices)
                || producers.iter().any(|(_, a)| a.may_sacrifice_source()));
        let mut search = Search {
            player: self,
            filters,
            base,
            producers,
            victims,
            cost,
            extra,
            held,
            prefer_convoke,
            spend_as_any_color,
            renewable_only: compare_renewables,
            limits,
            demand,
            seen: HashSet::new(),
        };
        if compare_renewables {
            if let Some(plan) = search.search(&state, false) {
                return Some(plan);
            }
            search.seen.clear();
            search.renewable_only = false;
        }
        if let Some(plan) = search.search(&state, false) {
            return Some(plan);
        }
        if search.victims.is_empty() {
            return None;
        }
        search.seen.clear();
        search.search(&state, true)
    }
    pub(super) fn pay_source_ability(
        &self,
        source: u64,
        cost: ManaCost,
        extra: u32,
        mut limits: Restrictions,
    ) -> Option<PaymentPlan> {
        let index = self.battlefield.iter().position(|b| b.id == source)?;
        limits.battlefield_ability = Some(index);
        limits.creature_activation = self.battlefield[index].power_toughness().is_some();
        self.pay_ability(cost, extra, limits)
    }

    /// Plan only the generic surcharge on an ability whose printed costs use no mana.
    pub(super) fn pay_activation_surcharge(
        &self,
        index: usize,
        limits: Restrictions,
    ) -> Option<PaymentPlan> {
        let source = self.battlefield.get(index)?;
        if self.named_activation_fee(&source.card) == 0 {
            return Some(Default::default());
        }
        self.pay_source_ability(source.id, ManaCost::ZERO, 0, limits)
    }

    pub(super) fn pay_tap_activation_surcharge(
        &self,
        index: usize,
        life: i32,
    ) -> Option<PaymentPlan> {
        self.pay_activation_surcharge(
            index,
            Restrictions {
                reserved_life: life,
                ..Restrictions::exclude(&[index])
            },
        )
    }
    pub(crate) fn pay_ability(
        &self,
        cost: ManaCost,
        extra: u32,
        limits: Restrictions,
    ) -> Option<PaymentPlan> {
        let units: Vec<_> = self.mana_sources().filter(|s| limits.allows(*s)).collect();
        self.plan_sources(
            cost,
            extra,
            0,
            false,
            &units,
            Restrictions {
                respect_reservations: self.controller == Controller::Ai,
                ..limits
            },
        )
    }
    pub(crate) fn pay_ability_in_color(
        &self,
        source: u64,
        color: Color,
        n: u16,
    ) -> Option<PaymentPlan> {
        self.pay_source_ability(
            source,
            ManaCost::repeated(color, n),
            0,
            Restrictions {
                spend_only: Some(color),
                ..Default::default()
            },
        )
    }
    /// Estimate this turn's available mana the way Forge does, counting each playable
    /// permanent once and including sacrifice outlets only when the AI can spare a victim.
    pub fn available_mana_estimate(&self) -> usize {
        self.mana_estimate(true)
    }
    pub(crate) fn mana_estimate(&self, check_playable: bool) -> usize {
        let mut available = self.mana_pool.len() + self.restricted_mana_pool.len();
        let command_mana = self
            .channel_life_floor()
            .filter(|_| !self.life_total_frozen())
            .map_or(0, |floor| {
                self.life.saturating_sub(i32::from(floor)).max(0) as usize
            });
        available += command_mana;
        let mut has_free_source = command_mana > 0;
        let mut paid_output = 0;
        for b in &self.battlefield {
            let free = self
                .effective_abilities(&b.card)
                .filter(|&a| {
                    (!check_playable || (!a.taps || b.can_pay_tap_cost()) && a.can_pay_counters(b))
                        && self.has_expendable_fodder(a)
                        && (a.tap_helper.is_none()
                            || self.battlefield.iter().any(|other| {
                                (!check_playable || !other.tapped)
                                    && a.accepts_tap_helper(other, other.id == b.id)
                            }))
                        && (!a.sacrifice.chooses_permanent()
                            || self.battlefield.iter().any(|v| a.sacrifice.accepts(v)))
                })
                .map(|a| usize::from(a.amount) + self.bonus_mana(&b.card, a.taps).count())
                .max()
                .unwrap_or(0);
            has_free_source |= free > 0;
            let mut best = free;
            for f in self
                .effective_mana_filters(&b.card)
                .filter(|f| !check_playable || !f.taps() || b.can_pay_tap_cost())
            {
                let amount = if f.storage.is_some() {
                    usize::from(b.storage_counters)
                } else {
                    self.mana_filter_output(f).amount()
                };
                let fee = b.adjusted_activation_mana(f.fee, 0).0.remaining() as usize;
                let net = amount
                    .saturating_add(self.bonus_mana(&b.card, f.taps()).count())
                    .saturating_sub(fee);
                if fee == 0 {
                    has_free_source |= net > 0;
                } else {
                    paid_output += net;
                }
                best = best.max(net);
            }
            available += best;
        }
        if has_free_source {
            available
        } else {
            available.saturating_sub(paid_output)
        }
    }
    /// An upper bound for sizing X. The actual payment solver checks shared victims and colors.
    pub(crate) fn mana_bound(&self, convoke: bool, improvise: bool) -> usize {
        let mut bound = self.mana_pool.len()
            + self.restricted_mana_pool.len()
            + self.payment_sources(convoke, improvise).count();
        if self.channel_life_floor().is_some() && !self.life_total_frozen() {
            bound += self.life.max(0) as usize;
        }
        let mut per_creature = 0;
        let mut per_artifact = 0;
        for b in &self.battlefield {
            bound += self
                .effective_mana_filters(&b.card)
                .filter(|f| !f.taps() || b.can_pay_tap_cost())
                .map(|f| {
                    let amount = if f.storage.is_some() {
                        usize::from(b.storage_counters)
                    } else {
                        self.mana_filter_output(f).amount()
                    };
                    amount + self.bonus_mana(&b.card, f.taps()).count()
                })
                .max()
                .unwrap_or(0);
            for a in self.planned_abilities(&b.card, None) {
                if a.taps && (!b.can_pay_tap_cost()) {
                    continue;
                }
                let bonus = self.bonus_mana(&b.card, a.taps).count();
                let output = usize::from(a.amount) + bonus;
                match a.sacrifice {
                    SacrificeCost::Creature => per_creature = per_creature.max(output),
                    SacrificeCost::Artifact => per_artifact = per_artifact.max(output),
                    _ => {
                        let activations = if a.tap_helper.is_some() && !a.taps {
                            self.battlefield
                                .iter()
                                .filter(|other| a.accepts_tap_helper(other, other.id == b.id))
                                .count()
                        } else {
                            a.activations_with_counters(a.available_counters(b))
                        };
                        bound += usize::from(a.amount) * activations + bonus;
                    }
                }
            }
        }
        if per_creature != 0 || per_artifact != 0 {
            bound += self
                .battlefield
                .iter()
                .map(|b| {
                    let creature = if SacrificeCost::Creature.accepts(b) {
                        per_creature
                    } else {
                        0
                    };
                    let artifact = if SacrificeCost::Artifact.accepts(b) {
                        per_artifact
                    } else {
                        0
                    };
                    creature.max(artifact)
                })
                .sum::<usize>();
        }
        bound
            + self
                .hand
                .iter()
                .filter(|c| c.hand_exile_mana.is_some())
                .count()
    }
    pub(crate) fn max_payable_x(&self, can_pay: impl Fn(u16) -> bool) -> u16 {
        let mut high = self.mana_bound(false, false).min(usize::from(u16::MAX)) as u16;
        let mut low = 0;
        while low < high {
            let mid = low + (high - low).div_ceil(2);
            if can_pay(mid) {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        low
    }
    pub(super) fn can_cast_hand_for_free(&self) -> bool {
        self.battlefield.iter().any(|b| b.card.free_hand_spells)
    }
    pub fn predicts_payment(&self, card: &Card) -> bool {
        let policy = if self.controller == Controller::Human {
            super::PaymentPolicy::HumanEstimate
        } else {
            super::PaymentPolicy::AiOther
        };
        let cost =
            if self.can_cast_hand_for_free() && self.hand.iter().any(|c| std::ptr::eq(c, card)) {
                super::ManaCost::ZERO
            } else {
                card.cost
            };
        self.spell_payment(card, cost, 0, policy, &[], Default::default())
            .is_some()
    }
}
impl Game<'_> {
    fn apply_mana_effect(&mut self, seat: Seat, index: usize, effect: ManaEffect) {
        match effect {
            ManaEffect::RevealArtifactHand { excluded } => {
                let cards: Vec<_> = self.player(seat).artifacts_in_hand(excluded).collect();
                self.reveal_artifacts_for_mana(seat, &cards);
            }
            ManaEffect::DamageController(amount) => {
                let source = super::damage::DamageSource::permanent(
                    seat,
                    &self.player(seat).battlefield[index],
                );
                self.deal_damage(super::Target::Player(seat), amount, true, source);
            }
            ManaEffect::PoisonController(amount) => self.give_poison(seat, amount, true),
            ManaEffect::Exert => self.player_mut(seat).battlefield[index].exert(seat),
            ManaEffect::SkipUntap => {
                self.player_mut(seat).battlefield[index].mana_untap_locks |= 1 << seat as u8;
            }
            ManaEffect::ReturnOnUntap => {
                self.last_effect_timestamp += 1;
                self.player_mut(seat).battlefield[index].mana_untap_return =
                    self.last_effect_timestamp;
            }
            ManaEffect::ChangeLife {
                delta, recipient, ..
            } => match recipient {
                ManaLifeRecipient::Controller => self.change_life_from_ability(seat, delta, seat),
                ManaLifeRecipient::Opponents => self.change_opponents_life(seat, delta),
                ManaLifeRecipient::EachPlayer => {
                    for player in self.playing_seats().collect::<Vec<_>>() {
                        self.change_life_from_ability(player, delta, seat);
                    }
                }
            },
        }
    }

    pub(super) fn spend_mana_sources(&mut self, seat: Seat, plan: PaymentPlan) {
        if !plan.actions.is_empty() || !plan.hand_exiles.is_empty() {
            self.clear_trigger_repeats();
        }
        if plan.source_life > 0 {
            self.change_life(seat, -plan.source_life);
        }
        if plan.channel_life > 0 {
            self.change_life(seat, -plan.channel_life);
        }
        if plan.phyrexian_life_paid > 0 {
            self.change_life(seat, -(plan.phyrexian_life_paid as i32));
        }
        if let Some(host) = plan.limited_grant {
            let turn = self.turn;
            if let Some(body) = self
                .player_mut(host.controller)
                .battlefield
                .iter_mut()
                .find(|b| b.id == host.id)
            {
                body.alternate_mana_turn = Some(turn);
            }
        }
        let mut sacrifices = Vec::new();
        // An announced spell is already absent from hand. Reveal before paying any
        // additional hand costs so cards used for those costs are still available.
        for &(index, effect) in &plan.mana_effects {
            if matches!(effect, ManaEffect::RevealArtifactHand { .. }) {
                self.apply_mana_effect(seat, index, effect);
            }
        }
        for i in plan.hand_exiles.into_iter().rev() {
            self.exile_mana_source_from_hand(seat, i);
        }
        let p = &mut self.players[seat as usize];
        if let Some(pool) = plan.pool_after {
            p.mana_pool = pool;
        }
        if let Some(pool) = plan.restricted_after {
            p.restricted_mana_pool = pool;
        }
        for (index, kind, amount) in plan.source_counters {
            *p.battlefield[index].counter_mut(kind) -= amount;
        }
        for part in plan.actions {
            if part.taps {
                p.battlefield[part.index].set_tapped(true, &mut self.events);
            }
            if part.untaps {
                p.battlefield[part.index].set_tapped(false, &mut self.events);
            }
            if part.sacrifices {
                sacrifices.push(p.battlefield[part.index].id);
            }
        }
        for (index, effect) in plan.mana_effects {
            if !matches!(effect, ManaEffect::RevealArtifactHand { .. }) {
                self.apply_mana_effect(seat, index, effect);
            }
        }
        // Each mana ability sacrifices its permanent separately and in activation order.
        // Death triggers are placed after payment, but they see the board at each sacrifice.
        for id in sacrifices {
            self.sacrifice_permanent_id(seat, id);
        }
        if let Some((destination, ids)) = plan.land_cost {
            let board = &mut self.player_mut(seat).battlefield;
            let moved: Vec<_> = ids
                .into_iter()
                .map(|id| {
                    let i = board
                        .iter()
                        .position(|b| b.id == id)
                        .expect("reserved alternative cost");
                    (seat, board.remove(i))
                })
                .collect();
            self.leave_together(moved, destination);
        }
    }
    /// Commit the printed spell payment without moving the card or resolving its effects.
    pub fn pay_spell_cost(&mut self, seat: Seat, hand_index: usize) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let card = p.hand.get(hand_index).ok_or("missing spell")?;
        let policy = if p.controller == Controller::Ai {
            super::PaymentPolicy::AiOther
        } else {
            super::PaymentPolicy::Player
        };
        let plan = p
            .spell_payment(card, card.cost, 0, policy, &[], Default::default())
            .ok_or("cannot pay spell cost")?;
        self.spend_mana_sources(seat, plan);
        self.check_losses();
        Ok(())
    }
    /// Pay the filter's printed cost and select the whole output at once.
    pub fn activate_mana_filter(
        &mut self,
        seat: Seat,
        source: u64,
        ability: usize,
        colors: &[Color],
    ) -> Result<(), &'static str> {
        let chosen_count = u16::try_from(colors.len()).map_err(|_| "too many mana units")?;
        self.activate_mana_filter_choosing(seat, source, ability, Some(chosen_count), None, |_| {
            colors.iter().map(|&c| 1 << c as u8).collect()
        })
    }

    pub(super) fn activate_filter_with_floating(
        &mut self,
        seat: Seat,
        source: u64,
        ability: usize,
        colors: &[Color],
        remaining_pool: Vec<PoolMana>,
        remaining_restricted: Vec<RestrictedMana>,
    ) -> Result<(), &'static str> {
        let plan = PaymentPlan {
            pool_after: Some(remaining_pool),
            restricted_after: Some(remaining_restricted),
            ..Default::default()
        };
        let chosen_count = u16::try_from(colors.len()).map_err(|_| "too many mana units")?;
        self.activate_mana_filter_choosing(
            seat,
            source,
            ability,
            Some(chosen_count),
            Some(plan),
            |_| colors.iter().map(|&c| 1 << c as u8).collect(),
        )
    }

    fn activate_mana_filter_choosing(
        &mut self,
        seat: Seat,
        source: u64,
        ability: usize,
        chosen_count: Option<u16>,
        payment: Option<PaymentPlan>,
        choose: impl FnOnce(&crate::mana::ManaOutput) -> Vec<u8>,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == source)
            .ok_or("unavailable mana source")?;
        let b = &p.battlefield[i];
        let filter = p
            .effective_mana_filters(&b.card)
            .nth(ability)
            .ok_or("missing mana ability")?;
        if filter.taps() && !b.can_pay_tap_cost()
            || filter.untaps_source && (!b.tapped || !b.can_use_tap_symbol())
            || filter.sacrifice_source && !b.can_be_sacrificed()
        {
            return Err("unavailable mana source");
        }
        let stored = if filter.storage.is_some() {
            chosen_count
                .filter(|&n| n <= b.storage_counters)
                .ok_or("insufficient storage counters")?
        } else {
            0
        };
        let host = [i];
        let plan = payment
            .or_else(|| {
                p.pay_source_ability(
                    source,
                    filter.fee,
                    0,
                    Restrictions {
                        mana_ability: true,
                        no_tap: if filter.taps() || filter.untaps_source {
                            &host
                        } else {
                            &[]
                        },
                        no_sacrifice: &host,
                        reserved_counters: (stored != 0).then_some((
                            i,
                            StatCounter::Storage,
                            stored,
                        )),
                        ..Default::default()
                    },
                )
            })
            .ok_or("cannot pay filter cost")?;
        let survivors = p
            .battlefield
            .iter()
            .enumerate()
            .filter_map(|(index, body)| {
                (!plan.iter().any(|a| a.sacrifices && a.index == index)).then_some(body)
            });
        let sacrifice = filter.sacrifice_source;
        let batch = if filter.storage.is_some() {
            std::borrow::Cow::Owned(filter.storage_output(stored))
        } else {
            filter.output_for(survivors.filter(|body| !sacrifice || body.id != source))
        };
        let output = choose(&batch);
        if !batch.permits(&output) {
            return Err("invalid mana output");
        }
        let provenance = (if b.card.has_type("Snow") { 64 } else { 0 })
            | treasure_origin(&b.card)
            | filter.grant.map_or(0, ManaGrant::provenance);
        let output = output
            .into_iter()
            .map(|color| PoolMana::from(color) | provenance);
        let taps = filter.taps();
        let untaps = filter.untaps_source;
        let exerts = filter.exerts_source;
        let bonus: Vec<_> = p.bonus_mana(&b.card, taps).collect();
        let spending = filter.spending();
        let chosen_type = b.chosen_creature_type();
        self.clear_trigger_repeats();
        if taps {
            self.players[seat as usize].battlefield[i].set_tapped(true, &mut self.events);
        }
        if exerts {
            self.player_mut(seat).battlefield[i].exert(seat);
        }
        self.spend_mana_sources(seat, plan);
        if untaps
            && let Some(body) = self.players[seat as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == source)
        {
            body.untap(&mut self.events);
        }
        if sacrifice {
            self.sacrifice_permanent_id(seat, source);
        }
        let player = self.player_mut(seat);
        if stored != 0 {
            player
                .battlefield
                .iter_mut()
                .find(|b| b.id == source)
                .expect("reserved storage land")
                .storage_counters -= stored;
        }
        if let Some(rule) = spending {
            player
                .restricted_mana_pool
                .extend(output.map(|mana| RestrictedMana {
                    mana,
                    rule,
                    chosen_type,
                }));
        } else {
            player.mana_pool.extend(output);
        }
        player
            .mana_pool
            .extend(bonus.into_iter().map(PoolMana::from));
        self.check_losses();
        Ok(())
    }
    /// Activate with priority. Instant-speed-only mana cannot be activated during a spell payment.
    pub fn activate_hand_discard_mana(
        &mut self,
        seat: Seat,
        source: u64,
        color: Color,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let index = p
            .battlefield
            .iter()
            .position(|b| b.id == source)
            .ok_or("missing mana source")?;
        let card = &p.battlefield[index].card;
        if !p.mana_ability_allowed(card) {
            return Err("unavailable mana source");
        }
        let ability = card
            .hand_discard_mana
            .ok_or("missing hand-discard mana ability")?;
        let bit = 1 << color as u8;
        if ability.colors & bit == 0 {
            return Err("invalid mana color");
        }
        let unit = PoolMana::from(bit)
            | (if card.has_type("Snow") { 64 } else { 0 })
            | treasure_origin(card);
        self.clear_trigger_repeats();
        let body = self.player_mut(seat).battlefield.remove(index);
        self.leave_battlefield(seat, body, super::Destination::Graveyard);
        self.discard_hand(seat);
        self.player_mut(seat)
            .mana_pool
            .extend(std::iter::repeat_n(unit, usize::from(ability.amount)));
        self.check_losses();
        Ok(())
    }

    /// Activate a printed mana ability directly. Mana abilities resolve immediately without the stack.
    pub fn activate_mana(
        &mut self,
        seat: Seat,
        source: u64,
        color: Color,
        sacrifice: Option<u64>,
    ) -> Result<(), &'static str> {
        self.activate_mana_paying(seat, source, color, sacrifice, None)
            .map(|_| ())
    }

    /// Activate a mana ability by tapping a chosen creature.
    pub fn activate_mana_tapping_creature(
        &mut self,
        seat: Seat,
        source: u64,
        color: Color,
        creature: u64,
    ) -> Result<(), &'static str> {
        if !self
            .player(seat)
            .battlefield
            .iter()
            .any(|b| b.id == creature && b.power_toughness().is_some())
        {
            return Err("expected a creature under your control");
        }
        self.activate_mana_tapping_permanent(seat, source, color, creature)
    }

    /// Activate a mana ability by tapping a chosen eligible permanent.
    pub fn activate_mana_tapping_permanent(
        &mut self,
        seat: Seat,
        source: u64,
        color: Color,
        helper: u64,
    ) -> Result<(), &'static str> {
        self.activate_mana_paying(seat, source, color, None, Some(helper))
            .map(|_| ())
    }

    pub(super) fn activate_mana_paying(
        &mut self,
        seat: Seat,
        source: u64,
        color: Color,
        sacrifice: Option<u64>,
        tap_helper: Option<u64>,
    ) -> Result<bool, &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let (i, b) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source)
            .ok_or("missing mana source")?;
        if !p.mana_ability_allowed(&b.card) {
            return Err("unavailable mana source");
        }
        let bit = 1 << color as u8;
        let has_printed_output = p
            .effective_abilities(&b.card)
            .any(|a| a.colors & bit != 0 && a.can_pay_counters(b));
        let helper = tap_helper
            .map(|id| {
                p.battlefield
                    .iter()
                    .position(|other| other.id == id && !other.tapped)
                    .ok_or("expected an untapped permanent under your control")
            })
            .transpose()?;
        if helper.is_none() && sacrifice.is_none() && !has_printed_output {
            let ability = p.effective_mana_filters(&b.card).position(|f| {
                (f.counted.is_some() || f.untaps_source || f.requires_max_speed)
                    && f.output.colors() & bit != 0
            });
            if let Some(ability) = ability {
                return self
                    .activate_mana_filter_choosing(seat, source, ability, None, None, |output| {
                        vec![bit; output.amount()]
                    })
                    .map(|_| false);
            }
        }
        if helper.is_none()
            && b.card.hand_discard_mana.is_some()
            && sacrifice.is_none_or(|s| s == source)
            && !has_printed_output
        {
            return self
                .activate_hand_discard_mana(seat, source, color)
                .map(|_| false);
        }
        let color = 1 << color as u8;
        let chosen = sacrifice.and_then(|id| p.battlefield.iter().position(|b| b.id == id));
        let a = p
            .effective_abilities(&b.card)
            .filter(|a| a.colors & color != 0)
            .filter(|a| a.tap_helper.is_some() == helper.is_some())
            .filter(|a| helper.is_none_or(|j| a.accepts_tap_helper(&p.battlefield[j], j == i)))
            .filter(|a| !a.taps || b.can_pay_tap_cost())
            .filter(|a| p.can_pay_life(i32::from(a.life)))
            .filter(|a| a.can_pay_counters(b))
            .filter(|a| match a.sacrifice {
                SacrificeCost::None => sacrifice.is_none(),
                SacrificeCost::Source => {
                    b.can_be_sacrificed() && sacrifice.is_none_or(|v| v == source)
                }
                cost => chosen.is_some_and(|j| cost.accepts(&p.battlefield[j])),
            })
            .max_by_key(|a| {
                (
                    a.sacrifice == SacrificeCost::None
                        && !a.sacrifices_source(b, a.available_counters(b)),
                    std::cmp::Reverse(a.life),
                    std::cmp::Reverse(a.counter_cost.map_or(0, |cost| cost.amount)),
                    std::cmp::Reverse(a.effect.map_or(0, ManaEffect::life_cost_for_ai)),
                    a.amount,
                )
            })
            .ok_or("unavailable mana ability")?;
        let victim = match (a.sacrifice, sacrifice) {
            (SacrificeCost::None, None) => {
                a.sacrifices_source(b, a.available_counters(b)).then_some(i)
            }
            (SacrificeCost::Source, None) => Some(i),
            (SacrificeCost::Source, Some(id)) if id == source => Some(i),
            (cost, Some(_)) if cost.chooses_permanent() => chosen,
            _ => return Err("invalid mana ability cost"),
        };
        let mana = PoolMana::from(color)
            | (if b.card.has_type("Snow") { 64 } else { 0 })
            | treasure_origin(&b.card)
            | a.grant.map_or(0, ManaGrant::provenance);
        let bonus: Vec<_> = p.bonus_mana(&b.card, a.taps).collect();
        let triggered_mana = !bonus.is_empty();
        let variable_amount = matches!(
            b.card.dynamic_mana,
            Some(crate::mana::DynamicMana::UrzaLands { .. })
        ) && p.effective_mana(&b.card) == Some(a);
        let chosen_type = b.chosen_creature_type();
        let effect = a
            .effect
            .filter(|&effect| p.mana_effect_applies(i, effect, |j| Some(j) != victim));
        self.clear_trigger_repeats();
        if a.life > 0 {
            self.change_life(seat, -i32::from(a.life));
        }
        let p = &mut self.players[seat as usize];
        if let Some(cost) = a.counter_cost {
            *p.battlefield[i].counter_mut(cost.kind) -= cost.amount;
        }
        if a.taps {
            p.battlefield[i].set_tapped(true, &mut self.events);
        }
        if let Some(i) = helper {
            p.battlefield[i].set_tapped(true, &mut self.events);
        }
        if let Some(rule) = a.spending {
            let unit = RestrictedMana {
                mana,
                rule,
                chosen_type,
            };
            p.restricted_mana_pool
                .extend(std::iter::repeat_n(unit, usize::from(a.amount)));
        } else {
            p.mana_pool
                .extend(std::iter::repeat_n(mana, usize::from(a.amount)));
        }
        p.mana_pool.extend(bonus.into_iter().map(PoolMana::from));
        if let Some(effect) = effect {
            self.apply_mana_effect(seat, i, effect);
        }
        if let Some(v) = victim {
            let body = self.player_mut(seat).battlefield.remove(v);
            self.leave_battlefield(seat, body, super::Destination::Graveyard);
        }
        self.check_losses();
        Ok(a.sacrifice == SacrificeCost::None
            && a.life == 0
            && a.counter_cost.is_none()
            && a.effect.is_none()
            && a.tap_helper.is_none()
            && a.taps
            && !triggered_mana
            && !variable_amount)
    }
}

impl Player<'_> {
    fn mana_effect_applies(
        &self,
        source: usize,
        effect: ManaEffect,
        remains: impl Fn(usize) -> bool,
    ) -> bool {
        match effect {
            ManaEffect::ChangeLife {
                condition: ManaLifeCondition::NoCityBlessing,
                ..
            } => !self.has_effect(super::player_effect::PlayerEffect::CityBlessing),
            ManaEffect::ChangeLife {
                condition: ManaLifeCondition::Controls(filter),
                ..
            } => {
                let source = self.battlefield[source].card.game_id;
                self.battlefield.iter().enumerate().any(|(i, body)| {
                    remains(i)
                        && super::validity::controlled_permanent_matches(body, filter, source)
                })
            }
            _ => true,
        }
    }

    pub(super) fn pay_tap_ability(&self, index: usize, mana: ManaCost) -> Option<PaymentPlan> {
        let body = self.battlefield.get(index)?;
        if !body.can_pay_tap_cost() {
            return None;
        }
        self.pay_source_ability(
            body.id,
            mana,
            0,
            Restrictions::exclude(std::slice::from_ref(&index)),
        )
    }
}
