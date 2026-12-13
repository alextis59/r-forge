//! Looking at a private card and drawing on the next turn's upkeep.
use super::{Card, Game, Outcome, Seat, StackItem};

impl<'a> Game<'a> {
    pub(crate) fn next_peek(&self, seat: Seat) -> Option<(u64, Seat)> {
        let p = self.player(seat);
        if p.library.is_empty() {
            return None;
        }
        let id = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(index, b)| {
                self.nonmana_activation_allowed(&b.card)
                    && b.card.peek_slowtrip
                    && b.can_pay_tap_cost()
                    && b.can_be_sacrificed()
                    && p.pay_tap_activation_surcharge(*index, 0).is_some()
            })?
            .1
            .id;
        [seat, seat.opponent()]
            .into_iter()
            .find(|&target| !self.player(target).protected_until_next_turn)
            .map(|target| (id, target))
    }
    pub fn activate_peek(
        &mut self,
        seat: Seat,
        source: u64,
        target: Seat,
    ) -> Result<(), &'static str> {
        self.check_battlefield_activation(seat, source)?;
        if self.outcome != Outcome::InProgress || self.player(target).protected_until_next_turn {
            return Err("illegal peek target or game over");
        }
        let player = self.player(seat);
        let index = player
            .battlefield
            .iter()
            .position(|b| {
                b.id == source
                    && b.card.peek_slowtrip
                    && b.can_pay_tap_cost()
                    && b.can_be_sacrificed()
            })
            .ok_or("unavailable peek ability")?;
        let payment = player
            .pay_tap_activation_surcharge(index, 0)
            .ok_or("cannot pay peek surcharge")?;
        self.spend_mana_sources(seat, payment);
        let b = self.players[seat as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source)
            .expect("reserved peek source");
        b.set_tapped(true, &mut self.events);
        self.sacrifice_permanent_id(seat, source);
        self.stack
            .activate(seat, StackItem::PeekSlowtrip { seat, target });
        self.check_losses();
        Ok(())
    }
    /// Only the activating player may look. An empty library or illegal target yields no card.
    pub fn resolve_private_peek(
        &mut self,
        viewer: Seat,
    ) -> Result<Option<&Card<'a>>, &'static str> {
        let Some(&StackItem::PeekSlowtrip { seat, target }) = self.stack.last() else {
            return Err("expected a peek ability");
        };
        if seat != viewer {
            return Err("private to the ability controller");
        }
        let legal = !self.player(target).protected_until_next_turn;
        self.resolve_top()?;
        Ok(self.player(target).library.last().filter(|_| legal))
    }
}
