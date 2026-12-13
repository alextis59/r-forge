//! Cast permissions created by cascade and the last suspend counter.
use super::{
    Card, CastCosts, CastFrom, Destination, Game, Outcome, PaymentPlan, Restrictions, Seat,
    StackItem, Target, commander::ExileCast,
};

impl Card<'_> {
    pub fn is_suspended(&self) -> bool {
        self.exile_id.is_some()
            && (self.suspend.is_some() || self.gained_suspend)
            && self.time_counters > 0
    }
}

impl Game<'_> {
    pub(super) fn suspend_from_graveyard(
        &mut self,
        card: super::cauldron::GraveyardCard,
        time: u16,
    ) {
        let owner = card.owner;
        let p = self.player_mut(owner);
        let Some(index) = p
            .graveyard
            .iter()
            .position(|c| c.graveyard_id == Some(card.id))
        else {
            return;
        };
        let card = p.graveyard.remove(index);
        self.move_card(owner, card, Destination::Exile);
        if let Some(exiled) = self.player_mut(owner).exile.last_mut() {
            exiled.gained_suspend = true;
            exiled.time_counters = time;
        }
    }
    pub(crate) fn suspend_payment(&self, seat: Seat, index: usize) -> Option<PaymentPlan> {
        let p = self.player(seat);
        let card = p.hand.get(index)?;
        let (_, cost) = card.suspend?;
        if self.outcome != Outcome::InProgress
            || !self.permits_spell(seat, card, CastFrom::Hand(index))
            || ((!self.main_with_priority() || self.active != seat)
                && !self.spell_has_flash(seat, card)
                && !card.has_type("Instant"))
        {
            return None;
        }
        p.pay_ability(
            cost,
            0,
            Restrictions {
                protected_hand_card: Some(index),
                ..Default::default()
            },
        )
    }

    /// Suspending a card is a special action. It does not add a spell or an activated ability to the stack.
    pub fn suspend(&mut self, seat: Seat, index: usize) -> Result<(), &'static str> {
        let payment = self
            .suspend_payment(seat, index)
            .ok_or("cannot suspend this card now")?;
        let index = index - payment.exiles_before(index);
        self.spend_mana_sources(seat, payment);
        let card = self.player_mut(seat).hand.remove(index);
        let (count, _) = card.suspend.expect("validated suspend cost");
        self.move_card(seat, card, Destination::Exile);
        self.player_mut(seat)
            .exile
            .last_mut()
            .unwrap()
            .time_counters = count;
        self.check_losses();
        Ok(())
    }
    pub(super) fn remove_suspend_counter(&mut self, seat: Seat, id: u64) {
        if let Some(card) = self
            .player_mut(seat)
            .exile
            .iter_mut()
            .find(|c| c.exile_id == Some(id) && c.is_suspended())
        {
            card.time_counters -= 1;
            if card.time_counters == 0 {
                self.pending_triggers[seat as usize].push(StackItem::SuspendCast(seat, id));
            }
        }
    }
    pub(crate) fn exile_target(&self, seat: Seat, card: &Card) -> Option<Target> {
        if card.spell.contains(&super::Effect::ControlNextTurn) {
            return self
                .opponents(seat)
                .map(Target::Player)
                .find(|&target| self.valid_target(seat, card, target));
        }
        if let Some(rule) = card.named_group() {
            return rule
                .preferred_target(self, seat, card, |_| true)
                .map(|(_, target)| target);
        }
        if let Some(rule) = card.return_to_hand_rule() {
            return rule.choose(self, seat);
        }
        if card.gift_recipient_rule().is_some() {
            return self.gift_target(seat, card);
        }
        if card.bounce_exact_x().is_some()
            || card.converge_removal()
            || card.spell.contains(&super::Effect::AirbendNonland)
        {
            return self.permanent_removal_target(seat, card, None);
        }
        if card.spell.contains(&super::Effect::WarpPermanent)
            && let Some(t) = self.permanent_removal_target(seat, card, None)
        {
            return Some(t);
        }
        if let Some(rule) = card.control_spell() {
            return rule.ai_target(self, seat, card);
        }
        if card.destruction_types().is_some() {
            return self
                .opponents(seat)
                .flat_map(|controller| {
                    self.player(controller)
                        .battlefield
                        .iter()
                        .filter_map(move |b| {
                            let target = Target::Creature {
                                controller,
                                id: b.id,
                            };
                            (self.valid_target(seat, card, target) && !b.has_indestructible())
                                .then(|| (crate::state_evaluator::sacrifice_value(b), target))
                        })
                })
                .max_by_key(|(score, _)| *score)
                .map(|(_, target)| target);
        }
        if card.spell.iter().any(|e| {
            matches!(
                e,
                super::Effect::CreatureDealsPowerToOthers { .. }
                    | super::Effect::CreatureBrawlsWithAllies
            )
        }) {
            return self.choose_ignition_target(seat, card);
        }
        if card.aura.is_some() {
            if let Some(player) = self.choose_enchanted_player(seat, card, true) {
                return Some(Target::Player(player));
            }
            if let Some(host) = self.choose_graveyard_attachment(seat, card, true) {
                return Some(host.target());
            }
            return self
                .choose_enchanted(seat, card, true)
                .map(|r| Target::Creature {
                    controller: r.controller,
                    id: r.id,
                });
        }
        if card.spell.contains(&super::Effect::DrawForDiscards(
            super::DrawForDiscards::TargetOpponent,
        )) {
            return self.opponent_discard_draw_target(seat, card);
        }
        if card.spell.iter().any(|e| e.target_draw().is_some()) {
            return Some(Target::Player(seat));
        }
        if card.reveal_discard().is_some()
            && let Some(target) = self.reveal_discard_target(seat, card)
        {
            return Some(target);
        }
        if let Some(rule) = card.reanimation()
            && let Some(target) = rule.choose(self, seat)
        {
            return Some(target);
        }
        if (card.divided_damage().is_some() || card.spell.contains(&super::Effect::EvenlyDividedX))
            && let Some(target) = self
                .opponents(seat)
                .map(Target::Player)
                .find(|&target| self.valid_target(seat, card, target))
        {
            return Some(target);
        }
        if let Some(spec) = card.choice_spec() {
            return spec
                .playable(self, seat, card.colors, card.x_paid)
                .then_some(Target::None);
        } else if self.valid_target(seat, card, Target::None) {
            return Some(Target::None);
        }
        let friendly = card.spell.iter().any(|e| {
            matches!(
                e,
                super::Effect::PumpCreature(..)
                    | super::Effect::GrantFlying
                    | super::Effect::GrantDoubleStrike
                    | super::Effect::PlaceCounters(super::StatCounter::Plus, _)
                    | super::Effect::PlaceRuleCounters(super::rule_counters::Kind::Shield, _)
                    | super::Effect::GrantHexproof { .. }
                    | super::Effect::GrantShroud
            )
        });
        let sides = friendly
            .then_some(seat)
            .into_iter()
            .chain(self.opponents(seat))
            .chain((!friendly).then_some(seat))
            .chain(
                self.playing_seats()
                    .filter(|&s| s != seat && self.allied(s, seat)),
            );
        for side in sides {
            let p = self.player(side);
            let targets = std::iter::once(Target::Player(side))
                .chain(
                    self.stack
                        .targets()
                        .rev()
                        .filter(|(owner, _)| *owner == side)
                        .map(|(_, t)| t),
                )
                .chain(
                    p.battlefield
                        .iter()
                        .filter(|b| card.prefers_ai_target(b, self.revolt(seat)))
                        .map(|b| Target::Creature {
                            controller: side,
                            id: b.id,
                        }),
                )
                .chain(p.graveyard.iter().filter_map(|c| {
                    Some(Target::Graveyard {
                        owner: side,
                        first: c.graveyard_id?,
                        second: None,
                    })
                }));
            if let Some(target) = targets
                .into_iter()
                .find(|&t| self.valid_target(seat, card, t))
            {
                return Some(target);
            }
        }
        None
    }
    pub(super) fn check_exile_target(
        &self,
        seat: Seat,
        card: &Card,
        target: Target,
    ) -> Result<(), &'static str> {
        if target != Target::None
            && self.valid_target(seat, card, Target::None)
            && card.reanimation().is_none()
            && card.divided_damage().is_none()
            && !card.spell.contains(&super::Effect::EvenlyDividedX)
        {
            return Err("this spell has no targets");
        }
        Ok(())
    }

    pub(super) fn cast_exiled(
        &mut self,
        seat: Seat,
        id: u64,
        suspend: bool,
        choice: Option<Option<Target>>,
    ) -> Result<(), &'static str> {
        let from = CastFrom::EffectExile(ExileCast {
            id,
            owner: None,
            permission: if suspend {
                super::commander::ExilePermission::Suspend
            } else {
                super::commander::ExilePermission::Free
            },
        });
        let Some(card) = from.card(self.player(seat)) else {
            return Ok(());
        };
        let target = choice.unwrap_or_else(|| self.exile_target(seat, card));
        if let Some(target) = target {
            self.check_exile_target(seat, card, target)?;
            if choice.is_none()
                && card
                    .spell
                    .iter()
                    .any(|e| matches!(e, super::Effect::EachDraws(_) | super::Effect::EachDrawsX))
                && self.free_cast_decision(seat, from, target, false, true)
                    == super::FreeCastDecision::RejectedBySimulation
            {
                return Ok(());
            }
            let result = self.commit_cast(seat, from, target, CastCosts::default(), |_, _| {});
            if choice.is_some() {
                result?;
            }
        }
        Ok(())
    }
    pub(super) fn cascade(
        &mut self,
        seat: Seat,
        limit: u32,
        choice: Option<Option<Target>>,
    ) -> Result<(), &'static str> {
        let first = self.player(seat).next_exile;
        let mut hit = None;
        while let Some(card) = self.player_mut(seat).library.pop() {
            let matches = !card.is_land() && card.printed_mana_value() < limit;
            let id = self.player(seat).next_exile;
            self.move_card(seat, card, Destination::Exile);
            if matches {
                hit = Some(id);
                break;
            }
        }
        let revealed = first..self.player(seat).next_exile;
        if let Some(id) = hit {
            self.cast_exiled(seat, id, false, choice)?;
        }
        let mut bottom: Vec<_> = self
            .player_mut(seat)
            .exile
            .extract_if(.., |c| c.exile_id.is_some_and(|id| revealed.contains(&id)))
            .collect();
        self.rng.shuffle(&mut bottom);
        for card in bottom {
            self.move_card(seat, card, Destination::Library(-1));
        }
        Ok(())
    }

    /// Choose whether to cast the card as the cascade or suspend trigger resolves.
    pub fn resolve_exile_cast(&mut self, target: Option<Target>) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if !matches!(
            self.stack.last(),
            Some(StackItem::SuspendCast(..) | StackItem::Cascade(..))
        ) {
            return Err("expected a suspend cast or cascade trigger");
        }
        // An invalid explicit target leaves the stack, hidden library order and random state intact.
        let mut next = self.clone();
        match next.stack.pop().unwrap() {
            StackItem::SuspendCast(seat, id) => next.cast_exiled(seat, id, true, Some(target))?,
            StackItem::Cascade(seat, value) => next.cascade(seat, value, Some(target))?,
            _ => unreachable!(),
        }
        next.check_losses();
        self.commit_game_copy(next);
        Ok(())
    }
}
