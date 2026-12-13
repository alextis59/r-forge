use super::{Effect, Game, Pending, Seat, StackItem};
use crate::game::{Card, Destination, GameLogEntry, ResolutionChoice, card_identity::CardId};

impl<'a> Game<'a> {
    fn put_silver_choice_in_hand(
        &mut self,
        seat: Seat,
        card: Card<'a>,
    ) -> Result<(), &'static str> {
        let index = self.player(seat).hand.len();
        self.move_card(seat, card, Destination::Hand);
        if self.player(seat).hand.len() > index {
            self.remember_revealed_in_hand(seat.opponent(), seat, index)?;
        }
        Ok(())
    }

    /// Choose the revealed card for the controller's hand, or the owned silver card to recover.
    pub fn resolve_loyalty_silver_choice(&mut self, chosen: CardId) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Loyalty(Pending {
                effect: Effect::OpponentDividesTopTwo | Effect::ReturnSilverCard,
                ..
            }))
        ) {
            return Err("expected a silver counter loyalty ability");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::SilverCard(chosen), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_silver_cards(
        &mut self,
        seat: Seat,
        effect: Effect<'_>,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let chosen = match choice {
            ResolutionChoice::Auto => None,
            ResolutionChoice::SilverCard(id) => Some(id),
            _ => return Err("expected a card choice"),
        };
        let p = self.player(seat);
        if effect == Effect::ReturnSilverCard {
            let cards = p
                .exile
                .iter()
                .enumerate()
                .filter(|(_, c)| c.silver_counters > 0);
            let found = if let Some(id) = chosen {
                Some(
                    cards
                        .filter(|(_, c)| c.game_id == Some(id))
                        .map(|(i, _)| i)
                        .next()
                        .ok_or("expected an owned exiled card with a silver counter")?,
                )
            } else {
                cards
                    .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
                    .map(|(i, _)| i)
            };
            if let Some(i) = found {
                let card = self.player_mut(seat).exile.remove(i);
                self.put_silver_choice_in_hand(seat, card)?;
            }
            return Ok(());
        }
        let top = p.library.iter().rev().take(2);
        // Forge's opposing chooser gives away a land first, then an artifact or
        // enchantment, then the least valuable creature or cheapest remaining card.
        let worst = |c: &Card| {
            if c.is_land() {
                (
                    0,
                    4 * i64::from(c.has_type("Creature")) - i64::from(c.has_type("Basic")),
                )
            } else if c.has_type("Enchantment") || c.has_type("Artifact") {
                (1, i64::from(c.printed_mana_value()))
            } else if c.has_type("Creature") {
                (2, crate::state_evaluator::deploy_value(c))
            } else {
                (3, i64::from(c.printed_mana_value()))
            }
        };
        let depth = if let Some(id) = chosen {
            top.clone()
                .position(|c| c.game_id == Some(id))
                .ok_or("expected one of the revealed cards")?
        } else if let Some((i, _)) = top.clone().enumerate().min_by_key(|(_, c)| worst(c)) {
            i
        } else {
            return Ok(());
        };
        let count = top.count();
        let mut revealed = Vec::with_capacity(count);
        for _ in 0..count {
            let card = self.player_mut(seat).library.pop().unwrap();
            self.log_reveal(GameLogEntry::Revealed {
                player: seat,
                name: card.name.to_owned(),
            });
            revealed.push(card);
        }
        let card = revealed.remove(depth);
        self.put_silver_choice_in_hand(seat, card)?;
        if let Some(rest) = revealed.pop() {
            let id = rest.game_id;
            self.move_card(seat, rest, Destination::Exile);
            if let Some(c) = self
                .player_mut(seat)
                .exile
                .last_mut()
                .filter(|c| c.game_id == id)
            {
                c.silver_counters = 1;
            }
        }
        Ok(())
    }
}
