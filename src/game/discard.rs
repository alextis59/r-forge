//! Choosing cards to discard after draws, at cleanup, or to pay an activation cost.
use super::{Card, CastCosts, CastFrom, Game, Seat, StackItem, Target, TokenCount, TokenEffect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscardFee {
    Mana(crate::mana::ManaCost),
    Damage(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroupDiscard {
    Chosen(u16),
    Random(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DrawForDiscards {
    Controller,
    TargetOpponent,
    OneIfControllerDiscarded,
}

impl DrawForDiscards {
    pub(crate) fn count(self, game: &Game, caster: Seat, target: Target) -> usize {
        match self {
            Self::Controller => game.player(caster).discards_this_turn as usize,
            Self::TargetOpponent => match target {
                Target::Player(opponent) => game.player(opponent).discards_this_turn as usize,
                _ => 0,
            },
            Self::OneIfControllerDiscarded => {
                usize::from(game.player(caster).discards_this_turn > 0)
            }
        }
    }
}

impl Game<'_> {
    pub(crate) fn opponent_discard_draw_target(&self, caster: Seat, card: &Card) -> Option<Target> {
        self.opponents(caster)
            .filter(|&seat| self.player(seat).discards_this_turn > 0)
            .filter(|&seat| self.valid_target(caster, card, Target::Player(seat)))
            .max_by_key(|&seat| self.player(seat).discards_this_turn)
            .map(Target::Player)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscardAmount<'a> {
    Fixed(u16),
    PaidX,
    SpentColors,
    Delirium { enabled: u16, otherwise: u16 },
    UnlessSingle(u16, super::HandFilter<'a>),
    KeepX,
}
impl DiscardAmount<'_> {
    pub(super) fn count(self, hand: usize, x: u16, caster: &super::Player) -> usize {
        match self {
            Self::Fixed(n) | Self::UnlessSingle(n, _) => hand.min(usize::from(n)),
            Self::PaidX | Self::SpentColors => hand.min(usize::from(x)),
            Self::Delirium { enabled, otherwise } => hand.min(usize::from(
                if super::GraveyardCount::distinct_types(caster.graveyard.iter()) >= 4 {
                    enabled
                } else {
                    otherwise
                },
            )),
            Self::KeepX => hand.saturating_sub(usize::from(x)),
        }
    }
}

/// Convert hand indices chosen before announcing the cast to indices after moving the spell to the stack.
pub(super) fn cost_indices(
    hand: usize,
    source: CastFrom,
    count: usize,
    selected: &[usize],
) -> Result<Vec<usize>, &'static str> {
    if selected.len() != count {
        return Err("wrong number of cards for discard cost");
    }
    let mut result = Vec::with_capacity(count);
    for &index in selected {
        if index >= hand || source == CastFrom::Hand(index) {
            return Err("invalid additional-cost card");
        }
        let index = index - usize::from(matches!(source,CastFrom::Hand(i) if i < index));
        if result.contains(&index) {
            return Err("duplicate additional-cost card");
        }
        result.push(index);
    }
    Ok(result)
}
impl<'a> Game<'a> {
    pub fn resolve_discard_payment(&mut self, pay: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(),Some(super::StackItem::Spell(s)) if s.card.spell.iter().any(|e|matches!(e,super::Effect::DiscardRandom {fee:Some(_),..})))
        {
            return Err("expected spell offering payment to avoid a discard");
        }
        let mut next = self.clone();
        next.resolve_top_choices(super::ResolutionChoice::PayDiscardFee(pay), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn pay_discard_fee(
        &mut self,
        payer: Seat,
        fee: DiscardFee,
        cards: usize,
        host: &Card,
        source: super::damage::DamageSource,
        selection: super::ResolutionChoice,
    ) -> Result<bool, &'static str> {
        let explicit = match selection {
            super::ResolutionChoice::PayDiscardFee(pay) => Some(pay),
            _ => None,
        };
        if explicit == Some(false) || explicit.is_none() && cards == 0 {
            return Ok(false);
        }
        match fee {
            DiscardFee::Mana(cost) => {
                let Some(plan) = self.player(payer).pay_ability(cost, 0, Default::default()) else {
                    if explicit == Some(true) {
                        return Err("cannot pay to avoid discard");
                    }
                    return Ok(false);
                };
                self.spend_mana_sources(payer, plan);
            }
            DiscardFee::Damage(amount) => {
                let target = Target::Player(payer);
                if explicit.is_none() {
                    let p = self.player(payer);
                    if p.life_total_frozen() || host.is_named("Skullscorch") && p.hand.len() < 2 {
                        return Ok(false);
                    }
                    let mut trial = self.clone();
                    trial.deal_damage(target, amount, true, source);
                    let remaining = trial.player(payer).life;
                    let damage = p.life.saturating_sub(remaining).max(0);
                    if damage > p.life
                        || damage as usize > cards.saturating_mul(2)
                        || damage > 0 && remaining < 4 && !self.loss_prevented(payer)
                    {
                        return Ok(false);
                    }
                }
                self.deal_damage(target, amount, true, source);
            }
        }
        Ok(true)
    }

    pub(super) fn discard_random(&mut self, seat: Seat, count: usize) {
        let count = count.min(self.player(seat).hand.len());
        self.discard_batch(seat, |game| {
            for _ in 0..count {
                let i = game.rng.next() % game.player(seat).hand.len() as u64;
                let card = game.player_mut(seat).hand.remove(i as usize);
                game.move_discarded_card(seat, card);
            }
            count
        });
    }

    pub(super) fn discard_one(&mut self, seat: Seat, card: Card<'a>) {
        self.move_discarded_card(seat, card);
        self.queue_discard_batch(seat, 1);
    }

    pub(super) fn discard_many(&mut self, seat: Seat, cards: impl IntoIterator<Item = Card<'a>>) {
        self.discard_batch(seat, |game| {
            let mut count = 0;
            for card in cards {
                game.move_discarded_card(seat, card);
                count += 1;
            }
            count
        });
    }

    fn discard_batch(&mut self, seat: Seat, discard: impl FnOnce(&mut Game<'a>) -> usize) {
        let count = self.group_graveyard_moves(discard);
        self.queue_discard_batch(seat, count);
    }

    fn queue_discard_batch(&mut self, seat: Seat, count: usize) {
        if count == 0 || !self.player(seat).has_discard_batch_trigger {
            return;
        }
        let battlefield = &self.players[seat as usize].battlefield;
        if !battlefield
            .iter()
            .any(|body| !body.card.discard_batch_tokens.is_empty())
        {
            return;
        }
        let modifiers = self.source_trigger_modifiers(&[]);
        let amount = u16::try_from(count).unwrap_or(u16::MAX);
        let queued = &mut self.pending_triggers[seat as usize];
        for body in battlefield
            .iter()
            .filter(|body| !body.card.discard_batch_tokens.is_empty())
        {
            let repeats = modifiers.count(seat, body);
            for &effect in &*body.card.discard_batch_tokens {
                let effect = TokenEffect {
                    count: TokenCount::Fixed(amount),
                    ..effect
                };
                queued.extend(std::iter::repeat_n(
                    StackItem::Tokens(seat, body.card.edition, effect, 0),
                    repeats,
                ));
            }
        }
    }
    /// ComputerUtil's DiscardCost preference for an optional battlefield activation.
    pub(super) fn board_discard_for_ai(&self, seat: Seat) -> Option<usize> {
        let p = self.player(seat);
        if p.hand.is_empty() {
            return None;
        }
        if let Some(cards) = self.preferred_madness_discards(seat, 1) {
            return (p.hand.len() > 7 || self.end_step_before_untap(seat)).then_some(cards[0]);
        }
        let crucible = p
            .battlefield
            .iter()
            .any(|b| b.card.name == "Crucible of Worlds");
        let marked = p
            .hand
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let weight = crate::ability::svar(c.script, "DiscardMe")
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|v| (1..=6).contains(v))
                    .unwrap_or(0);
                let weight = weight.max(if crucible && c.is_land() { 3 } else { 0 });
                (weight > 0).then_some((weight, std::cmp::Reverse(i)))
            })
            .max();
        if let Some((_, std::cmp::Reverse(i))) = marked {
            return Some(i);
        }
        let lands = p.hand.iter().filter(|c| c.is_land()).count();
        if lands > 0 {
            let sources = p
                .battlefield
                .iter()
                .filter(|b| {
                    b.card.is_land()
                        && (p.effective_abilities(&b.card).next().is_some()
                            || !b.card.mana_filters.is_empty())
                })
                .count();
            let highest = p
                .hand
                .iter()
                .filter(|c| !c.is_land())
                .map(|c| c.printed_mana_value() as usize)
                .max()
                .unwrap_or(0)
                .max(6);
            if sources >= highest || sources + lands > 6 && lands > 1 {
                return p
                    .hand
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.is_land())
                    .max_by_key(|(i, c)| {
                        (
                            i32::from(c.has_type("Basic")) - 4 * i32::from(c.has_type("Creature")),
                            p.hand.iter().filter(|x| x.name == c.name).count(),
                            std::cmp::Reverse(*i),
                        )
                    })
                    .map(|(i, _)| i);
            }
        }
        p.hand
            .iter()
            .position(|c| {
                crate::ability::front(c.script).any(|l| {
                    ["K:Disturb:", "K:Escape:", "K:Flashback:"]
                        .iter()
                        .any(|key| l.starts_with(key))
                })
            })
            .or_else(|| {
                (p.hand.len() > 7
                    || self.phase == super::Phase::Combat
                        && self.combat_step == super::CombatStep::DeclareBlockers
                        && crate::duel::next_combat_danger(self, seat) == 2)
                    .then(|| self.choose_discards(seat, 1)[0])
            })
    }

    pub(super) fn optional_discard_payment(&self, seat: Seat, count: usize) -> Vec<usize> {
        match count {
            0 => Vec::new(),
            1 => self.board_discard_for_ai(seat).into_iter().collect(),
            _ => {
                let mut trial = self.clone();
                let mut original: Vec<_> = (0..self.player(seat).hand.len()).collect();
                let mut payment = Vec::new();
                for _ in 0..count {
                    let Some(i) = trial.board_discard_for_ai(seat) else {
                        break;
                    };
                    payment.push(original.remove(i));
                    trial.player_mut(seat).hand.remove(i);
                }
                payment
            }
        }
    }

    /// Pay a spell's additional discard cost with the specified cards in the pre-cast hand.
    pub fn cast_discarding(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        indices: &[usize],
    ) -> Result<(), &'static str> {
        self.cast_discarding_with_mana(caster, source, target, x, super::SpellMana::Auto, indices)
    }

    pub fn cast_discarding_with_mana(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        mana: super::SpellMana,
        indices: &[usize],
    ) -> Result<(), &'static str> {
        self.commit_cast(
            caster,
            source,
            target,
            CastCosts {
                x,
                mana,
                discards: Some(indices),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub fn unprotected_hand_for_discard(&self, seat: Seat) -> Vec<usize> {
        let p = self.player(seat);
        let mut safe = p.commander_plan.as_ref().map_or_else(
            || (0..p.hand.len()).collect(),
            |plan| plan.unprotected_hand(p),
        );
        safe.retain(|&i| !p.deck_plan.protects_from_discard(&p.hand[i]));
        safe
    }

    pub(super) fn choose_discards(&self, seat: Seat, count: usize) -> Vec<usize> {
        let p = self.player(seat);
        if count == p.hand.len() {
            return (0..count).collect();
        }
        if self.decision_controller(seat) != seat {
            let mut candidates: Vec<_> = (0..p.hand.len()).collect();
            candidates.sort_by_cached_key(|&index| {
                std::cmp::Reverse(crate::state_evaluator::deploy_value(&p.hand[index]))
            });
            candidates.truncate(count);
            return candidates;
        }
        if let Some(indices) = self.preferred_madness_discards(seat, count) {
            return indices;
        }
        if let Some(indices) = self.dredge_plan(seat).preferred_discards(p, &p.hand, count) {
            return indices;
        }
        if let Some(indices) = p.deck_plan.replenish.preferred_discards(p, &p.hand, count) {
            return indices;
        }
        if let Some(indices) = p.reanimator_discards(&p.hand, count) {
            return indices;
        }
        let safe = self.unprotected_hand_for_discard(seat);
        let mut selected = vec![];
        for i in safe.into_iter().rev().chain((0..p.hand.len()).rev()) {
            if selected.len() == count {
                break;
            }
            if !selected.contains(&i) {
                selected.push(i);
            }
        }
        selected
    }
    pub(super) fn resolve_discard_amount(
        &mut self,
        seat: Seat,
        amount: DiscardAmount,
        x: u16,
        choice: &mut Option<super::HandChoice<'_, 'a, '_>>,
    ) -> Result<(), &'static str> {
        let hand = &self.player(seat).hand;
        let count = amount.count(hand.len(), x, self.player(seat));
        if count == 0 {
            return Ok(());
        }
        let single_filter = match amount {
            DiscardAmount::UnlessSingle(_, filter) => Some(filter),
            _ => None,
        };
        let selected = match choice {
            Some(super::HandChoice::Discard(f)) => f(hand, count),
            _ if single_filter.is_none() && count == hand.len() => {
                self.discard_hand(seat);
                return Ok(());
            }
            _ => single_filter
                .and_then(|filter| {
                    hand.iter()
                        .enumerate()
                        .filter(|(_, c)| filter.eligible(c))
                        .min_by_key(|(_, c)| c.printed_mana_value())
                        .map(|(i, _)| vec![i])
                })
                .unwrap_or_else(|| self.choose_discards(seat, count)),
        };
        let single = matches!((single_filter, selected.as_slice()), (Some(filter), [i])
            if hand.get(*i).is_some_and(|c| filter.eligible(c)));
        self.discard_cards(seat, if single { 1 } else { count }, &selected)
    }

    pub(super) fn discard_cards(
        &mut self,
        seat: Seat,
        count: usize,
        indices: &[usize],
    ) -> Result<(), &'static str> {
        if indices.len() != count {
            return Err("wrong number of cards to discard");
        }
        if count == 0 {
            return Ok(());
        }
        let mut marks = vec![false; self.player(seat).hand.len()];
        for &i in indices {
            let mark = marks.get_mut(i).ok_or("discard index outside hand")?;
            if std::mem::replace(mark, true) {
                return Err("duplicate discard index");
            }
        }
        let hand = std::mem::take(&mut self.player_mut(seat).hand);
        self.discard_batch(seat, |game| {
            for (card, discard) in hand.into_iter().zip(marks) {
                if discard {
                    game.move_discarded_card(seat, card);
                } else {
                    game.player_mut(seat).hand.push(card);
                }
            }
            count
        });
        Ok(())
    }
    pub(super) fn discard_hand(&mut self, seat: Seat) {
        let hand = std::mem::take(&mut self.player_mut(seat).hand);
        self.discard_many(seat, hand);
    }
    pub(super) fn optional_discard_and_draw(
        &mut self,
        seat: Seat,
        maximum: u16,
        choice: super::ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        let indices = match choice {
            super::ResolutionChoice::DiscardForDraw(chosen)
                if chosen.len() <= usize::from(maximum) =>
            {
                chosen
            }
            super::ResolutionChoice::DiscardForDraw(_) => {
                return Err("too many cards selected for discard");
            }
            _ => &[],
        };
        self.discard_cards(seat, indices.len(), indices)?;
        self.draw_cards(seat, indices.len() as u16);
        Ok(())
    }

    /// Choose physical cards from the hand as it exists after the spell's earlier effects.
    /// Invalid choices leave the spell and the entire pre-resolution game state intact.
    pub(super) fn draw_then_discard(
        &mut self,
        seat: Seat,
        draw: u16,
        discard: u16,
        targeted: bool,
        choose: impl FnOnce(&Self, usize) -> Vec<usize>,
    ) -> Result<usize, &'static str> {
        if targeted && self.player(seat).protected_until_next_turn {
            return Ok(0);
        }
        self.draw_cards(seat, draw);
        let count = self.player(seat).hand.len().min(usize::from(discard));
        if count == 0 {
            return Ok(0);
        }
        let selected = choose(self, count);
        let hand = &self.player(seat).hand;
        let nonlands = selected
            .iter()
            .filter(|&&i| hand.get(i).is_some_and(|c| !c.is_land()))
            .count();
        self.discard_cards(seat, count, &selected)?;
        Ok(nonlands)
    }

    pub(super) fn discard_for_players_in_turn_order(
        &mut self,
        discard: GroupDiscard,
        choice: &mut Option<super::HandChoice<'_, 'a, '_>>,
    ) -> Result<(), &'static str> {
        if self.outcome != super::Outcome::InProgress {
            return Ok(());
        }
        let (amount, random) = match discard {
            GroupDiscard::Chosen(n) => (n, false),
            GroupDiscard::Random(n) => (n, true),
        };
        let mut selections = Vec::new();
        for seat in self.turn_order() {
            if self.player_result(seat) != Some(super::PlayerResult::Playing) {
                continue;
            }
            let hand_size = self.player(seat).hand.len();
            let count = usize::from(amount).min(hand_size);
            if count > 0 {
                let indices = match choice {
                    _ if random => {
                        let mut available: Vec<_> = (0..hand_size).collect();
                        (0..count)
                            .map(|_| {
                                let index = self.rng.below(available.len() as u64) as usize;
                                available.swap_remove(index)
                            })
                            .collect()
                    }
                    Some(super::HandChoice::GroupDiscard(choose)) => {
                        choose(seat, &self.player(seat).hand, count)
                    }
                    _ => self.choose_discards(seat, count),
                };
                selections.push((seat, count, indices));
            }
        }
        self.group_graveyard_moves(|game| {
            for (seat, count, indices) in selections {
                game.discard_cards(seat, count, &indices)?;
            }
            Ok(())
        })
    }

    pub(super) fn draw_then_discard_for_players(
        &mut self,
        draw: u16,
        discard: Option<GroupDiscard>,
        choice: &mut Option<super::HandChoice<'_, 'a, '_>>,
    ) -> Result<(), &'static str> {
        self.draw_for_players_in_turn_order(draw, |_| true);
        match discard {
            Some(discard) => self.discard_for_players_in_turn_order(discard, choice),
            None => Ok(()),
        }
    }

    fn has_group_discard_choice(&self) -> bool {
        match self.stack.last() {
            Some(super::StackItem::BoardAbility(pending)) => pending.has_group_discard_choice(),
            Some(super::StackItem::Entry { trigger, .. }) => matches!(
                trigger.action,
                super::EntryAction::DrawForEveryone {
                    discard: Some(GroupDiscard::Chosen(_)),
                    ..
                }
            ),
            Some(super::StackItem::Spell(spell)) => spell.card.spell.iter().any(|effect| {
                matches!(effect, super::Effect::EachDiscards(GroupDiscard::Chosen(_)))
            }),
            _ => false,
        }
    }

    /// Choose each player's discards from their hand after all the draws.
    /// A rejected choice leaves the game at its pre-resolution state.
    pub fn resolve_top_choosing_group_discards(
        &mut self,
        mut choose: impl FnMut(Seat, &[Card<'a>], usize) -> Vec<usize>,
    ) -> Result<(), &'static str> {
        if !self.has_group_discard_choice() {
            return Err("expected a discard choice for each player");
        }
        let mut next = self.clone();
        next.resolve_top_choices(
            super::ResolutionChoice::Auto,
            Some(super::HandChoice::GroupDiscard(&mut choose)),
        )?;
        self.commit_game_copy(next);
        Ok(())
    }

    /// Accept or decline drawing as the cost of a loot trigger.
    pub fn resolve_cast_loot(&mut self, accept: bool) -> Result<(), &'static str> {
        let Some(&super::StackItem::CastLoot { seat, .. }) = self.stack.last() else {
            return Err("expected a cast loot trigger");
        };
        if accept && !self.can_draw(seat) {
            return Err("cannot draw to pay for this trigger");
        }
        self.resolve_top_choices(super::ResolutionChoice::CastLoot(accept), None)
    }

    pub fn resolve_top_choosing_discards(
        &mut self,
        mut choose: impl FnMut(&[Card<'a>], usize) -> Vec<usize>,
    ) -> Result<(), &'static str> {
        if self.has_group_discard_choice() {
            return self.resolve_top_choosing_group_discards(|_, hand, count| choose(hand, count));
        }
        if matches!(self.stack.last(), Some(super::StackItem::Chapter(chapter)) if matches!(chapter.effect, super::saga::Chapter::OpponentDiscard(_)))
        {
            return self.resolve_saga_discards(|_, hand, count| choose(hand, count));
        }
        if let Some(&super::StackItem::LootAndStun(entry)) = self.stack.last() {
            let mut next = self.clone();
            next.stack.pop();
            next.loot_and_stun(entry, |g, n| choose(&g.player(entry.seat).hand, n))?;
            next.check_losses();
            self.commit_game_copy(next);
            return Ok(());
        }
        let draw_discard = match self.stack.last() {
            Some(&super::StackItem::CastLoot {
                seat,
                draw,
                discard,
            }) => {
                if !self.can_draw(seat) {
                    return Err("cannot draw to pay for this trigger");
                }
                Some((seat, draw, discard, false))
            }
            Some(&super::StackItem::DiscardForText(seat)) => Some((seat, 0, 1, false)),
            Some(&super::StackItem::DrawDiscard {
                seat,
                draw,
                discard,
                targeted,
            }) => Some((seat, draw, discard, targeted)),
            Some(&super::StackItem::TriggeredDiscard { target, count }) => {
                let Some(seat) = target.filter(|&seat| self.legal_discard_target(seat)) else {
                    return self.resolve_top();
                };
                Some((seat, 0, count, true))
            }
            Some(&super::StackItem::CombatDiscard {
                victim,
                count,
                random: false,
            }) => {
                if self.player_result(victim) != Some(super::PlayerResult::Playing) {
                    return self.resolve_top();
                }
                Some((victim, 0, count, false))
            }
            Some(super::StackItem::Loyalty(pending)) => pending
                .draw_and_discard()
                .map(|(seat, draw, discard)| (seat, draw, discard, false)),
            Some(super::StackItem::BoardAbility(pending)) => pending
                .draw_and_discard(self)
                .map(|(seat, draw, discard)| (seat, draw, discard, false)),
            _ => None,
        };
        if let Some((seat, draw, discard, targeted)) = draw_discard {
            let mut next = self.clone();
            next.stack.pop();
            next.draw_then_discard(seat, draw, discard, targeted, |game, count| {
                choose(&game.player(seat).hand, count)
            })?;
            next.check_losses();
            self.commit_game_copy(next);
            return Ok(());
        }
        let optional = match self.stack.last() {
            Some(super::StackItem::Loyalty(pending)) => pending.optional_discard(),
            Some(super::StackItem::Chapter(chapter)) => match chapter.effect {
                super::saga::Chapter::DiscardUpToAndDraw(maximum) => {
                    Some((chapter.controller, usize::from(maximum)))
                }
                _ => None,
            },
            _ => None,
        };
        if let Some((seat, maximum)) = optional {
            let hand = &self.player(seat).hand;
            let chosen = choose(hand, maximum.min(hand.len()));
            let mut next = self.clone();
            next.resolve_top_choices(super::ResolutionChoice::DiscardForDraw(&chosen), None)?;
            self.commit_game_copy(next);
            return Ok(());
        }
        if let Some(&super::StackItem::PlayerAbility(
            target,
            effect @ super::player_ability::Effect::Discard(amount),
        )) = self.stack.last()
        {
            if self.outcome != super::Outcome::InProgress {
                return Err("game over");
            }
            if self.player(target).protected_until_next_turn {
                return self.resolve_top();
            }
            let count = usize::from(amount).min(self.player(target).hand.len());
            let choices = choose(&self.player(target).hand, count);
            // Validate on a copy so an invalid selection preserves the ability and the hand.
            let mut next = self.clone();
            next.stack.pop();
            next.resolve_player_ability(target, effect, Some(&choices))?;
            next.check_losses();
            self.commit_game_copy(next);
            return Ok(());
        }
        if !matches!(self.stack.last(), Some(super::StackItem::Spell(s)) if s.card.spell.iter().any(|e| match e {
            super::Effect::DiscardChosen(_) | super::Effect::TargetDiscards(_) => true,
            super::Effect::RevealDiscard(rule) => !rule.reveals(s.card.cast_mana),
            _ => false,
        })) {
            return Err("expected discard choice on resolving spell");
        }
        // Only interactive choices need a transaction. AI choices use the ordinary resolution path.
        let mut next = self.clone();
        next.resolve_top_choices(
            super::ResolutionChoice::Auto,
            Some(super::HandChoice::Discard(&mut choose)),
        )?;
        self.commit_game_copy(next);
        Ok(())
    }
}
