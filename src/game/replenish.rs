//! Forge's graveyard enchantment plan, including the piles it requests from Intuition.
use super::{Card, Player, dredge::has_linked_effect};
use crate::ability::field;
use std::{collections::BTreeSet, sync::Arc};

#[derive(Clone, Default, Debug, Eq, PartialEq)]
pub struct Plan {
    pub strength: usize,
    payoffs: Arc<[Box<str>]>,
    enablers: Arc<[Box<str>]>,
}

fn value(card: &Card) -> i64 {
    if card.has_type("Enchantment") && !card.has_type("Aura") && !card.has_type("Land") {
        50 + 30 * i64::from(card.printed_mana_value())
    } else {
        0
    }
}
fn recursion(card: &Card) -> bool {
    !card.has_type("Creature")
        && card.script.contains("Enchantment")
        && has_linked_effect(card.script, true, |op, line| {
            matches!(op, "ChangeZone" | "ChangeZoneAll")
                && field(line, "Origin").is_some_and(|o| o.contains("Graveyard"))
                && field(line, "Destination") == Some("Battlefield")
                && field(line, "ChangeType")
                    .is_some_and(|ty| ty.contains("Enchantment") && !ty.contains("Aura"))
        })
}
fn filler(card: &Card) -> bool {
    let front = card.script.split("ALTERNATE").next().unwrap_or_default();
    front.lines().any(|line| {
        line.starts_with("K:Cycling:")
            || line
                .strip_prefix("A:")
                .is_some_and(|ability| field(ability, "AILogic") == Some("Intuition"))
    }) || has_linked_effect(front, true, |op, line| {
        matches!(op, "Discard" | "Mill")
            && field(line, "ValidTgts").is_none()
            && field(line, "Defined").unwrap_or("You").contains("You")
    })
}
impl Plan {
    pub(crate) fn description<'a: 'c, 'c>(
        cards: impl Iterator<Item = &'c Card<'a>>,
        report: &crate::deck_plan::report::Details,
    ) -> String {
        let mut names = BTreeSet::new();
        let (mut enchantments, mut fillers) = (0, 0);
        for c in cards.filter(|c| !c.is_token && !c.is_land()) {
            if recursion(c) {
                names.insert(c.name);
            } else {
                enchantments += usize::from(value(c) > 0);
                fillers += usize::from(filler(c));
            }
        }
        format!(
            "payoff={}, enchantments={enchantments}, fillers={fillers}",
            report.names(&names)
        )
    }

    pub(crate) fn detect<'a, 'c>(cards: impl Iterator<Item = &'c Card<'a>> + Clone) -> Self
    where
        'a: 'c,
    {
        let cards = cards.filter(|c| !c.is_token && !c.has_type("Land"));
        if !cards.clone().any(recursion) {
            return Self::default();
        }
        let (mut payoff_names, mut enablers) = (BTreeSet::new(), BTreeSet::new());
        let (mut payoffs, mut enchantments, mut fillers) = (0, 0, 0);
        for c in cards {
            if recursion(c) {
                payoffs += 1;
                payoff_names.insert(c.name);
            } else {
                enchantments += usize::from(value(c) > 0);
                if filler(c) {
                    fillers += 1;
                    enablers.insert(c.name);
                }
            }
        }
        if payoffs < 2 || enchantments < 8 || fillers < 4 {
            return Self::default();
        }
        Self {
            strength: 30 + 4 * payoffs.min(4) + 2 * enchantments.min(16) + 2 * fillers.min(10),
            payoffs: payoff_names.into_iter().map(Box::from).collect(),
            enablers: enablers.into_iter().map(Box::from).collect(),
        }
    }
    pub fn payoff(&self, name: &str) -> bool {
        self.payoffs
            .binary_search_by(|n| n.as_ref().cmp(name))
            .is_ok()
    }
    pub fn enabler(&self, name: &str) -> bool {
        self.enablers
            .binary_search_by(|n| n.as_ref().cmp(name))
            .is_ok()
    }
    pub fn must_wait(&self, p: &Player, c: &Card) -> bool {
        self.payoff(c.name) && p.graveyard.iter().map(value).sum::<i64>() < 300
    }
    pub(super) fn tutor_graveyard_gain<'a, 'b: 'a>(
        &self,
        p: &Player,
        picks: impl Iterator<Item = &'a Card<'b>>,
    ) -> i64 {
        if self.strength == 0 {
            return 0;
        }
        let mut total = 0;
        let mut least = i64::MAX;
        for c in picks {
            let v = value(c);
            total += v;
            least = least.min(v);
        }
        if least == i64::MAX {
            return 0;
        }
        let share = if p.hand.iter().any(|c| self.payoff(c.name)) {
            65
        } else {
            25
        };
        ((total - least) * share / 100).min(300)
    }
    pub fn progress(&self, p: &Player) -> i64 {
        if self.strength == 0 {
            return 0;
        }
        let share = if p.hand.iter().any(|c| self.payoff(c.name)) {
            65
        } else if p.library.iter().any(|c| self.payoff(c.name)) {
            25
        } else {
            return 0;
        };
        (p.graveyard.iter().map(value).sum::<i64>() * share / 100).min(350)
    }
    /// Indices into the presented pool. Equal-value cards retain the pool's original order.
    pub fn tutor_picks(&self, p: &Player, pool: &[Card], count: usize) -> Option<Vec<usize>> {
        if self.strength == 0 || count == 0 || count > pool.len() {
            return None;
        }
        let payoff = pool.iter().position(|c| self.payoff(c.name));
        let mut eligible: Vec<_> = pool
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let v = value(c);
                (v > 0 && !self.payoff(c.name)).then_some((i, v))
            })
            .collect();
        eligible.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
        if count == 1 {
            if payoff.is_some() && !p.hand.iter().any(|c| self.payoff(c.name)) {
                return payoff.map(|i| vec![i]);
            }
            return eligible.first().map(|&(i, _)| vec![i]);
        }
        let mut names = BTreeSet::new();
        let mut picks: Vec<_> = eligible
            .iter()
            .map(|&(i, _)| i)
            .filter(|&i| names.insert(pool[i].name))
            .take(count)
            .collect();
        for i in eligible.into_iter().map(|(i, _)| i).chain(payoff) {
            if picks.len() == count {
                break;
            }
            if !picks.contains(&i) {
                picks.push(i);
            }
        }
        (picks.len() == count).then_some(picks)
    }
    pub fn preferred_discards(
        &self,
        p: &Player,
        options: &[Card],
        count: usize,
    ) -> Option<Vec<usize>> {
        if self.strength == 0 || count == 0 || count > options.len() {
            return None;
        }
        let lands = p.battlefield.iter().filter(|b| b.card.is_land()).count();
        let mut ranked: Vec<_> = options
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let points = if self.payoff(c.name) {
                    -1000
                } else if c.has_type("Land") {
                    if lands >= 5 { 15 } else { -200 }
                } else {
                    let worth = value(c);
                    if worth > 0 { 100 + worth } else { 0 }
                };
                (i, points)
            })
            .collect();
        ranked.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
        (ranked[count - 1].1 > 0).then(|| ranked.into_iter().take(count).map(|(i, _)| i).collect())
    }
}
