use super::{
    Destination, EntryPermanentEffect, Game, LibraryChoice, LibrarySelection, ResolutionChoice,
    Seat, StackItem, StatCounter, Target, TokenCount, TokenEffect,
    batch_entry::TargetPump,
    cauldron::GraveyardCard,
    control::Visit,
    damage::{DamageCounters, DamageSource},
    entry_card_choice::{GraveyardMove, GraveyardTrigger},
    targeted_permanents,
    validity::{self, Comparison},
};
use std::{num::NonZeroU16, ops::RangeInclusive, sync::Arc};

pub(super) type IgnoreChooser<'c> = dyn Fn(Seat, Seat, &[u16]) -> usize + 'c;

#[derive(Clone, Copy, Default)]
pub(super) struct Choices<'c> {
    pub(super) ignore: Option<&'c IgnoreChooser<'c>>,
    pub(super) library: Option<&'c super::library_selection::DiceLibraryChooser<'c>>,
}

impl Choices<'_> {
    pub(super) fn select_library(
        self,
        game: &mut Game,
        seat: Seat,
        rule: LibrarySelection,
        provided: Option<&LibraryChoice>,
    ) -> Result<(), &'static str> {
        let Some(choose) = self.library else {
            return game.select_library(seat, rule, provided);
        };
        let seen = game
            .player(seat)
            .library
            .iter()
            .rev()
            .take(rule.look())
            .collect::<Vec<_>>();
        let choice = choose(seat, &seen, rule);
        game.select_library(seat, rule, Some(&choice))
    }
}

impl<'c> ResolutionChoice<'c, '_> {
    pub(super) fn dice_choices(self) -> Choices<'c> {
        match self {
            Self::Dice(choices) => choices,
            _ => Choices::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Spec {
    pub(crate) sides: NonZeroU16,
    pub(crate) count: u16,
    pub(crate) ignore_lowest: u16,
    pub(crate) modifier: i16,
    pub(crate) to_visit: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Value<'a> {
    Fixed(i32),
    Total,
    Highest,
    Different,
    Even,
    Odd,
    Maximums,
    MatchingPermanents(&'a str),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action<'a> {
    Draw(Value<'a>),
    Scry(Value<'a>),
    SelectLibrary(LibrarySelection),
    Mill(Value<'a>),
    Damage(Value<'a>, DamageRecipient),
    Life {
        amount: Value<'a>,
        lose: bool,
        opponents: bool,
    },
    Tokens(TokenEffect<'a>, Value<'a>),
    OpenAttractions(u16),
    Counters(StatCounter, Value<'a>),
    Pump(TargetPump, Value<'a>, Value<'a>),
    Win,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DamageRecipient {
    Opponents,
    Source,
}

pub(crate) type Condition<'a> = (Value<'a>, Comparison, Value<'a>);

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Instruction<'a> {
    pub step: Step<'a>,
    pub condition: Option<Condition<'a>>,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Step<'a> {
    Action(Action<'a>),
    Branch {
        test: Condition<'a>,
        yes: Box<[Instruction<'a>]>,
        no: Box<[Instruction<'a>]>,
    },
}

impl<'a> Instruction<'a> {
    fn any_action(&self, predicate: impl Fn(Action<'a>) -> bool + Copy) -> bool {
        match &self.step {
            Step::Action(action) => predicate(*action),
            Step::Branch { yes, no, .. } => yes.iter().chain(no).any(|s| s.any_action(predicate)),
        }
    }

    fn collect_tokens(&self, effects: &mut Vec<TokenEffect<'a>>) {
        match &self.step {
            Step::Action(Action::Tokens(token, _)) => effects.push(*token),
            Step::Branch { yes, no, .. } => {
                for step in yes.iter().chain(no) {
                    step.collect_tokens(effects);
                }
            }
            Step::Action(_) => {}
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Plan<'a> {
    pub(crate) spec: Spec,
    pub(crate) count: RollCount<'a>,
    pub(crate) cases: Box<[(RangeInclusive<i32>, Vec<Instruction<'a>>)]>,
    pub(crate) then: Vec<Instruction<'a>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RollCount<'a> {
    Fixed,
    PaidX,
    MatchingPermanents(&'a str),
    TreasureMana { plus: u16 },
}

#[derive(Clone, Copy, Default)]
pub(super) struct RollOptions<'c> {
    pub x: u16,
    pub treasure: u16,
    pub(super) ignore: Option<&'c IgnoreChooser<'c>>,
}

impl<'a> Plan<'a> {
    pub(super) fn uses_library(&self) -> bool {
        self.cases
            .iter()
            .flat_map(|(_, actions)| actions)
            .chain(&self.then)
            .any(|step| {
                step.any_action(|a| matches!(a, Action::Scry(_) | Action::SelectLibrary(_)))
            })
    }

    pub(super) fn token_effects(&self) -> impl Iterator<Item = TokenEffect<'a>> + '_ {
        token_effects(
            self.cases
                .iter()
                .flat_map(|(_, actions)| actions)
                .chain(&self.then),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ResultCheck {
    Compare(Comparison, i64),
    Highest,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Reaction<'a> {
    Actions(Arc<[Instruction<'a>]>),
    TapOrUntap(&'a str),
    MoveGraveyard(GraveyardMove<'a>),
    ReturnSelf { battlefield: bool },
}

impl<'a> Reaction<'a> {
    pub(super) fn token_effects(&self) -> impl Iterator<Item = TokenEffect<'a>> + '_ {
        token_effects(match self {
            Reaction::Actions(actions) => actions.iter(),
            _ => [].iter(),
        })
    }
}

fn token_effects<'a, 'b>(
    actions: impl Iterator<Item = &'b Instruction<'a>>,
) -> impl Iterator<Item = TokenEffect<'a>>
where
    'a: 'b,
{
    let mut effects = Vec::new();
    for instruction in actions {
        instruction.collect_tokens(&mut effects);
    }
    effects.into_iter()
}

#[derive(Debug, Eq, PartialEq)]
pub struct Trigger<'a> {
    pub once: bool,
    pub player: super::phase_trigger::PlayerFilter,
    pub sides: Option<u16>,
    pub number: Option<usize>,
    pub visit_only: bool,
    pub natural: bool,
    pub(crate) optional: bool,
    pub(crate) check: Box<[ResultCheck]>,
    pub(crate) reaction: Reaction<'a>,
}

#[derive(Clone, Copy, Debug)]
struct Die {
    natural: u16,
    result: i32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Summary {
    total: i32,
    highest: i32,
    different: i32,
    even: i32,
    odd: i32,
    maximums: i32,
}

#[derive(Clone, Copy, Debug)]
enum Source {
    Permanent(Visit, Option<DamageSource>),
    Graveyard(GraveyardCard),
    SpellOrDeparted,
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    controller: Seat,
    source: Source,
    pub(super) source_card: Option<super::card_identity::CardId>,
    edition: &'a str,
    summary: Summary,
    effect: PendingEffect<'a>,
    pub(super) optional: bool,
}

#[derive(Clone, Debug)]
enum PendingEffect<'a> {
    Actions(Arc<[Instruction<'a>]>),
    ReturnSelf { battlefield: bool },
}

impl Pending<'_> {
    pub(super) fn damage_source_mut(&mut self) -> Option<&mut DamageSource> {
        match &mut self.source {
            Source::Permanent(_, damage) => damage.as_mut(),
            _ => None,
        }
    }

    pub(super) fn damage_source(&self) -> Option<DamageSource> {
        match self.source {
            Source::Permanent(_, damage) => damage,
            _ => None,
        }
    }
}

fn nonnegative_count(n: i32) -> u16 {
    n.clamp(0, i32::from(u16::MAX)) as u16
}

impl Trigger<'_> {
    fn matches_player(&self, game: &Game, controller: Seat, roller: Seat) -> bool {
        use super::phase_trigger::PlayerFilter;
        match self.player {
            PlayerFilter::Any => true,
            PlayerFilter::Controller => controller == roller,
            PlayerFilter::Opponent => !game.allied(controller, roller),
        }
    }

    fn matches_die(&self, spec: Spec, die: Die, number: usize) -> bool {
        let value = if self.natural {
            i32::from(die.natural)
        } else {
            die.result
        };
        self.number.is_none_or(|n| n == number)
            && (self.check.is_empty()
                || self.check.iter().any(|check| match *check {
                    ResultCheck::Compare(op, limit) => op.test(i64::from(value), limit),
                    ResultCheck::Highest => value == i32::from(spec.sides.get()),
                }))
    }
}

impl<'a> Game<'a> {
    pub(super) fn legal_die_replacement_target(&self, roller: Seat) -> bool {
        self.player_result(roller) == Some(super::PlayerResult::Playing)
            && !self.player(roller).protected_until_next_turn
    }

    /// Choose a die by index after each replacement roll. The chooser, roller and sorted natural
    /// results are passed in that order. Unavailable indices preserve the pre-resolution game.
    pub fn resolve_top_choosing_ignored_dice(
        &mut self,
        choose: impl Fn(Seat, Seat, &[u16]) -> usize,
    ) -> Result<(), &'static str> {
        self.resolve_top_with_dice_choices(Choices {
            ignore: Some(&choose),
            library: None,
        })
    }

    /// Also choose the resulting library action, after the roll determines its branch.
    pub fn resolve_top_choosing_dice_and_library(
        &mut self,
        ignore: impl Fn(Seat, Seat, &[u16]) -> usize,
        library: impl Fn(Seat, &[&super::Card<'_>], LibrarySelection) -> LibraryChoice,
    ) -> Result<(), &'static str> {
        self.resolve_top_with_dice_choices(Choices {
            ignore: Some(&ignore),
            library: Some(&library),
        })
    }

    pub(super) fn resolve_top_with_dice_choices(
        &mut self,
        choices: Choices,
    ) -> Result<(), &'static str> {
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::Dice(choices), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    /// Advance the phase and choose ignored dice for any turn-based Attraction roll.
    pub fn advance_choosing_ignored_dice(
        &mut self,
        choose: impl Fn(Seat, Seat, &[u16]) -> usize,
    ) -> Result<(), &'static str> {
        let mut next = self.clone();
        next.advance_with_die_choice(&[], Some(&choose))?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_scry_roll(
        &mut self,
        seat: Seat,
        spec: Spec,
        choice: Option<&LibraryChoice>,
        dice: Choices,
    ) -> Result<(), &'static str> {
        let total = self.roll_dice(seat, spec, dice.ignore)?.total;
        dice.select_library(
            self,
            seat,
            LibrarySelection::Scry(nonnegative_count(total)),
            choice,
        )
    }

    pub(super) fn roll_d6(
        &mut self,
        seat: Seat,
        to_visit: bool,
        choose: Option<&IgnoreChooser<'_>>,
    ) -> Result<i32, &'static str> {
        Ok(self
            .roll_dice(
                seat,
                Spec {
                    sides: NonZeroU16::new(6).unwrap(),
                    count: 1,
                    ignore_lowest: 0,
                    modifier: 0,
                    to_visit,
                },
                choose,
            )?
            .total)
    }

    fn roll_dice(
        &mut self,
        seat: Seat,
        spec: Spec,
        choose: Option<&IgnoreChooser<'_>>,
    ) -> Result<Summary, &'static str> {
        if spec.count == 0 {
            return Ok(Summary::default());
        }
        self.priority_barrier("A die was rolled");
        let mut chosen_ignores = std::mem::take(&mut self.player_mut(seat).die_ignore_choosers);
        chosen_ignores
            .retain(|&chooser| self.player_result(chooser) == Some(super::PlayerResult::Playing));
        let extra = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|body| {
                body.card.extra_die_ignore_lowest
                    && !body.card.intrinsic_abilities_removed
                    && !body.card.face_down
            })
            .count();
        let sides = u64::from(spec.sides.get());
        let mut dice: Vec<_> = (0..usize::from(spec.count) + extra + chosen_ignores.len())
            .map(|_| {
                let natural = (self.rng.below(sides) + 1) as u16;
                Die {
                    natural,
                    result: i32::from(natural) + i32::from(spec.modifier),
                }
            })
            .collect();
        dice.sort_unstable_by_key(|die| die.natural);
        dice.drain(..(usize::from(spec.ignore_lowest) + extra).min(dice.len()));
        for chooser in chosen_ignores {
            if dice.is_empty() {
                break;
            }
            let index = if let Some(choose) = choose {
                let values = dice.iter().map(|die| die.natural).collect::<Vec<_>>();
                let index = choose(chooser, seat, &values);
                if index >= dice.len() {
                    return Err("invalid die to ignore");
                }
                index
            } else {
                self.rng.below(dice.len() as u64) as usize
            };
            dice.remove(index);
        }
        let first = self.player(seat).dice_results.len() + 1;
        for die in &dice {
            self.player_mut(seat).dice_results.push(die.result);
            self.log.push(super::GameLogEntry::DieRolled {
                player: seat,
                result: die.result,
                to_visit: spec.to_visit,
            });
        }
        let even = dice.iter().filter(|die| die.result % 2 == 0).count() as i32;
        let summary = Summary {
            total: dice
                .iter()
                .map(|die| die.result)
                .fold(0, i32::saturating_add),
            highest: dice.iter().map(|die| die.result).max().unwrap_or_default(),
            different: i32::from(!dice.is_empty())
                + dice
                    .windows(2)
                    .filter(|pair| pair[0].result != pair[1].result)
                    .count() as i32,
            even,
            odd: dice.len() as i32 - even,
            maximums: dice
                .iter()
                .filter(|die| die.natural == spec.sides.get())
                .count() as i32,
        };
        if !dice.is_empty() {
            self.queue_dice_triggers(seat, spec, &dice, first, summary);
        }
        Ok(summary)
    }

    fn queue_dice_triggers(
        &mut self,
        roller: Seat,
        spec: Spec,
        dice: &[Die],
        first: usize,
        summary: Summary,
    ) {
        for controller in self.turn_order() {
            let player = self.player(controller);
            let sources = player
                .battlefield
                .iter()
                .filter_map(|body| {
                    if body.card.dice_triggers.is_empty()
                        || body.card.intrinsic_abilities_removed
                        || body.card.face_down
                    {
                        return None;
                    }
                    Some((
                        &body.card,
                        Some(body),
                        Source::Permanent(Visit::of(body)?, None),
                    ))
                })
                .chain(player.graveyard.iter().filter_map(|card| {
                    if card.dice_triggers.is_empty() {
                        return None;
                    }
                    Some((
                        card,
                        None,
                        Source::Graveyard(GraveyardCard {
                            owner: controller,
                            id: card.graveyard_id?,
                        }),
                    ))
                }));
            let mut queued = Vec::new();
            for (card, body, source) in sources {
                for trigger in &*card.dice_triggers {
                    if trigger.visit_only && !spec.to_visit
                        || trigger.sides.is_some_and(|sides| sides != spec.sides.get())
                        || !trigger.matches_player(self, controller, roller)
                    {
                        continue;
                    }
                    let make = |summary| {
                        let (effect, source) = match (&trigger.reaction, source, body) {
                            (
                                Reaction::Actions(actions),
                                Source::Permanent(visit, _),
                                Some(body),
                            ) => {
                                let damage = actions
                                    .iter()
                                    .any(|instruction| {
                                        instruction.any_action(|action| {
                                            matches!(action, Action::Damage(..))
                                        })
                                    })
                                    .then(|| DamageSource::permanent(controller, body));
                                (
                                    PendingEffect::Actions(actions.clone()),
                                    Source::Permanent(visit, damage),
                                )
                            }
                            (Reaction::ReturnSelf { battlefield }, Source::Graveyard(_), _) => (
                                PendingEffect::ReturnSelf {
                                    battlefield: *battlefield,
                                },
                                source,
                            ),
                            (Reaction::TapOrUntap(valid), _, Some(body)) => {
                                let pending = targeted_permanents::Pending::entry_permanent(
                                    controller,
                                    body,
                                    valid,
                                    EntryPermanentEffect::TapOrUntap,
                                    1,
                                    1,
                                )
                                .with_optional_choice(trigger.optional);
                                return Some(StackItem::TargetedPermanents(pending));
                            }
                            (Reaction::MoveGraveyard(rule), Source::Permanent(visit, _), _) => {
                                return Some(StackItem::EntryGraveyard(GraveyardTrigger::new(
                                    controller,
                                    controller,
                                    Some(visit),
                                    *rule,
                                )));
                            }
                            _ => return None,
                        };
                        Some(StackItem::DiceTrigger(Pending {
                            controller,
                            source,
                            source_card: card.game_id,
                            edition: card.edition,
                            summary,
                            effect,
                            optional: trigger.optional,
                        }))
                    };
                    if trigger.once {
                        queued.extend(make(summary));
                        continue;
                    }
                    for (i, &die) in dice.iter().enumerate() {
                        if trigger.matches_die(spec, die, first + i) {
                            queued.extend(make(Summary {
                                total: die.result,
                                highest: die.result,
                                ..Summary::default()
                            }));
                        }
                    }
                }
            }
            if !queued.is_empty() {
                self.pending_triggers[controller as usize].extend(queued);
            }
        }
    }

    pub(super) fn resolve_dice_trigger(
        &mut self,
        pending: Pending<'a>,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        if pending.optional && matches!(choice, ResolutionChoice::OptionalPermanentTrigger(false)) {
            return Ok(());
        }
        match (pending.effect, pending.source) {
            (PendingEffect::Actions(actions), _) => self.resolve_dice_actions(
                pending.controller,
                pending.source,
                pending.edition,
                pending.summary,
                &actions,
                &mut |game, seat, rule| game.select_library(seat, rule, None),
            ),
            (PendingEffect::ReturnSelf { battlefield: true }, Source::Graveyard(card)) => {
                self.return_graveyard_card(pending.controller, card, false);
                Ok(())
            }
            (PendingEffect::ReturnSelf { battlefield: false }, Source::Graveyard(card)) => {
                if let Some(index) = self
                    .player(card.owner)
                    .graveyard
                    .iter()
                    .position(|c| c.graveyard_id == Some(card.id))
                {
                    self.move_from_graveyard(card.owner, index, Destination::Hand)?;
                }
                Ok(())
            }
            _ => unreachable!("returning dice trigger has a graveyard source"),
        }
    }

    pub(super) fn resolve_dice_plan(
        &mut self,
        seat: Seat,
        source: Option<Visit>,
        edition: &'a str,
        plan: &Plan<'a>,
        choose: &mut impl FnMut(&mut Self, Seat, LibrarySelection) -> Result<(), &'static str>,
        paid: RollOptions<'_>,
    ) -> Result<(), &'static str> {
        let mut spec = plan.spec;
        spec.count = match plan.count {
            RollCount::Fixed => spec.count,
            RollCount::PaidX => paid.x,
            RollCount::MatchingPermanents(valid) => {
                nonnegative_count(self.dice_permanent_count(seat, source, valid))
            }
            RollCount::TreasureMana { plus } => paid.treasure.saturating_add(plus),
        };
        let outcome = self.roll_dice(seat, spec, paid.ignore)?;
        let source = source.map_or(Source::SpellOrDeparted, |visit| {
            Source::Permanent(visit, None)
        });
        if let Some((_, actions)) = plan
            .cases
            .iter()
            .find(|(range, _)| range.contains(&outcome.total))
        {
            self.resolve_dice_actions(seat, source, edition, outcome, actions, choose)?;
        }
        if plan.spec.to_visit {
            self.queue_attraction_visits(seat, outcome.total);
        }
        self.resolve_dice_actions(seat, source, edition, outcome, &plan.then, choose)
    }

    fn dice_permanent_count(&self, controller: Seat, source: Option<Visit>, valid: &str) -> i32 {
        self.playing_seats()
            .flat_map(|seat| {
                self.player(seat).battlefield.iter().filter(move |body| {
                    validity::battlefield_matches_in_game(
                        self, body, valid, seat, controller, source,
                    )
                })
            })
            .count()
            .try_into()
            .unwrap_or(i32::MAX)
    }

    fn resolve_dice_actions(
        &mut self,
        controller: Seat,
        source: Source,
        edition: &'a str,
        outcome: Summary,
        instructions: &[Instruction<'a>],
        choose: &mut impl FnMut(&mut Self, Seat, LibrarySelection) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        let (source_visit, damage) = match source {
            Source::Permanent(visit, damage) => (Some(visit), damage),
            _ => (None, None),
        };
        for instruction in instructions {
            let value = |game: &Game, input: Value<'a>| match input {
                Value::Fixed(n) => n,
                Value::Total => outcome.total,
                Value::Highest => outcome.highest,
                Value::Different => outcome.different,
                Value::Even => outcome.even,
                Value::Odd => outcome.odd,
                Value::Maximums => outcome.maximums,
                Value::MatchingPermanents(valid) => {
                    game.dice_permanent_count(controller, source_visit, valid)
                }
            };
            let count = |game: &Game, input| nonnegative_count(value(game, input));
            let passes = |(left, comparison, right): Condition<'a>| {
                comparison.test(i64::from(value(self, left)), i64::from(value(self, right)))
            };
            if !instruction.condition.is_none_or(passes) {
                continue;
            }
            let action = match &instruction.step {
                Step::Action(action) => *action,
                Step::Branch { test, yes, no } => {
                    let branch = if passes(*test) { yes } else { no };
                    self.resolve_dice_actions(
                        controller, source, edition, outcome, branch, choose,
                    )?;
                    continue;
                }
            };
            match action {
                Action::Draw(n) => self.draw_cards(controller, count(self, n)),
                Action::Scry(n) => {
                    choose(self, controller, LibrarySelection::Scry(count(self, n)))?
                }
                Action::SelectLibrary(rule) => choose(self, controller, rule)?,
                Action::Mill(n) => self.mill(controller, usize::from(count(self, n))),
                Action::Damage(n, recipient) => {
                    let Some(damage) = damage else {
                        continue;
                    };
                    let targets: Vec<_> = match recipient {
                        DamageRecipient::Opponents => {
                            self.opponents(controller).map(Target::Player).collect()
                        }
                        DamageRecipient::Source => source_visit
                            .and_then(|visit| visit.find(self))
                            .map(|target| target.target())
                            .into_iter()
                            .collect(),
                    };
                    let amount = count(self, n);
                    let damage = damage.at_resolution(self);
                    let mut counters = DamageCounters::default();
                    for target in targets {
                        self.apply_damage(target, amount, true, damage, None, &mut counters);
                    }
                    counters.place(self, true);
                }
                Action::Life {
                    amount,
                    lose,
                    opponents,
                } => {
                    let amount = i32::from(count(self, amount));
                    let delta = if lose { -amount } else { amount };
                    if opponents {
                        let opponents: Vec<_> = self.opponents(controller).collect();
                        for opponent in opponents {
                            self.change_life_from_ability(opponent, delta, controller);
                        }
                    } else {
                        self.change_life_from_ability(controller, delta, controller);
                    }
                }
                Action::Tokens(mut template, n) => {
                    template.count = TokenCount::Fixed(count(self, n));
                    self.make_tokens(controller, edition, template, 0)?;
                }
                Action::OpenAttractions(n) => self.open_attractions(controller, n),
                Action::Counters(kind, n) => {
                    if let Some(target) = source_visit.and_then(|visit| visit.find(self)) {
                        self.place_stat_counters(
                            controller,
                            target.controller,
                            target.id,
                            kind,
                            count(self, n),
                        );
                    }
                }
                Action::Pump(pump, power, toughness) => {
                    if let Some(target) = source_visit.and_then(|visit| visit.find(self)) {
                        let (power, toughness) = (value(self, power), value(self, toughness));
                        let stamp = self.next_effect_timestamp();
                        if let Some(body) = self
                            .player_mut(target.controller)
                            .battlefield
                            .iter_mut()
                            .find(|body| body.id == target.id)
                        {
                            pump.apply_with_bonus(body, stamp, power, toughness);
                        }
                    }
                }
                Action::Win => {
                    if self.outcome == super::Outcome::InProgress && !self.win_prevented(controller)
                    {
                        self.outcome = super::Outcome::Win(controller);
                    }
                }
            }
        }
        Ok(())
    }
}
