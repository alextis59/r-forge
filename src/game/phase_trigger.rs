use super::{
    Card, Destination, Game, GraveyardCount, LibrarySelection, ManaCost, Phase, ResolutionChoice,
    Seat, StackItem, StatCounter, Target, TokenEffect,
    batch_entry::TargetPump,
    control::Visit,
    damage::{DamageCounters, DamageSource},
    depths::PermanentRef,
    validity::{self, Comparison},
};
use std::sync::Arc;

pub(super) type ChooseDiscards<'c> = dyn Fn(Seat, &[Card], usize) -> Vec<usize> + 'c;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerFilter {
    Any,
    Controller,
    Opponent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Condition<'a> {
    Always,
    SourceUntapped,
    SourceTapped,
    SourceAttacked(bool),
    SourceHitOpponent,
    ActiveHand(CountCheck),
    RememberedCard(&'a str, CountCheck),
    LibraryTop(&'a str, CountCheck),
    AllPresent(&'a str),
    Presence {
        scope: PresenceScope,
        valid: &'a str,
        count: CountCheck,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PresenceScope {
    Battlefield,
    ActiveBattlefield,
    Source,
    ControllerGraveyard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CountCheck(Comparison, i64);

impl CountCheck {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (comparison, count) = Comparison::parse(text)?;
        Some(Self(comparison, count))
    }

    pub(super) fn allows(self, count: i64) -> bool {
        self.0.test(count, self.1)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gate<'a> {
    Always,
    Delirium,
    Revolt,
    Monarch,
    Initiative,
    Morbid(CountCheck),
    OpponentsLostLife(CountCheck),
    DistinctCreaturePowers(CountCheck),
    NonlandEntries(CountCheck),
    ActiveHand(CountCheck),
    Value(Amount<'a>, CountCheck),
    Compare(Amount<'a>, AmountComparison<'a>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AmountComparison<'a> {
    comparison: Comparison,
    threshold: Amount<'a>,
}

impl<'a> AmountComparison<'a> {
    pub(crate) fn new(comparison: Comparison, threshold: Amount<'a>) -> Self {
        Self {
            comparison,
            threshold,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recipient {
    Controller,
    Active,
    Opponents,
    Everyone,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TargetSelection<'a> {
    pub valid: &'a str,
    pub minimum: u16,
    pub maximum: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PermanentSubject<'a> {
    Source,
    Choose(TargetSelection<'a>),
    Chosen,
    Matching(&'a str),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PermanentAction<'a> {
    Counters(StatCounter, Amount<'a>),
    Animate(super::animation::Animation<'a>),
    RemoveCounters(StatCounter, u16),
    RuleCounters(super::rule_counters::Kind, Amount<'a>),
    Pump(TargetPump, [Option<Amount<'a>>; 2]),
    ShareKeywords(&'a str, super::Keywords),
    CopyTokensUntilEndStep(Amount<'a>),
    SetTapped(bool),
    Move(Destination),
    Destroy { regenerate: bool },
    Sacrifice,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceStat {
    Power,
    Toughness,
}

impl SourceStat {
    fn value(self, game: &Game, source: Visit) -> i32 {
        let stats = source
            .last_known(game)
            .and_then(super::InPlay::signed_power_toughness)
            .unwrap_or_default();
        self.stat_value(stats)
    }

    fn stat_value(self, (power, toughness): (i64, i64)) -> i32 {
        let value = match self {
            Self::Power => power,
            Self::Toughness => toughness,
        };
        value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Amount<'a> {
    Fixed(i32),
    Source { stat: SourceStat, subtract: bool },
    Calculated(super::characteristic_amount::Amount<'a>),
    Deaths(&'a str),
    TotalStats(&'a str, SourceStat),
}

impl Amount<'_> {
    fn signed(self, game: &Game, controller: Seat, source: Visit) -> i32 {
        match self {
            Self::Fixed(n) => n,
            Self::Source { stat, subtract } => {
                let value = stat.value(game, source);
                if subtract {
                    value.saturating_neg()
                } else {
                    value
                }
            }
            Self::Calculated(amount) => {
                let body = source.last_known(game);
                if let Some(body) = body {
                    amount.evaluate(game, controller, &body.card, Some(body))
                } else {
                    amount.evaluate(game, controller, &super::Card::plain(""), None)
                }
            }
            Self::Deaths(valid) => game
                .graveyard_entries_this_turn()
                .filter(|(seat, body)| {
                    validity::battlefield_matches_in_game(
                        game,
                        body,
                        valid,
                        *seat,
                        controller,
                        Some(source),
                    )
                })
                .count()
                .try_into()
                .unwrap_or(i32::MAX),
            Self::TotalStats(valid, stat) => game
                .playing_seats()
                .flat_map(|seat| {
                    game.player(seat).battlefield.iter().filter(move |body| {
                        validity::battlefield_matches_in_game(
                            game,
                            body,
                            valid,
                            seat,
                            controller,
                            Some(source),
                        )
                    })
                })
                .filter_map(super::InPlay::signed_power_toughness)
                .map(|pair| stat.stat_value(pair))
                .fold(0, i32::saturating_add),
        }
    }

    fn count(self, game: &Game, controller: Seat, source: Visit) -> u16 {
        self.signed(game, controller, source)
            .clamp(0, i32::from(u16::MAX)) as u16
    }
}

impl PermanentAction<'_> {
    pub(super) fn helps_target(self) -> bool {
        match self {
            Self::Counters(kind, _) => kind != StatCounter::Minus,
            Self::RemoveCounters(kind, _) => kind == StatCounter::Minus,
            Self::RuleCounters(kind, _) => kind == super::rule_counters::Kind::Shield,
            Self::Pump(pump, _) => !pump.curse,
            Self::ShareKeywords(..) | Self::Animate(_) | Self::CopyTokensUntilEndStep(_) => true,
            Self::SetTapped(tapped) => !tapped,
            Self::Move(_) | Self::Destroy { .. } | Self::Sacrifice => false,
        }
    }

    pub(super) fn is_counter(self) -> bool {
        matches!(self, Self::Counters(..) | Self::RuleCounters(..))
    }

    pub(super) fn destination(self) -> Option<Destination> {
        match self {
            Self::Move(destination) => Some(destination),
            Self::Destroy { .. } | Self::Sacrifice => Some(Destination::Graveyard),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Effect<'a> {
    Draw(Recipient, Amount<'a>),
    ToggleBattlefieldTaps,
    UntapCreaturesByDungeon,
    Win,
    Damage(Recipient, Amount<'a>, bool),
    DamageSource(Amount<'a>),
    ExtraTurns(Recipient, u16),
    ChangeLife(Recipient, Amount<'a>, bool),
    GainLostLife(Recipient),
    GainRememberedDamage(Recipient),
    CleanupRemembered,
    LoseHalfLife {
        round_up: bool,
    },
    Mill(Recipient, Amount<'a>),
    SearchActiveLibrary,
    SelectLibrary(LibrarySelection),
    RollThenScry(super::dice::Spec),
    FlipCoin(Arc<super::coin_flip::Plan<'a>>),
    Peek(Peek<'a>),
    MoveLibraryCard {
        remembered: bool,
        to: LibraryDestination,
        optional: bool,
        forget: bool,
    },
    PlayLibraryCard {
        remembered: bool,
        spells_only: bool,
        forget: bool,
    },
    DamageCreatures(Amount<'a>),
    DiscardHand(Recipient),
    Discard(Recipient, Amount<'a>),
    Permanent(PermanentSubject<'a>, PermanentAction<'a>),
    CopyEnchanted(Amount<'a>),
    TicketOrToken {
        tickets: u16,
        token: TokenEffect<'a>,
        first: StickerReward,
    },
    PlaceSticker(super::stickers::Put),
    Tokens {
        effect: TokenEffect<'a>,
        amount: Option<Amount<'a>>,
        each_opponent: bool,
        must_attack_this_combat: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StickerReward {
    Ticket,
    Token,
    Neither,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Peek<'a> {
    Private { remember: bool },
    Reveal { valid: &'a str, optional: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LibraryDestination {
    Hand,
    Bottom,
    Graveyard,
    Battlefield,
}

/// Choices for a resolving library look with separate reveal and move prompts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PeekChoice {
    pub reveal: Option<bool>,
    pub move_card: Option<bool>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Action<'a> {
    pub effect: Effect<'a>,
    pub condition: Condition<'a>,
    pub gate: Gate<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Timing {
    Step(Phase),
    Main,
    Entry,
    Visit,
    Event,
}

impl Timing {
    fn contains(self, current: Phase) -> bool {
        match self {
            Self::Step(step) => step == current,
            Self::Main => matches!(current, Phase::Main1 | Phase::Main2),
            Self::Entry | Self::Visit | Self::Event => false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub phase: Timing,
    pub players: PlayerFilter,
    pub condition: Condition<'a>,
    pub gate: Gate<'a>,
    pub actions: Arc<[Action<'a>]>,
    pub optional: bool,
    pub mana_cost: Option<Arc<ManaCost>>,
    pub check_on_resolution: bool,
    pub requires_descent: bool,
}

impl<'a> Rule<'a> {
    pub(super) fn entering(
        &self,
        controller: Seat,
        active: Seat,
        body: &super::InPlay<'a>,
    ) -> Option<StackItem<'a>> {
        if self.phase != Timing::Entry {
            return None;
        }
        self.trigger_for(controller, active, body)
    }

    pub(super) fn trigger_for(
        &self,
        controller: Seat,
        active: Seat,
        body: &super::InPlay<'a>,
    ) -> Option<StackItem<'a>> {
        let pending = Pending {
            rule: self.clone(),
            source: Visit::of(body)?,
            controller,
            active,
            edition: body.card.edition,
            damage: DamageSource::permanent(controller, body),
        };
        Some(if pending.target_spec().is_some() {
            StackItem::TargetedPermanents(super::targeted_permanents::Pending::phase(
                controller,
                body.card.colors,
                pending,
            ))
        } else {
            StackItem::PhaseTrigger(Box::new(pending))
        })
    }

    pub(super) fn token_effects(&self) -> impl Iterator<Item = TokenEffect<'a>> {
        let mut tokens = Vec::new();
        collect_action_tokens(&self.actions, &mut tokens);
        tokens.into_iter()
    }

    fn effects(&self) -> impl Iterator<Item = Effect<'a>> {
        self.actions.iter().map(|action| action.effect.clone())
    }

    fn names_active_player(&self) -> bool {
        self.condition.names_active_player()
            || matches!(self.gate, Gate::ActiveHand(_))
            || any_action(&self.actions, |action| {
                action.condition.names_active_player()
                    || matches!(action.gate, Gate::ActiveHand(_))
                    || matches!(
                        action.effect,
                        Effect::Draw(Recipient::Active, _)
                            | Effect::Damage(Recipient::Active, ..)
                            | Effect::ChangeLife(Recipient::Active, ..)
                            | Effect::GainLostLife(Recipient::Active)
                            | Effect::GainRememberedDamage(Recipient::Active)
                            | Effect::Mill(Recipient::Active, _)
                            | Effect::DiscardHand(Recipient::Active)
                            | Effect::Discard(Recipient::Active, _)
                            | Effect::ExtraTurns(Recipient::Active, _)
                            | Effect::ToggleBattlefieldTaps
                    )
            })
    }

    fn has_damage(&self) -> bool {
        any_action(&self.actions, |action| {
            matches!(
                action.effect,
                Effect::Damage(..) | Effect::DamageCreatures(_) | Effect::DamageSource(_)
            )
        })
    }
}

pub(super) fn collect_action_tokens<'a>(actions: &[Action<'a>], tokens: &mut Vec<TokenEffect<'a>>) {
    for action in actions {
        match &action.effect {
            Effect::Tokens { effect, .. } | Effect::TicketOrToken { token: effect, .. } => {
                tokens.push(*effect);
            }
            Effect::FlipCoin(plan) => {
                for branch in plan.branches() {
                    collect_action_tokens(branch, tokens);
                }
            }
            _ => {}
        }
    }
}

fn any_action(actions: &[Action], test: impl Fn(&Action) -> bool + Copy) -> bool {
    actions.iter().any(|action| {
        test(action)
            || matches!(&action.effect, Effect::FlipCoin(plan)
            if plan.branches().any(|branch| any_action(branch, test)))
    })
}

impl Condition<'_> {
    fn names_active_player(self) -> bool {
        matches!(
            self,
            Self::ActiveHand(_)
                | Self::Presence {
                    scope: PresenceScope::ActiveBattlefield,
                    ..
                }
        )
    }

    fn satisfied(self, game: &Game, controller: Seat, active: Seat, source: Visit) -> bool {
        match self {
            Self::Always => true,
            Self::SourceUntapped => source.last_known(game).is_none_or(|body| !body.tapped),
            Self::SourceTapped => source.last_known(game).is_some_and(|body| body.tapped),
            Self::SourceAttacked(expected) => source
                .last_known(game)
                .is_some_and(|body| body.attacked_this_turn == expected),
            Self::SourceHitOpponent => source.last_known(game).is_some_and(|body| {
                game.opponents(controller)
                    .any(|p| body.dealt_damage_to[p as usize])
            }),
            Self::ActiveHand(check) => check.allows(game.player(active).hand.len() as i64),
            Self::RememberedCard(..) | Self::LibraryTop(..) => false,
            Self::AllPresent(filters) => filters.split(',').all(|valid| {
                Self::Presence {
                    scope: PresenceScope::Battlefield,
                    valid,
                    count: CountCheck(Comparison::Ge, 1),
                }
                .satisfied(game, controller, active, source)
            }),
            Self::Presence {
                scope,
                valid,
                count,
            } => {
                let found = match scope {
                    PresenceScope::Battlefield | PresenceScope::ActiveBattlefield => game
                        .playing_seats()
                        .filter(|&seat| scope == PresenceScope::Battlefield || seat == active)
                        .flat_map(|seat| {
                            game.player(seat).battlefield.iter().filter(move |body| {
                                validity::battlefield_matches_in_game(
                                    game,
                                    body,
                                    valid,
                                    seat,
                                    controller,
                                    Some(source),
                                )
                            })
                        })
                        .count(),
                    PresenceScope::Source => {
                        usize::from(source.find(game).is_some_and(|location| {
                            game.permanent_by_ref(location).is_some_and(|body| {
                                validity::battlefield_matches_in_game(
                                    game,
                                    body,
                                    valid,
                                    location.controller,
                                    controller,
                                    Some(source),
                                )
                            })
                        }))
                    }
                    PresenceScope::ControllerGraveyard => game
                        .player(controller)
                        .graveyard
                        .iter()
                        .filter(|card| validity::library_card_matches(card, valid))
                        .count(),
                };
                count.allows(found as i64)
            }
        }
    }
}

impl Gate<'_> {
    fn satisfied(self, game: &Game, controller: Seat, active: Seat, source: Visit) -> bool {
        match self {
            Self::Always => true,
            Self::Delirium => {
                GraveyardCount::distinct_types(game.player(controller).graveyard.iter()) >= 4
            }
            Self::Revolt => game.revolt(controller),
            Self::Monarch => game.monarch() == Some(controller),
            Self::Initiative => game.initiative() == Some(controller),
            Self::Morbid(count) => count.allows(i64::from(
                game.graveyard_entries_this_turn()
                    .any(|(_, body)| body.card.has_type("Creature")),
            )),
            Self::OpponentsLostLife(count) => count.allows(
                game.opponents(controller)
                    .map(|seat| i64::from(game.player(seat).life_lost_this_turn))
                    .sum(),
            ),
            Self::DistinctCreaturePowers(count) => count.allows(
                game.player(controller)
                    .battlefield
                    .iter()
                    .filter_map(|b| b.signed_power_toughness().map(|(power, _)| power))
                    .collect::<std::collections::BTreeSet<_>>()
                    .len() as i64,
            ),
            Self::NonlandEntries(count) => {
                count.allows(i64::from(game.player(controller).nonland_entries_this_turn))
            }
            Self::ActiveHand(check) => check.allows(game.player(active).hand.len() as i64),
            Self::Value(amount, count) => {
                count.allows(i64::from(amount.signed(game, controller, source)))
            }
            Self::Compare(value, check) => check.comparison.test(
                i64::from(value.signed(game, controller, source)),
                i64::from(check.threshold.signed(game, controller, source)),
            ),
        }
    }
}
#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    rule: Rule<'a>,
    source: Visit,
    controller: Seat,
    active: Seat,
    edition: &'a str,
    pub(super) damage: DamageSource,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ActionContext<'a> {
    pub source: Visit,
    pub controller: Seat,
    pub active: Seat,
    pub edition: &'a str,
    pub damage: DamageSource,
}

impl<'a> Pending<'a> {
    pub(super) fn tutor_player(&self) -> Option<Seat> {
        self.rule
            .effects()
            .any(|effect| effect == Effect::SearchActiveLibrary)
            .then_some(self.active)
    }

    pub(super) fn peek_controller(&self, game: &Game) -> Option<Seat> {
        if self.rule.check_on_resolution && !self.conditions_met(game) {
            return None;
        }
        matches!(
            self.rule.actions.first()?.effect,
            Effect::Peek(Peek::Reveal { optional: true, .. })
        )
        .then_some(self.controller)
    }
    pub(super) fn source_card(&self) -> super::card_identity::CardId {
        self.source.card_id()
    }

    pub(super) fn source(&self) -> Visit {
        self.source
    }

    pub(super) fn target_spec(&self) -> Option<(TargetSelection<'a>, PermanentAction<'a>)> {
        self.rule.effects().find_map(|effect| match effect {
            Effect::Permanent(PermanentSubject::Choose(selection), action) => {
                Some((selection, action))
            }
            _ => None,
        })
    }

    fn action_context(&self) -> ActionContext<'a> {
        ActionContext {
            source: self.source,
            controller: self.controller,
            active: self.active,
            edition: self.edition,
            damage: self.damage,
        }
    }

    pub(super) fn damage_source_mut(&mut self) -> Option<&mut DamageSource> {
        self.rule.has_damage().then_some(&mut self.damage)
    }

    pub(super) fn damage_source_record(&self) -> DamageSource {
        self.damage
    }

    pub(super) fn damage_source(&self) -> Option<super::pact::Source> {
        self.rule.has_damage().then_some(self.damage.identity)
    }

    pub(super) fn threatens(&self, game: &Game, target: Seat) -> bool {
        let context = self.action_context();
        (!self.rule.check_on_resolution || self.conditions_met(game))
            && self.rule.actions.iter().any(|action| {
                matches!(action.effect, Effect::Damage(to, n, _) if context.recipients(game, to).any(|s| s == target)
                    && context.action_conditions_met(game, action, None)
                    && n.count(game, self.controller, self.source) > 0)
            })
    }

    fn conditions_met(&self, game: &Game) -> bool {
        self.rule
            .condition
            .satisfied(game, self.controller, self.active, self.source)
            && self
                .rule
                .gate
                .satisfied(game, self.controller, self.active, self.source)
    }
}

impl ActionContext<'_> {
    fn recipients(&self, game: &Game, to: Recipient) -> impl Iterator<Item = Seat> + use<> {
        let allowed = game
            .playing_seats()
            .filter(|&seat| match to {
                Recipient::Controller => seat == self.controller,
                Recipient::Active => seat == self.active,
                Recipient::Opponents => !game.allied(seat, self.controller),
                Recipient::Everyone => true,
            })
            .fold(0u8, |mask, seat| mask | (1 << seat as u8));
        game.seat_order_from(self.active)
            .filter(move |&seat| allowed & (1 << seat as u8) != 0)
    }

    fn ai_accepts_peek_follow_up(&self, game: &Game, actions: &[Action]) -> bool {
        let controller = self.controller;
        // Forge evaluates linked drawbacks at both prompts, before remembering any revealed card.
        actions.iter().skip(1).all(|action| match action.effect {
            Effect::DamageCreatures(amount) => {
                let amount = amount.count(game, controller, self.source);
                let own = game.damage_casualty_value(controller, amount, self.damage);
                let enemy = game
                    .opponents(controller)
                    .min_by_key(|&seat| game.player(seat).life)
                    .map_or(0, |seat| {
                        game.damage_casualty_value(seat, amount, self.damage)
                    });
                own <= enemy
            }
            Effect::Draw(_, amount) if self.source.find(game).is_none() => {
                let player = game.player(controller);
                let count = usize::from(amount.count(game, controller, self.source));
                if count >= player.library.len().saturating_sub(3)
                    && !super::doomsday::draws_through_pile(player, count)
                {
                    return game.wins_empty_draw(controller) && !game.win_prevented(controller);
                }
                player.hand.len() <= 7 || player.has_unlimited_hand()
            }
            _ => true,
        })
    }

    fn action_conditions_met(
        &self,
        game: &Game,
        action: &Action<'_>,
        remembered: Option<&Card>,
    ) -> bool {
        let condition = match action.condition {
            Condition::RememberedCard(filter, comparison)
            | Condition::LibraryTop(filter, comparison) => {
                let subject = if matches!(action.condition, Condition::LibraryTop(..)) {
                    game.player(self.controller).library.last()
                } else {
                    remembered
                };
                comparison.allows(i64::from(subject.is_some_and(|card| {
                    validity::zone_card_matches_in_game(
                        game,
                        card,
                        filter,
                        self.controller,
                        self.controller,
                        Some(self.source),
                    )
                })))
            }
            condition => condition.satisfied(game, self.controller, self.active, self.source),
        };
        condition
            && action
                .gate
                .satisfied(game, self.controller, self.active, self.source)
    }
}

impl Pending<'_> {
    pub(super) fn library_choices(&self) -> usize {
        self.rule
            .effects()
            .filter(|effect| matches!(effect, Effect::SelectLibrary(_) | Effect::RollThenScry(_)))
            .count()
    }

    pub(super) fn is_optional(&self) -> bool {
        self.rule.optional
    }

    fn mana_payment(&self, game: &Game, cost: ManaCost) -> Option<super::PaymentPlan> {
        game.player(self.controller)
            .pay_ability(cost, 0, Default::default())
    }

    pub(super) fn accepts_mana_payment(&self, game: &Game) -> bool {
        self.rule.check_on_resolution && !self.conditions_met(game)
            || self
                .rule
                .mana_cost
                .as_deref()
                .is_none_or(|&cost| self.mana_payment(game, cost).is_some())
    }

    fn ai_accepts_paid_actions(&self, game: &Game) -> bool {
        match self.rule.actions.as_ref() {
            [
                Action {
                    effect:
                        Effect::Permanent(PermanentSubject::Source, PermanentAction::SetTapped(false)),
                    ..
                },
            ] => self
                .source
                .last_known_with_controller(game)
                .is_some_and(|(controller, body)| controller == self.controller && body.tapped),
            _ => true,
        }
    }
}

impl<'a> Game<'a> {
    /// Choose a creature you control when resolving the single-creature dungeon untap branch.
    pub fn resolve_dungeon_untap(&mut self, creature: u64) -> Result<(), &'static str> {
        let Some(StackItem::PhaseTrigger(pending)) = self.stack.last() else {
            return Err("expected a dungeon untap trigger");
        };
        let player = self.player(pending.controller);
        if player.dungeons_completed() > 0
            || !pending
                .rule
                .effects()
                .any(|e| e == Effect::UntapCreaturesByDungeon)
            || !player
                .battlefield
                .iter()
                .any(|b| b.id == creature && b.tapped && b.power_toughness().is_some())
        {
            return Err("invalid dungeon untap choice");
        }
        self.resolve_top_choices(ResolutionChoice::DungeonUntap(creature), None)
    }

    pub fn resolve_phase_sticker_reward(
        &mut self,
        reward: StickerReward,
        sticker: Option<super::stickers::Placement>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::PhaseTrigger(trigger))
            if trigger.rule.actions.iter().any(|a| matches!(a.effect, Effect::TicketOrToken { .. })))
        {
            return Err("expected a ticket or token trigger");
        }
        let mut copy = self.clone();
        copy.resolve_top_choices(ResolutionChoice::PhaseStickerReward(reward, sticker), None)?;
        self.commit_game_copy(copy);
        Ok(())
    }

    fn pending_library_look(&self, controller: Seat) -> Result<&Pending<'a>, &'static str> {
        let Some(StackItem::PhaseTrigger(pending)) = self.stack.last() else {
            return Err("expected a library look trigger");
        };
        if pending.controller != controller
            || !pending
                .rule
                .actions
                .first()
                .is_some_and(|a| matches!(a.effect, Effect::Peek(_)))
            || pending.rule.check_on_resolution && !pending.conditions_met(self)
            || self.stack.needs_priority_trigger_order()
            || self.outcome != super::Outcome::InProgress
        {
            return Err("expected a resolving library look for this player");
        }
        Ok(pending)
    }

    pub fn resolve_phase_peek(
        &mut self,
        controller: Seat,
        choose: impl FnOnce(&Card) -> PeekChoice,
    ) -> Result<(), &'static str> {
        self.pending_library_look(controller)?;
        let choice = self
            .player(controller)
            .library
            .last()
            .map_or_else(PeekChoice::default, choose);
        self.resolve_top_choices(ResolutionChoice::PhasePeek(choice, None), None)
    }

    /// Ask the controller to reveal or play the looked-at library card, if eligible.
    /// An invalid cast leaves the original ability on the stack for another choice.
    pub fn resolve_phase_library_play<'c>(
        &mut self,
        controller: Seat,
        choose: impl FnOnce(&Card) -> (PeekChoice, super::library_play::Choice<'c>),
    ) -> Result<(), &'static str> {
        let pending = self.pending_library_look(controller)?;
        if !pending
            .rule
            .effects()
            .any(|e| matches!(e, Effect::PlayLibraryCard { .. }))
        {
            return Err("this library look does not grant a play");
        }
        let (peek, play) = self.player(controller).library.last().map_or_else(
            || (PeekChoice::default(), super::library_play::Choice::Decline),
            choose,
        );
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::PhasePeek(peek, Some(play)), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    /// Ask each affected player for their discards on resolution. For a peek
    /// trigger, the controller can also specify whether to reveal the top card.
    pub fn resolve_phase_discards(
        &mut self,
        reveal: Option<(Seat, bool)>,
        choose: impl Fn(Seat, &[Card], usize) -> Vec<usize>,
    ) -> Result<(), &'static str> {
        let pending = match self.stack.last() {
            Some(StackItem::PhaseTrigger(pending)) => Some(&**pending),
            Some(StackItem::TargetedPermanents(pending)) => pending.phase_trigger(),
            _ => None,
        };
        let Some(pending) =
            pending.filter(|p| p.rule.effects().any(|e| matches!(e, Effect::Discard(..))))
        else {
            return Err("expected a phase trigger that chooses discards");
        };
        if reveal.is_some_and(|(controller, _)| pending.peek_controller(self) != Some(controller)) {
            return Err("only the controller of the resolving peek can decide");
        }
        let mut next = self.clone();
        next.resolve_top_choices(
            ResolutionChoice::PhaseDiscards(reveal.map(|(_, reveal)| reveal), &choose),
            None,
        )?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn phase_trigger_players(
        &self,
        controller: Seat,
        filter: PlayerFilter,
        names_player: bool,
    ) -> impl Iterator<Item = Seat> + use<> {
        let matches = |seat| match filter {
            PlayerFilter::Any => true,
            PlayerFilter::Controller => seat == controller,
            PlayerFilter::Opponent => !self.allied(controller, seat),
        };
        let lead = matches(self.active).then_some(self.active);
        let partner = self
            .shared_partner(self.active)
            .filter(|&seat| matches(seat));
        lead.into_iter()
            .chain(partner)
            .take(if names_player { 2 } else { 1 })
    }

    pub(super) fn queue_phase_triggers(&mut self) -> bool {
        if !self.players.iter().any(|p| p.seen_phase_trigger) {
            return false;
        }
        let mut queued = false;
        let modifiers = self.source_trigger_modifiers(&[]);
        for controller in self.turn_order() {
            if !self.player(controller).seen_phase_trigger {
                continue;
            }
            let mut queue = Vec::new();
            for body in &self.player(controller).battlefield {
                if self.phase == Phase::Combat
                    && self.is_player_turn(controller)
                    && let Some(&rule) = body.card.combat_attachment_transfer.as_deref()
                    && let Some(pending) =
                        super::attachment_transfer::Pending::combat(controller, body, rule)
                {
                    queue.extend(std::iter::repeat_n(
                        StackItem::AttachmentTransfer(pending),
                        modifiers.count(controller, body),
                    ));
                }
                for rule in body
                    .card
                    .phase_triggers
                    .iter()
                    .chain(
                        body.active_ability_stickers()
                            .filter_map(|sticker| sticker.phase.as_deref()),
                    )
                    .filter(|rule| rule.phase.contains(self.phase))
                {
                    let Some(source) = Visit::of(body) else {
                        continue;
                    };
                    for active in self.phase_trigger_players(
                        controller,
                        rule.players,
                        rule.names_active_player(),
                    ) {
                        let pending = Pending {
                            rule: rule.clone(),
                            source,
                            controller,
                            active,
                            edition: body.card.edition,
                            damage: DamageSource::permanent(controller, body),
                        };
                        if (!rule.requires_descent || self.player(active).descended_this_turn > 0)
                            && pending.conditions_met(self)
                        {
                            let item = if pending.target_spec().is_some() {
                                StackItem::TargetedPermanents(
                                    super::targeted_permanents::Pending::phase(
                                        controller,
                                        body.card.colors,
                                        pending,
                                    ),
                                )
                            } else {
                                StackItem::PhaseTrigger(Box::new(pending))
                            };
                            queue.extend(std::iter::repeat_n(
                                item,
                                modifiers.count(controller, body),
                            ));
                        }
                    }
                }
            }
            queued |= !queue.is_empty();
            self.pending_triggers[controller as usize].extend(queue);
        }
        queued
    }

    pub(super) fn resolve_phase_trigger(
        &mut self,
        pending: Pending<'a>,
        selection: ResolutionChoice,
        targets: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if pending.rule.check_on_resolution && !pending.conditions_met(self)
            || pending.rule.optional
                && matches!(selection, ResolutionChoice::OptionalPermanentTrigger(false))
        {
            return Ok(());
        }
        if let Some(&cost) = pending.rule.mana_cost.as_deref() {
            if matches!(selection, ResolutionChoice::Auto)
                && self.player(pending.controller).controller == super::Controller::Ai
                && !pending.ai_accepts_paid_actions(self)
            {
                return Ok(());
            }
            let Some(plan) = pending.mana_payment(self, cost) else {
                return Ok(());
            };
            self.spend_mana_sources(pending.controller, plan);
        }
        self.resolve_phase_actions(
            pending.action_context(),
            &pending.rule.actions,
            selection,
            targets,
            pending.rule.optional,
        )
    }

    fn resolve_phase_actions(
        &mut self,
        pending: ActionContext<'a>,
        actions: &[Action<'a>],
        selection: ResolutionChoice,
        targets: &[PermanentRef],
        optional: bool,
    ) -> Result<(), &'static str> {
        let peek_choice = match selection {
            ResolutionChoice::RevealPeeked(reveal)
            | ResolutionChoice::PhaseDiscards(Some(reveal), _) => PeekChoice {
                reveal: Some(reveal),
                ..Default::default()
            },
            ResolutionChoice::PhasePeek(choice, _) => choice,
            _ => PeekChoice::default(),
        };
        let ai_peek = self.player(pending.controller).controller == super::Controller::Ai
            && peek_choice.reveal.is_none()
            && actions.first().is_some_and(|action| {
                matches!(
                    action.effect,
                    Effect::Peek(Peek::Reveal { optional: true, .. })
                )
            });
        let accepts_follow_up = !ai_peek || pending.ai_accepts_peek_follow_up(self, actions);
        if optional && matches!(selection, ResolutionChoice::Auto) && !accepts_follow_up {
            return Ok(());
        }
        let mut choices = if let ResolutionChoice::Library(choices) = selection {
            choices.iter()
        } else {
            [].iter()
        };
        let mut life_lost = 0i32;
        let mut remembered_damage = 0i32;
        let mut remembered = None;
        for action in actions {
            let library_choice = if matches!(
                action.effect,
                Effect::SelectLibrary(_) | Effect::RollThenScry(_)
            ) {
                choices.next()
            } else {
                None
            };
            if !pending.action_conditions_met(self, action, remembered.as_ref()) {
                continue;
            }
            match action.effect {
                Effect::UntapCreaturesByDungeon => {
                    let player = &mut self.players[pending.controller as usize];
                    let mut creatures = player
                        .battlefield
                        .iter_mut()
                        .filter(|b| b.power_toughness().is_some());
                    if player.dungeons_completed > 0 {
                        for creature in creatures {
                            creature.untap(&mut self.events);
                        }
                    } else {
                        let chosen = match selection {
                            ResolutionChoice::DungeonUntap(id) => creatures.find(|b| b.id == id),
                            _ => creatures
                                .filter(|b| b.tapped)
                                .max_by_key(|b| crate::state_evaluator::deploy_value(&b.card)),
                        };
                        if let Some(creature) = chosen {
                            creature.untap(&mut self.events);
                        }
                    }
                }
                Effect::ToggleBattlefieldTaps => {
                    for permanent in &mut self.players[pending.active as usize].battlefield {
                        if ["Artifact", "Creature", "Land"]
                            .into_iter()
                            .any(|ty| permanent.card.has_type(ty))
                        {
                            if permanent.tapped {
                                permanent.untap(&mut self.events);
                            } else {
                                permanent.set_tapped(true, &mut self.events);
                            }
                        }
                    }
                }
                Effect::Win => {
                    if !self.win_prevented(pending.controller) {
                        self.outcome = super::Outcome::Win(pending.controller);
                        return Ok(());
                    }
                }
                Effect::SearchActiveLibrary => {
                    let choice = match selection {
                        ResolutionChoice::LibraryTutor(depths, hand) => Some((depths, hand)),
                        _ => None,
                    };
                    self.library_tutor(pending.active, super::LibraryTutor::ToHand, "", choice);
                }
                Effect::Draw(to, cards) => {
                    let cards = cards.count(self, pending.controller, pending.source);
                    for seat in pending.recipients(self, to) {
                        self.draw_cards(seat, cards);
                    }
                }
                Effect::ChangeLife(to, amount, lose) => {
                    let n = amount
                        .signed(self, pending.controller, pending.source)
                        .max(0);
                    let delta = if lose { -n } else { n };
                    let mut lost_this_action = 0i32;
                    for seat in pending.recipients(self, to) {
                        let before = self.player(seat).life;
                        self.change_life_from_ability(seat, delta, pending.controller);
                        if lose {
                            lost_this_action = lost_this_action
                                .saturating_add(before.saturating_sub(self.player(seat).life));
                        }
                    }
                    if lose {
                        life_lost = lost_this_action;
                    }
                }
                Effect::GainLostLife(to) => {
                    for seat in pending.recipients(self, to) {
                        self.change_life_from_ability(seat, life_lost, pending.controller);
                    }
                }
                Effect::GainRememberedDamage(to) => {
                    for seat in pending.recipients(self, to) {
                        self.change_life_from_ability(seat, remembered_damage, pending.controller);
                    }
                }
                Effect::CleanupRemembered => {
                    remembered_damage = 0;
                    remembered = None;
                }
                Effect::LoseHalfLife { round_up } => {
                    for seat in pending.recipients(self, Recipient::Opponents) {
                        self.lose_half_life(seat, round_up);
                    }
                }
                Effect::Damage(to, n, remember) => {
                    let n = n.count(self, pending.controller, pending.source);
                    let mut counters = DamageCounters::default();
                    for seat in pending.recipients(self, to) {
                        let dealt = self.apply_damage(
                            Target::Player(seat),
                            n,
                            true,
                            pending.damage,
                            None,
                            &mut counters,
                        );
                        if remember {
                            remembered_damage = remembered_damage.saturating_add(i32::from(dealt));
                        }
                    }
                    counters.place(self, true);
                }
                Effect::DamageSource(amount) => {
                    if let Some(target) = pending.source.find(self) {
                        let amount = amount.count(self, pending.controller, pending.source);
                        self.deal_damage(target.target(), amount, true, pending.damage);
                    }
                }
                Effect::ExtraTurns(to, amount) => {
                    for seat in pending.recipients(self, to) {
                        self.pending_extra
                            .extend(std::iter::repeat_n((seat, false), usize::from(amount)));
                    }
                }
                Effect::Mill(to, n) => {
                    let n = n.count(self, pending.controller, pending.source);
                    for seat in pending.recipients(self, to) {
                        self.mill(seat, usize::from(n));
                    }
                }
                Effect::SelectLibrary(rule) => {
                    self.select_library(pending.controller, rule, library_choice)?;
                }
                Effect::RollThenScry(spec) => self.resolve_scry_roll(
                    pending.controller,
                    spec,
                    library_choice,
                    selection.dice_choices(),
                )?,
                Effect::FlipCoin(ref plan) => self.resolve_coin_effect(pending, plan, selection)?,
                Effect::Peek(peek) => {
                    let controller = pending.controller;
                    if let Some(top) = self.player(controller).library.last() {
                        let reveal = match peek {
                            Peek::Private { .. } => false,
                            Peek::Reveal { valid, optional } => {
                                (!optional || peek_choice.reveal.unwrap_or(accepts_follow_up))
                                    && validity::zone_card_matches_in_game(
                                        self,
                                        top,
                                        valid,
                                        controller,
                                        controller,
                                        Some(pending.source),
                                    )
                            }
                        };
                        remembered = (reveal || matches!(peek, Peek::Private { remember: true }))
                            .then(|| top.clone());
                        self.peek_library_top(controller, reveal);
                    }
                }
                Effect::MoveLibraryCard {
                    remembered: from_remembered,
                    to,
                    optional,
                    forget,
                } => {
                    if optional && peek_choice.move_card == Some(false) {
                        continue;
                    }
                    let seat = pending.controller;
                    let player = self.player(seat);
                    let index = if from_remembered {
                        remembered
                            .as_ref()
                            .and_then(Visit::from_card)
                            .and_then(|visit| {
                                player
                                    .library
                                    .iter()
                                    .position(|card| visit.matches_card(card))
                            })
                    } else {
                        player.library.len().checked_sub(1)
                    };
                    if let Some(index) = index {
                        self.move_peeked_library_card(seat, index, to);
                        if forget {
                            remembered = None;
                        }
                    }
                }
                Effect::PlayLibraryCard {
                    remembered: from_remembered,
                    spells_only,
                    forget,
                } => {
                    let seat = pending.controller;
                    let card = if from_remembered {
                        remembered.as_ref()
                    } else {
                        self.player(seat).library.last()
                    };
                    let play = match selection {
                        ResolutionChoice::PhasePeek(_, play) => play,
                        _ => None,
                    };
                    if let Some(visit) = card.and_then(Visit::from_card)
                        && self.play_library_card(
                            seat,
                            super::commander::LibraryPlay { visit, look: 1 },
                            spells_only,
                            play,
                        )?
                        && forget
                    {
                        remembered = None;
                    }
                }
                Effect::DamageCreatures(amount) => {
                    let n = amount.count(self, pending.controller, pending.source);
                    self.damage_each_creature(n, pending.damage);
                }
                Effect::DiscardHand(to) => {
                    self.group_graveyard_moves(|game| {
                        for seat in pending.recipients(game, to) {
                            game.discard_hand(seat);
                        }
                    });
                }
                Effect::Discard(to, amount) => {
                    let amount =
                        usize::from(amount.count(self, pending.controller, pending.source));
                    self.group_graveyard_moves(|game| {
                        for seat in pending.recipients(game, to) {
                            let hand = &game.player(seat).hand;
                            let count = amount.min(hand.len());
                            if count == 0 {
                                continue;
                            }
                            let indices = match selection {
                                ResolutionChoice::PhaseDiscards(_, choose) => {
                                    choose(seat, hand, count)
                                }
                                _ => game.choose_discards(seat, count),
                            };
                            game.discard_cards(seat, count, &indices)?;
                        }
                        Ok::<_, &'static str>(())
                    })?;
                }
                Effect::CopyEnchanted(amount) => {
                    if let Some(template) = self
                        .enchanted_for_resolution(pending.source)
                        .map(super::InPlay::copiable_characteristics)
                    {
                        let count =
                            usize::from(amount.count(self, pending.controller, pending.source));
                        self.create_token_copies(
                            pending.controller,
                            template,
                            super::copy_tokens::CopyEffect::Plain,
                            count,
                        )?;
                    }
                }
                Effect::Permanent(subject, action) => {
                    let source;
                    let matching;
                    let affected = match subject {
                        PermanentSubject::Source => {
                            source = pending.source.find(self);
                            source.as_slice()
                        }
                        PermanentSubject::Choose(_) | PermanentSubject::Chosen => targets,
                        PermanentSubject::Matching(valid) => {
                            let game = &*self;
                            matching = game
                                .playing_seats()
                                .flat_map(|seat| {
                                    game.player(seat)
                                        .battlefield
                                        .iter()
                                        .filter(move |body| {
                                            validity::battlefield_matches_in_game(
                                                game,
                                                body,
                                                valid,
                                                seat,
                                                pending.controller,
                                                Some(pending.source),
                                            )
                                        })
                                        .map(move |body| PermanentRef {
                                            controller: seat,
                                            id: body.id,
                                        })
                                })
                                .collect::<Vec<_>>();
                            &matching
                        }
                    };
                    self.apply_phase_action(action, pending.controller, pending.source, affected)?;
                }
                Effect::Tokens {
                    mut effect,
                    amount,
                    each_opponent,
                    must_attack_this_combat,
                } => {
                    if let Some(amount) = amount {
                        effect.count = super::TokenCount::Fixed(amount.count(
                            self,
                            pending.controller,
                            pending.source,
                        ));
                    }
                    if each_opponent {
                        self.make_tokens_for_each_opponent(
                            pending.controller,
                            pending.edition,
                            effect,
                        )?;
                    } else {
                        let first_token = self.player(pending.controller).next_permanent;
                        self.make_tokens(pending.controller, pending.edition, effect, 0)?;
                        if must_attack_this_combat {
                            for body in &mut self.player_mut(pending.controller).battlefield {
                                if body.id >= first_token && body.card.is_token {
                                    body.must_attack_this_combat = true;
                                }
                            }
                        }
                    }
                }
                Effect::TicketOrToken {
                    tickets,
                    token,
                    first,
                } => {
                    let reward = match selection {
                        ResolutionChoice::PhaseStickerReward(reward, _) => reward,
                        _ => first,
                    };
                    match reward {
                        StickerReward::Ticket => self.gain_tickets(pending.controller, tickets),
                        StickerReward::Token => {
                            self.make_tokens(pending.controller, pending.edition, token, 0)?
                        }
                        StickerReward::Neither => {}
                    }
                }
                Effect::PlaceSticker(put) => {
                    let placement = match selection {
                        ResolutionChoice::PhaseStickerReward(_, sticker) => Some(sticker),
                        _ => None,
                    };
                    self.apply_sticker_placement(
                        pending.controller,
                        put,
                        pending.source.find(self),
                        placement,
                    )?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn resolve_coin_effect(
        &mut self,
        source: ActionContext<'a>,
        plan: &super::coin_flip::Plan<'a>,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let choice = match selection {
            ResolutionChoice::Coin(choice) => Some(choice),
            _ => None,
        };
        let (positive, negative) = self.flip_coins(source.controller, plan, choice);
        if positive {
            self.resolve_phase_actions(source, &plan.positive, selection, &[], false)?;
        }
        if negative {
            self.resolve_phase_actions(source, &plan.negative, selection, &[], false)?;
        }
        if positive || negative {
            self.queue_coin_triggers(source.controller, None);
        }
        Ok(())
    }

    fn apply_phase_action(
        &mut self,
        action: PermanentAction<'a>,
        controller: Seat,
        source: Visit,
        affected: &[PermanentRef],
    ) -> Result<(), &'static str> {
        let action = if let PermanentAction::ShareKeywords(valid, mask) = action {
            let mut pump = TargetPump::default();
            for seat in self.playing_seats() {
                for body in &self.player(seat).battlefield {
                    if validity::battlefield_matches_in_game(
                        self,
                        body,
                        valid,
                        seat,
                        controller,
                        Some(source),
                    ) {
                        pump.share_keywords(mask, body.keywords());
                    }
                }
            }
            PermanentAction::Pump(pump, [None; 2])
        } else {
            action
        };
        if let PermanentAction::Move(destination) = action {
            self.move_targeted_permanents(affected.iter().copied(), destination);
            return Ok(());
        }
        if let PermanentAction::CopyTokensUntilEndStep(amount) = action {
            let count = usize::from(amount.count(self, controller, source));
            if count == 0 {
                return Ok(());
            }
            let copies: Vec<_> = affected
                .iter()
                .filter_map(|&target| self.permanent_by_ref(target))
                .map(super::InPlay::copiable_characteristics)
                .collect();
            for card in copies {
                self.create_token_copies(
                    controller,
                    card,
                    super::copy_tokens::CopyEffect::GrantedHasteExile,
                    count,
                )?;
            }
            return Ok(());
        }
        if action == PermanentAction::Sacrifice {
            for target in affected
                .iter()
                .filter(|target| target.controller == controller)
            {
                self.sacrifice_permanent_id(controller, target.id);
            }
            return Ok(());
        }
        if let PermanentAction::Destroy { regenerate } = action {
            let destroyed = affected
                .iter()
                .copied()
                .filter(|target| {
                    self.players[target.controller as usize]
                        .battlefield
                        .iter_mut()
                        .find(|body| body.id == target.id)
                        .is_some_and(|body| body.would_be_destroyed(regenerate, &mut self.events))
                })
                .collect::<Vec<_>>();
            self.move_targeted_permanents(destroyed, Destination::Graveyard);
            return Ok(());
        }
        let (count, bonuses) = match action {
            PermanentAction::Counters(_, count) | PermanentAction::RuleCounters(_, count) => {
                (count.count(self, controller, source), [0, 0])
            }
            PermanentAction::Pump(_, amounts) => (
                0,
                amounts.map(|n| n.map_or(0, |n| n.signed(self, controller, source))),
            ),
            _ => (0, [0, 0]),
        };
        let stamp = if matches!(action, PermanentAction::Pump(..)) {
            self.next_effect_timestamp()
        } else {
            0
        };
        for &target in affected {
            let body = self.players[target.controller as usize]
                .battlefield
                .iter_mut()
                .find(|body| body.id == target.id);
            let Some(body) = body else { continue };
            match action {
                PermanentAction::Animate(rule) => self.resolve_animation(target, Arc::new(rule)),
                PermanentAction::Counters(kind, _) => {
                    self.place_stat_counters(controller, target.controller, target.id, kind, count);
                }
                PermanentAction::RemoveCounters(kind, count) => {
                    let counters = body.counter_mut(kind);
                    *counters = counters.saturating_sub(count);
                }
                PermanentAction::RuleCounters(kind, _) => {
                    self.put_rule_counters(target, kind, count)?;
                }
                PermanentAction::Pump(pump, _) => {
                    pump.apply_with_bonus(body, stamp, bonuses[0], bonuses[1])
                }
                PermanentAction::SetTapped(tapped) => {
                    body.set_tapped_by_effect(tapped, &mut self.events)
                }
                PermanentAction::Move(_)
                | PermanentAction::Destroy { .. }
                | PermanentAction::Sacrifice
                | PermanentAction::CopyTokensUntilEndStep(_)
                | PermanentAction::ShareKeywords(..) => {
                    unreachable!("zone change batch")
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{
        Card, Player,
        Seat::{Four, One, Three},
        card_identity::PlayerZone,
    };

    #[test]
    fn step_conditions_are_checked_again_when_the_trigger_resolves() {
        let mut game = Game::before_two_headed_giant(
            std::array::from_fn(|_| Player::default()),
            Three,
            [0, 0, 1, 1],
        )
        .unwrap();
        let mut cage = Card::plain("Hand-size trigger");
        cage.phase_triggers = [Rule {
            phase: Timing::Step(Phase::Upkeep),
            players: PlayerFilter::Opponent,
            condition: Condition::ActiveHand(CountCheck(Comparison::Ge, 1)),
            gate: Gate::Always,
            actions: [Action {
                effect: Effect::Damage(Recipient::Active, Amount::Fixed(2), false),
                condition: Condition::Always,
                gate: Gate::Always,
            }]
            .into(),
            optional: false,
            mana_cost: None,
            check_on_resolution: true,
            requires_descent: false,
        }]
        .into();
        game.add_card_to_zone(One, PlayerZone::Battlefield, cage);
        game.add_card_to_zone(Three, PlayerZone::Hand, Card::plain("A card"));
        game.queue_phase_triggers();
        game.stack_pending_triggers();
        assert_eq!(game.stack_size(), 1);
        game.player_mut(Three).hand.clear();
        game.resolve_stack().unwrap();
        assert_eq!(game.player(Three).life, 30);

        game.phase = Phase::Draw;
        let mut mine = Card::plain("Untapped-source trigger");
        mine.phase_triggers = [Rule {
            phase: Timing::Step(Phase::Draw),
            players: PlayerFilter::Any,
            condition: Condition::SourceUntapped,
            gate: Gate::Always,
            actions: [Action {
                effect: Effect::Draw(Recipient::Active, Amount::Fixed(1)),
                condition: Condition::Always,
                gate: Gate::Always,
            }]
            .into(),
            optional: false,
            mana_cost: None,
            check_on_resolution: true,
            requires_descent: false,
        }]
        .into();
        game.add_card_to_zone(One, PlayerZone::Battlefield, mine);
        game.add_card_to_zone(Three, PlayerZone::Library, Card::plain("Third draw"));
        game.add_card_to_zone(Four, PlayerZone::Library, Card::plain("Fourth draw"));
        game.queue_phase_triggers();
        game.stack_pending_triggers();
        assert_eq!(game.stack_size(), 2);
        game.player_mut(One).battlefield[1].tapped = true;
        game.resolve_stack().unwrap();
        assert!(game.player(Three).hand.is_empty());
        assert!(game.player(Four).hand.is_empty());
    }
}
