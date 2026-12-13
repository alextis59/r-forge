//! Create and resolve the five Pacts' next-upkeep debts, and estimate whether the AI can pay.
use super::{Card, Destination, Effect, Game, Outcome, Seat, StackItem};
use crate::{
    ability::field,
    mana::{ManaCost, SacrificeCost},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Spell(u64),
    CardAbility(super::card_identity::CardId),
    Permanent { controller: Seat, id: u64 },
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PactCost<'a> {
    printed: &'a str,
    amount: u32,
    colors: [u16; 5],
}
impl<'a> PactCost<'a> {
    pub(crate) fn parse(printed: &'a str) -> Result<Self, &'static str> {
        let _: ManaCost = printed.parse()?;
        let mut cost = Self {
            printed,
            amount: 0,
            colors: [0; 5],
        };
        for symbol in printed.split_whitespace() {
            cost.amount += symbol.parse::<u32>().unwrap_or(1);
            if symbol.len() == 1
                && let Some(i) = b"WUBRG".iter().position(|&s| s == symbol.as_bytes()[0])
            {
                cost.colors[i] += 1;
            }
        }
        Ok(cost)
    }
    pub fn printed(self) -> &'a str {
        self.printed
    }
    pub(super) fn mana(self) -> ManaCost {
        self.printed.parse().expect("validated Pact cost")
    }
}
#[derive(PartialEq, Clone, Debug, Default)]
pub(super) struct Pacts<'a> {
    pub(super) shields: [Vec<Source>; Seat::MAX],
    pub(super) due: [Vec<PactCost<'a>>; Seat::MAX],
    // Forge's guard counts casts this turn, including a Pact whose spell was countered.
    pub(super) cast_this_turn: [Vec<PactCost<'a>>; Seat::MAX],
}
impl<'a> Card<'a> {
    pub fn pact_cost(&self) -> Option<PactCost<'a>> {
        self.spell.iter().find_map(|e| {
            if let Effect::PactDebt(cost) = e {
                Some(*cost)
            } else {
                None
            }
        })
    }
    pub(crate) fn permits_creature_target(&self, b: &super::InPlay) -> bool {
        self.spell.iter().all(|effect| match effect {
            Effect::DestroyCreatureUpTo(max) => b.card.printed_mana_value() <= u32::from(*max),
            Effect::DamageCreatureWithFlying { flying, .. } => b.keywords().flying == *flying,
            _ => true,
        }) && (!self.restricts_to_nonblack() || b.card.colors & 4 == 0)
            && !(b.card.has_type("Artifact")
                && self
                    .spell
                    .contains(&Effect::DestroyNonblackNoRegeneration { nonartifact: true }))
    }
    pub(crate) fn restricts_to_nonblack(&self) -> bool {
        self.spell.iter().any(|e| {
            matches!(
                e,
                Effect::DestroyNonblack | Effect::DestroyNonblackNoRegeneration { .. }
            )
        })
    }
}
impl<'a> Game<'a> {
    pub fn pact_problem(
        &self,
        seat: Seat,
        card: &Card,
        use_deck_plan: bool,
    ) -> Option<&'static str> {
        let current = card.pact_cost()?;
        let mut total = 0usize;
        let mut colors = [0usize; 5];
        for debt in self.pacts.cast_this_turn[seat as usize]
            .iter()
            .copied()
            .chain([current])
        {
            total += debt.amount as usize;
            for (count, pips) in colors.iter_mut().zip(debt.colors) {
                *count += usize::from(pips);
            }
        }
        let p = self.player(seat);
        let land_plays = if self.active == seat {
            p.remaining_land_plays()
        } else {
            0
        };
        let lands = p
            .hand
            .iter()
            .filter(|c| c.is_land())
            .take(land_plays as usize);
        let mut available = 0usize;
        let mut sources = [0usize; 5];
        for c in p.battlefield.iter().map(|b| &b.card).chain(lands) {
            let mut amount = 0usize;
            let mut mask = 0u8;
            for a in p
                .effective_abilities(c)
                .filter(|a| a.sacrifice == SacrificeCost::None)
            {
                amount = amount.max(usize::from(a.amount));
                mask |= a.colors;
            }
            for filter in &c.mana_filters {
                let output = p.mana_filter_output(filter);
                amount = amount.max(output.amount());
                mask |= output.colors();
            }
            // Printed metadata can also be evaluated for conditional mana and counter costs.
            if amount == 0 {
                for line in c
                    .script
                    .lines()
                    .take_while(|&s| s != "ALTERNATE")
                    .filter_map(|l| l.strip_prefix("A:"))
                {
                    if field(line, "AB") != Some("Mana") {
                        continue;
                    }
                    let cost = field(line, "Cost").unwrap_or("");
                    if cost.contains("Sac<") || cost.contains("Discard<") {
                        continue;
                    }
                    amount = amount.max(
                        field(line, "Amount")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(1),
                    );
                    if let Some(output) =
                        field(line, "Produced").and_then(crate::mana::production_mask)
                    {
                        mask |= output;
                    }
                }
            }
            available += amount;
            for (i, n) in sources.iter_mut().enumerate() {
                *n += usize::from(mask & (1 << i) != 0);
            }
        }
        let payable = available >= total && sources.iter().zip(colors).all(|(&n, c)| n >= c);
        let wins = || {
            self.active == seat
                && (use_deck_plan && self.library_out_plan(seat).active() && p.library.len() <= 3
                    || crate::duel::can_win_by_attacking_now(self, seat))
        };
        (!payable && !wins()).then_some("pact-unpayable")
    }
    pub fn pending_pact_payment(&self) -> Option<(Seat, PactCost<'a>)> {
        match self.stack.last() {
            Some(StackItem::PactPayment(seat, cost)) => Some((*seat, *cost)),
            _ => None,
        }
    }
    /// Resolve the current Pact trigger. A player may choose to lose even with sufficient mana.
    pub fn resolve_pact_payment(&mut self, pay: bool) -> Result<(), &'static str> {
        let (seat, cost) = self
            .pending_pact_payment()
            .ok_or("expected a Pact payment trigger")?;
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        self.stack.pop();
        self.settle_pact(seat, cost, pay);
        self.check_losses();
        Ok(())
    }
    pub(super) fn settle_pact(&mut self, seat: Seat, cost: PactCost, pay: bool) {
        if pay
            && let Some(payment) = self
                .player(seat)
                .pay_ability(cost.mana(), 0, Default::default())
        {
            self.spend_mana_sources(seat, payment);
        } else if !self.loss_prevented(seat) {
            self.outcome = Outcome::Win(seat.opponent());
        }
    }
    /// Supply a top-first library index, or choose to find no card in the hidden zone.
    pub fn resolve_green_creature_search(
        &mut self,
        depth: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(s)) = self.stack.last() else {
            return Err("expected a search spell");
        };
        if !s.card.spell.contains(&Effect::SearchGreenCreature) {
            return Err("expected a green creature search");
        }
        if let Some(i) = depth
            && !self
                .player(s.caster)
                .library
                .iter()
                .rev()
                .nth(i)
                .is_some_and(|c| green_creature(c, s.caster))
        {
            return Err("expected a green creature in the library");
        }
        self.resolve_top_choices(super::ResolutionChoice::GreenCreature(depth), None)
    }
    pub(super) fn search_green_creature(&mut self, seat: Seat, choice: Option<Option<usize>>) {
        let library = &self.player(seat).library;
        let depth = choice.unwrap_or_else(|| {
            library
                .iter()
                .rev()
                .enumerate()
                .filter(|(_, c)| green_creature(c, seat))
                .max_by_key(|(_, c)| c.printed_mana_value())
                .map(|(i, _)| i)
        });
        if let Some(i) = depth {
            let index = library.len() - 1 - i;
            let card = self.player_mut(seat).library.remove(index);
            let before = self.player(seat).hand.len();
            self.log_reveal(super::GameLogEntry::RevealedForSearch {
                player: seat,
                name: card.name.to_owned(),
            });
            self.move_search_result(seat, card, Destination::Hand);
            if let Some(c) = self.players[seat as usize].hand.get_mut(before) {
                c.seen_in_hand_by = Some((seat.opponent(), self.turn));
            }
        }
        self.shuffle_library(seat);
    }
}
fn green_creature(c: &Card, owner: Seat) -> bool {
    c.has_type("Creature") && c.colors & 16 != 0 && c.owner.is_none_or(|s| s == owner)
}

impl Game<'_> {
    fn stack_source(item: &StackItem) -> Option<Source> {
        match item {
            StackItem::Spell(s) => Some(Source::Spell(s.id)),
            StackItem::Channel(e)
                if matches!(e.effect, super::channel::Effect::CombatDamage(_)) =>
            {
                Some(e.damage.identity)
            }
            StackItem::EntryDamage(p) => Some(p.source.identity),
            StackItem::DamageReceived(p) if p.deals_damage() => Some(p.damage_source.identity),
            StackItem::PhaseTrigger(p) => p.damage_source(),
            StackItem::TargetedPermanents(p) => p.phase_trigger().and_then(|t| t.damage_source()),
            StackItem::Damage(_, _, source)
            | StackItem::DamagePlayer(_, _, source)
            | StackItem::DamageOpponents(_, _, source)
            | StackItem::DamageAll(_, source) => Some(source.identity),
            _ => None,
        }
    }
    pub fn resolve_choosing_damage_source(&mut self, source: Source) -> Result<(), &'static str> {
        if !matches!(self.stack.last(),Some(StackItem::Spell(s)) if s.card.spell.contains(&Effect::PreventNextFromSource))
        {
            return Err("expected a source selection");
        }
        let on_board = match source {
            Source::Permanent { controller, id } => self
                .player(controller)
                .battlefield
                .iter()
                .any(|b| b.id == id),
            _ => false,
        };
        if !on_board
            && !self
                .stack
                .iter()
                .any(|i| Self::stack_source(i) == Some(source))
        {
            return Err("unknown damage source");
        }
        self.resolve_top_choices(super::ResolutionChoice::DamageSource(source), None)
    }
    pub(super) fn damaging_source(&self, item: &StackItem, seat: Seat) -> Option<Source> {
        let threatening = match item {
            StackItem::PhaseTrigger(p) => p.threatens(self, seat),
            StackItem::DamageReceived(p) => p.threatens(self, seat),
            StackItem::TargetedPermanents(p) => p
                .phase_trigger()
                .is_some_and(|t| t.threatens(self, seat) && p.has_resolving_targets(self)),
            StackItem::EntryDamage(p) => {
                p.target == super::Target::Player(seat)
                    && p.legal(self, p.target)
                    && p.amount(self) > 0
            }
            StackItem::Damage(t, n, _) => *n > 0 && *t == super::Target::Player(seat),
            StackItem::DamagePlayer(who, n, _) => *n > 0 && *who == seat,
            StackItem::DamageOpponents(source, n, _) => *n > 0 && !self.allied(*source, seat),
            StackItem::DamageAll(n, _) => *n > 0,
            StackItem::Spell(s) => {
                s.recipients()
                    .any(|t| self.valid_target(s.caster, &s.card, t))
                    && s.card
                        .unpreventable_from_x
                        .is_none_or(|n| s.card.x_paid < n)
                    && s.card.spell.iter().any(|e| match e {
                        Effect::DamageAllX(_) => s.card.x_paid > 0,
                        Effect::DividedDamage { .. } | Effect::EvenlyDividedX => {
                            s.damage_to(self, super::Target::Player(seat)) > 0
                                && self.damage_target_legal(
                                    s.caster,
                                    super::Target::Player(seat),
                                    s.card.colors,
                                )
                        }
                        Effect::DamagePlayer(n)
                        | Effect::DamageTarget(n)
                        | Effect::DamagePlayerOrWalker(n) => {
                            *n > 0 && s.target == super::Target::Player(seat)
                        }
                        Effect::DamageX => {
                            s.card.x_paid > 0 && s.target == super::Target::Player(seat)
                        }
                        _ => false,
                    })
            }
            _ => false,
        };
        if threatening {
            Self::stack_source(item)
        } else {
            None
        }
    }
    pub(super) fn choose_pact_source(&self, seat: Seat) -> Option<Source> {
        self.stack
            .iter()
            .rev()
            .find_map(|item| self.damaging_source(item, seat))
            .or_else(|| {
                self.player(seat.opponent())
                    .battlefield
                    .iter()
                    .max_by_key(|b| b.power_toughness().unwrap_or_default())
                    .map(|b| Source::Permanent {
                        controller: seat.opponent(),
                        id: b.id,
                    })
            })
            .or_else(|| {
                self.player(seat)
                    .battlefield
                    .first()
                    .map(|b| Source::Permanent {
                        controller: seat,
                        id: b.id,
                    })
            })
    }
    pub(super) fn answer_with_intervention(&mut self) -> Result<bool, &'static str> {
        let Some(item) = self.stack.last() else {
            return Ok(false);
        };
        for seat in [self.active, self.active.opponent()] {
            let Some(i) = self
                .player(seat)
                .hand
                .iter()
                .position(|c| c.spell.contains(&Effect::PreventNextFromSource))
            else {
                continue;
            };
            let Some(source) = self.damaging_source(item, seat) else {
                continue;
            };
            if self.pacts.shields[seat as usize].contains(&source) {
                continue;
            }
            let from = super::CastFrom::Hand(i);
            if self
                .payment_from_x(seat, from, super::Target::None, 0, true)
                .is_ok()
            {
                self.cast_with_priority(seat, from, super::Target::None, 0)?;
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests;
