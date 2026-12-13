//! Oath of Druids and choosing one revealed card for each card type.
use super::{
    Card, Destination, EntryAction, Game, LibraryGraveyardAction, Outcome, Seat, StackItem,
    counters::EntryOrigin,
};

pub(super) const TYPES: [&str; 16] = [
    "Kindred",
    "Artifact",
    "Battle",
    "Conspiracy",
    "Enchantment",
    "Creature",
    "Dungeon",
    "Instant",
    "Land",
    "Phenomenon",
    "Plane",
    "Planeswalker",
    "Scheme",
    "Sorcery",
    "Stickers",
    "Vanguard",
];

impl Game<'_> {
    fn oath_target(&self, active: Seat) -> bool {
        let count = |s| {
            self.player(s)
                .battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some())
                .count()
        };
        let controlled = count(active);
        self.opponents(active)
            .any(|other| !self.player(other).protected_until_next_turn && count(other) > controlled)
    }
    pub(super) fn queue_oaths(&mut self, active: Seat) {
        if !self
            .players
            .iter()
            .any(|p| p.battlefield.iter().any(|b| b.card.oath_upkeep))
            || !self.oath_target(active)
        {
            return;
        }
        for controller in self.turn_order() {
            for _ in self.players[controller as usize]
                .battlefield
                .iter()
                .filter(|b| b.card.oath_upkeep)
            {
                self.pending_triggers[controller as usize].push(StackItem::Oath(active));
            }
        }
    }
    pub fn resolve_oath(&mut self, accept: bool) -> Result<(), &'static str> {
        let Some(&StackItem::Oath(active)) = self.stack.last() else {
            return Err("expected Oath upkeep");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        self.stack.pop();
        self.oath(active, accept);
        self.check_losses();
        Ok(())
    }
    pub(super) fn wants_oath(&self, active: Seat) -> bool {
        let p = self.player(active);
        let count = p
            .library
            .iter()
            .filter(|c| c.has_type("Creature"))
            .take(3)
            .count();
        count >= 3 || count > 0 && !p.battlefield.iter().any(|b| b.power_toughness().is_some())
    }
    pub(super) fn oath(&mut self, active: Seat, accept: bool) {
        if !accept || !self.oath_target(active) {
            return;
        }
        let restrictions = self.graveyard_and_library_entries();
        let library = &mut self.player_mut(active).library;
        let index = library.iter().rposition(|c| c.has_type("Creature"));
        let mut revealed = library.split_off(index.unwrap_or(0));
        let creature = index.map(|_| revealed.remove(0));
        let entering = creature.and_then(|card| {
            if restrictions.allows(&card) {
                Some(self.prepare_entry(active, card, EntryOrigin::Library, false, None))
            } else {
                self.player_mut(active).library.push(card);
                None
            }
        });
        self.group_graveyard_moves(|game| {
            for c in revealed.into_iter().rev() {
                game.library_to_graveyard(active, c, LibraryGraveyardAction::Dig);
            }
        });
        if let Some(entry) =
            entering.and_then(|e| self.admit_entry(active, e, EntryOrigin::Library, None))
        {
            let land = entry.card.is_land();
            self.player_mut(active).enter_prepared(entry);
            self.finish_entries(active, 1, land, 0);
        }
    }
    /// Each pair names a revealed card by depth from the top and the card type it fills.
    pub fn resolve_type_reveal(&mut self, choices: &[(usize, &str)]) -> Result<(), &'static str> {
        let Some(StackItem::Entry {
            controller,
            trigger,
            ..
        }) = self.stack.last()
        else {
            return Err("expected a type reveal");
        };
        let EntryAction::RevealByType(n) = trigger.action else {
            return Err("expected a type reveal");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let seat = *controller;
        let library = &self.player(seat).library;
        for (i, &(depth, ty)) in choices.iter().enumerate() {
            if depth >= library.len().min(usize::from(n))
                || !TYPES.contains(&ty)
                || !library[library.len() - 1 - depth].has_type(ty)
                || choices[..i].iter().any(|&(d, t)| d == depth || t == ty)
            {
                return Err("invalid choice among revealed cards");
            }
        }
        let depths = choices.iter().map(|v| v.0).collect::<Vec<_>>();
        self.stack.pop();
        self.take_revealed_types(seat, n, &depths);
        self.check_losses();
        Ok(())
    }
    pub(super) fn auto_type_reveal(&mut self, seat: Seat, n: u16) {
        let cards = self
            .player(seat)
            .library
            .iter()
            .rev()
            .take(usize::from(n))
            .collect::<Vec<_>>();
        let mut order = (0..cards.len()).collect::<Vec<_>>();
        order.sort_by_key(|&i| std::cmp::Reverse(crate::state_evaluator::deploy_value(cards[i])));
        // Reassign multitype cards to another matching type to fit the largest legal set.
        fn assign(
            cards: &[&Card],
            i: usize,
            slots: &mut [Option<usize>; TYPES.len()],
            seen: &mut [bool; TYPES.len()],
        ) -> bool {
            for (t, ty) in TYPES.iter().enumerate() {
                if seen[t] || !cards[i].has_type(ty) {
                    continue;
                }
                seen[t] = true;
                if slots[t].is_none_or(|old| assign(cards, old, slots, seen)) {
                    slots[t] = Some(i);
                    return true;
                }
            }
            false
        }
        let mut slots = [None; TYPES.len()];
        for i in order {
            assign(&cards, i, &mut slots, &mut [false; TYPES.len()]);
        }
        self.take_revealed_types(seat, n, &slots.into_iter().flatten().collect::<Vec<_>>());
    }
    fn take_revealed_types(&mut self, seat: Seat, n: u16, depths: &[usize]) {
        let library = &mut self.player_mut(seat).library;
        let revealed = library.split_off(library.len().saturating_sub(usize::from(n)));
        let mut rest = Vec::new();
        for (depth, card) in revealed.into_iter().rev().enumerate() {
            if depths.contains(&depth) {
                self.move_card(seat, card, Destination::Hand);
            } else {
                rest.push(card);
            }
        }
        self.rng.shuffle(&mut rest);
        self.player_mut(seat).library.splice(0..0, rest);
    }
}
