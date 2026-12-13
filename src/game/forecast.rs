//! Forecast abilities use a card in hand during its owner's upkeep.
use super::{Game, ManaCost, Outcome, PaymentPlan, Phase, Restrictions, Seat, StackItem};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Forecast {
    pub mana: ManaCost,
    pub tap_count: u16,
    pub tap_colors: u8,
    pub draws: u16,
    pub each_player: bool,
}

impl Game<'_> {
    pub fn before_own_main(&self, seat: Seat) -> bool {
        self.active == seat
            && matches!(self.phase, Phase::Upkeep | Phase::Draw)
            && self.stack.is_empty()
    }

    fn forecast_payment(
        &self,
        seat: Seat,
        index: usize,
        tapped: &[u64],
    ) -> Option<(Forecast, PaymentPlan)> {
        let p = self.player(seat);
        let host = p
            .hand
            .get(index)
            .filter(|c| self.nonmana_activation_allowed(c))?;
        let rule = *host.forecast.as_deref()?;
        if self.outcome != Outcome::InProgress
            || self.active != seat
            || self.phase != Phase::Upkeep
            || host.forecast_turn == Some(self.turn)
            || tapped.len() != usize::from(rule.tap_count)
        {
            return None;
        }
        let mut indices = Vec::with_capacity(tapped.len());
        for id in tapped {
            let i = p.battlefield.iter().position(|b| {
                b.id == *id
                    && !b.tapped
                    && b.power_toughness().is_some()
                    && b.card.colors & rule.tap_colors != 0
            })?;
            if indices.contains(&i) {
                return None;
            }
            indices.push(i);
        }
        let limits = Restrictions {
            protected_hand_card: Some(index),
            zone_ability: Some(host),
            ..Restrictions::exclude(&indices)
        };
        Some((rule, p.pay_ability(rule.mana, 0, limits)?))
    }

    pub fn activate_forecast(
        &mut self,
        seat: Seat,
        index: usize,
        tapped: &[u64],
    ) -> Result<(), &'static str> {
        let (rule, payment) = self
            .forecast_payment(seat, index, tapped)
            .ok_or("cannot pay for forecast now")?;
        self.stack.activate(
            seat,
            StackItem::Forecast(seat, rule.draws, rule.each_player),
        );
        let index = index - payment.exiles_before(index);
        self.spend_mana_sources(seat, payment);
        let turn = self.turn;
        self.priority_barrier("Information revealed");
        let p = &mut self.players[seat as usize];
        let host = &mut p.hand[index];
        host.forecast_turn = Some(turn);
        host.forecast_revealed = true;
        host.seen_in_hand_by = Some((seat.opponent(), turn));
        for b in &mut p.battlefield {
            if tapped.contains(&b.id) {
                b.set_tapped(true, &mut self.events);
            }
        }
        self.stack_pending_triggers();
        self.check_losses();
        Ok(())
    }

    pub fn preferred_forecast_cost(&self, seat: Seat, index: usize) -> Option<Vec<u64>> {
        let p = self.player(seat);
        let rule = p.hand.get(index)?.forecast.as_deref()?;
        let mut tapped = Vec::new();
        if rule.tap_count > 0 {
            let attackers = crate::duel::predict_attackers(self, seat).ok()?;
            let mut free: Vec<_> = p
                .battlefield
                .iter()
                .enumerate()
                .filter(|(i, b)| {
                    !b.tapped
                        && b.power_toughness().is_some()
                        && b.card.colors & rule.tap_colors != 0
                        && (b.summoning_sick || !attackers.contains(i))
                })
                .collect();
            free.sort_by_key(|(_, b)| {
                (
                    !b.summoning_sick,
                    crate::state_evaluator::sacrifice_value(b),
                )
            });
            tapped.extend(
                free.iter()
                    .take(usize::from(rule.tap_count))
                    .map(|(_, b)| b.id),
            );
        }
        let (_, payment) = self.forecast_payment(seat, index, &tapped)?;
        self.preserves_main_casts(seat, Some(index), |g| g.spend_mana_sources(seat, payment))
            .then_some(tapped)
    }

    pub(crate) fn next_forecast(&self, seat: Seat) -> Option<(usize, Vec<u64>)> {
        self.player(seat)
            .hand
            .iter()
            .enumerate()
            .find_map(|(i, c)| {
                c.forecast.as_ref()?;
                self.preferred_forecast_cost(seat, i).map(|cost| (i, cost))
            })
    }

    pub(super) fn play_forecasts(&mut self) -> Result<(), &'static str> {
        let seat = self.active;
        while self.outcome == Outcome::InProgress && self.before_own_main(seat) {
            let next = self.next_forecast(seat);
            let Some((index, costs)) = next else {
                break;
            };
            self.activate_forecast(seat, index, &costs)?;
            self.resolve_with_responses()?;
        }
        Ok(())
    }
}
