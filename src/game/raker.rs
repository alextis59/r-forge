//! Looking at and casting the top library card, activated Top abilities, and the Fleshraker loop.
use super::{
    Card, CastFrom, Destination, Game, Outcome, Player, Seat, StackItem, Target,
    depths::PermanentRef,
};
use crate::mana::ManaCost;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Abilities {
    pub look: bool,
    pub cast: bool,
    pub cast_after_spell_at_level: Option<u8>,
    pub exile: bool,
    pub return_after_draw: bool,
    pub rearrange: Option<(ManaCost, u16)>,
}

impl super::InPlay<'_> {
    pub fn class_level(&self) -> Option<u8> {
        self.card.has_type("Class").then_some(self.class_level)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    CastTop,
    Draw(PermanentRef),
}
impl<'a> Player<'a> {
    pub fn visible_top(&self) -> Option<&Card<'a>> {
        self.battlefield
            .iter()
            .any(|b| b.card.library_top.look)
            .then(|| self.library.last())
            .flatten()
    }
    pub(super) fn can_cast_library_top(&self) -> bool {
        self.library.last().is_some_and(|c| {
            !c.is_land()
                && (self.can_play_cards_from_top()
                    || (c.colors == 0 || c.has_type("Artifact"))
                        && self.battlefield.iter().any(|b| b.card.library_top.cast))
        })
    }

    pub(super) fn can_play_cards_from_top(&self) -> bool {
        self.cast_counts.all > 0
            && self.battlefield.iter().any(|body| {
                body.card
                    .library_top
                    .cast_after_spell_at_level
                    .is_some_and(|level| body.class_level >= level)
            })
    }
}
impl Game<'_> {
    pub fn activate_top_draw(&mut self, source: PermanentRef) -> Result<(), &'static str> {
        self.check_battlefield_activation(source.controller, source.id)?;
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let player = self.player(source.controller);
        let index = player
            .battlefield
            .iter()
            .position(|b| {
                b.id == source.id && b.card.library_top.return_after_draw && b.can_pay_tap_cost()
            })
            .ok_or("unavailable top draw")?;
        let payment = player
            .pay_tap_activation_surcharge(index, 0)
            .ok_or("cannot pay top draw surcharge")?;
        self.spend_mana_sources(source.controller, payment);
        let b = self.players[source.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .expect("reserved draw source");
        b.set_tapped(true, &mut self.events);
        self.stack
            .activate(source.controller, StackItem::TopDraw(source));
        self.check_losses();
        Ok(())
    }
    pub fn activate_top_exile(&mut self, source: PermanentRef) -> Result<(), &'static str> {
        self.check_battlefield_activation(source.controller, source.id)?;
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let player = self.player(source.controller);
        let index = player
            .battlefield
            .iter()
            .position(|b| b.id == source.id && b.card.library_top.exile && b.can_pay_tap_cost())
            .ok_or("unavailable top exile")?;
        if !player.can_pay_life(1) {
            return Err("cannot pay life");
        }
        let payment = player
            .pay_tap_activation_surcharge(index, 1)
            .ok_or("cannot pay top exile surcharge")?;
        self.spend_mana_sources(source.controller, payment);
        let b = self.players[source.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .expect("reserved exile source");
        b.set_tapped(true, &mut self.events);
        self.change_life(source.controller, -1);
        self.stack.activate(
            source.controller,
            StackItem::ExileLibraryTop(source.controller),
        );
        self.check_losses();
        Ok(())
    }
    pub fn activate_rearrange(&mut self, source: PermanentRef) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(source.controller);
        let (cost, n) = p
            .battlefield
            .iter()
            .find(|b| b.id == source.id && self.nonmana_activation_allowed(&b.card))
            .and_then(|b| b.card.library_top.rearrange)
            .ok_or("unavailable library rearrangement")?;
        let plan = p
            .pay_source_ability(source.id, cost, 0, Default::default())
            .ok_or("cannot pay for library rearrangement")?;
        self.spend_mana_sources(source.controller, plan);
        self.stack.activate(
            source.controller,
            StackItem::Rearrange(source.controller, n),
        );
        self.check_losses();
        Ok(())
    }
    pub fn resolve_rearrange(&mut self, order: &[usize]) -> Result<(), &'static str> {
        let Some(&StackItem::Rearrange(seat, n)) = self.stack.last() else {
            return Err("expected library rearrangement");
        };
        if self.outcome != Outcome::InProgress
            || order.len() != self.player(seat).library.len().min(usize::from(n))
            || order
                .iter()
                .enumerate()
                .any(|(i, &d)| d >= order.len() || order[..i].contains(&d))
        {
            return Err("invalid library order");
        }
        self.stack.pop();
        self.arrange(seat, order);
        self.check_losses();
        Ok(())
    }
    fn arrange(&mut self, seat: Seat, order: &[usize]) {
        let library = &mut self.player_mut(seat).library;
        let mut top = library
            .split_off(library.len() - order.len())
            .into_iter()
            .rev()
            .map(Some)
            .collect::<Vec<_>>();
        library.extend(
            order
                .iter()
                .rev()
                .map(|&i| top[i].take().expect("unique depth")),
        );
    }
    pub(super) fn arrange_for_ai(&mut self, seat: Seat, n: u16) {
        let p = self.player(seat);
        let mut order = (0..p.library.len().min(usize::from(n))).collect::<Vec<_>>();
        order.sort_by_key(|&d| {
            std::cmp::Reverse(crate::state_evaluator::deploy_value(
                &p.library[p.library.len() - 1 - d],
            ))
        });
        self.arrange(seat, &order);
    }
    pub(super) fn top_draw(&mut self, source: PermanentRef) {
        self.draw_cards(source.controller, 1);
        if let Some(i) = self
            .player(source.controller)
            .battlefield
            .iter()
            .position(|b| b.id == source.id)
        {
            let body = self.player_mut(source.controller).battlefield.remove(i);
            self.leave_battlefield(source.controller, body, Destination::Library(0));
        }
    }
    pub fn next_forge_loop(&self, seat: Seat) -> Option<Action> {
        let p = self.player(seat);
        if self.active != seat
            || !self.main_with_priority()
            || !p.battlefield.iter().any(|b| b.card.library_top.cast)
            || !p
                .battlefield
                .iter()
                .any(|b| b.card.name == "Glaring Fleshraker")
            || p.library.len() <= 3
            || p.library.len() - 3 < self.player(seat.opponent()).life.max(0) as usize
        {
            return None;
        }
        if p.library
            .last()
            .is_some_and(|c| c.name == "Sensei's Divining Top")
        {
            return self
                .payment_for_cast(seat, CastFrom::LibraryTop, Target::None, Default::default())
                .is_ok()
                .then_some(Action::CastTop);
        }
        let b = p.battlefield.iter().find(|b| {
            self.nonmana_activation_allowed(&b.card)
                && b.card.name == "Sensei's Divining Top"
                && b.can_pay_tap_cost()
        })?;
        Some(Action::Draw(PermanentRef {
            controller: seat,
            id: b.id,
        }))
    }
}
