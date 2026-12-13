//! The affected player chooses the discard, the creature, or which of the two piles to sacrifice.
use super::{Effect, Game, InPlay, Pending, Seat, StackItem};
use crate::game::{Destination, ResolutionChoice};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug)]
pub enum LossChoice<'a> {
    /// One hand index per seat. A player with an empty hand chooses nothing.
    Discards([Option<usize>; 2]),
    TableDiscards([Option<usize>; Seat::MAX]),
    Creature(Option<u64>),
    ExileFromHand(Option<usize>),
    /// The activator assigns the first pile. The targeted player chooses which pile to lose.
    Piles {
        first: &'a [u64],
        sacrifice_first: bool,
    },
}

impl Game<'_> {
    pub fn resolve_loyalty_loss(&mut self, choice: LossChoice) -> Result<(), &'static str> {
        let Some(StackItem::Loyalty(Pending { effect, .. })) = self.stack.last() else {
            return Err("expected a loyalty ability");
        };
        if !matches!(
            (effect, choice),
            (
                Effect::EachDiscardsOne,
                LossChoice::Discards(_) | LossChoice::TableDiscards(_)
            ) | (Effect::ExileFromHand, LossChoice::ExileFromHand(_))
                | (Effect::TargetSacrificesCreature, LossChoice::Creature(_))
                | (
                    Effect::DividePermanentsForSacrifice,
                    LossChoice::Piles { .. }
                )
        ) {
            return Err("wrong choice for this loyalty ability");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::LoyaltyLoss(choice), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_each_discard(
        &mut self,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let selected = match choice {
            ResolutionChoice::LoyaltyLoss(LossChoice::Discards([one, two])) => {
                if self.seats().len() != 2 {
                    return Err("provide choices for every player at the table");
                }
                [one, two, None, None]
            }
            ResolutionChoice::LoyaltyLoss(LossChoice::TableDiscards(cards)) => cards,
            _ => {
                let mut cards = [None; Seat::MAX];
                for seat in self.playing_seats() {
                    cards[seat as usize] = self.choose_discards(seat, 1).first().copied();
                }
                cards
            }
        };
        for s in self.playing_seats() {
            let hand = &self.player(s).hand;
            match selected[s as usize] {
                Some(i) if i < hand.len() => {}
                None if hand.is_empty() => {}
                _ => return Err("each player with a card in hand must choose one"),
            }
        }
        self.group_graveyard_moves(|g| {
            for s in g.turn_order() {
                if g.player_result(s) == Some(super::super::PlayerResult::Playing)
                    && let Some(i) = selected[s as usize]
                {
                    let card = g.player_mut(s).hand.remove(i);
                    g.discard_one(s, card);
                }
            }
        });
        Ok(())
    }

    pub(super) fn resolve_loyalty_edict(
        &mut self,
        seat: Seat,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let mut creatures = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature") && b.can_be_sacrificed());
        let selected = if let ResolutionChoice::LoyaltyLoss(LossChoice::Creature(id)) = choice {
            if let Some(id) = id {
                if !creatures.any(|b| b.id == id) {
                    return Err("expected a controlled creature");
                }
            } else if creatures.next().is_some() {
                return Err("a creature must be sacrificed");
            }
            id
        } else {
            crate::state_evaluator::choose_fodder(creatures).map(|b| b.id)
        };
        if let Some(id) = selected {
            self.sacrifice_permanent_id(seat, id);
        }
        Ok(())
    }

    pub(super) fn resolve_pile_sacrifice(
        &mut self,
        seat: Seat,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let board = &self.player(seat).battlefield;
        let (first, sacrifice_first) = if let ResolutionChoice::LoyaltyLoss(LossChoice::Piles {
            first,
            sacrifice_first,
        }) = choice
        {
            let ids: BTreeSet<_> = first.iter().copied().collect();
            if ids.len() != first.len()
                || board.iter().filter(|b| ids.contains(&b.id)).count() != ids.len()
            {
                return Err("a pile must contain distinct permanents controlled by the target");
            }
            (ids, sacrifice_first)
        } else if let Some(first) = board.first() {
            // Forge's separator picks the last highest mana value, plus a small card on boards of four or more.
            let (mut biggest, mut smallest) = (first, first);
            for b in board {
                let mana = b.card.printed_mana_value();
                if mana >= biggest.card.printed_mana_value() {
                    biggest = b;
                } else if mana <= smallest.card.printed_mana_value() {
                    smallest = b;
                }
            }
            let mut ids = BTreeSet::from([biggest.id]);
            if board.len() > 3 {
                ids.insert(smallest.id);
            }
            let creatures = board.iter().all(|b| b.card.has_type("Creature"));
            let value = |b: &InPlay| {
                if creatures {
                    crate::state_evaluator::creature(b).unwrap_or_default()
                } else {
                    1 + i64::from(b.card.printed_mana_value())
                }
            };
            let mut totals = [0i64; 2];
            for b in board {
                totals[usize::from(!ids.contains(&b.id))] += value(b);
            }
            (ids, totals[0] < totals[1])
        } else {
            return Ok(());
        };
        let removed: Vec<_> = self
            .player_mut(seat)
            .battlefield
            .extract_if(.., |b| {
                first.contains(&b.id) == sacrifice_first && b.can_be_sacrificed()
            })
            .map(|b| (seat, b))
            .collect();
        self.leave_together(removed, Destination::Graveyard);
        Ok(())
    }
}
