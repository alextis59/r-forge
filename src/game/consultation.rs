use super::{
    Card, CastFrom, Controller, Effect, EntryAction, Game, GameLogEntry, Seat, StackItem, Target,
};

impl Card<'_> {
    pub(crate) fn is_consultation(&self) -> bool {
        self.spell
            .iter()
            .any(|effect| matches!(effect, Effect::ConsultNamedLibrary(_)))
    }

    fn enters_with_devotion_win(&self) -> bool {
        self.entry_triggers()
            .any(|entry| matches!(entry.action, EntryAction::DigForDevotionWin(_)))
    }
}

impl<'a> Game<'a> {
    fn consultation_winner_on_stack(&self, seat: Seat) -> bool {
        matches!(self.stack.last(), Some(StackItem::Entry { controller, trigger, .. })
            if *controller == seat && matches!(trigger.action, EntryAction::DigForDevotionWin(_))
                && trigger.condition_met(self.player(seat)))
            && !self.win_prevented(seat)
    }

    fn consultation_names_outside_library(&self, seat: Seat) -> Option<&'a str> {
        self.players
            .iter()
            .flat_map(|player| player.battlefield.iter())
            .filter(|body| !body.card.is_land() && body.card.has_printed_name())
            .map(|body| body.card.name)
            .chain([
                "Morphling",
                "Ancestral Recall",
                "Black Lotus",
                "Time Walk",
                "Mox Sapphire",
            ])
            .find(|name| {
                !self
                    .player(seat)
                    .library
                    .iter()
                    .any(|card| card.is_named(name))
            })
    }

    fn consultation_in_hand(&self, seat: Seat) -> impl Iterator<Item = CastFrom> + '_ {
        self.player(seat)
            .hand
            .iter()
            .enumerate()
            .filter(|(_, card)| card.is_consultation())
            .map(|(i, _)| CastFrom::Hand(i))
    }

    pub(super) fn consultation_cast_problem(
        &self,
        seat: Seat,
        card: &Card,
    ) -> Option<&'static str> {
        (card.is_consultation()
            && (!self.consultation_winner_on_stack(seat)
                || self.player(seat).library.len() <= 2
                || self.consultation_names_outside_library(seat).is_none()))
        .then_some("consultation-no-winner")
    }

    pub(crate) fn consultation_response(&self, seat: Seat) -> Option<CastFrom> {
        if self.player(seat).controller != Controller::Ai
            || self.decision_controller(seat) != seat
            || !self.consultation_winner_on_stack(seat)
        {
            return None;
        }
        self.consultation_in_hand(seat)
            .find(|&source| self.can_pay_ai_spell(seat, source, Target::None, 0))
    }

    pub(crate) fn consultation_setup(&self, seat: Seat) -> Option<CastFrom> {
        if seat != self.active
            || !self.main_with_priority()
            || self.player(seat).library.len() <= 2
            || self.consultation_in_hand(seat).next().is_none()
        {
            return None;
        }
        self.player(seat)
            .hand
            .iter()
            .enumerate()
            .filter(|(_, card)| card.enters_with_devotion_win())
            .map(|(index, _)| CastFrom::Hand(index))
            .find(|&source| {
                let mut trial = self.clone();
                trial.cast_from(source, Target::None).is_ok()
                    && trial.resolve_top().is_ok()
                    && trial.consultation_response(seat).is_some()
            })
    }

    pub(super) fn consult_named_library(&mut self, seat: Seat, skip: u16, chosen: Option<&str>) {
        let name = chosen
            .or_else(|| {
                self.consultation_winner_on_stack(seat)
                    .then(|| self.consultation_names_outside_library(seat))
                    .flatten()
            })
            .or_else(|| {
                self.opponents(seat)
                    .flat_map(|opponent| self.player(opponent).cards_in_zone_order())
                    .chain(self.stack.iter().filter_map(|item| match item {
                        StackItem::Spell(spell) if !self.allied(seat, spell.caster) => {
                            Some(&spell.card)
                        }
                        _ => None,
                    }))
                    .find(|card| !card.is_land() && card.has_printed_name())
                    .map(|card| card.name)
            })
            .unwrap_or("Morphling");
        self.log_reveal(GameLogEntry::NamedCard {
            player: seat,
            name: name.to_owned(),
        });
        self.exile_top_cards(seat, skip);
        let library = &self.player(seat).library;
        let found = library.iter().rev().position(|card| card.is_named(name));
        let exile = found.unwrap_or(library.len());
        let revealed = library
            .iter()
            .rev()
            .take(exile)
            .map(|card| card.name)
            .collect::<Vec<_>>();
        for name in revealed {
            self.log_reveal(GameLogEntry::Revealed {
                player: seat,
                name: name.to_owned(),
            });
        }
        let mut remaining = exile;
        while remaining != 0 {
            let batch = u16::try_from(remaining).unwrap_or(u16::MAX);
            self.exile_top_cards(seat, batch);
            remaining -= usize::from(batch);
        }
        if found.is_some() {
            self.peek_library_top(seat, true);
            let top = self.player(seat).library.len() - 1;
            self.move_peeked_library_card(
                seat,
                top,
                super::phase_trigger::LibraryDestination::Hand,
            );
        }
    }
}
