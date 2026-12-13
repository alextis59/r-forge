//! Abilities that target players directly.
use super::{Game, ManaCost, Outcome, PaymentPlan, Restrictions, Seat, StackItem, control::Visit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    LoseLife(u16),
    Discard(u16),
    Blight(u16),
    Mill(u16),
    MillUntilCreature,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ability {
    pub mana: ManaCost,
    pub effect: Effect,
    pub own_turn: bool,
    pub opponent_only: bool,
    pub blight_cost: Option<(u16, u16)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastMill {
    pub color: u8,
    pub mana: ManaCost,
    pub cards: u16,
    pub own_casts: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RepeatMill {
    actor: Seat,
    source: Visit,
    target: Seat,
    x: u16,
}

impl Game<'_> {
    fn player_ability_payment(
        &self,
        seat: Seat,
        source: u64,
        target: Seat,
        x: u16,
    ) -> Option<(Ability, PaymentPlan)> {
        let p = self.player(seat);
        let (index, host) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))?;
        let ability = *host.card.player_ability.as_deref()?;
        if self.outcome != Outcome::InProgress
            || (ability.mana.x_symbols > 0) != (x > 0)
            || ability.blight_cost.is_none() && !host.can_pay_tap_cost()
            || ability.own_turn && self.active != seat
            || ability.opponent_only && self.allied(seat, target)
            || self.player_result(target) != Some(super::PlayerResult::Playing)
            || self.player(target).protected_until_next_turn
        {
            return None;
        }
        if let Some((life, _)) = ability.blight_cost {
            return (self.main_with_priority()
                && p.can_pay_life(i32::from(life))
                && self
                    .player(seat)
                    .battlefield
                    .iter()
                    .any(|b| self.blightable_creature(seat, b.id).is_some()))
            .then_some((ability, PaymentPlan::default()));
        }
        let variable_cost = u32::from(x) * u32::from(ability.mana.x_symbols);
        let payment = p.pay_source_ability(
            source,
            ability.mana,
            variable_cost,
            Restrictions::exclude(&[index]),
        )?;
        Some((ability, payment))
    }
    pub fn player_ability_target(&self, seat: Seat, source: u64) -> Option<Seat> {
        let host = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == source)?;
        let ability = host.card.player_ability.as_deref()?;
        let target = match ability.effect {
            Effect::Mill(cards) if self.end_step_before_untap(seat) => {
                self.preferred_mill_target(seat, cards)?
            }
            Effect::Mill(_) | Effect::MillUntilCreature => return None,
            _ => seat.opponent(),
        };
        let (ability, payment) = self.player_ability_payment(seat, source, target, 0)?;
        if let Some((life, _)) = ability.blight_cost {
            let Effect::Blight(amount) = ability.effect else {
                return None;
            };
            return (self.blight_choice(target, amount, true).is_some()
                && (self.player(seat).life - i32::from(life) >= 4 || self.loss_prevented(seat)))
            .then_some(target);
        }
        if !self.approves_ability_payment(seat, &host.card, &payment) {
            return None;
        }
        self.preserves_main_casts(seat, None, |g| {
            g.player_mut(seat)
                .battlefield
                .iter_mut()
                .find(|b| b.id == source)
                .unwrap()
                .tapped = true;
            g.spend_mana_sources(seat, payment);
        })
        .then_some(target)
    }
    pub(crate) fn player_ability_plays(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (u64, Seat)> + '_ {
        self.player(seat).battlefield.iter().filter_map(move |b| {
            let ability = b.card.player_ability.as_ref()?;
            let target = self.player_ability_target(seat, b.id)?;
            if matches!(ability.effect, Effect::Discard(_)) && self.player(target).hand.is_empty() {
                return None;
            }
            Some((b.id, target))
        })
    }

    pub(crate) fn variable_mill_plays(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (u64, Seat, u16)> + '_ {
        let p = self.player(seat);
        p.battlefield.iter().filter_map(move |b| {
            if !self.end_step_before_untap(seat)
                || !matches!(
                    b.card.player_ability.as_deref()?.effect,
                    Effect::MillUntilCreature
                )
            {
                return None;
            }
            let target = self.preferred_mill_target(seat, 1)?;
            let x =
                p.max_payable_x(|x| self.player_ability_payment(seat, b.id, target, x).is_some());
            (x > 0).then_some((b.id, target, x))
        })
    }

    pub(crate) fn end_step_mill(&self, seat: Seat) -> Option<(u64, Seat)> {
        if !self.end_step_before_untap(seat) {
            return None;
        }
        self.player(seat).battlefield.iter().find_map(|b| {
            if !matches!(b.card.player_ability.as_deref()?.effect, Effect::Mill(_)) {
                return None;
            }
            Some((b.id, self.player_ability_target(seat, b.id)?))
        })
    }
    pub fn activate_player_ability(
        &mut self,
        seat: Seat,
        source: u64,
        target: Seat,
    ) -> Result<(), &'static str> {
        self.pay_player_ability(seat, source, target, None, 0)
    }

    pub fn activate_player_ability_with_x(
        &mut self,
        seat: Seat,
        source: u64,
        target: Seat,
        x: u16,
    ) -> Result<(), &'static str> {
        if x == 0 {
            return Err("X must be positive");
        }
        self.pay_player_ability(seat, source, target, None, x)
    }

    /// The caster chooses the recipient of the cost counters, including the ability source.
    pub fn activate_player_ability_blighting(
        &mut self,
        seat: Seat,
        source: u64,
        target: Seat,
        creature: u64,
    ) -> Result<(), &'static str> {
        self.pay_player_ability(seat, source, target, Some(creature), 0)
    }

    fn pay_player_ability(
        &mut self,
        seat: Seat,
        source: u64,
        target: Seat,
        chosen: Option<u64>,
        x: u16,
    ) -> Result<(), &'static str> {
        let (ability, payment) = self
            .player_ability_payment(seat, source, target, x)
            .ok_or("cannot pay or target player")?;
        let item = if ability.effect == Effect::MillUntilCreature {
            let host = self
                .nonmana_source(seat, source)
                .and_then(Visit::of)
                .ok_or("missing ability source")?;
            StackItem::RepeatMill(RepeatMill {
                actor: seat,
                source: host,
                target,
                x,
            })
        } else {
            StackItem::PlayerAbility(target, ability.effect)
        };
        if let Some((life, amount)) = ability.blight_cost {
            let id = chosen
                .or_else(|| self.blight_choice(seat, amount, false))
                .ok_or("no creature to blight")?;
            self.blightable_creature(seat, id)
                .ok_or("illegal creature for blight payment")?;
            self.change_life(seat, -i32::from(life));
            self.place_blight_cost(seat, id, amount);
        } else {
            if chosen.is_some() {
                return Err("ability has no blight cost");
            }
            self.players[seat as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == source)
                .unwrap()
                .set_tapped(true, &mut self.events);
            self.spend_mana_sources(seat, payment);
        }
        self.stack.activate(seat, item);
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }
    fn blight_choice(&self, seat: Seat, amount: u16, prefer_undying: bool) -> Option<u64> {
        self.player(seat)
            .battlefield
            .iter()
            .filter(|b| self.blightable_creature(seat, b.id).is_some())
            .min_by_key(|b| {
                let undying = prefer_undying
                    && b.has_undying()
                    && b.plus_one_counters <= amount
                    && b.power_toughness()
                        .is_some_and(|(_, t)| i32::from(t) > i32::from(amount));
                (
                    !undying,
                    crate::state_evaluator::creature(b).unwrap_or_default(),
                )
            })
            .map(|b| b.id)
    }

    /// Blight targets the player; that player chooses a creature only at resolution.
    pub fn resolve_player_blight(&mut self, id: u64) -> Result<(), &'static str> {
        let Some(StackItem::PlayerAbility(target, Effect::Blight(_))) = self.stack.last() else {
            return Err("expected player blight");
        };
        self.blightable_creature(*target, id)
            .ok_or("invalid blight recipient")?;
        self.resolve_top_choices(super::ResolutionChoice::BlightRecipient(id), None)
    }
    pub(super) fn resolve_player_ability(
        &mut self,
        target: Seat,
        effect: Effect,
        choices: Option<&[usize]>,
    ) -> Result<(), &'static str> {
        if self.player_result(target) != Some(super::PlayerResult::Playing)
            || self.player(target).protected_until_next_turn
        {
            return Ok(());
        }
        match effect {
            Effect::Blight(n) => {
                if let Some(id) = self.blight_choice(target, n, true) {
                    self.apply_stat_counters(target, id, super::StatCounter::Minus, n);
                }
            }
            Effect::LoseLife(n) => self.change_life(target, -i32::from(n)),
            Effect::Mill(n) => self.mill(target, usize::from(n)),
            Effect::MillUntilCreature => return Err("repeated mill needs a source and X"),
            Effect::Discard(amount) => {
                let count = usize::from(amount).min(self.player(target).hand.len());
                if let Some(chosen) = choices {
                    self.discard_cards(target, count, chosen)?;
                } else {
                    let chosen = self.choose_discards(target, count);
                    self.discard_cards(target, count, &chosen)?;
                }
            }
        }
        self.stack_pending_triggers();
        Ok(())
    }

    pub(super) fn resolve_repeated_mill(&mut self, pending: RepeatMill) {
        let RepeatMill {
            actor,
            source,
            target,
            mut x,
        } = pending;
        if self.player_result(target) != Some(super::PlayerResult::Playing)
            || self.player(target).protected_until_next_turn
        {
            return;
        }
        self.priority_barrier("Cards milled");
        // Forge bounds repeat effects that may recycle a card with a library replacement.
        let attempts = self.player(target).library.len() + 2;
        for _ in 0..attempts {
            let Some(card) = self.player_mut(target).library.pop() else {
                break;
            };
            let Some(location) =
                self.library_to_graveyard(target, card, super::LibraryGraveyardAction::Mill)
            else {
                continue;
            };
            if location.owner != target {
                continue;
            }
            if self
                .player(target)
                .graveyard
                .last()
                .is_some_and(|c| c.has_type("Creature"))
            {
                if let Some(host) = source.find(self).filter(|r| r.controller == actor) {
                    self.sacrifice_permanent_id(actor, host.id);
                }
                self.return_graveyard_card(actor, location, false);
                break;
            }
            x -= 1;
            if x == 0 {
                break;
            }
        }
        self.refresh_defined_stats();
    }

    fn preferred_mill_target(&self, seat: Seat, cards: u16) -> Option<Seat> {
        self.opponents(seat)
            .filter(|&s| {
                let p = self.player(s);
                !p.protected_until_next_turn && !p.library.is_empty()
            })
            .min_by_key(|&s| self.player(s).library.len() > usize::from(cards))
    }

    pub fn resolve_cast_mill(&mut self, choice: Option<Seat>) -> Result<(), &'static str> {
        let Some(StackItem::CastMill(seat, rule)) = self.stack.last() else {
            return Err("expected a paid mill trigger");
        };
        if let Some(target) = choice {
            if self.player_result(target) != Some(super::PlayerResult::Playing)
                || self.player(target).protected_until_next_turn
            {
                return Err("illegal mill recipient");
            }
            self.player(*seat)
                .pay_ability(rule.mana, 0, Default::default())
                .ok_or("cannot pay to mill")?;
        }
        self.resolve_top_choices(super::ResolutionChoice::MillTarget(choice), None)
    }

    pub(super) fn resolve_paid_mill(
        &mut self,
        seat: Seat,
        rule: CastMill,
        selection: super::ResolutionChoice,
    ) {
        let target = match selection {
            super::ResolutionChoice::MillTarget(target) => target,
            _ => self.preferred_mill_target(seat, rule.cards),
        };
        if let Some(target) = target
            && let Some(payment) = self
                .player(seat)
                .pay_ability(rule.mana, 0, Default::default())
        {
            self.spend_mana_sources(seat, payment);
            self.mill(target, usize::from(rule.cards));
        }
    }
}
