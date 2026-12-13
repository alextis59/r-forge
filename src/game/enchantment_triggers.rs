//! Eerie pairs separate events: each controlled enchantment entering and each Room becoming fully unlocked.
use super::{Game, InPlay, LibrarySelection, Seat, StackItem, TokenEffect, control::Visit};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Enters { other: bool },
    FullyUnlock,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect<'a> {
    Draw(u16),
    OpponentLoses(u16),
    Select(LibrarySelection),
    Tokens(TokenEffect<'a>),
    PumpSelf {
        power: i32,
        toughness: i32,
        lifelink: bool,
    },
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub event: Event,
    pub effect: Effect<'a>,
}
impl<'a> Effect<'a> {
    pub(super) fn stack(
        self,
        controller: Seat,
        host: &InPlay<'a>,
        ability: usize,
    ) -> Option<StackItem<'a>> {
        let source = Visit::of(host)?;
        let item = match self {
            Self::Draw(n) => StackItem::Draw(controller, n),
            Self::OpponentLoses(n) => StackItem::ChangeLife(controller.opponent(), -i32::from(n)),
            Self::Select(rule) => StackItem::ActivatedSelection(controller, rule),
            Self::Tokens(token) => StackItem::Tokens(controller, host.card.edition, token, 0),
            Self::PumpSelf {
                power,
                toughness,
                lifelink,
            } => StackItem::PumpUntilEndOfTurn(Visit::of(host)?, power, toughness, lifelink),
        };
        Some(StackItem::MandatoryTrigger(
            super::stack::TriggerKey::Enchantment(source, ability),
            Box::new(item),
        ))
    }
}
impl<'a> Game<'a> {
    pub(super) fn queue_fully_unlocked(&mut self, controller: Seat) {
        let p = &self.players[controller as usize];
        if !p.seen_enchantment_trigger {
            return;
        }
        let events = p.battlefield.iter().flat_map(|b| {
            b.card
                .enchantment_triggers
                .iter()
                .enumerate()
                .filter(|(_, rule)| rule.event == Event::FullyUnlock)
                .filter_map(move |(ability, rule)| rule.effect.stack(controller, b, ability))
        });
        self.pending_triggers[controller as usize].extend(events);
    }
}
