//! Sacrifice lands and search as a single resolving spell.
use super::{
    Card, Destination, Effect, Game, LandTypeEffect, ResolutionChoice, Seat, StackItem, Target,
};
use std::{cmp::Reverse, collections::HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sacrifices {
    Any,
    Fixed(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchCount {
    Sacrificed,
    Fixed(u16),
    PowerFour,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub(crate) sacrifices: Sacrifices,
    pub(crate) basic_only: bool,
    pub(crate) count: SearchCount,
}

impl Rule {
    fn accepts(self, card: &Card) -> bool {
        card.is_land() && (!self.basic_only || card.has_type("Basic"))
    }

    fn searches_for_combo(self) -> bool {
        self.count == SearchCount::Sacrificed && !self.basic_only
    }
}

struct Plan {
    sacrifices: Vec<u64>,
    depths: Vec<usize>,
    damage: u32,
}

fn is_valakut(card: &Card) -> bool {
    card.name == "Valakut, the Molten Pinnacle" && card.entry_triggers().next().is_some()
}

impl Game<'_> {
    /// Choose lands to sacrifice and library depths (zero is the top card).
    pub fn resolve_land_exchange(
        &mut self,
        sacrifices: &[u64],
        depths: &[usize],
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Spell(s)) if s.card.spell.iter().any(|e| matches!(e, Effect::ExchangeLands(_)))
        ) {
            return Err("expected a spell that sacrifices lands and searches");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::LandExchange(sacrifices, depths), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn exchange_lands(
        &mut self,
        seat: Seat,
        rule: Rule,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        let mut lands: Vec<_> = p
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.can_be_sacrificed())
            .collect();
        let required = match rule.sacrifices {
            Sacrifices::Any => None,
            Sacrifices::Fixed(n) => Some(usize::from(n).min(lands.len())),
        };
        let plan;
        let automatic;
        let (sacrifices, depths) = match choice {
            ResolutionChoice::LandExchange(sacrifices, depths) => (sacrifices, Some(depths)),
            _ if rule.searches_for_combo() => {
                plan = self.valakut_exchange(seat);
                plan.as_ref().map_or((&[][..], None), |p| {
                    (p.sacrifices.as_slice(), Some(p.depths.as_slice()))
                })
            }
            _ => {
                lands.sort_by_cached_key(|b| crate::state_evaluator::sacrifice_value(b));
                automatic = lands
                    .iter()
                    .take(required.unwrap_or(0))
                    .map(|b| b.id)
                    .collect::<Vec<_>>();
                (automatic.as_slice(), None)
            }
        };
        let ids: HashSet<_> = sacrifices.iter().copied().collect();
        if ids.len() != sacrifices.len()
            || required.is_some_and(|count| count != ids.len())
            || ids.iter().any(|id| !lands.iter().any(|b| b.id == *id))
        {
            return Err("choose the required number of distinct lands you control");
        }
        let moved: Vec<_> = self
            .player_mut(seat)
            .battlefield
            .extract_if(.., |b| ids.contains(&b.id))
            .map(|body| (seat, body))
            .collect();
        let count = moved.len();
        self.leave_together(moved, Destination::Graveyard);
        let max = match rule.count {
            SearchCount::Sacrificed => count,
            SearchCount::Fixed(n) => usize::from(n),
            SearchCount::PowerFour => {
                self.refresh_characteristics();
                if self
                    .player(seat)
                    .battlefield
                    .iter()
                    .any(|b| b.power_toughness().is_some_and(|(p, _)| p >= 4))
                {
                    3
                } else {
                    2
                }
            }
        };
        let library = &self.player(seat).library;
        if !library.is_empty() {
            self.priority_barrier("Information revealed");
        }
        if let Some(depths) = depths {
            let library = &self.player(seat).library;
            let mut seen = HashSet::with_capacity(depths.len().min(max));
            if depths.len() > max
                || !depths.iter().all(|&depth| {
                    seen.insert(depth)
                        && library
                            .iter()
                            .rev()
                            .nth(depth)
                            .is_some_and(|c| rule.accepts(c))
                })
            {
                return Err("choose distinct eligible land cards within the search limit");
            }
            self.enter_library_choices(seat, depths, true);
        } else {
            let restrictions = self.graveyard_and_library_entries();
            let mut depths = Vec::new();
            for _ in 0..max {
                let Some(depth) = self.choose_search_card(seat, |depth, card| {
                    !depths.contains(&depth) && rule.accepts(card) && restrictions.allows(card)
                }) else {
                    break;
                };
                depths.push(depth);
            }
            self.enter_library_choices(seat, &depths, true);
        }
        self.shuffle_library(seat);
        Ok(())
    }

    pub(crate) fn hold_land_exchange(&self, seat: Seat, card: &Card) -> bool {
        card.spell.iter().any(
            |effect| matches!(effect, Effect::ExchangeLands(rule) if rule.searches_for_combo()),
        ) && !self.valakut_exchange(seat).is_some_and(|plan| {
            let opponent = seat.opponent();
            let target = Target::Player(opponent);
            !self.loss_prevented(opponent)
                && self.damage_targets(seat, 0).any(|t| t == target)
                && self.life_loss_from_damage(opponent, plan.damage)
                    >= i64::from(self.player(opponent).life)
        })
    }

    fn valakut_exchange(&self, seat: Seat) -> Option<Plan> {
        let p = self.player(seat);
        let existing = p.battlefield.iter().filter(|b| is_valakut(&b.card)).count();
        let lands = p.battlefield.iter().filter(|b| b.card.is_land());
        let mountains_in_play = lands
            .clone()
            .filter(|b| b.card.has_type("Mountain"))
            .count();
        let (other, mountains): (Vec<_>, Vec<_>) = lands
            .filter(|b| !is_valakut(&b.card) && b.can_be_sacrificed())
            .partition(|b| !b.card.has_type("Mountain"));
        let mut lands = other.iter().chain(&mountains).map(|b| b.id);
        let slots = lands.clone().count();
        let restrictions = self.graveyard_and_library_entries();
        let library = p
            .library
            .iter()
            .rev()
            .enumerate()
            .filter(|(_, c)| c.is_land() && restrictions.allows(c));
        let mountain_depths: Vec<_> = library
            .clone()
            .filter_map(|(depth, c)| c.has_type("Mountain").then_some(depth))
            .collect();
        let moon = self.seats().iter().any(|&s| {
            self.player(s)
                .battlefield
                .iter()
                .any(|b| b.card.land_type_effect == Some(LandTypeEffect::NonbasicMountains))
        });
        let valakut_depths: Vec<_> = library
            .filter_map(|(depth, c)| (!moon && is_valakut(c)).then_some(depth))
            .collect();
        let (damage, new_sources, new_mountains) = (0..=valakut_depths.len().min(slots))
            .filter_map(|sources| {
                let fetched = (slots - sources).min(mountain_depths.len());
                let sacrificed = (sources + fetched).saturating_sub(other.len());
                let remaining = mountains_in_play.saturating_sub(sacrificed);
                let damage = (existing + sources) * fetched * 3;
                (damage > 0 && remaining + fetched >= 6).then_some((damage, sources, fetched))
            })
            .max_by_key(|&(damage, sources, fetched)| (damage, Reverse(sources + fetched)))?;
        Some(Plan {
            sacrifices: lands.by_ref().take(new_sources + new_mountains).collect(),
            depths: valakut_depths[..new_sources]
                .iter()
                .chain(&mountain_depths[..new_mountains])
                .copied()
                .collect(),
            damage: u32::try_from(damage).unwrap_or(u32::MAX),
        })
    }
}
