//! Stable spell identities allow a counter and its target to leave the stack independently.
use super::{
    Card, CastCosts, CastFrom, Effect, Game, KickerPayment, Outcome, Seat, StackItem, Target,
    validity::Comparison,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DiscardCounter {
    pub guarded: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CounterProtection {
    ControlledSpells,
    ControlledCreatures,
    AllCreatures,
    AllStackObjects,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CounterFee {
    Generic(u16),
    AnnouncedX,
    CardsInGraveyard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CounterSpell {
    pub targets: CounterTargets,
    pub fee: Option<CounterFee>,
    pub destination: super::Destination,
    pub ai_minimum_mana_value: Option<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CastCounterFollowUp {
    None,
    Sacrifice,
    PlaceCounters {
        kind: super::StatCounter,
        count: u16,
        sacrifice_at: Option<u16>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CyclingCounter {
    pub targets: CounterTargets,
    pub other_controller: bool,
    pub optional: bool,
    pub fee: Option<u16>,
}

impl CyclingCounter {
    pub(super) fn legal(self, game: &Game, controller: Seat, target: Target) -> bool {
        self.targets.valid(game, target)
            && (!self.other_controller || self.controlled_by_someone_else(game, controller, target))
    }

    pub(super) fn controlled_by_someone_else(
        self,
        game: &Game,
        controller: Seat,
        target: Target,
    ) -> bool {
        game.stack_targets()
            .any(|(owner, candidate)| owner != controller && candidate == target)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CastCounter {
    MatchingCharge,
    NoColoredMana,
    NoMana,
}
impl CastCounter {
    pub(super) fn triggers(
        self,
        mana_value: u32,
        counters: u16,
        spent: crate::mana::SpentMana,
    ) -> bool {
        match self {
            Self::MatchingCharge => mana_value == u32::from(counters),
            Self::NoColoredMana => !spent.has_color(),
            Self::NoMana => spent.is_empty(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpellFilter {
    Any,
    Creature,
    Noncreature,
    ArtifactOrEnchantment,
    Instant,
    Sorcery,
    InstantOrSorcery,
    Colorless,
    Legendary,
}
impl SpellFilter {
    pub(super) fn matches(self, card: &Card) -> bool {
        match self {
            Self::Any => true,
            Self::Creature => card.has_type("Creature"),
            Self::Noncreature => !card.has_type("Creature"),
            Self::ArtifactOrEnchantment => {
                card.has_type("Artifact") || card.has_type("Enchantment")
            }
            Self::Instant => card.has_type("Instant"),
            Self::Sorcery => card.has_type("Sorcery"),
            Self::InstantOrSorcery => card.has_type("Instant") || card.has_type("Sorcery"),
            Self::Colorless => card.colors == 0,
            Self::Legendary => card.has_type("Legendary"),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CounterTargets {
    pub spells: Option<SpellFilter>,
    pub mana_value: Option<CounterManaValue>,
    pub activated: bool,
    pub triggered: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CounterManaValue {
    pub(crate) comparison: Comparison,
    pub(crate) amount: u32,
}

impl CounterTargets {
    pub(super) fn valid(self, game: &Game, target: Target) -> bool {
        match target {
            Target::Spell(id) => self.spells.is_some_and(|filter| {
                game.spell(id).is_some_and(|spell| {
                    filter.matches(&spell.card)
                        && self.mana_value.is_none_or(|rule| {
                            rule.comparison.test(
                                i64::from(spell.card.mana_value_on_stack()),
                                i64::from(rule.amount),
                            )
                        })
                })
            }),
            Target::Ability(id) => game.stack.abilities().any(|a| {
                a.id == id
                    && match a.kind {
                        super::AbilityKind::Activated => self.activated,
                        super::AbilityKind::Triggered => self.triggered,
                    }
            }),
            _ => false,
        }
    }
}
impl Card<'_> {
    pub(super) fn has_announced_counter_fee(&self) -> bool {
        self.spell.iter().any(|effect| {
            matches!(
                effect,
                Effect::Counter(CounterSpell {
                    fee: Some(CounterFee::AnnouncedX),
                    ..
                })
            )
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Spell<'a> {
    pub id: u64,
    pub caster: Seat,
    pub card: Card<'a>,
    pub target: Target,
    pub cast_keyword: Option<super::GraveyardKeyword>,
    pub cast_from_hand: bool,
    pub cast_from_graveyard: bool,
    pub exile_instead_of_graveyard: bool,
    pub bloodthirst_granted: u16,
    pub copied: bool,
    pub mana: super::SpellMana,
    pub bargained: bool,
    pub optional_cost_paid: bool,
    pub evidence_collected: bool,
    pub preferred_land: Option<super::card_identity::CardId>,
    pub permanent_targets: Box<[super::depths::PermanentRef]>,
    pub graveyard_targets: Box<[super::cauldron::GraveyardCard]>,
    pub division: Box<[(Target, u16)]>,
    pub modes: Box<[super::modal::ModeChoice]>,
}
impl Spell<'_> {
    fn offers_counter_fee(&self) -> bool {
        self.card
            .spell
            .iter()
            .any(|e| matches!(e, Effect::Counter(rule) if rule.fee.is_some()))
            || self.card.modal.as_ref().is_some_and(|spec| {
                self.modes.iter().any(|choice| {
                    spec.modes[choice.index]
                        .actions
                        .iter()
                        .any(|a| matches!(a, super::modal::ModeAction::Counter(Some(_))))
                })
            })
    }
    pub(super) fn recipients(&self) -> impl Iterator<Item = Target> + '_ {
        self.division
            .iter()
            .map(|s| s.0)
            .chain(
                self.modes
                    .iter()
                    .flat_map(|m| m.targets.iter().map(|&(target, _)| target)),
            )
            .chain(self.permanent_targets.iter().map(|p| Target::Creature {
                controller: p.controller,
                id: p.id,
            }))
            .chain(self.graveyard_targets.iter().map(|target| target.target()))
            .chain(
                (self.permanent_targets.is_empty()
                    && self.graveyard_targets.is_empty()
                    && self.division.is_empty()
                    && self.modes.is_empty())
                .then_some(self.target)
                .into_iter()
                .flat_map(|target| match target {
                    Target::Gift {
                        recipient,
                        permanent,
                    } => [Some(Target::Player(recipient)), Some(permanent.target())],
                    t => [Some(t), None],
                })
                .flatten(),
            )
    }

    pub(super) fn graveyard_recipients(
        &self,
    ) -> impl Iterator<Item = super::cauldron::GraveyardCard> + '_ {
        let legacy = match self.target {
            Target::Graveyard {
                owner,
                first,
                second,
            } => [
                Some(super::cauldron::GraveyardCard { owner, id: first }),
                second.map(|id| super::cauldron::GraveyardCard { owner, id }),
            ],
            _ => [None, None],
        };
        self.graveyard_targets
            .iter()
            .copied()
            .chain(legacy.into_iter().flatten())
    }
    pub(super) fn damage_to(&self, game: &Game, target: Target) -> u32 {
        if !self.division.is_empty() {
            if self.card.spell.contains(&Effect::EvenlyDividedX) {
                let legal = |t| game.valid_target(self.caster, &self.card, t);
                return if legal(target) && self.division.iter().any(|t| t.0 == target) {
                    let count = self.division.iter().filter(|t| legal(t.0)).count();
                    (usize::from(self.card.x_paid) / count) as u32
                } else {
                    0
                };
            }
            return self
                .division
                .iter()
                .find(|s| s.0 == target)
                .map_or(0, |s| u32::from(s.1));
        }
        if let Some(clauses) = &self.card.target_clauses {
            return self
                .modes
                .iter()
                .filter(|c| c.targets.iter().any(|&(t, _)| t == target))
                .filter_map(|c| clauses.damage_per_target(c.index))
                .map(u32::from)
                .sum();
        }
        if target != self.target {
            return 0;
        }
        self.card
            .spell
            .iter()
            .map(|e| match *e {
                Effect::DamagePlayer(n)
                | Effect::DamageCreature(n)
                | Effect::DamageCreatureWithFlying { amount: n, .. }
                | Effect::DamageTarget(n)
                | Effect::DamagePlayerOrWalker(n) => u32::from(n),
                Effect::DamageX => u32::from(self.card.x_paid),
                Effect::Converge(super::ConvergeAction::DamageTarget) => {
                    u32::from(self.card.cast_mana.color_count())
                }
                _ => 0,
            })
            .sum()
    }
}
impl<'a> Game<'a> {
    pub(super) fn instant_responses(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (CastFrom, &Card<'a>)> {
        let p = self.player(seat);
        p.hand
            .iter()
            .enumerate()
            .map(|(i, c)| (CastFrom::Hand(i), c))
            .chain(
                p.graveyard
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.flashback_mana.is_some())
                    .map(|(i, c)| (CastFrom::ManaFlashback(i), c)),
            )
            .chain(
                p.graveyard
                    .iter()
                    .filter(|c| p.may_recast(c))
                    .filter_map(|c| Some((CastFrom::Graveyard(c.graveyard_id?), c))),
            )
            .chain(
                CastFrom::LibraryTop
                    .card(p)
                    .map(|c| (CastFrom::LibraryTop, c)),
            )
            .chain(
                self.foreign_graveyard_casts(seat)
                    .chain(self.graveyard_keyword_casts(seat))
                    .chain(self.granted_exile_sources(seat))
                    .filter_map(move |source| Some((source, source.card_in(self, seat)?))),
            )
            .filter(move |(source, c)| {
                c.has_type("Instant") || self.can_cast_as_instant(seat, source.zone_owner(seat), c)
            })
    }
    // A second counter, removal or bounce on the same target has no further effect.
    fn distinct_replicate_targets(&self, seat: Seat, card: &Card) -> Option<Vec<Target>> {
        if let Some(Effect::Counter(rule)) = card.spell.first() {
            let filter = rule.targets;
            return Some(
                self.stack
                    .targets()
                    .rev()
                    .filter(|&(owner, t)| owner != seat && filter.valid(self, t))
                    .map(|(_, t)| t)
                    .collect(),
            );
        }
        if matches!(
            card.spell.first(),
            Some(
                Effect::MoveCreature(_)
                    | Effect::ExileDamageDealer
                    | Effect::DestroyCreature
                    | Effect::DestroyCreatureUpTo(_)
                    | Effect::DestroyWithRevolt { .. }
                    | Effect::DestroyMatchingPermanent { .. }
                    | Effect::DestroyNonblack
                    | Effect::DestroyNonblackNoRegeneration { .. }
            )
        ) || card
            .named_group()
            .is_some_and(|rule| !matches!(rule.action, super::named_group::Action::Pump { .. }))
        {
            return Some(
                self.seat_order_from(seat)
                    .skip(1)
                    .chain(std::iter::once(seat))
                    .flat_map(|controller| {
                        self.player(controller)
                            .battlefield
                            .iter()
                            .map(move |b| Target::Creature {
                                controller,
                                id: b.id,
                            })
                    })
                    .filter(|&t| self.valid_target(seat, card, t))
                    .collect(),
            );
        }
        None
    }
    pub fn ai_replicates(&self, seat: Seat, source: CastFrom, target: Target, maximum: u16) -> u16 {
        let p = self.player(seat);
        let Some(card) = source.card_in(self, seat) else {
            return 0;
        };
        if card.replicate.is_none() {
            return 0;
        }
        let mut high = usize::from(maximum).min(p.mana_bound(card.convoke, card.improvise));
        if let Some(targets) = self.distinct_replicate_targets(seat, card) {
            high = high.min(targets.len().saturating_sub(1));
        }
        let mut high = high as u16;
        let mut low = 0;
        while low < high {
            let repeats = low + (high - low).div_ceil(2);
            if self
                .payment_for_cast(
                    seat,
                    source,
                    target,
                    super::CastCosts {
                        ai: true,
                        repeats,
                        ..Default::default()
                    },
                )
                .is_ok()
            {
                low = repeats;
            } else {
                high = repeats - 1;
            }
        }
        low
    }
    /// Determine the affordable kick count before announcing the spell.
    pub fn payable_kicks(&self, seat: Seat, source: CastFrom, target: Target, repeats: u16) -> u16 {
        let Some(card) = source.card_in(self, seat) else {
            return 0;
        };
        let Some(kicker) = card.kicker else { return 0 };
        let affordable = |kicks| {
            self.payment_for_cast(
                seat,
                source,
                target,
                CastCosts {
                    ai: true,
                    kicks,
                    repeats,
                    ..Default::default()
                },
            )
            .is_ok()
        };
        if !kicker.multiple {
            return u16::from(affordable(1));
        }
        let mut high = 1u16;
        let mut low = 0;
        while affordable(high) {
            low = high;
            if high == u16::MAX {
                return high;
            }
            high = high.saturating_mul(2);
        }
        high -= 1;
        while low < high {
            let kicks = low + (high - low).div_ceil(2);
            if affordable(kicks) {
                low = kicks;
            } else {
                high = kicks - 1;
            }
        }
        low
    }
    pub fn cast_kicked(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        kicks: u16,
    ) -> Result<(), &'static str> {
        self.cast_with_kickers(
            seat,
            source,
            target,
            KickerPayment {
                first: kicks,
                second: false,
            },
        )
    }

    pub fn cast_with_kickers(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        kicker: KickerPayment,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            target,
            CastCosts {
                kicks: kicker.first,
                second_kick: kicker.second,
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub(super) fn payable_kicker_choices(
        &self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        repeats: u16,
    ) -> KickerPayment {
        let first = self.payable_kicks(seat, source, target, repeats);
        let second = source
            .card_in(self, seat)
            .is_some_and(|card| card.second_kicker.is_some())
            && self
                .payment_for_cast(
                    seat,
                    source,
                    target,
                    CastCosts {
                        ai: true,
                        kicks: first,
                        second_kick: true,
                        repeats,
                        ..Default::default()
                    },
                )
                .is_ok();
        KickerPayment { first, second }
    }
    fn choose_copy_targets(&self) -> Option<Vec<Target>> {
        let StackItem::CopyOnCast { original, count } = self.stack.last()? else {
            return None;
        };
        let targets = self.distinct_replicate_targets(original.caster, &original.card)?;
        // Forge stages simultaneously created copies until their parent ability finishes.
        // Each copy sees the original and earlier stack objects when it chooses targets.
        let taken: Vec<_> = self
            .stack
            .iter()
            .filter_map(|item| match item {
                StackItem::Spell(s) if s.card.name == original.card.name => Some(s.target),
                _ => None,
            })
            .collect();
        let target = targets
            .into_iter()
            .find(|t| !taken.contains(t))
            .unwrap_or(original.target);
        Some(vec![target; *count])
    }
    pub fn resolve_top_with_ai_targets(&mut self) -> Result<(), &'static str> {
        if let Some(targets) = self.choose_copy_targets() {
            self.resolve_copy_targets(&targets)
        } else {
            self.resolve_top()
        }
    }
    /// Available nonmana ability targets in bottom-to-top stack order.
    pub fn abilities_on_stack(&self) -> impl DoubleEndedIterator<Item = super::StackAbility> + '_ {
        self.stack.abilities()
    }
    /// Forge's rollout guard knows free spells cannot spend colored mana. The rules
    /// trigger separately after payment, including paid spells cast using colorless mana.
    pub fn counter_wall_problem(&self, card: &Card, from: CastFrom) -> Option<&'static str> {
        if card.is_land() || !self.can_counter_card(self.active, card) {
            return None;
        }
        let mut mirror = false;
        for b in self.players.iter().flat_map(|p| &p.battlefield) {
            match b.card.spell_cast_counter {
                Some(CastCounter::MatchingCharge)
                    if card.printed_mana_value() == u32::from(b.charge_counters) =>
                {
                    return Some("chalice-counters-spell");
                }
                Some(CastCounter::NoColoredMana) => mirror = true,
                _ => {}
            }
        }
        let mana = from.mana_cost(card).unwrap_or_default();
        (mirror && mana.remaining() == 0 && mana.x_symbols == 0)
            .then_some("void-mirror-counters-free-spell")
    }
    pub(super) fn entry_counter_target(
        &self,
        seat: Seat,
        targets: CounterTargets,
    ) -> Option<(Seat, Target)> {
        self.stack
            .targets()
            .filter(|&(_, target)| targets.valid(self, target))
            .max_by_key(|&(owner, target)| (owner != seat, self.target_can_be_countered(target)))
    }
    pub fn choose_entry_counter_target(&mut self, target: Target) -> Result<(), &'static str> {
        let Some(&StackItem::EntryCounter { targets, .. }) = self.stack.last() else {
            return Err("expected a counter trigger");
        };
        if self
            .stack
            .top_ability()
            .is_some_and(|a| target == Target::Ability(a.id))
            || !targets.valid(self, target)
        {
            return Err("illegal target for counter trigger");
        }
        let (controller, _) = self
            .stack
            .targets()
            .find(|(_, t)| *t == target)
            .ok_or("missing target")?;
        if let Some(StackItem::EntryCounter {
            target: old, owner, ..
        }) = self.stack.iter_mut().last()
        {
            *old = target;
            *owner = controller;
        }
        Ok(())
    }
    pub fn resolve_entry_counter(&mut self, accept: bool) -> Result<(), &'static str> {
        let Some(&StackItem::EntryCounter {
            target,
            targets,
            optional,
            ..
        }) = self.stack.last()
        else {
            return Err("expected a counter trigger");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if !optional && !accept {
            return Err("mandatory counter trigger");
        }
        self.stack.pop();
        if accept && targets.valid(self, target) {
            self.counter_stack_target(target);
        }
        self.check_losses();
        Ok(())
    }
    pub fn resolve_top_paying_counter_fee(&mut self, pay: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::CounterUnlessPaid { .. }))
            && !matches!(self.stack.last(),Some(StackItem::Spell(s)) if s.offers_counter_fee())
        {
            return Err("expected a counterspell offering a payment");
        }
        let mut copy = self.clone();
        copy.resolve_top_choices(super::ResolutionChoice::PayCounterFee(pay), None)?;
        self.commit_game_copy(copy);
        Ok(())
    }

    pub(super) fn resolve_counter_fee(
        &mut self,
        caster: Seat,
        target: Target,
        fee: Option<CounterFee>,
        x: u16,
        destination: super::Destination,
        pay: Option<bool>,
    ) -> Result<(), &'static str> {
        if let Some(fee) = fee {
            let owner = match target {
                Target::Spell(id) => self
                    .spell(id)
                    .filter(|s| pay.is_some() || self.spell_can_be_countered(s))
                    .map(|s| s.caster),
                Target::Ability(id) if pay.is_some() || self.target_can_be_countered(target) => {
                    self.stack
                        .abilities()
                        .find(|a| a.id == id)
                        .map(|a| a.controller)
                }
                _ => None,
            };
            if let Some(owner) = owner
                && pay != Some(false)
            {
                let amount = match fee {
                    CounterFee::Generic(n) => u32::from(n),
                    CounterFee::AnnouncedX => u32::from(x),
                    CounterFee::CardsInGraveyard => self
                        .player(caster)
                        .graveyard
                        .len()
                        .try_into()
                        .unwrap_or(u32::MAX),
                };
                if let Some(plan) = self.player(owner).pay_ability(
                    super::ManaCost::ZERO,
                    amount,
                    Default::default(),
                ) {
                    self.spend_mana_sources(owner, plan);
                    return Ok(());
                }
                if pay == Some(true) {
                    return Err("cannot pay counterspell fee");
                }
            }
        }
        if let Target::Spell(id) = target {
            self.counter_spell_to(id, destination);
        } else {
            self.counter_stack_target(target);
        }
        Ok(())
    }

    pub(super) fn counter_stack_target(&mut self, target: Target) {
        match target {
            Target::Spell(id) => self.counter_spell(id),
            Target::Ability(id) if self.target_can_be_countered(target) => {
                self.stack.counter_ability(id)
            }
            _ => {}
        }
    }
    pub fn top_spell_id(&self) -> Option<u64> {
        self.stack.iter().rev().find_map(|item| match item {
            StackItem::Spell(spell) => Some(spell.id),
            _ => None,
        })
    }
    /// Legal stack objects carry their controller and stack identity in bottom-to-top order.
    pub fn stack_targets(&self) -> impl DoubleEndedIterator<Item = (Seat, Target)> + '_ {
        self.stack.targets()
    }

    pub fn spell_graveyard_targets(
        &self,
        id: u64,
    ) -> Option<impl Iterator<Item = super::cauldron::GraveyardCard> + '_> {
        Some(self.spell(id)?.graveyard_recipients())
    }
    /// Inspect a spell and its primary announced target on this game's stack.
    pub fn spell_on_stack(&self, id: u64) -> Option<(&Card<'a>, Target)> {
        self.spell(id).map(|s| (&s.card, s.target))
    }
    pub(super) fn spell(&self, id: u64) -> Option<&Spell<'a>> {
        self.stack.iter().find_map(|item| match item {
            StackItem::Spell(s) if s.id == id => Some(s.as_ref()),
            _ => None,
        })
    }
    pub(super) fn spell_can_be_countered(&self, spell: &Spell) -> bool {
        self.can_counter_card(spell.caster, &spell.card)
    }
    pub(super) fn target_can_be_countered(&self, target: Target) -> bool {
        match target {
            Target::Spell(id) => self
                .spell(id)
                .is_some_and(|s| self.spell_can_be_countered(s)),
            Target::Ability(id) => {
                self.stack.abilities().any(|a| a.id == id)
                    && !self.players.iter().any(|p| {
                        p.seen_counter_protection
                            && p.battlefield.iter().any(|b| {
                                b.card.counter_protection
                                    == Some(CounterProtection::AllStackObjects)
                            })
                    })
            }
            _ => false,
        }
    }
    fn can_counter_card(&self, caster: Seat, card: &Card) -> bool {
        card.can_be_countered()
            && !self.seat_order_from(caster).any(|controller| {
                self.player(controller).seen_counter_protection
                    && self.player(controller).battlefield.iter().any(|b| {
                        match b.card.counter_protection {
                            Some(CounterProtection::AllStackObjects) => true,
                            Some(CounterProtection::ControlledSpells) => controller == caster,
                            Some(CounterProtection::ControlledCreatures) => {
                                controller == caster && card.has_type("Creature")
                            }
                            Some(CounterProtection::AllCreatures) => card.has_type("Creature"),
                            None => false,
                        }
                    })
            })
    }
    pub(super) fn counter_spell(&mut self, id: u64) {
        self.counter_spell_to(id, super::Destination::Graveyard);
    }

    pub(super) fn resolve_cast_counter(
        &mut self,
        controller: Seat,
        spell: u64,
        source: super::control::Visit,
        follow_up: CastCounterFollowUp,
    ) {
        self.counter_spell(spell);
        let Some(host) = source.find(self) else {
            return;
        };
        let sacrifice = match follow_up {
            CastCounterFollowUp::None => false,
            CastCounterFollowUp::Sacrifice => true,
            CastCounterFollowUp::PlaceCounters {
                kind,
                count,
                sacrifice_at,
            } => {
                self.place_stat_counters(controller, host.controller, host.id, kind, count);
                sacrifice_at.is_some_and(|minimum| {
                    self.permanent_by_ref(host)
                        .is_some_and(|body| body.counter_count(kind) >= minimum)
                })
            }
        };
        if sacrifice && host.controller == controller {
            self.sacrifice_permanent_id(controller, host.id);
        }
    }

    /// Choose whether to reveal the top card of the library to try to counter a spell.
    pub fn resolve_top_spell_counter(&mut self, reveal: bool) -> Result<(), &'static str> {
        let Some(StackItem::RevealForCounter { optional, .. }) = self.stack.last() else {
            return Err("expected a reveal and counter trigger");
        };
        if !optional && !reveal {
            return Err("mandatory reveal and counter trigger");
        }
        self.resolve_top_choices(super::ResolutionChoice::RevealPeeked(reveal), None)
    }

    pub(super) fn reveal_for_spell_counter(&mut self, controller: Seat, id: u64) {
        // Forge evaluates TopOfLibraryCMC as zero when Dig finds no card.
        let top_value = self
            .player(controller)
            .library
            .last()
            .map_or(0, Card::printed_mana_value);
        self.peek_library_top(controller, true);
        if self.targeted_spell_mana_value(Target::Spell(id)) == Some(top_value) {
            self.counter_spell(id);
        }
    }

    /// Resolve the counter triggered by cycling, with an explicit optional choice or payment.
    pub fn resolve_cycling_counter(
        &mut self,
        accept: bool,
        pay: Option<bool>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::CyclingCounter { rule, .. }) = self.stack.last() else {
            return Err("expected a cycling counter trigger");
        };
        if !accept && !rule.optional {
            return Err("mandatory cycling counter trigger");
        }
        if pay.is_some() && (!accept || rule.fee.is_none()) {
            return Err("cycling counter does not offer a payment");
        }
        let mut copy = self.clone();
        copy.resolve_top_choices(
            super::ResolutionChoice::CyclingCounter { accept, pay },
            None,
        )?;
        self.commit_game_copy(copy);
        Ok(())
    }

    pub(super) fn apply_cycling_counter(
        &mut self,
        controller: Seat,
        target: Target,
        rule: CyclingCounter,
        pay: Option<bool>,
    ) -> Result<(), &'static str> {
        if rule.legal(self, controller, target) {
            self.resolve_counter_fee(
                controller,
                target,
                rule.fee.map(CounterFee::Generic),
                0,
                super::Destination::Graveyard,
                pay,
            )?;
        }
        Ok(())
    }

    fn counter_spell_to(&mut self, id: u64, destination: super::Destination) {
        if let Some(spell) = self.spell(id).filter(|s| self.spell_can_be_countered(s)) {
            let to = if spell.card.exiles_keyword_spell(spell.cast_keyword) {
                super::Destination::Exile
            } else {
                destination
            };
            self.move_spell_from_stack(id, to);
        }
    }
    pub(super) fn move_spell_from_stack(&mut self, id: u64, destination: super::Destination) {
        let Some(i) = self
            .stack
            .iter()
            .position(|item| matches!(item,StackItem::Spell(s) if s.id==id))
        else {
            return;
        };
        if let StackItem::Spell(spell) = self.stack.remove(i)
            && !spell.copied
        {
            let destination = if destination == super::Destination::Graveyard
                && spell.exile_instead_of_graveyard
            {
                super::Destination::Exile
            } else {
                destination
            };
            // Forge 2.0.16 ChangeZoneEffect removes the stack card before the move.
            // Its Flashback replacement then has no matching StackSa on a return to hand.
            let owner = spell.card.owner.unwrap_or(spell.caster);
            let card_id = spell.card.game_id;
            if destination == super::Destination::Library(-1) {
                self.put_revealed_card_on_bottom(owner, spell.card);
                return;
            }
            self.move_card(spell.caster, spell.card, destination);
            let turn = self.turn;
            let observer = self.opponents(owner).next();
            let p = self.player_mut(owner);
            if let Some(id) = card_id {
                match destination {
                    super::Destination::Hand => {
                        if let Some(c) = p.hand.last_mut().filter(|c| c.game_id == Some(id)) {
                            c.seen_in_hand_by = observer.map(|seat| (seat, turn));
                        }
                    }
                    super::Destination::Library(0) => {
                        if let Some(c) = p.library.last().filter(|c| c.game_id == Some(id)) {
                            p.revealed_top = Some((id, c.zone_changes));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    /// Cast for the supplied player when the caller passes that player priority.
    pub fn cast_with_priority(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
    ) -> Result<(), &'static str> {
        self.cast_replicated(seat, source, target, x, 0)
    }
    pub fn cast_replicated(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        repeats: u16,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            target,
            super::CastCosts {
                x,
                repeats,
                ..Default::default()
            },
            |_, _| {},
        )
    }
    fn turn_protection_response(&self, seat: Seat) -> Option<CastFrom> {
        let p = self.player(seat);
        let danger = match self.stack.last()? {
            StackItem::Spell(s) if s.caster != seat => {
                let face = Target::Player(seat);
                let damage = s.damage_to(self, face);
                damage > 0
                    && i64::from(damage) >= i64::from(p.life)
                    && self.valid_target(s.caster, &s.card, face)
                    || s.card.spell.iter().any(|e| match e {
                        Effect::DestroyAllCreatures { .. } => p
                            .battlefield
                            .iter()
                            .any(|b| b.card.has_type("Creature") && !b.has_indestructible()),
                        Effect::DestroyAllPermanents { kinds, .. } => {
                            p.battlefield.iter().any(|b| {
                                super::zone::permanent_matches_sweep(b, kinds)
                                    && !b.has_indestructible()
                            })
                        }
                        Effect::StripAndDestroyUpToX => p.battlefield.iter().any(|b| {
                            b.power_toughness().is_some()
                                && b.card.printed_mana_value() <= u32::from(s.card.x_paid)
                        }),
                        Effect::DestroyAllLands => p
                            .battlefield
                            .iter()
                            .any(|b| b.card.is_land() && !b.has_indestructible()),
                        _ => false,
                    })
            }
            StackItem::Loyalty(ability) => ability.threatens_sacrifice(self, seat),
            _ => false,
        };
        if !danger {
            return None;
        }
        self.instant_responses(seat)
            .find(|(src, c)| {
                c.spell.contains(&Effect::PhaseControlledPermanents)
                    && self
                        .payment_from_x(seat, *src, Target::None, 0, true)
                        .is_ok()
            })
            .map(|(src, _)| src)
    }

    fn prevent_damage_in_response(&mut self) -> Result<bool, &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Ok(false);
        };
        let seat = spell.caster.opponent();
        if self.player(seat).damage_unpreventable
            || spell.card.spell.iter().any(|effect| {
                matches!(
                    effect,
                    Effect::RestrictDamageThisTurn {
                        no_prevention: true,
                        ..
                    }
                )
            })
            || spell
                .card
                .unpreventable_from_x
                .is_some_and(|n| spell.card.x_paid >= n)
        {
            return Ok(false);
        }
        let p = self.player(seat);
        let Some(target) = spell.recipients().find(|&target| {
            let shield = match target {
                Target::Player(s) if s == seat => p.shield,
                Target::Creature { controller, id } if controller == seat => {
                    let Some(body) = p.battlefield.iter().find(|b| b.id == id) else {
                        return false;
                    };
                    body.shield
                }
                _ => return false,
            };
            self.valid_target(spell.caster, &spell.card, target)
                && spell.damage_to(self, target) > shield
        }) else {
            return Ok(false);
        };
        if let Some(source) = p
            .battlefield
            .iter()
            .find(|b| {
                b.card.tap_prevent.is_some_and(|n| n > 0)
                    && !b.tapped
                    && (!b.summoning_sick || b.has_haste())
            })
            .map(|b| b.id)
        {
            self.activate_prevention(seat, source, target)?;
            return Ok(true);
        }
        let spell = self.instant_responses(seat).find_map(|(src, c)| {
            if c.spell
                .iter()
                .any(|e| matches!(e,Effect::Prevent(n) if *n>0))
                && self.payment_from_x(seat, src, target, 0, true).is_ok()
            {
                return Some((src, None));
            }
            let modes = c.modal.as_ref()?;
            modes.modes.iter().enumerate().find_map(|(index, mode)| {
                if !mode
                    .actions
                    .iter()
                    .any(|a| matches!(a,super::modal::ModeAction::PreventDamage(n) if *n>0))
                {
                    return None;
                }
                let choice = super::modal::ModeChoice::targeted(index, target);
                let choices = std::slice::from_ref(&choice);
                let costs = CastCosts {
                    modes: Some(choices),
                    ..Default::default()
                };
                self.payment_for_cast(seat, src, Target::None, costs)
                    .ok()
                    .map(|_| (src, Some(choice)))
            })
        });
        if let Some((src, mode)) = spell {
            if let Some(choice) = mode {
                self.cast_modal(seat, src, &[choice])?;
            } else {
                self.cast_with_priority(seat, src, target, 0)?;
            }
            return Ok(true);
        }
        Ok(false)
    }
    fn protect_creature_in_response(&mut self) -> Result<bool, &'static str> {
        let Some(StackItem::Spell(threat)) = self.stack.last() else {
            return Ok(false);
        };
        let Some(target @ Target::Creature { controller, id }) = threat.recipients().find(|&t| {
            matches!(t, Target::Creature{controller,..} if controller!=threat.caster)
                && self.valid_target(threat.caster, &threat.card, t)
        }) else {
            return Ok(false);
        };
        let victim = self
            .player(controller)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .unwrap();
        if !threat
            .card
            .destruction_condition_met(victim, self.revolt(threat.caster))
        {
            return Ok(false);
        }
        if !threat.card.spell.iter().any(|e| {
            if let Effect::AffectNamedGroup(rule) = e {
                return rule.threatens_target(
                    self,
                    super::depths::PermanentRef { controller, id },
                    victim,
                );
            }
            matches!(
                e,
                Effect::MoveCreature(_)
                    | Effect::ExileDamageDealer
                    | Effect::ReturnSpellOrPermanent(_)
                    | Effect::DestroyCreature
                    | Effect::DestroyCreatureUpTo(_)
                    | Effect::DestroyWithRevolt { .. }
                    | Effect::DestroyMatchingPermanent { .. }
                    | Effect::DestroyNonblack
                    | Effect::DestroyNonblackNoRegeneration { .. }
                    | Effect::DamageCreature(_)
                    | Effect::DamageCreatureWithFlying { .. }
                    | Effect::DamageTarget(_)
                    | Effect::DamagePlayerOrWalker(_)
                    | Effect::DividedDamage { .. }
                    | Effect::DamageX
            )
        }) {
            return Ok(false);
        }
        let spell = self.instant_responses(controller).find_map(|(source, c)| {
            if c.spell.contains(&Effect::PhaseControlledNonlands) {
                let costs = CastCosts {
                    permanent_targets: &[super::depths::PermanentRef { controller, id }],
                    ..Default::default()
                };
                self.payment_for_cast(controller, source, Target::None, costs)
                    .ok()?;
                return Some((source, true));
            }
            (c.spell.iter().any(|e| {
                matches!(
                    e,
                    Effect::GrantShroud | Effect::GrantHexproof { .. } | Effect::PhaseOut { .. }
                )
            }) && self
                .payment_from_x(controller, source, target, 0, true)
                .is_ok())
            .then_some((source, false))
        });
        if let Some((source, multiple)) = spell {
            if multiple {
                self.cast_targeting_controlled_permanents(controller, source, &[id])?;
            } else {
                self.cast_with_priority(controller, source, target, 0)?;
            }
            return Ok(true);
        }
        Ok(false)
    }
    fn exile_in_response(&mut self) -> Result<bool, &'static str> {
        let Some(StackItem::Spell(threat)) = self.stack.last() else {
            return Ok(false);
        };
        if threat.card.reanimation().is_none() {
            return Ok(false);
        }
        let caster = threat.caster.opponent();
        let response = threat
            .graveyard_recipients()
            .filter_map(|chosen| {
                let c = self
                    .player(chosen.owner)
                    .graveyard
                    .iter()
                    .find(|c| c.graveyard_id == Some(chosen.id))?;
                let target = chosen.target();
                self.instant_responses(caster).find_map(|(source, card)| {
                    (card.graveyard_exile().is_some()
                        && self.payment_from_x(caster, source, target, 0, true).is_ok())
                    .then_some((c.printed_mana_value(), source, target))
                })
            })
            .max_by_key(|(value, ..)| *value);
        if let Some((_, source, target)) = response {
            self.cast_with_priority(caster, source, target, 0)?;
            return Ok(true);
        }
        Ok(false)
    }
    fn counter_response(&self, holder: Option<Seat>) -> Option<(Seat, CastFrom, Target, u16)> {
        let item = self.stack.last()?;
        let (seat, target) = match item {
            StackItem::Spell(s) => (s.caster.opponent(), Target::Spell(s.id)),
            item => {
                let ability = self.stack.top_ability()?;
                let seat = match *item {
                    StackItem::PactPayment(owner, cost) => {
                        if self.loss_prevented(owner)
                            || self
                                .player(owner)
                                .pay_ability(cost.mana(), 0, Default::default())
                                .is_some()
                        {
                            return None;
                        }
                        owner
                    }
                    StackItem::Counter(id) => {
                        let spell = self.spell(id)?;
                        if !self.spell_can_be_countered(spell) {
                            return None;
                        }
                        spell.caster
                    }
                    StackItem::Entry {
                        controller,
                        entering,
                        ref trigger,
                        ..
                    } if matches!(trigger.action, super::EntryAction::SacrificeUnlessPower(_)) => {
                        if !self
                            .player(controller)
                            .battlefield
                            .iter()
                            .any(|b| b.id == entering)
                        {
                            return None;
                        }
                        controller
                    }
                    _ => ability.controller.opponent(),
                };
                (seat, Target::Ability(ability.id))
            }
        };
        if holder.is_some_and(|holder| holder != seat) {
            return None;
        }
        let saving_trigger = matches!(
            item,
            StackItem::PactPayment(_, _) | StackItem::WinAtLife(_, _)
        ) || matches!(item, StackItem::Entry { trigger, .. } if matches!(trigger.action, super::EntryAction::SacrificeUnlessPower(_)));
        self.instant_responses(seat).find_map(|(src, card)| {
            let useful = (card.spell_return_targets().is_some()
                || (card.spell.iter().any(|e| matches!(e, Effect::Counter(rule) if rule.ai_minimum_mana_value.is_none_or(|minimum| {
                        matches!(item, StackItem::Spell(s) if s.card.mana_value_on_stack() >= minimum)
                    }))) && self.target_can_be_countered(target)))
                && (saving_trigger || !self.holds_stifle(seat, card));
            if !useful {
                return None;
            }
            let x = if card.cost.x_symbols > 0 {
                self.ai_x_for(seat, src, target)
            } else {
                0
            };
            self.payment_from_x(seat, src, target, x, true)
                .is_ok()
                .then_some((seat, src, target, x))
        })
    }
    /// Attempt the AI's counterplay. A priority holder can only take its own action.
    pub(crate) fn play_counter_response(
        &mut self,
        holder: Option<Seat>,
    ) -> Result<bool, &'static str> {
        let Some((seat, src, target, x)) = self.counter_response(holder) else {
            return Ok(false);
        };
        let repeats = self.ai_replicates(seat, src, target, u16::MAX);
        self.cast_replicated(seat, src, target, x, repeats)?;
        Ok(true)
    }

    /// Offer legal instant responses before both players pass on the top item.
    pub fn resolve_with_responses(&mut self) -> Result<(), &'static str> {
        while self.outcome == Outcome::InProgress && !self.stack.is_empty() {
            if self.is_search_simulation() {
                crate::ai_timeout::check().map_err(|_| "AI deadline expired")?;
            }
            if let Some((seat, from)) = self.stack.top_ability().and_then(|info| {
                self.consultation_response(info.controller)
                    .map(|from| (info.controller, from))
            }) {
                self.cast_with_priority(seat, from, Target::None, 0)?;
                continue;
            }
            let responding = self
                .stack
                .targets()
                .next_back()
                .map(|(controller, _)| controller.opponent());
            if let Some(seat) = responding
                && self.decision_controller(seat) != seat
            {
                if let Some(play) = crate::duel::controlled_priority_play(self, seat) {
                    crate::duel::apply_priority_play(self, seat, play)?;
                } else {
                    self.resolve_top_with_ai_targets()?;
                }
                continue;
            }
            if !self.checking_one_play
                && !self.is_search_simulation()
                && let Some(seat) = responding
                && self.player(seat).ai_mode == crate::deck_ai::AiMode::FullSimulation
            {
                let plan = crate::duel::simulation_plan(self, seat);
                if let Some(first) = plan.decisions.first() {
                    crate::duel::apply_planned_play(self, seat, first.action.clone())?;
                } else {
                    self.resolve_top_with_ai_targets()?;
                }
                continue;
            }
            if let Some(seat) = responding
                && let Some(play) = self.graveyard_exile_response(seat)
            {
                crate::duel::apply_priority_play(self, seat, play)?;
                continue;
            }
            if self.destroy_empty_depths_in_response()? {
                continue;
            }
            if self.answer_refill()? {
                continue;
            }
            if let Some(seat) = responding {
                let (config, strength) = self.player(seat).response_search;
                if let Some(play) =
                    crate::duel::choose_alternative_cast(self, seat, config, strength)
                {
                    crate::duel::apply_priority_play(self, seat, play)?;
                    continue;
                }
            }
            if let Some(seat) = responding
                && let Some(play) = self.atog_damage_response(seat)
            {
                crate::duel::apply_priority_play(self, seat, play)?;
                continue;
            }
            if self.play_counter_response(None)? {
                continue;
            }
            if let Some(info) = self.stack.top_ability()
                && self.decision_controller(info.controller) == info.controller
                && let Some(play) = self.preferred_artifact_ability_copy(info.controller)
            {
                self.activate_board_ability_for_ai(play)?;
                continue;
            }
            if let Some(seat) = responding
                && let Some(play) = self.preferred_imprinted_copy(seat)
            {
                self.activate_board_ability_for_ai(play)?;
                continue;
            }
            if let Some(crate::duel::PriorityPlay::ManaLoop(play)) =
                self.monolith_mana_play(self.active)
            {
                self.apply_mana_loop(self.active, play)?;
                continue;
            }
            if let Some((seat, index, target)) = self.choose_copy_response() {
                self.cast_with_priority(seat, CastFrom::Hand(index), target, 0)?;
                continue;
            }
            if let Some((seat, index)) = self.choose_stack_draw() {
                self.cast_with_priority(
                    seat,
                    CastFrom::Hand(index),
                    self.hand_selection_target(seat, index),
                    0,
                )?;
                continue;
            }
            if self.answer_with_entry_counter()? {
                continue;
            }
            if let Some((seat, id)) = [self.active, self.active.opponent()]
                .into_iter()
                .find_map(|seat| self.regeneration_response(seat).map(|id| (seat, id)))
            {
                self.activate_regeneration(seat, id)?;
                continue;
            }
            if let Some(seat) = responding
                && let Some(play) = self.preferred_retaliation(seat)
            {
                crate::duel::apply_priority_play(self, seat, play)?;
                continue;
            }
            if let Some(seat) = responding
                && let Some(play) = self.preferred_redirection(seat)
            {
                self.apply_redirection_play(play)?;
                continue;
            }
            if let Some(seat) = responding
                && let Some((source, victim)) = self.preferred_sacrifice_counters(seat)
            {
                self.activate_sacrifice_counters(seat, source, victim)?;
                continue;
            }
            if let Some(seat) = responding
                && let Some(src) = self.turn_protection_response(seat)
            {
                self.cast_with_priority(seat, src, Target::None, 0)?;
                continue;
            }
            if let Some(seat) = responding
                && let Some(play) = self.self_indestructible_response(seat)
            {
                self.activate_board_ability_for_ai(play)?;
                continue;
            }
            if !self.answer_with_intervention()?
                && !self.answer_with_protection()?
                && !self.exile_in_response()?
                && !self.prevent_damage_in_response()?
                && !self.protect_creature_in_response()?
            {
                self.resolve_top_with_ai_targets()?;
            }
        }
        Ok(())
    }
}
