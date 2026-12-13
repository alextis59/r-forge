use super::{Game, Seat};
use crate::{ability::svar, state_evaluator::deploy_value};

impl super::Player<'_> {
    pub(super) fn controls_entry_reveal_type(&self, types: &str) -> bool {
        self.battlefield
            .iter()
            .any(|b| b.card.matches_entry_reveal(types))
    }
}

impl Game<'_> {
    pub(super) fn pay_entry_reveal(&mut self, seat: Seat, types: &str) -> bool {
        let p = self.player(seat);
        let selected = match p.entry_reveal_choices.front().copied() {
            Some(choice) => {
                let index = choice.and_then(|id| {
                    p.hand
                        .iter()
                        .position(|c| c.game_id == Some(id) && c.matches_entry_reveal(types))
                });
                if choice.is_some() && index.is_none() {
                    // Leave the invalid choice queued so the enclosing action rolls back.
                    return false;
                }
                self.player_mut(seat).entry_reveal_choices.pop_front();
                index
            }
            None => self.preferred_entry_reveal(seat, types),
        };
        let Some(index) = selected else { return false };
        self.remember_revealed_in_hand(seat.opponent(), seat, index)
            .is_ok()
    }

    // CostReveal asks Forge's discard picker to select one card from the eligible hand cards.
    fn preferred_entry_reveal(&self, seat: Seat, types: &str) -> Option<usize> {
        let p = self.player(seat);
        let mut valid: Vec<_> = (0..p.hand.len())
            .filter(|&i| p.hand[i].matches_entry_reveal(types))
            .collect();
        if valid.len() <= 1 {
            return valid.first().copied();
        }
        let cards: Vec<_> = valid.iter().map(|&i| p.hand[i].clone()).collect();
        if let Some(selected) = self
            .dredge_plan(seat)
            .preferred_discards(p, &cards, 1)
            .or_else(|| p.deck_plan.replenish.preferred_discards(p, &cards, 1))
            .or_else(|| p.reanimator_discards(&cards, 1))
        {
            return Some(valid[selected[0]]);
        }
        let safe = self.unprotected_hand_for_discard(seat);
        if valid.iter().any(|i| safe.contains(i)) {
            valid.retain(|i| safe.contains(i));
        }
        let avoid = |i: usize| svar(p.hand[i].script, "DoNotDiscardIfAble").is_some();
        let weighted = |i: usize| {
            svar(p.hand[i].script, "DiscardMe")
                .and_then(|v| v.parse::<u8>().ok())
                .filter(|v| (1..=6).contains(v))
                .unwrap_or(0)
        };
        if let Some(&i) = valid
            .iter()
            .filter(|&&i| !avoid(i) && weighted(i) > 0)
            .min_by_key(|&&i| std::cmp::Reverse(weighted(i)))
        {
            return Some(i);
        }
        let lands: Vec<_> = valid
            .iter()
            .copied()
            .filter(|&i| p.hand[i].is_land())
            .collect();
        let on_board = p
            .battlefield
            .iter()
            .filter(|b| {
                b.card.is_land()
                    && (b.card.mana_abilities().next().is_some() || !b.card.mana_filters.is_empty())
            })
            .count();
        let excess = lands.len() > 3
            || lands.len() > 2 && on_board > 0
            || lands.len() > 1 && on_board > 2
            || !lands.is_empty() && on_board > 5;
        if excess {
            return lands.first().copied();
        }
        let available = on_board + usize::from(!lands.is_empty());
        if let Some(&i) = valid
            .iter()
            .filter(|&&i| !avoid(i) && p.hand[i].printed_mana_value() as usize > available)
            .min_by_key(|&&i| std::cmp::Reverse(p.hand[i].printed_mana_value()))
        {
            return Some(i);
        }
        if lands.len() == valid.len() {
            return lands.iter().copied().min_by_key(|&i| {
                let card = &p.hand[i];
                let duplicates = lands
                    .iter()
                    .filter(|&&j| p.hand[j].name == card.name)
                    .count();
                (
                    card.has_type("Creature"),
                    !card.has_type("Basic"),
                    std::cmp::Reverse(duplicates),
                )
            });
        }
        valid.into_iter().min_by_key(|&i| {
            let card = &p.hand[i];
            let class = if card.has_type("Artifact") || card.has_type("Enchantment") {
                0
            } else if card.has_type("Creature") {
                1
            } else {
                2
            };
            (avoid(i), class, deploy_value(card))
        })
    }
}
