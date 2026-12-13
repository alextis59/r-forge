use super::{
    Destination, Effect, Game, GameLogEntry, LibraryTutor, ResolutionChoice, Seat, StackItem,
};

impl Game<'_> {
    /// Resolve an unrestricted search and choose which opponent receives the source.
    pub fn resolve_tutor_then_give_source(
        &mut self,
        depth: Option<usize>,
        opponent: Seat,
    ) -> Result<(), &'static str> {
        let Some(StackItem::BoardAbility(pending)) = self.stack.last() else {
            return Err("expected a search followed by a control change");
        };
        if pending.effect != super::board_ability::Effect::TutorThenGiveSource {
            return Err("expected a search followed by a control change");
        }
        let seat = pending.activator;
        let size = self.player(seat).library.len();
        if depth.map_or(size != 0, |depth| depth >= size) {
            return Err("choose a card in the library");
        }
        if !self.opponents(seat).any(|seat| seat == opponent) {
            return Err("choose an opponent");
        }
        self.resolve_top_choices(
            ResolutionChoice::TutorThenGiveSource { depth, opponent },
            None,
        )
    }

    pub(super) fn tutor_then_give_source(
        &mut self,
        seat: Seat,
        name: &str,
        visit: Option<super::control::Visit>,
        selection: ResolutionChoice,
    ) {
        let (search, opponent) = match selection {
            ResolutionChoice::TutorThenGiveSource { depth, opponent } => {
                (Some(depth), Some(opponent))
            }
            _ => (
                None,
                self.opponents(seat)
                    .min_by_key(|&seat| self.player(seat).available_mana_estimate()),
            ),
        };
        let pile = search.flatten();
        self.library_tutor(
            seat,
            LibraryTutor::ToHand,
            name,
            search.map(|depth| (pile.as_slice(), depth.map(|_| 0))),
        );
        if let Some(opponent) = opponent
            && let Some(source) = visit.and_then(|visit| visit.find(self))
        {
            self.gain_control(source, opponent, false);
        }
    }

    /// Choose the revealed hand card and the matching library card by depth from the top.
    /// With an empty hand, only the library choice is needed.
    pub fn resolve_reveal_match_tutor(
        &mut self,
        reveal: Option<usize>,
        depth: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a reveal-and-search spell");
        };
        if !spell.card.spell.contains(&Effect::RevealMatchTutor) {
            return Err("expected a reveal-and-search spell");
        }
        let player = self.player(spell.caster);
        let matched = match reveal {
            Some(index) => Some(player.hand.get(index).ok_or("invalid card to reveal")?),
            None if player.hand.is_empty() => None,
            None => return Err("choose a card in hand to reveal"),
        };
        if let Some(depth) = depth {
            let found = player
                .library
                .iter()
                .rev()
                .nth(depth)
                .ok_or("invalid library depth")?;
            if matched.is_some_and(|shown| found.name != shown.name) {
                return Err("the searched card must share the revealed name");
            }
        } else if matched.is_none() && !player.library.is_empty() {
            return Err("choose a card in the library");
        }
        self.resolve_top_choices(ResolutionChoice::RevealMatchTutor { reveal, depth }, None)
    }

    pub(super) fn reveal_match_tutor(&mut self, seat: Seat, host: &str, choice: ResolutionChoice) {
        let explicit = match choice {
            ResolutionChoice::RevealMatchTutor { reveal, depth } => Some((reveal, depth)),
            _ => None,
        };
        if self.player(seat).hand.is_empty() {
            let depth = explicit.and_then(|(_, depth)| depth);
            let pile = depth.as_slice();
            let search = explicit.map(|_| (pile, depth.map(|_| 0)));
            self.library_tutor(seat, LibraryTutor::ToHand, host, search);
            return;
        }
        let (reveal, depth) = explicit.unwrap_or_else(|| {
            let player = self.player(seat);
            let matches: Vec<_> = player
                .library
                .iter()
                .rev()
                .enumerate()
                .filter_map(|(depth, found)| {
                    let reveal = player
                        .hand
                        .iter()
                        .position(|shown| shown.name == found.name)?;
                    Some((reveal, depth, found))
                })
                .collect();
            let candidates: Vec<_> = matches.iter().map(|(_, _, card)| *card).collect();
            let choice = self
                .planned_tutor_cards(self.library_search_controller(seat), Some(&candidates), 1)
                .and_then(|indices| indices.first().copied())
                .or_else(|| {
                    candidates
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, card)| crate::state_evaluator::deploy_value(card))
                        .map(|(index, _)| index)
                });
            choice.map_or((Some(0), None), |index| {
                let (reveal, depth, _) = matches[index];
                (Some(reveal), Some(depth))
            })
        });
        let reveal = reveal.expect("the nonempty hand has a card to reveal");
        let shown = &mut self.player_mut(seat).hand[reveal];
        shown.revealed_in_hand = true;
        self.log_reveal(GameLogEntry::Revealed {
            player: seat,
            name: self.player(seat).hand[reveal].name.to_owned(),
        });
        self.finish_hand_search(seat, depth);
    }

    /// Choose a card in the caster's sideboard, or decline the wish.
    pub fn resolve_wish(&mut self, index: Option<usize>) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a wish spell");
        };
        let kind = spell
            .card
            .spell
            .iter()
            .find_map(|effect| match effect {
                Effect::Wish(kind) => Some(*kind),
                _ => None,
            })
            .ok_or("expected a wish spell")?;
        if index.is_some_and(|index| {
            self.player(spell.caster)
                .sideboard
                .get(index)
                .is_none_or(|card| !card.has_type(kind))
        }) {
            return Err("choose an eligible card in the caster's sideboard");
        }
        self.resolve_top_choices(ResolutionChoice::Wish(index), None)
    }

    pub(super) fn wish(&mut self, seat: Seat, kind: &str, choice: ResolutionChoice) {
        let index = match choice {
            ResolutionChoice::Wish(index) => index,
            _ => {
                let pool: Vec<_> = self
                    .player(seat)
                    .sideboard
                    .iter()
                    .enumerate()
                    .filter(|(_, card)| card.has_type(kind))
                    .collect();
                let eligible: Vec<_> = pool.iter().map(|(_, card)| *card).collect();
                self.storm_tutor_pick(seat, eligible.iter().copied(), false)
                    .map(|index| pool[index].0)
                    .or_else(|| {
                        pool.into_iter()
                            .max_by_key(|(_, card)| crate::state_evaluator::deploy_value(card))
                            .map(|(index, _)| index)
                    })
            }
        };
        if let Some(index) = index {
            let card = self.player_mut(seat).sideboard.remove(index);
            let name = card.name.to_owned();
            let id = card.game_id;
            self.move_card(seat, card, Destination::Hand);
            if let Some(card) = self
                .player_mut(seat)
                .hand
                .last_mut()
                .filter(|card| card.game_id == id)
            {
                card.revealed_in_hand = true;
            }
            self.log_reveal(GameLogEntry::Revealed { player: seat, name });
        }
    }
}
