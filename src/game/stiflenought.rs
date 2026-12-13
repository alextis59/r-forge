use super::{Card, CastFrom, Destination, Effect, EntryAction, Game, Outcome, Seat, StackItem};
use crate::opening_hand::StifleRole;

impl Card<'_> {
    fn stifle_piece(&self) -> bool {
        self.opening.stifle_role == StifleRole::AbilityCounter
            && self
                .spell
                .iter()
                .any(|e| matches!(e, Effect::Counter(rule) if rule.targets.triggered))
    }
}

impl Game<'_> {
    pub fn holds_stifle(&self, seat: Seat, card: &Card) -> bool {
        card.stifle_piece()
            && self
                .player(seat)
                .hand
                .iter()
                .any(|c| c.opening.stifle_role == StifleRole::SacrificeOnEntry)
    }
    pub fn ready_stiflenought(&self, seat: Seat, source: CastFrom) -> bool {
        let CastFrom::Hand(i) = source else {
            return false;
        };
        let p = self.player(seat);
        let Some(card) = p.hand.get(i) else {
            return false;
        };
        card.opening.stifle_role == StifleRole::SacrificeOnEntry
            && self.active == seat
            && self.outcome == Outcome::InProgress
            && self.main_with_priority()
            && self.permits_spell(seat, card, source)
            && p.hand.iter().filter(|c| c.stifle_piece()).any(|stifle| {
                card.cost
                    .combined(stifle.cost)
                    .is_some_and(|cost| p.pay_ability(cost, 0, Default::default()).is_some())
            })
    }
    pub fn sure_stiflenought(
        &self,
        seat: Seat,
        candidates: impl IntoIterator<Item = CastFrom>,
    ) -> Option<CastFrom> {
        candidates
            .into_iter()
            .find(|&source| self.ready_stiflenought(seat, source))
    }
    pub(super) fn sacrifice_power_choice(&self, seat: Seat, source: u64, minimum: u16) -> Vec<u64> {
        if !self.player(seat).battlefield.iter().any(|b| b.id == source) {
            return Vec::new();
        }
        let mut others: Vec<_> = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.id != source && b.can_be_sacrificed())
            .filter_map(|b| {
                b.power_toughness()
                    .filter(|&(power, _)| power > 0)
                    .map(|(power, _)| (crate::state_evaluator::sacrifice_value(b), power, b.id))
            })
            .collect();
        others.sort_by_key(|&(value, power, _)| (value, std::cmp::Reverse(power)));
        let mut total = 0u32;
        let mut chosen = Vec::new();
        for (_, power, id) in others {
            chosen.push(id);
            total += u32::from(power);
            if total >= u32::from(minimum) {
                return chosen;
            }
        }
        Vec::new()
    }
    /// The player selects distinct creatures at resolution. An insufficient total sacrifices the entering creature.
    pub fn resolve_sacrifice_for_power(&mut self, ids: &[u64]) -> Result<(), &'static str> {
        let Some(StackItem::Entry {
            controller,
            entering,
            trigger,
            ..
        }) = self.stack.last()
        else {
            return Err("expected a sacrifice trigger");
        };
        let EntryAction::SacrificeUnlessPower(minimum) = trigger.action else {
            return Err("expected a sacrifice trigger");
        };
        let (seat, source) = (*controller, *entering);
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if ids.iter().enumerate().any(|(i, id)| {
            ids[..i].contains(id)
                || !self
                    .player(seat)
                    .battlefield
                    .iter()
                    .any(|b| b.id == *id && b.power_toughness().is_some() && b.can_be_sacrificed())
        }) {
            return Err("choose distinct creatures you control");
        }
        self.stack.pop();
        self.sacrifice_for_power(seat, source, minimum, ids);
        self.check_losses();
        Ok(())
    }
    pub(super) fn sacrifice_for_power(
        &mut self,
        seat: Seat,
        source: u64,
        minimum: u16,
        ids: &[u64],
    ) {
        let total: u32 = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| ids.contains(&b.id) && b.can_be_sacrificed())
            .filter_map(|b| b.power_toughness())
            .map(|(power, _)| u32::from(power))
            .sum();
        let victims = if total >= u32::from(minimum) {
            ids
        } else {
            std::slice::from_ref(&source)
        };
        let mut removed = Vec::new();
        for &id in victims {
            let board = &mut self.player_mut(seat).battlefield;
            if let Some(i) = board
                .iter()
                .position(|b| b.id == id && b.can_be_sacrificed())
            {
                removed.push((seat, board.remove(i)));
            }
        }
        self.leave_together(removed, Destination::Graveyard);
    }
}
