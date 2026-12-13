//! Spells announce all their target groups and allocations before costs are paid.
mod damage_choice;
mod entry;
pub(crate) use damage_choice::{DamageChoice, FightSetup};
pub(super) use entry::{ModeSource, TriggeredModes};

use super::{Card, CastCosts, CastFrom, Destination, Game, Seat, Target};
use crate::game::ability_loss::TemporaryKeyword;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpellChoiceSpec<'a> {
    pub(crate) entry_ability: bool,
    pub modes: Vec<Mode<'a>>,
    pub minimum: usize,
    pub count: usize,
    pub repeat: bool,
    pub(crate) costs: Costs,
    pub(crate) fixed_order: bool,
    pub(crate) damage_choice: Option<DamageChoice>,
}

/// The choice specification of a modal instant or sorcery.
pub type ModalSpell<'a> = SpellChoiceSpec<'a>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Costs {
    None,
    Escalate(super::ManaCost),
    Entwine(super::ManaCost),
    Spree,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Mode<'a> {
    pub description: &'a str,
    pub(crate) cost: Option<super::ManaCost>,
    pub(crate) target: ModeTarget<'a>,
    pub(crate) unique_from_previous: bool,
    pub(crate) condition: EffectCondition<'a>,
    pub(crate) actions: Vec<ModeAction<'a>>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum EffectCondition<'a> {
    #[default]
    Always,
    TargetType(&'a str),
    ControlsPowerAtLeast(u16),
}

impl EffectCondition<'_> {
    fn met(self, game: &Game, seat: Seat, targets: &[(Target, u16)]) -> bool {
        match self {
            Self::Always => true,
            Self::TargetType(kind) => targets.iter().any(|&(target, _)| {
                let Target::Creature { controller, id } = target else {
                    return false;
                };
                game.permanent_by_ref(super::depths::PermanentRef { controller, id })
                    .is_some_and(|b| b.card.has_type(kind))
            }),
            Self::ControlsPowerAtLeast(minimum) => game
                .player(seat)
                .battlefield
                .iter()
                .any(|b| b.power_toughness().is_some_and(|(p, _)| p >= minimum)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ModeTarget<'a> {
    None,
    Player,
    Opponent,
    Spell,
    NoncreatureSpell,
    SpellInGraveyardRange,
    CreatureInGraveyardRange,
    CreatureAtMostX,
    GraveyardCardsUpToX,
    GraveyardRange {
        valid: &'a str,
        minimum: usize,
        maximum: usize,
    },
    OwnCreature,
    AttackingCreature,
    OpposingCreature,
    ColoredCreature {
        own: bool,
        colors: u8,
    },
    OpposingCreatureOrWalker,
    FightPair,
    AnyDamageTarget,
    CreatureRange {
        minimum: usize,
        maximum: usize,
        opposing_only: bool,
    },
    PermanentRange {
        valid: &'a str,
        minimum: usize,
        maximum: usize,
    },
    Permanent,
    Artifact,
    Enchantment,
    Creature {
        minimum_power: u16,
    },
    DivideAmongCreatures {
        total: u16,
        maximum: usize,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ModeAction<'a> {
    Draw(u16),
    MillSelf(u16),
    MillTarget(u16),
    LoseLife(u16),
    GainLife(u16),
    GainTargetLife(u16),
    DrawTarget(u16),
    ScryTargetPaidX,
    TokensForTargetedPlayers(super::TokenEffect<'a>),
    ExileGraveyardTargets,
    ReturnGraveyardTargets,
    ReturnOwnLand,
    LoseTargetLife(u16),
    TutorTop,
    PreventDamage(u16),
    MoveTarget(Destination),
    Airbend,
    Blink(super::blink::Return<'a>),
    Counter(Option<super::counter::CounterFee>),
    TapOpposingCreatures,
    TapOrUntap,
    SetTapped(bool),
    PutAllocatedCounters,
    PutCounters(u16),
    MappedDamage(u16),
    Pump(i16, i16),
    ProtectCreature,
    CountersOnControlledCreatures(u16),
    BasicLandsToHand(u16),
    AdditionalLandPlays(u16),
    DamageOpponents(u16),
    DamageCreatures(u16),
    Destroy { regenerate: bool },
    Fight,
    OpenAttractions(u16),
    RollToVisitAttractions,
    GainTickets(u16),
    TicketSticker(u16, super::stickers::Put),
    DamageFromFirstTarget,
    FightFirstTarget,
    PreventBlocking(u16),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModeChoice {
    pub index: usize,
    /// An undivided target has an allocation of one. Untargeted modes have no entries.
    pub targets: Vec<(Target, u16)>,
}
impl ModeChoice {
    pub fn untargeted(index: usize) -> Self {
        Self {
            index,
            targets: Vec::new(),
        }
    }
    pub fn targeted(index: usize, target: Target) -> Self {
        Self {
            index,
            targets: vec![(target, 1)],
        }
    }
}

impl ModeTarget<'_> {
    fn permits(
        self,
        game: &Game,
        seat: Seat,
        colors: u8,
        target: Target,
        ability: bool,
        x: u16,
    ) -> bool {
        if self == Self::AnyDamageTarget {
            return (ability || !game.protected_from_spell(target, colors))
                && game.damage_target_legal(seat, target, colors);
        }
        match target {
            Target::Player(p) => {
                (self == Self::Player || self == Self::Opponent && !game.allied(seat, p))
                    && game.player_result(p) == Some(super::PlayerResult::Playing)
                    && !game.player(p).protected_until_next_turn
            }
            Target::Spell(id) => game.spell(id).is_some_and(|s| match self {
                Self::Spell => true,
                Self::NoncreatureSpell => !s.card.has_type("Creature"),
                Self::SpellInGraveyardRange => {
                    let mv = s.card.printed_mana_value()
                        + u32::from(s.card.x_paid) * u32::from(s.card.cost.x_symbols);
                    u64::from(mv) <= game.player(s.caster).graveyard.len() as u64
                }
                _ => false,
            }),
            Target::Graveyard {
                owner,
                first,
                second: None,
            } => {
                game.player_result(owner) == Some(super::PlayerResult::Playing)
                    && game
                        .player(owner)
                        .graveyard
                        .iter()
                        .find(|c| c.graveyard_id == Some(first))
                        .is_some_and(|card| match self {
                            Self::GraveyardCardsUpToX => true,
                            Self::GraveyardRange { valid, .. } => {
                                super::validity::zone_card_matches_in_game(
                                    game, card, valid, owner, seat, None,
                                )
                            }
                            _ => false,
                        })
            }
            Target::Creature { controller, id } => {
                if game.player_result(controller) != Some(super::PlayerResult::Playing) {
                    return false;
                }
                let Some(body) = game
                    .player(controller)
                    .battlefield
                    .iter()
                    .find(|b| b.id == id)
                else {
                    return false;
                };
                if !ability && body.protected_from_colored_spell(colors)
                    || body.has_shroud()
                    || !game.allied(controller, seat) && body.has_hexproof()
                    || body.keywords().protected_from(colors)
                {
                    return false;
                }
                match self {
                    Self::PermanentRange { valid, .. } => {
                        super::validity::battlefield_matches_in_game(
                            game, body, valid, controller, seat, None,
                        )
                    }
                    Self::Permanent => true,
                    Self::Artifact => body.card.has_type("Artifact"),
                    Self::Enchantment => body.card.has_type("Enchantment"),
                    Self::AttackingCreature => {
                        body.power_toughness().is_some() && body.is_attacking()
                    }
                    Self::OwnCreature => controller == seat && body.power_toughness().is_some(),
                    Self::ColoredCreature { own, colors } => {
                        (controller == seat) == own
                            && body.card.colors & colors != 0
                            && body.power_toughness().is_some()
                    }
                    Self::OpposingCreature => {
                        controller != seat && body.power_toughness().is_some()
                    }
                    Self::OpposingCreatureOrWalker => {
                        controller != seat
                            && (body.power_toughness().is_some() || body.is_planeswalker())
                    }
                    Self::CreatureInGraveyardRange => {
                        body.power_toughness().is_some()
                            && u64::from(body.card.printed_mana_value())
                                <= game.player(controller).graveyard.len() as u64
                    }
                    Self::CreatureAtMostX => {
                        body.power_toughness().is_some()
                            && body.card.printed_mana_value() <= u32::from(x)
                    }
                    Self::Creature { minimum_power } => body
                        .power_toughness()
                        .is_some_and(|(p, _)| p >= minimum_power),
                    Self::CreatureRange { opposing_only, .. } => {
                        (!opposing_only || controller != seat) && body.power_toughness().is_some()
                    }
                    Self::DivideAmongCreatures { .. } => body.power_toughness().is_some(),
                    _ => false,
                }
            }
            _ => false,
        }
    }
    fn slot(self, index: usize) -> Self {
        match (self, index) {
            (Self::FightPair, 0) => Self::OwnCreature,
            (Self::FightPair, _) => Self::OpposingCreature,
            _ => self,
        }
    }
    pub(super) fn permits_copy_target(
        self,
        index: usize,
        game: &Game,
        seat: Seat,
        colors: u8,
        target: Target,
        x: u16,
    ) -> bool {
        self.slot(index)
            .permits(game, seat, colors, target, false, x)
    }
    fn valid_choice(
        self,
        game: &Game,
        seat: Seat,
        colors: u8,
        targets: &[(Target, u16)],
        ability: bool,
        x: u16,
    ) -> bool {
        if targets.iter().enumerate().any(|(i, &(t, n))| {
            n == 0
                || !self.slot(i).permits(game, seat, colors, t, ability, x)
                || targets[..i].iter().any(|&(other, _)| other == t)
        }) {
            return false;
        }
        match self {
            Self::None => targets.is_empty(),
            Self::CreatureRange {
                minimum, maximum, ..
            }
            | Self::PermanentRange {
                minimum, maximum, ..
            }
            | Self::GraveyardRange {
                minimum, maximum, ..
            } => {
                (minimum..=maximum).contains(&targets.len()) && targets.iter().all(|&(_, n)| n == 1)
            }
            Self::FightPair => targets.len() == 2 && targets.iter().all(|&(_, n)| n == 1),
            Self::GraveyardCardsUpToX => {
                targets.len() <= usize::from(x) && targets.iter().all(|&(_, n)| n == 1)
            }
            Self::DivideAmongCreatures { total, maximum } => {
                !targets.is_empty()
                    && targets.len() <= maximum
                    && targets.iter().map(|&(_, n)| u32::from(n)).sum::<u32>() == u32::from(total)
            }
            _ => targets.len() == 1 && targets[0].1 == 1,
        }
    }
}

impl SpellChoiceSpec<'_> {
    fn recovery_clause(&self) -> Option<(ModeTarget<'_>, usize, usize)> {
        let [clause] = self.modes.as_slice() else {
            return None;
        };
        let target @ ModeTarget::GraveyardRange {
            minimum, maximum, ..
        } = clause.target
        else {
            return None;
        };
        (self.fixed_order && clause.actions == [ModeAction::ReturnGraveyardTargets])
            .then_some((target, minimum, maximum))
    }

    pub(crate) fn prefers_ranked_group(&self) -> bool {
        self.has_destruction_clause() || self.recovery_clause().is_some()
    }

    pub(crate) fn preferred_ranked_group(
        &self,
        game: &Game,
        seat: Seat,
        card: &Card,
        x: u16,
    ) -> Option<ModeChoice> {
        if let Some((rule, minimum, maximum)) = self.recovery_clause() {
            let source_visit = if card.owner.unwrap_or(seat) == seat {
                card.graveyard_id
            } else {
                None
            };
            let targets = Self::ranked_graveyard_returns(game, seat, rule, source_visit);
            return (targets.len() >= minimum.max(1)).then(|| ModeChoice {
                index: 0,
                targets: targets
                    .into_iter()
                    .take(maximum)
                    .map(|target| (target, 1))
                    .collect(),
            });
        }
        self.preferred_destruction(game, seat, card, x)
    }

    fn destruction_clause(&self) -> Option<(ModeTarget<'_>, bool)> {
        let [clause] = self.modes.as_slice() else {
            return None;
        };
        let [ModeAction::Destroy { regenerate }] = clause.actions.as_slice() else {
            return None;
        };
        (self.fixed_order && matches!(clause.target, ModeTarget::PermanentRange { .. }))
            .then_some((clause.target, *regenerate))
    }

    pub(crate) fn has_destruction_clause(&self) -> bool {
        self.destruction_clause().is_some()
    }

    fn preferred_destruction(
        &self,
        game: &Game,
        seat: Seat,
        card: &Card,
        x: u16,
    ) -> Option<ModeChoice> {
        let (
            rule @ ModeTarget::PermanentRange {
                minimum, maximum, ..
            },
            regenerate,
        ) = self.destruction_clause()?
        else {
            return None;
        };
        let mut candidates: Vec<_> = game
            .opponents(seat)
            .flat_map(|controller| {
                game.player(controller)
                    .battlefield
                    .iter()
                    .filter_map(move |body| {
                        let target = Target::Creature {
                            controller,
                            id: body.id,
                        };
                        (!body.has_indestructible()
                            && body.shield_counters == 0
                            && (!regenerate || body.regeneration_shields() == 0)
                            && rule.permits(game, seat, card.colors, target, false, x)
                            && !game.protected_from_spell_quality(target, card, x))
                        .then(|| (crate::state_evaluator::sacrifice_value(body), target))
                    })
            })
            .collect();
        if candidates.len() < minimum.max(1) {
            return None;
        }
        candidates.sort_by_key(|&(value, _)| std::cmp::Reverse(value));
        Some(ModeChoice {
            index: 0,
            targets: candidates
                .into_iter()
                .take(maximum)
                .map(|(_, target)| (target, 1))
                .collect(),
        })
    }

    pub(crate) fn extra_cost(&self, choices: &[ModeChoice]) -> Option<super::ManaCost> {
        match self.costs {
            Costs::None => Some(super::ManaCost::ZERO),
            Costs::Entwine(fee) => Some(if choices.len() == self.modes.len() {
                fee
            } else {
                super::ManaCost::ZERO
            }),
            Costs::Escalate(fee) => {
                fee.multiplied(choices.len().saturating_sub(1).try_into().ok()?)
            }
            Costs::Spree => choices
                .iter()
                .try_fold(super::ManaCost::ZERO, |cost, choice| {
                    cost.combined(self.modes.get(choice.index)?.cost?)
                }),
        }
    }
    /// Printed damage dealt to each recipient of this target clause.
    pub fn damage_per_target(&self, index: usize) -> Option<u16> {
        match self.modes.get(index)?.actions.as_slice() {
            [ModeAction::MappedDamage(amount)] => Some(*amount),
            _ => None,
        }
    }
    pub(super) fn valid_choices(
        &self,
        game: &Game,
        seat: Seat,
        colors: u8,
        choices: &[ModeChoice],
        x: u16,
    ) -> bool {
        self.permits_count(choices.len())
            && choices.iter().enumerate().all(|(i, c)| {
                self.modes.get(c.index).is_some_and(|m| {
                    m.target
                        .valid_choice(game, seat, colors, &c.targets, self.entry_ability, x)
                }) && self.compatible(c, &choices[..i])
                    && (self.repeat || !choices[..i].iter().any(|prior| prior.index == c.index))
            })
    }
    fn permits_count(&self, count: usize) -> bool {
        (self.minimum..=self.count).contains(&count)
            && (!matches!(self.costs, Costs::Entwine(_)) || count == 1 || count == self.modes.len())
    }

    fn compatible(&self, c: &ModeChoice, previous: &[ModeChoice]) -> bool {
        (!self.fixed_order || c.index == previous.len())
            && (!self.modes[c.index].unique_from_previous
                || !previous
                    .iter()
                    .flat_map(|p| &p.targets)
                    .any(|(old, _)| c.targets.iter().any(|(t, _)| t == old)))
    }

    fn candidates<'g>(game: &'g Game, seat: Seat) -> impl Iterator<Item = Target> + 'g {
        let seats = || {
            game.playing_seats()
                .filter(move |&s| s != seat)
                .chain(std::iter::once(seat))
        };
        seats()
            .map(Target::Player)
            .chain(game.stack_targets().rev().map(|(_, t)| t))
            .chain(seats().flat_map(|controller| {
                game.player(controller)
                    .battlefield
                    .iter()
                    .map(move |b| Target::Creature {
                        controller,
                        id: b.id,
                    })
            }))
    }

    fn graveyard_candidates<'g>(game: &'g Game) -> impl Iterator<Item = Target> + 'g {
        game.playing_seats().flat_map(|owner| {
            game.player(owner).graveyard.iter().filter_map(move |card| {
                Some(
                    super::cauldron::GraveyardCard {
                        owner,
                        id: card.graveyard_id?,
                    }
                    .target(),
                )
            })
        })
    }

    fn ranked_graveyard_returns(
        game: &Game,
        seat: Seat,
        rule: ModeTarget<'_>,
        source_visit: Option<u64>,
    ) -> Vec<Target> {
        let ModeTarget::GraveyardRange { valid, .. } = rule else {
            return Vec::new();
        };
        let mut candidates: Vec<_> = game
            .player(seat)
            .graveyard
            .iter()
            .filter_map(|card| {
                let id = card.graveyard_id?;
                (Some(id) != source_visit
                    && super::validity::zone_card_matches_in_game(
                        game, card, valid, seat, seat, None,
                    ))
                .then(|| {
                    (
                        crate::state_evaluator::deploy_value(card),
                        super::cauldron::GraveyardCard { owner: seat, id }.target(),
                    )
                })
            })
            .collect();
        candidates.sort_by_key(|&(value, _)| std::cmp::Reverse(value));
        candidates.into_iter().map(|(_, target)| target).collect()
    }

    fn mode_choices(&self, game: &Game, seat: Seat, colors: u8, x: u16) -> Vec<Vec<ModeChoice>> {
        let candidates: Vec<_> = Self::candidates(game, seat).collect();
        self.modes
            .iter()
            .enumerate()
            .map(|(index, mode)| {
                if mode.target == ModeTarget::None {
                    return vec![ModeChoice::untargeted(index)];
                }
                if mode.target == ModeTarget::GraveyardCardsUpToX {
                    return Self::graveyard_mode_choices(game, seat, index, x);
                }
                if let ModeTarget::GraveyardRange {
                    minimum, maximum, ..
                } = mode.target
                {
                    let targets = Self::ranked_graveyard_returns(game, seat, mode.target, None);
                    return (minimum..=maximum.min(targets.len()))
                        .rev()
                        .map(|count| ModeChoice {
                            index,
                            targets: targets[..count].iter().map(|&target| (target, 1)).collect(),
                        })
                        .collect();
                }
                let targets: Vec<_> = candidates
                    .iter()
                    .copied()
                    .filter(|&t| {
                        mode.target
                            .slot(0)
                            .permits(game, seat, colors, t, self.entry_ability, x)
                    })
                    .collect();
                if mode.target == ModeTarget::FightPair {
                    let mut pairs = Vec::new();
                    for &other in candidates.iter().filter(|&&t| {
                        ModeTarget::OpposingCreature.permits(
                            game,
                            seat,
                            colors,
                            t,
                            self.entry_ability,
                            x,
                        )
                    }) {
                        for &mine in &targets {
                            pairs.push(ModeChoice {
                                index,
                                targets: vec![(mine, 1), (other, 1)],
                            });
                        }
                    }
                    pairs
                } else if let ModeTarget::DivideAmongCreatures { total, maximum } = mode.target {
                    let mut out = Vec::new();
                    allocations(index, &targets, total, maximum, &mut Vec::new(), &mut out);
                    out
                } else {
                    targets
                        .into_iter()
                        .map(|t| ModeChoice::targeted(index, t))
                        .collect()
                }
            })
            .collect()
    }
    fn graveyard_mode_choices(game: &Game, seat: Seat, index: usize, x: u16) -> Vec<ModeChoice> {
        let mut choices = vec![ModeChoice::untargeted(index)];
        if x == 0 {
            return choices;
        }
        let mut opposing: Vec<_> = game
            .opponents(seat)
            .flat_map(|owner| {
                game.player(owner).graveyard.iter().filter_map(move |card| {
                    let first = card.graveyard_id?;
                    let target = Target::Graveyard {
                        owner,
                        first,
                        second: None,
                    };
                    Some((crate::state_evaluator::deploy_value(card), target))
                })
            })
            .collect();
        opposing.sort_by_key(|(value, _)| std::cmp::Reverse(*value));
        // The AI considers stronger opposing cards first without enumerating every
        // subset of a large graveyard. Announced human choices use full validation.
        let mut best = Vec::new();
        for (_, target) in opposing.into_iter().take(usize::from(x)) {
            best.push((target, 1));
            choices.push(ModeChoice {
                index,
                targets: best.clone(),
            });
        }
        // Prefer useful targets when the position score ties with exiling fewer cards.
        choices.reverse();
        choices
    }
    pub(super) fn has_worthwhile_targets(&self, game: &Game, seat: Seat, card: &Card) -> bool {
        if self.prefers_ranked_group() {
            return self
                .preferred_ranked_group(game, seat, card, card.x_paid)
                .is_some();
        }
        let Some(policy) = self.damage_choice else {
            return true;
        };
        let mut found = false;
        self.visit_choices(game, seat, card.colors, 0, |choices| {
            found = policy.worthwhile(game, seat, card, choices);
            !found
        });
        found
    }

    pub(super) fn playable(&self, game: &Game, seat: Seat, colors: u8, x: u16) -> bool {
        if self.fixed_order {
            let mut found = false;
            self.visit_choices(game, seat, colors, x, |_| {
                found = true;
                false
            });
            return found;
        }
        if self.minimum == 0 {
            return true;
        }
        let needed = if self.repeat { 1 } else { self.minimum };
        self.modes
            .iter()
            .filter(|mode| {
                if let ModeTarget::GraveyardRange { minimum, .. } = mode.target {
                    return minimum == 0
                        || Self::graveyard_candidates(game)
                            .filter(|&t| {
                                mode.target
                                    .permits(game, seat, colors, t, self.entry_ability, x)
                            })
                            .take(minimum)
                            .count()
                            == minimum;
                }
                let has = |target: ModeTarget<'_>| {
                    Self::candidates(game, seat)
                        .any(|t| target.permits(game, seat, colors, t, self.entry_ability, x))
                };
                matches!(
                    mode.target,
                    ModeTarget::None | ModeTarget::GraveyardCardsUpToX
                ) || (has(mode.target.slot(0))
                    && (mode.target != ModeTarget::FightPair || has(ModeTarget::OpposingCreature)))
            })
            .nth(needed - 1)
            .is_some()
    }
    pub(crate) fn visit_choices(
        &self,
        game: &Game,
        seat: Seat,
        colors: u8,
        x: u16,
        mut visit: impl FnMut(&[ModeChoice]) -> bool,
    ) {
        if self.fixed_order {
            let candidates: Vec<_> = Self::candidates(game, seat).collect();
            let groups: Vec<_> = self
                .modes
                .iter()
                .map(|clause| {
                    let allowed = |&t: &Target| {
                        clause
                            .target
                            .permits(game, seat, colors, t, self.entry_ability, x)
                    };
                    let legal: Vec<_> =
                        if matches!(clause.target, ModeTarget::GraveyardRange { .. }) {
                            Self::graveyard_candidates(game).filter(allowed).collect()
                        } else {
                            candidates.iter().copied().filter(allowed).collect()
                        };
                    let (minimum, maximum) = match clause.target {
                        ModeTarget::CreatureRange {
                            minimum, maximum, ..
                        }
                        | ModeTarget::PermanentRange {
                            minimum, maximum, ..
                        }
                        | ModeTarget::GraveyardRange {
                            minimum, maximum, ..
                        } => (minimum, maximum),
                        _ => (1, 1),
                    };
                    TargetOptions {
                        candidates: legal,
                        minimum,
                        maximum,
                        unique: clause.unique_from_previous,
                    }
                })
                .collect();
            Self::visit_fixed(&groups, &mut Vec::new(), &mut visit);
            return;
        }
        let options = self.mode_choices(game, seat, colors, x);
        fn sequences(
            repeat: bool,
            choices: &[Vec<ModeChoice>],
            start: usize,
            left: usize,
            sequence: &mut Vec<ModeChoice>,
            visit: &mut impl FnMut(&[ModeChoice]) -> bool,
        ) -> bool {
            if left == 0 {
                return visit(sequence);
            }
            for (i, options) in choices.iter().enumerate().skip(start) {
                for c in options {
                    sequence.push(c.clone());
                    let keep = sequences(
                        repeat,
                        choices,
                        i + usize::from(!repeat),
                        left - 1,
                        sequence,
                        visit,
                    );
                    sequence.pop();
                    if !keep {
                        return false;
                    }
                }
            }
            true
        }
        let mut current = Vec::new();
        for count in self.minimum..=self.count {
            if !self.permits_count(count) {
                continue;
            }
            if !sequences(self.repeat, &options, 0, count, &mut current, &mut visit) {
                break;
            }
        }
    }
    fn visit_fixed(
        groups: &[TargetOptions],
        sequence: &mut Vec<ModeChoice>,
        visit: &mut impl FnMut(&[ModeChoice]) -> bool,
    ) -> bool {
        let Some((group, rest)) = groups.split_first() else {
            return visit(sequence);
        };
        let legal: Vec<_> = group
            .candidates
            .iter()
            .copied()
            .filter(|t| {
                !group.unique
                    || !sequence
                        .iter()
                        .flat_map(|c| &c.targets)
                        .any(|(prior, _)| prior == t)
            })
            .collect();
        for count in group.minimum..=group.maximum.min(legal.len()) {
            let keep_going = visit_sets(
                &legal,
                count,
                &mut Vec::with_capacity(count),
                &mut |targets| {
                    sequence.push(ModeChoice {
                        index: sequence.len(),
                        targets: targets.to_vec(),
                    });
                    let keep = Self::visit_fixed(rest, sequence, visit);
                    sequence.pop();
                    keep
                },
            );
            if !keep_going {
                return false;
            }
        }
        true
    }
}

struct TargetOptions {
    candidates: Vec<Target>,
    minimum: usize,
    maximum: usize,
    unique: bool,
}

// Select each unordered subset once. The visitor can stop without constructing later choices.
fn visit_sets(
    candidates: &[Target],
    count: usize,
    chosen: &mut Vec<(Target, u16)>,
    visit: &mut impl FnMut(&[(Target, u16)]) -> bool,
) -> bool {
    if count == 0 {
        return visit(chosen);
    }
    for (i, &t) in candidates
        .iter()
        .enumerate()
        .take(candidates.len().saturating_sub(count - 1))
    {
        chosen.push((t, 1));
        let keep = visit_sets(&candidates[i + 1..], count - 1, chosen, visit);
        chosen.pop();
        if !keep {
            return false;
        }
    }
    true
}
fn allocations(
    index: usize,
    candidates: &[Target],
    remaining: u16,
    slots: usize,
    chosen: &mut Vec<(Target, u16)>,
    out: &mut Vec<ModeChoice>,
) {
    if remaining == 0 {
        out.push(ModeChoice {
            index,
            targets: chosen.clone(),
        });
        return;
    }
    if slots == 0 {
        return;
    }
    for (i, &t) in candidates.iter().enumerate() {
        let minimum = if slots == 1 { remaining } else { 1 };
        for n in minimum..=remaining {
            chosen.push((t, n));
            allocations(
                index,
                &candidates[i + 1..],
                remaining - n,
                slots - 1,
                chosen,
                out,
            );
            chosen.pop();
        }
    }
}

/// The number of targets and printed stat changes of one targeted pump effect.
pub(crate) struct CombatPump {
    pub minimum: usize,
    pub maximum: usize,
    pub power: i32,
    pub toughness: i32,
}

impl Card<'_> {
    pub(crate) fn combat_pump(&self) -> Option<CombatPump> {
        if let [super::Effect::PumpCreature(p, t)] = *self.spell {
            return Some(CombatPump {
                minimum: 1,
                maximum: 1,
                power: p,
                toughness: t,
            });
        }
        let [clause] = self.target_clauses.as_ref()?.modes.as_slice() else {
            return None;
        };
        let [ModeAction::Pump(p, t)] = *clause.actions.as_slice() else {
            return None;
        };
        let (minimum, maximum) = match clause.target {
            ModeTarget::CreatureRange {
                minimum, maximum, ..
            } => (minimum, maximum),
            ModeTarget::Creature { minimum_power: 0 } => (1, 1),
            _ => return None,
        };
        Some(CombatPump {
            minimum,
            maximum,
            power: i32::from(p),
            toughness: i32::from(t),
        })
    }

    pub(crate) fn instant_combat_pump(&self) -> bool {
        self.has_type("Instant")
            && self.combat_pump().is_some_and(|p| {
                p.power >= 0 && p.toughness >= 0 && (p.power > 0 || p.toughness > 0)
            })
    }
}

impl<'a> Game<'a> {
    /// Choose a land after a modal spell has performed its preceding actions, including milling.
    pub fn resolve_modal_returning_land(
        &mut self,
        choose: impl Fn(&[&Card]) -> Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(super::StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a modal spell returning a land");
        };
        if !spell.card.choice_spec().is_some_and(|spec| {
            spell.modes.iter().any(|mode| {
                spec.modes[mode.index]
                    .actions
                    .contains(&ModeAction::ReturnOwnLand)
            })
        }) {
            return Err("expected a modal spell returning a land");
        }
        let mut trial = self.clone();
        trial.resolve_top_choices(super::ResolutionChoice::ModalGraveyardLand(&choose), None)?;
        self.commit_game_copy(trial);
        Ok(())
    }

    fn return_modal_graveyard_land(
        &mut self,
        caster: Seat,
        selection: super::ResolutionChoice,
    ) -> Result<(), &'static str> {
        let lands: Vec<_> = self
            .player(caster)
            .graveyard
            .iter()
            .enumerate()
            .filter(|(_, card)| card.is_land())
            .collect();
        if lands.is_empty() {
            return Ok(());
        }
        let index = if let super::ResolutionChoice::ModalGraveyardLand(choose) = selection {
            let cards = lands.iter().map(|(_, card)| *card).collect::<Vec<_>>();
            choose(&cards)
                .and_then(|index| lands.get(index))
                .map(|&(index, _)| index)
                .ok_or("choose a land from the graveyard")?
        } else {
            lands
                .into_iter()
                .max_by_key(|(_, card)| crate::state_evaluator::deploy_value(card))
                .unwrap()
                .0
        };
        let card = self.player_mut(caster).graveyard.remove(index);
        self.move_public_graveyard_card(caster, card, Destination::Hand);
        Ok(())
    }

    /// One tap (true) or untap (false) choice for each printed target clause, in card order.
    pub fn resolve_tap_or_untap_clauses(&mut self, tapped: &[bool]) -> Result<(), &'static str> {
        let Some(super::StackItem::Spell(s)) = self.stack.last() else {
            return Err("expected a spell with tap-or-untap clauses");
        };
        let spec = s
            .card
            .target_clauses
            .as_ref()
            .filter(|spec| {
                spec.modes
                    .iter()
                    .all(|mode| mode.actions == [ModeAction::TapOrUntap])
            })
            .ok_or("expected a spell with tap-or-untap clauses")?;
        if tapped.len() != spec.modes.len() {
            return Err("choose tap or untap for each clause");
        }
        self.resolve_top_choices(super::ResolutionChoice::TapOrUntapClauses(tapped), None)
    }
    pub fn cast_target_clauses(
        &mut self,
        seat: Seat,
        source: CastFrom,
        groups: &[&[Target]],
    ) -> Result<(), &'static str> {
        self.cast_target_clauses_with_costs(seat, source, groups, CastCosts::default())
    }

    /// Announce the same ordered target clauses when paying a printed alternative cost.
    pub fn cast_target_clauses_paying_alternative(
        &mut self,
        seat: Seat,
        source: CastFrom,
        groups: &[&[Target]],
        cost: usize,
        ids: &[u64],
    ) -> Result<(), &'static str> {
        self.cast_target_clauses_with_costs(
            seat,
            source,
            groups,
            CastCosts {
                mana: super::SpellMana::Alternative(cost),
                alternative_objects: Some(ids),
                ..Default::default()
            },
        )
    }

    fn cast_target_clauses_with_costs(
        &mut self,
        seat: Seat,
        source: CastFrom,
        groups: &[&[Target]],
        costs: CastCosts,
    ) -> Result<(), &'static str> {
        if source
            .card_in(self, seat)
            .is_none_or(|c| c.target_clauses.is_none())
        {
            return Err("spell has no target clauses");
        }
        let choices: Vec<_> = groups
            .iter()
            .enumerate()
            .map(|(index, targets)| ModeChoice {
                index,
                targets: targets.iter().map(|&t| (t, 1)).collect(),
            })
            .collect();
        self.commit_cast(
            seat,
            source,
            Target::None,
            CastCosts {
                modes: Some(&choices),
                ..costs
            },
            |_, _| {},
        )
    }

    pub fn cast_modal(
        &mut self,
        seat: Seat,
        source: CastFrom,
        choices: &[ModeChoice],
    ) -> Result<(), &'static str> {
        self.cast_modal_x(seat, source, choices, 0)
    }

    /// Announce modes, targets and the value of X before paying for the spell.
    pub fn cast_modal_x(
        &mut self,
        seat: Seat,
        source: CastFrom,
        choices: &[ModeChoice],
        x: u16,
    ) -> Result<(), &'static str> {
        if source.card_in(self, seat).is_none_or(|c| c.modal.is_none()) {
            return Err("spell has no modes");
        }
        self.cast_announced_at_x(seat, source, choices, x)
    }

    /// Evaluate a spell's modes and targets. Additional mode costs must fit the
    /// caster's mana budget alongside the printed cost.
    pub fn choose_hand_modes(&self, seat: Seat, index: usize) -> Option<Vec<ModeChoice>> {
        let card = self.player(seat).hand.get(index)?;
        let spec = card.choice_spec()?;
        if !spec.has_worthwhile_targets(self, seat, card) {
            return None;
        }
        if spec.costs != Costs::None || card.cost.x_symbols != 0 || spec.prefers_ranked_group() {
            let source = CastFrom::Hand(index);
            let x = self.ai_x_for(seat, source, Target::None);
            self.best_modes(
                seat,
                source,
                card,
                CastCosts {
                    x,
                    ..Default::default()
                },
            )
        } else {
            self.select_modes(seat, card, 0, |g, choices| {
                g.put_hand_spell_on_stack(seat, index, Target::None, Some(choices))
            })
        }
    }

    /// Select basic lands by depth from the top of the library when the search begins.
    pub fn resolve_basic_lands_to_hand(&mut self, depths: &[usize]) -> Result<(), &'static str> {
        if matches!(self.stack.last(), Some(super::StackItem::UndercityRoom(room))
            if room.room == super::initiative::Room::SecretEntrance)
        {
            let mut next = self.clone();
            next.resolve_top_choices(super::ResolutionChoice::BasicLands(&[depths]), None)?;
            self.commit_game_copy(next);
            return Ok(());
        }
        self.resolve_basic_land_searches(&[depths])
    }

    /// Supply one selection for each search in the announced modes, in resolution order.
    pub fn resolve_basic_land_searches(
        &mut self,
        selections: &[&[usize]],
    ) -> Result<(), &'static str> {
        let Some(super::StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a modal land search");
        };
        let spec = spell
            .card
            .modal
            .as_ref()
            .ok_or("expected a modal land search")?;
        let searches = spell
            .modes
            .iter()
            .flat_map(|m| &spec.modes[m.index].actions)
            .filter(|a| matches!(a, ModeAction::BasicLandsToHand(_)))
            .count();
        if searches == 0 || selections.len() != searches {
            return Err("expected one selection per announced basic land search");
        }
        // A preceding mode can draw or shuffle. Validate each choice against the library
        // at that point, and let the caller retry the whole spell if any choice is invalid.
        let mut resolved = self.clone();
        resolved.resolve_top_choices(super::ResolutionChoice::BasicLands(selections), None)?;
        *self = resolved;
        Ok(())
    }

    pub(crate) fn cast_ai_announced(
        &mut self,
        seat: Seat,
        source: CastFrom,
        choices: &[ModeChoice],
    ) -> Result<(), &'static str> {
        self.cast_announced_at_x(
            seat,
            source,
            choices,
            self.ai_x_for(seat, source, Target::None),
        )
    }

    fn cast_announced_at_x(
        &mut self,
        seat: Seat,
        source: CastFrom,
        choices: &[ModeChoice],
        x: u16,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            Target::None,
            CastCosts {
                modes: Some(choices),
                x,
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub(super) fn best_modes(
        &self,
        seat: Seat,
        source: CastFrom,
        card: &Card,
        costs: CastCosts,
    ) -> Option<Vec<ModeChoice>> {
        if let Some(choice) = card
            .choice_spec()?
            .preferred_ranked_group(self, seat, card, costs.x)
        {
            let choices = vec![choice];
            self.payment_for_cast(
                seat,
                source,
                Target::None,
                CastCosts {
                    modes: Some(&choices),
                    ..costs
                },
            )
            .ok()?;
            return Some(choices);
        }
        self.select_modes(seat, card, costs.x, |g, choices| {
            g.commit_cast(
                seat,
                source,
                Target::None,
                CastCosts {
                    modes: Some(choices),
                    ..costs
                },
                |_, _| {},
            )
        })
    }
    pub(super) fn select_modes(
        &self,
        seat: Seat,
        card: &Card,
        x: u16,
        mut cast: impl FnMut(&mut Game<'a>, &[ModeChoice]) -> Result<(), &'static str>,
    ) -> Option<Vec<ModeChoice>> {
        let modal = card.choice_spec()?;
        let mut best = None;
        let mut best_score = (false, i64::MIN);
        modal.visit_choices(self, seat, card.colors, x, |choices| {
            if crate::ai_timeout::check().is_err() {
                return false;
            }
            let worthwhile = modal
                .damage_choice
                .is_none_or(|policy| policy.worthwhile(self, seat, card, choices));
            if let Ok(mut after) = self.simulate_play(true, |g| cast(g, choices)) {
                if modal.modes.iter().any(|m| {
                    m.actions
                        .iter()
                        .any(|a| matches!(a, ModeAction::AdditionalLandPlays(_)))
                }) && after.active == seat
                {
                    while after.can_play_land() {
                        let Some(i) = crate::land_planner::for_game(&after, seat, true) else {
                            break;
                        };
                        if after.play_land(i).is_err() || after.resolve_stack().is_err() {
                            break;
                        }
                    }
                }
                let value = (
                    worthwhile,
                    crate::state_evaluator::game_position(&after, seat).strategic,
                );
                if value > best_score {
                    best_score = value;
                    best = Some(choices.to_vec());
                }
            }
            true
        });
        best
    }
    pub(super) fn resolve_modes(
        &mut self,
        caster: Seat,
        spec: &SpellChoiceSpec<'a>,
        source: ModeSource<'a>,
        choices: &[ModeChoice],
        selection: super::ResolutionChoice,
    ) -> Result<bool, &'static str> {
        let damage = source.damage.at_resolution(self);
        let fee_choice = if let super::ResolutionChoice::PayCounterFee(pay) = selection {
            Some(pay)
        } else {
            None
        };
        // The legality of each target is checked once, before the first mode resolves.
        let legal: Vec<_> = choices
            .iter()
            .map(|choice| {
                choice
                    .targets
                    .iter()
                    .copied()
                    .enumerate()
                    .filter_map(|(i, (t, n))| {
                        (!self.protected_against(t, damage.protection_source)
                            && spec.modes[choice.index].target.slot(i).permits(
                                self,
                                caster,
                                damage.colors,
                                t,
                                spec.entry_ability,
                                source.x,
                            ))
                        .then_some((t, n))
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        if choices.iter().any(|c| !c.targets.is_empty()) && legal.iter().all(Vec::is_empty) {
            return Ok(false);
        }
        let selections = match selection {
            super::ResolutionChoice::BasicLands(choices) => choices,
            _ => &[],
        };
        let mut searches = selections.iter().copied();
        let mut library = match selection {
            super::ResolutionChoice::Library(choices) => Some(choices.iter()),
            _ => None,
        };
        let mut damage_counters = super::damage::DamageCounters::default();
        let first = legal
            .first()
            .and_then(|group| group.first())
            .map(|&(target, _)| target);
        for (choice, targets) in choices.iter().zip(&legal) {
            let mode = &spec.modes[choice.index];
            if !mode.condition.met(self, caster, targets) {
                continue;
            }
            for action in &mode.actions {
                match *action {
                    ModeAction::TutorTop => {
                        let choice = match selection {
                            super::ResolutionChoice::LibraryTutor(depths, hand) => {
                                Some((depths, hand))
                            }
                            _ => None,
                        };
                        self.library_tutor(
                            caster,
                            super::LibraryTutor::ONE_TO_TOP,
                            source.name,
                            choice,
                        );
                    }
                    ModeAction::DrawTarget(n) | ModeAction::LoseTargetLife(n) => {
                        for &(target, _) in targets {
                            if let Target::Player(seat) = target {
                                if matches!(action, ModeAction::DrawTarget(_)) {
                                    self.draw_cards(seat, n);
                                } else {
                                    self.change_life_from_ability(seat, -i32::from(n), caster);
                                }
                            }
                        }
                    }
                    ModeAction::ScryTargetPaidX => {
                        if let Some(&(Target::Player(seat), _)) = targets.first()
                            && source.x > 0
                        {
                            let chosen = library.as_mut().and_then(Iterator::next);
                            self.select_library(
                                seat,
                                super::LibrarySelection::Scry(source.x),
                                chosen,
                            )?;
                        }
                    }
                    ModeAction::TokensForTargetedPlayers(effect) => {
                        // Forge's TokenOwner$ TargetedPlayer uses the root spell's
                        // surviving player targets, even across different modes.
                        let players: Vec<_> = self
                            .seat_order_from(self.active)
                            .filter(|&seat| {
                                legal
                                    .iter()
                                    .flatten()
                                    .any(|&(target, _)| target == Target::Player(seat))
                            })
                            .collect();
                        for seat in players {
                            self.make_tokens(seat, source.edition, effect, source.x)?;
                        }
                    }
                    ModeAction::ExileGraveyardTargets => {
                        for &(target, _) in targets {
                            self.exile_target_in_graveyard(target);
                        }
                    }
                    ModeAction::ReturnGraveyardTargets => {
                        for &(target, _) in targets {
                            let Some(target) = super::cauldron::GraveyardCard::from_target(target)
                            else {
                                continue;
                            };
                            let yard = &mut self.player_mut(target.owner).graveyard;
                            if let Some(index) = yard
                                .iter()
                                .position(|card| card.graveyard_id == Some(target.id))
                            {
                                let card = yard.remove(index);
                                self.move_public_graveyard_card(
                                    target.owner,
                                    card,
                                    Destination::Hand,
                                );
                            }
                        }
                    }
                    ModeAction::ReturnOwnLand => {
                        self.return_modal_graveyard_land(caster, selection)?
                    }
                    ModeAction::BasicLandsToHand(max) => {
                        self.basic_lands_to_hand(caster, max, searches.next())?;
                    }
                    ModeAction::AdditionalLandPlays(n) => self.add_source_effect(
                        caster,
                        super::player_effect::PlayerEffect::AdditionalLandPlays(n),
                        source.card_id.map(|id| (source.name, id)),
                        source.edition,
                    ),
                    ModeAction::DamageOpponents(n) => {
                        self.deal_damage(caster.opponent().into(), n, true, damage)
                    }
                    ModeAction::DamageCreatures(n) => self.damage_each_creature(n, damage),
                    ModeAction::Airbend => {
                        let chosen = targets
                            .iter()
                            .map(|&(target, _)| target)
                            .collect::<Vec<_>>();
                        self.exile_airbent_targets(
                            &chosen,
                            source.card_id.map(|id| (source.name, id)),
                            source.edition,
                        );
                    }
                    ModeAction::Blink(returning) => self.blink_permanents(
                        caster,
                        targets.iter().filter_map(|&(target, _)| {
                            let Target::Creature { controller, id } = target else {
                                return None;
                            };
                            Some(super::depths::PermanentRef { controller, id })
                        }),
                        returning,
                    ),
                    ModeAction::Destroy { regenerate } => {
                        self.destroy_target_group(targets, regenerate)
                    }
                    ModeAction::Draw(n) => self.draw_cards(caster, n),
                    ModeAction::MillSelf(n) => self.mill(caster, usize::from(n)),
                    ModeAction::MillTarget(n) => {
                        for &(target, _) in targets {
                            if let Target::Player(seat) = target {
                                self.mill(seat, usize::from(n));
                            }
                        }
                    }
                    ModeAction::GainLife(n) => {
                        self.change_life_from_ability(caster, i32::from(n), caster)
                    }
                    ModeAction::GainTargetLife(n) => {
                        for &(target, _) in targets {
                            if let Target::Player(seat) = target {
                                self.change_life_from_ability(seat, i32::from(n), caster);
                            }
                        }
                    }
                    ModeAction::PreventDamage(n) => {
                        for &(t, _) in targets {
                            self.add_shield(t, n);
                        }
                    }
                    ModeAction::LoseLife(n) => self.change_life(caster, -i32::from(n)),
                    ModeAction::TapOrUntap | ModeAction::SetTapped(_) => {
                        let tap = match (action, selection) {
                            (ModeAction::SetTapped(tap), _) => *tap,
                            (_, super::ResolutionChoice::TapOrUntapClauses(decisions)) => {
                                decisions[choice.index]
                            }
                            _ => true,
                        };
                        for &(target, _) in targets {
                            if let Target::Creature { controller, id } = target
                                && let Some(b) = self.players[controller as usize]
                                    .battlefield
                                    .iter_mut()
                                    .find(|b| b.id == id)
                            {
                                b.set_tapped_by_effect(tap, &mut self.events);
                            }
                        }
                    }
                    ModeAction::TapOpposingCreatures => {
                        for b in &mut self.players[caster.opponent() as usize].battlefield {
                            if b.power_toughness().is_some() {
                                b.set_tapped(true, &mut self.events);
                            }
                        }
                    }
                    ModeAction::MoveTarget(to) => {
                        for &(t, _) in targets {
                            self.remove_target(t, to);
                        }
                    }
                    ModeAction::Counter(fee) => {
                        for &(t, _) in targets {
                            self.resolve_counter_fee(
                                caster,
                                t,
                                fee,
                                source.x,
                                Destination::Graveyard,
                                fee_choice,
                            )?;
                        }
                    }
                    ModeAction::OpenAttractions(n) => self.open_attractions(caster, n),
                    ModeAction::RollToVisitAttractions => {
                        self.roll_to_visit_attractions(caster, selection.dice_choices().ignore)?
                    }
                    ModeAction::GainTickets(n) => self.gain_tickets(caster, n),
                    ModeAction::TicketSticker(tickets, put) => {
                        self.gain_tickets(caster, tickets);
                        let placement = match selection {
                            super::ResolutionChoice::SpellSticker(chosen) => Some(chosen),
                            _ => None,
                        };
                        self.apply_sticker_placement(caster, put, None, placement)?;
                    }
                    ModeAction::DamageFromFirstTarget => {
                        if let Some((power, source)) =
                            first.and_then(|t| self.creature_damage_source(t))
                        {
                            for &(target, _) in targets {
                                self.apply_damage(
                                    target,
                                    power,
                                    true,
                                    source,
                                    None,
                                    &mut damage_counters,
                                );
                            }
                        }
                    }
                    ModeAction::Fight => {
                        if let [(mine, _), (other, _)] = targets.as_slice() {
                            self.fight(*mine, *other);
                        }
                    }
                    ModeAction::FightFirstTarget => {
                        if let (Some(mine), [(other, _)]) = (first, targets.as_slice()) {
                            self.fight(mine, *other);
                        }
                    }
                    ModeAction::PreventBlocking(max) => {
                        self.add_source_effect(
                            caster,
                            super::player_effect::PlayerEffect::PreventBlocking(max),
                            source.card_id.map(|id| (source.name, id)),
                            source.edition,
                        );
                    }
                    ModeAction::MappedDamage(amount) => {
                        for &(t, _) in targets {
                            self.apply_damage(t, amount, true, damage, None, &mut damage_counters);
                        }
                    }
                    ModeAction::PutAllocatedCounters | ModeAction::PutCounters(_) => {
                        for &(t, n) in targets {
                            if let Target::Creature { controller, id } = t {
                                self.put_plus_counters(
                                    caster,
                                    controller,
                                    id,
                                    if let ModeAction::PutCounters(count) = *action {
                                        count
                                    } else {
                                        n
                                    },
                                );
                            }
                        }
                    }
                    ModeAction::ProtectCreature => {
                        let stamp = self.next_effect_timestamp();
                        for &(target, _) in targets {
                            if let Target::Creature { controller, id } = target
                                && let Some(b) = self.players[controller as usize]
                                    .battlefield
                                    .iter_mut()
                                    .find(|b| b.id == id)
                            {
                                b.grant_until_cleanup(TemporaryKeyword::Hexproof, stamp);
                                b.grant_until_cleanup(TemporaryKeyword::Indestructible, stamp);
                            }
                        }
                    }
                    ModeAction::CountersOnControlledCreatures(amount) => {
                        for &(target, _) in targets {
                            if let Target::Player(controller) = target {
                                let ids: Vec<_> = self
                                    .player(controller)
                                    .battlefield
                                    .iter()
                                    .filter(|b| b.power_toughness().is_some())
                                    .map(|b| b.id)
                                    .collect();
                                for id in ids {
                                    self.put_plus_counters(caster, controller, id, amount);
                                }
                            }
                        }
                    }
                    ModeAction::Pump(p, t) => {
                        for &(target, _) in targets {
                            if spec.modes[choice.index].target == ModeTarget::FightPair
                                && Some(target) != choice.targets.first().map(|v| v.0)
                            {
                                continue;
                            }
                            if let Target::Creature { controller, id } = target
                                && let Some(b) = self.players[controller as usize]
                                    .battlefield
                                    .iter_mut()
                                    .find(|b| b.id == id)
                            {
                                b.until_end_power = b.until_end_power.saturating_add(i32::from(p));
                                b.until_end_toughness =
                                    b.until_end_toughness.saturating_add(i32::from(t));
                            }
                        }
                    }
                }
            }
        }
        damage_counters.place(self, true);
        Ok(true)
    }
}
