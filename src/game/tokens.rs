use super::counters::EntryOrigin;
use super::{
    Card, CombatDefender, Effect, Game, InPlay, Player, PlayerResult, Seat, StackItem, TableAttack,
    TokenCount, TokenEffect,
};
use crate::token::{TokenArt, TokenDb};

const CLUE: TokenEffect<'static> = TokenEffect {
    script: "c_a_clue_draw",
    count: TokenCount::Fixed(1),
    opponent: false,
    tapped: false,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttackTokens<'a> {
    pub subtype: &'a str,
    pub effect: TokenEffect<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeclarationTokens<'a> {
    ForEachOpponent(TokenEffect<'a>),
    AtAttackedOpponent(TokenEffect<'a>),
}

impl<'a> DeclarationTokens<'a> {
    fn effect(self) -> TokenEffect<'a> {
        match self {
            Self::ForEachOpponent(effect) | Self::AtAttackedOpponent(effect) => effect,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum AttackingDestination {
    Inherit,
    InheritTable(CombatDefender),
    Choose(Seat),
    Player(Seat),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct AttackingTokens<'a> {
    pub optional: bool,
    pub source: super::depths::PermanentRef,
    pub edition: &'a str,
    pub attacker: Seat,
    pub effect: TokenEffect<'a>,
    pub destination: AttackingDestination,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntrySubject<'a> {
    This,
    ThisKicked,
    ThisKickedWith(super::KickerKind),
    ThisCastByController,
    OtherControlled(&'a str),
    ThisOrOtherControlled(&'a str),
    OpposingCreature,
    Land,
    ControlledLand,
    ControlledLandType(super::BasicLandType),
    OtherControlledPermanent,
    ControlledCreature,
    ControlledEquipment,
    Matching(&'a str),
    OtherCreature,
    OtherControlledColorlessCreature,
    OtherControlledFlyingCreature,
    OtherControlledPowerAtLeast(u16),
    OtherControlledUncastNontokenCreature,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryPermanentEffect {
    Move(super::Destination),
    Tap,
    Untap,
    TapOrUntap,
    AdjustStats { power: i16, toughness: i16 },
    FightEnchanted,
    Explore { count: u16, protection: u8 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EntryAction<'a> {
    GiveToOpponent,
    TransformOnLandCount(super::phase_trigger::CountCheck),
    RevealCreaturesAndGiveToOpponents,
    Explore {
        amount: super::explore::Amount,
        entrant: bool,
    },
    CopyCreature(super::copy_tokens::Characteristics<'a>),
    CopyEnteringPermanent(super::copy_tokens::PaidEntryCopy<'a>),
    PlayTopFromExile,
    ImprintFromHand(super::imprint::Filter),
    ImprintLibraries(u16),
    Airbend(super::airbend::Targets),
    PreventDamageToController,
    UntapControlledCreatures,
    UntapSource,
    Modes(std::sync::Arc<super::modal::SpellChoiceSpec<'a>>),
    PumpSource(i32, i32, super::Keywords),
    UntapLandsUpTo(u16),
    MoveGraveyardCards(super::entry_card_choice::GraveyardMove<'a>),
    ReplaceHandCard,
    HalfStartingLife,
    PerpetualHandReplacement(super::perpetual::Replacement),
    Blink(super::blink::Rule),
    Attach(super::artifact_attachments::AttachTrigger<'a>),
    AttachmentTransfer(super::attachment_transfer::Rule<'a>),
    RevealDiscard(super::RevealDiscard<'a>),
    TargetOpponent(super::targeted_opponent::Effect<'a>),
    ForestPump(super::batch_entry::ForestPump),
    TargetPump(super::batch_entry::TargetPump),
    TargetCounters(u16, bool),
    PumpControlledCreatures {
        pump: super::batch_entry::TargetPump,
        exclude_source: bool,
    },
    HandPermanentUpToManaValue,
    SelectLibrary(super::LibrarySelection),
    OpenAttractions(u16),
    RollDice(std::sync::Arc<super::dice::Plan<'a>>),
    Tokens(TokenEffect<'a>),
    EquipNewToken(TokenEffect<'a>),
    TokensPerKick(TokenEffect<'a>),
    TokensForCastMana(TokenEffect<'a>),
    Amass(super::amass::Amass),
    Draw(u16),
    DrawForEveryone {
        cards: u16,
        discard: Option<super::GroupDiscard>,
    },
    Bolster(u16),
    AnimateSource(super::animation::Animation<'a>),
    DrawThenLoseLife {
        cards: u16,
        life: u16,
    },
    Mana(std::sync::Arc<super::EntryMana>),
    ManaForSharedCreatureTypes,
    DiscardHandThenDraw(u16),
    GainLife(u16),
    GainLifeAndDraw {
        life: u16,
        cards: u16,
    },
    GainLifeAndEnergy {
        life: u16,
        energy: u16,
    },
    EnteringControllerChangesLife(i32),
    ControllerLife(super::zone_triggers::LifeChange<'a>),
    ReturnGraveyardLandsTapped,
    SearchBasicToHand,
    SearchTwoBasicsTapped,
    TutorToTop {
        rule: super::LibraryTutor<'a>,
        optional: bool,
    },
    SearchToHand(super::hand_search::Filter<'a>),
    DiscardToSearch(super::hand_search::Filter<'a>),
    MillThroughLand,
    CounterStack {
        targets: super::CounterTargets,
        optional: bool,
    },
    ExileOpposingNonland,
    ExileOtherControlledPermanents,
    RemoveCombatant,
    DestroyTarget(super::board_ability::Filter<'a>, bool),
    TargetPermanent {
        valid: &'a str,
        effect: EntryPermanentEffect,
        minimum: u16,
        maximum: u16,
    },
    ExilePermanent,
    ReturnOtherNonlands(u16),
    ExileGraveyards,
    ExilePlayerGraveyard(super::graveyard_exiler::PlayerGraveyardExile),
    BottomTargetGraveyard,
    PhaseUntilLeaves,
    ReturnControlledLand,
    ReturnEnteringControllerLand,
    TargetedDamage(
        super::entry_damage::Rule,
        Option<super::entry_damage::LandThreshold>,
    ),
    DamageOpponents(u16),
    CountedPlayerDamage(super::CountedPlayerDamage<'a>),
    EnteringPowerDamage,
    DamageEnteringController(u16),
    SearchArtifactToGraveyard,
    RevealByType(u16),
    BecomeMonarch,
    TakeInitiative,
    LandEntrySacrifice(super::land_entry_sacrifice::LandEntrySacrifice),
    SacrificeUnlessPower(u16),
    GainEnergy(u16),
    GainTickets(u16),
    GainExperience(u16),
    DigForDevotionWin(crate::mana::Color),
    DrainForDevotion(crate::mana::Color),
    DrainOpponents {
        loss: u16,
        gain: u16,
    },
    CountersOnEntering(u16),
    PayForCountersOnEntering {
        cost: crate::mana::ManaCost,
        kind: &'a str,
        matching: u16,
        otherwise: u16,
    },
    CountersOnSource {
        amount: u16,
        draw: u16,
    },
    CountersOnEnchanted(u16),
    CountersThenMillForX,
    DrawEnteringController(u16),
    OptionalDraw(u16),
    DrawIfEntrantMatches(u16, EntryDrawCondition<'a>),
    ExileFromEnteringControllerThenDraw {
        exile: u16,
        draw: u16,
    },
}

impl EntryAction<'_> {
    pub(super) fn land_return_chooser(
        &self,
        controller: Seat,
        entering_controller: Seat,
    ) -> Option<Seat> {
        match self {
            Self::ReturnControlledLand => Some(controller),
            Self::ReturnEnteringControllerLand => Some(entering_controller),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EntryDrawCondition<'a> {
    pub(crate) valid: &'a str,
    pub(crate) count: (super::validity::Comparison, i64),
}

#[derive(Clone, Debug)]
pub(super) struct ConditionalEntryDraw<'a> {
    controller: Seat,
    entering_controller: Seat,
    entrant: std::sync::Arc<InPlay<'a>>,
    source: Option<super::control::Visit>,
    draw: u16,
    condition: EntryDrawCondition<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EntryActivationLimit<'a> {
    pub(crate) ability: &'a str,
    pub(crate) per_turn: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct EntryActivationCounts<'a> {
    turn: u32,
    counts: std::collections::BTreeMap<(super::control::Visit, &'a str, &'a str), u16>,
}

impl<'a> EntryActivationCounts<'a> {
    fn take(
        &mut self,
        turn: u32,
        host: &InPlay<'a>,
        limit: EntryActivationLimit<'a>,
        requested: usize,
    ) -> usize {
        if requested == 0 {
            return 0;
        }
        let Some(visit) = super::control::Visit::of(host) else {
            return 0;
        };
        if self.turn != turn {
            self.turn = turn;
            self.counts.clear();
        }
        let used = self
            .counts
            .entry((visit, host.card.name, limit.ability))
            .or_default();
        let taken = usize::from(limit.per_turn.saturating_sub(*used)).min(requested);
        *used += taken as u16;
        taken
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntryTrigger<'a> {
    pub subject: EntrySubject<'a>,
    pub required_cast_mana: Option<crate::mana::ManaSpentCondition>,
    pub needs_no_tapped_lands: bool,
    pub action: EntryAction<'a>,
    pub optional_life: bool,
    pub optional: bool,
    pub group: bool,
    pub activation_limit: Option<EntryActivationLimit<'a>>,
    pub from_graveyard: bool,
    pub(crate) entering_controller_land_count: Option<(super::validity::Comparison, i64)>,
}
impl EntryTrigger<'_> {
    pub(super) fn condition_met(&self, player: &Player) -> bool {
        if let EntryAction::TransformOnLandCount(count) = self.action {
            return player.has_land_count(count);
        }
        if let EntryAction::ForestPump(rule) = self.action {
            return player
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Forest"))
                .count()
                > usize::from(rule.other_forests);
        }
        if let EntryAction::TargetedDamage(_, Some(threshold)) = self.action {
            return threshold.has_enough(player, None);
        }
        !self.needs_no_tapped_lands
            || !player
                .battlefield
                .iter()
                .any(|b| b.tapped && b.card.is_land())
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TapOnEntry<'a> {
    Always,
    TappedWithCounters(super::StatCounter, u16),
    UnlessPayLife(u16),
    UnlessReveal(&'a str),
    UnlessRevealOrControls(&'a str),
    UnlessControls {
        alternatives: &'a str,
    },
    ControlledCount {
        alternatives: &'a str,
        min: usize,
        max: usize,
    },
    OpposingLandCount {
        min: usize,
        max: usize,
    },
    FewerOpponents(u16),
    LowestLifeAbove(i32),
    StartingPlayerBeforeTurn(u16),
    Opponents {
        artifacts: bool,
        creatures: bool,
        lands: bool,
        nonbasic_lands: bool,
    },
}
fn matches_controlled_type(card: &Card, alternatives: &str) -> bool {
    alternatives.split(',').any(|filter| {
        let (ty, qualifiers) = filter.split_once('.').unwrap_or((filter, "YouCtrl"));
        card.has_type(ty)
            && qualifiers.split('+').all(|q| match q {
                "YouCtrl" | "Other" => true,
                "White" => card.colors & 1 != 0,
                "Blue" => card.colors & 2 != 0,
                "Black" => card.colors & 4 != 0,
                "Red" => card.colors & 8 != 0,
                "Green" => card.colors & 16 != 0,
                other => card.has_type(other),
            })
    })
}
impl<'a> Card<'a> {
    pub(crate) fn push_entry_trigger(&mut self, trigger: EntryTrigger<'a>) {
        if self.entry_trigger.is_none() {
            self.entry_trigger = Some(trigger);
        } else {
            let mut others = self.other_entry_triggers.to_vec();
            others.push(trigger);
            self.other_entry_triggers = others.into();
        }
    }

    pub(crate) fn entry_triggers(&self) -> impl Iterator<Item = EntryTrigger<'a>> + '_ {
        self.entry_trigger
            .iter()
            .chain(self.other_entry_triggers.iter())
            .cloned()
    }

    pub(super) fn has_group_entry(&self) -> bool {
        self.entry_trigger
            .iter()
            .chain(self.other_entry_triggers.iter())
            .any(|trigger| trigger.group)
    }

    pub(super) fn matches_entry_reveal(&self, types: &str) -> bool {
        types.split(';').any(|ty| self.has_type(ty))
    }

    pub fn enters_tapped(&self, player: &Player) -> bool {
        self.required_tap_on_entry(player)
            || self.cannot_pay_entry_reveal(player)
            || matches!(
                self.tap_on_entry,
                Some(TapOnEntry::OpposingLandCount { min: 0, .. })
            )
            || matches!(self.tap_on_entry, Some(TapOnEntry::FewerOpponents(n)) if n > 1)
            || matches!(self.tap_on_entry, Some(TapOnEntry::LowestLifeAbove(n)) if player.life > n)
    }

    pub(super) fn cannot_pay_entry_reveal(&self, player: &Player) -> bool {
        match self.tap_on_entry {
            Some(TapOnEntry::UnlessRevealOrControls(types))
                if player.controls_entry_reveal_type(types) =>
            {
                false
            }
            Some(TapOnEntry::UnlessReveal(types) | TapOnEntry::UnlessRevealOrControls(types)) => {
                !player.hand.iter().any(|candidate| {
                    !std::ptr::eq(candidate, self)
                        && (self.game_id.is_none() || self.game_id != candidate.game_id)
                        && candidate.matches_entry_reveal(types)
                })
            }
            _ => false,
        }
    }

    fn required_tap_on_entry(&self, player: &Player) -> bool {
        if self.perpetual.enters_tapped() {
            return true;
        }
        match self.tap_on_entry {
            Some(TapOnEntry::Always | TapOnEntry::TappedWithCounters(..)) => true,
            Some(TapOnEntry::UnlessControls { alternatives }) => !player
                .battlefield
                .iter()
                .any(|b| matches_controlled_type(&b.card, alternatives)),
            Some(TapOnEntry::ControlledCount {
                alternatives,
                min,
                max,
            }) => {
                let count = player
                    .battlefield
                    .iter()
                    .filter(|b| matches_controlled_type(&b.card, alternatives))
                    .count();
                (min..=max).contains(&count)
            }
            Some(
                TapOnEntry::Opponents { .. }
                | TapOnEntry::OpposingLandCount { .. }
                | TapOnEntry::FewerOpponents(_)
                | TapOnEntry::LowestLifeAbove(_)
                | TapOnEntry::StartingPlayerBeforeTurn(_)
                | TapOnEntry::UnlessPayLife(_)
                | TapOnEntry::UnlessReveal(_)
                | TapOnEntry::UnlessRevealOrControls(_),
            )
            | None => false,
        }
    }
    pub(crate) fn token_effects(&self) -> impl Iterator<Item = TokenEffect<'a>> + '_ {
        self.face_token_effects()
            .chain(
                self.other_face()
                    .into_iter()
                    .flat_map(Card::face_token_effects),
            )
            .chain(
                self.prepared_face
                    .iter()
                    .flat_map(|spell| spell.face_token_effects()),
            )
            .chain(
                self.secondary_spell()
                    .into_iter()
                    .flat_map(Card::face_token_effects),
            )
            .chain(
                super::split_card::Half::ALL
                    .into_iter()
                    .filter_map(|half| self.split_half(half))
                    .flat_map(Card::face_token_effects),
            )
    }
    fn face_token_effects(&self) -> impl Iterator<Item = TokenEffect<'a>> + '_ {
        self.tap_tokens
            .map(|a| a.effect)
            .into_iter()
            .chain(self.modal.iter().flat_map(|spec| {
                spec.modes
                    .iter()
                    .flat_map(|mode| &mode.actions)
                    .filter_map(|action| {
                        if let super::modal::ModeAction::TokensForTargetedPlayers(effect) = action {
                            Some(*effect)
                        } else {
                            None
                        }
                    })
            }))
            .chain(
                self.damage_received
                    .iter()
                    .filter_map(|rule| rule.token_effect()),
            )
            .chain(self.controlled_board_grant.iter().filter_map(
                |grant| match grant.ability.effect {
                    super::board_ability::Effect::CreateTokens { tokens, .. } => Some(tokens),
                    _ => None,
                },
            ))
            .chain(
                self.board_abilities
                    .iter()
                    .filter_map(|ability| match ability.effect {
                        super::board_ability::Effect::CreateTokens { tokens, .. } => Some(tokens),
                        _ => None,
                    }),
            )
            .chain(
                self.board_abilities
                    .iter()
                    .filter_map(|ability| match &ability.effect {
                        super::board_ability::Effect::RollDice(plan) => Some(plan.token_effects()),
                        _ => None,
                    })
                    .flatten(),
            )
            .chain(
                self.board_abilities
                    .iter()
                    .filter_map(|ability| match &ability.effect {
                        super::board_ability::Effect::FlipCoin(plan) => Some(plan.token_effects()),
                        _ => None,
                    })
                    .flatten(),
            )
            .chain(
                self.single_draw_replacement
                    .and_then(super::draw::Replacement::token),
            )
            .chain(self.sticker_sheet.iter().flat_map(|sheet| {
                sheet.stickers.iter().filter_map(|sticker| {
                    match (sticker.attack, sticker.departure, sticker.combat_hit) {
                        (Some(crate::sticker::AttackEffect::Tokens(effect)), _, _)
                        | (
                            _,
                            Some(crate::sticker::Departure {
                                effect: crate::sticker::DepartureEffect::Tokens(effect),
                                ..
                            }),
                            _,
                        )
                        | (_, _, Some(super::combat_hit::Effect::Tokens(effect))) => Some(effect),
                        _ => None,
                    }
                })
            }))
            .chain(self.tap_creatures.as_deref().and_then(|a| a.saddled_token))
            .chain(self.room.iter().flat_map(|room| {
                room.faces.iter().flat_map(|face| {
                    face.abilities.iter().filter_map(|ability| match ability {
                        super::rooms::Ability::Unlock(super::rooms::DoorEffect::Tokens(token)) => {
                            Some(*token)
                        }
                        _ => None,
                    })
                })
            }))
            .chain(
                self.enchantment_triggers
                    .iter()
                    .filter_map(|rule| match rule.effect {
                        super::enchantment_triggers::Effect::Tokens(token) => Some(token),
                        _ => None,
                    }),
            )
            .chain(self.mutate_triggers.iter().filter_map(|r| match r {
                super::mutate::Trigger::Tokens(t) => Some(*t),
                _ => None,
            }))
            .chain(self.draw_triggers.iter().filter_map(|rule| rule.token()))
            .chain(
                self.loyalty_abilities
                    .iter()
                    .filter_map(|a| match a.effect {
                        super::loyalty::Effect::Tokens(t)
                        | super::loyalty::Effect::TemporaryTokens(t) => Some(t),
                        super::loyalty::Effect::Roll(rule) => Some(rule.tokens.1),
                        _ => None,
                    }),
            )
            .chain(self.graveyard_death_tokens)
            .chain(self.dies_tokens.as_deref().map(|t| t.effect))
            .chain(self.exile_death_token)
            .chain(self.chapters.iter().filter_map(|chapter| match chapter {
                super::saga::Chapter::Tokens(effect) => Some(*effect),
                _ => None,
            }))
            .chain(self.attack_tokens)
            .chain(
                self.attack_graveyard
                    .and_then(|rule| rule.linked_exile_tokens),
            )
            .chain(self.typed_attack_tokens.map(|rule| rule.effect))
            .chain(self.declared_attack_tokens.map(DeclarationTokens::effect))
            .chain(self.combat_tokens.map(|rule| rule.effect))
            .chain(self.colorless_cast_token)
            .chain(self.exile_cast_token)
            .chain(self.cast_triggers().filter_map(|rule| match rule.action {
                super::CastTriggerAction::Tokens(effect)
                | super::CastTriggerAction::CounterThenTokens { effect, .. } => Some(effect),
                super::CastTriggerAction::Investigate(_) => Some(CLUE),
                _ => None,
            }))
            .chain(self.spell_token)
            .chain(self.outlast_token)
            .chain(self.upkeep_tokens.map(|rule| rule.effect))
            .chain(self.end_step_token.map(|rule| rule.effect))
            .chain(
                self.phase_triggers
                    .iter()
                    .flat_map(|rule| rule.token_effects()),
            )
            .chain(self.zero_ice_token)
            .chain(match self.turned_up.as_deref() {
                Some(super::morph::TurnUpEffect::Tokens(effect)) => Some(*effect),
                _ => None,
            })
            .chain(
                self.graveyard_exilers
                    .iter()
                    .filter_map(|ability| match ability.effect {
                        super::graveyard_exiler::Effect::Tokens(effect) => Some(effect),
                        _ => None,
                    }),
            )
            .chain(
                self.attraction
                    .as_deref()
                    .and_then(|attraction| match &attraction.action {
                        super::attraction::VisitAction::Effects(rule) => Some(rule.token_effects()),
                        super::attraction::VisitAction::Sticker(_) => None,
                    })
                    .into_iter()
                    .flatten(),
            )
            .chain(
                self.spell_rolls
                    .iter()
                    .flat_map(super::dice::Plan::token_effects),
            )
            .chain(
                self.spell_flips
                    .iter()
                    .flat_map(super::coin_flip::Plan::token_effects),
            )
            .chain(
                self.dice_triggers
                    .iter()
                    .flat_map(|t| t.reaction.token_effects()),
            )
            .chain(
                self.coin_triggers
                    .iter()
                    .flat_map(|t| t.rule.token_effects()),
            )
            .chain(self.seek_token_triggers.iter().copied())
            .chain(
                self.entry_trigger
                    .iter()
                    .chain(self.other_entry_triggers.iter())
                    .filter_map(|trigger| {
                        if let EntryAction::RollDice(plan) = &trigger.action {
                            Some(plan.token_effects())
                        } else {
                            None
                        }
                    })
                    .flatten(),
            )
            .chain(self.entry_triggers().filter_map(|t| match t.action {
                EntryAction::Tokens(e)
                | EntryAction::EquipNewToken(e)
                | EntryAction::TokensPerKick(e)
                | EntryAction::TokensForCastMana(e) => Some(e),
                EntryAction::MoveGraveyardCards(rule) => rule.linked_exile_tokens,
                EntryAction::Amass(rule) => Some(rule.token()),
                EntryAction::TargetedDamage(rule, _) => rule.amass.map(|amass| amass.token()),
                _ => None,
            }))
            .chain(self.spell.iter().filter_map(|e| match e {
                Effect::CreateTokens(t)
                | Effect::RecoverMilledPermanent { token: t, .. }
                | Effect::Converge(super::ConvergeAction::CreateTokens(t)) => Some(*t),
                Effect::Amass(rule) => Some(rule.token()),
                Effect::Investigate { .. } => Some(CLUE),
                Effect::AffectNamedGroup(rule)
                    if rule.action == super::named_group::Action::ExileAndInvestigate =>
                {
                    Some(CLUE)
                }
                _ => None,
            }))
    }
}
impl<'a> InPlay<'a> {
    fn battlefield_entry_triggers(&self) -> impl Iterator<Item = EntryTrigger<'a>> + '_ {
        self.card.entry_triggers().chain(
            self.active_ability_stickers()
                .filter_map(|sticker| sticker.entry.as_deref().cloned()),
        )
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CombatTokens<'a> {
    pub sources: &'a str,
    pub effect: TokenEffect<'a>,
    pub cast_victims_top_card: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PhaseTokens<'a> {
    pub effect: TokenEffect<'a>,
    pub optional: bool,
}
pub type UpkeepTokens<'a> = PhaseTokens<'a>;
impl<'a> PhaseTokens<'a> {
    pub(super) fn trigger(self, controller: Seat, edition: &'a str) -> StackItem<'a> {
        if self.optional {
            StackItem::OptionalTokens(controller, edition, self.effect)
        } else {
            StackItem::Tokens(controller, edition, self.effect, 0)
        }
    }
}
impl<'a> Game<'a> {
    /// Choose whether to pay for counters on the original battlefield visit of an entrant.
    pub fn resolve_top_paying_entry_counters(&mut self, pay: bool) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::PayForEntryCounters { .. })
        ) {
            return Err("expected an entry counter payment");
        }
        let mut next = self.clone();
        next.resolve_top_choices(super::ResolutionChoice::PayForEntryCounters(pay), None)?;
        self.commit_game_copy(next);
        Ok(())
    }
    pub(super) fn resolve_conditional_entry_draw(&mut self, pending: ConditionalEntryDraw<'a>) {
        let (seat, entrant) = super::control::Visit::of(&pending.entrant)
            .and_then(|visit| visit.last_known_with_controller(self))
            .unwrap_or((pending.entering_controller, &pending.entrant));
        let valid = super::validity::battlefield_matches_in_game(
            self,
            entrant,
            pending.condition.valid,
            seat,
            pending.controller,
            pending.source,
        );
        let (comparison, count) = pending.condition.count;
        if comparison.test(i64::from(valid), count) {
            self.draw_cards(pending.controller, pending.draw);
        }
    }

    pub(super) fn observes_attack_declarations(&self) -> bool {
        self.players.iter().any(|player| {
            player.has_combat_token_trigger
                && player
                    .battlefield
                    .iter()
                    .any(|body| body.card.declared_attack_tokens.is_some())
        })
    }

    pub(super) fn queue_declared_attack_tokens(&mut self, attacks: &[TableAttack]) {
        let modifiers = self.source_trigger_modifiers(&[]);
        let mut attacking = [false; Seat::MAX];
        let mut attacking_players = [[false; Seat::MAX]; Seat::MAX];
        for attack in attacks {
            let seat = attack.attacker.controller as usize;
            attacking[seat] = true;
            if let CombatDefender::Player(target) = attack.defender {
                attacking_players[seat][target as usize] = true;
            }
        }
        for controller in self.turn_order() {
            if !self.players[controller as usize].has_combat_token_trigger {
                continue;
            }
            let opposing = Seat::ALL.map(|seat| !self.allied(controller, seat));
            for host in &self.players[controller as usize].battlefield {
                let Some(rule) = host.card.declared_attack_tokens else {
                    continue;
                };
                let source = super::depths::PermanentRef {
                    controller,
                    id: host.id,
                };
                let edition = host.card.edition;
                let count = modifiers.count(controller, host);
                let pending = &mut self.pending_triggers[controller as usize];
                match rule {
                    DeclarationTokens::ForEachOpponent(effect)
                        if attacking[controller as usize] =>
                    {
                        pending.extend(std::iter::repeat_n(
                            StackItem::AttackGroupTokens {
                                source,
                                edition,
                                effect,
                            },
                            count,
                        ));
                    }
                    DeclarationTokens::AtAttackedOpponent(effect) => {
                        for &attacker in &Seat::ALL[..self.players.len()] {
                            for (target, attacked) in Seat::ALL
                                .into_iter()
                                .zip(attacking_players[attacker as usize])
                            {
                                if attacked && opposing[target as usize] {
                                    pending.extend(std::iter::repeat_n(
                                        StackItem::AttackingTokens(AttackingTokens {
                                            optional: false,
                                            source,
                                            edition,
                                            attacker,
                                            effect,
                                            destination: AttackingDestination::Player(target),
                                        }),
                                        count,
                                    ));
                                }
                            }
                        }
                    }
                    DeclarationTokens::ForEachOpponent(_) => {}
                }
            }
        }
    }

    pub(super) fn make_attack_group_tokens(
        &mut self,
        source: super::depths::PermanentRef,
        edition: &'a str,
        effect: TokenEffect<'a>,
    ) -> Result<(), &'static str> {
        let attacker = source.controller;
        let defending: Vec<_> = self.opponents(attacker).collect();
        for defender in defending {
            self.make_attacking_tokens(
                AttackingTokens {
                    optional: false,
                    source,
                    edition,
                    attacker,
                    effect,
                    destination: AttackingDestination::Choose(defender),
                },
                None,
            )?;
        }
        Ok(())
    }

    pub fn resolve_optional_tokens(&mut self, create: bool) -> Result<(), &'static str> {
        if let Some(&StackItem::AttackingTokens(trigger)) = self.stack.last() {
            if !create && !trigger.optional {
                return Err("attacking tokens are required");
            }
            if create {
                self.make_attacking_tokens(trigger, None)?;
            }
            self.stack.pop();
            self.check_losses();
            self.stack_pending_triggers();
            return Ok(());
        }
        let Some(&StackItem::OptionalTokens(seat, edition, effect)) = self.stack.last() else {
            return Err("expected optional token trigger");
        };
        self.stack.pop();
        if create {
            self.make_tokens(seat, edition, effect, 0)?;
        }
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }

    /// Accept the attack trigger and choose a defender per token. None attacks the defending player.
    pub fn resolve_attacking_tokens_at(
        &mut self,
        walkers: &[Option<u64>],
    ) -> Result<(), &'static str> {
        let Some(&StackItem::AttackingTokens(trigger)) = self.stack.last() else {
            return Err("expected attacking tokens");
        };
        self.make_attacking_tokens(trigger, Some(walkers))?;
        self.stack.pop();
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }

    pub(super) fn make_attacking_tokens(
        &mut self,
        trigger: AttackingTokens<'a>,
        walkers: Option<&[Option<u64>]>,
    ) -> Result<(), &'static str> {
        let seat = trigger.attacker;
        let TokenCount::Fixed(base) = trigger.effect.count else {
            return Err("expected a fixed attacking token count");
        };
        let count = self.token_count(seat, usize::from(base))?;
        let defending = match trigger.destination {
            AttackingDestination::Inherit => seat.opponent(),
            AttackingDestination::InheritTable(defender) => defender.player(),
            AttackingDestination::Choose(player) | AttackingDestination::Player(player) => player,
        };
        if self.player_result(defending) != Some(PlayerResult::Playing) {
            return Ok(());
        }
        let legal = |id| {
            !matches!(trigger.destination, AttackingDestination::Player(_))
                && self
                    .player(defending)
                    .battlefield
                    .iter()
                    .any(|b| b.id == id && b.is_planeswalker())
        };
        if walkers.is_some_and(|choices| {
            choices.len() != count || choices.iter().flatten().any(|id| !legal(*id))
        }) {
            return Err("invalid defenders for attacking tokens");
        }
        let preferred = match trigger.destination {
            AttackingDestination::Inherit => self
                .permanent_by_ref(trigger.source)
                .filter(|b| b.is_attacking())
                .and_then(|b| b.combat_defender),
            AttackingDestination::InheritTable(defender) => Some(defender),
            _ => None,
        }
        .filter(|defender| defender.damage_target(self).is_some());
        if count == 0 {
            return Ok(());
        }
        let card = self.token_prototype(trigger.effect.script, trigger.edition, seat)?;
        let (admitted, land) =
            self.admit_copies(seat, card, trigger.effect.tapped, count, EntryOrigin::Token);
        if admitted != 0 {
            let first = self.player(seat).battlefield.len() - admitted;
            let table = self.table.is_some();
            let mut attacks = Vec::new();
            for (i, body) in self.player_mut(seat).battlefield[first..]
                .iter_mut()
                .enumerate()
            {
                if body.power_toughness().is_some() {
                    body.declared_attacker = true;
                    body.combat_defender = walkers.map_or(preferred, |v| {
                        v[i].map(|id| {
                            CombatDefender::Planeswalker(super::depths::PermanentRef {
                                controller: defending,
                                id,
                            })
                        })
                    });
                    if table {
                        let defender = body
                            .combat_defender
                            .unwrap_or(CombatDefender::Player(defending));
                        attacks.push(TableAttack {
                            attacker: super::depths::PermanentRef {
                                controller: seat,
                                id: body.id,
                            },
                            defender,
                        });
                    }
                }
            }
            if table {
                self.append_table_attackers(attacks);
            }
            self.finish_entries(seat, admitted, land, 0);
        }
        Ok(())
    }
    pub(crate) fn enters_tapped(&self, seat: Seat, card: &Card) -> bool {
        let conditional_tap = match card.tap_on_entry {
            Some(TapOnEntry::OpposingLandCount { min, max }) => {
                let lands = self
                    .opponents(seat)
                    .flat_map(|opponent| &self.player(opponent).battlefield)
                    .filter(|b| b.card.is_land())
                    .count();
                (min..=max).contains(&lands)
            }
            Some(TapOnEntry::FewerOpponents(n)) => self.opponents(seat).count() < usize::from(n),
            Some(TapOnEntry::LowestLifeAbove(n)) => self
                .playing_seats()
                .all(|player| self.player(player).life > n),
            Some(TapOnEntry::StartingPlayerBeforeTurn(n)) => {
                seat == self.starting_player && self.turns_started[seat as usize] < u32::from(n)
            }
            _ => false,
        };
        conditional_tap || card.required_tap_on_entry(self.player(seat)) || self
                .opponents(seat)
                .flat_map(|opponent| &self.player(opponent).battlefield).any(|b| {
            matches!(b.card.tap_on_entry, Some(TapOnEntry::Opponents { artifacts, creatures, lands, nonbasic_lands }) if
                artifacts && card.has_type("Artifact") || creatures && card.has_type("Creature") || card.is_land() && (lands || nonbasic_lands && !card.has_type("Basic")))
        })
    }

    pub fn token_prototype(
        &mut self,
        script: &'a str,
        host_edition: &str,
        owner: Seat,
    ) -> Result<Card<'a>, &'static str> {
        let db = TokenDb::for_game().map_err(|_| "token database unavailable")?;
        let mut card = db
            .compiled(script)
            .map_err(|_| "unsupported token prototype")?
            .clone();
        let source = self
            .token_pins
            .get(script)
            .copied()
            .unwrap_or_else(|| db.source_edition(script, host_edition));
        let paper = db
            .get(script, source, None, &TokenArt::default(), |n| {
                if n < 2 {
                    0
                } else {
                    (self.rng.next() % n as u64) as usize
                }
            })
            .ok_or("unknown token")?;
        self.token_pins.entry(script).or_insert(paper.edition);
        card.is_token = true;
        card.owner = Some(owner);
        card.edition = paper.edition;
        card.collector = paper.collector;
        Ok(card)
    }
    pub(super) fn enter_permanents(
        &mut self,
        seat: Seat,
        card: Card<'a>,
        tapped: bool,
        count: usize,
        origin: EntryOrigin,
    ) {
        self.enter_permanents_from(seat, card, tapped, count, origin, None);
    }
    pub(super) fn enter_permanents_from(
        &mut self,
        seat: Seat,
        card: Card<'a>,
        tapped: bool,
        count: usize,
        origin: EntryOrigin,
        caused_by: Option<u64>,
    ) {
        if count == 0 {
            return;
        }
        let x = card.x_paid;
        let (admitted, land) = self.admit_copies(seat, card, tapped, count, origin);
        if admitted > 0 {
            self.finish_entries_from(seat, admitted, land, x, false, caused_by);
        }
    }

    fn admit_copies(
        &mut self,
        seat: Seat,
        card: Card<'a>,
        tapped: bool,
        count: usize,
        origin: EntryOrigin,
    ) -> (usize, bool) {
        let mut card = card;
        if card.game_id.is_none() {
            card.game_id = Some(self.next_card_id());
        }
        let entry = self.prepare_entry(seat, card, origin, tapped, None);
        let land = entry.card.is_land();
        if count > 1 && entry.card.land_entry_replacement.is_some() {
            // Copies entering together cannot pay for each other's entry.
            let mut entering = Vec::with_capacity(count);
            for _ in 1..count {
                let mut extra = entry.clone();
                extra.card.game_id = Some(self.next_card_id());
                entering.extend(self.admit_entry(seat, extra, origin, None));
            }
            entering.extend(self.admit_entry(seat, entry, origin, None));
            let admitted = entering.len();
            for permanent in entering {
                self.player_mut(seat).enter_prepared(permanent);
            }
            return (admitted, land);
        }
        // All copies from one token effect enter together and see one another enter.
        let mut admitted = 0;
        for _ in 1..count {
            let mut extra = entry.clone();
            extra.card.game_id = Some(self.next_card_id());
            admitted += usize::from(self.admit_permanent(seat, extra, origin));
        }
        admitted += usize::from(self.admit_permanent(seat, entry, origin));
        (admitted, land)
    }
    pub(super) fn admit_permanent(
        &mut self,
        seat: Seat,
        entry: super::entry_copy::Entry<'a>,
        origin: EntryOrigin,
    ) -> bool {
        let Some(entry) = self.admit_entry(seat, entry, origin, None) else {
            return false;
        };
        self.player_mut(seat).enter_prepared(entry);
        true
    }
    pub(super) fn finish_entries(&mut self, seat: Seat, count: usize, land: bool, x: u16) {
        self.finish_entries_from(seat, count, land, x, false, None);
    }
    pub(super) fn finish_entries_from(
        &mut self,
        seat: Seat,
        count: usize,
        land: bool,
        x: u16,
        was_cast: bool,
        caused_by: Option<u64>,
    ) {
        self.finish_single_entries(seat, count, land, x, was_cast, caused_by);
        let mut counts = [0; Seat::MAX];
        counts[seat as usize] = count;
        self.queue_entry_groups(&counts);
    }

    pub(super) fn queue_entry_groups(&mut self, counts: &[usize]) {
        if !self.players.iter().any(|p| p.seen_batch_entry_trigger) {
            return;
        }
        let modifiers = self.zone_trigger_modifiers(super::zone_triggers::Event::Entry, &[]);
        let entrants = self.seats().iter().zip(counts).flat_map(|(&seat, &count)| {
            let board = self.players[seat as usize].battlefield.as_slice();
            board[board.len() - count..]
                .iter()
                .map(move |body| (seat, body))
        });
        for controller in self.turn_order() {
            let player = &self.players[controller as usize];
            if !player.seen_batch_entry_trigger {
                continue;
            }
            for host in &player.battlefield {
                for trigger in host.battlefield_entry_triggers().filter(|t| t.group) {
                    if !trigger.condition_met(player) {
                        continue;
                    }
                    let EntrySubject::Matching(valid) = trigger.subject else {
                        unreachable!("compiled group entry filter");
                    };
                    let source_visit = super::control::Visit::of(host);
                    let matching = entrants.clone().filter(|&(seat, body)| {
                        super::validity::battlefield_matches_in_game(
                            self,
                            body,
                            valid,
                            seat,
                            controller,
                            source_visit,
                        )
                    });
                    let copies = modifiers.include_source(
                        modifiers.mixed_instances(controller, true, matching),
                        controller,
                        host,
                    );
                    let copies = trigger.activation_limit.map_or(copies, |limit| {
                        self.entry_activation_counts
                            .take(self.turn, host, limit, copies)
                    });
                    self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                        StackItem::Entry {
                            controller,
                            source: host.card.game_id.map(|id| (host.card.name, id)),
                            source_visit,
                            entering_controller: controller,
                            entering: host.id,
                            entrant_visit: None,
                            edition: host.card.edition,
                            trigger,
                            x: 0,
                            kicks: host.card.times_kicked,
                            cast_treasure: host.card.cast_mana.treasure_count(),
                        },
                        copies,
                    ));
                }
            }
        }
    }

    pub(super) fn finish_single_entries(
        &mut self,
        seat: Seat,
        count: usize,
        land: bool,
        x: u16,
        was_cast: bool,
        caused_by: Option<u64>,
    ) {
        self.refresh_graveyard_text();
        self.refresh_chosen_creature_types();
        self.refresh_world_timestamps();
        self.refresh_conditional_characteristics();
        self.refresh_damage_rules();
        let battlefield = &self.player(seat).battlefield;
        if !self.land_effects.is_empty()
            || battlefield[battlefield.len() - count..]
                .iter()
                .any(|b| b.card.land_type_effect.is_some() || b.card.land_on_battlefield)
        {
            self.refresh_land_types();
        }
        self.refresh_creature_ability_loss();
        self.prepare_entrants(seat, count);
        self.refresh_room_types();
        self.refresh_artifact_layers();
        self.queue_graveyard_entry_returns(seat, count);
        self.queue_graveyard_entry_delays(seat, count);
        self.update_designations();
        let player = self.player_mut(seat);
        let nonlands = player
            .battlefield
            .iter()
            .rev()
            .take(count)
            .filter(|body| !body.card.is_land())
            .count();
        player.nonland_entries_this_turn = player
            .nonland_entries_this_turn
            .saturating_add(u32::try_from(nonlands).unwrap_or(u32::MAX));
        player.land_entries_this_turn = player
            .land_entries_this_turn
            .saturating_add(u32::try_from(count - nonlands).unwrap_or(u32::MAX));
        if land {
            self.refresh_reflected_mana();
        }
        if self.player(seat).seen_counter_draw || self.player(seat).seen_plus_counter_trigger {
            let first = self.player(seat).battlefield.len() - count;
            self.observe_plus_counters(seat, seat, |index, b| {
                if index >= first {
                    b.plus_one_counters
                } else {
                    0
                }
            });
        }
        let first = self.players[seat as usize].battlefield.len() - count;
        for b in &mut self.players[seat as usize].battlefield[first..] {
            if let Some(origin) = b.copy_origin_to_exile.take() {
                self.pending_triggers[seat as usize].push(StackItem::ExileCopyOrigin(origin));
            }
        }
        let modifiers = self.zone_trigger_modifiers(super::zone_triggers::Event::Entry, &[]);
        let battlefield = &self.players[seat as usize].battlefield;
        let entries = &battlefield[battlefield.len() - count..];
        let heist_target = entries
            .iter()
            .any(|b| b.card.heist_on_entry)
            .then(|| self.heist_target(seat))
            .flatten();
        let pending = &mut self.pending_triggers[seat as usize];
        for b in entries {
            super::saga::queue_chapters(pending, seat, b, 0);
            for item in b
                .card
                .phase_triggers
                .iter()
                .filter_map(|rule| rule.entering(seat, self.active, b))
            {
                pending.extend(std::iter::repeat_n(
                    item,
                    modifiers.single_for(seat, b, seat, b),
                ));
            }
            if let Some(rule) = b.card.entry_loot_stun
                && let Some(source) = super::control::Visit::of(b)
            {
                let entry = super::stun::Entry {
                    seat,
                    source,
                    colors: b.card.colors,
                    rule,
                };
                pending.extend(std::iter::repeat_n(
                    StackItem::LootAndStun(entry),
                    modifiers.single_for(seat, b, seat, b),
                ));
            }
            if b.card.aura.as_deref().is_some_and(|a| a.reanimates)
                && let Some(source) = super::control::Visit::of(b)
            {
                pending.extend(std::iter::repeat_n(
                    StackItem::ReanimateEnchanted(seat, source),
                    modifiers.single_for(seat, b, seat, b),
                ));
            }
            if let Some(mut rule) = b.card.sticker_entry
                && let Some(visit) = super::control::Visit::of(b)
            {
                if rule.max_tickets_from_x {
                    rule.put.max_tickets = Some(x);
                }
                pending.extend(std::iter::repeat_n(
                    StackItem::TicketSticker(seat, visit, rule),
                    modifiers.single_for(seat, b, seat, b),
                ));
            }
            if let Some((target, fee)) = b
                .enchanted
                .zip(b.card.aura.as_deref().and_then(|a| a.entry_tap_fee))
            {
                pending.extend(std::iter::repeat_n(
                    StackItem::AuraTap(seat, target, fee),
                    modifiers.single_for(seat, b, seat, b),
                ));
            }
            if b.card.heist_on_entry
                && let Some(target) = heist_target
            {
                pending.extend(std::iter::repeat_n(
                    StackItem::Heist(super::heist::Heist::new(seat, target, b)),
                    modifiers.single_for(seat, b, seat, b),
                ));
            }
        }
        for controller in self.turn_order() {
            let p = &self.players[controller as usize];
            if controller == seat && land && p.graveyard_has_land_triggers {
                let lands = entries
                    .iter()
                    .filter(|b| b.card.is_land())
                    .map(|b| modifiers.single(controller, false, seat, b))
                    .sum();
                for id in p
                    .graveyard
                    .iter()
                    .filter(|c| c.returns_on_land_entry)
                    .filter_map(|c| c.graveyard_id)
                {
                    self.stack.triggers(
                        controller,
                        std::iter::repeat_n(StackItem::ReturnOnLandEntry(controller, id), lands),
                    );
                }
            }
            if controller == seat && p.seen_enchantment_trigger {
                for host in &p.battlefield {
                    for (ability, rule) in host.card.enchantment_triggers.iter().enumerate() {
                        let super::enchantment_triggers::Event::Enters { other } = rule.event
                        else {
                            continue;
                        };
                        for b in entries.iter().filter(|b| {
                            b.card.has_type("Enchantment") && (!other || host.id != b.id)
                        }) {
                            let copies = modifiers.single_for(controller, host, seat, b);
                            if let Some(item) = rule.effect.stack(controller, host, ability) {
                                self.pending_triggers[controller as usize]
                                    .extend(std::iter::repeat_n(item, copies));
                            }
                        }
                    }
                }
            }
            if controller == seat && p.seen_batch_entry_trigger {
                for host in p
                    .battlefield
                    .iter()
                    .filter(|b| b.card.counter_on_token_batch)
                {
                    let tokens = entries.iter().filter(|b| b.card.is_token);
                    let count = u16::try_from(tokens.clone().count()).unwrap_or(u16::MAX);
                    let copies = modifiers.include_source(
                        modifiers.instances(controller, true, seat, tokens),
                        controller,
                        host,
                    );
                    self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                        StackItem::PutPlusCounters(controller, host.id, count),
                        copies,
                    ));
                }
                for host in p
                    .battlefield
                    .iter()
                    .filter(|b| b.card.artifact_entry_damage)
                {
                    let artifacts = entries.iter().filter(|b| b.card.has_type("Artifact"));
                    let damage = artifacts.clone().count();
                    let copies = modifiers.include_source(
                        modifiers.instances(controller, true, seat, artifacts),
                        controller,
                        host,
                    );
                    let source = super::damage::DamageSource::permanent(controller, host);
                    self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                        StackItem::DamagePlayer(
                            controller.opponent(),
                            u16::try_from(damage).unwrap_or(u16::MAX),
                            source,
                        ),
                        copies,
                    ));
                }
            }
            for (host, trigger) in p.battlefield.iter().flat_map(|b| {
                b.battlefield_entry_triggers()
                    .filter(|t| !t.group)
                    .map(move |t| (b, t))
            }) {
                if !trigger.condition_met(p)
                    || trigger
                        .required_cast_mana
                        .is_some_and(|condition| !condition.matches(host.card.cast_mana))
                    || trigger
                        .entering_controller_land_count
                        .is_some_and(|(compare, expected)| {
                            !compare.test(
                                i64::from(self.player(seat).land_entries_this_turn),
                                expected,
                            )
                        })
                {
                    continue;
                }
                for body in entries.iter().flat_map(|b| {
                    std::iter::repeat_n(b, modifiers.single_for(controller, host, seat, b))
                }) {
                    if trigger.from_graveyard && !body.entered_from_graveyard {
                        continue;
                    }
                    let same = controller == seat && host.id == body.id;
                    let creature = matches!(body.card.permanent, super::Permanent::Creature { .. });
                    let applies = match trigger.subject {
                        EntrySubject::This => same,
                        EntrySubject::ThisKicked => same && body.card.times_kicked > 0,
                        EntrySubject::ThisKickedWith(kind) => same && body.card.paid_kicker(kind),
                        EntrySubject::ThisCastByController => same && was_cast,
                        EntrySubject::Land => body.card.is_land(),
                        EntrySubject::ControlledLandType(kind) => {
                            controller == seat && body.card.has_type(kind.name())
                        }
                        EntrySubject::OtherControlledPermanent => controller == seat && !same,
                        EntrySubject::ControlledLand => body.card.is_land() && seat == controller,
                        EntrySubject::ControlledCreature => creature && seat == controller,
                        EntrySubject::ControlledEquipment => {
                            body.is_equipment() && seat == controller
                        }
                        EntrySubject::Matching(valid) => {
                            super::validity::battlefield_matches_in_game(
                                self,
                                body,
                                valid,
                                seat,
                                controller,
                                super::control::Visit::of(host),
                            )
                        }
                        EntrySubject::OtherCreature => creature && !same,
                        EntrySubject::OtherControlledUncastNontokenCreature => {
                            creature
                                && controller == seat
                                && !same
                                && !body.card.is_token
                                && !was_cast
                        }
                        EntrySubject::ThisOrOtherControlled(ty) => {
                            same || (controller == seat && body.card.has_type(ty))
                        }
                        EntrySubject::OtherControlled(ty) => {
                            controller == seat && !same && body.card.has_type(ty)
                        }
                        EntrySubject::OpposingCreature => creature && controller != seat,
                        EntrySubject::OtherControlledPowerAtLeast(min) => {
                            controller == seat
                                && !same
                                && body
                                    .power_toughness()
                                    .is_some_and(|(power, _)| power >= min)
                        }
                        EntrySubject::OtherControlledFlyingCreature => {
                            !same && controller == seat && creature && body.keywords().flying
                        }
                        EntrySubject::OtherControlledColorlessCreature => {
                            creature && controller == seat && !same && body.card.colors == 0
                        }
                    };
                    if applies {
                        if let Some(limit) = trigger.activation_limit
                            && self.entry_activation_counts.take(self.turn, host, limit, 1) == 0
                        {
                            break;
                        }
                        if let EntryAction::DrawIfEntrantMatches(draw, condition) = trigger.action {
                            self.pending_triggers[controller as usize].push(
                                StackItem::ConditionalEntryDraw(ConditionalEntryDraw {
                                    controller,
                                    entering_controller: seat,
                                    entrant: std::sync::Arc::new(body.clone()),
                                    source: super::control::Visit::of(host),
                                    draw,
                                    condition,
                                }),
                            );
                            continue;
                        }
                        if matches!(trigger.action, EntryAction::ManaForSharedCreatureTypes) {
                            if let Some(entrant) = super::control::Visit::of(body) {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::SharedCreatureTypeMana(
                                        super::entry_mana::SharedCreatureTypeMana {
                                            controller,
                                            entrant,
                                            optional: trigger.optional,
                                        },
                                    ),
                                );
                            }
                            continue;
                        }
                        if let EntryAction::AttachmentTransfer(rule) = trigger.action {
                            if let Some(pending) = super::attachment_transfer::Pending::entry(
                                controller, host, body, rule,
                            ) {
                                self.pending_triggers[controller as usize]
                                    .push(StackItem::AttachmentTransfer(pending));
                            }
                            continue;
                        }
                        if let EntryAction::Attach(rule) = trigger.action {
                            if let Some(pending) = super::targeted_permanents::Pending::attach(
                                controller, host, body, rule,
                            ) {
                                self.pending_triggers[controller as usize]
                                    .push(StackItem::TargetedPermanents(pending));
                            }
                            continue;
                        }
                        if let EntryAction::CopyCreature(rule) = trigger.action {
                            let mut copy = body.copiable_characteristics();
                            rule.apply(&mut copy);
                            self.pending_triggers[controller as usize].push(
                                StackItem::CopyCreatureSnapshot(
                                    controller,
                                    std::sync::Arc::new(copy),
                                ),
                            );
                            continue;
                        }
                        if let EntryAction::CopyEnteringPermanent(ref rule) = trigger.action {
                            if let Some(entrant) = super::control::Visit::of(body) {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::CopyEnteringPermanent(
                                        super::copy_tokens::EnteringCopy {
                                            controller,
                                            entrant,
                                            snapshot: std::sync::Arc::new(
                                                body.copiable_characteristics(),
                                            ),
                                            rule: rule.clone(),
                                        },
                                    ),
                                );
                            }
                            continue;
                        }
                        if let EntryAction::TargetCounters(count, own) = trigger.action {
                            self.pending_triggers[controller as usize].push(
                                StackItem::TargetedPermanents(
                                    super::targeted_permanents::Pending::counters(
                                        controller, host, count,
                                    )
                                    .with_controller_only(own)
                                    .with_optional_choice(trigger.optional),
                                ),
                            );
                            continue;
                        }
                        if let EntryAction::PayForCountersOnEntering {
                            cost,
                            kind,
                            matching,
                            otherwise,
                        } = trigger.action
                        {
                            if let Some(entrant) = super::control::Visit::of(body) {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::PayForEntryCounters {
                                        controller,
                                        entrant,
                                        cost,
                                        kind,
                                        matching,
                                        otherwise,
                                    },
                                );
                            }
                            continue;
                        }
                        if trigger.action == EntryAction::GiveToOpponent {
                            if let Some(visit) = super::control::Visit::of(host) {
                                self.pending_triggers[controller as usize]
                                    .push(StackItem::GiveToOpponent { controller, visit });
                            }
                            continue;
                        }
                        if let EntryAction::Modes(ref spec) = trigger.action {
                            if let Some(pending) = self.announce_entry_modes(
                                controller,
                                host,
                                spec,
                                trigger.needs_no_tapped_lands,
                            ) {
                                self.pending_triggers[controller as usize]
                                    .push(StackItem::TriggeredModes(pending));
                            }
                            continue;
                        }
                        if let EntryAction::SearchToHand(filter) = trigger.action {
                            self.pending_triggers[controller as usize].push(StackItem::HandSearch(
                                controller,
                                filter,
                                host.card.name,
                            ));
                            continue;
                        }
                        if let EntryAction::LandEntrySacrifice(rule) = trigger.action {
                            if let Some(source) = super::control::Visit::of(host) {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::LandEntrySacrifice(
                                        super::land_entry_sacrifice::Pending {
                                            controller,
                                            source,
                                            rule,
                                        },
                                    ),
                                );
                            }
                            continue;
                        }
                        if let EntryAction::Airbend(rule) = trigger.action {
                            if let Some(pending) = self.airbend_trigger(controller, host, rule) {
                                self.pending_triggers[controller as usize]
                                    .push(StackItem::Airbend(pending));
                            }
                            continue;
                        }
                        if let EntryAction::ImprintFromHand(filter) = trigger.action {
                            let source =
                                super::control::Visit::of(host).expect("imprint source in play");
                            self.pending_triggers[controller as usize]
                                .push(StackItem::ImprintFromHand(controller, source, filter));
                            continue;
                        }
                        if let EntryAction::ImprintLibraries(count) = trigger.action {
                            let Some(source) = super::control::Visit::of(host) else {
                                continue;
                            };
                            self.pending_triggers[controller as usize]
                                .push(StackItem::ImprintLibraries(source, count));
                            continue;
                        }
                        if trigger.action == EntryAction::BottomTargetGraveyard {
                            let opponent = controller.opponent();
                            let target = (!self.player(opponent).protected_until_next_turn)
                                .then_some(opponent);
                            self.pending_triggers[controller as usize]
                                .push(StackItem::BottomTargetGraveyard(target));
                            continue;
                        }
                        if let EntryAction::ExilePlayerGraveyard(rule) = trigger.action {
                            self.pending_triggers[controller as usize].push(
                                StackItem::ExilePlayerGraveyard(
                                    super::graveyard_exiler::PendingPlayer {
                                        controller,
                                        source: super::control::Visit::of(host),
                                        rule,
                                        target: None,
                                    },
                                ),
                            );
                            continue;
                        }
                        if let EntryAction::Blink(restriction) = trigger.action {
                            if let Some(blink) = self.blink_trigger(controller, host, restriction) {
                                self.blink_history.announce(self.turn, blink);
                                self.pending_triggers[controller as usize]
                                    .push(StackItem::Blink(blink));
                            }
                            continue;
                        }
                        if let EntryAction::RevealDiscard(rule) = trigger.action {
                            if let Some(victim) =
                                [controller.opponent(), controller].into_iter().find(|&s| {
                                    (!rule.opponents_only || s != controller)
                                        && !self.player(s).protected_until_next_turn
                                })
                            {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::RevealDiscard {
                                        caster: controller,
                                        victim,
                                        rule,
                                    },
                                );
                            }
                            continue;
                        }
                        if let EntryAction::TargetOpponent(effect) = trigger.action {
                            self.pending_triggers[controller as usize].push(
                                StackItem::TargetedOpponent(
                                    super::targeted_opponent::Pending::new(
                                        controller, host, effect,
                                    ),
                                ),
                            );
                            continue;
                        }
                        if matches!(trigger.action, EntryAction::PreventDamageToController) {
                            self.pending_triggers[controller as usize].push(
                                StackItem::PreventPlayerDamage(
                                    controller,
                                    host.card.game_id.map(|id| (host.card.name, id)),
                                    host.card.edition,
                                ),
                            );
                            continue;
                        }
                        if matches!(
                            trigger.action,
                            EntryAction::ReplaceHandCard
                                | EntryAction::PerpetualHandReplacement(_)
                                | EntryAction::HalfStartingLife
                        ) {
                            if let Some(effect) =
                                self.entry_card_target(controller, trigger.action.clone())
                            {
                                self.pending_triggers[controller as usize]
                                    .push(StackItem::EntryCard(effect));
                            }
                            continue;
                        }
                        if let EntryAction::MoveGraveyardCards(rule) = trigger.action {
                            self.pending_triggers[controller as usize].push(
                                StackItem::EntryGraveyard(
                                    super::entry_card_choice::GraveyardTrigger::new(
                                        controller,
                                        seat,
                                        super::control::Visit::of(host),
                                        rule,
                                    ),
                                ),
                            );
                            continue;
                        }
                        let pump = match trigger.action {
                            EntryAction::TargetPump(rule) => Some((rule, 0)),
                            EntryAction::ForestPump(forest) => Some((
                                super::batch_entry::TargetPump {
                                    power: forest.power,
                                    toughness: forest.toughness,
                                    beneficiary: Some(true),
                                    ..Default::default()
                                },
                                forest.other_forests,
                            )),
                            _ => None,
                        };
                        if let Some((rule, other_forests)) = pump {
                            let source = super::depths::PermanentRef {
                                controller,
                                id: host.id,
                            };
                            if let Some(target) = rule.choose(self, source, host.card.colors) {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::EntryPump(super::batch_entry::PumpTrigger {
                                        entering: body.id,
                                        source,
                                        target,
                                        colors: host.card.colors,
                                        rule,
                                        other_forests,
                                        optional: trigger.optional,
                                    }),
                                );
                            }
                            continue;
                        }
                        if trigger.action == EntryAction::HandPermanentUpToManaValue {
                            if caused_by != Some(host.id) || controller != seat {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::HandPermanentUpToValue {
                                        source: super::depths::PermanentRef {
                                            controller,
                                            id: host.id,
                                        },
                                        limit: body.card.printed_mana_value(),
                                    },
                                );
                            }
                            continue;
                        }
                        let targeted = match trigger.action {
                            EntryAction::RemoveCombatant => {
                                Some(super::targeted_permanents::Pending::combat(
                                    controller,
                                    host,
                                    super::targeted_permanents::CombatEffect::Remove,
                                ))
                            }
                            EntryAction::DestroyTarget(filter, regenerate) => {
                                Some(super::targeted_permanents::Pending::destruction(
                                    controller, host, filter, regenerate,
                                ))
                            }
                            EntryAction::TargetPermanent {
                                valid,
                                effect,
                                minimum,
                                maximum,
                            } => Some(super::targeted_permanents::Pending::entry_permanent(
                                controller, host, valid, effect, minimum, maximum,
                            )),
                            EntryAction::ExilePermanent => Some(
                                super::targeted_permanents::Pending::permanent(controller, host),
                            ),
                            EntryAction::ReturnOtherNonlands(maximum) => {
                                Some(super::targeted_permanents::Pending::return_other_nonlands(
                                    controller, host, maximum,
                                ))
                            }
                            _ => None,
                        };
                        if let Some(pending) = targeted {
                            self.pending_triggers[controller as usize].push(
                                StackItem::TargetedPermanents(
                                    pending.with_optional_choice(trigger.optional),
                                ),
                            );
                            continue;
                        }
                        if let EntryAction::TargetedDamage(rule, threshold) = trigger.action {
                            self.pending_triggers[controller as usize].push(
                                StackItem::EntryDamage(
                                    rule.pending(controller, host)
                                        .with_optional_choice(trigger.optional)
                                        .with_land_threshold(threshold, body),
                                ),
                            );
                            continue;
                        }
                        if trigger.action == EntryAction::EnteringPowerDamage {
                            let damage = super::entry_damage::Pending::entering_power(seat, body);
                            self.pending_triggers[controller as usize].push(
                                StackItem::EnteringPowerDamage(controller.opponent(), damage),
                            );
                            continue;
                        }
                        let damage = match trigger.action {
                            EntryAction::CountedPlayerDamage(rule) => {
                                Some(StackItem::CountedPlayerDamage(
                                    controller,
                                    rule,
                                    super::damage::DamageSource::permanent(controller, host),
                                ))
                            }
                            EntryAction::DamageOpponents(n) => Some(StackItem::DamageOpponents(
                                controller,
                                n,
                                super::damage::DamageSource::permanent(controller, host),
                            )),
                            EntryAction::DamageEnteringController(n) => {
                                Some(StackItem::DamagePlayer(
                                    seat,
                                    n,
                                    super::damage::DamageSource::permanent(controller, host),
                                ))
                            }
                            _ => None,
                        };
                        if let Some(damage) = damage {
                            self.pending_triggers[controller as usize].push(damage);
                            continue;
                        }
                        if let EntryAction::CounterStack { targets, optional } = trigger.action {
                            if let Some((owner, target)) =
                                self.entry_counter_target(controller, targets)
                            {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::EntryCounter {
                                        targets,
                                        target,
                                        optional,
                                        controller,
                                        owner,
                                    },
                                );
                            }
                            continue;
                        }
                        if trigger.action == EntryAction::PhaseUntilLeaves {
                            if let Some(target) =
                                self.phasing_entry_target(controller, host.card.colors)
                            {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::PhaseUntilLeaves {
                                        actor: controller,
                                        source: super::depths::PermanentRef {
                                            controller,
                                            id: host.id,
                                        },
                                        target,
                                        colors: host.card.colors,
                                    },
                                );
                            }
                            continue;
                        }
                        if trigger.action == EntryAction::ExileOpposingNonland {
                            if let Some(target) =
                                self.exile_entry_target(controller, host.card.colors)
                            {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::ExileUntilLeaves {
                                        seat: controller,
                                        source: host.id,
                                        colors: host.card.colors,
                                        target,
                                    },
                                );
                            }
                            continue;
                        }
                        if matches!(trigger.action, EntryAction::MillThroughLand) {
                            let target = self.mill_outlet_target(controller, &host.card);
                            self.pending_triggers[controller as usize]
                                .push(StackItem::MillToLand { controller, target });
                            continue;
                        }
                        if let EntryAction::TransformOnLandCount(count) = trigger.action {
                            if let Some(visit) = super::control::Visit::of(host) {
                                self.pending_triggers[controller as usize].push(
                                    StackItem::Transform(
                                        visit,
                                        host.transforms,
                                        Some((controller, count)),
                                    ),
                                );
                            }
                            continue;
                        }
                        let linked_exile =
                            trigger.action == EntryAction::ExileOtherControlledPermanents;
                        let entry = StackItem::Entry {
                            controller,
                            source: host.card.game_id.map(|id| (host.card.name, id)),
                            source_visit: (host.is_battle()
                                || linked_exile
                                || matches!(
                                    trigger.action,
                                    EntryAction::CountersOnSource { .. }
                                        | EntryAction::CountersOnEnchanted(_)
                                        | EntryAction::EquipNewToken(_)
                                        | EntryAction::CountersThenMillForX
                                        | EntryAction::AnimateSource(_)
                                        | EntryAction::UntapSource
                                        | EntryAction::RollDice(_)
                                        | EntryAction::Explore { entrant: false, .. }
                                        | EntryAction::PumpSource(..)
                                ))
                            .then(|| super::control::Visit::of(host))
                            .flatten(),
                            entering_controller: seat,
                            entering: body.id,
                            entrant_visit: match trigger.action {
                                EntryAction::Explore { entrant: true, .. } => {
                                    super::control::Visit::of(body)
                                }
                                _ => None,
                            },
                            edition: host.card.edition,
                            trigger: trigger.clone(),
                            x: if same { x } else { 0 },
                            kicks: host.card.times_kicked,
                            cast_treasure: host.card.cast_mana.treasure_count(),
                        };
                        let item = if linked_exile
                            && !trigger.optional
                            && let Some(id) = host.card.game_id
                        {
                            StackItem::MandatoryTrigger(
                                super::stack::TriggerKey::ExileOtherControlledPermanents(id),
                                Box::new(entry),
                            )
                        } else {
                            entry
                        };
                        self.pending_triggers[controller as usize].push(item);
                    }
                }
            }
        }
    }
    pub(super) fn land_to_return(&self, controller: Seat, entering: u64) -> Option<u64> {
        let lands = self
            .player(controller)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land());
        lands
            .clone()
            .max_by_key(|b| {
                let aura_score: i32 = [controller, controller.opponent()]
                    .into_iter()
                    .map(|seat| {
                        let n = self
                            .player(seat)
                            .battlefield
                            .iter()
                            .filter(|a| a.attached_to == Some(b.id) && a.card.has_type("Aura"))
                            .count() as i32;
                        if seat == controller { -5 * n } else { 5 * n }
                    })
                    .sum();
                let score = 2 * i32::from(b.tapped) + i32::from(b.card.has_type("Basic"))
                    - 4 * i32::from(b.card.has_type("Creature"))
                    + aura_score;
                let duplicates = lands
                    .clone()
                    .filter(|candidate| {
                        candidate.id != entering && candidate.card.name == b.card.name
                    })
                    .count();
                (b.id != entering, score, duplicates, std::cmp::Reverse(b.id))
            })
            .map(|b| b.id)
    }
    pub(super) fn untap_land(&mut self, r: super::depths::PermanentRef) {
        if let Some(b) = self.players[r.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == r.id)
        {
            b.untap(&mut self.events);
        }
    }
    pub(super) fn untap_preferred_lands(&mut self, controller: Seat, limit: u16) {
        let player = self.player(controller);
        let mut lands: Vec<_> = player
            .battlefield
            .iter()
            .filter(|b| b.tapped && b.card.is_land())
            .map(|b| {
                (
                    std::cmp::Reverse(player.effective_mana(&b.card).map_or(0, |a| a.amount)),
                    b.id,
                )
            })
            .collect();
        lands.sort_unstable();
        for (_, id) in lands.into_iter().take(usize::from(limit)) {
            self.untap_land(super::depths::PermanentRef { controller, id });
        }
    }

    /// Choose distinct lands at resolution. Any number up to the printed maximum is legal.
    pub fn resolve_untap_lands(
        &mut self,
        choices: &[super::depths::PermanentRef],
    ) -> Result<(), &'static str> {
        let limit = match self.stack.last() {
            Some(StackItem::UntapLands(_, limit)) => *limit,
            Some(StackItem::Entry { trigger, .. })
                if let EntryAction::UntapLandsUpTo(limit) = trigger.action =>
            {
                limit
            }
            _ => return Err("expected a land untap trigger"),
        };
        if choices.len() > usize::from(limit)
            || choices.iter().enumerate().any(|(i, &r)| {
                choices[..i].contains(&r)
                    || !self
                        .permanent_by_ref(r)
                        .is_some_and(|b| b.tapped && b.card.is_land())
            })
        {
            return Err("choose distinct tapped lands up to the allowed number");
        }
        self.stack.pop();
        for &r in choices {
            self.untap_land(r);
        }
        self.check_losses();
        Ok(())
    }
    /// Choose a land at resolution. The choice is mandatory while a land is available.
    pub fn resolve_return_land(
        &mut self,
        choice: Option<super::depths::PermanentRef>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Entry {
            controller,
            entering_controller,
            trigger,
            ..
        }) = self.stack.last()
        else {
            return Err("expected a land return trigger");
        };
        let Some(seat) = trigger
            .action
            .land_return_chooser(*controller, *entering_controller)
        else {
            return Err("expected a land return trigger");
        };
        let mut lands = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land());
        if !match choice {
            Some(r) => r.controller == seat && lands.any(|b| b.id == r.id),
            None => lands.next().is_none(),
        } {
            return Err("choose a land you control");
        }
        self.stack.pop();
        if let Some(r) = choice {
            self.move_from_battlefield(seat, r.id, super::Destination::Hand)?;
        } else {
            self.check_losses();
        }
        Ok(())
    }
    pub fn resolve_optional_entry_life(&mut self, accept: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Entry {trigger,..}) if trigger.optional_life)
        {
            return Err("expected optional entry life trigger");
        }
        if accept {
            self.resolve_top()
        } else {
            self.stack.pop();
            self.check_losses();
            Ok(())
        }
    }
    pub(crate) fn make_tokens(
        &mut self,
        caster: Seat,
        host_edition: &str,
        effect: TokenEffect<'a>,
        x: u16,
    ) -> Result<(), &'static str> {
        let controller = if effect.opponent {
            caster.opponent()
        } else {
            caster
        };
        let n = match effect.count {
            TokenCount::Fixed(n) => usize::from(n),
            TokenCount::ControllerLife => self.player(caster).life.max(0) as usize,
            TokenCount::ControllerExperience => usize::from(self.player(caster).experience),
            TokenCount::PaidX | TokenCount::CombatDamage => usize::from(x),
            TokenCount::Controlled(ty) => self
                .player(caster)
                .battlefield
                .iter()
                .filter(|b| b.card.has_type(ty))
                .count(),
        };
        let count = self.token_count(controller, n)?;
        self.create_token_batch(controller, host_edition, effect, count)
    }

    pub(super) fn investigate(
        &mut self,
        player: Seat,
        edition: &str,
        times: usize,
    ) -> Result<(), &'static str> {
        // Each investigation creates its own group of tokens, including replacement effects.
        for _ in 0..times {
            self.make_tokens(player, edition, CLUE, 0)?;
        }
        Ok(())
    }

    pub(super) fn make_tokens_for_each_opponent(
        &mut self,
        controller: Seat,
        edition: &str,
        effect: TokenEffect<'a>,
    ) -> Result<(), &'static str> {
        let TokenCount::Fixed(amount) = effect.count else {
            return Err("expected fixed token counts");
        };
        let opponents: Vec<_> = self.opponents(controller).collect();
        let mut cards: [Vec<Card<'a>>; Seat::MAX] = Default::default();
        for seat in opponents {
            let count = self.token_count(seat, usize::from(amount))?;
            if count > 0 {
                for script in effect.scripts() {
                    let card = self.token_prototype(script, edition, seat)?;
                    cards[seat as usize].extend(std::iter::repeat_n(card, count));
                }
            }
        }
        self.enter_simultaneously(cards, [EntryOrigin::Token; Seat::MAX], effect.tapped);
        Ok(())
    }

    /// Choose a newly created token for each equipment. Each pair is the equipment ID and
    /// the zero-based index among its legal tokens in battlefield order.
    pub fn resolve_token_attachments(
        &mut self,
        choices: &[(u64, usize)],
    ) -> Result<(), &'static str> {
        let is_token_attachment = match self.stack.last() {
            Some(StackItem::EquipCreatedToken(..)) => true,
            Some(StackItem::Entry { trigger, .. }) => {
                matches!(trigger.action, EntryAction::EquipNewToken(_))
            }
            _ => false,
        };
        if !is_token_attachment {
            return Err("expected token attachment ability");
        }
        let mut next = self.clone();
        next.resolve_top_choices(super::ResolutionChoice::TokenAttachments(choices), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn equip_new_token(
        &mut self,
        controller: Seat,
        edition: &str,
        effect: TokenEffect<'a>,
        source: Option<super::control::Visit>,
        choice: super::ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        use super::{ResolutionChoice, depths::PermanentRef};
        let first = self.player(controller).next_permanent;
        self.make_tokens(controller, edition, effect, 0)?;
        let choices = match choice {
            ResolutionChoice::TokenAttachments(choices) => Some(choices),
            _ => None,
        };
        let Some(source) = source.and_then(|visit| visit.find(self)) else {
            return if choices.is_none_or(|choices| choices.is_empty()) {
                Ok(())
            } else {
                Err("equipment left the battlefield")
            };
        };
        let mut legal = self
            .player(controller)
            .battlefield
            .iter()
            .filter(|b| b.id >= first && b.card.is_token)
            .map(|b| PermanentRef {
                controller,
                id: b.id,
            })
            .filter(|&target| self.gear_can_attach(source, target))
            .peekable();
        let index = match choices {
            None => 0,
            Some([]) if legal.peek().is_none() => return Ok(()),
            Some(&[(id, index)]) if id == source.id => index,
            _ => return Err("expected one choice for the entering equipment"),
        };
        if let Some(target) = legal.nth(index) {
            self.attach_gear(source, target);
        } else if choices.is_some() {
            return Err("invalid token attachment choice");
        }
        Ok(())
    }

    pub(super) fn equip_created_token(
        &mut self,
        seat: Seat,
        edition: &str,
        ability: super::TokenAbility<'a>,
        choices: Option<&[(u64, usize)]>,
    ) -> Result<(), &'static str> {
        let names = ability
            .attach_named_equipment
            .ok_or("missing equipment list")?;
        let mut equipment = Vec::new();
        for clause in names.split(',') {
            let name = clause
                .strip_prefix("Equipment.YouCtrl+named")
                .ok_or("invalid equipment list")?;
            let before = equipment.len();
            equipment.extend(
                self.player(seat)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.has_type("Equipment") && b.card.is_named(name))
                    .map(|b| b.id),
            );
            if before == equipment.len() {
                return if choices.is_none_or(|c| c.is_empty()) {
                    Ok(())
                } else {
                    Err("no equipment tokens to attach")
                };
            }
        }
        let owner = if ability.effect.opponent {
            seat.opponent()
        } else {
            seat
        };
        let first = self.player(owner).next_permanent;
        self.make_tokens(seat, edition, ability.effect, 0)?;
        let mut assigned = 0;
        for id in equipment {
            let Some(source) = self
                .player(seat)
                .battlefield
                .iter()
                .position(|b| b.id == id)
            else {
                continue;
            };
            let gear = &self.player(seat).battlefield[source];
            if gear.power_toughness().is_some() {
                continue;
            }
            let colors = gear.card.colors;
            let mut legal = self
                .player(owner)
                .battlefield
                .iter()
                .filter(|b| {
                    b.id >= first
                        && b.card.is_token
                        && b.power_toughness().is_some()
                        && !b.keywords().protected_from(colors)
                })
                .map(|b| b.id)
                .peekable();
            if legal.peek().is_none() {
                continue;
            }
            let index = match choices {
                Some(c) => {
                    c.iter()
                        .find(|(gear, _)| *gear == id)
                        .ok_or("missing equipment choice")?
                        .1
                }
                None => 0,
            };
            let target = legal.nth(index).ok_or("invalid token attachment choice")?;
            self.player_mut(seat).battlefield[source].attach_equipment(
                seat,
                super::depths::PermanentRef {
                    controller: owner,
                    id: target,
                },
            );
            assigned += 1;
        }
        if choices.is_some_and(|c| c.len() != assigned) {
            return Err("unexpected equipment choice");
        }
        Ok(())
    }

    pub(super) fn create_token_batch(
        &mut self,
        controller: Seat,
        edition: &str,
        effect: TokenEffect<'a>,
        count: usize,
    ) -> Result<(), &'static str> {
        if count == 0 {
            return Ok(());
        }
        let mut scripts = effect.scripts();
        let first = self.token_prototype(
            scripts.next().ok_or("missing token script")?,
            edition,
            controller,
        )?;
        let Some(second) = scripts.next() else {
            self.enter_permanents(controller, first, effect.tapped, count, EntryOrigin::Token);
            return Ok(());
        };
        // Apply replacements against the pre-entry board and observe all token kinds in one event.
        let mut cards: [Vec<Card<'a>>; Seat::MAX] = Default::default();
        let group = &mut cards[controller as usize];
        group.extend(std::iter::repeat_n(first, count));
        for id in std::iter::once(second).chain(scripts) {
            let token = self.token_prototype(id, edition, controller)?;
            group.extend(std::iter::repeat_n(token, count));
        }
        self.enter_simultaneously(cards, [EntryOrigin::Token; Seat::MAX], effect.tapped);
        Ok(())
    }
}
