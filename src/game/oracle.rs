//! Graveyard casting with multiple creature sacrifices and a devotion-based library victory.
use super::{Card, CastFrom, EntryAction, Game, Outcome, Player, Seat, StackItem, Target};
use crate::{ai_lists::AiLists, mana::Color};

impl Player<'_> {
    pub fn devotion(&self, color: Color) -> u32 {
        self.devotion_to(1 << color as u8)
    }

    pub(crate) fn devotion_to(&self, colors: u8) -> u32 {
        self.battlefield
            .iter()
            .map(|b| b.card.devotion_contribution(colors))
            .sum()
    }
    pub(crate) fn three_flashback_creatures(&self) -> Option<[u64; 3]> {
        let mut bodies: Vec<_> = self
            .battlefield
            .iter()
            .filter(|b| b.power_toughness().is_some() && b.can_be_sacrificed())
            .collect();
        if bodies.len() < 3 {
            return None;
        }
        bodies.sort_by_key(|b| crate::state_evaluator::sacrifice_value(b));
        Some([bodies[0].id, bodies[1].id, bodies[2].id])
    }
}
impl Card<'_> {
    pub(super) fn devotion_contribution(&self, colors: u8) -> u32 {
        let bonus = if colors & crate::mana::COLORS != 0 {
            u32::from(self.devotion_bonus)
        } else {
            0
        };
        self.cost.devotion_to(colors).saturating_add(bonus)
    }
}
impl<'a> Game<'a> {
    /// Forge's guaranteed Dread Return play sets the target before considering speculative rollouts.
    pub fn dread_return_win(
        &self,
        seat: Seat,
        candidates: impl IntoIterator<Item = CastFrom>,
    ) -> Option<(CastFrom, Target)> {
        let p = self.player(seat);
        if seat != self.active || !self.main_with_priority() || p.library.len() > 2 {
            return None;
        }
        let role = |c: &Card, key| AiLists::bundled().has(key, Some(c.name));
        let id = p
            .graveyard
            .iter()
            .find(|c| c.has_type("Creature") && role(c, "LIBRARY_OUT_PAYOFF"))?
            .graveyard_id?;
        let target = Target::Graveyard {
            owner: seat,
            first: id,
            second: None,
        };
        candidates
            .into_iter()
            .find(|src| {
                !src.sacrifices().is_empty()
                    && src.card_in(self, seat).is_some_and(|c| {
                        c.reanimation().is_some() && role(c, "LIBRARY_OUT_RECURSION")
                    })
                    && self.payment_from(*src, target).is_ok()
            })
            .map(|src| (src, target))
    }
    /// Top of the library is at the end of the returned slice, as on the game board.
    pub fn devotion_look(&self) -> Option<&[Card<'a>]> {
        let StackItem::Entry {
            controller,
            trigger,
            ..
        } = self.stack.last()?
        else {
            return None;
        };
        let EntryAction::DigForDevotionWin(color) = trigger.action else {
            return None;
        };
        let p = self.player(*controller);
        Some(&p.library[p.library.len().saturating_sub(p.devotion(color) as usize)..])
    }
    /// Choose zero or one card by depth from the top. Shuffle the remainder onto the bottom.
    pub fn resolve_devotion_choosing(&mut self, keep: Option<usize>) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let look = self.devotion_look().ok_or("expected devotion trigger")?;
        if keep.is_some_and(|index| index >= look.len()) {
            return Err("card outside devotion look");
        }
        let Some(StackItem::Entry {
            controller,
            trigger,
            ..
        }) = self.stack.pop()
        else {
            unreachable!()
        };
        let EntryAction::DigForDevotionWin(color) = trigger.action else {
            unreachable!()
        };
        if trigger.condition_met(self.player(controller)) {
            self.finish_devotion(controller, color, keep);
        }
        self.check_losses();
        Ok(())
    }
    pub(super) fn resolve_default_devotion(&mut self, seat: Seat, color: Color) {
        let p = self.player(seat);
        let keep = p
            .library
            .iter()
            .rev()
            .take(p.devotion(color) as usize)
            .enumerate()
            .max_by_key(|(_, c)| c.printed_mana_value())
            .map(|(i, _)| i);
        self.finish_devotion(seat, color, keep);
    }
    fn finish_devotion(&mut self, seat: Seat, color: Color, keep: Option<usize>) {
        let devotion = self.player(seat).devotion(color) as usize;
        let p = &mut self.players[seat as usize];
        let len = p.library.len();
        let start = len.saturating_sub(devotion);
        let top = keep.map(|from_top| p.library.remove(len - 1 - from_top));
        let count = p.library.len() - start;
        if p.library.len() - start > 1 {
            p.revealed_top = None;
            p.peeked_top.clear();
        }
        if count > 0 {
            p.revealed_bottom.clear();
        }
        self.rng.shuffle(&mut p.library[start..]);
        p.library.rotate_right(count);
        p.library.extend(top);
        if devotion >= len && !self.win_prevented(seat) {
            self.outcome = Outcome::Win(seat);
        }
    }
}
