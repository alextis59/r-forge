//! Dig until a land is revealed and choose whether a library-out deck can afford to mill itself.
use super::{Card, Destination, Game, Outcome, Player, Restrictions, Seat, StackItem};
use crate::ai_lists::AiLists;
use std::collections::BTreeSet;

fn role(card: &Card, key: &str) -> bool {
    AiLists::bundled().has(key, Some(card.name))
}
fn recursion(card: &Card) -> bool {
    role(card, "LIBRARY_OUT_RECURSION")
}
fn reanimation_in_hand(p: &Player) -> bool {
    p.hand
        .iter()
        .any(|c| recursion(c) || role(c, "REANIMATION_SPELL"))
}
fn creatures(p: &Player) -> usize {
    p.battlefield
        .iter()
        .filter(|b| b.power_toughness().is_some())
        .count()
}
fn enters_from_mill(c: &Card) -> bool {
    c.returns_when_milled
        || (c.has_type("Creature")
            && c.script
                .lines()
                .take_while(|&line| line != "ALTERNATE")
                .filter_map(|line| line.strip_prefix("T:"))
                .any(|t| {
                    let has = |value| t.split('|').any(|v| v.trim() == value);
                    has("Origin$ Library") && has("Destination$ Graveyard")
                }))
}
#[derive(PartialEq, Clone, Debug, Default)]
pub struct LibraryOutPlan {
    winners: BTreeSet<String>,
    pub strength: u16,
}
impl LibraryOutPlan {
    pub fn detect<'c, 'a: 'c>(cards: impl IntoIterator<Item = &'c Card<'a>>) -> Self {
        let mut winners = BTreeSet::new();
        let mut payoffs = 0usize;
        let mut outlets = 0usize;
        let mut spells = 0usize;
        for c in cards.into_iter().filter(|c| !c.is_token && !c.is_land()) {
            spells += 1;
            if role(c, "LIBRARY_OUT_PAYOFF") {
                payoffs += 1;
                winners.insert(c.name.to_owned());
            } else if role(c, "SELF_MILL_OUTLET") {
                outlets += 1;
            }
        }
        if spells < 12 || payoffs == 0 || outlets < 4 {
            return Self::default();
        }
        Self {
            winners,
            strength: (25 + 4 * outlets.min(8) + 10 * payoffs.min(3)) as u16,
        }
    }
    pub fn active(&self) -> bool {
        self.strength != 0
    }
    fn winner(&self, c: &Card) -> bool {
        self.winners.contains(c.name)
    }
    pub fn safe_to_mill(&self, p: &Player, extra_creatures: usize) -> bool {
        if !self.active()
            || p.hand.iter().any(|c| self.winner(c))
            || p.battlefield.iter().any(|b| self.winner(&b.card))
        {
            return true;
        }
        if !p.graveyard.iter().chain(&p.library).any(|c| self.winner(c)) {
            return false;
        }
        reanimation_in_hand(p)
            || (p.graveyard.iter().chain(&p.library).any(recursion)
                && creatures(p)
                    + extra_creatures
                    + p.library.iter().filter(|c| enters_from_mill(c)).count()
                    >= 3)
    }
    pub fn score(&self, p: &Player) -> i32 {
        if !self.active() {
            return 0;
        }
        let reachable = p.hand.iter().any(|c| self.winner(c))
            || (p.graveyard.iter().any(|c| self.winner(c))
                && (reanimation_in_hand(p)
                    || (p.graveyard.iter().any(recursion) && creatures(p) >= 3)));
        let n = p.library.len();
        if !reachable {
            return if n <= 6 { -200 } else { 0 };
        }
        if n <= 2 {
            500
        } else {
            (25usize.saturating_sub(n) * 12).min(300) as i32
        }
    }
    fn payable_winner(&self, p: &Player, play: &Card, extra_creatures: usize) -> bool {
        let mut winners = p
            .hand
            .iter()
            .filter(|c| {
                !std::ptr::eq(*c, play)
                    && matches!(c.name, "Thassa's Oracle" | "Jace, Wielder of Mysteries")
            })
            .peekable();
        if winners.peek().is_none() {
            return true;
        }
        winners.any(|c| {
            play.cost
                .combined(c.cost)
                .is_some_and(|cost| p.plan_spell_payment(play, cost, 0).is_some())
        }) || (p.graveyard.iter().any(recursion) && creatures(p) + extra_creatures >= 3)
    }
}
impl<'a> Game<'a> {
    pub fn library_out_plan(&self, seat: Seat) -> &LibraryOutPlan {
        &self.library_out_decks[seat as usize]
    }
    pub fn mill_outlet_target(&self, seat: Seat, card: &Card) -> Seat {
        let plan = self.library_out_plan(seat);
        if plan.active()
            && role(card, "SELF_MILL_OUTLET")
            && plan.safe_to_mill(self.player(seat), 0)
        {
            seat
        } else {
            seat.opponent()
        }
    }
    /// A creature spell has no player target; the Spy chooses its target when its entry trigger goes on the stack.
    pub fn mill_outlet_problem(
        &self,
        seat: Seat,
        card: &Card,
        casting: bool,
        aim: Option<Seat>,
    ) -> Option<&'static str> {
        let plan = self.library_out_plan(seat);
        if !plan.active() || !role(card, "SELF_MILL_OUTLET") {
            return None;
        }
        let p = self.player(seat);
        if casting
            && card.has_type("Creature")
            && (!plan.safe_to_mill(p, 1) || !plan.payable_winner(p, card, 1))
            || aim == Some(seat) && !plan.safe_to_mill(p, 0)
        {
            Some("self-mill-no-winner")
        } else {
            None
        }
    }
    pub(super) fn mill_through_land(&mut self, seat: Seat) {
        let library = &self.player(seat).library;
        let count = library
            .iter()
            .rev()
            .position(|c| c.is_land())
            .map_or(library.len(), |i| i + 1);
        self.mill(seat, count);
    }
    /// Choose the player targeted while putting newly created DigUntil entry triggers on the stack.
    pub fn resolve_top_choosing_mill_targets(
        &mut self,
        mut choose: impl FnMut(Seat) -> Seat,
    ) -> Result<(), &'static str> {
        let previous = self.stack.len().checked_sub(1).ok_or("stack empty")?;
        self.resolve_top()?;
        for item in self.stack.iter_mut().skip(previous) {
            if let StackItem::MillToLand { controller, target } = item {
                *target = choose(*controller);
            }
        }
        Ok(())
    }
    pub fn top_mill_target(&self) -> Option<Seat> {
        match self.stack.last()? {
            StackItem::MillToLand { target, .. } => Some(*target),
            StackItem::AttackMill { target, .. } => Some(*target),
            _ => None,
        }
    }
    /// Set the target as the attack trigger goes on the stack, before passing priority.
    pub fn choose_attack_mill_target(
        &mut self,
        source: u64,
        chosen: Seat,
    ) -> Result<(), &'static str> {
        if self.player(chosen).protected_until_next_turn {
            return Err("illegal mill target");
        }
        let item = self
            .stack
            .iter_mut()
            .find(|item| matches!(item, StackItem::AttackMill{source: id,..} if *id == source));
        if let Some(StackItem::AttackMill { target, .. }) = item {
            *target = chosen;
            Ok(())
        } else {
            Err("missing attack mill trigger")
        }
    }
    fn informer_payment(
        &self,
        seat: Seat,
        source: u64,
        sacrifice: u64,
    ) -> Result<super::PaymentPlan, &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let cost = p
            .battlefield
            .iter()
            .find(|b| b.id == source && self.nonmana_activation_allowed(&b.card))
            .and_then(|b| b.card.sacrifice_to_mill)
            .ok_or("missing dig-until ability")?;
        let i = p
            .battlefield
            .iter()
            .position(|b| {
                b.id == sacrifice && b.power_toughness().is_some() && b.can_be_sacrificed()
            })
            .ok_or("expected controlled creature sacrifice")?;
        p.pay_source_ability(
            source,
            cost,
            0,
            Restrictions {
                no_sacrifice: &[i],
                ..Default::default()
            },
        )
        .ok_or("cannot pay dig-until cost")
    }
    pub fn activate_mill_outlet(
        &mut self,
        seat: Seat,
        source: u64,
        sacrifice: u64,
        target: Seat,
    ) -> Result<(), &'static str> {
        let payment = self.informer_payment(seat, source, sacrifice)?;
        self.spend_mana_sources(seat, payment);
        let p = self.player_mut(seat);
        let index = p
            .battlefield
            .iter()
            .position(|b| b.id == sacrifice)
            .expect("reserved sacrifice");
        let body = p.battlefield.remove(index);
        self.leave_battlefield(seat, body, Destination::Graveyard);
        self.stack.activate(
            seat,
            StackItem::MillToLand {
                controller: seat,
                target,
            },
        );
        self.check_losses();
        Ok(())
    }
    pub(crate) fn informer_play(&self, seat: Seat) -> Option<(u64, u64, Seat)> {
        let p = self.player(seat);
        let host = p
            .battlefield
            .iter()
            .find(|b| b.card.sacrifice_to_mill.is_some())?;
        let target = self.mill_outlet_target(seat, &host.card);
        if self.player(target).library.is_empty() {
            return None;
        }
        p.battlefield
            .iter()
            .filter(|b| {
                b.power_toughness().is_some() && self.informer_payment(seat, host.id, b.id).is_ok()
            })
            .min_by_key(|b| crate::state_evaluator::sacrifice_value(b))
            .map(|b| (host.id, b.id, target))
    }
}
