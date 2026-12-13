//! Discarding a card to transmute or typecycle pays a cost before the library is searched.
use super::{
    Card, Destination, Effect, Game, LibraryTutor, ManaCost, Outcome, PaymentPlan, Restrictions,
    Seat, StackItem,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Filter<'a> {
    ManaValue(u32),
    BasicPlainsOrSmallCreature(u32),
    Type(&'a str),
}

impl Filter<'_> {
    pub fn matches(self, card: &Card) -> bool {
        match self {
            Self::ManaValue(n) => card.printed_mana_value() == n,
            Self::BasicPlainsOrSmallCreature(n) => {
                (card.has_type("Plains") && card.has_type("Basic"))
                    || (card.has_type("Creature") && card.printed_mana_value() <= n)
            }
            Self::Type(ty) => super::validity::library_card_matches(card, ty),
        }
    }

    pub fn lands_only(self) -> bool {
        matches!(self, Self::Type(ty) if ty.split('.').any(|t| matches!(t, "Basic"|"Land"|"Plains"|"Island"|"Swamp"|"Mountain"|"Forest"|"Wastes")))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandSearch<'a> {
    pub cost: ManaCost,
    pub filter: Filter<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TutorAbility<'a> {
    Spell(LibraryTutor<'a>),
    Hand(HandSearch<'a>),
}

impl<'a> TutorAbility<'a> {
    pub fn spell(card: &Card<'a>) -> Option<Self> {
        card.spell.iter().find_map(|e| match e {
            Effect::LibraryTutor(rule) => Some(Self::Spell(*rule)),
            _ => None,
        })
    }
    fn pick_count(self) -> usize {
        match self {
            Self::Spell(LibraryTutor::Intuition) => 3,
            Self::Spell(LibraryTutor::ToTop { count, .. }) => usize::from(count),
            _ => 1,
        }
    }
    pub fn is_library_tutor(self) -> bool {
        match self {
            Self::Hand(a) => !a.filter.lands_only(),
            Self::Spell(LibraryTutor::MatchingToHand(types)) => !Filter::Type(types).lands_only(),
            _ => true,
        }
    }
    pub fn is_hand_ability(self) -> bool {
        matches!(self, Self::Hand(_))
    }
    pub fn pool<'p>(
        self,
        host: &Card<'a>,
        library: &'p [Card<'a>],
    ) -> impl Iterator<Item = &'p Card<'a>> {
        let host_name = host.name;
        library.iter().rev().filter(move |c| {
            c.name != host_name
                && match self {
                    Self::Spell(rule) => rule.allows(c),
                    Self::Hand(rule) => rule.filter.matches(c),
                }
        })
    }
}

impl<'a> Game<'a> {
    fn hand_search_payment(
        &self,
        seat: Seat,
        index: usize,
        ability: usize,
    ) -> Option<(HandSearch<'a>, PaymentPlan)> {
        let p = self.player(seat);
        let host = p
            .hand
            .get(index)
            .filter(|c| self.nonmana_activation_allowed(c))?;
        let rule = *host.hand_searches.get(ability)?;
        if self.outcome != Outcome::InProgress
            || matches!(rule.filter, Filter::ManaValue(_))
                && (seat != self.active || !self.main_with_priority())
        {
            return None;
        }
        let payment = p.pay_ability(
            rule.cost,
            0,
            Restrictions {
                protected_hand_card: Some(index),
                zone_ability: Some(host),
                ..Default::default()
            },
        )?;
        Some((rule, payment))
    }

    pub fn activate_hand_search(
        &mut self,
        seat: Seat,
        index: usize,
        ability: usize,
    ) -> Result<(), &'static str> {
        let (rule, payment) = self
            .hand_search_payment(seat, index, ability)
            .ok_or("cannot activate hand search")?;
        let host = self.player(seat).hand[index].name;
        let index = index - payment.exiles_before(index);
        self.stack
            .activate(seat, StackItem::HandSearch(seat, rule.filter, host));
        self.spend_mana_sources(seat, payment);
        let card = self.player_mut(seat).hand.remove(index);
        self.discard_one(seat, card);
        self.stack_pending_triggers();
        self.check_losses();
        Ok(())
    }

    /// The player may fail a search of the hidden library for a card with specified characteristics.
    pub fn resolve_hand_search(&mut self, depth: Option<usize>) -> Result<(), &'static str> {
        let Some(&StackItem::HandSearch(seat, filter, _)) = self.stack.last() else {
            return Err("expected a hand search");
        };
        if let Some(d) = depth
            && !self
                .player(seat)
                .library
                .iter()
                .rev()
                .nth(d)
                .is_some_and(|c| filter.matches(c))
        {
            return Err("invalid hand search choice");
        }
        self.stack.pop();
        self.finish_hand_search(seat, depth);
        self.check_losses();
        Ok(())
    }

    /// Pay the entry trigger's optional discard and choose a library depth after payment.
    /// Paying and failing to find a creature still shuffles the library.
    pub fn resolve_discard_to_search(
        &mut self,
        discard: Option<usize>,
        depth: Option<usize>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Entry { trigger, .. })
            if matches!(trigger.action, super::EntryAction::DiscardToSearch(_)))
        {
            return Err("expected a discard to search trigger");
        }
        let mut next = self.clone();
        next.resolve_top_choices(
            super::ResolutionChoice::DiscardToSearch { discard, depth },
            None,
        )?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn discard_to_search(
        &mut self,
        seat: Seat,
        filter: Filter<'a>,
        host: &str,
        selection: super::ResolutionChoice,
    ) -> Result<(), &'static str> {
        let (discard, explicit_depth) = match selection {
            super::ResolutionChoice::DiscardToSearch { discard, depth } => (discard, Some(depth)),
            _ if self.player(seat).library.iter().any(|c| filter.matches(c)) => {
                (self.board_discard_for_ai(seat), None)
            }
            _ => return Ok(()),
        };
        let Some(i) = discard else {
            if explicit_depth.flatten().is_some() {
                return Err("search requires a discard");
            }
            return Ok(());
        };
        self.discard_cards(seat, 1, &[i])?;
        let depth =
            explicit_depth.unwrap_or_else(|| self.hand_search_pick(seat, filter, host, false));
        if let Some(d) = depth
            && !self
                .player(seat)
                .library
                .iter()
                .rev()
                .nth(d)
                .is_some_and(|c| filter.matches(c))
        {
            return Err("invalid hand search choice");
        }
        self.finish_hand_search(seat, depth);
        Ok(())
    }

    pub(super) fn finish_hand_search(&mut self, seat: Seat, depth: Option<usize>) {
        if let Some(d) = depth {
            let name = self.searched_card_to_hand(seat, d);
            self.log_reveal(super::GameLogEntry::Revealed {
                player: seat,
                name: name.into(),
            });
        }
        self.shuffle_library(seat);
    }

    fn searched_card_to_hand(&mut self, seat: Seat, depth: usize) -> &'a str {
        let p = self.player_mut(seat);
        let card = p.library.remove(p.library.len() - 1 - depth);
        let (name, id) = (card.name, card.game_id);
        self.move_search_result(seat, card, Destination::Hand);
        let turn = self.turn;
        if let Some(c) = self
            .player_mut(seat)
            .hand
            .last_mut()
            .filter(|c| c.game_id == id)
        {
            c.seen_in_hand_by = Some((seat.opponent(), turn));
        }
        name
    }
    pub(super) fn basic_lands_to_hand(
        &mut self,
        seat: Seat,
        limit: u16,
        selected: Option<&[usize]>,
    ) -> Result<(), &'static str> {
        if let Some(depths) = selected {
            let library = &self.player(seat).library;
            if depths.len() > usize::from(limit)
                || depths.iter().enumerate().any(|(i, d)| {
                    depths[..i].contains(d)
                        || !library
                            .iter()
                            .rev()
                            .nth(*d)
                            .is_some_and(|c| c.is_land() && c.has_type("Basic"))
                })
            {
                return Err("invalid basic land selection");
            }
        }
        let mut explicit = selected.unwrap_or_default().to_vec();
        explicit.sort_unstable_by(|a, b| b.cmp(a));
        for i in 0..usize::from(limit) {
            let next = if selected.is_some() {
                explicit.get(i).copied()
            } else {
                self.choose_basic_land(seat)
            };
            let Some(depth) = next else { break };
            let name = self.searched_card_to_hand(seat, depth);
            self.log_reveal(super::GameLogEntry::Revealed {
                player: seat,
                name: name.into(),
            });
        }
        self.shuffle_library(seat);
        Ok(())
    }

    pub fn planned_tutor_cards(
        &self,
        seat: Seat,
        pool: Option<&[&Card<'a>]>,
        n: usize,
    ) -> Option<Vec<usize>> {
        let cards = pool?;
        if n == 0 || cards.is_empty() {
            return None;
        }
        let p = self.player(seat);
        if n == 1
            && let Some(i) = self.storm_tutor_pick(seat, cards.iter().copied(), false)
        {
            return Some(vec![i]);
        }
        if let Some(indices) = self.madness_tutor_picks(seat, cards.iter().copied(), n) {
            return Some(indices);
        }
        if p.deck_plan.replenish.strength > 0 {
            let pool = cards.iter().map(|c| (*c).clone()).collect::<Vec<_>>();
            if let Some(indices) = p.deck_plan.replenish.tutor_picks(p, &pool, n) {
                return Some(indices);
            }
        }
        if n != 1 {
            return None;
        }
        let present = |name: &str| {
            p.hand.iter().any(|c| c.display_name() == name)
                || p.battlefield.iter().any(|b| b.card.display_name() == name)
        };
        if let Some(plan) = &p.commander_plan
            && let Some(i) = cards
                .iter()
                .position(|c| plan.key_card(c.name) && !present(c.name))
        {
            return Some(vec![i]);
        }
        if p.deck_plan.archetype != crate::opening_hand::Archetype::Ramp {
            return None;
        }
        let sources = p
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() || b.card.mana_abilities().next().is_some())
            .count() as i64;
        let stuck = p
            .hand
            .iter()
            .filter(|c| !c.is_land())
            .map(|c| i64::from(c.printed_mana_value()))
            .max()
            .unwrap_or(0);
        let mut best = None;
        let mut best_score = 0;
        for (i, c) in cards.iter().enumerate().filter(|(_, c)| !c.is_land()) {
            let mana = i64::from(c.printed_mana_value());
            let source = c.mana_abilities().next().is_some();
            let score = if source && sources < 7 && mana <= sources + 1 {
                100 - 10 * mana + if stuck > sources + 1 { 50 } else { 0 }
            } else if !source && sources >= 4 && mana <= sources + 2 {
                60 + 8 * mana + crate::state_evaluator::creature_score(c, None).unwrap_or(0) / 20
            } else {
                0
            };
            let score = score - if score > 0 && present(c.name) { 60 } else { 0 };
            if score > best_score {
                best_score = score;
                best = Some(vec![i]);
            }
        }
        best
    }
    pub fn tutor_has_plan_target(
        &self,
        seat: Seat,
        host: &Card<'a>,
        tutor: TutorAbility<'a>,
    ) -> bool {
        if !tutor.is_library_tutor() {
            return false;
        }
        let cards: Vec<_> = tutor.pool(host, &self.player(seat).library).collect();
        self.planned_tutor_cards(seat, Some(&cards), tutor.pick_count())
            .is_some()
    }
    pub fn tutor_bonus(
        &self,
        seat: Seat,
        host: &Card<'a>,
        tutor: TutorAbility<'a>,
        weight: u32,
    ) -> i64 {
        if weight == 0 || !tutor.is_library_tutor() {
            return 0;
        }
        let p = self.player(seat);
        let cards: Vec<_> = tutor.pool(host, &p.library).collect();
        let value =
            if let Some(picks) = self.planned_tutor_cards(seat, Some(&cards), tutor.pick_count()) {
                let base = if matches!(
                    tutor,
                    TutorAbility::Spell(LibraryTutor::ToTop { .. } | LibraryTutor::Intuition)
                ) {
                    90
                } else {
                    120
                };
                base.max(
                    p.deck_plan
                        .replenish
                        .tutor_graveyard_gain(p, picks.iter().map(|&i| cards[i])),
                )
            } else if !tutor.is_hand_ability() && cards.iter().any(|c| !c.is_land()) {
                20
            } else {
                0
            };
        value * i64::from(weight) / 100
    }

    pub fn planned_tutor_card(&self, seat: Seat, pool: &[&Card<'a>]) -> Option<usize> {
        self.planned_tutor_cards(seat, Some(pool), 1)?
            .into_iter()
            .next()
    }

    fn hand_search_pick(
        &self,
        seat: Seat,
        filter: Filter<'_>,
        host: &str,
        planned_only: bool,
    ) -> Option<usize> {
        let p = self.player(seat);
        let pool: Vec<_> = p
            .library
            .iter()
            .rev()
            .enumerate()
            .filter(|(_, c)| filter.matches(c))
            .collect();
        let planned_pool: Vec<_> = pool.iter().filter(|(_, c)| c.name != host).collect();
        let cards: Vec<_> = planned_pool.iter().map(|(_, c)| *c).collect();
        if let Some(i) = self.planned_tutor_card(self.library_search_controller(seat), &cards) {
            return Some(planned_pool[i].0);
        }
        if planned_only {
            return None;
        }
        pool.into_iter()
            .max_by_key(|&(d, c)| {
                (
                    crate::state_evaluator::deploy_value(c),
                    std::cmp::Reverse(d),
                )
            })
            .map(|(d, _)| d)
    }

    pub(super) fn finish_preferred_hand_search(
        &mut self,
        seat: Seat,
        filter: Filter<'_>,
        host: &str,
    ) {
        let depth = if filter.lands_only() {
            self.hand_search_pick(seat, filter, host, true).or_else(|| {
                let candidates = self
                    .player(seat)
                    .library
                    .iter()
                    .rev()
                    .enumerate()
                    .filter_map(|(depth, card)| filter.matches(card).then_some(depth))
                    .collect::<Vec<_>>();
                self.choose_dig_depth(seat, &candidates)
            })
        } else {
            self.hand_search_pick(seat, filter, host, false)
        };
        self.finish_hand_search(seat, depth);
    }

    pub fn tutor_has_use(&self, seat: Seat, index: usize, tutor: TutorAbility<'a>) -> bool {
        let p = self.player(seat);
        let Some(host) = p.hand.get(index) else {
            return false;
        };
        match tutor {
            TutorAbility::Spell(LibraryTutor::MatchingToHand(_)) => {
                tutor.pool(host, &p.library).next().is_some()
            }
            TutorAbility::Spell(_) => tutor.pool(host, &p.library).any(|c| !c.is_land()),
            TutorAbility::Hand(rule) => {
                let Some(ability) = host.hand_searches.iter().position(|a| *a == rule) else {
                    return false;
                };
                let Some((_, payment)) = self.hand_search_payment(seat, index, ability) else {
                    return false;
                };
                let useful = if rule.filter.lands_only() {
                    !p.hand.iter().any(Card::is_land)
                        && p.battlefield.iter().filter(|b| b.card.is_land()).count() < 7
                        && tutor.pool(host, &p.library).next().is_some()
                } else {
                    self.hand_search_pick(seat, rule.filter, host.name, true)
                        .is_some()
                };
                useful
                    && self.preserves_main_casts(seat, Some(index), |g| {
                        g.spend_mana_sources(seat, payment)
                    })
            }
        }
    }
}
