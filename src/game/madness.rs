//! A discarded madness card enters exile. Its triggered ability offers a new cast at resolution.
use super::{
    Card, CastCosts, CastFrom, Destination, Effect, Game, ManaCost, Outcome, Phase, Player, Seat,
    StackItem, Target,
    commander::{ExileCast, ExilePermission},
};
use crate::mana::Color;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DiscardPump {
    Boost {
        power: u16,
        toughness: u16,
        color_choice: bool,
    },
    Switch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outlet {
    Permanent(u64),
    Hand(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutletDecision {
    AnotherTime,
    WillPlay { discard: usize },
    NoPreference,
}

impl Card<'_> {
    fn discards_for_madness(&self) -> bool {
        self.opening
            .board_roles
            .is_some_and(|r| r.madness == crate::deck_plan::board::Role::Enabler)
            || self.discard_pump.is_some()
            || self
                .spell
                .iter()
                .any(|e| matches!(e, Effect::DiscardChosen(_)))
    }
    fn madness_value(&self) -> i64 {
        crate::state_evaluator::creature_score(self, None)
            .unwrap_or_else(|| 100 + 20 * i64::from(self.printed_mana_value()))
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MadnessPlan<'a> {
    pub payoffs: std::collections::BTreeSet<&'a str>,
    pub outlets: std::collections::BTreeSet<&'a str>,
    pub payoff_copies: usize,
    pub outlet_copies: usize,
    spell_copies: usize,
}

impl<'a> MadnessPlan<'a> {
    pub(super) fn record(&mut self, card: &Card<'a>) {
        if card.is_token || card.is_land() || card.has_type("Land") {
            return;
        }
        self.spell_copies += 1;
        if card.madness_cost.is_some() {
            self.payoffs.insert(card.name);
            self.payoff_copies += 1;
        } else if card.discards_for_madness() {
            self.outlets.insert(card.name);
            self.outlet_copies += 1;
        }
    }
    pub(super) fn from_cards<'c>(cards: impl Iterator<Item = &'c Card<'a>>) -> Self
    where
        'a: 'c,
    {
        let mut plan = Self::default();
        for c in cards {
            plan.record(c);
        }
        plan
    }
    pub fn active(&self) -> bool {
        self.spell_copies >= 12 && self.payoff_copies >= 3 && self.outlet_copies >= 3
    }

    fn outlet_available(&self, p: &Player) -> bool {
        p.hand
            .iter()
            .chain(p.battlefield.iter().map(|b| &b.card))
            .any(|c| self.outlets.contains(c.name))
    }

    fn ready(&self, p: &Player) -> bool {
        self.outlet_available(p)
            && p.hand
                .iter()
                .filter_map(|c| c.madness_cost)
                .map(|m| m.remaining())
                .min()
                .is_some_and(|n| p.mana_estimate(true) > n as usize)
    }

    pub(crate) fn progress(&self, p: &Player) -> i64 {
        let weight = if self.ready(p) {
            45
        } else if self.outlet_available(p) {
            25
        } else {
            12
        };
        p.hand
            .iter()
            .filter(|c| c.madness_cost.is_some())
            .map(|c| {
                let value = crate::state_evaluator::creature_score(c, None)
                    .unwrap_or_else(|| 50 + 30 * i64::from(c.printed_mana_value()));
                value * weight / 100
            })
            .sum::<i64>()
            .min(250)
    }
    pub fn scan<'c>(cards: impl Iterator<Item = &'c Card<'a>>) -> Option<Self>
    where
        'a: 'c,
    {
        let plan = Self::from_cards(cards);
        plan.active().then_some(plan)
    }
    /// Indices refer to the presented cards, preserving their order on equal scores.
    pub fn tutor_picks<'c, 'b: 'c>(
        &self,
        player: &Player,
        cards: impl Iterator<Item = &'c Card<'b>>,
        count: usize,
    ) -> Option<Vec<usize>> {
        let atog = &player.deck_plan.engines.atog;
        let madness = self.selected(player);
        if count == 0 || !madness && atog.strength == 0 {
            return None;
        }
        let held = player
            .hand
            .iter()
            .chain(player.battlefield.iter().map(|b| &b.card));
        let lands = held.clone().filter(|c| c.is_land()).count();
        let has_outlet = held.clone().any(|c| self.outlets.contains(c.name));
        let has_payoff = player.hand.iter().any(|c| c.madness_cost.is_some());
        let has_atog = atog.strength > 0 && held.clone().any(|c| atog.payoff(c.name));
        let mut ranked: Vec<_> = cards
            .enumerate()
            .filter_map(|(i, c)| {
                let score = if c.is_land() {
                    if lands >= 4 {
                        return None;
                    }
                    45
                } else {
                    let mut base = if madness && c.madness_cost.is_some() {
                        70 + 50 * i64::from(has_outlet && !has_payoff) - 30 * i64::from(has_payoff)
                    } else if madness && c.discards_for_madness() {
                        70 + 60 * i64::from(!has_outlet && has_payoff) - 25 * i64::from(has_outlet)
                    } else {
                        0
                    };
                    if atog.strength > 0 {
                        if atog.payoff(c.name) {
                            base += if has_atog { 20 } else { 90 };
                        } else if c.has_type("Instant") || c.has_type("Sorcery") {
                            base += 25;
                        }
                    }
                    if base == 0 {
                        return None;
                    }
                    let creature = crate::state_evaluator::creature_score(c, None).unwrap_or(0);
                    (base - 60 * i64::from(player.hand.iter().any(|card| card.name == c.name))
                        + (creature / 20).min(20))
                    .max(1)
                };
                Some((i, c.name, score))
            })
            .collect();
        if ranked.len() < count {
            return None;
        }
        ranked.sort_by_key(|&(_, _, score)| std::cmp::Reverse(score));
        let mut names = std::collections::BTreeSet::new();
        let mut picks: Vec<_> = ranked
            .iter()
            .filter(|&&(_, name, _)| names.insert(name))
            .take(count)
            .map(|&(i, _, _)| i)
            .collect();
        for (i, _, _) in ranked {
            if picks.len() == count {
                break;
            }
            if !picks.contains(&i) {
                picks.push(i);
            }
        }
        Some(picks)
    }

    pub fn score(&self) -> usize {
        25 + 6 * self.payoff_copies.min(8) + 5 * self.outlet_copies.min(8)
    }

    fn selected(&self, p: &Player) -> bool {
        self.active()
            && p.deck_plan.enabled
            && (p.deck_plan.combos.len() < 3 || p.deck_plan.engines.madness.strength > 0)
    }
}

impl<'a> Game<'a> {
    pub fn madness_plan(&self, seat: Seat) -> Option<&MadnessPlan<'a>> {
        let plan = self.madness_decks[seat as usize].as_ref();
        plan.selected(self.player(seat)).then_some(plan)
    }

    pub fn madness_tutor_picks<'b, 'c: 'b>(
        &self,
        seat: Seat,
        cards: impl Iterator<Item = &'b Card<'c>>,
        count: usize,
    ) -> Option<Vec<usize>> {
        self.madness_decks[seat as usize].tutor_picks(self.player(seat), cards, count)
    }

    pub fn madness_fuel_first(&self, seat: Seat) -> bool {
        if seat != self.active || self.phase != Phase::Main2 {
            return false;
        }
        let p = self.player(seat);
        self.madness_plan(seat).is_some_and(|plan| plan.ready(p))
    }

    pub fn preferred_madness_discards(&self, seat: Seat, count: usize) -> Option<Vec<usize>> {
        let p = self.player(seat);
        if count == 0
            || !p.hand.iter().any(|c| c.madness_cost.is_some())
            || self.madness_plan(seat).is_none()
        {
            return None;
        }
        let mut candidates = self.castable_madness(seat, ManaCost::ZERO, None);
        if candidates.len() < count {
            return None;
        }
        candidates.sort_by_key(|&i| std::cmp::Reverse(p.hand[i].madness_value()));
        candidates.truncate(count);
        Some(candidates)
    }

    /// The outlet and madness spell share a mana budget. Target discovery reads the current stack.
    fn castable_madness(
        &self,
        seat: Seat,
        outlet_cost: ManaCost,
        exclude_hand: Option<usize>,
    ) -> Vec<usize> {
        let p = self.player(seat);
        p.hand
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let cost = outlet_cost.combined(c.madness_cost?)?;
                if Some(i) == exclude_hand
                    || !self.permits_spell(
                        seat,
                        c,
                        super::cast_restriction::CastZone::ResolvingExile,
                    )
                    || self.exile_target(seat, c).is_none()
                {
                    return None;
                }
                p.plan_spell_payment(c, cost, 0).map(|_| i)
            })
            .collect()
    }

    fn outlet_details(
        &self,
        seat: Seat,
        outlet: Outlet,
    ) -> Option<(bool, ManaCost, Option<usize>)> {
        let player = self.player(seat);
        match outlet {
            Outlet::Permanent(id) => player
                .battlefield
                .iter()
                .find(|b| {
                    b.id == id
                        && self.nonmana_activation_allowed(&b.card)
                        && b.card.discard_pump.is_some()
                })
                .map(|_| (true, ManaCost::ZERO, None)),
            Outlet::Hand(i) => {
                let c = player.hand.get(i)?;
                (c.spell
                    .iter()
                    .any(|e| matches!(e, Effect::DiscardChosen(_)))
                    && self.valid_target(seat, c, Target::None))
                .then_some((
                    c.has_type("Instant") || self.spell_has_flash(seat, c),
                    c.cost,
                    Some(i),
                ))
            }
        }
    }

    pub fn madness_options(&self, seat: Seat, outlet: Outlet) -> Vec<usize> {
        self.outlet_details(seat, outlet)
            .map(|(_, cost, skip)| self.castable_madness(seat, cost, skip))
            .unwrap_or_default()
    }

    /// Discards which make this outlet a fuel play at the current priority window.
    pub fn outlet_fuel_discards(&self, seat: Seat, outlet: Outlet) -> Vec<usize> {
        if self.madness_plan(seat).is_some() && self.madness_window(seat, outlet) {
            self.madness_options(seat, outlet)
        } else {
            Vec::new()
        }
    }

    pub fn madness_window(&self, seat: Seat, outlet: Outlet) -> bool {
        self.stack.is_empty()
            && self
                .outlet_details(seat, outlet)
                .is_some_and(|(instant, _, _)| {
                    if self.active == seat {
                        self.phase == Phase::Main2 && !instant
                    } else {
                        self.phase == Phase::End && instant
                    }
                })
    }

    pub fn outlet_must_wait(&self, seat: Seat, outlet: Option<Outlet>) -> bool {
        let Some(outlet) = outlet else { return false };
        !self.madness_window(seat, outlet)
            && !self.madness_options(seat, outlet).is_empty()
            && self.madness_plan(seat).is_some()
    }

    /// The controller checks this before ordinary cast ranking and before committing an activation.
    pub fn outlet_decision(&self, seat: Seat, outlet: Outlet) -> OutletDecision {
        if self.player(seat).deck_plan.enabled && self.outlet_must_wait(seat, Some(outlet)) {
            return OutletDecision::AnotherTime;
        }
        self.sure_madness_play(seat, [outlet])
            .map_or(OutletDecision::NoPreference, |(_, discard)| {
                OutletDecision::WillPlay { discard }
            })
    }

    pub fn accepts_outlet_discard_cost(&self, seat: Seat, outlet: Outlet) -> bool {
        let Outlet::Permanent(id) = outlet else {
            return true;
        };
        let p = self.player(seat);
        if !p
            .battlefield
            .iter()
            .any(|b| b.id == id && b.card.discard_pump.is_some())
        {
            return true;
        }
        if p.hand.len() > 7 {
            return true;
        }
        if !self.madness_options(seat, outlet).is_empty() {
            return self.madness_plan(seat).is_none() || self.madness_window(seat, outlet);
        }
        p.hand.iter().any(|c| {
            c.script
                .lines()
                .take_while(|l| *l != "ALTERNATE")
                .any(|l| l.starts_with("SVar:DiscardMe:"))
        })
    }

    pub fn sure_madness_play(
        &self,
        seat: Seat,
        candidates: impl IntoIterator<Item = Outlet>,
    ) -> Option<(Outlet, usize)> {
        let p = self.player(seat);
        if self.outcome != Outcome::InProgress
            || !p.deck_plan.enabled
            || !p.hand.iter().any(|c| c.madness_cost.is_some())
            || self.madness_plan(seat).is_none()
        {
            return None;
        }
        let mut best = None;
        for outlet in candidates {
            if !self.accepts_outlet_discard_cost(seat, outlet)
                || matches!(outlet,Outlet::Hand(i) if self.payment_for_cast(seat,CastFrom::Hand(i),Target::None,CastCosts::default()).is_err())
            {
                continue;
            }
            for i in self.outlet_fuel_discards(seat, outlet) {
                let score = p.hand[i].madness_value();
                if best.is_none_or(|(_, _, v)| score > v) {
                    best = Some((outlet, i, score));
                }
            }
        }
        best.map(|(outlet, i, _)| (outlet, i))
    }

    pub fn choose_madness_play(&self, seat: Seat) -> Option<(Outlet, usize)> {
        let p = self.player(seat);
        self.sure_madness_play(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.discard_pump.is_some())
                .map(|b| Outlet::Permanent(b.id))
                .chain((0..p.hand.len()).map(Outlet::Hand)),
        )
    }
    pub(super) fn move_discarded_card(&mut self, seat: Seat, card: Card<'a>) {
        let player = self.player_mut(seat);
        player.discards_this_turn = player.discards_this_turn.saturating_add(1);
        if card.madness_cost.is_none() {
            self.send_to_graveyard(seat, card);
            return;
        }
        let id = self.player(seat).next_exile;
        self.move_card(seat, card, Destination::Exile);
        if self
            .player(seat)
            .exile
            .iter()
            .any(|c| c.exile_id == Some(id))
        {
            self.pending_triggers[seat as usize].push(StackItem::Madness(seat, id));
        }
    }

    fn cast_discarded(
        &mut self,
        seat: Seat,
        id: u64,
        target: Option<Target>,
        division: Option<&[(Target, u16)]>,
    ) -> Result<(), &'static str> {
        let from = CastFrom::EffectExile(ExileCast {
            id,
            owner: None,
            permission: ExilePermission::Madness,
        });
        if from.card(self.player(seat)).is_none() {
            return Ok(());
        }
        if let Some(target) = target {
            self.commit_cast(
                seat,
                from,
                target,
                CastCosts {
                    division,
                    ..Default::default()
                },
                |_, _| {},
            )?;
        } else {
            let p = self.player_mut(seat);
            let index = p
                .exile
                .iter()
                .position(|c| c.exile_id == Some(id))
                .expect("checked exiled card");
            let card = p.exile.remove(index);
            self.move_card(seat, card, Destination::Graveyard);
        }
        Ok(())
    }

    pub fn madness_cast_target(&self, seat: Seat, id: u64) -> Option<Target> {
        let from = CastFrom::EffectExile(ExileCast {
            id,
            owner: None,
            permission: ExilePermission::Madness,
        });
        let card = from.card(self.player(seat))?;
        let target = self.exile_target(seat, card)?;
        self.payment_for_cast(seat, from, target, CastCosts::default())
            .ok()?;
        Some(target)
    }

    pub(super) fn finish_madness(&mut self, seat: Seat, id: u64) -> Result<(), &'static str> {
        let target = self.madness_cast_target(seat, id);
        self.cast_discarded(seat, id, target, None)
    }

    /// Pass None to put the remembered card into its owner's graveyard.
    pub fn resolve_madness(&mut self, target: Option<Target>) -> Result<(), &'static str> {
        self.resolve_madness_choice(target, None)
    }
    pub fn resolve_madness_dividing_damage(
        &mut self,
        shares: &[(Target, u16)],
    ) -> Result<(), &'static str> {
        self.resolve_madness_choice(
            Some(shares.first().map_or(Target::None, |s| s.0)),
            Some(shares),
        )
    }
    fn resolve_madness_choice(
        &mut self,
        target: Option<Target>,
        division: Option<&[(Target, u16)]>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::Madness(seat, id)) = self.stack.last() else {
            return Err("expected a madness trigger");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let mut copy = self.clone();
        copy.stack.pop();
        copy.cast_discarded(seat, id, target, division)?;
        copy.check_losses();
        self.commit_game_copy(copy);
        Ok(())
    }

    pub fn activate_discard_pump(
        &mut self,
        seat: Seat,
        id: u64,
        discard: usize,
        color: Color,
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        if self.outcome != Outcome::InProgress || discard >= p.hand.len() {
            return Err("discard unavailable");
        }
        let (index, ability) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == id && self.nonmana_activation_allowed(&b.card))
            .and_then(|(index, b)| b.card.discard_pump.map(|ability| (index, ability)))
            .ok_or("missing discard ability")?;
        if matches!(
            ability,
            DiscardPump::Boost {
                color_choice: true,
                ..
            }
        ) && color == Color::Colorless
        {
            return Err("choose one of the five colors");
        }
        let payment = p
            .pay_activation_surcharge(
                index,
                super::Restrictions {
                    protected_hand_card: Some(discard),
                    ..Default::default()
                },
            )
            .ok_or("cannot pay discard pump surcharge")?;
        let discard = discard - payment.exiles_before(discard);
        self.spend_mana_sources(seat, payment);
        self.stack
            .activate(seat, StackItem::DiscardPump(seat, id, ability, color));
        let card = self.player_mut(seat).hand.remove(discard);
        self.discard_one(seat, card);
        self.check_losses();
        Ok(())
    }

    /// Choose Wild Mongrel's color when its ability resolves, after players have responded.
    pub fn resolve_discard_pump_color(&mut self, color: Color) -> Result<(), &'static str> {
        if color == Color::Colorless {
            return Err("choose one of the five colors");
        }
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let Some(StackItem::DiscardPump(
            _,
            _,
            DiscardPump::Boost {
                color_choice: true, ..
            },
            choice,
        )) = self.stack.last_mut()
        else {
            return Err("expected a discard ability that chooses a color");
        };
        *choice = color;
        self.resolve_top()
    }

    pub(super) fn resolve_discard_pump(
        &mut self,
        seat: Seat,
        id: u64,
        ability: DiscardPump,
        color: Color,
    ) {
        let changes_color = matches!(
            ability,
            DiscardPump::Boost {
                color_choice: true,
                ..
            }
        );
        let stamp = if changes_color {
            self.next_effect_timestamp()
        } else {
            0
        };
        let Some(body) = self.players[seat as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == id)
        else {
            return;
        };
        match ability {
            DiscardPump::Boost {
                power,
                toughness,
                color_choice,
            } => {
                body.until_end_power = body.until_end_power.saturating_add(i32::from(power));
                body.until_end_toughness = body
                    .until_end_toughness
                    .saturating_add(i32::from(toughness));
                if color_choice {
                    body.temporary_color = Some((stamp, 1 << color as u8));
                    body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                }
            }
            DiscardPump::Switch => body.switched_power_toughness = !body.switched_power_toughness,
        }
    }
}
