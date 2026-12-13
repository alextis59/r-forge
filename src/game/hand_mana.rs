//! Mana abilities paid by exiling their source from hand (the two Spirit Guides).
use super::{Game, Outcome, PaymentPlan, Player, Restrictions, Seat};
use crate::mana::PoolMana;

impl PaymentPlan {
    pub(super) fn exiles_before(&self, index: usize) -> usize {
        self.hand_exiles.partition_point(|&i| i < index)
    }
}

impl Player<'_> {
    pub(super) fn plan_hand_mana(
        &self,
        limits: Restrictions,
        pay: impl Fn(&[PoolMana]) -> Option<PaymentPlan>,
    ) -> Option<PaymentPlan> {
        let eligible = |i: usize| {
            Some(i) != limits.protected_hand_card && !limits.protected_discards.contains(&i)
        };
        let mut sources = self
            .hand
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                c.hand_exile_mana
                    .filter(|_| eligible(i))
                    .map(|color| (color, i))
            })
            .peekable();
        sources.peek()?;
        let mut colors = std::collections::BTreeMap::<u8, Vec<usize>>::new();
        for (color, i) in sources {
            colors.entry(color).or_default().push(i);
        }
        let colors = colors.into_iter().collect::<Vec<_>>();
        let count = colors.iter().map(|(_, group)| group.len()).sum::<usize>();
        let budget = count.min(
            (0..self.hand.len())
                .filter(|&i| eligible(i))
                .count()
                .saturating_sub(limits.extra_cards_to_keep),
        );
        if budget == 0 {
            return None;
        }
        let mut pool = self.mana_pool.clone();
        for (color, group) in &colors {
            pool.extend(std::iter::repeat_n(PoolMana::from(*color), group.len()));
        }
        // Even with every Guide available the spell may require a color the hand can't produce.
        let mut all = pay(&pool)?;
        pool.truncate(self.mana_pool.len());
        for n in 1..=budget {
            if n == count {
                all.hand_exiles = colors
                    .iter()
                    .flat_map(|(_, cards)| cards.iter().copied())
                    .collect();
                all.hand_exiles.sort_unstable();
                return Some(all);
            }
            if let Some(mut plan) = select(&colors, n, &mut pool, &pay) {
                plan.hand_exiles.sort_unstable();
                return Some(plan);
            }
        }
        None
    }
}

// Equal-color copies are interchangeable for payment. Try each distribution only once.
fn select(
    colors: &[(u8, Vec<usize>)],
    remaining: usize,
    pool: &mut Vec<PoolMana>,
    pay: &impl Fn(&[PoolMana]) -> Option<PaymentPlan>,
) -> Option<PaymentPlan> {
    if remaining == 0 {
        return pay(pool);
    }
    let ((color, group), rest) = colors.split_first()?;
    let rest_count = rest.iter().map(|(_, v)| v.len()).sum();
    for take in remaining.saturating_sub(rest_count)..=remaining.min(group.len()) {
        let old = pool.len();
        pool.extend(std::iter::repeat_n(PoolMana::from(*color), take));
        let result = select(rest, remaining - take, pool, pay);
        pool.truncate(old);
        if let Some(mut plan) = result {
            plan.hand_exiles.extend_from_slice(&group[..take]);
            return Some(plan);
        }
    }
    None
}

impl Game<'_> {
    pub(super) fn exile_mana_source_from_hand(&mut self, seat: Seat, index: usize) {
        let card = self.player_mut(seat).hand.remove(index);
        self.move_card(seat, card, super::Destination::Exile);
    }

    /// Activate from hand while the player has priority or is paying a cost. Mana abilities resolve immediately.
    pub fn activate_hand_exile_mana(
        &mut self,
        seat: Seat,
        index: usize,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player_mut(seat);
        let color = p
            .hand
            .get(index)
            .and_then(|c| c.hand_exile_mana)
            .ok_or("missing hand-exile mana ability")?;
        self.exile_mana_source_from_hand(seat, index);
        self.player_mut(seat).mana_pool.push(PoolMana::from(color));
        self.check_losses();
        Ok(())
    }
}
