//! Seek takes a uniform random sample of eligible library cards without revealing or shuffling.
use super::{
    Card, Destination, Effect, Game, ResolutionChoice, Seat, StackItem, card_identity::CardId,
    counters::EntryOrigin, phase_trigger::LibraryDestination, validity::Comparison,
};
use crate::mana::{ManaSpentCondition, SpentMana};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Count {
    Fixed(u16),
    PaidX,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Filters<'a> {
    One(&'a str),
    Separate(&'a str),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub(crate) filters: Filters<'a>,
    pub(crate) count: Count,
    pub(crate) top: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FollowUp {
    Battlefield { tapped: bool, kicked: bool },
    Redraw,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Condition {
    CastMana(ManaSpentCondition),
    LandsInHand(Comparison, i64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BranchEffect<'a> {
    Draw(u16),
    Seek(Rule<'a>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Branch<'a> {
    pub(crate) condition: Condition,
    pub(crate) yes: BranchEffect<'a>,
    pub(crate) no: BranchEffect<'a>,
}

pub(super) type RedrawChoice<'c> = dyn Fn(Seat, &[&Card<'_>]) -> bool + 'c;

impl<'a> Game<'a> {
    pub(super) fn can_seek(&self, seat: Seat, rule: Rule<'_>) -> bool {
        let filters = match rule.filters {
            Filters::One(filter) | Filters::Separate(filter) => filter,
        };
        let library = &self.player(seat).library;
        // The AI can use its deck composition without testing the hidden order of the library.
        rule.count != Count::Fixed(0)
            && rule.top != Some(0)
            && library
                .iter()
                .any(|card| super::validity::library_card_matches(card, filters))
    }

    pub(super) fn seek(&mut self, seat: Seat, rule: Rule<'a>, x: u16) -> Vec<CardId> {
        let count = usize::from(match rule.count {
            Count::Fixed(count) => count,
            Count::PaidX => x,
        });
        if count == 0 || self.player_result(seat) != Some(super::PlayerResult::Playing) {
            return Vec::new();
        }
        self.priority_barrier("Cards sought from a library");
        let mut found = Vec::new();
        match rule.filters {
            Filters::One(filter) => self.seek_type(seat, filter, rule.top, count, &mut found),
            Filters::Separate(filters) => {
                for filter in filters.split(',').map(str::trim) {
                    self.seek_type(seat, filter, rule.top, count, &mut found);
                }
            }
        }
        if !found.is_empty() {
            let triggers = self.players[seat as usize]
                .battlefield
                .iter()
                .filter(|body| !body.card.intrinsic_abilities_removed && !body.card.face_down)
                .flat_map(|body| {
                    body.card
                        .seek_token_triggers
                        .iter()
                        .map(|&effect| StackItem::Tokens(seat, body.card.edition, effect, 0))
                });
            self.pending_triggers[seat as usize].extend(triggers);
        }
        found
    }

    fn seek_type(
        &mut self,
        seat: Seat,
        filter: &str,
        top: Option<usize>,
        count: usize,
        found: &mut Vec<CardId>,
    ) {
        let library = &self.players[seat as usize].library;
        let eligible = library
            .iter()
            .enumerate()
            .rev()
            .take(top.unwrap_or(library.len()))
            .filter(|(_, card)| super::validity::library_card_matches(card, filter));
        let mut sample = Vec::with_capacity(count.min(library.len()));
        // The reservoir preserves each candidate's equal chance, including when there are fewer matches than requested.
        for (seen, (index, _)) in eligible.enumerate() {
            if seen < count {
                sample.push(index);
            } else {
                let replacement = self.rng.below((seen + 1) as u64) as usize;
                if replacement < count {
                    sample[replacement] = index;
                }
            }
        }
        for (position, &index) in sample.iter().enumerate() {
            let index = index
                - sample[..position]
                    .iter()
                    .filter(|&&earlier| earlier < index)
                    .count();
            let id = self.player(seat).library[index].game_id;
            self.move_peeked_library_card(seat, index, LibraryDestination::Hand);
            if let Some(id) = id
                && self
                    .player(seat)
                    .hand
                    .iter()
                    .any(|card| card.game_id == Some(id))
            {
                found.push(id);
            }
        }
    }

    pub(super) fn resolve_seek_branch(
        &mut self,
        seat: Seat,
        branch: Branch<'a>,
        x: u16,
        spent: SpentMana,
    ) {
        let yes = match branch.condition {
            Condition::CastMana(condition) => condition.matches(spent),
            Condition::LandsInHand(comparison, amount) => comparison.test(
                self.player(seat)
                    .hand
                    .iter()
                    .filter(|card| card.is_land())
                    .count() as i64,
                amount,
            ),
        };
        match if yes { branch.yes } else { branch.no } {
            BranchEffect::Draw(count) => self.draw_cards(seat, count),
            BranchEffect::Seek(rule) => {
                self.seek(seat, rule, x);
            }
        }
    }

    pub(super) fn put_sought_onto_battlefield(&mut self, seat: Seat, ids: &[CardId], tapped: bool) {
        let mut entering: [Vec<Card<'a>>; Seat::MAX] = Default::default();
        for &id in ids {
            if let Some(index) = self.player(seat).hand.iter().position(|card| {
                card.game_id == Some(id)
                    && card.is_permanent_card()
                    && self.can_enter_attached(seat, card)
            }) {
                entering[seat as usize].push(self.player_mut(seat).hand.remove(index));
            }
        }
        self.enter_simultaneously(entering, [EntryOrigin::Hand; Seat::MAX], tapped);
    }

    pub(super) fn redraw_sought(
        &mut self,
        seat: Seat,
        ids: &[CardId],
        rule: Rule<'a>,
        x: u16,
        selection: ResolutionChoice,
    ) {
        let ResolutionChoice::SeekRedraw(choose) = selection else {
            return;
        };
        let cards: Vec<_> = ids
            .iter()
            .filter_map(|&id| {
                self.player(seat)
                    .hand
                    .iter()
                    .find(|card| card.game_id == Some(id))
            })
            .collect();
        if cards.is_empty() || !choose(seat, &cards) {
            return;
        }
        for &id in ids {
            if let Some(index) = self
                .player(seat)
                .hand
                .iter()
                .position(|card| card.game_id == Some(id))
            {
                let card = self.player_mut(seat).hand.remove(index);
                self.move_card(seat, card, Destination::Library(0));
            }
        }
        self.shuffle_library(seat);
        if ids.iter().all(|id| {
            !self
                .player(seat)
                .hand
                .iter()
                .any(|card| card.game_id == Some(*id))
        }) {
            self.seek(seat, rule, x);
        }
    }

    /// Ask whether to return the group of sought cards after they reach the hand.
    pub fn resolve_top_choosing_seek_redraw(
        &mut self,
        choose: impl Fn(Seat, &[&Card<'_>]) -> bool,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Spell(spell)) if spell.card.spell.iter().any(|effect| matches!(effect, Effect::Seek(_, Some(FollowUp::Redraw)))))
        {
            return Err("expected a seek spell offering a redraw");
        }
        self.resolve_top_choices(ResolutionChoice::SeekRedraw(&choose), None)
    }
}
