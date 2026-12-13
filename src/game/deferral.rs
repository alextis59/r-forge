//! Foretell and plot move a card out of the hand as a special action and allow a later cast.
use super::{
    Card, CastFrom, Destination, Game, ManaCost, Outcome, PaymentPlan, Phase, Restrictions, Seat,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Deferral {
    Foretell(ManaCost),
    Plot(ManaCost),
}

impl Deferral {
    pub(super) fn cast_cost(self) -> ManaCost {
        match self {
            Self::Foretell(cost) => cost,
            Self::Plot(_) => ManaCost::ZERO,
        }
    }
    fn payment(self) -> (ManaCost, u32) {
        match self {
            Self::Foretell(_) => (ManaCost::ZERO, 2),
            Self::Plot(cost) => (cost, 0),
        }
    }
}

impl Card<'_> {
    pub fn is_foretold(&self) -> bool {
        self.deferred_on_turn.is_some()
            && matches!(self.deferral.as_deref(), Some(Deferral::Foretell(_)))
    }
    pub fn deferral_saving(&self) -> u32 {
        let mana_value = self.printed_mana_value();
        if let Some(rule) = self.deferral.as_deref() {
            return mana_value.saturating_sub(rule.cast_cost().remaining());
        }
        self.suspend.map_or(0, |(turns, _)| {
            mana_value.saturating_sub(u32::from(turns) * 15 / 20)
        })
    }
}

impl<'a> Game<'a> {
    fn deferral_payment(&self, seat: Seat, index: usize) -> Option<PaymentPlan> {
        if self.active != seat || self.outcome != Outcome::InProgress {
            return None;
        }
        let p = self.player(seat);
        let card = p.hand.get(index)?;
        let rule = card.deferral.as_deref()?;
        if matches!(rule, Deferral::Plot(_)) && !self.main_with_priority() {
            return None;
        }
        let (mut cost, extra) = rule.payment();
        if matches!(rule, Deferral::Plot(_)) {
            for modifier in &p.applicable_spell_costs {
                if modifier.spells == super::spell_cost::Spells::Plotting
                    && let super::spell_cost::Amount::Fixed(n) = modifier.amount
                {
                    cost.reduce_generic(n);
                }
            }
        }
        p.pay_ability(
            cost,
            extra,
            Restrictions {
                protected_hand_card: Some(index),
                ..Default::default()
            },
        )
    }

    /// The card leaves the hand immediately. Special actions never go on the stack.
    pub fn defer_card(&mut self, seat: Seat, index: usize) -> Result<(), &'static str> {
        let payment = self
            .deferral_payment(seat, index)
            .ok_or("cannot defer this card now")?;
        let index = index - payment.exiles_before(index);
        self.spend_mana_sources(seat, payment);
        let card = self.player_mut(seat).hand.remove(index);
        self.move_card(seat, card, Destination::Exile);
        let turn = self.turn;
        let exiled = self.player_mut(seat).exile.last_mut().unwrap();
        exiled.deferred_on_turn = Some(turn);
        exiled.face_down = exiled.is_foretold();
        self.stack_pending_triggers();
        self.check_losses();
        Ok(())
    }

    /// A foretold card is visible to its owner and a heisted card to the player who heisted it.
    pub fn visible_exile(
        &self,
        owner: Seat,
        viewer: Seat,
    ) -> impl Iterator<Item = Option<&Card<'a>>> {
        self.player(owner).exile.iter().map(move |c| {
            let visible = !c.face_down
                || if let Some(link) = c.draw_exile_link {
                    link.visible_to(viewer)
                } else {
                    c.exile_cast_by.unwrap_or(owner) == viewer
                };
            visible.then_some(c)
        })
    }

    pub fn discovers_deferral(&self, seat: Seat, index: usize) -> bool {
        if self.active != seat || !matches!(self.phase, Phase::Main2 | Phase::End) {
            return false;
        }
        let p = self.player(seat);
        let Some(card) = p.hand.get(index) else {
            return false;
        };
        if card.is_land() || card.deferral_saving() == 0 {
            return false;
        }
        let payment = if card.deferral.is_some() {
            self.deferral_payment(seat, index)
        } else {
            self.suspend_payment(seat, index)
        };
        let Some(plan) = payment else {
            return false;
        };
        self.preserves_main_casts(seat, Some(index), |game| {
            game.spend_mana_sources(seat, plan)
        })
    }

    /// Deferred casts available to this player from their exile zone after the turn of exile.
    /// Timing, targets and costs are checked when announcing a particular spell.
    pub fn deferred_sources(&self, seat: Seat) -> impl Iterator<Item = CastFrom> + '_ {
        self.player(seat)
            .exile
            .iter()
            .filter(move |c| {
                c.owner.is_none_or(|owner| owner == seat)
                    && c.deferred_on_turn.is_some_and(|turn| turn < self.turn)
            })
            .filter_map(|c| c.exile_id.map(CastFrom::Deferred))
    }
}
