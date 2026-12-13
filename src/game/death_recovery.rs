//! Death triggers that choose a card in a graveyard after simultaneous zone changes.
use super::{
    Destination, Game, Seat, StackItem, cauldron::GraveyardCard, graveyard_recovery::Filter,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SelfReturn {
    pub(crate) only_owned: bool,
    pub(crate) creature: bool,
    pub(crate) optional: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MoveTo {
    Zone(Destination),
    Battlefield,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rule<'a> {
    pub(crate) filters: Arc<[Filter<'a>]>,
    pub(crate) to: MoveTo,
    pub(crate) optional: bool,
    pub(crate) optional_target: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    pub controller: Seat,
    pub source: Option<GraveyardCard>,
    pub cause_mana_value: Option<u32>,
    pub rule: Arc<Rule<'a>>,
    pub target: Option<GraveyardCard>,
}

impl Pending<'_> {
    fn accepts(&self, c: &super::Card, t: GraveyardCard) -> bool {
        self.rule.filters.iter().any(|f| {
            f.accepts(c, t.owner, self.controller)
                && (!f.other || Some(t) != self.source)
                && (!f.below_trigger_mana_value
                    || self
                        .cause_mana_value
                        .is_some_and(|value| c.printed_mana_value() < value))
        })
    }

    fn index(&self, g: &Game, t: GraveyardCard) -> Option<usize> {
        g.player(t.owner)
            .graveyard
            .iter()
            .position(|c| c.graveyard_id == Some(t.id) && self.accepts(c, t))
    }

    pub(super) fn announce(&mut self, g: &Game) -> bool {
        let mut best = None;
        for owner in g.seat_order_from(self.controller) {
            for c in &g.player(owner).graveyard {
                let Some(id) = c.graveyard_id else {
                    continue;
                };
                let t = GraveyardCard { owner, id };
                if self.accepts(c, t) {
                    let value = crate::state_evaluator::deploy_value(c);
                    let helpful = (owner == self.controller)
                        != (self.rule.to == MoveTo::Zone(Destination::Exile));
                    let score = (helpful, if helpful { value } else { -value });
                    if best.is_none_or(|(old, _)| score > old) {
                        best = Some((score, t));
                    }
                }
            }
        }
        self.target = best.map(|(_, t)| t);
        self.target.is_some() || self.rule.optional_target
    }
}

impl Game<'_> {
    pub fn choose_death_recovery_target(
        &mut self,
        target: Option<GraveyardCard>,
    ) -> Result<(), &'static str> {
        self.choose_triggered_recovery_target(target)
    }

    pub fn choose_triggered_recovery_target(
        &mut self,
        target: Option<GraveyardCard>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::TriggeredRecovery(p)) = self.stack.last() else {
            return Err("expected targeted graveyard recovery");
        };
        if !target.map_or(p.rule.optional_target, |t| p.index(self, t).is_some()) {
            return Err("invalid death recovery target");
        }
        if let Some(StackItem::TriggeredRecovery(p)) = self.stack.last_mut() {
            p.target = target;
        }
        Ok(())
    }

    /// Leave the dying permanent in its owner’s graveyard when its own return is optional.
    pub fn decline_self_return(&mut self) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::ReturnDyingCard(_, true)))
            || self.outcome != super::Outcome::InProgress
        {
            return Err("expected optional return to hand");
        }
        self.stack.pop();
        self.check_losses();
        Ok(())
    }

    /// Keep a targeted card in its graveyard when the printed trigger says “may”.
    pub fn decline_death_recovery(&mut self) -> Result<(), &'static str> {
        self.decline_triggered_recovery()
    }

    pub fn decline_triggered_recovery(&mut self) -> Result<(), &'static str> {
        if !matches!(self.stack.last(),Some(StackItem::TriggeredRecovery(p)) if p.rule.optional) {
            return Err("expected optional graveyard recovery on death");
        }
        self.stack.pop();
        self.check_losses();
        Ok(())
    }

    pub(super) fn finish_triggered_recovery(&mut self, pending: Pending) {
        let Some(target) = pending.target else {
            return;
        };
        let Some(i) = pending.index(self, target) else {
            return;
        };
        match pending.rule.to {
            MoveTo::Zone(to) => {
                let c = self.player_mut(target.owner).graveyard.remove(i);
                self.move_card(target.owner, c, to);
            }
            MoveTo::Battlefield => {
                let card = &self.player(target.owner).graveyard[i];
                if self.can_enter_attached(target.owner, card) {
                    self.return_from_graveyard(target.owner, target.id, false);
                }
            }
        }
    }
}
