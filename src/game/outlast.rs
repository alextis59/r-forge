//! Outlast's tap and mana costs are paid on activation. Its activation triggers resolve first.
use super::{Game, Outcome, PaymentPlan, Phase, Seat, StackItem, TokenEffect};

impl<'a> Game<'a> {
    fn outlast_payment(&self, seat: Seat, source: u64) -> Option<(usize, PaymentPlan)> {
        if self.outcome != Outcome::InProgress
            || self.active != seat
            || !matches!(self.phase, Phase::Main1 | Phase::Main2)
            || self.stack_size() != 0
        {
            return None;
        }
        let p = self.player(seat);
        let (i, body) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))?;
        let cost = body.card.outlast_cost.as_deref()?;
        let payment = p.pay_tap_ability(i, *cost)?;
        Some((i, payment))
    }
    pub fn activate_outlast(&mut self, seat: Seat, source: u64) -> Result<(), &'static str> {
        let (i, payment) = self
            .outlast_payment(seat, source)
            .ok_or("cannot activate outlast")?;
        let body = &mut self.players[seat as usize].battlefield[i];
        let trigger = body.card.outlast_token;
        let edition = body.card.edition;
        body.set_tapped(true, &mut self.events);
        self.stack
            .activate(seat, StackItem::PutPlusCounters(seat, source, 1));
        self.spend_mana_sources(seat, payment);
        self.trigger_outlast_token(seat, edition, trigger);
        self.stack_pending_triggers();
        Ok(())
    }

    pub(super) fn trigger_outlast_token(
        &mut self,
        seat: Seat,
        edition: &'a str,
        trigger: Option<TokenEffect<'a>>,
    ) {
        if let Some(effect) = trigger {
            self.pending_triggers[seat as usize].push(StackItem::Tokens(seat, edition, effect, 0));
        }
    }
    pub(crate) fn outlast_plays(&self, seat: Seat) -> impl Iterator<Item = u64> + '_ {
        self.player(seat).battlefield.iter().filter_map(move |b| {
            b.card.outlast_cost.as_ref()?;
            let (_, payment) = self.outlast_payment(seat, b.id)?;
            self.approves_ability_payment(seat, &b.card, &payment)
                .then_some(b.id)
        })
    }
}
