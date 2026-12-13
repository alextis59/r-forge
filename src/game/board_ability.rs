//! Battlefield activations with targeted or global effects. Each target is rechecked on resolution.
use super::{
    Card, Game, GroupDiscard, InPlay, LibrarySelection, ManaCost, Outcome, PaymentPlan,
    Restrictions, Seat, StackItem, StatCounter, Target, TokenEffect,
    batch_entry::TargetPump,
    damage::{DamageCounters, DamageSource},
    depths::PermanentRef,
    protection::Source as ProtectionSource,
};
use crate::game::ability_loss::TemporaryKeyword;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filter<'a> {
    pub self_only: bool,
    pub kind: &'a str,
    pub name: Option<&'a str>,
    pub subtype: Option<&'a str>,
    pub own: Option<bool>,
    pub other: bool,
    pub nonlegendary: bool,
    pub token: Option<bool>,
    pub entered: bool,
    pub color: Option<u8>,
    pub excluded_colors: u8,
    pub excluded_type: Option<&'a str>,
    pub tapped: Option<bool>,
    pub flying: Option<bool>,
    pub max_toughness: Option<u16>,
    pub max_mana_value: Option<u32>,
    pub min_power: Option<u16>,
    pub min_toughness: Option<u16>,
    pub has_plus_counter: bool,
    pub sticker_kind: Option<crate::sticker::Kind>,
    pub face_down: bool,
    pub attacking: bool,
    pub blocking: bool,
}

impl Filter<'_> {
    pub(super) fn matches(
        self,
        b: &InPlay,
        controller: Seat,
        activator: Seat,
        source: Option<PermanentRef>,
        turn: u32,
    ) -> bool {
        let same = source
            == Some(PermanentRef {
                controller,
                id: b.id,
            });
        if self.self_only {
            return same;
        }
        self.kind
            .split(',')
            .any(|kind| kind == "Permanent" || b.card.has_type(kind))
            && self.name.is_none_or(|name| b.card.name == name)
            && self.subtype.is_none_or(|t| b.card.has_type(t))
            && self.own.is_none_or(|own| own == (controller == activator))
            && (!self.other || !same)
            && b.card.colors & self.excluded_colors == 0
            && self.excluded_type.is_none_or(|t| !b.card.has_type(t))
            && (!self.nonlegendary || !b.card.legendary)
            && self.token.is_none_or(|token| b.card.is_token == token)
            && (!self.entered || b.entered_on_turn == turn)
            && (!self.face_down || b.card.face_down)
            && ((!self.attacking && !self.blocking)
                || (self.attacking && b.is_attacking())
                || (self.blocking && b.is_blocking()))
            && self.color.is_none_or(|mask| {
                if mask == 0 {
                    b.card.colors == 0
                } else {
                    b.card.colors & mask != 0
                }
            })
            && self.tapped.is_none_or(|t| b.tapped == t)
            && self
                .flying
                .is_none_or(|wanted| b.keywords().flying == wanted)
            && self
                .max_toughness
                .is_none_or(|max| b.power_toughness().is_some_and(|(_, t)| t <= max))
            && self
                .max_mana_value
                .is_none_or(|max| b.card.printed_mana_value() <= max)
            && self
                .min_power
                .is_none_or(|min| b.power_toughness().is_some_and(|(p, _)| p >= min))
            && self
                .min_toughness
                .is_none_or(|min| b.power_toughness().is_some_and(|(_, t)| t >= min))
            && (!self.has_plus_counter || b.plus_one_counters > 0)
            && self
                .sticker_kind
                .is_none_or(|kind| b.card.stickers().iter().any(|a| a.sticker.kind == kind))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Effect<'a> {
    CopyArtifactAbility,
    Explore(u16),
    MustBlock(Filter<'a>),
    MustBlockSource,
    CannotBlockSource,
    PumpAttackersForSourcePower,
    ExtraTurns(u16),
    RollDice(Arc<super::dice::Plan<'a>>),
    FlipCoin(Arc<super::coin_flip::Plan<'a>>),
    ChooseIgnoredDie,
    ControlNextTurn,
    ExilePlayerGraveyard(super::graveyard_exiler::PlayerGraveyardExile),
    ExileOpponentsGraveyards,
    Mill(u16),
    TutorThenGiveSource,
    Seek(super::seek::Rule<'a>),
    ManaBranch(Arc<ManaBranch<'a>>),
    GainLife(u16),
    GainLifeFromSacrifice {
        amount: SacrificeAmount,
        draw: u16,
    },
    LoseLifeFromSacrifice(SacrificeAmount),
    GainLifeAndEnergy {
        life: u16,
        energy: u16,
    },
    CreateTokens {
        tokens: TokenEffect<'a>,
        life: u16,
    },
    PlayTopFromExile(u16),
    PlayVoidExile(u16),
    CastFromLibraryWindow(u16),
    CastSideboardSpells(&'a str),
    ClassLevelUp(u8),
    ShuffleExileFree,
    CopyImprinted,
    Sticker(super::stickers::Put, u16),
    SelectLibrary {
        selection: LibrarySelection,
        damage_to_creatures: Option<u16>,
    },
    LookForCard(super::FilteredDig<'a>),
    LibraryTutor(super::LibraryTutor<'a>),
    Draw {
        count: u16,
        mode: DrawMode,
    },
    DrawForSacrificedPower {
        discard: u16,
        sacrificed: Option<super::control::Visit>,
    },
    ReturnDrawExile,
    IndestructibleThenTap,
    ChooseSource(super::source_choice::Rule<'a>),
    DrawForNotedTypes,
    Blink,
    CopyToken(super::copy_tokens::CopyEffect),
    CopySourceUntilEndStep,
    CopyUntilCleanup,
    Transform {
        sorcery: bool,
    },
    AnimateLandWithCounters {
        amount: u16,
        types: &'a str,
    },
    Counters(StatCounter, u16),
    DoubleCounters(StatCounter),
    Monstrosity(u16),
    UntapAndCounters(u16),
    Outlast,
    Damage(u16),
    DamageThenPumpSource {
        damage: u16,
        power: i32,
        toughness: i32,
    },
    DamageAny(u16),
    DamageFromSacrifice {
        amount: SacrificeAmount,
        any_target: bool,
    },
    DividePower,
    DamageSweep {
        amount: u16,
        creatures: bool,
        flying: Option<bool>,
        opponents_only: bool,
    },
    Destroy,
    Exile,
    ReturnToHand,
    RemoveFromCombat {
        untap: bool,
    },
    Fight,
    GrantLifelink,
    GrantHaste,
    GrantFlying,
    GrantAllCreatureTypes,
    SetColor(u8),
    Meld {
        sorcery: bool,
        pair: super::meld::Pair<'a>,
    },
    TurnFaceUp,
    TapEnchanted {
        tapped: bool,
    },
    Pump(i32, i32),
    PumpWithKeywords(TargetPump),
    SwitchPowerToughness,
    Tap,
    Untap,
    UntapAttackersExtraCombat,
    TapOrUntap,
    LoseFlying,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ManaBranch<'a> {
    pub(crate) condition: crate::mana::ManaSpentCondition,
    pub(crate) when_true: Effect<'a>,
    pub(crate) when_false: Effect<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DrawMode {
    Controller,
    Everyone,
    EveryoneDiscards(GroupDiscard),
    LoseLifeForHand,
    Discard(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SacrificeMeasure {
    Power,
    Toughness,
    ManaValue,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SacrificeAmount {
    pub(crate) measure: SacrificeMeasure,
    pub(crate) bonus: u16,
    pub(crate) paid: Option<super::control::Visit>,
}

impl SacrificeAmount {
    fn value(self, game: &Game) -> i32 {
        let value = self
            .paid
            .and_then(|visit| visit.last_known(game))
            .map_or(0, |body| match self.measure {
                SacrificeMeasure::Power => body
                    .power_toughness()
                    .map_or(0, |(power, _)| i32::from(power)),
                SacrificeMeasure::Toughness => {
                    body.power_toughness().map_or(0, |(_, t)| i32::from(t))
                }
                SacrificeMeasure::ManaValue => {
                    i32::try_from(body.card.printed_mana_value()).unwrap_or(i32::MAX)
                }
            });
        value.saturating_add(i32::from(self.bonus))
    }
}

impl Effect<'_> {
    fn any_damage_target(&self) -> bool {
        matches!(
            self,
            Self::DamageAny(_)
                | Self::DamageFromSacrifice {
                    any_target: true,
                    ..
                }
        )
    }

    fn targets_player(&self) -> bool {
        matches!(
            self,
            Self::ControlNextTurn
                | Self::ExilePlayerGraveyard(_)
                | Self::Mill(_)
                | Self::LoseLifeFromSacrifice(_)
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Requirement<'a> {
    #[default]
    None,
    CityBlessing,
    OwnTurn,
    OwnUpkeep,
    EndOfCombat,
    Threshold,
    HandSize(usize),
    Controls {
        filter: Filter<'a>,
        minimum: usize,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AbilityId<'a> {
    pub(crate) script: &'a str,
    pub(crate) index: usize,
    pub(super) grant: Option<super::cauldron::Definition>,
}

impl<'a> AbilityId<'a> {
    pub(crate) fn printed(script: &'a str, index: usize) -> Self {
        Self {
            script,
            index,
            grant: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ActivationKind {
    Ordinary,
    Boast,
    Exhaust,
    PowerUp,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ActivationLimit<'a> {
    pub(crate) ability: AbilityId<'a>,
    pub(crate) per_turn: Option<u32>,
    pub(crate) per_object: Option<u32>,
    pub(crate) kind: ActivationKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Uses<'a>(Option<Arc<Vec<ActivationUse<'a>>>>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct ActivationUse<'a> {
    ability: AbilityId<'a>,
    turn: u32,
    this_turn: u32,
    total: u32,
}

impl<'a> Uses<'a> {
    fn get(&self, ability: AbilityId) -> Option<&ActivationUse<'a>> {
        self.0
            .as_ref()?
            .iter()
            .find(|entry| entry.ability == ability)
    }

    pub(super) fn count(&self, ability: AbilityId) -> u32 {
        self.get(ability).map_or(0, |entry| entry.total)
    }

    fn record(&mut self, ability: AbilityId<'a>, turn: u32) {
        let entries = Arc::make_mut(self.0.get_or_insert_with(Default::default));
        if let Some(entry) = entries.iter_mut().find(|entry| entry.ability == ability) {
            entry.total += 1;
            entry.this_turn = if entry.turn == turn {
                entry.this_turn + 1
            } else {
                1
            };
            entry.turn = turn;
        } else {
            entries.push(ActivationUse {
                ability,
                turn,
                this_turn: 1,
                total: 1,
            });
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TapCost {
    #[default]
    None,
    Tap,
    Untap,
}

impl TapCost {
    fn can_pay(self, body: &InPlay) -> bool {
        match self {
            Self::None => true,
            Self::Tap => body.can_pay_tap_cost(),
            Self::Untap => body.tapped && body.can_use_tap_symbol(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DiscardCost {
    #[default]
    None,
    One,
    DifferentNames(usize),
}

impl DiscardCost {
    fn count(self) -> usize {
        match self {
            Self::None => 0,
            Self::One => 1,
            Self::DifferentNames(count) => count,
        }
    }

    fn allows_card(self, hand: &[super::Card], picked: &[usize], index: usize) -> bool {
        hand.get(index).is_some_and(|card| {
            self == Self::One
                || !card.face_down
                    && !card.display_name().is_empty()
                    && picked.iter().all(|&other| {
                        index != other
                            && !card.shares_name_with(&hand[other])
                            && !hand[other].shares_name_with(card)
                    })
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ability<'a> {
    pub(crate) target_count: usize,
    pub(crate) filter: Filter<'a>,
    pub(crate) effect: Effect<'a>,
    pub(crate) mana: ManaCost,
    pub(crate) life: u16,
    pub(crate) energy: u16,
    pub(crate) tap_cost: TapCost,
    pub(crate) tap_group: Option<(usize, Filter<'a>)>,
    pub(crate) sorcery: bool,
    pub(crate) opponent_end_step: bool,
    pub(crate) requirement: Requirement<'a>,
    pub(crate) activation_limit: Option<ActivationLimit<'a>>,
    pub(crate) waterbend: bool,
    pub(crate) sacrifice: bool,
    pub(crate) sacrifice_group: Option<(usize, Filter<'a>)>,
    pub(crate) discard: DiscardCost,
    pub(crate) remove_counters: Option<(StatCounter, u16)>,
    pub(crate) add_counters: Option<(StatCounter, u16)>,
    pub(crate) counter_transfer_margin: Option<i64>,
    pub(crate) curse: bool,
    pub(crate) description: &'a str,
}

impl<'a> Ability<'a> {
    pub(super) fn untaps_its_source(&self) -> bool {
        self.effect == Effect::Untap && self.filter.self_only
    }

    fn can_pay_counters(&self, host: &InPlay) -> bool {
        self.remove_counters
            .is_none_or(|(kind, count)| host.counter_count(kind) >= count)
    }

    fn power_up(&self) -> Option<AbilityId<'a>> {
        self.activation_limit
            .filter(|rule| rule.kind == ActivationKind::PowerUp)
            .map(|rule| rule.ability)
    }

    pub(super) fn counter_cost_to_untap(&self) -> Option<(StatCounter, u16)> {
        if self.effect == Effect::Untap
            && self.filter.self_only
            && self.mana == ManaCost::ZERO
            && self.life == 0
            && self.energy == 0
            && self.tap_cost == TapCost::None
            && self.tap_group.is_none()
            && !self.sacrifice
            && self.sacrifice_group.is_none()
            && self.discard == DiscardCost::None
            && self.remove_counters.is_none()
        {
            self.add_counters
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Targets {
    #[default]
    All,
    Player(Seat),
    Ability(u64),
    One(PermanentRef),
    Two(PermanentRef, PermanentRef),
}

impl Targets {
    pub(super) fn single(self) -> Option<Target> {
        match self {
            Self::Player(seat) => Some(Target::Player(seat)),
            Self::Ability(ability) => Some(Target::Ability(ability)),
            Self::One(permanent) => Some(permanent.target()),
            Self::All | Self::Two(..) => None,
        }
    }

    pub(super) fn iter(self) -> impl Iterator<Item = PermanentRef> {
        (match self {
            Self::All | Self::Player(_) | Self::Ability(_) => [None, None],
            Self::One(r) => [Some(r), None],
            Self::Two(r, s) => [Some(r), Some(s)],
        })
        .into_iter()
        .flatten()
    }

    pub(super) fn retarget(&mut self, from: PermanentRef, to: PermanentRef) {
        let update = |r: &mut PermanentRef| {
            if *r == from {
                *r = to;
            }
        };
        match self {
            Self::All | Self::Player(_) | Self::Ability(_) => (),
            Self::One(r) => update(r),
            Self::Two(r, s) => {
                update(r);
                update(s);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    pub source: PermanentRef,
    pub ability: usize,
    pub targets: Targets,
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    pub(super) source: PermanentRef,
    pub(super) damage: DamageSource,
    pub(super) targets: Targets,
    pub(super) activator: Seat,
    name: &'a str,
    edition: &'a str,
    filter: Filter<'a>,
    pub(super) effect: Effect<'a>,
}

impl<'a> Pending<'a> {
    pub(super) fn copies_imprinted(&self) -> bool {
        self.effect == Effect::CopyImprinted
    }

    pub(super) fn untaps(&self, source: PermanentRef) -> bool {
        self.effect == Effect::Untap && self.filter.self_only && self.source == source
    }

    pub(super) fn retarget_copy(
        &mut self,
        game: &Game<'a>,
        targets: Targets,
    ) -> Result<(), &'static str> {
        let protection = self.damage.at_resolution(game).protection_source;
        let source = self
            .damage
            .visit()
            .and_then(|visit| visit.find(game))
            .unwrap_or(self.source);
        let target_legal = |target, filter| {
            game.board_target_visit(self.activator, source, target, filter, protection)
                .is_some()
        };
        let legal = match (self.targets, targets, &self.effect) {
            (_, new, effect) if effect.any_damage_target() => new
                .single()
                .is_some_and(|target| game.board_damage_target_is_legal(self.damage, target)),
            (Targets::Ability(_), Targets::Ability(target), Effect::CopyArtifactAbility) => {
                game.artifact_ability(self.activator, target).is_some()
            }
            (Targets::Player(_), Targets::Player(target), effect) if effect.targets_player() => {
                game.player_result(target) == Some(super::PlayerResult::Playing)
                    && self
                        .damage
                        .legal_ability_target(game, Target::Player(target))
            }
            (Targets::One(_), Targets::One(target), _) => target_legal(target, self.filter),
            (Targets::Two(..), Targets::Two(a, b), Effect::MustBlock(filter)) => {
                a != b && target_legal(a, self.filter) && target_legal(b, *filter)
            }
            (Targets::Two(..), Targets::Two(a, b), _) => {
                a != b && target_legal(a, self.filter) && target_legal(b, self.filter)
            }
            _ => false,
        };
        if !legal {
            return Err("illegal targets for the copied ability");
        }
        self.targets = targets;
        Ok(())
    }

    pub(super) fn selects_library(&self) -> bool {
        matches!(
            self.effect,
            Effect::SelectLibrary { .. } | Effect::LookForCard(_)
        )
    }

    pub(super) fn draw_and_discard(&self, game: &Game) -> Option<(Seat, u16, u16)> {
        match self.effect {
            Effect::Draw {
                count,
                mode: DrawMode::Discard(discard),
            } => Some((self.activator, count, discard)),
            Effect::DrawForSacrificedPower {
                discard,
                sacrificed,
            } => {
                let count = sacrificed
                    .and_then(|visit| visit.last_known(game))
                    .map_or(0, draw_for_power);
                Some((self.activator, count, discard))
            }
            _ => None,
        }
    }

    pub(super) fn has_group_discard_choice(&self) -> bool {
        matches!(
            self.effect,
            Effect::Draw {
                mode: DrawMode::EveryoneDiscards(GroupDiscard::Chosen(_)),
                ..
            }
        )
    }
}

fn draw_for_power(body: &InPlay) -> u16 {
    body.signed_power_toughness()
        .map_or(0, |(power, _)| power.clamp(0, i64::from(u16::MAX)) as u16)
}

fn worthwhile_sacrifice_draw(player: &super::Player, body: &InPlay, discard: u16) -> bool {
    let draw = draw_for_power(body);
    draw > discard && usize::from(draw) <= player.library.len()
}

struct CostPayment {
    host: usize,
    mana: PaymentPlan,
    discards: Vec<usize>,
    sacrifices: Vec<u64>,
    taps: Vec<usize>,
}

#[derive(Default)]
struct CostChoices<'a> {
    discards: Option<&'a [usize]>,
    sacrifices: Option<&'a [u64]>,
    taps: Option<&'a [u64]>,
    power_up: super::power_up::Payment,
}

fn distinct_discard_payment(
    hand: &[super::Card],
    candidates: &[usize],
    cost: DiscardCost,
    selected: &mut Vec<usize>,
    pay: &mut impl FnMut(&[usize]) -> Option<PaymentPlan>,
) -> Option<PaymentPlan> {
    let remaining = cost.count() - selected.len();
    if remaining == 0 {
        return pay(selected);
    }
    let last = candidates.len().checked_sub(remaining)?;
    for (offset, &index) in candidates[..=last].iter().enumerate() {
        if cost.allows_card(hand, selected, index) {
            selected.push(index);
            if let Some(plan) =
                distinct_discard_payment(hand, &candidates[offset + 1..], cost, selected, pay)
            {
                return Some(plan);
            }
            selected.pop();
        }
    }
    None
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GrantedAbility<'a> {
    Mana(crate::mana::PermanentMana),
    Board(Arc<Ability<'a>>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ControlledGrant<'a> {
    pub(crate) filter: Filter<'a>,
    pub(crate) ability: Arc<Ability<'a>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct AbilityGrant<'a> {
    pub(super) target: super::control::Visit,
    pub(super) stamp: u64,
    pub(super) ability: GrantedAbility<'a>,
    pub(super) until_cleanup: bool,
}

impl<'a> Game<'a> {
    pub(super) fn grant_board_ability_until_cleanup(
        &mut self,
        target: PermanentRef,
        ability: Arc<Ability<'a>>,
    ) {
        self.grant_activated_ability(target, GrantedAbility::Board(ability), true);
    }

    pub(super) fn grant_activated_ability(
        &mut self,
        target: PermanentRef,
        ability: GrantedAbility<'a>,
        until_cleanup: bool,
    ) {
        if let Some(target) = self
            .permanent_by_ref(target)
            .and_then(super::control::Visit::of)
        {
            let stamp = self.next_effect_timestamp();
            self.activated_ability_grants.push(AbilityGrant {
                target,
                stamp,
                ability,
                until_cleanup,
            });
        }
    }
    pub(super) fn untap_enables_token_copy(&self, seat: Seat, body: &InPlay) -> bool {
        self.active == seat
            && self.phase == super::Phase::Main1
            && body.tapped
            && body.can_use_tap_symbol()
            && body
                .card
                .board_abilities
                .iter()
                .any(|a| a.tap_cost == TapCost::Tap && a.effect == Effect::CopySourceUntilEndStep)
            && self.nonmana_activation_allowed(&body.card)
    }

    fn within_board_activation_limit(
        &self,
        source: PermanentRef,
        host: &InPlay,
        ability: &Ability,
    ) -> bool {
        let Some(rule) = ability.activation_limit else {
            return true;
        };
        let use_count = host.board_activations.get(rule.ability);
        let this_turn = use_count
            .filter(|entry| entry.turn == self.turn)
            .map_or(0, |entry| entry.this_turn);
        let total = use_count.map_or(0, |entry| entry.total);
        if rule.per_turn.is_some_and(|limit| this_turn >= limit)
            || rule.per_object.is_some_and(|limit| total >= limit)
        {
            return false;
        }
        if rule.kind == ActivationKind::Boast {
            if !host.attacked_this_turn {
                return false;
            }
            let seat = source.controller;
            let extra = this_turn == 1
                && host.card.has_type("Creature")
                && self.is_player_turn(seat)
                && self
                    .player(seat)
                    .battlefield
                    .iter()
                    .any(|b| b.card.boasts_twice);
            return this_turn == 0 || extra;
        }
        if rule.kind != ActivationKind::Exhaust || total == 0 {
            return true;
        }
        let seat = source.controller;
        let player = self.player(seat);
        self.is_player_turn(seat)
            && player.last_exhaust_turn != Some(self.turn)
            && player
                .battlefield
                .iter()
                .any(|body| body.card.refuels_exhaust)
    }

    pub fn board_activation_problem(
        &self,
        ai: Seat,
        source: PermanentRef,
        ability: usize,
    ) -> Option<&'static str> {
        let host = self.permanent_by_ref(source)?;
        let rule = host.card.board_abilities.get(ability)?;
        if self.player(ai).energy < rule.energy {
            return Some("cost-unpayable");
        }
        if !self.within_board_activation_limit(source, host, rule) {
            return Some("activation limit reached");
        }
        if rule
            .add_counters
            .is_some_and(|(kind, _)| !self.can_place_counter_cost(ai, host, kind))
        {
            return Some("cost-unpayable");
        }
        if matches!(
            rule.effect,
            Effect::SelectLibrary { .. }
                | Effect::LookForCard(_)
                | Effect::LibraryTutor(_)
                | Effect::Explore(_)
                | Effect::Draw { .. }
                | Effect::DrawForSacrificedPower { .. }
                | Effect::Seek(_)
                | Effect::CastFromLibraryWindow(_)
        ) {
            return (!self.wants_board_library_ability(ai, rule, host))
                .then_some("wait-to-use-library-ability");
        }
        if rule.effect == Effect::CopyImprinted {
            return (!self.wants_imprinted_copy(ai, host)).then_some("wait-to-use-imprinted-copy");
        }
        if rule.effect == Effect::UntapAttackersExtraCombat && self.phase != super::Phase::CombatEnd
        {
            return Some("wait-for-end-of-combat");
        }
        if let Effect::Meld { pair, .. } = rule.effect {
            let eligible = host.card.owner.is_none_or(|s| s == ai)
                && super::meld::Trigger::on(ai, host, pair)
                    .is_some_and(|t| t.can_meld(&self.player(ai).battlefield));
            return (!eligible).then_some("missing-meld-partner");
        }
        if matches!(
            rule.effect,
            Effect::GainLife(_) | Effect::GainLifeFromSacrifice { draw: 0, .. }
        ) {
            if self.player(ai).cannot_gain_life || self.player(ai).life_total_frozen() {
                return Some("cannot-gain-life");
            }
            if !rule.can_pay_counters(host) {
                return Some("cost-unpayable");
            }
            return self
                .holds_gain_life_counter_cost(ai, host, rule)
                .then_some("save-creature-counters");
        }
        if matches!(rule.effect, Effect::GainLifeAndEnergy { .. }) {
            return None;
        }
        if matches!(rule.effect, Effect::DamageSweep { .. }) {
            return None;
        }
        if matches!(rule.effect, Effect::ExtraTurns(_)) {
            return (!rule.can_pay_counters(host) || !rule.tap_cost.can_pay(host))
                .then_some("cost-unpayable");
        }
        if rule.effect == Effect::ReturnDrawExile && !self.wants_linked_draw_exile(ai, host) {
            return Some("no-profitable-linked-exile-return");
        }
        if rule.effect == Effect::IndestructibleThenTap
            && !self.wants_self_indestructible(ai, source, host, rule.life)
        {
            return Some("wait-to-save-source");
        }
        if let Effect::TapEnchanted { tapped } = rule.effect {
            let useful = host.enchanted.is_some_and(|r| {
                r.controller == if tapped { ai.opponent() } else { ai }
                    && self.permanent_by_ref(r).is_some_and(|b| b.tapped != tapped)
            });
            return (!useful).then_some("nothing-to-affect");
        }
        if matches!(rule.effect, Effect::Transform { .. }) {
            if self.airbend_loop_live(source) {
                return Some("airbend-loop-transform");
            }
            return (!host.card.is_transforming_card()).then_some("nothing-to-affect");
        }
        if !rule.can_pay_counters(host)
            || !rule.tap_cost.can_pay(host)
            || rule.discard.count() > self.player(ai).hand.len()
            || (rule.sacrifice_group.is_some() || rule.tap_group.is_some())
                && self
                    .board_cost(source, ability, Default::default())
                    .is_none()
        {
            return Some("cost-unpayable");
        }
        if let Effect::PlayVoidExile(minimum) = rule.effect {
            return self
                .cards_with_void_counters(ai, minimum)
                .next()
                .is_none()
                .then_some("no exiled card with a void counter");
        }
        if matches!(
            rule.effect,
            Effect::CreateTokens { .. } | Effect::ShuffleExileFree
        ) {
            return (!self.wants_board_library_ability(ai, rule, host))
                .then_some("wait-to-use-ability");
        }
        if rule.effect == Effect::CopySourceUntilEndStep {
            return (self.phase != super::Phase::Main1 || !self.main_with_priority_for(ai))
                .then_some("wait-to-copy-before-combat");
        }
        if rule.target_count > 0 {
            if rule.effect == Effect::CopyArtifactAbility {
                return self
                    .artifact_ability_ids(ai)
                    .next()
                    .is_none()
                    .then_some("no-valid-targets");
            }
            if rule.effect.targets_player() {
                let damage = DamageSource::permanent(ai, host);
                return (!self
                    .playing_seats()
                    .any(|target| damage.legal_ability_target(self, Target::Player(target))))
                .then_some("no-valid-targets");
            }
            if rule.effect == Effect::ChooseIgnoredDie {
                return (!self
                    .playing_seats()
                    .any(|target| self.legal_die_replacement_target(target)))
                .then_some("no-valid-targets");
            }
            if rule.effect.any_damage_target() {
                let source = DamageSource::permanent(ai, host);
                return (!self
                    .damage_targets(ai, source.colors)
                    .any(|target| source.legal_ability_target(self, target)))
                .then_some("no-valid-targets");
            }
            let protection = ProtectionSource::permanent(&host.card);
            if let Effect::MustBlock(blocker) = rule.effect {
                let available = [rule.filter, blocker].into_iter().all(|filter| {
                    self.legal_board_targets(ai, source, filter, protection)
                        .next()
                        .is_some()
                });
                return (!available).then_some("no-valid-targets");
            }
            let count = self
                .legal_board_targets(ai, source, rule.filter, protection)
                .take(rule.target_count)
                .count();
            return (count < rule.target_count).then_some("no-valid-targets");
        }
        let side = match rule.effect {
            Effect::Damage(_)
            | Effect::DamageThenPumpSource { .. }
            | Effect::Tap
            | Effect::Destroy => ai.opponent(),
            Effect::Counters(..)
            | Effect::Pump(..)
            | Effect::PumpWithKeywords(_)
            | Effect::LoseFlying
                if rule.curse =>
            {
                ai.opponent()
            }
            _ => ai,
        };
        let useful = self.player(side).battlefield.iter().any(|b| {
            rule.filter.matches(b, side, ai, Some(source), self.turn)
                && match rule.effect {
                    Effect::Tap => !b.tapped,
                    Effect::Untap | Effect::UntapAttackersExtraCombat => b.tapped,
                    Effect::DoubleCounters(kind) => b.counter_count(kind) > 0,
                    _ => true,
                }
        });
        (!useful).then_some("nothing-to-affect")
    }

    fn legal_board_targets(
        &self,
        ai: Seat,
        source: PermanentRef,
        filter: Filter<'a>,
        protection: ProtectionSource,
    ) -> impl Iterator<Item = PermanentRef> + '_ {
        self.opponents(ai)
            .chain(std::iter::once(ai))
            .chain(
                self.seats()
                    .iter()
                    .copied()
                    .filter(move |&s| s != ai && self.allied(ai, s)),
            )
            .flat_map(move |controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter(move |b| {
                        filter.matches(b, controller, ai, Some(source), self.turn)
                            && b.permanent_targetable_by_source(ai, controller, protection)
                    })
                    .map(move |b| PermanentRef {
                        controller,
                        id: b.id,
                    })
            })
    }

    fn board_target_visit(
        &self,
        activator: Seat,
        source: PermanentRef,
        target: PermanentRef,
        filter: Filter<'a>,
        protection: ProtectionSource,
    ) -> Option<super::control::Visit> {
        let body = self.permanent_by_ref(target)?;
        (filter.matches(body, target.controller, activator, Some(source), self.turn)
            && body.permanent_targetable_by_source(activator, target.controller, protection))
        .then(|| super::control::Visit::of(body))
        .flatten()
    }

    fn board_damage_target_is_legal(&self, source: DamageSource, target: Target) -> bool {
        let controller = match target {
            Target::Player(seat)
            | Target::Creature {
                controller: seat, ..
            } => seat,
            _ => return false,
        };
        self.player_result(controller) == Some(super::PlayerResult::Playing)
            && source.legal_ability_target(self, target)
    }

    fn board_damage_score(
        &self,
        seat: Seat,
        source: DamageSource,
        target: Target,
        amount: u16,
    ) -> Option<i64> {
        let dealt = self.preview_damage_to(target, amount, source);
        if dealt == 0 {
            return None;
        }
        match target {
            Target::Player(opponent) if !self.allied(seat, opponent) => {
                let player = self.player(opponent);
                if player.life_total_frozen() {
                    return None;
                }
                let loss = self.life_loss_from_damage(opponent, dealt);
                if loss >= i64::from(player.life) && !self.loss_prevented(opponent) {
                    Some(1000)
                } else {
                    (loss > 0).then_some(loss)
                }
            }
            Target::Creature { controller, id } if !self.allied(seat, controller) => {
                let body = self.permanent_by_ref(PermanentRef { controller, id })?;
                if body.is_planeswalker() {
                    return Some(i64::from(dealt.min(u32::from(body.loyalty_counters))) * 5);
                }
                let (_, toughness) = body.power_toughness()?;
                let deathtouch = source
                    .battlefield_source(self)
                    .is_some_and(|(_, b)| b.has_deathtouch());
                (!body.has_indestructible()
                    && body.regeneration_shields() == 0
                    && (dealt + body.marked_damage() >= u32::from(toughness) || deathtouch))
                    .then(|| crate::state_evaluator::sacrifice_value(body))
            }
            _ => None,
        }
    }

    fn must_block_value(
        &self,
        seat: Seat,
        attacker: PermanentRef,
        blocker: PermanentRef,
    ) -> Option<i64> {
        self.forced_block_value(seat, attacker, blocker, false)
    }

    pub(super) fn provoke_value(
        &self,
        seat: Seat,
        attacker: PermanentRef,
        blocker: PermanentRef,
    ) -> Option<i64> {
        self.forced_block_value(seat, attacker, blocker, true)
    }

    fn forced_block_value(
        &self,
        seat: Seat,
        attacker: PermanentRef,
        blocker: PermanentRef,
        untap: bool,
    ) -> Option<i64> {
        if !self.is_player_turn(seat)
            || !matches!(self.phase, super::Phase::Main1 | super::Phase::Combat)
        {
            return None;
        }
        let a = self.permanent_by_ref(attacker)?;
        let b = self.permanent_by_ref(blocker)?;
        let can_block = if untap && b.tapped {
            !b.has_rule_counter_replacement(super::rule_counters::Replacement::Untap)
                && b.can_block_if_untapped(a, self.blocking_power_limit())
        } else {
            b.legal_blocker_for(a, self.blocking_power_limit())
        };
        if !(a.is_attacking() || self.phase == super::Phase::Main1 && a.can_declare_attack())
            || !can_block
            || a.keywords().landwalk & self.player(blocker.controller).landwalk_qualities() != 0
        {
            return None;
        }
        let already_required = super::control::Visit::of(a)
            .zip(super::control::Visit::of(b))
            .is_some_and(|(attacker, blocker)| {
                self.block_requirements
                    .iter()
                    .any(|rule| rule.attacker == attacker && rule.blocker == blocker)
            });
        let (power, toughness) = a.power_toughness()?;
        let (blocking_power, blocking_toughness) = b.power_toughness()?;
        let kill = u32::from(power) + b.marked_damage() >= u32::from(blocking_toughness)
            && !b.has_indestructible();
        let survives = a.has_indestructible()
            || u32::from(blocking_power) + a.marked_damage() < u32::from(toughness);
        (kill && survives && !already_required).then(|| crate::state_evaluator::sacrifice_value(b))
    }

    pub(super) fn board_payment(
        &self,
        source: PermanentRef,
        ability: usize,
    ) -> Option<(usize, PaymentPlan)> {
        self.board_cost(source, ability, Default::default())
            .map(|payment| (payment.host, payment.mana))
    }

    fn board_cost(
        &self,
        source: PermanentRef,
        ability: usize,
        choices: CostChoices<'_>,
    ) -> Option<CostPayment> {
        let CostChoices {
            discards,
            sacrifices: sacrifice_ids,
            taps,
            power_up,
        } = choices;
        let p = self.player(source.controller);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == source.id && self.nonmana_activation_allowed(&b.card))?;
        let host = &p.battlefield[i];
        let a = host.card.board_abilities.get(ability)?;
        if !p.can_pay_life(i32::from(a.life))
            || p.energy < a.energy
            || !self.within_board_activation_limit(source, host, a)
        {
            return None;
        }
        let discard_count = a.discard.count();
        if p.hand.len() < discard_count
            || discards.is_some_and(|indices| {
                indices.len() != discard_count
                    || indices
                        .iter()
                        .enumerate()
                        .any(|(i, &index)| !a.discard.allows_card(&p.hand, &indices[..i], index))
            })
        {
            return None;
        }
        if a.sorcery && !self.main_with_priority_for(source.controller) {
            return None;
        }
        if matches!(a.effect, Effect::ClassLevelUp(level) if level.checked_sub(1) != Some(host.class_level))
        {
            return None;
        }
        let meets_requirement = match a.requirement {
            Requirement::None => true,
            Requirement::OwnTurn => self.is_player_turn(source.controller),
            Requirement::OwnUpkeep => {
                self.phase == super::Phase::Upkeep && self.is_player_turn(source.controller)
            }
            Requirement::EndOfCombat => self.phase == super::Phase::CombatEnd,
            Requirement::Threshold => p.graveyard.len() >= 7,
            Requirement::CityBlessing => {
                p.has_effect(super::player_effect::PlayerEffect::CityBlessing)
            }
            Requirement::HandSize(size) => p.hand.len() == size,
            Requirement::Controls { filter, minimum } => {
                p.battlefield
                    .iter()
                    .filter(|b| {
                        filter.matches(
                            b,
                            source.controller,
                            source.controller,
                            Some(source),
                            self.turn,
                        )
                    })
                    .take(minimum)
                    .count()
                    == minimum
            }
        };
        if !meets_requirement {
            return None;
        }
        if a.effect == Effect::UntapAttackersExtraCombat
            && !matches!(self.phase, super::Phase::Combat | super::Phase::CombatEnd)
        {
            return None;
        }
        if matches!(
            a.effect,
            Effect::Transform { sorcery: true } | Effect::Meld { sorcery: true, .. }
        ) && (self.active != source.controller
            || !matches!(self.phase, super::Phase::Main1 | super::Phase::Main2)
            || !self.stack.is_empty())
        {
            return None;
        }
        if !a.can_pay_counters(host)
            || !a.tap_cost.can_pay(host)
            || a.sacrifice && !host.can_be_sacrificed()
            || a.add_counters.is_some_and(|(kind, _)| {
                !self.can_place_counter_cost(source.controller, host, kind)
            })
        {
            return None;
        }
        let mut sacrifices = Vec::new();
        if let Some((count, filter)) = a.sacrifice_group {
            let eligible = |b: &InPlay| {
                b.can_be_sacrificed()
                    && filter.matches(
                        b,
                        source.controller,
                        source.controller,
                        Some(source),
                        self.turn,
                    )
                    && (!a.sacrifice || b.id != source.id)
            };
            if let Some(ids) = sacrifice_ids {
                if ids.len() != count {
                    return None;
                }
                for id in ids {
                    let index = p
                        .battlefield
                        .iter()
                        .position(|b| b.id == *id && eligible(b))?;
                    if sacrifices.contains(&index) {
                        return None;
                    }
                    sacrifices.push(index);
                }
            } else {
                sacrifices.extend(
                    p.battlefield
                        .iter()
                        .enumerate()
                        .filter_map(|(index, b)| eligible(b).then_some(index)),
                );
                let preferred = crate::ability::svar(host.card.script, "AIPreference")
                    .and_then(|rule| rule.strip_prefix("SacCost$Permanent.named"));
                sacrifices.sort_by_cached_key(|&index| {
                    let body = &p.battlefield[index];
                    (
                        a.untaps_its_source() && body.id == source.id,
                        matches!(a.effect, Effect::DrawForSacrificedPower { discard, .. }
                            if !worthwhile_sacrifice_draw(p, body, discard)),
                        !preferred.is_some_and(|name| body.card.is_named(name)),
                        crate::state_evaluator::sacrifice_value(body),
                    )
                });
                sacrifices.truncate(count);
                if sacrifices.len() < count {
                    return None;
                }
            }
        } else if sacrifice_ids.is_some() {
            return None;
        }
        let mut mana = if let Some(key) = a.power_up() {
            self.power_up_cost(source, key, a.mana, power_up)?
        } else {
            a.mana
        };
        if a.activation_limit
            .is_some_and(|rule| rule.kind == ActivationKind::Boast)
        {
            let reducers = p
                .battlefield
                .iter()
                .filter(|b| b.card.discount_boast_per_dragon)
                .count();
            if reducers > 0 {
                let dragons = p
                    .battlefield
                    .iter()
                    .filter(|b| b.card.has_type("Dragon"))
                    .count();
                mana.subtract_generic_shards(
                    dragons
                        .saturating_mul(reducers)
                        .try_into()
                        .unwrap_or(u32::MAX),
                );
            }
        }
        if a.waterbend {
            let sources = p.payment_sources(true, true).collect::<Vec<_>>();
            let payment = p.plan_sources(
                mana,
                0,
                0,
                false,
                &sources,
                Restrictions {
                    creature_activation: host.power_toughness().is_some(),
                    battlefield_ability: Some(i),
                    ..Default::default()
                },
            )?;
            return Some(CostPayment {
                host: i,
                mana: payment,
                discards: Vec::new(),
                sacrifices: Vec::new(),
                taps: Vec::new(),
            });
        }
        let sacrifice_ids: Vec<_> = sacrifices
            .iter()
            .map(|&index| p.battlefield[index].id)
            .collect();
        let changes_tapped_state = a.tap_cost != TapCost::None;
        let host_reserved = changes_tapped_state || a.sacrifice || a.remove_counters.is_some();
        let mut pay = |helpers: &[usize]| {
            let mut reserved_taps = helpers.to_vec();
            if changes_tapped_state {
                reserved_taps.push(i);
            }
            let mut reserved_sacrifices = sacrifices.clone();
            reserved_sacrifices.extend_from_slice(helpers);
            if host_reserved && !reserved_sacrifices.contains(&i) {
                reserved_sacrifices.push(i);
            }
            let mana_plan = |indices: &[usize]| {
                p.pay_source_ability(
                    source.id,
                    mana,
                    0,
                    Restrictions {
                        protected_discards: indices,
                        no_tap: &reserved_taps,
                        no_sacrifice: &reserved_sacrifices,
                        reserved_life: i32::from(a.life),
                        reserved_counters: a.remove_counters.map(|(kind, count)| (i, kind, count)),
                        ..Default::default()
                    },
                )
            };
            if let Some(indices) = discards {
                return Some((mana_plan(indices)?, indices.to_vec()));
            }
            Some(match a.discard {
                DiscardCost::None => (mana_plan(&[])?, Vec::new()),
                DiscardCost::One => {
                    let preferred = self.choose_discards(source.controller, 1)[0];
                    let (plan, index) = std::iter::once(preferred)
                        .chain((0..p.hand.len()).filter(|&index| index != preferred))
                        .find_map(|index| mana_plan(&[index]).map(|plan| (plan, index)))?;
                    (plan, vec![index])
                }
                DiscardCost::DifferentNames(count) => {
                    let mut candidates = self.choose_discards(source.controller, count);
                    let preferred = candidates.len();
                    for index in (0..p.hand.len()).rev() {
                        if !candidates[..preferred].contains(&index) {
                            candidates.push(index);
                        }
                    }
                    let mut unrestricted = Some(mana_plan(&[])?);
                    let mut pay = |indices: &[usize]| {
                        if unrestricted.as_ref().is_some_and(|plan| {
                            plan.hand_exiles
                                .iter()
                                .all(|index| !indices.contains(index))
                        }) {
                            unrestricted.take()
                        } else {
                            mana_plan(indices)
                        }
                    };
                    let mut selected = Vec::with_capacity(count);
                    let plan = distinct_discard_payment(
                        &p.hand,
                        &candidates,
                        a.discard,
                        &mut selected,
                        &mut pay,
                    )?;
                    (plan, selected)
                }
            })
        };
        let mut helpers = Vec::new();
        let (mana, discards) = if let Some((count, filter)) = a.tap_group {
            let eligible = |b: &InPlay| {
                !b.tapped
                    && (!changes_tapped_state || b.id != source.id)
                    && filter.matches(
                        b,
                        source.controller,
                        source.controller,
                        Some(source),
                        self.turn,
                    )
            };
            if let Some(ids) = taps {
                if ids.len() != count {
                    return None;
                }
                for id in ids {
                    let index = p
                        .battlefield
                        .iter()
                        .position(|b| b.id == *id && eligible(b))?;
                    if helpers.contains(&index) {
                        return None;
                    }
                    helpers.push(index);
                }
                pay(&helpers)?
            } else {
                let mut candidates: Vec<_> = p
                    .battlefield
                    .iter()
                    .enumerate()
                    .filter_map(|(index, b)| eligible(b).then_some(index))
                    .collect();
                candidates.sort_by_cached_key(|&index| {
                    let body = &p.battlefield[index];
                    (
                        !body.summoning_sick,
                        crate::state_evaluator::sacrifice_value(body),
                    )
                });
                super::payment::choose_cost_objects(&candidates, count, &mut helpers, &mut pay)?
            }
        } else {
            if taps.is_some() {
                return None;
            }
            pay(&[])?
        };
        Some(CostPayment {
            host: i,
            mana,
            discards,
            sacrifices: sacrifice_ids,
            taps: helpers,
        })
    }

    pub fn activate_board_ability(&mut self, play: Play) -> Result<(), &'static str> {
        self.activate_board_ability_with_cost(play, Default::default(), None)
    }

    pub fn void_exile_choices(&self) -> impl Iterator<Item = (super::ExiledCard, &Card<'a>)> {
        let pending = self.stack.last().and_then(|item| match item {
            StackItem::BoardAbility(pending) => match pending.effect {
                Effect::PlayVoidExile(minimum) => Some((pending.activator, minimum)),
                _ => None,
            },
            _ => None,
        });
        pending
            .into_iter()
            .flat_map(|(caster, minimum)| self.cards_with_void_counters(caster, minimum))
    }

    pub fn resolve_void_exile_choice(
        &mut self,
        chosen: super::ExiledCard,
    ) -> Result<(), &'static str> {
        if !self.void_exile_choices().any(|(visit, _)| visit == chosen) {
            return Err("choose an opponent's exiled card with enough void counters");
        }
        self.resolve_top_choices(super::ResolutionChoice::ExiledCard(chosen), None)
    }

    /// Activate a power-based divided damage ability with the announced shares.
    pub fn activate_board_ability_dividing_damage(
        &mut self,
        source: PermanentRef,
        ability: usize,
        shares: &[(Target, u16)],
    ) -> Result<(), &'static str> {
        self.activate_board_ability_with_cost(
            Play {
                source,
                ability,
                targets: Targets::All,
            },
            Default::default(),
            Some(shares),
        )
    }

    /// Activate using the specified controlled permanents as a group sacrifice cost.
    pub fn activate_board_ability_sacrificing(
        &mut self,
        play: Play,
        sacrifices: &[u64],
    ) -> Result<(), &'static str> {
        self.activate_board_ability_with_cost(
            play,
            CostChoices {
                sacrifices: Some(sacrifices),
                ..Default::default()
            },
            None,
        )
    }

    /// Activate using the specified untapped permanents for the group tap cost.
    pub fn activate_board_ability_tapping(
        &mut self,
        play: Play,
        taps: &[u64],
    ) -> Result<(), &'static str> {
        self.activate_board_ability_with_cost(
            play,
            CostChoices {
                taps: Some(taps),
                ..Default::default()
            },
            None,
        )
    }

    /// Select the normal power-up cost or a free alternative offered by a permanent.
    pub fn activate_power_up(
        &mut self,
        play: Play,
        payment: super::power_up::Payment,
    ) -> Result<(), &'static str> {
        if self
            .permanent_by_ref(play.source)
            .and_then(|host| host.card.board_abilities.get(play.ability))
            .is_none_or(|a| a.power_up().is_none())
        {
            return Err("expected a power-up ability");
        }
        self.activate_board_ability_with_cost(
            play,
            CostChoices {
                power_up: payment,
                ..Default::default()
            },
            None,
        )
    }

    /// Pay the discard cost with the specified card in the pre-activation hand.
    pub fn activate_board_ability_discarding(
        &mut self,
        play: Play,
        index: usize,
    ) -> Result<(), &'static str> {
        self.activate_board_ability_discarding_cards(play, &[index])
    }

    /// Activate using the specified indices in the pre-activation hand.
    pub fn activate_board_ability_discarding_cards(
        &mut self,
        play: Play,
        indices: &[usize],
    ) -> Result<(), &'static str> {
        self.activate_board_ability_with_cost(
            play,
            CostChoices {
                discards: Some(indices),
                ..Default::default()
            },
            None,
        )
    }

    fn activate_board_ability_with_cost(
        &mut self,
        play: Play,
        choices: CostChoices<'_>,
        shares: Option<&[(Target, u16)]>,
    ) -> Result<(), &'static str> {
        let Play {
            source,
            ability,
            targets,
        } = play;
        if self.outcome != Outcome::InProgress {
            return Err("game has ended");
        }
        let CostPayment {
            host: i,
            mana: payment,
            mut discards,
            mut sacrifices,
            taps,
        } = self
            .board_cost(source, ability, choices)
            .ok_or("cannot pay the activation cost")?;
        let seat = source.controller;
        let host = &self.player(seat).battlefield[i];
        let mut rule = host.card.board_abilities[ability].clone();
        if let Effect::ManaBranch(branch) = &rule.effect {
            let selected = if branch.condition.matches(payment.spent_mana) {
                &branch.when_true
            } else {
                &branch.when_false
            };
            rule.effect = selected.clone();
        }
        if let Effect::DrawForSacrificedPower { sacrificed, .. }
        | Effect::GainLifeFromSacrifice {
            amount: SacrificeAmount {
                paid: sacrificed, ..
            },
            ..
        }
        | Effect::LoseLifeFromSacrifice(SacrificeAmount {
            paid: sacrificed, ..
        })
        | Effect::DamageFromSacrifice {
            amount: SacrificeAmount {
                paid: sacrificed, ..
            },
            ..
        } = &mut rule.effect
        {
            let paid = if rule.sacrifice {
                Some(host)
            } else {
                sacrifices.first().and_then(|id| {
                    self.player(seat)
                        .battlefield
                        .iter()
                        .find(|body| body.id == *id)
                })
            };
            *sacrificed = paid.and_then(super::control::Visit::of);
        }
        let divided = if rule.effect == Effect::DividePower {
            let total = host.power_toughness().map_or(0, |(power, _)| power);
            let selected = match (shares, targets) {
                (Some(shares), Targets::All) => shares.to_vec(),
                (None, Targets::All) => Vec::new(),
                (None, Targets::One(target)) if total > 0 => vec![(target.target(), total)],
                _ => return Err("expected a damage division among creatures"),
            };
            let damage = DamageSource::permanent(seat, host);
            if !selected.is_empty()
                && (!selected.iter().all(|&(target, _)| {
                    matches!(target, Target::Creature { controller, id } if self.board_damage_target_is_legal(damage, target)
                        && self.permanent_by_ref(PermanentRef { controller, id }).is_some_and(|body| body.power_toughness().is_some()))
                }) || !self.damage_shares_legal(seat, damage.colors, total, &selected))
            {
                return Err("invalid creature damage division");
            }
            Some(selected)
        } else if shares.is_some() {
            return Err("ability does not divide damage");
        } else {
            None
        };
        let protection = ProtectionSource::permanent(&host.card);
        let valid = if divided.is_some() {
            true
        } else if rule.effect == Effect::CopyArtifactAbility {
            matches!(targets, Targets::Ability(id) if self.artifact_ability(seat, id).is_some())
        } else if rule.effect == Effect::ChooseIgnoredDie {
            matches!(targets, Targets::Player(target) if self.legal_die_replacement_target(target))
        } else if let Effect::ExilePlayerGraveyard(exile) = rule.effect {
            matches!(targets, Targets::Player(target) if exile.legal(self, seat, target))
        } else if rule.effect.targets_player() {
            let damage = DamageSource::permanent(seat, host);
            matches!(targets, Targets::Player(target) if self.player_result(target) == Some(super::PlayerResult::Playing)
                && damage.legal_ability_target(self, Target::Player(target)))
        } else if rule.effect.any_damage_target() {
            let damage = DamageSource::permanent(seat, host);
            targets
                .single()
                .is_some_and(|target| self.board_damage_target_is_legal(damage, target))
        } else if let Effect::MustBlock(filter) = rule.effect {
            matches!(targets, Targets::Two(attacker, blocker) if attacker != blocker
                && self.board_target_visit(seat, source, attacker, rule.filter, protection).is_some()
                && self.board_target_visit(seat, source, blocker, filter, protection).is_some())
        } else {
            !matches!(targets, Targets::Player(_) | Targets::Ability(_))
                && targets.iter().count() == rule.target_count
                && !matches!(targets,Targets::Two(a,b) if a==b)
                && targets.iter().all(|r| {
                    self.legal_board_targets(seat, source, rule.filter, protection)
                        .any(|s| s == r)
                })
        };
        if !valid {
            return Err("illegal board ability targets");
        }
        let attached = if matches!(rule.effect, Effect::TapEnchanted { .. }) {
            host.enchanted
                .and_then(|r| Some((r, super::control::Visit::of(self.permanent_by_ref(r)?)?)))
        } else {
            None
        };
        if let Some(limit) = rule.activation_limit {
            let turn = self.turn;
            let p = self.player_mut(seat);
            match limit.kind {
                ActivationKind::Ordinary | ActivationKind::Boast => {}
                ActivationKind::Exhaust => p.last_exhaust_turn = Some(turn),
                ActivationKind::PowerUp => p.last_power_up_turn = Some(turn),
            }
            p.battlefield[i]
                .board_activations
                .record(limit.ability, turn);
        }
        let host = &mut self.players[seat as usize].battlefield[i];
        let outlast = (rule.effect == Effect::Outlast)
            .then_some((host.card.edition, host.card.outlast_token));
        match rule.tap_cost {
            TapCost::None => {}
            TapCost::Tap => host.set_tapped(true, &mut self.events),
            TapCost::Untap => host.untap(&mut self.events),
        }
        if let Some((kind, count)) = rule.remove_counters {
            *host.counter_mut(kind) -= count;
        }
        let item = if let Effect::RollDice(plan) = rule.effect {
            StackItem::RollDice {
                controller: seat,
                source: super::control::Visit::of(host),
                edition: host.card.edition,
                plan,
                treasure_mana: payment.spent_mana.treasure_count(),
            }
        } else if rule.effect == Effect::ChooseIgnoredDie {
            let Targets::Player(roller) = targets else {
                unreachable!("validated roller")
            };
            StackItem::ChooseIgnoredDie {
                chooser: seat,
                roller,
            }
        } else if let Effect::ChooseSource(rule) = rule.effect {
            StackItem::ChooseSource(
                super::source_choice::Pending::on(seat, host, rule).expect("battlefield card ID"),
            )
        } else if let Effect::Meld { pair, .. } = rule.effect {
            StackItem::Meld(
                super::meld::Trigger::on(seat, host, pair).expect("battlefield card ID"),
            )
        } else if let Effect::GainLife(n) = rule.effect {
            StackItem::ChangeLife(seat, i32::from(n))
        } else if let Effect::DamageAny(n) = rule.effect {
            StackItem::Damage(
                targets.single().expect("validated damage target"),
                n,
                DamageSource::permanent(seat, host),
            )
        } else if let Some(shares) = divided {
            StackItem::DividedCreatureDamage(DamageSource::permanent(seat, host), shares)
        } else if let Effect::CreateTokens { tokens, life: 0 } = rule.effect {
            StackItem::Tokens(seat, host.card.edition, tokens, 0)
        } else if let Effect::Sticker(put, tickets) = rule.effect {
            StackItem::TicketSticker(
                seat,
                super::control::Visit::of(host).expect("battlefield card ID"),
                super::stickers::Entry {
                    tickets,
                    put,
                    max_tickets_from_x: false,
                    follow_up: super::stickers::FollowUp::None,
                    optional_trigger: false,
                },
            )
        } else if rule.effect == Effect::ReturnDrawExile {
            StackItem::ReturnDrawExile(
                seat,
                super::control::Visit::of(host).expect("battlefield card ID"),
            )
        } else if rule.effect == Effect::Outlast {
            StackItem::PutPlusCounters(seat, source.id, 1)
        } else if let Effect::Monstrosity(count) = rule.effect {
            StackItem::Monstrosity(seat, source.id, count)
        } else if let Effect::TapEnchanted { tapped } = rule.effect {
            StackItem::TapEnchanted {
                aura: super::control::Visit::of(host).expect("battlefield card ID"),
                attached,
                tapped,
            }
        } else if matches!(rule.effect, Effect::Transform { .. }) {
            StackItem::Transform(
                super::control::Visit::of(host).expect("battlefield card ID"),
                host.transforms,
                None,
            )
        } else {
            StackItem::BoardAbility(Pending {
                activator: seat,
                source,
                name: host.card.name,
                edition: host.card.edition,
                targets,
                damage: DamageSource::permanent(seat, host),
                filter: rule.filter,
                effect: rule.effect,
            })
        };
        self.stack.activate_with_origin(
            seat,
            item,
            Some(super::stack::AbilityOrigin::permanent(host)),
        );
        for index in taps {
            self.players[seat as usize].battlefield[index].set_tapped(true, &mut self.events);
        }
        self.player_mut(seat).energy -= rule.energy;
        for index in &mut discards {
            *index -= payment.exiles_before(*index);
        }
        self.spend_mana_sources(seat, payment);
        if let Some((kind, count)) = rule.add_counters {
            self.place_counter_cost(seat, source.id, kind, count);
        }
        if rule.life > 0 {
            self.change_life(seat, -i32::from(rule.life));
        }
        self.discard_cards(seat, discards.len(), &discards)?;
        if rule.sacrifice && rule.sacrifice_group.is_none() {
            self.sacrifice_permanent_id(seat, source.id);
        } else if rule.sacrifice {
            sacrifices.push(source.id);
        }
        if !sacrifices.is_empty() {
            let moved: Vec<_> = self
                .player_mut(seat)
                .battlefield
                .extract_if(.., |b| sacrifices.contains(&b.id))
                .map(|b| (seat, b))
                .collect();
            self.leave_together(moved, super::Destination::Graveyard);
        }
        if let Some((edition, token)) = outlast {
            self.trigger_outlast_token(seat, edition, token);
        }
        if rule.remove_counters.is_some() || rule.add_counters.is_some() {
            self.check_losses();
        } else {
            self.stack_pending_triggers();
        }
        Ok(())
    }

    pub(crate) fn activate_board_ability_for_ai(&mut self, play: Play) -> Result<(), &'static str> {
        let host = self
            .permanent_by_ref(play.source)
            .ok_or("missing ability source")?;
        let ability = host
            .card
            .board_abilities
            .get(play.ability)
            .ok_or("missing board ability")?;
        let activation = super::runaway::Activation {
            card: host.card.name,
            description: ability.description,
        };
        let actor = play.source.controller;
        if self.prevent_runaway_activation(actor, activation) {
            return Err("AI activation limit reached");
        }
        let discard = if ability.discard == DiscardCost::One {
            Some(
                self.board_discard_for_ai(actor)
                    .ok_or("AI declines the discard cost")?,
            )
        } else {
            None
        };
        self.activate_board_ability_with_cost(
            play,
            CostChoices {
                discards: discard.as_ref().map(std::slice::from_ref),
                ..Default::default()
            },
            None,
        )?;
        self.note_ai_activation(actor, activation);
        Ok(())
    }

    pub(crate) fn board_plays(&self, seat: Seat) -> Vec<Play> {
        self.board_plays_matching(seat, |_| true)
    }

    pub(super) fn board_plays_matching(
        &self,
        seat: Seat,
        include: impl Fn(&Ability) -> bool,
    ) -> Vec<Play> {
        let mut plays = Vec::new();
        if !self.player(seat).seen_board_abilities {
            return plays;
        }
        for host in &self.player(seat).battlefield {
            let Some(card) = host.card.game_id else {
                continue;
            };
            let source = PermanentRef {
                controller: seat,
                id: host.id,
            };
            for (ability, rule) in host.card.board_abilities.iter().enumerate() {
                if !include(rule) || !self.wants_board_library_ability(seat, rule, host) {
                    continue;
                }
                if let Effect::PlayVoidExile(minimum) = rule.effect
                    && self
                        .cards_with_void_counters(seat, minimum)
                        .next()
                        .is_none()
                {
                    continue;
                }
                if matches!(rule.effect, Effect::GainLife(_))
                    && rule.remove_counters.is_some()
                    && (self.player(seat).cannot_gain_life
                        || self.player(seat).life_total_frozen()
                        || self.holds_gain_life_counter_cost(seat, host, rule))
                {
                    continue;
                }
                if matches!(rule.effect, Effect::Monstrosity(_)) && host.monstrous
                    || rule.effect == Effect::Outlast && self.phase != super::Phase::Main2
                {
                    continue;
                }
                if let Effect::ChooseSource(rule) = rule.effect
                    && super::source_choice::Pending::on(seat, host, rule)
                        .is_none_or(|pending| !self.wants_source_shield(seat, pending))
                {
                    continue;
                }
                let discard = if rule.discard == DiscardCost::One {
                    let Some(i) = self.board_discard_for_ai(seat) else {
                        continue;
                    };
                    Some(i)
                } else {
                    None
                };
                let reference = super::activation_guard::Reference {
                    card,
                    kind: super::activation_guard::Kind::Board(ability),
                };
                if self.prevent_runaway_activation(
                    seat,
                    super::runaway::Activation {
                        card: host.card.name,
                        description: rule.description,
                    },
                ) || self.combo_activation_problem(seat, reference).is_some()
                    || !self
                        .board_cost(
                            source,
                            ability,
                            CostChoices {
                                discards: discard.as_ref().map(std::slice::from_ref),
                                ..Default::default()
                            },
                        )
                        .is_some_and(|payment| {
                            self.approves_ability_payment(seat, &host.card, &payment.mana)
                        })
                {
                    continue;
                }
                let mut add = |targets| {
                    plays.push(Play {
                        source,
                        ability,
                        targets,
                    })
                };
                if rule.effect == Effect::CopyArtifactAbility {
                    for target in self.artifact_ability_ids(seat) {
                        add(Targets::Ability(target));
                    }
                    continue;
                }
                if rule.effect.targets_player() {
                    let damage = DamageSource::permanent(seat, host);
                    for target in self.playing_seats().filter(|&target| match rule.effect {
                        Effect::ExilePlayerGraveyard(exile) => exile.legal(self, seat, target),
                        _ => damage.legal_ability_target(self, Target::Player(target)),
                    }) {
                        add(Targets::Player(target));
                    }
                    continue;
                }
                if rule.effect == Effect::ChooseIgnoredDie {
                    for target in self
                        .playing_seats()
                        .filter(|&t| self.legal_die_replacement_target(t))
                    {
                        add(Targets::Player(target));
                    }
                    continue;
                }
                if rule.effect.any_damage_target() {
                    let damage = DamageSource::permanent(seat, host);
                    for target in self
                        .damage_targets(seat, damage.colors)
                        .filter(|&t| damage.legal_ability_target(self, t))
                    {
                        match target {
                            Target::Player(player) => add(Targets::Player(player)),
                            Target::Creature { controller, id } => {
                                add(Targets::One(PermanentRef { controller, id }))
                            }
                            _ => unreachable!("damage target enumeration"),
                        }
                    }
                    continue;
                }
                if rule.target_count == 0 {
                    add(Targets::All);
                    continue;
                }
                let protection = ProtectionSource::permanent(&host.card);
                let legal: Vec<_> = self
                    .legal_board_targets(seat, source, rule.filter, protection)
                    .collect();
                if let Some(margin) = rule.counter_transfer_margin {
                    if let Some(target) = self.choose_counter_transfer(source, &legal, margin) {
                        add(Targets::One(target));
                    }
                    continue;
                }
                if let Effect::MustBlock(filter) = rule.effect {
                    for blocker in self.legal_board_targets(seat, source, filter, protection) {
                        for &attacker in &legal {
                            add(Targets::Two(attacker, blocker));
                        }
                    }
                    continue;
                }
                if rule.effect == Effect::TapOrUntap {
                    if let Some(target) = self.preferred_tap_or_untap_target(source, &legal) {
                        add(Targets::One(target));
                    }
                    continue;
                }
                for (i, &r) in legal.iter().enumerate() {
                    if rule.target_count == 1 {
                        add(Targets::One(r));
                    } else {
                        for &s in &legal[i + 1..] {
                            add(Targets::Two(r, s));
                        }
                    }
                }
            }
        }
        plays
    }

    fn wants_board_library_ability(&self, seat: Seat, rule: &Ability, host: &InPlay<'a>) -> bool {
        let p = self.player(seat);
        match rule.effect {
            Effect::Explore(_) => {
                self.main_with_priority_for(seat) && self.phase == super::Phase::Main1
            }
            Effect::CopyImprinted => self.wants_imprinted_copy(seat, host),
            Effect::CastSideboardSpells(valid) => {
                self.sideboard_spells(seat, valid).any(|(grant, card)| {
                    self.permits_spell(seat, card, super::CastFrom::EffectSideboard(grant))
                })
            }
            Effect::Untap if rule.opponent_end_step => {
                host.tapped && self.end_step_before_untap(seat)
            }
            Effect::Untap
                if rule.untaps_its_source() && rule.requirement == Requirement::OwnUpkeep =>
            {
                let source = PermanentRef {
                    controller: seat,
                    id: host.id,
                };
                host.tapped
                    && rule.sacrifice_group.is_none_or(|(count, filter)| {
                        p.battlefield
                            .iter()
                            .filter(|b| {
                                b.id != host.id
                                    && filter.matches(b, seat, seat, Some(source), self.turn)
                            })
                            .take(count)
                            .count()
                            == count
                    })
            }
            Effect::SelectLibrary { .. } | Effect::LookForCard(_) => {
                if p.library.is_empty()
                    && !matches!(
                        rule.effect,
                        Effect::SelectLibrary {
                            damage_to_creatures: Some(_),
                            ..
                        }
                    )
                {
                    return false;
                }
                if rule.sorcery {
                    return self.main_with_priority_for(seat) && self.phase == super::Phase::Main1;
                }
                if rule.tap_cost != TapCost::None
                    && (rule.mana.remaining() != 0 || host.power_toughness().is_some())
                {
                    return self.end_step_before_untap(seat);
                }
                !self.is_player_turn(seat) || self.phase == super::Phase::Upkeep
            }
            Effect::LibraryTutor(tutor) => {
                self.end_step_before_untap(seat) && p.library.iter().any(|card| tutor.allows(card))
            }
            Effect::Draw { count, mode } => {
                if rule.sacrifice
                    && host.card.is_land()
                    && (!self.end_step_before_untap(seat)
                        || p.battlefield
                            .iter()
                            .filter(|b| b.card.is_land())
                            .take(5)
                            .count()
                            < 5)
                {
                    return false;
                }
                if matches!(mode, DrawMode::Everyone | DrawMode::EveryoneDiscards(_))
                    && (!rule.opponent_end_step || self.end_step_before_untap(seat))
                    && self.group_draw_wins(seat, count)
                {
                    return true;
                }
                if let DrawMode::EveryoneDiscards(discard) = mode {
                    return self.wants_group_draw_then_discard(seat, count, discard);
                }
                self.can_draw(seat)
                    && p.library.len() >= usize::from(count)
                    && (mode != DrawMode::LoseLifeForHand
                        || p.life > (p.hand.len() + usize::from(count)) as i32)
                    && (!rule.opponent_end_step || self.end_step_before_untap(seat))
                    && (self.end_step_before_untap(seat) || self.phase == super::Phase::Main2)
            }
            Effect::DrawForSacrificedPower { discard, .. } => {
                self.can_draw(seat)
                    && p.battlefield
                        .iter()
                        .any(|body| worthwhile_sacrifice_draw(p, body, discard))
            }
            Effect::Seek(rule) => {
                self.can_seek(seat, rule)
                    && (self.end_step_before_untap(seat) || self.phase == super::Phase::Main2)
            }
            Effect::PlayTopFromExile(_) | Effect::CastFromLibraryWindow(_) => {
                !p.library.is_empty()
                    && (self.main_with_priority_for(seat) || self.end_step_before_untap(seat))
            }
            Effect::ShuffleExileFree => {
                !p.library.is_empty()
                    && self.phase == super::Phase::Main2
                    && self.main_with_priority_for(seat)
            }
            Effect::CreateTokens { life: 1.., .. } if rule.sacrifice_group.is_some() => {
                self.end_step_before_untap(seat)
                    || self.phase == super::Phase::Main2 && self.main_with_priority_for(seat)
            }
            Effect::Sticker(put, tickets) => {
                (!rule.opponent_end_step || self.end_step_before_untap(seat))
                    && (tickets > 0 || self.choose_sticker(seat, put).is_some())
            }
            Effect::ReturnDrawExile => self.wants_linked_draw_exile(seat, host),
            _ => true,
        }
    }

    fn group_draw_wins(&self, seat: Seat, count: u16) -> bool {
        if !self.opponents(seat).any(|opponent| {
            usize::from(count) > self.player(opponent).library.len()
                && self.can_draw(opponent)
                && !self.loss_prevented(opponent)
                && !self.wins_empty_draw(opponent)
        }) {
            return false;
        }
        let mut trial = self.clone();
        trial.draw_for_players_in_turn_order(count, |_| true);
        trial.check_losses();
        matches!(trial.outcome, Outcome::Win(winner) if trial.allied(seat, winner))
    }

    fn wants_group_draw_then_discard(&self, seat: Seat, draw: u16, discard: GroupDiscard) -> bool {
        use super::Phase;
        let player = self.player(seat);
        let hand = player.hand.len();
        let draw = usize::from(draw);
        let discard = usize::from(match discard {
            GroupDiscard::Chosen(n) | GroupDiscard::Random(n) => n,
        });
        let draws_pile = super::doomsday::draws_through_pile(player, draw);
        let about_to_untap = self.end_step_before_untap(seat);
        draw > 0
            && self.can_draw(seat)
            && (draws_pile
                || about_to_untap
                || matches!(self.phase, Phase::Main2 | Phase::End) && hand <= 1)
            && !(hand == 0 && draw == discard)
            && hand.saturating_add(draw) >= discard
            && (draws_pile
                || draw < player.library.len().saturating_sub(3)
                || self.wins_empty_draw(seat) && !self.win_prevented(seat))
            && (player.has_unlimited_hand()
                || hand <= 7 && (!self.is_player_turn(seat) || hand.saturating_add(draw) <= 7))
    }

    fn choose_counter_transfer(
        &self,
        source: PermanentRef,
        legal: &[PermanentRef],
        margin: i64,
    ) -> Option<PermanentRef> {
        let seat = source.controller;
        let host = self.permanent_by_ref(source)?;
        let visit = super::control::Visit::of(host)?;
        let mut planned = None;
        if self.threatened_permanent(seat).is_some() {
            let mut next = self.clone();
            if next.resolve_top().is_ok() {
                planned = Some(next);
            }
        } else if self.pending_combat_damage() && (host.is_attacking() || host.is_blocking()) {
            let mut next = self.clone();
            if next.advance_combat_damage().is_ok() {
                planned = Some(next);
            }
        }
        let threatened = planned
            .as_ref()
            .is_some_and(|next| visit.find(next).is_none());
        if !threatened && !self.end_step_before_untap(seat) {
            return None;
        }
        let source_score = crate::state_evaluator::creature(host)?;
        legal
            .iter()
            .copied()
            .filter(|&target| target != source && target.controller == seat)
            .filter_map(|target| {
                let body = self.permanent_by_ref(target)?;
                let target_visit = super::control::Visit::of(body)?;
                if planned
                    .as_ref()
                    .is_some_and(|next| target_visit.find(next).is_none())
                {
                    return None;
                }
                Some((crate::state_evaluator::creature(body)?, target))
            })
            .filter(|&(score, _)| threatened || score > source_score + margin)
            .max_by_key(|&(score, _)| score)
            .map(|(_, target)| target)
    }

    pub(crate) fn preferred_counter_transfer(&self, seat: Seat) -> Option<Play> {
        if !self.player(seat).seen_counter_transfer
            || self.stack.is_empty()
                && !self.pending_combat_damage()
                && !self.end_step_before_untap(seat)
        {
            return None;
        }
        self.board_plays_matching(seat, |rule| rule.counter_transfer_margin.is_some())
            .into_iter()
            .next()
    }

    fn holds_gain_life_counter_cost(&self, seat: Seat, host: &InPlay, rule: &Ability) -> bool {
        let Some((StatCounter::Plus, count)) = rule.remove_counters else {
            return false;
        };
        self.player(seat).life > 5
            && !(host.has_undying() && host.plus_one_counters == count)
            && host.power_toughness().is_some_and(|(_, toughness)| {
                toughness <= count
                    || !host.has_indestructible()
                        && u32::from(toughness - count) <= host.marked_damage()
            })
    }

    pub(crate) fn end_step_board_ability(&self, seat: Seat) -> Option<Play> {
        if !self.end_step_before_untap(seat) {
            return None;
        }
        let plays = self.board_plays_matching(seat, |rule| {
            matches!(
                rule.effect,
                Effect::SelectLibrary { .. }
                    | Effect::LookForCard(_)
                    | Effect::LibraryTutor(_)
                    | Effect::CastFromLibraryWindow(_)
                    | Effect::GainLifeAndEnergy { .. }
                    | Effect::Draw { .. }
                    | Effect::Seek(_)
                    | Effect::Sticker(..)
            ) || matches!(rule.effect, Effect::CreateTokens { life: 1.., .. })
                && rule.sacrifice_group.is_some()
        });
        self.preferred_board_play(seat, &plays)
    }

    pub(super) fn attacking_group_pump(&self, seat: Seat) -> Option<Play> {
        self.preferred_board_play(
            seat,
            &self.board_plays_matching(seat, |rule| {
                rule.effect == Effect::PumpAttackersForSourcePower
            }),
        )
    }

    pub(crate) fn preferred_turn_control(&self, seat: Seat) -> Option<Play> {
        if !self.stack.is_empty() {
            return None;
        }
        let plays = self.board_plays_matching(seat, |rule| rule.effect == Effect::ControlNextTurn);
        self.preferred_board_play(seat, &plays)
    }

    fn preferred_tap_or_untap_target(
        &self,
        source: PermanentRef,
        legal: &[PermanentRef],
    ) -> Option<PermanentRef> {
        use super::{CombatStep, Phase};
        let ai = source.controller;
        let enemy = ai.opponent();
        let before_attacks = matches!(self.phase, Phase::Upkeep | Phase::Draw | Phase::Main1)
            || self.phase == Phase::Combat && self.combat_step == CombatStep::Begin;
        let before_blocks = before_attacks
            || self.phase == Phase::Combat && self.combat_step == CombatStep::DeclareAttackers;
        let candidates: Vec<_> = legal
            .iter()
            .filter(|r| r.controller == enemy)
            .filter_map(|&r| {
                let b = self.permanent_by_ref(r)?;
                let has_tap_ability = || {
                    self.player(enemy)
                        .effective_abilities(&b.card)
                        .any(|a| a.taps)
                        || !b.card.mana_filters.is_empty()
                        || crate::ability::front(b.card.script)
                            .filter(|s| s.starts_with("A:AB$"))
                            .filter_map(|s| crate::ability::field(s, "Cost"))
                            .any(|c| c.split_whitespace().any(|w| w == "T"))
                };
                (!b.tapped && (b.power_toughness().is_some() || has_tap_ability()))
                    .then_some((r, b))
            })
            .collect();
        let can_attack = |b: &InPlay| {
            b.power_toughness().is_some()
                && b.can_pay_tap_cost()
                && !b.attack_forbidden()
                && !self.attacks_prohibited()
        };
        if self.active == ai && before_blocks {
            let walker = self.player(enemy).landwalk_qualities();
            return candidates
                .into_iter()
                .filter(|(_, b)| {
                    self.player(ai).battlefield.iter().any(|a| {
                        let attacking = if before_attacks {
                            a.id != source.id && can_attack(a)
                        } else {
                            a.declared_attacker
                        };
                        attacking
                            && walker & a.keywords().landwalk == 0
                            && b.legal_blocker_for(a, self.blocking_power_limit())
                    })
                })
                .max_by_key(|(_, b)| crate::state_evaluator::creature(b))
                .map(|(r, _)| r);
        }
        if self.active == enemy
            && before_attacks
            && candidates
                .iter()
                .any(|(_, b)| b.power_toughness().is_some())
        {
            return candidates
                .into_iter()
                .filter(|(_, b)| can_attack(b))
                .max_by_key(|(_, b)| crate::state_evaluator::creature(b))
                .map(|(r, _)| r);
        }
        candidates
            .into_iter()
            .max_by_key(|(_, b)| b.card.printed_mana_value())
            .map(|(r, _)| r)
    }

    pub(super) fn combat_power_ups(&self, seat: Seat) -> Vec<Play> {
        self.board_plays_matching(seat, |rule| {
            rule.power_up().is_some()
                && rule.filter.self_only
                && matches!(rule.effect, Effect::Counters(StatCounter::Plus, _))
        })
    }

    pub(super) fn preferred_damage_to_attacker(&self, seat: Seat) -> Option<Play> {
        let plays = self.board_plays_matching(seat, |rule| {
            rule.target_count == 1
                && rule.filter.attacking
                && matches!(rule.effect, Effect::Damage(_))
        });
        self.preferred_board_play(seat, &plays)
    }

    pub(crate) fn end_step_power_up(&self, seat: Seat) -> Option<Play> {
        self.end_step_before_untap(seat)
            .then(|| self.preferred_board_play(seat, &self.combat_power_ups(seat)))
            .flatten()
    }

    pub(crate) fn end_step_storage_counter(&self, seat: Seat) -> Option<Play> {
        self.end_step_before_untap(seat)
            .then(|| {
                self.board_plays_matching(seat, |rule| {
                    rule.filter.self_only
                        && matches!(rule.effect, Effect::Counters(StatCounter::Storage, _))
                })
                .into_iter()
                .next()
            })
            .flatten()
    }

    pub(crate) fn end_step_self_untap(&self, seat: Seat) -> Option<Play> {
        if !self.end_step_before_untap(seat) {
            return None;
        }
        self.board_plays_matching(seat, |rule| {
            rule.opponent_end_step && rule.untaps_its_source()
        })
        .into_iter()
        .next()
    }

    pub fn preferred_board_ability(&self, seat: Seat) -> Option<Play> {
        self.preferred_board_play(seat, &self.board_plays(seat))
    }

    pub(crate) fn preferred_boast_damage(&self, seat: Seat) -> Option<Play> {
        if self.phase != super::Phase::Combat
            || !matches!(
                self.combat_step,
                super::CombatStep::DeclareAttackers | super::CombatStep::DeclareBlockers
            )
            || !self.stack.is_empty()
        {
            return None;
        }
        let plays = self.board_plays_matching(seat, |rule| {
            rule.activation_limit
                .is_some_and(|limit| limit.kind == ActivationKind::Boast)
                && matches!(rule.effect, Effect::DamageFromSacrifice { .. })
        });
        self.preferred_board_play(seat, &plays)
    }

    pub(crate) fn preferred_artifact_ability_copy(&self, seat: Seat) -> Option<Play> {
        self.artifact_ability_ids(seat).next()?;
        self.preferred_board_play(
            seat,
            &self.board_plays_matching(seat, |rule| rule.effect == Effect::CopyArtifactAbility),
        )
    }

    pub(crate) fn preferred_imprinted_copy(&self, seat: Seat) -> Option<Play> {
        self.board_plays_matching(seat, |rule| rule.effect == Effect::CopyImprinted)
            .into_iter()
            .next()
    }

    pub(crate) fn preferred_upkeep_untap(&self, seat: Seat) -> Option<Play> {
        self.board_plays_matching(seat, |rule| {
            rule.requirement == Requirement::OwnUpkeep && rule.untaps_its_source()
        })
        .into_iter()
        .next()
    }

    pub(super) fn self_indestructible_response(&self, seat: Seat) -> Option<Play> {
        self.board_plays_matching(seat, |ability| {
            ability.effect == Effect::IndestructibleThenTap
        })
        .into_iter()
        .find(|play| {
            self.board_activation_problem(seat, play.source, play.ability)
                .is_none()
        })
    }

    fn wants_self_indestructible(
        &self,
        seat: Seat,
        source: PermanentRef,
        host: &InPlay,
        life: u16,
    ) -> bool {
        if host.has_indestructible()
            || self.player(seat).life <= i32::from(life)
            || !self
                .threatened_permanent(seat)
                .is_some_and(|(target, _, destroys)| destroys && target == source.target())
        {
            return false;
        }
        let Some(visit) = super::control::Visit::of(host) else {
            return false;
        };
        let mut trial = self.clone();
        trial.resolve_top().is_ok() && visit.find(&trial).is_none()
    }

    pub(crate) fn preferred_extra_combat(&self, seat: Seat) -> Option<Play> {
        self.preferred_board_play(
            seat,
            &self.board_plays_matching(seat, |r| r.effect == Effect::UntapAttackersExtraCombat),
        )
    }

    pub(crate) fn preferred_tap_or_untap(&self, seat: Seat) -> Option<Play> {
        self.preferred_board_play(
            seat,
            &self.board_plays_matching(seat, |r| r.effect == Effect::TapOrUntap),
        )
    }

    pub(crate) fn preferred_board_play(&self, seat: Seat, plays: &[Play]) -> Option<Play> {
        plays
            .iter()
            .copied()
            .filter_map(|play| {
                let host = self.permanent_by_ref(play.source)?;
                let rule = &host.card.board_abilities[play.ability];
                if rule.effect == Effect::CopyArtifactAbility {
                    let Targets::Ability(target) = play.targets else { return None };
                    let (_, original) = self.artifact_ability(seat, target)?;
                    let value = match original {
                        StackItem::Damage(target, amount, source) => self.board_damage_score(seat, *source, *target, *amount),
                        StackItem::Draw(chooser, count) if *chooser == seat && self.player(seat).library.len() >= 2 * usize::from(*count) => {
                            Some(i64::from(*count) * 100)
                        }
                        _ => None,
                    };
                    return value.map(|score| (score, play));
                }
                if let Some((kind, count)) = rule.counter_cost_to_untap() {
                    // Mana loops have their own picker. Here an untap can enable another discard.
                    let can_discard_again = host.card.player_ability.as_ref().is_some_and(|ability| {
                        matches!(ability.effect, super::player_ability::Effect::Discard(_))
                            && (!ability.own_turn || self.is_player_turn(seat))
                    }) && self.opponents(seat).any(|s| {
                        !self.player(s).protected_until_next_turn && !self.player(s).hand.is_empty()
                    });
                    return (host.tapped && can_discard_again
                        && self.stat_counter_delta(seat, host, kind, count, false) == 0)
                        .then_some((1, play));
                }
                if rule.effect == Effect::ChooseIgnoredDie {
                    return matches!(play.targets, Targets::Player(roller) if self.allied(seat, roller))
                        .then_some((1, play));
                }
                if rule.effect == Effect::ControlNextTurn {
                    return matches!(play.targets, Targets::Player(target) if !self.allied(seat, target)
                        && !self.has_pending_turn_control(target))
                        .then_some((30, play));
                }
                if rule.effect == Effect::TutorThenGiveSource {
                    return (!self.player(seat).library.is_empty() && self.opponents(seat).next().is_some())
                        .then_some((35, play));
                }
                if let Effect::PlayVoidExile(minimum) = rule.effect {
                    let (_, playable, value) = self.preferred_void_counter_card(seat, minimum)?;
                    let gain = value - crate::state_evaluator::sacrifice_value(host);
                    return (playable && gain > 0).then_some((gain, play));
                }
                if matches!(rule.effect, Effect::ExtraTurns(_)) {
                    return Some((1000, play));
                }
                if let Effect::DoubleCounters(kind) = rule.effect {
                    let value: i64 = self.player(seat).battlefield.iter()
                        .filter(|b| rule.filter.matches(b, seat, seat, Some(play.source), self.turn))
                        .map(|b| i64::from(b.counter_count(kind)))
                        .sum();
                    return (value > 0).then_some((value, play));
                }
                if let Effect::ExilePlayerGraveyard(exile) = rule.effect {
                    let Targets::Player(target) = play.targets else { return None };
                    let count = exile.count(self, target);
                    return (!self.allied(seat, target) && count > 0).then_some((count as i64, play));
                }
                if rule.effect == Effect::ExileOpponentsGraveyards {
                    let count: usize = self.opponents(seat).map(|p| self.player(p).graveyard.len()).sum();
                    return (count > 0).then_some((count as i64, play));
                }
                if let Effect::Mill(amount) = rule.effect {
                    let Targets::Player(target) = play.targets else { return None };
                    let cards = self.player(target).library.len().min(usize::from(amount));
                    return (self.end_step_before_untap(seat) && !self.allied(seat, target) && cards > 0)
                        .then_some((cards as i64, play));
                }
                if rule.target_count == 1
                    && let Effect::DamageAny(amount) | Effect::Damage(amount) | Effect::DamageThenPumpSource { damage: amount, .. } = rule.effect
                {
                    let source = DamageSource::permanent(seat, host);
                    return self
                        .board_damage_score(seat, source, play.targets.single()?, amount)
                        .map(|score| (score, play));
                }
                if rule.effect == Effect::DividePower {
                    let source = DamageSource::permanent(seat, host);
                    let score = self.board_damage_score(
                        seat,
                        source,
                        play.targets.single()?,
                        host.power_toughness()?.0,
                    )?;
                    let cost = crate::state_evaluator::sacrifice_value(host);
                    return (score > cost).then_some((score - cost, play));
                }
                if let (Effect::MustBlock(_), Targets::Two(attacker, blocker)) =
                    (&rule.effect, play.targets)
                {
                    return self
                        .must_block_value(seat, attacker, blocker)
                        .map(|score| (score, play));
                }
                if let (Effect::MustBlockSource, Targets::One(blocker)) = (&rule.effect, play.targets) {
                    return self.must_block_value(seat, play.source, blocker).map(|score| (score, play));
                }
                if rule.effect == Effect::PumpAttackersForSourcePower {
                    let power = host.signed_power_toughness()?.0;
                    let count = self.turn_players().filter(|&attacker| self.allied(seat, attacker))
                        .map(|attacker| self.player(attacker).battlefield.iter().filter(|b| b.is_attacking()).count() as i64)
                        .sum::<i64>();
                    return (count > 0 && power > 0).then_some((count.saturating_mul(power), play));
                }
                if matches!(rule.effect, Effect::DamageSweep { .. } | Effect::GainLifeFromSacrifice { .. } | Effect::LoseLifeFromSacrifice(_) | Effect::DamageFromSacrifice { .. })
                    || rule.sacrifice_group.is_some() && matches!(rule.effect, Effect::GainLife(_))
                {
                    let mut trial = self.clone();
                    trial.activate_board_ability(play).ok()?;
                    trial.resolve_top().ok()?;
                    return match trial.outcome {
                        super::Outcome::Win(winner) if trial.allied(winner, seat) => {
                            Some((1000, play))
                        }
                        super::Outcome::InProgress => {
                            let change = crate::duel::position_value(&trial, seat)
                                - crate::duel::position_value(self, seat);
                            (change > 0).then_some((change, play))
                        }
                        _ => None,
                    };
                }
                if rule.power_up().is_some()
                    && rule.filter.self_only
                    && matches!(rule.effect, Effect::Counters(StatCounter::Plus, _))
                    && !self.pending_combat_damage()
                    && !self.end_step_before_untap(seat)
                {
                    return None;
                }
                if matches!(
                    rule.effect,
                    Effect::UntapAttackersExtraCombat
                        | Effect::Meld { .. }
                        | Effect::IndestructibleThenTap
                ) && self
                    .board_activation_problem(seat, play.source, play.ability)
                    .is_some()
                {
                    return None;
                }
                if rule.effect == Effect::ReturnToHand && rule.filter.self_only {
                    return self
                        .threatened_permanent(seat)
                        .filter(|(target, _, _)| *target == play.source.target())
                        .map(|_| (1, play));
                }
                if let Effect::PumpWithKeywords(pump) = rule.effect {
                    if rule.life > 0
                        && self.player(seat).life <= i32::from(rule.life)
                        && !self.loss_prevented(seat)
                    {
                        return None;
                    }
                    return self
                        .keyword_pump_score(seat, play, rule.filter, pump)
                        .filter(|&score| score > 0)
                        .map(|score| (score, play));
                }
                if play.targets == Targets::All {
                    if rule.filter.self_only
                        && matches!(rule.effect, Effect::Pump(..) | Effect::SwitchPowerToughness)
                    {
                        if let Effect::Pump(power, toughness) = rule.effect
                            && rule.tap_cost != TapCost::None
                        {
                            let value = self.temporary_stat_value(host, power, toughness);
                            return (value > 0).then_some((value, play));
                        }
                        if self.phase != super::Phase::Main1
                            || host.tapped
                            || (host.summoning_sick && !host.has_haste())
                        {
                            return None;
                        }
                        let (power, toughness) = host.power_toughness()?;
                        let (gain, new_toughness) = match rule.effect {
                            Effect::Pump(power, boost) => {
                                (i64::from(power), i64::from(toughness) + i64::from(boost))
                            }
                            Effect::SwitchPowerToughness => {
                                (i64::from(toughness) - i64::from(power), i64::from(power))
                            }
                            _ => unreachable!("checked temporary stat effect"),
                        };
                        return (gain > 0 && new_toughness > i64::from(host.marked_damage()))
                            .then_some((gain, play));
                    }
                    if let Effect::Pump(power, toughness) = rule.effect
                        && rule.tap_cost == TapCost::Untap
                    {
                        let score = self
                            .seats()
                            .iter()
                            .copied()
                            .map(|controller| {
                                let sign = if self.allied(seat, controller) { 1 } else { -1 };
                                self.player(controller)
                                    .battlefield
                                    .iter()
                                    .filter(|b| {
                                        rule.filter.matches(
                                            b,
                                            controller,
                                            seat,
                                            Some(play.source),
                                            self.turn,
                                        )
                                    })
                                    .map(|b| sign * self.temporary_stat_value(b, power, toughness))
                                    .sum::<i64>()
                            })
                            .sum::<i64>();
                        return (score > 0).then_some((score, play));
                    }
                    return Some((1, play));
                }
                let mut score = 0;
                for r in play.targets.iter() {
                    let b = self.permanent_by_ref(r)?;
                    if let Effect::Pump(power, toughness) = rule.effect {
                        let value = self.temporary_stat_value(b, power, toughness);
                        score += if self.allied(seat, r.controller) {
                            value
                        } else {
                            -value
                        };
                        continue;
                    }
                    if rule.effect == Effect::TurnFaceUp {
                        if r.controller != seat {
                            return None;
                        }
                        let before = crate::duel::position_value(self, seat);
                        let mut trial = self.clone();
                        if !trial.turn_permanent_face_up(r) {
                            return None;
                        }
                        let delta = crate::duel::position_value(&trial, seat) - before;
                        return (delta > 0).then_some((delta, play));
                    }
                    if rule.effect == Effect::Fight {
                        let gain = self.fight_value(seat, play.source.target(), r.target());
                        return (gain > 0).then_some((gain, play));
                    }
                    if rule.effect == Effect::CopyUntilCleanup {
                        let template = b.copyable_card();
                        // Keep the original unless the copy is an improvement and survives the legend rule.
                        if template.legendary
                            && self
                                .player(seat)
                                .battlefield
                                .iter()
                                .any(|body| body.id != host.id && body.card.name == template.name)
                        {
                            return None;
                        }
                        let value = crate::state_evaluator::deploy_value;
                        let gain = value(template) - value(host.copyable_card());
                        return (gain > 0).then_some((gain, play));
                    }
                    let value = match rule.effect {
                        Effect::Blink => {
                            let threatened = self.threatened_permanent(seat).is_some_and(|(target, _, _)| target == r.target());
                            if threatened { 100 } else {
                                i64::from(b.minus_one_counters.max(b.card.enters_with_counters.saturating_sub(b.plus_one_counters)))
                            }
                        }
                        Effect::Tap | Effect::TapOrUntap => i64::from(!b.tapped),
                        Effect::Untap => i64::from(b.tapped),
                        Effect::Destroy if !b.has_indestructible() => {
                            crate::state_evaluator::creature(b).unwrap_or(1)
                        }
                        Effect::ReturnToHand | Effect::Exile => crate::state_evaluator::creature(b)
                            .unwrap_or_else(|| crate::state_evaluator::deploy_value(&b.card)),
                        Effect::Counters(..) => 1,
                        Effect::DrawForNotedTypes
                            if self.can_draw(seat)
                                && b.noted_creature_types().len()
                                    <= self.player(seat).library.len() =>
                        {
                            b.noted_creature_types().len() as i64
                        }
                        Effect::AnimateLandWithCounters { amount, .. } => {
                            i64::from(amount)
                                + i64::from(!b.tapped)
                                + i64::from(b.power_toughness().is_none())
                        }
                        Effect::GrantHaste
                            if b.summoning_sick
                                && !b.has_haste()
                                && !b.tapped
                                && self.active == seat
                                && matches!(
                                    self.phase,
                                    super::Phase::Upkeep | super::Phase::Draw | super::Phase::Main1
                                ) =>
                        {
                            i64::from(b.power_toughness().map_or(0, |(power, _)| power))
                        }
                        Effect::GrantLifelink if b.lifelink_instances() == 0 => {
                            i64::from(b.power_toughness().map_or(0, |(power, _)| power))
                        }
                        Effect::GrantFlying if !b.keywords().flying && !b.tapped => {
                            i64::from(b.power_toughness().map_or(0, |(power, _)| power))
                        }
                        Effect::CopyToken(_) => {
                            crate::state_evaluator::creature(b).unwrap_or(1)
                        }
                        Effect::CannotBlockSource
                            if self.combat_step == super::CombatStep::DeclareAttackers
                                && host.is_attacking()
                                && b.legal_blocker_for(host, self.blocking_power_limit()) =>
                        {
                            i64::from(host.power_toughness().map_or(0, |(power, _)| power))
                        }
                        _ => 0,
                    };
                    let harms = matches!(
                        rule.effect,
                        Effect::Tap
                            | Effect::TapOrUntap
                            | Effect::Destroy
                            | Effect::ReturnToHand
                            | Effect::Exile
                    ) || rule.curse;
                    if harms != self.allied(seat, r.controller) {
                        score += value;
                    } else {
                        score -= value;
                    }
                }
                (score > 0).then_some((score, play))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, play)| play)
    }

    pub(super) fn temporary_stat_value(&self, body: &InPlay, power: i32, toughness: i32) -> i64 {
        let Some((old_power, old_toughness)) = body.power_toughness() else {
            return 0;
        };
        let new_toughness = i64::from(old_toughness) + i64::from(toughness);
        let marked = i64::from(body.marked_damage());
        if new_toughness <= 0 || new_toughness <= marked && !body.has_indestructible() {
            return -crate::state_evaluator::creature(body).unwrap_or(1);
        }
        if !self.pending_combat_damage() || !(body.is_attacking() || body.is_blocking()) {
            return 0;
        }
        let old_power = i64::from(old_power);
        let new_power = (old_power + i64::from(power)).max(0);
        new_power - old_power + i64::from(toughness)
    }

    fn keyword_pump_score(
        &self,
        seat: Seat,
        play: Play,
        filter: Filter<'a>,
        pump: TargetPump,
    ) -> Option<i64> {
        let score = |controller, body: &InPlay| {
            let value = self.keyword_pump_value(controller, body, pump);
            if self.allied(seat, controller) {
                value
            } else {
                -value
            }
        };
        if play.targets == Targets::All {
            return Some(
                self.seats()
                    .iter()
                    .copied()
                    .map(|controller| {
                        self.player(controller)
                            .battlefield
                            .iter()
                            .filter(|body| {
                                filter.matches(body, controller, seat, Some(play.source), self.turn)
                            })
                            .map(|body| score(controller, body))
                            .sum::<i64>()
                    })
                    .sum(),
            );
        }
        play.targets.iter().try_fold(0, |sum, target| {
            Some(sum + score(target.controller, self.permanent_by_ref(target)?))
        })
    }

    fn keyword_pump_value(&self, controller: Seat, body: &InPlay, pump: TargetPump) -> i64 {
        let new = pump.keywords;
        let old = body.keywords();
        let indestructible = new.indestructible && !old.indestructible;
        let ward_off_targeting = new.shroud && !old.shroud || new.hexproof && !old.hexproof;
        if (indestructible || ward_off_targeting)
            && self
                .threatened_permanent(controller)
                .is_some_and(|(target, _, destroys)| {
                    matches!(target, super::Target::Creature { id, .. } if id == body.id)
                        && (ward_off_targeting || destroys)
                })
        {
            return crate::state_evaluator::deploy_value(&body.card).max(1);
        }
        let mut value =
            self.temporary_stat_value(body, i32::from(pump.power), i32::from(pump.toughness));
        if value < 0 && pump.toughness < 0 {
            return value;
        }
        let combatant = self.pending_combat_damage() && (body.is_attacking() || body.is_blocking());
        let before_attacks = self.is_player_turn(controller) && self.phase == super::Phase::Main1;
        let ready_to_attack = before_attacks && !body.tapped && !body.attack_forbidden();
        if new.haste && !old.haste && body.summoning_sick && ready_to_attack {
            value += body
                .power_toughness()
                .map_or(0, |(power, _)| i64::from(power));
        }
        if body.is_attacking() || ready_to_attack && (!body.summoning_sick || new.haste) {
            value += i64::from(new.flying && !old.flying)
                + i64::from(new.menace && !old.menace)
                + i64::from(new.shadow && !old.shadow)
                + i64::from(new.fear && !old.fear)
                + i64::from(new.intimidate && !old.intimidate)
                + i64::from(new.horsemanship && !old.horsemanship)
                + i64::from(new.skulk && !old.skulk)
                + i64::from(new.unblockable && !old.unblockable)
                + i64::from(new.vigilance && !old.vigilance);
        }
        if combatant {
            value += i64::from(indestructible)
                + i64::from(new.first_strike && !old.first_strike && !old.double_strike)
                + i64::from(new.double_strike && !old.double_strike)
                + i64::from(new.trample && !old.trample && body.is_attacking())
                + i64::from(new.lifelink && !old.lifelink)
                + i64::from(new.wither && !old.wither)
                + i64::from(new.deathtouch && !old.deathtouch);
        }
        if new.cant_block && !old.cant_block && !body.tapped && !self.is_player_turn(controller) {
            value -= 1;
        }
        value
    }

    pub(super) fn resolve_board_ability(
        &mut self,
        pending: Pending<'a>,
        selection: super::ResolutionChoice,
        mut hand_choice: Option<super::HandChoice<'_, 'a, '_>>,
    ) -> Result<(), &'static str> {
        if let Some((seat, draw, discard)) = pending.draw_and_discard(self) {
            self.draw_then_discard(seat, draw, discard, false, |game, count| {
                game.choose_discards(seat, count)
            })?;
            return Ok(());
        }
        match pending.effect {
            Effect::Explore(count) => {
                if pending.filter.self_only {
                    self.explore(pending.damage.visit(), pending.activator, count, selection);
                } else if let Some(target) = pending.targets.iter().next() {
                    let source = pending.damage.at_resolution(self);
                    if let Some(visit) = self.board_target_visit(
                        pending.activator,
                        pending.source,
                        target,
                        pending.filter,
                        source.protection_source,
                    ) {
                        self.explore(Some(visit), target.controller, count, selection);
                    }
                }
                return Ok(());
            }
            Effect::CopyArtifactAbility => {
                let Targets::Ability(target) = pending.targets else {
                    unreachable!("validated ability target")
                };
                return self.copy_artifact_ability(pending.activator, target, selection);
            }
            Effect::Blink => {
                let protection = pending.damage.at_resolution(self).protection_source;
                if let Some(target) = pending.targets.iter().next()
                    && let Some(target) = self
                        .board_target_visit(
                            pending.activator,
                            pending.source,
                            target,
                            pending.filter,
                            protection,
                        )
                        .and_then(|visit| visit.find(self))
                {
                    self.blink_permanents(pending.activator, [target], Default::default());
                }
                return Ok(());
            }
            Effect::ExtraTurns(n) => {
                self.pending_extra.extend(std::iter::repeat_n(
                    (pending.activator, false),
                    usize::from(n),
                ));
                return Ok(());
            }
            Effect::FlipCoin(ref plan) => {
                let source = pending
                    .damage
                    .visit()
                    .ok_or("missing coin flip ability source")?;
                return self.resolve_coin_effect(
                    super::phase_trigger::ActionContext {
                        source,
                        controller: pending.activator,
                        active: self.active,
                        edition: pending.edition,
                        damage: pending.damage,
                    },
                    plan,
                    selection,
                );
            }
            Effect::TutorThenGiveSource => {
                self.tutor_then_give_source(
                    pending.activator,
                    pending.name,
                    pending.damage.visit(),
                    selection,
                );
                return Ok(());
            }
            Effect::ExilePlayerGraveyard(exile) => {
                if let Targets::Player(target) = pending.targets {
                    exile.resolve(self, pending.activator, target, pending.damage.visit());
                }
                return Ok(());
            }
            Effect::ExileOpponentsGraveyards => {
                let opponents: Vec<_> = self.opponents(pending.activator).collect();
                for opponent in opponents {
                    self.exile_graveyard(
                        opponent,
                        super::graveyard_exiler::GraveyardFilter::All,
                        pending.damage.visit(),
                    );
                }
                return Ok(());
            }
            Effect::ControlNextTurn | Effect::Mill(_) | Effect::LoseLifeFromSacrifice(_) => {
                if let Targets::Player(target) = pending.targets
                    && self.player_result(target) == Some(super::PlayerResult::Playing)
                    && pending
                        .damage
                        .legal_ability_target(self, Target::Player(target))
                {
                    match pending.effect {
                        Effect::ControlNextTurn => {
                            self.control_next_turn(pending.activator, target)
                        }
                        Effect::Mill(amount) => self.mill(target, usize::from(amount)),
                        Effect::LoseLifeFromSacrifice(amount) => {
                            self.change_life_from_ability(
                                target,
                                -amount.value(self),
                                pending.activator,
                            );
                        }
                        _ => unreachable!("player-targeted ability"),
                    }
                }
                return Ok(());
            }
            Effect::GainLifeAndEnergy { life, energy } => {
                self.change_life_from_ability(
                    pending.activator,
                    i32::from(life),
                    pending.activator,
                );
                self.gain_energy(pending.activator, energy);
                return Ok(());
            }
            Effect::GainLifeFromSacrifice { amount, draw } => {
                self.change_life_from_ability(
                    pending.activator,
                    amount.value(self),
                    pending.activator,
                );
                self.draw_many(pending.activator, usize::from(draw));
                return Ok(());
            }
            Effect::DamageFromSacrifice { amount, any_target } => {
                let target = if any_target {
                    pending
                        .targets
                        .single()
                        .filter(|&t| self.board_damage_target_is_legal(pending.damage, t))
                } else {
                    pending.targets.iter().next().and_then(|target| {
                        self.board_target_visit(
                            pending.activator,
                            pending.source,
                            target,
                            pending.filter,
                            pending.damage.at_resolution(self).protection_source,
                        )
                        .map(|_| target.target())
                    })
                };
                if let Some(target) = target {
                    let damage = u16::try_from(amount.value(self)).unwrap_or(u16::MAX);
                    self.deal_damage(target, damage, true, pending.damage);
                }
                return Ok(());
            }
            Effect::CastFromLibraryWindow(count) => {
                return self.cast_from_library_window(pending.activator, count, selection);
            }
            Effect::CopySourceUntilEndStep => {
                if let Some(card) = pending
                    .damage
                    .visit()
                    .and_then(|visit| visit.last_known(self))
                    .map(|body| body.copyable_card().copy_characteristics())
                {
                    self.create_token_copies(
                        pending.activator,
                        card,
                        super::copy_tokens::CopyEffect::CopiableHasteExile,
                        1,
                    )?;
                }
                return Ok(());
            }
            Effect::CopyImprinted => {
                return self.copy_imprinted(pending.activator, pending.damage.visit(), selection);
            }
            Effect::MustBlock(filter) => {
                if let Targets::Two(attacker, blocker) = pending.targets {
                    let protection = pending.damage.at_resolution(self).protection_source;
                    let attacker = self.board_target_visit(
                        pending.activator,
                        pending.source,
                        attacker,
                        pending.filter,
                        protection,
                    );
                    let blocker = self.board_target_visit(
                        pending.activator,
                        pending.source,
                        blocker,
                        filter,
                        protection,
                    );
                    if let Some((attacker, blocker)) = attacker.zip(blocker) {
                        self.block_requirements
                            .push(super::block_requirements::Requirement {
                                attacker,
                                blocker,
                                expires_after_combat: false,
                            });
                    }
                }
                return Ok(());
            }
            Effect::MustBlockSource => {
                if let Targets::One(blocker) = pending.targets
                    && let Some(attacker) = pending
                        .damage
                        .visit()
                        .filter(|visit| visit.find(self).is_some())
                    && let Some(blocker) = self.board_target_visit(
                        pending.activator,
                        pending.source,
                        blocker,
                        pending.filter,
                        pending.damage.at_resolution(self).protection_source,
                    )
                {
                    self.block_requirements
                        .push(super::block_requirements::Requirement {
                            attacker,
                            blocker,
                            expires_after_combat: false,
                        });
                }
                return Ok(());
            }
            Effect::PumpAttackersForSourcePower => {
                let power = pending
                    .damage
                    .visit()
                    .and_then(|visit| visit.last_known(self))
                    .and_then(InPlay::signed_power_toughness)
                    .map_or(0, |(power, _)| power.clamp(0, i64::from(i32::MAX)) as i32);
                for body in self
                    .players
                    .iter_mut()
                    .flat_map(|player| &mut player.battlefield)
                    .filter(|body| body.is_attacking())
                {
                    body.until_end_power = body.until_end_power.saturating_add(power);
                }
                return Ok(());
            }
            Effect::CreateTokens { tokens, life } => {
                self.make_tokens(pending.activator, pending.edition, tokens, 0)?;
                self.change_life_from_ability(
                    pending.activator,
                    i32::from(life),
                    pending.activator,
                );
                return Ok(());
            }
            Effect::CastSideboardSpells(valid) => {
                let choices = match selection {
                    super::ResolutionChoice::SideboardCasts(casts) => Some(casts),
                    _ => None,
                };
                return self.play_sideboard_spells(pending.activator, valid, choices);
            }
            Effect::ClassLevelUp(level) => {
                if let Some(source) = pending.damage.visit().and_then(|visit| visit.find(self))
                    && let Some(host) = self.players[source.controller as usize]
                        .battlefield
                        .iter_mut()
                        .find(|body| body.id == source.id)
                    && level.checked_sub(1) == Some(host.class_level)
                {
                    host.class_level = level;
                    self.update_spell_costs();
                }
                return Ok(());
            }
            Effect::PlayVoidExile(minimum) => {
                let caster = pending.activator;
                let chosen = match selection {
                    super::ResolutionChoice::ExiledCard(visit) => Some(visit),
                    _ => self
                        .preferred_void_counter_card(caster, minimum)
                        .map(|(visit, _, _)| visit),
                };
                if let Some(chosen) = chosen {
                    self.grant_exile_visit(
                        caster,
                        chosen,
                        pending
                            .damage
                            .visit()
                            .map(|visit| (pending.name, visit.card_id())),
                        pending.edition,
                        super::exile_grant::PlayMode::Free,
                    );
                }
                return Ok(());
            }
            Effect::PlayTopFromExile(_) | Effect::ShuffleExileFree => {
                use super::exile_grant::PlayMode;
                let (count, mode) = if let Effect::PlayTopFromExile(count) = pending.effect {
                    (count, PlayMode::Play)
                } else {
                    self.shuffle_library(pending.activator);
                    (1, PlayMode::Free)
                };
                self.exile_top_until_end_of_turn(
                    pending.activator,
                    pending.activator,
                    count,
                    pending
                        .damage
                        .visit()
                        .map(|visit| (pending.name, visit.card_id())),
                    pending.edition,
                    mode,
                );
                return Ok(());
            }
            Effect::IndestructibleThenTap => {
                if let Some(source) = pending.damage.visit().and_then(|visit| visit.find(self)) {
                    let stamp = self.next_effect_timestamp();
                    let body = self.players[source.controller as usize]
                        .battlefield
                        .iter_mut()
                        .find(|body| body.id == source.id)
                        .expect("current battlefield visit");
                    body.grant_until_cleanup(TemporaryKeyword::Indestructible, stamp);
                    body.set_tapped_by_effect(true, &mut self.events);
                }
                return Ok(());
            }
            Effect::Untap if pending.filter.self_only => {
                if let Some(source) = pending.damage.visit().and_then(|visit| visit.find(self)) {
                    let body = self.players[source.controller as usize]
                        .battlefield
                        .iter_mut()
                        .find(|body| body.id == source.id)
                        .expect("current battlefield visit");
                    body.untap(&mut self.events);
                }
                return Ok(());
            }
            Effect::SelectLibrary {
                selection: rule,
                damage_to_creatures,
            } => {
                let choice = match selection {
                    super::ResolutionChoice::Library(choices) => choices.first(),
                    _ => None,
                };
                self.select_library(pending.activator, rule, choice)?;
                if let Some(amount) = damage_to_creatures {
                    self.damage_each_creature(amount, pending.damage);
                }
                return Ok(());
            }
            Effect::LookForCard(rule) => {
                return self.resolve_filtered_dig(pending.activator, rule, selection);
            }
            Effect::LibraryTutor(rule) => {
                let choice = match selection {
                    super::ResolutionChoice::LibraryTutor(depths, hand) => Some((depths, hand)),
                    _ => None,
                };
                self.library_tutor(pending.activator, rule, pending.name, choice);
                return Ok(());
            }
            Effect::Seek(rule) => {
                self.seek(pending.activator, rule, 0);
                return Ok(());
            }
            Effect::Draw { count, mode } => {
                let seat = pending.activator;
                match mode {
                    DrawMode::Discard(_) => unreachable!("resolved before ordinary draw"),
                    DrawMode::Everyone => self.draw_for_players_in_turn_order(count, |_| true),
                    DrawMode::EveryoneDiscards(discard) => {
                        self.draw_then_discard_for_players(count, Some(discard), &mut hand_choice)?;
                    }
                    DrawMode::Controller | DrawMode::LoseLifeForHand => {
                        self.draw_cards(seat, count);
                        if mode == DrawMode::LoseLifeForHand {
                            self.change_life(seat, -(self.player(seat).hand.len() as i32));
                        }
                    }
                }
                return Ok(());
            }
            Effect::DamageSweep {
                amount,
                creatures,
                flying,
                opponents_only,
            } => {
                let group = if opponents_only {
                    super::damage::Group::Opponents(pending.activator)
                } else if creatures {
                    super::damage::Group::All
                } else {
                    super::damage::Group::Players
                };
                self.damage_group(amount, flying, group, pending.damage);
                return Ok(());
            }
            _ => {}
        }
        let mut damage = DamageCounters::default();
        let protection = pending.damage.at_resolution(self).protection_source;
        let stamp = if matches!(
            pending.effect,
            Effect::LoseFlying | Effect::PumpWithKeywords(_) | Effect::SetColor(_)
        ) {
            self.next_effect_timestamp()
        } else {
            self.last_effect_timestamp
        };
        let seated = self.seats();
        let recipients: [_; Seat::MAX] = std::array::from_fn(|i| match seated.get(i) {
            Some(&seat) => self
                .player(seat)
                .battlefield
                .iter()
                .enumerate()
                .filter(|(_, b)| {
                    pending.filter.matches(
                        b,
                        seat,
                        pending.activator,
                        Some(pending.source),
                        self.turn,
                    ) && (pending.targets == Targets::All
                        || pending
                            .targets
                            .iter()
                            .any(|r| r.controller == seat && r.id == b.id)
                            && b.permanent_targetable_by_source(
                                pending.activator,
                                seat,
                                protection,
                            ))
                })
                .map(|(index, b)| (index, b.id))
                .collect::<Vec<_>>(),
            None => Vec::new(),
        });
        let mut applied_damage = false;
        for (&seat, affected) in seated.iter().zip(recipients) {
            let mut placed = Vec::new();
            for (index, id) in affected {
                let r = PermanentRef {
                    controller: seat,
                    id,
                };
                match pending.effect {
                    Effect::SelectLibrary { .. }
                    | Effect::LookForCard(_)
                    | Effect::LibraryTutor(_)
                    | Effect::Explore(_)
                    | Effect::Draw { .. }
                    | Effect::DrawForSacrificedPower { .. } => {
                        unreachable!("resolved before applying permanent targets")
                    }
                    Effect::ReturnDrawExile
                    | Effect::CopyArtifactAbility
                    | Effect::ChooseIgnoredDie
                    | Effect::ControlNextTurn
                    | Effect::ExilePlayerGraveyard(_)
                    | Effect::ExileOpponentsGraveyards
                    | Effect::Mill(_)
                    | Effect::LoseLifeFromSacrifice(_)
                    | Effect::TutorThenGiveSource
                    | Effect::ExtraTurns(_)
                    | Effect::Blink
                    | Effect::DamageAny(_)
                    | Effect::DamageFromSacrifice { .. }
                    | Effect::DividePower
                    | Effect::IndestructibleThenTap
                    | Effect::CreateTokens { .. }
                    | Effect::CopySourceUntilEndStep
                    | Effect::PlayTopFromExile(_)
                    | Effect::PlayVoidExile(_)
                    | Effect::CastSideboardSpells(_)
                    | Effect::ClassLevelUp(_)
                    | Effect::ShuffleExileFree
                    | Effect::CopyImprinted
                    | Effect::Sticker(..)
                    | Effect::RollDice(_)
                    | Effect::FlipCoin(_)
                    | Effect::Seek(_)
                    | Effect::ManaBranch(_)
                    | Effect::MustBlock(_)
                    | Effect::MustBlockSource
                    | Effect::PumpAttackersForSourcePower
                    | Effect::DamageSweep { .. } => {
                        unreachable!("resolves separately on its source")
                    }
                    Effect::DrawForNotedTypes => {
                        let count = self.player(seat).battlefield[index]
                            .noted_creature_types()
                            .len();
                        self.draw_cards(
                            pending.activator,
                            count.try_into().expect("creature type count fits u16"),
                        );
                    }
                    Effect::CopyToken(effect) => {
                        let card = self.player(seat).battlefield[index].copiable_characteristics();
                        self.create_token_copies(pending.activator, card, effect, 1)?;
                    }
                    Effect::CopyUntilCleanup => {
                        self.copy_permanent_until_cleanup(pending.source, r)
                    }
                    Effect::Damage(n) | Effect::DamageThenPumpSource { damage: n, .. } => {
                        self.apply_damage(r.target(), n, true, pending.damage, None, &mut damage);
                        applied_damage = true;
                    }
                    Effect::CannotBlockSource => {
                        if let Some(visit) = pending
                            .damage
                            .visit()
                            .filter(|visit| visit.find(self).is_some())
                        {
                            let body = &mut self.players[seat as usize].battlefield[index];
                            let forbidden = Arc::make_mut(
                                body.forbidden_block_attackers
                                    .get_or_insert_with(Default::default),
                            );
                            if !forbidden.contains(&visit) {
                                forbidden.push(visit);
                            }
                        }
                    }
                    Effect::RemoveFromCombat { untap } => {
                        self.remove_combatant(r);
                        if untap {
                            self.players[seat as usize].battlefield[index].untap(&mut self.events);
                        }
                    }
                    Effect::Fight => self.fight(pending.source.target(), r.target()),
                    Effect::GrantHaste => {
                        let stamp = self.next_effect_timestamp();
                        self.player_mut(seat).battlefield[index]
                            .grant_until_cleanup(TemporaryKeyword::Haste, stamp)
                    }
                    Effect::GrantLifelink => {
                        let stamp = self.next_effect_timestamp();
                        let body = &mut self.player_mut(seat).battlefield[index];
                        body.grant_until_cleanup(TemporaryKeyword::Lifelink, stamp);
                    }
                    Effect::GrantFlying => self.grant_flying_until_cleanup(seat, id),
                    Effect::GrantAllCreatureTypes => {
                        let rule = super::animation::Animation {
                            all_types: true,
                            types_only: true,
                            ..Default::default()
                        };
                        self.resolve_animation(r, std::sync::Arc::new(rule));
                    }
                    Effect::SetColor(color) => {
                        let body = &mut self.players[seat as usize].battlefield[index];
                        body.temporary_color = Some((stamp, color));
                        body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                    }
                    Effect::Destroy => self.destroy_target(r.target(), true),
                    Effect::Exile => self.remove_target(r.target(), super::Destination::Exile),
                    Effect::TurnFaceUp => {
                        self.turn_up_in_effect(r);
                    }
                    Effect::ReturnToHand => {
                        self.remove_target(r.target(), super::Destination::Hand)
                    }
                    Effect::AnimateLandWithCounters { amount, types } => {
                        placed.push((
                            id,
                            self.apply_stat_counters(seat, id, StatCounter::Plus, amount),
                        ));
                        let rule = super::animation::Animation {
                            types,
                            permanent: true,
                            keywords: super::Keywords {
                                haste: true,
                                ..Default::default()
                            },
                            ..Default::default()
                        };
                        self.resolve_animation(r, std::sync::Arc::new(rule));
                    }
                    Effect::Counters(kind, n) => {
                        let added = self.apply_stat_counters(seat, id, kind, n);
                        if kind == StatCounter::Plus && added > 0 {
                            placed.push((id, added));
                        }
                    }
                    Effect::DoubleCounters(kind) => {
                        let count = self.player(seat).battlefield[index].counter_count(kind);
                        if count > 0 {
                            let added = self.apply_stat_counters(seat, id, kind, count);
                            if kind == StatCounter::Plus && added > 0 {
                                placed.push((id, added));
                            }
                        }
                    }
                    Effect::GainLife(_)
                    | Effect::GainLifeFromSacrifice { .. }
                    | Effect::GainLifeAndEnergy { .. }
                    | Effect::CastFromLibraryWindow(_)
                    | Effect::ChooseSource(_)
                    | Effect::Meld { .. }
                    | Effect::Outlast
                    | Effect::Monstrosity(_)
                    | Effect::Transform { .. }
                    | Effect::TapEnchanted { .. } => {
                        unreachable!("resolves separately on its defined object")
                    }
                    Effect::Tap => self.players[seat as usize].battlefield[index]
                        .set_tapped(true, &mut self.events),
                    Effect::Untap => {
                        self.players[seat as usize].battlefield[index].untap(&mut self.events)
                    }
                    Effect::UntapAndCounters(count) => {
                        self.players[seat as usize].battlefield[index].untap(&mut self.events);
                        self.place_stat_counters(
                            pending.activator,
                            seat,
                            id,
                            StatCounter::Plus,
                            count,
                        );
                    }
                    Effect::UntapAttackersExtraCombat => {
                        let stamp = self.next_effect_timestamp();
                        let body = &mut self.players[seat as usize].battlefield[index];
                        body.untap(&mut self.events);
                        body.grant_until_cleanup(TemporaryKeyword::Trample, stamp);
                        body.grant_until_cleanup(TemporaryKeyword::Haste, stamp);
                        body.grant_until_cleanup(TemporaryKeyword::Lifelink, stamp);
                    }
                    Effect::TapOrUntap => {
                        // PlayerControllerAi chooses Tap on either player's permanent.
                        let body = &mut self.players[seat as usize].battlefield[index];
                        body.set_tapped_by_effect(
                            !matches!(selection, super::ResolutionChoice::TapOrUntap(false)),
                            &mut self.events,
                        );
                    }
                    Effect::LoseFlying => {
                        self.player_mut(seat).battlefield[index].flying_removed_at = stamp
                    }
                    Effect::Pump(p, t) => {
                        let body = &mut self.player_mut(seat).battlefield[index];
                        body.until_end_power = body.until_end_power.saturating_add(p);
                        body.until_end_toughness = body.until_end_toughness.saturating_add(t);
                    }
                    Effect::PumpWithKeywords(pump) => {
                        let body = &mut self.player_mut(seat).battlefield[index];
                        pump.apply(body, stamp);
                    }
                    Effect::SwitchPowerToughness => {
                        let body = &mut self.player_mut(seat).battlefield[index];
                        body.switched_power_toughness = !body.switched_power_toughness;
                    }
                }
            }
            self.observe_placed_plus_counters(pending.activator, seat, &placed);
        }
        if matches!(
            pending.effect,
            Effect::Damage(_) | Effect::DamageThenPumpSource { .. }
        ) {
            damage.place(self, true);
        }
        if applied_damage
            && let Effect::DamageThenPumpSource {
                power, toughness, ..
            } = pending.effect
            && let Some(source) = pending.damage.visit().and_then(|visit| visit.find(self))
        {
            self.modify_stats(source, power, toughness);
        }
        if pending.effect == Effect::UntapAttackersExtraCombat {
            self.extra_combats = self.extra_combats.saturating_add(1);
        }
        Ok(())
    }

    /// Make the controller's tap-or-untap decision as the ability resolves.
    pub fn resolve_top_tap_or_untap(&mut self, tapped: bool) -> Result<(), &'static str> {
        let allowed = match self.stack.last() {
            Some(StackItem::BoardAbility(p)) => p.effect == Effect::TapOrUntap,
            Some(StackItem::TargetedPermanents(p)) => p.taps_or_untaps(),
            Some(StackItem::Spell(s)) => s.card.spell.iter().any(|e| {
                matches!(
                    e,
                    super::Effect::TapPermanent {
                        may_untap: true,
                        ..
                    }
                )
            }),
            _ => false,
        };
        if !allowed {
            return Err("expected a tap-or-untap ability");
        }
        self.resolve_top_choices(super::ResolutionChoice::TapOrUntap(tapped), None)
    }
}
