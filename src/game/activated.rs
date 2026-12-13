use super::{
    Card, EquipPayment, Game, InPlay, Outcome, Seat, Target, artifact_attachments::AttachKind,
    cauldron::Definition, depths::PermanentRef,
};
use crate::game::ability_loss::TemporaryKeyword;
use crate::mana::ManaCost;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenCount<'a> {
    Fixed(u16),
    Controlled(&'a str),
    ControllerLife,
    ControllerExperience,
    PaidX,
    CombatDamage,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenEffect<'a> {
    pub script: &'a str,
    pub count: TokenCount<'a>,
    pub opponent: bool,
    pub tapped: bool,
}
impl<'a> TokenEffect<'a> {
    pub(crate) fn scripts(self) -> impl Iterator<Item = &'a str> {
        self.script.split(',').map(str::trim)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenAbility<'a> {
    pub effect: TokenEffect<'a>,
    pub cost: ManaCost,
    pub tap: bool,
    pub sacrifice: bool,
    pub attach_named_equipment: Option<&'a str>,
    pub sorcery_speed: bool,
    pub mill: u16,
    pub ai_never: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastTriggerAction<'a> {
    PersistentMana(u8),
    DamageOpponent(u16),
    CasterLosesLife(u16),
    Drain {
        loss: u16,
        gain: u16,
    },
    Draw(u16),
    GainLife(u16),
    Pump(i32, i32),
    PumpAndUntap {
        power: i32,
        toughness: i32,
    },
    OptionalLoot {
        draw: u16,
        discard: u16,
    },
    PumpForGenericCost,
    Tokens(TokenEffect<'a>),
    Investigate(u16),
    Counters(super::StatCounter, u16),
    NoteCreatureType,
    GrantBloodthirst(u16),
    Select(super::LibrarySelection),
    ImprintCastSpell,
    PossibilityStorm,
    Counter(super::CastCounterFollowUp),
    CounterUnlessPaid(u16),
    RevealForCounter {
        optional: bool,
    },
    CounterThenTokens {
        effect: TokenEffect<'a>,
        amount: CastTokenAmount,
        for_caster: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelfCastZoneAction<'a> {
    FetchLand(super::BasicLandSearch),
    TargetPermanent {
        valid: &'a str,
        effect: super::EntryPermanentEffect,
        minimum: u16,
        maximum: u16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SelfCastZoneTrigger<'a> {
    pub(crate) kicker: CastKickerCondition,
    pub(crate) action: SelfCastZoneAction<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CastKickerCondition {
    None,
    Any,
    Specific(super::KickerKind),
}

impl CastKickerCondition {
    fn matches(self, card: &Card) -> bool {
        match self {
            Self::None => true,
            Self::Any => card.times_kicked > 0,
            Self::Specific(kind) => card.paid_kicker(kind),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastTokenAmount {
    ManaValue,
    ManaSpent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpellTriggerEvent {
    Cast,
    Copy,
    CastOrCopy,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastTriggerPlayer {
    Any,
    Controller,
    Opponent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastTrigger<'a> {
    pub event: SpellTriggerEvent,
    pub valid_types: &'a str,
    pub caster: CastTriggerPlayer,
    pub opponent_turn: bool,
    pub action: CastTriggerAction<'a>,
}

impl CastTrigger<'_> {
    pub(super) fn observes_copies(self) -> bool {
        self.event != SpellTriggerEvent::Cast
    }
}

#[derive(Clone, Copy)]
struct SpellEvent<'c, 'a> {
    caster: Seat,
    card: &'c super::Card<'a>,
    cast: Option<(super::CastFrom, u64)>,
}

impl<'a> super::Card<'a> {
    pub(super) fn cast_triggers(&self) -> impl Iterator<Item = CastTrigger<'a>> + '_ {
        self.on_cast.iter().copied().chain(
            self.sticker_abilities()
                .filter(|_| !self.intrinsic_abilities_removed)
                .filter_map(|sticker| sticker.cast_trigger),
        )
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Equipment {
    pub equip_cost: ManaCost,
    pub power: u16,
    pub toughness: u16,
    pub grants: EquipmentKeywords,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EquipmentKeywords {
    pub shroud: u16,
    pub hexproof: u16,
    pub haste: bool,
    pub unblockable: bool,
    pub first_strike: bool,
    pub double_strike: bool,
    pub trample: bool,
    pub vigilance: bool,
    pub reach: bool,
    pub menace: bool,
    pub deathtouch: bool,
    pub lifelink: bool,
    pub indestructible: bool,
    pub flying: bool,
}
impl EquipmentKeywords {
    pub(crate) fn add(&mut self, other: Self) {
        self.shroud = self.shroud.saturating_add(other.shroud);
        self.hexproof = self.hexproof.saturating_add(other.hexproof);
        self.haste |= other.haste;
        self.unblockable |= other.unblockable;
        self.first_strike |= other.first_strike;
        self.double_strike |= other.double_strike;
        self.trample |= other.trample;
        self.vigilance |= other.vigilance;
        self.reach |= other.reach;
        self.menace |= other.menace;
        self.deathtouch |= other.deathtouch;
        self.lifelink |= other.lifelink;
        self.indestructible |= other.indestructible;
        self.flying |= other.flying;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawCount {
    Fixed(u16),
    ControlledColors,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawAbility {
    pub targeted: bool,
    pub threshold: bool,
    pub tap: bool,
    pub life: u16,
    pub cost: ManaCost,
    pub sacrifice: bool,
    pub cards: DrawCount,
    pub discard_after: u16,
    pub placement: Option<super::hand_entry::Placement>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelfPump {
    pub activation_limit: Option<u16>,
    pub cost: ManaCost,
    pub sacrifice_artifact: bool,
    pub power: u16,
    pub toughness: u16,
    pub skip_turns: u16,
}

struct PumpPayment {
    rule: SelfPump,
    mana: super::PaymentPlan,
    donor: Option<Definition>,
    sacrifice: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeathSacrifice {
    OtherPlayers,
    Opponents,
}

#[derive(Clone, Debug)]
pub(super) enum StackItem<'a> {
    SourcedAbility(super::stack::AbilityOrigin, Box<StackItem<'a>>),
    Investigate(Seat, &'a str, u16),
    CopyActivation(super::copy_activation::Pending<'a>),
    DiceTrigger(super::dice::Pending<'a>),
    RollDice {
        controller: Seat,
        source: Option<super::control::Visit>,
        edition: &'a str,
        plan: std::sync::Arc<super::dice::Plan<'a>>,
        treasure_mana: u16,
    },
    ChooseIgnoredDie {
        chooser: Seat,
        roller: Seat,
    },
    OpenAttractions(Seat, u16),
    PersistentMana(Seat, u8),
    BattleDefeated(super::battle::Defeated),
    MandatoryTrigger(super::stack::TriggerKey, Box<StackItem<'a>>),
    NoteCreatureType(super::noted_types::Note),
    CastMill(Seat, super::player_ability::CastMill),
    Loyalty(super::loyalty::Pending<'a>),
    SacrificeDrain(super::loyalty::Drain),
    RemoveDelayedTokens(super::copy_tokens::DelayedTokens),
    ScheduleGraveyardReturn(Seat, super::graveyard_triggers::DelayedReturn),
    EndStepGraveyardReturn(Seat, super::graveyard_triggers::DelayedReturn),
    UntapLands(Seat, u16),
    DamageAttackedWalker(Seat, u64, u16, super::damage::DamageSource),
    ArtifactControl(super::artifact_control::Pending),
    CopySelfToken(super::copy_tokens::Pending<'a>),
    CopyCreatureSnapshot(Seat, std::sync::Arc<Card<'a>>),
    CopyEnteringPermanent(super::copy_tokens::EnteringCopy<'a>),
    ReturnTransformed(Seat, super::control::Visit, &'a str, TokenEffect<'a>),
    Saddle(super::depths::PermanentRef),
    Station(super::tap_creatures::StationPayment),
    CombatLoot(Seat),
    CastLoot {
        seat: Seat,
        draw: u16,
        discard: u16,
    },
    PumpAndUntap {
        seat: Seat,
        power: i32,
        toughness: i32,
    },
    WithdrawAttacker(super::control::Visit),
    DrawToWithdraw(Seat, super::control::Visit),
    Animate(
        super::depths::PermanentRef,
        std::sync::Arc<super::animation::Animation<'a>>,
    ),
    VaultAction(super::vault::Pending<'a>),
    ProtectPlayer(Seat),
    TriggeredModes(super::modal::TriggeredModes<'a>),
    EntryPump(super::batch_entry::PumpTrigger),
    HandPermanentUpToValue {
        source: super::depths::PermanentRef,
        limit: u32,
    },
    AuraTap(Seat, super::depths::PermanentRef, super::ManaCost),
    ReanimateEnchanted(Seat, super::control::Visit),
    CutLibraries(u16),
    ReturnBeheld(super::behold::Exiled),
    GraveyardSpellCopies(Box<super::graveyard_spell_copies::Pending>),
    LootAndStun(super::stun::Entry),
    StunTargets(super::stun::Targets),
    CastMassReturn(Seat, super::control::Visit),
    AttackMill {
        source: u64,
        target: Seat,
        count: u16,
    },
    ExileCopyOrigin(super::cauldron::GraveyardCard),
    UpkeepCopy(super::entry_copy::UpkeepCopy),
    GraveyardShuffle(Seat, super::GraveyardShuffle, Option<u64>),
    BottomTargetGraveyard(Option<Seat>),
    ExilePlayerGraveyard(super::graveyard_exiler::PendingPlayer),
    TargetedOpponent(super::targeted_opponent::Pending<'a>),
    CastExtraTurns(Seat, u16),
    Annihilator(Seat, u16),
    ExertExtraCombat(Seat, super::control::Visit),
    SacrificeReanimated(super::control::Visit),
    Oath(Seat),
    BecomeMonarch(Seat),
    TakeInitiative(Seat, &'a str),
    VentureUndercity(Seat),
    UndercityRoom(super::initiative::RoomAbility),
    ExploreReward(
        Seat,
        super::control::Visit,
        super::explore::RewardEffect<'a>,
    ),
    CauldronExile(super::cauldron::Exile),
    CauldronCounter(super::cauldron::Exile, u64),
    TopDraw(super::depths::PermanentRef),
    ExileLibraryTop(Seat),
    Rearrange(Seat, u16),
    DamagePlayer(Seat, u16, super::damage::DamageSource),
    DamageReceived(super::damage_received::Pending<'a>),
    DamageOpponents(Seat, u16, super::damage::DamageSource),
    CountedPlayerDamage(
        Seat,
        super::CountedPlayerDamage<'a>,
        super::damage::DamageSource,
    ),
    RevealTopForLife(Seat),
    PeekTransform(Seat, super::control::Visit, u64),
    Madness(Seat, u64),
    DiscardPump(Seat, u64, super::madness::DiscardPump, super::Color),
    DrawDiscard {
        seat: Seat,
        draw: u16,
        discard: u16,
        targeted: bool,
    },
    DiscardForText(Seat),
    CombatDraws(Seat, Seat, u16),
    SacrificeCreature(Seat),
    StateSacrifice(Seat, super::control::Visit),
    DeathSacrifice(Seat, DeathSacrifice),
    SacrificeUnlessLand(Seat, u64),
    UpkeepLifeTutor(Seat, &'a str, u16),
    PhaseSacrifice(super::phase_sacrifice::Pending<'a>),
    PhaseTrigger(Box<super::phase_trigger::Pending<'a>>),
    DonateCreature(super::donation::Pending),
    GiveToOpponent {
        controller: Seat,
        visit: super::control::Visit,
    },
    SkipOpponentsStep(Seat, super::skipped_step::Pending<'a>),
    SelfPumpWithSkip {
        controller: Seat,
        host: super::control::Visit,
        power: u16,
        toughness: u16,
        skip: super::skipped_step::Pending<'a>,
    },
    StickerAttackTap(Seat, super::control::Visit, crate::sticker::AttackTap),
    ModifyStatsOnVisit(super::control::Visit, i32, i32),
    RemoveStatCounters(super::control::Visit, super::StatCounter, u16),
    GrantFlyingOnVisit(super::control::Visit),
    PumpForBlockers(super::control::Visit),
    Bolster(Seat, u16),
    StickerAttack(
        Seat,
        super::control::Visit,
        crate::sticker::AttackEffect<'a>,
    ),
    TicketSticker(Seat, super::control::Visit, super::stickers::Entry),
    StickerAttackLetter(super::control::Visit),
    SetStickerStats(Seat, super::control::Visit),
    Meld(super::meld::Trigger<'a>),
    DoorKey(Seat, super::control::Visit, u8),
    DoorTargets(super::rooms::DoorTargets),
    PumpUntilEndOfTurn(super::control::Visit, i32, i32, bool),
    DoorDraw(Seat, u16, u16),
    AloneDeathtouch(super::control::Visit, i32),
    ArtifactRecursion(super::artifact_recursion::Pending),
    Burden(super::ring::Burden),
    PeekSlowtrip {
        seat: Seat,
        target: Seat,
    },
    Spell(Box<super::Spell<'a>>),
    CopyOnCast {
        original: Box<super::Spell<'a>>,
        count: usize,
    },
    Counter(u64),
    CounterUnlessPaid {
        controller: Seat,
        id: u64,
        fee: u16,
    },
    CounterOnCast {
        controller: Seat,
        id: u64,
        source: super::control::Visit,
        follow_up: super::CastCounterFollowUp,
    },
    RevealForCounter {
        controller: Seat,
        id: u64,
        optional: bool,
    },
    CounterThenTokens {
        id: u64,
        recipient: Seat,
        edition: &'a str,
        effect: TokenEffect<'a>,
    },
    CyclingCounter {
        controller: Seat,
        target: Target,
        rule: super::CyclingCounter,
    },
    EntryCounter {
        targets: super::CounterTargets,
        target: Target,
        optional: bool,
        controller: Seat,
        owner: Seat,
    },
    PactPayment(Seat, super::pact::PactCost<'a>),
    WinAtLife(Seat, i32),
    ActivatedSelection(Seat, super::LibrarySelection),
    EntryDamage(super::entry_damage::Pending<'a>),
    EnteringPowerDamage(Seat, super::entry_damage::Pending<'a>),
    Damage(Target, u16, super::damage::DamageSource),
    Prevent(Target, u16, super::damage::DamageSource),
    DamageAll(u16, super::damage::DamageSource),
    Draw(Seat, u16),
    DrawLifeLoss {
        controller: Seat,
        drawer: Seat,
        amount: u16,
    },
    PayForDeathDraw(Seat, super::ManaCost, u16),
    PayForEntryCounters {
        controller: Seat,
        entrant: super::control::Visit,
        cost: ManaCost,
        kind: &'a str,
        matching: u16,
        otherwise: u16,
    },
    DrawThenPlace(Seat, u16, super::hand_entry::Placement),
    RefillHand(Seat, u16),
    TargetedPermanents(super::targeted_permanents::Pending<'a>),
    AttachmentTransfer(super::attachment_transfer::Pending<'a>),
    DiscardHand(Seat),
    HandSearch(Seat, super::hand_search::Filter<'a>, &'a str),
    Forecast(Seat, u16, bool),
    CombatGraveyardReturn(Seat, u64),
    GraveyardEntryReturn(Seat, u64, super::control::Visit),
    Channel(super::channel::Pending<'a>),
    Ninjutsu(super::ninjutsu::Pending),
    CombatHit(super::ninjutsu::Hit, Seat, u16),
    CombatExileUntilNonland(super::combat_hit::ExileUntilNonland<'a>),
    DamageLifeLossTransform(super::damage::LifeLossTransform),
    ProtectOtherAttackers(super::control::Visit),
    Bloodrush(super::bloodrush::Pending),
    ZoneCounters(super::zone_counter::Pending),
    SplitDamage(super::split_damage::Pending<'a>),
    SpellReturn(
        Seat,
        Option<(&'a str, super::card_identity::CardId)>,
        &'a str,
    ),
    Monstrosity(Seat, u64, u16),
    LibraryMana(super::library_mana::Pending),
    MillToLand {
        controller: Seat,
        target: Seat,
    },
    FetchLand(Seat, super::BasicLandSearch, u16),
    LandEntrySacrifice(super::land_entry_sacrifice::Pending),
    LandPlayTrigger(super::land_play::Pending),
    LibraryTutor(Seat, super::LibraryTutor<'a>, &'a str),
    FindCreaturesWithinBudget(Seat, u16),
    FetchLandTapped(Seat),
    CumulativeUpkeep(
        Seat,
        super::control::Visit,
        std::sync::Arc<super::cumulative_upkeep::Cost>,
    ),
    Fade(super::depths::PermanentRef),
    FadeExile(super::fading::Exile),
    ReturnLinkedExile(super::depths::PermanentRef, Option<super::control::Visit>),
    CounterLandAction(super::depths::PendingAction),
    SacrificeForToken(Seat, u64, &'a str, TokenEffect<'a>),
    PhaseUntilLeaves {
        actor: Seat,
        source: super::depths::PermanentRef,
        target: super::depths::PermanentRef,
        colors: u8,
    },
    ExileUntilLeaves {
        seat: Seat,
        source: u64,
        colors: u8,
        target: u64,
    },
    UpkeepCharge(Seat, u64),
    UpkeepStorage(super::control::Visit),
    UpkeepTime(Seat, u64),
    ShuffleHandAndGraveyard(Seat, u16),
    Heist(super::heist::Heist<'a>),
    SuspendUpkeep(Seat, u64),
    SuspendCast(Seat, u64),
    Rebound(Seat, u64),
    SuspendOnDeath(Option<super::cauldron::GraveyardCard>, u16),
    ReturnDyingCard(Option<super::cauldron::GraveyardCard>, bool),
    Cascade(Seat, u32),
    HandEntry(super::hand_entry::PendingEntry),
    SacrificePermanent(Seat, u64),
    ExileAtEnd(Seat, u64),
    DelayedCast(Seat, u64, super::Destination),
    ReturnExiledToGraveyard(super::exile_grant::ExileGroup),
    PlayerAbility(Seat, super::player_ability::Effect),
    RepeatMill(super::player_ability::RepeatMill),
    GraveyardAbility(super::graveyard_ability::Pending<'a>),
    GraveyardRecovery(super::graveyard_recovery::Pending<'a>),
    TriggeredRecovery(super::death_recovery::Pending<'a>),
    LifeGainRecovery(super::life_recovery::Pending),
    LifeChange(super::life_trigger::Pending<'a>),
    GrantAttackerFlying(Seat, u64, u8),
    DrawForColors(Seat),
    ReturnWhenMilled(Seat, u64),
    UpkeepGraveyardReturn(Seat, u64, u8),
    ReturnOnLandEntry(Seat, u64),
    ReturnTappedOnCast(Seat, u64),
    Regenerate(Seat, u64),
    Protection(super::protection::ProtectionAbility),
    DestroyDamaged(Target),
    ExileDamaged(super::control::Visit),
    DiscardRandom(Seat, u16),
    TokensThenMill(Seat, &'a str, TokenEffect<'a>, u16),
    EquipCreatedToken(Seat, &'a str, TokenAbility<'a>),
    Retaliation(super::retaliation::Pending),
    GraveyardDeath {
        controller: Seat,
        id: u64,
        action: super::GraveyardDeathAction<'a>,
    },
    ModifyStats(Seat, u64, i32, i32),
    ChangeLife(Seat, i32),
    ChangeLifeFrom {
        player: Seat,
        amount: i32,
        controller: Seat,
    },
    LoseGame(Seat),
    GainTickets(Seat, u16),
    TriggeredDiscard {
        target: Option<Seat>,
        count: u16,
    },
    ImprintFromHand(Seat, super::control::Visit, super::imprint::Filter),
    ImprintLibraries(super::control::Visit, u16),
    ImprintCastSpell {
        caster: Seat,
        source: super::control::Visit,
        spell: u64,
    },
    GrantBloodthirst {
        spell: u64,
        amount: u16,
    },
    PossibilityStorm {
        caster: Seat,
        spell: u64,
        types: u16,
    },
    Airbend(super::airbend::Pending<'a>),
    GainExperience(Seat, u16),
    GainEnergy(Seat, u16),
    LifeDrain(Seat, u16, u16),
    MutationDrain(Seat, super::control::Visit, u16),
    ControllerLifeTrigger(Seat, super::zone_triggers::LifeChange<'a>),
    IncreaseSpeed(Seat),
    BoardAbility(super::board_ability::Pending<'a>),
    ReturnDrawExile(Seat, super::control::Visit),
    ChooseSource(super::source_choice::Pending<'a>),
    Transform(
        super::control::Visit,
        u64,
        Option<(Seat, super::phase_trigger::CountCheck)>,
    ),
    TapEnchanted {
        aura: super::control::Visit,
        attached: Option<(super::depths::PermanentRef, super::control::Visit)>,
        tapped: bool,
    },
    Chapter(super::saga::Pending<'a>),
    SacrificeForCounters {
        host: super::depths::PermanentRef,
        count: u16,
        activator: Seat,
        gain_life: u16,
    },
    PutPlusCounters(Seat, u64, u16),
    PutStatCounters {
        controller: Seat,
        source: super::control::Visit,
        counter: super::StatCounter,
        count: u16,
        optional: bool,
    },
    TargetedLifeCounter(super::counters::TargetedLifeCounter),
    Modular(super::modular::Trigger),
    PreventionCounters(Seat, super::control::Visit, u16),
    PreventPlayerDamage(
        Seat,
        Option<(&'a str, super::card_identity::CardId)>,
        &'a str,
    ),
    EntryCard(super::entry_card_choice::Pending),
    EntryGraveyard(super::entry_card_choice::GraveyardTrigger<'a>),
    SharedCreatureTypeMana(super::entry_mana::SharedCreatureTypeMana),
    Blink(super::blink::Pending),
    CombatMill(Seat, usize),
    LoseHalfLife(Seat),
    CombatDiscard {
        victim: Seat,
        count: u16,
        random: bool,
    },
    RevealDiscard {
        caster: Seat,
        victim: Seat,
        rule: super::RevealDiscard<'a>,
    },
    Poison(Seat, u16),
    TargetedPoison(Seat, u16),
    ExileGraveyardCard(super::graveyard_exiler::Pending<'a>),
    TurnUpLifeLoss(Seat, u16),
    ShrinkAll(u16),
    DividedCreatureDamage(super::damage::DamageSource, Vec<(Target, u16)>),
    Proliferate(Seat),
    ReturnOnDeath {
        owner: Seat,
        source: (Seat, u64),
        counter: super::zone::ReturnCounter,
    },
    Tokens(Seat, &'a str, TokenEffect<'a>, u16),
    CountedTokens(Seat, &'a str, TokenEffect<'a>, usize),
    TokenThenExile {
        caster: Seat,
        victim: Seat,
        source: Option<(&'a str, super::card_identity::CardId)>,
        edition: &'a str,
        tokens: TokenEffect<'a>,
        damage: u16,
    },
    OptionalTokens(Seat, &'a str, TokenEffect<'a>),
    AttackingTokens(super::tokens::AttackingTokens<'a>),
    AttackGroupTokens {
        source: super::depths::PermanentRef,
        edition: &'a str,
        effect: super::TokenEffect<'a>,
    },
    Attack(Seat, u64, Seat, super::AttackTrigger, bool),
    DoubleAttackerCounters(Seat, super::control::Visit),
    Prepare(Seat, super::control::Visit, super::prepared::Attack),
    Ward(super::ward::Pending),
    TargetTrigger(super::target_trigger::Pending),
    ConditionalEntryDraw(super::tokens::ConditionalEntryDraw<'a>),
    Entry {
        controller: Seat,
        source: Option<(&'a str, super::card_identity::CardId)>,
        source_visit: Option<super::control::Visit>,
        entering_controller: Seat,
        entering: u64,
        entrant_visit: Option<super::control::Visit>,
        edition: &'a str,
        trigger: super::EntryTrigger<'a>,
        x: u16,
        kicks: u16,
        cast_treasure: u16,
    },
    Equip {
        controller: Seat,
        source: PermanentRef,
        target: PermanentRef,
        kind: AttachKind,
    },
}
impl InPlay<'_> {
    pub fn has_haste(&self) -> bool {
        self.card.keywords.haste
            || self.equipment_keywords.haste
            || self.anthem_bonus.haste
            || self.has_temporary_keyword(TemporaryKeyword::Haste)
            || self.mana_haste_until_leaves > self.ability_loss_timestamp()
            || self.ability_loss_timestamp() == 0 && self.riot_haste
            || self.draws_on_blitz_death()
            || self.was_dashed() && self.card.dash_cost.is_some()
            || self.ability_loss_timestamp() == 0 && self.effect_haste
            || self.granted_haste && self.power_toughness().is_some()
    }

    pub(super) fn exert(&mut self, player: Seat) {
        self.exerted_this_turn = true;
        self.exerted_by |= 1 << player as u8;
    }
    pub(crate) fn can_pay_tap_cost(&self) -> bool {
        !self.tapped && self.can_use_tap_symbol()
    }

    pub(crate) fn can_use_tap_symbol(&self) -> bool {
        !self.summoning_sick || self.power_toughness().is_none() || self.has_haste()
    }
    pub fn shroud_instances(&self) -> u32 {
        u32::from(
            self.card.keywords.shroud
                || self.has_temporary_keyword(TemporaryKeyword::Shroud)
                || self.equipment_keywords.shroud > 0
                || self.anthem_bonus.shroud,
        )
    }
    pub fn has_shroud(&self) -> bool {
        self.shroud_instances() > 0
    }
    pub fn targetable_creature(&self) -> bool {
        self.power_toughness().is_some() && !self.has_shroud()
    }
    pub fn has_hexproof(&self) -> bool {
        self.hexproof_instances() != 0
    }
    pub fn targetable_by(&self, caster: Seat, controller: Seat) -> bool {
        self.targetable_creature() && (caster == controller || !self.has_hexproof())
    }
    pub fn targetable_from(&self, caster: Seat, controller: Seat, colors: u8) -> bool {
        self.power_toughness().is_some()
            && self.permanent_targetable_from(caster, controller, colors)
    }
    pub fn marked_damage(&self) -> u32 {
        self.damage
    }
    pub fn power_toughness(&self) -> Option<(u16, u16)> {
        self.signed_power_toughness().map(|(p, t)| {
            (
                p.clamp(0, i64::from(u16::MAX)) as u16,
                t.clamp(0, i64::from(u16::MAX)) as u16,
            )
        })
    }
    /// Current power and toughness including negative values in continuous effect calculations.
    pub fn signed_power_toughness(&self) -> Option<(i64, i64)> {
        let stat = |base: i32, bonus: u16, anthem: i32, temporary: i32| {
            i64::from(base)
                + i64::from(bonus)
                + i64::from(anthem)
                + i64::from(temporary)
                + i64::from(self.plus_one_counters)
                + i64::from(self.copies)
                - i64::from(self.anthem_bonus.life_penalty)
                - i64::from(self.minus_one_counters)
        };
        self.base_power_toughness()
            .map(|(power, toughness)| {
                (
                    stat(
                        power,
                        self.bonus_power,
                        self.anthem_bonus.power,
                        self.until_end_power
                            .saturating_add(self.aura_bonus.power)
                            .saturating_add(self.until_next_turn[0].power)
                            .saturating_add(self.until_next_turn[1].power),
                    ),
                    stat(
                        toughness,
                        self.bonus_toughness,
                        self.anthem_bonus.toughness,
                        self.until_end_toughness
                            .saturating_add(self.aura_bonus.toughness),
                    ),
                )
            })
            .map(|(p, t)| {
                if self.switched_power_toughness {
                    (t, p)
                } else {
                    (p, t)
                }
            })
    }
}
impl<'a> Game<'a> {
    fn spell_event_trigger(
        &self,
        controller: Seat,
        host: &InPlay<'a>,
        index: usize,
        rule: CastTrigger<'a>,
        event: SpellEvent<'_, 'a>,
        note_types: &mut Option<super::noted_types::Options>,
    ) -> Option<StackItem<'a>> {
        let matches_timing = match rule.event {
            SpellTriggerEvent::Cast => event.cast.is_some(),
            SpellTriggerEvent::Copy => event.cast.is_none(),
            SpellTriggerEvent::CastOrCopy => true,
        };
        if !matches_timing
            || match rule.caster {
                CastTriggerPlayer::Any => false,
                CastTriggerPlayer::Controller => controller != event.caster,
                CastTriggerPlayer::Opponent => self.allied(controller, event.caster),
            }
            || rule.opponent_turn && self.is_player_turn(controller)
            || !rule.valid_types.split(',').any(|valid| match valid {
                "Card" => true,
                "Card.OppCtrl" => !self.allied(controller, event.caster),
                "Card.nonCreature" => !event.card.has_type("Creature"),
                "Card.wasCastFromGraveyard" => {
                    event.cast.is_some_and(|(from, _)| from.is_from_graveyard())
                }
                "Card.wasCastFromTheirHand" => {
                    matches!(event.cast, Some((super::CastFrom::Hand(_), _)))
                }
                "Card.ChosenType" => host
                    .chosen_creature_type()
                    .is_some_and(|kind| event.card.has_type(kind)),
                filter if filter.contains(['.', '+']) => host.card.game_id.is_some_and(|source| {
                    super::validity::source_card_matches(
                        event.card,
                        None,
                        true,
                        filter,
                        event.caster,
                        controller,
                        source,
                    )
                }),
                kind => event.card.has_type(kind),
            })
        {
            return None;
        }
        let source = super::control::Visit::of(host)?;
        let item = match rule.action {
            CastTriggerAction::PersistentMana(color) => {
                StackItem::PersistentMana(controller, color)
            }
            CastTriggerAction::DamageOpponent(n) => StackItem::DamageOpponents(
                controller,
                n,
                super::damage::DamageSource::permanent(controller, host),
            ),
            CastTriggerAction::CasterLosesLife(n) => StackItem::ChangeLifeFrom {
                player: event.caster,
                amount: -i32::from(n),
                controller,
            },
            CastTriggerAction::Drain { loss, gain } => StackItem::LifeDrain(controller, loss, gain),
            CastTriggerAction::Draw(n) => StackItem::Draw(controller, n),
            CastTriggerAction::GainLife(n) => StackItem::ChangeLife(controller, i32::from(n)),
            CastTriggerAction::Pump(power, toughness) => {
                StackItem::ModifyStatsOnVisit(source, power, toughness)
            }
            CastTriggerAction::PumpAndUntap { power, toughness } => StackItem::PumpAndUntap {
                seat: controller,
                power,
                toughness,
            },
            CastTriggerAction::OptionalLoot { draw, discard } => StackItem::CastLoot {
                seat: controller,
                draw,
                discard,
            },
            CastTriggerAction::Tokens(effect) => {
                StackItem::Tokens(controller, host.card.edition, effect, 0)
            }
            CastTriggerAction::Investigate(count) => {
                StackItem::Investigate(controller, host.card.edition, count)
            }
            CastTriggerAction::Select(rule) => StackItem::ActivatedSelection(controller, rule),
            CastTriggerAction::GrantBloodthirst(amount) => StackItem::GrantBloodthirst {
                spell: event.cast?.1,
                amount,
            },
            CastTriggerAction::ImprintCastSpell => StackItem::ImprintCastSpell {
                caster: event.caster,
                source,
                spell: event.cast?.1,
            },
            CastTriggerAction::PossibilityStorm => StackItem::PossibilityStorm {
                caster: event.caster,
                spell: event.cast?.1,
                types: event.card.core_type_mask(),
            },
            CastTriggerAction::Counter(follow_up) => StackItem::CounterOnCast {
                controller,
                id: event.cast?.1,
                source,
                follow_up,
            },
            CastTriggerAction::CounterUnlessPaid(fee) => StackItem::CounterUnlessPaid {
                controller,
                id: event.cast?.1,
                fee,
            },
            CastTriggerAction::RevealForCounter { optional } => StackItem::RevealForCounter {
                controller,
                id: event.cast?.1,
                optional,
            },
            CastTriggerAction::CounterThenTokens {
                mut effect,
                amount,
                for_caster,
            } => {
                let count = match amount {
                    CastTokenAmount::ManaValue => event.card.mana_value_on_stack(),
                    CastTokenAmount::ManaSpent => event.card.cast_mana.total(),
                };
                effect.count = TokenCount::Fixed(count.try_into().unwrap_or(u16::MAX));
                StackItem::CounterThenTokens {
                    id: event.cast?.1,
                    recipient: if for_caster { event.caster } else { controller },
                    edition: host.card.edition,
                    effect,
                }
            }
            CastTriggerAction::Counters(counter, n) => StackItem::PutStatCounters {
                controller,
                source,
                counter,
                count: n,
                optional: false,
            },
            CastTriggerAction::PumpForGenericCost => {
                let amount = i32::from(event.card.cost.generic_component());
                StackItem::ModifyStatsOnVisit(source, amount, amount)
            }
            CastTriggerAction::NoteCreatureType => {
                let options = note_types
                    .get_or_insert_with(|| super::noted_types::Options::for_card(event.card));
                StackItem::NoteCreatureType(super::noted_types::Note {
                    source,
                    controller,
                    options: options.clone(),
                })
            }
        };
        Some(
            if matches!(
                item,
                StackItem::RevealForCounter { optional: true, .. } | StackItem::CastLoot { .. }
            ) {
                item
            } else {
                StackItem::MandatoryTrigger(
                    super::stack::TriggerKey::SpellCast(source, index),
                    Box::new(item),
                )
            },
        )
    }

    pub(super) fn queue_spell_copy_triggers(&mut self, caster: Seat, card: &Card<'a>) {
        if !self
            .seats()
            .iter()
            .any(|&seat| self.player(seat).seen_spell_copy_trigger)
        {
            return;
        }
        let event = SpellEvent {
            caster,
            card,
            cast: None,
        };
        let modifiers = self.source_trigger_modifiers(&[]);
        let mut note_types = None;
        for controller in self.turn_order() {
            let player = &self.players[controller as usize];
            if !player.seen_spell_copy_trigger {
                continue;
            }
            for host in &player.battlefield {
                for (index, rule) in host.card.cast_triggers().enumerate() {
                    if let Some(item) = self.spell_event_trigger(
                        controller,
                        host,
                        index,
                        rule,
                        event,
                        &mut note_types,
                    ) {
                        self.stack.queue_batched_triggers(
                            controller,
                            item,
                            modifiers.count(controller, host),
                        );
                    }
                }
            }
        }
    }

    pub(super) fn add_spell(
        &mut self,
        seat: Seat,
        mut card: Card<'a>,
        target: Target,
        from: super::CastFrom,
        spent_mana: crate::mana::SpentMana,
        costs: super::CastCosts,
    ) {
        if card.room.is_some() && card.room_view == super::rooms::View::Printed {
            let d = costs
                .room_door
                .unwrap_or_else(|| self.ranked_doors(seat, &card)[0]);
            card.set_room_view(super::rooms::View::Casting(d));
        }
        card.cast_mana = spent_mana;
        card.forecast_turn = None;
        card.forecast_revealed = false;
        let repeats = costs.repeats;
        card.apply_stack_enchantment(self.enchants_nonlands(seat));
        let enchantment = card.has_type("Enchantment");
        let colors = card.colors;
        let colorless = colors == 0;
        let instant_or_sorcery = card.has_type("Instant") || card.has_type("Sorcery");
        let noncreature = !card.has_type("Creature");
        let creature_or_walker = !noncreature || card.has_type("Planeswalker");
        let exile_trigger = (card.colors, card.cast_exile_permanents);
        let cascades = card.cascade;
        let mut recovery = card
            .cast_recovery
            .as_ref()
            .map(|rule| super::death_recovery::Pending {
                controller: seat,
                source: None,
                cause_mana_value: None,
                rule: rule.clone(),
                target: None,
            });
        let extra_turns = card.cast_extra_turns;
        let refill = card
            .cast_refill_to
            .filter(|&n| self.player(seat).hand.len() < usize::from(n));
        let mana_value =
            card.cost.remaining() + u32::from(card.x_paid) * u32::from(card.cost.x_symbols);
        let id = self.next_spell;
        self.next_spell += 1;
        let division: Box<[_]> = match costs.division {
            Some(shares) => shares.into(),
            None if target != Target::None
                && card.spell.contains(&super::Effect::EvenlyDividedX) =>
            {
                vec![(target, 1)].into_boxed_slice()
            }
            None => card
                .divided_damage()
                .filter(|_| target != Target::None)
                .map_or_else(Box::default, |n| vec![(target, n)].into_boxed_slice()),
        };
        let mut modes = costs.modes.unwrap_or_default().to_vec();
        modes.sort_by_key(|m| m.index);
        self.bind_hand_spell(seat, from, &card, id);
        let exile_instead_of_graveyard = matches!(
            from,
            super::CastFrom::EffectGraveyard(super::commander::GraveyardPlay {
                exile_instants_and_sorceries: true,
                ..
            })
        ) && (card.has_type("Instant")
            || card.has_type("Sorcery"));
        let spell = Box::new(super::Spell {
            id,
            caster: seat,
            card,
            target,
            cast_keyword: from.graveyard_keyword(),
            cast_from_hand: matches!(from, super::CastFrom::Hand(_)),
            cast_from_graveyard: from.is_from_graveyard(),
            exile_instead_of_graveyard,
            bloodthirst_granted: 0,
            copied: false,
            mana: costs.mana,
            preferred_land: costs.preferred_land,
            bargained: costs.bargain.is_some(),
            optional_cost_paid: costs.blight.is_some() || costs.evidence.is_some(),
            evidence_collected: costs.evidence.is_some(),
            permanent_targets: costs.permanent_targets.into(),
            graveyard_targets: costs.graveyard_targets.unwrap_or_default().into(),
            division,
            modes: modes.into_boxed_slice(),
        });
        let storm = spell.card.keywords.storm.then(|| spell.clone());
        let mut replicated = (repeats > 0).then(|| spell.clone());
        if let Some(cost) = spell.card.pact_cost() {
            self.pacts.cast_this_turn[seat as usize].push(cost);
        }
        let count = self.spells_cast_this_turn;
        self.spells_cast_this_turn += 1;
        let counts_airbend =
            from.is_from_exile() && self.player(seat).is_airbend_piece(spell.card.name);
        let counts = &mut self.player_mut(seat).cast_counts;
        counts.record(&spell.card);
        counts.airbend_casts += u32::from(counts_airbend);
        if let Some(card) = spell.card.game_id {
            self.record_event(super::GameEvent::SpellCast { player: seat, card });
        }
        self.stack.begin_target_batch();
        self.stack.push_spell(spell);
        let mut note_types = None;
        let modifiers = self.source_trigger_modifiers(&[]);
        // Put active player's triggers on first and nonactive player's triggers above them.
        let mut storm = storm;
        for controller in self.turn_order() {
            self.stack.flush_batched_triggers_for(controller);
            if !self.deferring_payment_triggers {
                self.process_life_triggers(controller, |game, trigger| {
                    game.stack.trigger(controller, trigger);
                });
            }
            if controller == seat {
                let command = &mut self.players[seat as usize].command_zone;
                let fees = command.extract_if(.., |card| {
                    matches!(
                        card.player_effect,
                        Some(super::player_effect::PlayerEffect::CounterFirstSpell(_))
                    )
                });
                for card in fees {
                    let Some(super::player_effect::PlayerEffect::CounterFirstSpell(fee)) =
                        card.player_effect
                    else {
                        unreachable!("selected command-zone counter effect");
                    };
                    self.stack.trigger(
                        seat,
                        StackItem::CounterUnlessPaid {
                            controller: seat,
                            id,
                            fee,
                        },
                    );
                }
                for card in &self.players[seat as usize].command_zone {
                    if let Some(super::player_effect::PlayerEffect::Emblem {
                        trigger:
                            Some(super::player_effect::EmblemTrigger::DamageOnSpellCast(amount)),
                        ..
                    }) = card.player_effect
                    {
                        let source = super::damage::DamageSource::card_ability(
                            seat,
                            card,
                            card.game_id.expect("emblem identity"),
                        );
                        let mut pending =
                            super::entry_damage::Pending::any_target(seat, source, amount);
                        if let Some(target) = pending.choose(self) {
                            pending.target = target;
                            self.stack.trigger(seat, StackItem::EntryDamage(pending));
                        }
                    }
                }
            }
            let poison_target = (creature_or_walker && controller == seat)
                .then(|| {
                    self.opponents(seat)
                        .find(|&opp| !self.player(opp).protected_until_next_turn)
                })
                .flatten();
            if let Some(opponent) = poison_target {
                let poisons=self.players[seat as usize].command_zone.iter().filter_map(|c| match c.player_effect {
                    Some(super::player_effect::PlayerEffect::Emblem { trigger:Some(super::player_effect::EmblemTrigger::PoisonOnCreatureOrWalkerCast(amount)), .. })=>Some(StackItem::TargetedPoison(opponent,amount)),
                    _=>None,
                });
                self.stack.triggers(seat, poisons);
            }
            if controller == seat
                && let Some(original) = storm.take()
            {
                self.stack
                    .trigger(controller, StackItem::CopyOnCast { original, count });
            }
            if controller == seat
                && let Some(original) = replicated.take()
            {
                self.stack.trigger(
                    controller,
                    StackItem::CopyOnCast {
                        original,
                        count: usize::from(repeats),
                    },
                );
            }
            if controller == seat {
                self.put_self_cast_zone_triggers(id);
                if let Some(mut pending) = recovery.take()
                    && pending.announce(self)
                {
                    self.stack
                        .trigger(seat, StackItem::TriggeredRecovery(pending));
                }
                if exile_trigger.1 > 0 {
                    self.put_cast_exile_trigger(seat, exile_trigger.0, exile_trigger.1);
                }
                if extra_turns > 0 {
                    self.stack
                        .trigger(seat, StackItem::CastExtraTurns(seat, extra_turns));
                }
                if let Some(n) = refill {
                    self.stack.trigger(seat, StackItem::RefillHand(seat, n));
                }
                self.stack.triggers(
                    seat,
                    (0..cascades).map(|_| StackItem::Cascade(seat, mana_value)),
                );
            }
            let player = &self.players[controller as usize];
            if controller == seat
                && !matches!(from, super::CastFrom::Hand(_))
                && player.graveyard_has_cast_triggers
            {
                self.stack.triggers(
                    controller,
                    player
                        .graveyard
                        .iter()
                        .filter(|c| c.returns_on_cast_from_outside_hand)
                        .filter_map(|c| c.graveyard_id)
                        .map(|id| StackItem::ReturnTappedOnCast(controller, id)),
                );
            }
            for b in &self.players[controller as usize].battlefield {
                let count = modifiers.count(controller, b);
                if let Some(rule) = b.card.spell_cast_mill.as_deref()
                    && colors & rule.color != 0
                    && (!rule.own_casts || controller == seat)
                {
                    self.stack
                        .trigger_n(controller, StackItem::CastMill(controller, *rule), count);
                }
                if controller == seat && noncreature {
                    self.stack.trigger_n(
                        controller,
                        StackItem::ModifyStats(controller, b.id, 1, 1),
                        usize::from(b.card.keywords.prowess) * count,
                    );
                }
                if controller == seat
                    && noncreature
                    && let Some((power, toughness)) = b.card.noncreature_spell_pump
                {
                    self.stack.trigger_n(
                        controller,
                        StackItem::ModifyStats(controller, b.id, power.into(), toughness.into()),
                        count,
                    );
                }
                if controller == seat
                    && instant_or_sorcery
                    && let Some(token) = b.card.spell_token
                {
                    self.stack.trigger_n(
                        controller,
                        StackItem::Tokens(controller, b.card.edition, token, 0),
                        count,
                    );
                }
                if controller == seat
                    && colorless
                    && let Some(token) = b.card.colorless_cast_token
                {
                    self.stack.trigger_n(
                        controller,
                        StackItem::Tokens(controller, b.card.edition, token, 0),
                        count,
                    );
                }
                if controller == seat
                    && from.is_from_exile()
                    && let Some(token) = b.card.exile_cast_token
                {
                    self.stack.trigger_n(
                        controller,
                        StackItem::Tokens(controller, b.card.edition, token, 0),
                        count,
                    );
                }
                if b.card
                    .spell_cast_counter
                    .is_some_and(|c| c.triggers(mana_value, b.charge_counters, spent_mana))
                {
                    self.stack
                        .trigger_n(controller, StackItem::Counter(id), count);
                }
                if enchantment && controller == seat && b.card.room.is_some() {
                    for _ in b
                        .card
                        .open_room_abilities()
                        .filter(|&a| a == super::rooms::Ability::EnchantmentCastCounters)
                    {
                        if let Some(source) = super::control::Visit::of(b) {
                            let pending = self.room_counter_trigger(
                                seat,
                                source,
                                b.card.colors,
                                1,
                                mana_value.try_into().unwrap_or(u16::MAX),
                            );
                            self.stack.trigger_n(seat, pending, count);
                        }
                    }
                }
                for (index, rule) in b.card.cast_triggers().enumerate() {
                    let Some(spell) = self.spell(id) else {
                        continue;
                    };
                    let event = SpellEvent {
                        caster: seat,
                        card: &spell.card,
                        cast: Some((from, id)),
                    };
                    if let Some(item) =
                        self.spell_event_trigger(controller, b, index, rule, event, &mut note_types)
                    {
                        self.stack.trigger_n(controller, item, count);
                    }
                }
            }
        }
        self.stack.finish_target_batch(self.active);
    }

    fn put_self_cast_zone_triggers(&mut self, id: u64) {
        let Some(spell) = self.spell(id) else { return };
        let Some(rules) = &spell.card.self_cast_zone_triggers else {
            return;
        };
        let caster = spell.caster;
        let origin = super::stack::AbilityOrigin::card(&spell.card);
        let triggers = rules
            .iter()
            .filter_map(|rule| {
                if !rule.kicker.matches(&spell.card) {
                    return None;
                }
                let effect = match rule.action {
                    SelfCastZoneAction::FetchLand(search) => {
                        Some(StackItem::FetchLand(caster, search, 0))
                    }
                    SelfCastZoneAction::TargetPermanent {
                        valid,
                        effect,
                        minimum,
                        maximum,
                    } => {
                        let mut pending = super::targeted_permanents::Pending::from_cast(
                            spell, valid, effect, minimum, maximum,
                        );
                        pending
                            .announce_target(self)
                            .then_some(StackItem::TargetedPermanents(pending))
                    }
                };
                effect.map(|item| StackItem::SourcedAbility(origin, Box::new(item)))
            })
            .collect::<Vec<_>>();
        self.stack.triggers(caster, triggers);
    }

    fn drain_opponent(&mut self, controller: Seat, loss: u16, gain: u16) {
        self.change_opponents_life(controller, -i32::from(loss));
        self.change_life_from_ability(controller, i32::from(gain), controller);
    }

    pub fn storm_count(&self) -> usize {
        self.spells_cast_this_turn
    }

    /// Resolve the top storm trigger with a target per copy, in the order the copies go on the stack.
    /// A controller can retain the original target even after it becomes illegal.
    pub fn resolve_storm_targets(&mut self, targets: &[Target]) -> Result<(), &'static str> {
        self.resolve_copy_targets(targets)
    }
    pub fn resolve_copy_targets(&mut self, targets: &[Target]) -> Result<(), &'static str> {
        let Some(StackItem::CopyOnCast { original, count }) = self.stack.last() else {
            return Err("expected a spell copy trigger");
        };
        if self.outcome != Outcome::InProgress
            || targets.len() != *count
            || !targets.iter().all(|&t| {
                t == original.target
                    || ((!original.division.is_empty()
                        && t != Target::None
                        && !original.division[1..].iter().any(|share| share.0 == t)
                        || !self.valid_target(original.caster, &original.card, Target::None))
                        && self.valid_target(original.caster, &original.card, t))
            })
        {
            return Err("invalid spell copy targets");
        }
        let Some(StackItem::CopyOnCast { original, .. }) = self.stack.pop() else {
            unreachable!()
        };
        self.copy_storm(&original, targets.iter().copied());
        Ok(())
    }

    fn copy_storm(&mut self, original: &super::Spell<'a>, targets: impl Iterator<Item = Target>) {
        self.stack.begin_target_batch();
        for target in targets {
            self.push_spell_copy(original.caster, original, target);
        }
        self.stack.finish_target_batch(self.active);
    }

    pub fn stack_size(&self) -> usize {
        self.stack.len()
    }
    pub(super) fn sacrifice_chosen_creature(&mut self, seat: Seat, chosen: Option<u64>) {
        let options = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.power_toughness().is_some());
        if let Some(id) =
            chosen.or_else(|| crate::state_evaluator::choose_fodder(options).map(|b| b.id))
        {
            self.sacrifice_permanent_id(seat, id);
        }
    }

    /// The targeted player chooses which creature to sacrifice as the spell or trigger resolves.
    pub fn resolve_creature_sacrifice(&mut self, id: u64) -> Result<(), &'static str> {
        let seat = match self.stack.last() {
            Some(StackItem::SacrificeCreature(seat)) => *seat,
            Some(StackItem::Spell(s))
                if s.card
                    .spell
                    .contains(&super::Effect::TargetSacrificesCreature) =>
            {
                match s.target {
                    super::Target::Player(seat) => seat,
                    _ => return Err("expected player target for sacrifice"),
                }
            }
            _ => return Err("expected creature sacrifice"),
        };
        if self.outcome != Outcome::InProgress
            || !self
                .player(seat)
                .battlefield
                .iter()
                .any(|b| b.id == id && b.power_toughness().is_some() && b.can_be_sacrificed())
        {
            return Err("choose a creature controlled by the sacrificing player");
        }
        self.resolve_top_choices(super::ResolutionChoice::SacrificeCreature(id), None)
    }

    pub fn resolve_stack(&mut self) -> Result<(), &'static str> {
        while !self.stack.is_empty() && self.outcome == Outcome::InProgress {
            self.resolve_top()?;
        }
        Ok(())
    }
    pub fn activate_black_sweep(
        &mut self,
        seat: Seat,
        source: u64,
        amount: u16,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let sweep = p
            .battlefield
            .iter()
            .find(|b| {
                b.id == source && self.nonmana_activation_allowed(&b.card) && b.card.black_x_sweep
            })
            .ok_or("missing sweep source")?;
        let damage = super::damage::DamageSource::permanent(seat, sweep);
        let payment = p
            .pay_ability_in_color(source, crate::mana::Color::Black, amount)
            .ok_or("must spend black mana on X")?;
        self.spend_mana_sources(seat, payment);
        self.stack
            .activate(seat, StackItem::DamageAll(amount, damage));
        self.stack_pending_triggers();
        Ok(())
    }
    pub fn activate_draw(&mut self, seat: Seat, source: u64) -> Result<(), &'static str> {
        self.activate_draw_for(seat, source, seat)
    }

    pub fn activate_draw_for(
        &mut self,
        seat: Seat,
        source: u64,
        recipient: Seat,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let (i, host) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing draw source")?;
        let a = host.card.draw_ability.ok_or("missing draw ability")?;
        let origin = super::stack::AbilityOrigin::permanent(host);
        if (!a.targeted && recipient != seat)
            || (a.targeted && self.player(recipient).protected_until_next_turn)
        {
            return Err("illegal draw recipient");
        }
        if a.tap && !host.can_pay_tap_cost() {
            return Err("cannot tap draw source");
        }
        if !p.can_pay_life(i32::from(a.life)) {
            return Err("cannot pay life");
        }
        let payment = a.payment(p, i).ok_or("cannot pay draw cost")?;
        if a.tap {
            self.players[seat as usize].battlefield[i].set_tapped(true, &mut self.events);
        }
        self.change_life(seat, -i32::from(a.life));
        self.spend_mana_sources(seat, payment);
        if a.sacrifice {
            let p = self.player_mut(seat);
            let i = p
                .battlefield
                .iter()
                .position(|b| b.id == source)
                .expect("reserved source");
            let body = p.battlefield.remove(i);
            self.leave_battlefield(seat, body, super::Destination::Graveyard);
        }
        self.stack.activate_with_origin(
            seat,
            match (a.cards, a.placement) {
                (DrawCount::Fixed(n), Some(placement)) => {
                    StackItem::DrawThenPlace(seat, n, placement)
                }
                (DrawCount::Fixed(n), None) if a.discard_after > 0 || a.targeted => {
                    StackItem::DrawDiscard {
                        seat: recipient,
                        draw: n,
                        discard: a.discard_after,
                        targeted: a.targeted,
                    }
                }
                (DrawCount::Fixed(n), None) => StackItem::Draw(seat, n),
                (DrawCount::ControlledColors, _) => StackItem::DrawForColors(seat),
            },
            Some(origin),
        );
        self.check_losses();
        Ok(())
    }
    pub(crate) fn preferred_draw_target(&self, seat: Seat, source: u64) -> Option<Seat> {
        let p = self.player(seat);
        let (i, b) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))?;
        let a = b.card.draw_ability?;
        let count = a.draw_count(p);
        let other = seat.opponent();
        let q = self.player(other);
        let decks_opponent = a.targeted
            && count > q.library.len()
            && !q.protected_until_next_turn
            && self.can_draw(other)
            && !self.loss_prevented(other)
            && !q
                .battlefield
                .iter()
                .any(|b| b.card.name == "Laboratory Maniac");
        if (a.tap && !b.can_pay_tap_cost())
            || (!p.can_pay_life(i32::from(a.life)))
            || count == 0
            || (!decks_opponent
                && (a.targeted && p.protected_until_next_turn
                    || a.life == 0 && count >= p.library.len()))
            || self.life_draw_problem(seat, a.life, count).is_some()
            || a.sacrifice
                && b.card.mana_ability.is_some()
                && p.available_mana_estimate() < 4
                && !(decks_opponent
                    || a.discard_after > 0
                        && self.dredge_plan(seat).active()
                        && p.graveyard.iter().any(|c| c.dredge.is_some()))
        {
            return None;
        }
        let pay = a.payment(p, i)?;
        self.approves_ability_payment(seat, &b.card, &pay)
            .then_some(if decks_opponent { other } else { seat })
    }
    pub(crate) fn wants_to_pump(&self, seat: Seat, source: u64) -> bool {
        let p = self.player(seat);
        let Some(b) = p.battlefield.iter().find(|b| b.id == source) else {
            return false;
        };
        if b.card.self_pump.is_none()
            || b.tapped
            || b.summoning_sick && !b.has_haste()
            || b.attack_forbidden()
        {
            return false;
        }
        let Ok(payment) = self.self_pump_payment(seat, source, None) else {
            return false;
        };
        payment.rule.power != 0
            && payment.sacrifice.is_none()
            && !payment
                .mana
                .iter()
                .any(|s| s.sacrifices && p.battlefield[s.index].id == source)
            && self.approves_ability_payment(seat, &b.card, &payment.mana)
            && self.preserves_main_casts(seat, None, |game| {
                game.spend_mana_sources(seat, payment.mana)
            })
    }
    fn self_pump_payment(
        &self,
        seat: Seat,
        source: u64,
        artifact: Option<u64>,
    ) -> Result<PumpPayment, &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let host = p
            .battlefield
            .iter()
            .find(|b| b.id == source && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing pump source")?;
        let a = host.card.self_pump.ok_or("missing pump ability")?;
        let payment = |ability: SelfPump, donor| {
            if ability
                .activation_limit
                .is_some_and(|limit| host.pump_uses(donor) >= limit)
            {
                return Err("pump activation limit reached");
            }
            let sacrifice = if ability.sacrifice_artifact {
                let piece = p
                    .battlefield
                    .iter()
                    .filter(|b| {
                        b.card.has_type("Artifact")
                            && b.can_be_sacrificed()
                            && artifact.is_none_or(|id| id == b.id)
                    })
                    .min_by_key(|b| {
                        (
                            b.id == source,
                            !b.card.is_token,
                            b.card.legendary || b.card.name == "Black Lotus",
                            b.card.printed_mana_value(),
                            crate::state_evaluator::sacrifice_value(b),
                        )
                    })
                    .ok_or("missing artifact to sacrifice")?;
                Some(piece.id)
            } else if artifact.is_none() {
                None
            } else {
                return Err("pump does not require an artifact");
            };
            let mana = p
                .pay_source_ability(source, ability.cost, 0, Default::default())
                .ok_or("cannot pay pump cost")?;
            Ok(PumpPayment {
                rule: ability,
                mana,
                donor,
                sacrifice,
            })
        };
        let first = payment(a, host.granted_pump);
        if first.is_ok() || host.before_ability_grants.is_none() || host.preferred_ability.is_some()
        {
            return first;
        }
        self.ability_sources(PermanentRef {
            controller: seat,
            id: source,
        })
        .filter(|(donor, _)| *donor != host.granted_pump)
        .find_map(|(donor, card)| payment(card.self_pump?, donor).ok())
        .map_or(first, Ok)
    }
    pub fn can_pay_self_pump(&self, seat: Seat, source: u64) -> bool {
        self.self_pump_payment(seat, source, None).is_ok()
    }
    pub fn combat_self_pump_sources<'g>(
        &'g self,
        seat: Seat,
        fights: &'g [super::Engagement],
    ) -> impl Iterator<Item = u64> + 'g {
        self.player(seat)
            .battlefield
            .iter()
            .filter(move |body| {
                body.card.self_pump.is_some()
                    && self.phase == super::Phase::Combat
                    && self.combat_step == super::CombatStep::DeclareBlockers
                    && fights.iter().any(|fight| {
                        if self.active == seat {
                            fight.attacker == body.id
                        } else {
                            fight.blockers.contains(&body.id)
                        }
                    })
                    && self.can_pay_self_pump(seat, body.id)
            })
            .map(|body| body.id)
    }
    pub fn activate_self_pump(&mut self, seat: Seat, source: u64) -> Result<(), &'static str> {
        self.pay_self_pump(seat, source, None)
    }

    pub fn activate_self_pump_sacrificing(
        &mut self,
        seat: Seat,
        source: u64,
        artifact: u64,
    ) -> Result<(), &'static str> {
        self.pay_self_pump(seat, source, Some(artifact))
    }

    fn pay_self_pump(
        &mut self,
        seat: Seat,
        source: u64,
        artifact: Option<u64>,
    ) -> Result<(), &'static str> {
        let PumpPayment {
            rule: a,
            mana,
            donor,
            sacrifice,
        } = self.self_pump_payment(seat, source, artifact)?;
        let item = if a.skip_turns == 0 {
            StackItem::ModifyStats(seat, source, a.power.into(), a.toughness.into())
        } else {
            let body = self
                .permanent_by_ref(PermanentRef {
                    controller: seat,
                    id: source,
                })
                .expect("validated pump source");
            let host = super::control::Visit::of(body).ok_or("missing pump source identity")?;
            StackItem::SelfPumpWithSkip {
                controller: seat,
                host,
                power: a.power,
                toughness: a.toughness,
                skip: super::skipped_step::Pending {
                    step: super::skipped_step::Step::Turn,
                    count: a.skip_turns,
                    source: Some((body.card.name, host.card_id())),
                    edition: body.card.edition,
                },
            }
        };
        if a.activation_limit.is_some() {
            self.player_mut(seat)
                .battlefield
                .iter_mut()
                .find(|b| b.id == source)
                .unwrap()
                .record_self_pump(donor);
        }
        self.spend_mana_sources(seat, mana);
        self.stack.activate(seat, item);
        if let Some(id) = sacrifice {
            self.sacrifice_permanent_id(seat, id);
        }
        self.stack_pending_triggers();
        Ok(())
    }
    pub fn activate_damage(
        &mut self,
        seat: Seat,
        source: u64,
        target: Target,
    ) -> Result<(), &'static str> {
        self.tap_targeted(seat, source, target, false)
    }
    pub fn activate_prevention(
        &mut self,
        seat: Seat,
        source: u64,
        target: Target,
    ) -> Result<(), &'static str> {
        self.tap_targeted(seat, source, target, true)
    }
    pub(super) fn damage_target_legal(&self, caster: Seat, target: Target, colors: u8) -> bool {
        match target {
            Target::Player(p) => !self.player(p).protected_until_next_turn,
            Target::Creature { controller, id } => {
                self.player(controller).battlefield.iter().any(|b| {
                    b.id == id
                        && (b.power_toughness().is_some() || b.is_planeswalker() || b.is_battle())
                        && b.permanent_targetable_from(caster, controller, colors)
                })
            }
            _ => false,
        }
    }
    pub fn cycle(&mut self, seat: Seat, index: usize) -> Result<(), &'static str> {
        self.cycle_with_target(seat, index, None)
    }
    pub fn cycle_targeting(
        &mut self,
        seat: Seat,
        index: usize,
        target: Seat,
    ) -> Result<(), &'static str> {
        self.cycle_with_target(seat, index, Some(Target::Player(target)))
    }

    pub fn cycle_targeting_stack(
        &mut self,
        seat: Seat,
        index: usize,
        target: Target,
    ) -> Result<(), &'static str> {
        if !matches!(target, Target::Spell(_) | Target::Ability(_)) {
            return Err("invalid cycling counter target");
        }
        self.cycle_with_target(seat, index, Some(target))
    }

    pub(crate) fn can_cycle_hand_card(&self, seat: Seat, index: usize) -> bool {
        self.cycling_payment(seat, index).is_ok()
    }

    fn cycling_payment(
        &self,
        seat: Seat,
        index: usize,
    ) -> Result<(super::PaymentPlan, i32), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let card = p
            .hand
            .get(index)
            .filter(|c| self.nonmana_activation_allowed(c))
            .ok_or("missing cycling ability")?;
        let cost = card.cycling.ok_or("missing cycling ability")?;
        let life = i32::from(card.cycling_life);
        if !p.can_pay_life(life) {
            return Err("cannot pay life");
        }
        let mana = p
            .pay_ability(
                cost,
                0,
                super::Restrictions {
                    protected_hand_card: Some(index),
                    zone_ability: Some(card),
                    ..Default::default()
                },
            )
            .ok_or("cannot pay cycling cost")?;
        Ok((mana, life))
    }

    fn cycle_with_target(
        &mut self,
        seat: Seat,
        index: usize,
        target: Option<Target>,
    ) -> Result<(), &'static str> {
        let (mana, life) = self.cycling_payment(seat, index)?;
        let card = &self.player(seat).hand[index];
        let cycling_trigger = match (card.cycling_random_discard, card.cycling_counter, target) {
            (Some(count), _, Some(Target::Player(player))) => {
                Some(StackItem::DiscardRandom(player, count))
            }
            (Some(count), _, None) => Some(StackItem::DiscardRandom(seat.opponent(), count)),
            (_, Some(rule), None) => self
                .stack_targets()
                .filter(|&(_, target)| rule.legal(self, seat, target))
                .max_by_key(|&(owner, target)| {
                    (owner != seat, self.target_can_be_countered(target))
                })
                .map(|(_, target)| StackItem::CyclingCounter {
                    controller: seat,
                    target,
                    rule,
                }),
            (_, Some(rule), Some(target)) if rule.legal(self, seat, target) => {
                Some(StackItem::CyclingCounter {
                    controller: seat,
                    target,
                    rule,
                })
            }
            (_, None, None) => None,
            _ => return Err("invalid cycling trigger target"),
        };
        let index = index - mana.exiles_before(index);
        self.spend_mana_sources(seat, mana);
        self.change_life(seat, -life);
        let card = self.player_mut(seat).hand.remove(index);
        let origin = super::stack::AbilityOrigin::card(&card);
        self.discard_one(seat, card);
        self.stack
            .activate_with_origin(seat, StackItem::Draw(seat, 1), Some(origin));
        if let Some(trigger) = cycling_trigger {
            self.pending_triggers[seat as usize].push(trigger);
        }
        self.check_losses();
        Ok(())
    }
    fn tap_targeted(
        &mut self,
        seat: Seat,
        source: u64,
        target: Target,
        prevent: bool,
    ) -> Result<(), &'static str> {
        self.check_battlefield_activation(seat, source)?;
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let player = self.player(seat);
        let (index, host) = player
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source)
            .ok_or("missing ability source")?;
        let damage = super::damage::DamageSource::permanent(seat, host);
        if !damage.legal_ability_target(self, target) {
            return Err("invalid target");
        }
        let amount = if prevent {
            host.card.tap_prevent
        } else {
            host.card.tap_damage
        }
        .ok_or("missing targeted ability")?;
        if host.tapped || host.summoning_sick && !host.has_haste() {
            return Err("cannot tap creature");
        }
        let payment = player
            .pay_tap_activation_surcharge(index, 0)
            .ok_or("cannot pay tapped ability surcharge")?;
        self.spend_mana_sources(seat, payment);
        let body = self.players[seat as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source)
            .expect("reserved tapped ability source");
        body.set_tapped(true, &mut self.events);
        self.stack.activate(
            seat,
            if prevent {
                StackItem::Prevent(target, amount, damage)
            } else {
                StackItem::Damage(target, amount, damage)
            },
        );
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }
    fn token_payment(
        &self,
        seat: Seat,
        source: u64,
        chosen_x: Option<u16>,
    ) -> Result<(TokenAbility<'a>, u16, super::PaymentPlan), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let (index, host) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing ability source")?;
        let ability = host.card.tap_tokens.ok_or("missing token ability")?;
        if ability.sacrifice && !host.can_be_sacrificed() {
            return Err("the token ability source cannot be sacrificed");
        }
        if ability.sorcery_speed && !self.main_with_priority_for(seat) {
            return Err("token ability requires sorcery timing");
        }
        if ability.tap && !host.can_pay_tap_cost() {
            return Err("cannot tap source");
        }
        let host_index = [index];
        let limits = if ability.tap {
            super::Restrictions::exclude(&host_index)
        } else {
            super::Restrictions {
                no_sacrifice: if ability.sacrifice { &host_index } else { &[] },
                ..Default::default()
            }
        };
        let symbols = u32::from(ability.cost.x_symbols);
        let pay = |x| p.pay_source_ability(source, ability.cost, u32::from(x) * symbols, limits);
        let x = match chosen_x {
            Some(x) if symbols > 0 || x == 0 => x,
            Some(_) => return Err("token ability has no X cost"),
            None if symbols > 0 => p.max_payable_x(|x| pay(x).is_some()),
            None => 0,
        };
        Ok((ability, x, pay(x).ok_or("cannot pay token ability")?))
    }
    pub fn can_activate_tokens(&self, seat: Seat, source: u64) -> bool {
        self.token_payment(seat, source, Some(0)).is_ok()
    }
    pub fn discovers_token_activation(&self, seat: Seat, source: u64) -> bool {
        let Ok((ability, x, payment)) = self.token_payment(seat, source, None) else {
            return false;
        };
        let host = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .unwrap();
        !ability.ai_never
            && (ability.cost.x_symbols == 0 || x > 0)
            && self.approves_ability_payment(seat, &host.card, &payment)
            && self.preserves_main_casts(seat, None, |game| {
                game.spend_token_cost(seat, source, ability, payment);
            })
    }
    pub(super) fn approves_ability_payment(
        &self,
        seat: Seat,
        host: &Card,
        payment: &super::PaymentPlan,
    ) -> bool {
        let p = self.player(seat);
        let Some(max) = p.sacrifice_ceiling(crate::state_evaluator::PaymentFor::Ability(host))
        else {
            return true;
        };
        payment
            .iter()
            .filter(|a| a.sacrifice_outlet.is_some())
            .all(|a| crate::state_evaluator::sacrifice_value(&p.battlefield[a.index]) <= max)
    }
    /// Check the actual board and floating mana left by an activation before committing it.
    pub(super) fn preserves_main_casts(
        &self,
        seat: Seat,
        except: Option<usize>,
        spend: impl FnOnce(&mut Self),
    ) -> bool {
        let p = self.player(seat);
        let available: Vec<_> = p
            .hand
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                Some(*i) != except
                    && !c.is_land()
                    && !c.no_mana_cost
                    && !c.has_type("Instant")
                    && !self.spell_has_flash(seat, c)
                    && self.permits_spell(seat, c, super::CastFrom::Hand(*i))
                    && p.predicts_payment(c)
            })
            .map(|(_, c)| (c.game_id, c.name))
            .collect();
        if available.is_empty() {
            return true;
        }
        let mut copy = self.clone();
        spend(&mut copy);
        let p = copy.player(seat);
        available.iter().all(|&(id, name)| {
            p.hand
                .iter()
                .any(|c| c.game_id == id && c.name == name && p.predicts_payment(c))
        })
    }
    pub fn spares_mana(&self, seat: Seat, cost: u32) -> bool {
        if cost == 0 {
            return true;
        }
        let Some(payment) = self
            .player(seat)
            .pay_ability(ManaCost::ZERO, cost, Default::default())
        else {
            return false;
        };
        self.preserves_main_casts(seat, None, |game| game.spend_mana_sources(seat, payment))
    }
    pub fn activate_tokens(&mut self, seat: Seat, source: u64) -> Result<(), &'static str> {
        self.activate_token_ability(seat, source, None)
    }
    pub fn activate_tokens_with_x(
        &mut self,
        seat: Seat,
        source: u64,
        x: u16,
    ) -> Result<(), &'static str> {
        self.activate_token_ability(seat, source, Some(x))
    }
    fn spend_token_cost(
        &mut self,
        seat: Seat,
        source: u64,
        ability: TokenAbility<'a>,
        payment: super::PaymentPlan,
    ) {
        if ability.tap {
            self.players[seat as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == source)
                .expect("validated token ability source")
                .set_tapped(true, &mut self.events);
        }
        self.spend_mana_sources(seat, payment);
        if ability.sacrifice {
            self.sacrifice_permanent_id(seat, source);
        }
    }
    fn activate_token_ability(
        &mut self,
        seat: Seat,
        source: u64,
        chosen_x: Option<u16>,
    ) -> Result<(), &'static str> {
        let (ability, x, payment) = self.token_payment(seat, source, chosen_x)?;
        let host = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .expect("validated token ability source");
        let edition = host.card.edition;
        let origin = super::stack::AbilityOrigin::permanent(host);
        let item = if ability.attach_named_equipment.is_some() {
            StackItem::EquipCreatedToken(seat, edition, ability)
        } else if ability.mill > 0 {
            StackItem::TokensThenMill(seat, edition, ability.effect, ability.mill)
        } else {
            StackItem::Tokens(seat, edition, ability.effect, x)
        };
        self.stack.activate_with_origin(seat, item, Some(origin));
        self.spend_token_cost(seat, source, ability, payment);
        self.stack_pending_triggers();
        Ok(())
    }
    /// Find a legal attachment that improves the board while preserving currently playable spells.
    pub fn preferred_equip_target(&self, seat: Seat, equipment: u64) -> Option<u64> {
        let main = self.main_with_priority_for(seat);
        if !main && !self.can_equip_as_instant(seat) {
            return None;
        }
        let p = self.player(seat);
        let item = p
            .battlefield
            .iter()
            .find(|b| b.id == equipment && self.nonmana_activation_allowed(&b.card))?;
        let kind = if item.card.equipment.is_some() {
            AttachKind::Equip
        } else {
            AttachKind::Fortify
        };
        let source = PermanentRef {
            controller: seat,
            id: equipment,
        };
        if !main && (kind != AttachKind::Equip || self.stack.iter().any(|entry| {
            matches!(entry, StackItem::Equip { source: pending, .. } if *pending == source)
        })) {
            return None;
        }
        let cost = self.attachment_mana_cost(seat, kind, kind.cost(&item.card)?, None)?;
        let rank = |b: &super::InPlay| {
            kind.matches(b).then_some((
                b.card.commander.is_some(),
                !b.summoning_sick,
                b.power_toughness().unwrap_or_default(),
            ))
        };
        let attached = item.equipment_target(seat);
        let current = attached
            .filter(|t| t.controller == seat)
            .and_then(|t| self.permanent_by_ref(t))
            .and_then(rank);
        let (_, target) = p
            .battlefield
            .iter()
            .filter(|b| {
                b.id != equipment && b.permanent_targetable_from(seat, seat, item.card.colors)
            })
            .filter_map(|b| rank(b).map(|value| (value, b.id)))
            .filter(|(value, id)| {
                let target = PermanentRef {
                    controller: seat,
                    id: *id,
                };
                attached != Some(target)
                    && current.is_none_or(|c| *value > c)
                    && self.gear_can_attach(source, target)
            })
            .max()?;
        let payment = p.pay_source_ability(equipment, cost, 0, Default::default())?;
        (self.approves_ability_payment(seat, &item.card, &payment)
            && self.preserves_main_casts(seat, None, |g| g.spend_mana_sources(seat, payment)))
        .then_some(target)
    }

    pub(crate) fn equip_plays(&self, seat: Seat) -> impl Iterator<Item = (u64, u64)> + '_ {
        let board = if self.main_with_priority_for(seat) || self.can_equip_as_instant(seat) {
            self.player(seat).battlefield.as_slice()
        } else {
            &[]
        };
        board
            .iter()
            .filter(|b| b.card.equipment.is_some() || b.card.fortification.is_some())
            .filter_map(move |b| self.preferred_equip_target(seat, b.id).map(|t| (b.id, t)))
    }

    pub fn equip(&mut self, equipment: u64, target: u64) -> Result<(), &'static str> {
        self.activate_attachment(self.active, equipment, target, AttachKind::Equip, None)
    }

    /// Activate equip for the priority holder with a specific printed or alternative cost.
    pub fn equip_with_payment(
        &mut self,
        seat: Seat,
        equipment: u64,
        target: u64,
        payment: EquipPayment,
    ) -> Result<(), &'static str> {
        self.activate_attachment(seat, equipment, target, AttachKind::Equip, Some(payment))
    }

    pub fn fortify(&mut self, fortification: u64, target: u64) -> Result<(), &'static str> {
        self.activate_attachment(
            self.active,
            fortification,
            target,
            AttachKind::Fortify,
            None,
        )
    }

    pub(crate) fn equip_for(
        &mut self,
        seat: Seat,
        equipment: u64,
        target: u64,
    ) -> Result<(), &'static str> {
        let source = PermanentRef {
            controller: seat,
            id: equipment,
        };
        let kind = if self
            .permanent_by_ref(source)
            .is_some_and(|b| b.card.equipment.is_some())
        {
            AttachKind::Equip
        } else {
            AttachKind::Fortify
        };
        self.activate_attachment(seat, equipment, target, kind, None)
    }

    fn activate_attachment(
        &mut self,
        seat: Seat,
        equipment: u64,
        target: u64,
        kind: AttachKind,
        chosen: Option<EquipPayment>,
    ) -> Result<(), &'static str> {
        if !(self.main_with_priority_for(seat)
            || kind == AttachKind::Equip && self.can_equip_as_instant(seat))
        {
            return Err("attach ability requires sorcery timing");
        }
        let p = self.player(seat);
        let equipment_card = p
            .battlefield
            .iter()
            .find(|b| b.id == equipment && self.nonmana_activation_allowed(&b.card))
            .ok_or("not controlled equipment")?;
        let cost = kind
            .cost(&equipment_card.card)
            .ok_or("missing attach ability")?;
        let cost = self
            .attachment_mana_cost(seat, kind, cost, chosen)
            .ok_or("first equip alternative cost is unavailable")?;
        let colors = equipment_card.card.colors;
        let origin = super::stack::AbilityOrigin::permanent(equipment_card);
        if !p.battlefield.iter().any(|b| {
            b.id == target && kind.matches(b) && b.permanent_targetable_from(seat, seat, colors)
        }) {
            return Err("invalid target for attach ability");
        }
        let payment = p
            .pay_source_ability(equipment, cost, 0, Default::default())
            .ok_or("cannot pay attach cost")?;
        self.stack.activate_with_origin(
            seat,
            StackItem::Equip {
                controller: seat,
                source: PermanentRef {
                    controller: seat,
                    id: equipment,
                },
                target: PermanentRef {
                    controller: seat,
                    id: target,
                },
                kind,
            },
            Some(origin),
        );
        if kind == AttachKind::Equip {
            let turn = self.turn;
            self.player_mut(seat).last_equip_turn = Some(turn);
        }
        self.spend_mana_sources(seat, payment);
        self.stack_pending_triggers();
        Ok(())
    }
    pub(super) fn resolve_ability(
        &mut self,
        item: StackItem<'a>,
        selection: super::ResolutionChoice<'_, '_>,
        mut hand_choice: Option<super::HandChoice<'_, 'a, '_>>,
    ) -> Result<(), &'static str> {
        let library_choice = match selection {
            super::ResolutionChoice::Library([choice]) => Some(choice),
            _ => None,
        };
        match item {
            StackItem::Investigate(seat, edition, count) => {
                self.investigate(seat, edition, usize::from(count))?
            }
            StackItem::CopyActivation(pending) => {
                self.copy_activated_ability(pending, selection)?
            }
            StackItem::BattleDefeated(defeated) => self.apply_battle_defeat(defeated, selection)?,
            StackItem::MandatoryTrigger(..) | StackItem::SourcedAbility(..) => {
                unreachable!("trigger metadata is recorded on stack insertion")
            }
            StackItem::NoteCreatureType(note) => self.resolve_creature_type_note(&note, selection),
            StackItem::CastMill(seat, rule) => self.resolve_paid_mill(seat, rule, selection),
            StackItem::CopyOnCast { original, count } => {
                self.stack.begin_target_batch();
                for _ in 0..count {
                    let target = self
                        .retarget_copy(original.caster, &original, original.target)
                        .unwrap_or(original.target);
                    self.push_spell_copy(original.caster, &original, target);
                }
                self.stack.finish_target_batch(self.active);
            }
            StackItem::ArtifactControl(ability) => self.resolve_artifact_control(ability),
            StackItem::DoorKey(seat, target, colors) => {
                self.resolve_door_key(seat, target, colors, None)
            }
            StackItem::StickerAttackTap(seat, visit, rule) => {
                if let Some(source) = visit
                    .last_known(self)
                    .and_then(|b| b.signed_power_toughness())
                {
                    let opponents: Vec<_> = self.opponents(seat).collect();
                    for other in opponents {
                        for b in &mut self.players[other as usize].battlefield {
                            if b.signed_power_toughness()
                                .is_some_and(|s| rule.matches(source, s))
                            {
                                b.set_tapped(true, &mut self.events);
                            }
                        }
                    }
                }
            }
            StackItem::StickerAttack(seat, visit, effect) => {
                self.resolve_sticker_attack(seat, visit, effect)
            }
            StackItem::ModifyStatsOnVisit(visit, power, toughness) => {
                if let Some(target) = visit.find(self) {
                    self.modify_stats(target, power, toughness);
                }
            }
            StackItem::RemoveStatCounters(visit, kind, amount) => {
                if let Some(target) = visit.find(self)
                    && let Some(body) = self
                        .player_mut(target.controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == target.id)
                {
                    let counters = body.counter_mut(kind);
                    *counters = counters.saturating_sub(amount);
                }
            }
            StackItem::GrantFlyingOnVisit(visit) => {
                if let Some(target) = visit.find(self) {
                    self.grant_flying_until_cleanup(target.controller, target.id);
                }
            }
            StackItem::PumpForBlockers(visit) => {
                if let Some(target) = visit.find(self) {
                    let count = self
                        .blocking_creature_count(target)
                        .try_into()
                        .unwrap_or(i32::MAX);
                    self.modify_stats(target, count, count);
                }
            }
            StackItem::Bolster(seat, count) => self.resolve_bolster(seat, count, selection)?,
            StackItem::TicketSticker(seat, visit, rule) => {
                self.apply_sticker_entry(seat, visit, rule, selection)?
            }
            StackItem::Meld(trigger) => self.apply_meld(trigger, selection),
            StackItem::SetStickerStats(seat, visit) => {
                self.apply_sticker_stats(seat, visit, selection)
            }
            StackItem::StickerAttackLetter(visit) => self.apply_sticker_letter(visit, selection),
            StackItem::PumpUntilEndOfTurn(visit, power, toughness, lifelink) => {
                let stamp = self.next_effect_timestamp();
                if let Some(r) = visit.find(self)
                    && let Some(b) = self
                        .player_mut(r.controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == r.id)
                {
                    b.until_end_power = b.until_end_power.saturating_add(power);
                    b.until_end_toughness = b.until_end_toughness.saturating_add(toughness);
                    if lifelink {
                        b.grant_until_cleanup(TemporaryKeyword::Lifelink, stamp);
                    }
                }
            }
            StackItem::DoorTargets(p) => self.resolve_door_targets(p),
            StackItem::DoorDraw(seat, cards, life) => {
                self.draw_cards(seat, cards);
                self.change_life(seat, -i32::from(life));
            }
            StackItem::AloneDeathtouch(visit, power) => {
                let stamp = self.next_effect_timestamp();
                if let Some(r) = visit.find(self)
                    && let Some(b) = self
                        .player_mut(r.controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == r.id)
                {
                    b.until_end_power = b.until_end_power.saturating_add(power);
                    b.grant_until_cleanup(TemporaryKeyword::Deathtouch, stamp);
                }
            }
            StackItem::PhaseSacrifice(p) => self.apply_phase_sacrifice(p, None, true),
            StackItem::PhaseTrigger(p) => self.resolve_phase_trigger(*p, selection, &[])?,
            StackItem::DonateCreature(p) => p.resolve(self),
            StackItem::GiveToOpponent { controller, visit } => {
                if let Some(source) = visit.find(self) {
                    let opponent = match selection {
                        super::ResolutionChoice::Player(seat) => Some(seat),
                        _ => {
                            let choices: Vec<_> = self.opponents(controller).collect();
                            self.choose_player(controller, &choices, super::PlayerChoice::Curse)
                        }
                    };
                    if let Some(opponent) = opponent {
                        self.gain_control(source, opponent, false);
                    }
                }
            }
            StackItem::SkipOpponentsStep(controller, skip) => {
                self.schedule_opponents_skip(controller, skip)
            }
            StackItem::SelfPumpWithSkip {
                controller,
                host,
                power,
                toughness,
                skip,
            } => {
                if let Some(source) = host.find(self) {
                    self.modify_stats(source, i32::from(power), i32::from(toughness));
                }
                self.schedule_skip(controller, skip);
            }
            StackItem::UpkeepLifeTutor(seat, name, life) => {
                if self.wants_to_pay_for_upkeep_tutor(seat, life) {
                    self.finish_upkeep_life_tutor(seat, name, life, None);
                }
            }
            StackItem::SacrificeUnlessLand(seat, source) => {
                let land = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.is_land())
                    .min_by_key(|b| (!b.tapped, crate::state_evaluator::sacrifice_value(b)))
                    .map(|b| b.id);
                self.sacrifice_land_or_source(seat, source, land)?;
            }
            StackItem::Protection(ability) => self.resolve_default_protection(ability),
            StackItem::GraveyardDeath {
                controller,
                id,
                action,
            } => self.resolve_graveyard_death(controller, id, action)?,
            StackItem::ScheduleGraveyardReturn(seat, id) => {
                self.end_step_card_returns[seat as usize].push(id);
            }
            StackItem::ReturnTransformed(seat, source, edition, token) => {
                self.return_transformed(seat, source, edition, token)?;
            }
            StackItem::EndStepGraveyardReturn(seat, returning) => {
                if let Some(card) = returning.card {
                    self.return_graveyard_card(seat, card, returning.tapped);
                }
            }
            StackItem::UntapLands(seat, limit) => self.untap_preferred_lands(seat, limit),
            StackItem::RemoveDelayedTokens(tokens) => self.remove_delayed_tokens(tokens),
            StackItem::Airbend(trigger) => self.resolve_airbend(trigger),
            StackItem::ImprintFromHand(controller, source, filter) => {
                let choice = self.imprint_choice(controller, filter);
                self.imprint_from_hand(controller, source, choice);
            }
            StackItem::ImprintLibraries(source, count) => {
                self.imprint_top_of_libraries(source, count)
            }
            StackItem::ImprintCastSpell {
                caster,
                source,
                spell,
            } => {
                self.resolve_pool_offer(caster, source, spell, selection)?;
            }
            StackItem::GrantBloodthirst { spell, amount } => {
                if let Some(target) = self.stack.iter_mut().find_map(|entry| match entry {
                    StackItem::Spell(target) if target.id == spell => Some(target),
                    _ => None,
                }) {
                    target.bloodthirst_granted = target.bloodthirst_granted.saturating_add(amount);
                }
            }
            StackItem::PossibilityStorm {
                caster,
                spell,
                types,
            } => {
                self.resolve_storm_offer(caster, spell, types, selection)?;
            }
            StackItem::GainExperience(seat, amount) => self.gain_experience(seat, amount),
            StackItem::GainEnergy(seat, amount) => self.gain_energy(seat, amount),
            StackItem::MutationDrain(controller, visit, at_trigger) => {
                let count = visit
                    .last_known(self)
                    .map_or(at_trigger, InPlay::mutation_count);
                self.drain_opponent(controller, count, count);
            }
            StackItem::LifeDrain(controller, loss, gain) => {
                self.drain_opponent(controller, loss, gain)
            }
            StackItem::SacrificeDrain(pending) => self.resolve_sacrifice_drain(pending),
            StackItem::Loyalty(pending) => self.resolve_loyalty(pending, selection)?,
            StackItem::SuspendUpkeep(seat, id) => self.remove_suspend_counter(seat, id),
            StackItem::SuspendCast(seat, id) => self.cast_exiled(seat, id, true, None)?,
            StackItem::Rebound(seat, id) => self.cast_rebound(seat, id),
            StackItem::ReturnDyingCard(card, _) => {
                if let Some(card) = card
                    && let Some(index) = self
                        .player(card.owner)
                        .graveyard
                        .iter()
                        .position(|c| c.graveyard_id == Some(card.id))
                {
                    let returned = self.player_mut(card.owner).graveyard.remove(index);
                    self.move_card(card.owner, returned, super::Destination::Hand);
                }
            }
            StackItem::SuspendOnDeath(card, time) => {
                if let Some(card) = card {
                    self.suspend_from_graveyard(card, time);
                }
            }
            StackItem::Cascade(seat, value) => self.cascade(seat, value, None)?,
            StackItem::PactPayment(seat, cost) => self.settle_pact(seat, cost, true),
            StackItem::WinAtLife(seat, life) => {
                if self.player(seat).life == life && !self.win_prevented(seat) {
                    self.outcome = Outcome::Win(seat);
                }
            }
            StackItem::Counter(id) => self.counter_spell(id),
            StackItem::CounterUnlessPaid {
                controller,
                id,
                fee,
            } => {
                let pay = match selection {
                    super::ResolutionChoice::PayCounterFee(pay) => Some(pay),
                    _ => None,
                };
                self.resolve_counter_fee(
                    controller,
                    Target::Spell(id),
                    Some(super::CounterFee::Generic(fee)),
                    0,
                    super::Destination::Graveyard,
                    pay,
                )?;
            }
            StackItem::CounterOnCast {
                controller,
                id,
                source,
                follow_up,
            } => {
                self.resolve_cast_counter(controller, id, source, follow_up);
            }
            StackItem::RevealForCounter { controller, id, .. } => {
                if !matches!(selection, super::ResolutionChoice::RevealPeeked(false)) {
                    self.reveal_for_spell_counter(controller, id);
                }
            }
            StackItem::CounterThenTokens {
                id,
                recipient,
                edition,
                effect,
            } => {
                self.counter_spell(id);
                self.make_tokens(recipient, edition, effect, 0)?;
            }
            StackItem::CyclingCounter {
                controller,
                target,
                rule,
            } => {
                let (accept, pay) = match selection {
                    super::ResolutionChoice::CyclingCounter { accept, pay } => (accept, pay),
                    _ => (
                        !rule.optional || rule.controlled_by_someone_else(self, controller, target),
                        None,
                    ),
                };
                if accept {
                    self.apply_cycling_counter(controller, target, rule, pay)?;
                }
            }
            StackItem::EntryCounter {
                targets,
                target,
                optional,
                controller,
                owner,
            } => {
                if (!optional || owner != controller) && targets.valid(self, target) {
                    self.counter_stack_target(target);
                }
            }
            StackItem::DamageAll(n, colors) => self.damage_all(n, None, colors),
            StackItem::ActivatedSelection(seat, rule) => {
                self.select_library(seat, rule, library_choice)?
            }
            StackItem::EnteringPowerDamage(opponent, pending) => {
                self.deal_damage(
                    Target::Player(opponent),
                    pending.amount(self),
                    true,
                    pending.source.at_resolution(self),
                );
            }
            StackItem::EntryDamage(pending) => {
                self.resolve_targeted_damage(pending, selection)?;
            }
            StackItem::Damage(target, n, source) => {
                if source.legal_ability_target(self, target) {
                    self.deal_damage(target, n, true, source);
                }
            }
            StackItem::Prevent(target, n, source) => {
                if source.legal_ability_target(self, target) {
                    self.add_shield(target, n);
                }
            }
            StackItem::Ward(trigger) => self.finish_ward(trigger, selection)?,
            StackItem::TargetTrigger(trigger) => self.resolve_target_trigger(trigger, selection),
            StackItem::Prepare(seat, source, rule) => {
                self.finish_preparation(seat, source, rule, selection)
            }
            StackItem::Attack(seat, _, _, super::AttackTrigger::PlayFromGraveyard, _) => {
                self.play_graveyard_on_attack(seat, selection)?;
            }
            StackItem::Attack(seat, id, defending, trigger, pay) => {
                self.resolve_attack_trigger(seat, id, defending, trigger, pay)
            }
            StackItem::DoubleAttackerCounters(placer, attacker) => {
                self.double_attacker_counters(placer, attacker);
            }
            StackItem::ReturnOnDeath {
                owner,
                source,
                counter,
            } => {
                let origin = super::counters::EntryOrigin::from_graveyard(
                    &self.player(owner).graveyard,
                    Some(counter),
                );
                let restrictions = self.graveyard_and_library_entries();
                let returning: Vec<_> = self
                    .player_mut(owner)
                    .graveyard
                    .extract_if(.., |c| {
                        c.graveyard_source == Some(source) && restrictions.allows(c)
                    })
                    .map(|mut c| {
                        c.graveyard_source = None;
                        c
                    })
                    .collect();
                self.return_cards_together(
                    owner,
                    returning,
                    origin,
                    matches!(counter, super::zone::ReturnCounter::Stun(_)),
                );
            }
            StackItem::Proliferate(seat) => self.proliferate_for_ai(seat)?,
            StackItem::ReturnWhenMilled(seat, id) | StackItem::ReturnOnLandEntry(seat, id) => {
                self.return_from_graveyard(seat, id, false)
            }
            StackItem::UpkeepGraveyardReturn(seat, id, color) => {
                self.finish_upkeep_graveyard_return(seat, id, color, selection);
            }
            StackItem::ReturnTappedOnCast(seat, id) => self.return_from_graveyard(seat, id, true),
            StackItem::Regenerate(seat, id) => self.resolve_regeneration(seat, id),
            StackItem::DestroyDamaged(target) => self.destroy_target(target, true),
            StackItem::ExileDamaged(visit) => {
                if let Some(target) = visit.find(self) {
                    self.move_from_battlefield(
                        target.controller,
                        target.id,
                        super::Destination::Exile,
                    )?;
                }
            }
            StackItem::DiscardRandom(target, amount) => {
                self.discard_random(target, usize::from(amount))
            }
            StackItem::TokensThenMill(seat, edition, effect, n) => {
                self.make_tokens(seat, edition, effect, 0)?;
                self.mill(seat, usize::from(n));
            }
            StackItem::EquipCreatedToken(seat, edition, ability) => {
                let choices = match selection {
                    super::ResolutionChoice::TokenAttachments(choices) => Some(choices),
                    _ => None,
                };
                self.equip_created_token(seat, edition, ability, choices)?;
            }
            StackItem::Retaliation(ability) => {
                if ability.legal(self) {
                    self.destroy_target(ability.target.target(), true);
                }
            }
            StackItem::DividedCreatureDamage(source, shares) => {
                let mut counters = super::damage::DamageCounters::default();
                for (target, amount) in shares {
                    if source.legal_ability_target(self, target) {
                        self.apply_damage(target, amount, true, source, None, &mut counters);
                    }
                }
                counters.place(self, true);
            }
            StackItem::Saddle(source) => {
                if let Some(b) = self
                    .player_mut(source.controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == source.id)
                {
                    b.saddled = true;
                }
            }
            StackItem::Station(payment) => {
                if let Some(host) = self.permanent_by_ref(payment.host) {
                    let power =
                        self.permanent_by_ref(payment.tapped)
                            .map_or(payment.last_power, |b| {
                                self.tap_power(
                                    payment.host.controller,
                                    host,
                                    super::tap_creatures::Kind::Station,
                                    b,
                                )
                                .unwrap_or(0)
                                .min(i64::from(u16::MAX)) as u16
                            });
                    self.put_charge_counters(payment.host.controller, payment.host.id, power);
                }
            }
            StackItem::CopySelfToken(pending) => self.resolve_copy_token(pending)?,
            StackItem::CopyCreatureSnapshot(seat, snapshot) => self.create_token_copies(
                seat,
                std::sync::Arc::unwrap_or_clone(snapshot),
                super::copy_tokens::CopyEffect::Plain,
                1,
            )?,
            StackItem::CopyEnteringPermanent(pending) => {
                self.resolve_entry_copy_trigger(pending, selection)?;
            }

            StackItem::WithdrawAttacker(visit) => {
                if matches!(selection, super::ResolutionChoice::WithdrawAttacker(true)) {
                    self.untap_and_withdraw(visit);
                }
            }
            StackItem::DrawToWithdraw(controller, visit) => {
                let pay = match selection {
                    super::ResolutionChoice::DefendingPlayerPaysDraw(pay) => pay,
                    _ => visit
                        .find(self)
                        .and_then(|r| self.permanent_by_ref(r))
                        .is_some_and(|b| b.tapped),
                };
                if pay && self.can_draw(controller) {
                    self.draw_cards(controller, 1);
                    self.untap_and_withdraw(visit);
                }
            }
            StackItem::CombatLoot(seat) => {
                if !self.player(seat).library.is_empty() {
                    self.optional_loot(seat, None)?;
                }
            }
            StackItem::CastLoot {
                seat,
                draw,
                discard,
            } => {
                let accept = match selection {
                    super::ResolutionChoice::CastLoot(accept) => accept,
                    _ => {
                        self.player(seat).library.len() >= usize::from(draw)
                            || self.wins_empty_draw(seat)
                    }
                };
                if accept && self.can_draw(seat) {
                    self.draw_then_discard(seat, draw, discard, false, |game, n| {
                        game.choose_discards(seat, n)
                    })?;
                }
            }
            StackItem::PumpAndUntap {
                seat,
                power,
                toughness,
            } => {
                for body in &mut self.players[seat as usize].battlefield {
                    if body.power_toughness().is_some() {
                        body.until_end_power = body.until_end_power.saturating_add(power);
                        body.until_end_toughness =
                            body.until_end_toughness.saturating_add(toughness);
                    }
                }
                for body in &mut self.players[seat as usize].battlefield {
                    if body.power_toughness().is_some() {
                        body.untap(&mut self.events);
                    }
                }
            }
            StackItem::Animate(source, rule) => self.resolve_animation(source, rule),
            StackItem::ShrinkAll(amount) => {
                for seat in [Seat::One, Seat::Two] {
                    for b in &mut self.player_mut(seat).battlefield {
                        if b.power_toughness().is_some() {
                            b.until_end_power = b.until_end_power.saturating_sub(i32::from(amount));
                            b.until_end_toughness =
                                b.until_end_toughness.saturating_sub(i32::from(amount));
                        }
                    }
                }
            }
            StackItem::TurnUpLifeLoss(target, n) => {
                if !self.player(target).protected_until_next_turn {
                    self.change_life(target, -i32::from(n));
                }
            }
            StackItem::ExileGraveyardCard(pending) => {
                let color = match selection {
                    super::ResolutionChoice::GraveyardMana(color) => Some(color),
                    _ => None,
                };
                self.finish_graveyard_exile(pending, color)?;
            }
            StackItem::TargetedPoison(seat, n) => {
                if !self.player(seat).protected_until_next_turn {
                    self.give_poison(seat, n, true);
                }
            }
            StackItem::Poison(seat, n) => self.give_poison(seat, n, true),
            StackItem::RevealDiscard {
                caster,
                victim,
                rule,
            } => {
                if !self.player(victim).protected_until_next_turn {
                    let chosen = match selection {
                        super::ResolutionChoice::RevealedDiscard(i) => Some(i),
                        _ => None,
                    };
                    self.revealed_discard(caster, victim, rule, chosen)?;
                }
            }
            StackItem::Blink(blink) => self.apply_blink(blink, None),
            StackItem::LoseHalfLife(seat) => self.lose_half_life(seat, true),
            StackItem::SharedCreatureTypeMana(trigger) => {
                if !(trigger.optional
                    && matches!(
                        selection,
                        super::ResolutionChoice::OptionalPermanentTrigger(false)
                    ))
                {
                    self.resolve_shared_creature_type_mana(trigger);
                }
            }
            StackItem::CombatMill(victim, count) => {
                if self.player_result(victim) == Some(super::PlayerResult::Playing) {
                    self.mill(victim, count);
                }
            }
            StackItem::CombatDiscard {
                victim,
                count,
                random,
            } => {
                if self.player_result(victim) == Some(super::PlayerResult::Playing) {
                    if random {
                        self.discard_random(victim, usize::from(count));
                    } else {
                        self.draw_then_discard(victim, 0, count, false, |game, n| {
                            game.choose_discards(victim, n)
                        })?;
                    }
                }
            }
            StackItem::EntryCard(rule) => self.resolve_entry_card(rule, None),
            StackItem::EntryGraveyard(trigger) => {
                self.resolve_entry_graveyard(trigger, selection)?;
            }
            StackItem::SacrificeForCounters {
                host,
                count,
                activator,
                gain_life,
            } => {
                self.put_plus_counters(activator, host.controller, host.id, count);
                self.change_life_from_ability(activator, i32::from(gain_life), activator);
            }
            StackItem::BoardAbility(pending) => {
                self.resolve_board_ability(pending, selection, hand_choice)?
            }
            StackItem::ReturnDrawExile(seat, source) => self.return_linked_draw_exile(seat, source),
            StackItem::ChooseSource(pending) => {
                let choose = match selection {
                    super::ResolutionChoice::SourceChoices(choose) => Some(choose),
                    _ => None,
                };
                self.resolve_source_choices(pending, choose)?;
            }
            StackItem::TapEnchanted {
                aura,
                attached,
                tapped,
            } => {
                if let Some(subject) = aura.last_known(self).and_then(|b| b.enchanted) {
                    let current = match attached {
                        Some((prior, visit)) if subject == prior => visit.find(self),
                        _ => Some(subject),
                    };
                    if let Some(r) = current
                        && let Some(b) = self.players[r.controller as usize]
                            .battlefield
                            .iter_mut()
                            .find(|b| b.id == r.id)
                    {
                        b.set_tapped(tapped, &mut self.events);
                    }
                }
            }
            StackItem::Transform(visit, transforms, land_count) => {
                if land_count
                    .is_none_or(|(controller, count)| self.player(controller).has_land_count(count))
                    && let Some(source) = visit.find(self)
                    && self
                        .permanent_by_ref(source)
                        .is_some_and(|body| body.transforms == transforms)
                {
                    self.transform_permanent(source);
                }
            }
            StackItem::PutPlusCounters(seat, id, count) => {
                self.put_plus_counters(seat, seat, id, count)
            }
            StackItem::PutStatCounters {
                controller,
                source,
                counter,
                count,
                optional,
            } => {
                if let Some(target) = source.find(self)
                    && (!optional
                        || match selection {
                            super::ResolutionChoice::OptionalPermanentTrigger(choice) => choice,
                            _ => self.take_optional_counter(target),
                        })
                {
                    self.place_stat_counters(
                        controller,
                        target.controller,
                        target.id,
                        counter,
                        count,
                    );
                }
            }
            StackItem::TargetedLifeCounter(pending) => pending.resolve(self),
            StackItem::Modular(pending) => pending.resolve(self),
            StackItem::PreventionCounters(controller, visit, amount) => {
                if let Some(host) = visit.find(self) {
                    self.put_plus_counters(controller, host.controller, host.id, amount);
                }
            }
            StackItem::PreventPlayerDamage(owner, source, edition) => self.add_source_effect(
                owner,
                super::player_effect::PlayerEffect::PreventDamageToController,
                source,
                edition,
            ),
            StackItem::PersistentMana(seat, color) => {
                self.player_mut(seat)
                    .mana_pool
                    .push(u16::from(color) | crate::mana::PERSISTENT);
            }
            StackItem::ChangeLifeFrom {
                player,
                amount,
                controller,
            } => {
                self.change_life_from_ability(player, amount, controller);
            }
            StackItem::ChangeLife(seat, amount) => {
                self.change_life_from_ability(seat, amount, seat)
            }
            StackItem::LoseGame(seat) => {
                let mut losses = [false; Seat::MAX];
                losses[seat as usize] = !self.loss_prevented(seat);
                self.apply_game_losses(losses);
            }
            StackItem::GainTickets(seat, count) => self.gain_tickets(seat, count),
            StackItem::TriggeredDiscard { target, count } => {
                self.resolve_triggered_discard(target, count)?
            }
            StackItem::ControllerLifeTrigger(seat, rule) => rule.resolve(self, seat),
            StackItem::IncreaseSpeed(seat) => self.increase_speed(seat),
            StackItem::ModifyStats(seat, source, power, toughness) => {
                self.modify_stats(
                    PermanentRef {
                        controller: seat,
                        id: source,
                    },
                    power,
                    toughness,
                );
            }
            StackItem::DrawForColors(seat) => {
                let colors = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .fold(0, |mask, b| mask | b.card.colors);
                self.draw_cards(seat, (colors & 31).count_ones() as u16);
            }
            StackItem::CombatGraveyardReturn(seat, id) => {
                self.pay_combat_graveyard_return(seat, id, true)
            }
            StackItem::GraveyardEntryReturn(seat, id, entrant) => {
                if !matches!(
                    selection,
                    super::ResolutionChoice::OptionalPermanentTrigger(false)
                ) {
                    self.return_graveyard_attachment(seat, id, entrant);
                }
            }
            StackItem::Channel(event) => self.resolve_channel(event, None)?,
            StackItem::Ninjutsu(effect) => self.resolve_ninjutsu(effect),
            StackItem::CombatExileUntilNonland(pending) => {
                self.resolve_combat_exile_until_nonland(pending, selection)
            }
            StackItem::DamageLifeLossTransform(trigger) => {
                self.resolve_damage_life_loss_transform(trigger)
            }
            StackItem::ProtectOtherAttackers(source) => self.protect_other_attackers(source),
            StackItem::CombatHit(effect, seat, damage) => {
                let accept = self.wants_combat_draw(seat, effect);
                self.resolve_combat_hit(seat, effect, accept, damage);
            }
            StackItem::Bloodrush(effect) => self.resolve_bloodrush(effect),
            StackItem::ZoneCounters(pending) => self.resolve_zone_counters(pending),
            StackItem::Forecast(seat, draws, each) => {
                if each {
                    self.draw_for_players_in_turn_order(draws, |_| true);
                } else {
                    self.draw_cards(seat, draws);
                }
            }
            StackItem::HandSearch(seat, filter, host) => {
                self.finish_preferred_hand_search(seat, filter, host)
            }
            StackItem::SplitDamage(p) => self.resolve_redirection(p),
            StackItem::SpellReturn(seat, source, edition) => self.add_source_effect(
                seat,
                super::player_effect::PlayerEffect::NextHandSpell,
                source,
                edition,
            ),
            StackItem::Monstrosity(seat, source, n) => self.resolve_monstrosity(seat, source, n),
            StackItem::LibraryMana(activation) => self.finish_library_mana(activation, None),
            StackItem::MillToLand { target, .. } => self.mill_through_land(target),
            StackItem::UpkeepTime(seat, id) => self.put_time_counters(seat, id, 1),
            StackItem::Heist(heist) => self.finish_heist(heist),
            StackItem::ShuffleHandAndGraveyard(seat, n) => {
                self.shuffle_hand_and_graveyard_draw(seat, n)
            }
            StackItem::UpkeepCharge(seat, id) => {
                if self.ai_charge_at_upkeep(seat, id) {
                    self.put_charge_counter(seat, id);
                }
            }
            StackItem::UpkeepStorage(source) => {
                if let Some(target) = source.find(self)
                    && self
                        .permanent_by_ref(target)
                        .is_some_and(|land| land.tapped)
                {
                    self.apply_stat_counters(
                        target.controller,
                        target.id,
                        super::StatCounter::Storage,
                        1,
                    );
                }
            }
            StackItem::HandEntry(entry) => {
                if let Some(index) = self.choose_hand_entry(entry) {
                    self.enter_from_ability(entry, index);
                }
            }
            StackItem::GrantAttackerFlying(seat, id, colors) => {
                self.last_effect_timestamp += 1;
                let stamp = self.last_effect_timestamp;
                if let Some(b) = self
                    .player_mut(seat)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.in_combat(id) && b.targetable_from(seat, seat, colors))
                {
                    b.flying_granted_at = stamp;
                }
            }
            StackItem::RepeatMill(pending) => self.resolve_repeated_mill(pending),
            StackItem::PlayerAbility(target, effect) => {
                if let (
                    super::player_ability::Effect::Blight(amount),
                    super::ResolutionChoice::BlightRecipient(id),
                ) = (effect, selection)
                {
                    if !self.player(target).protected_until_next_turn {
                        self.apply_stat_counters(target, id, super::StatCounter::Minus, amount);
                    }
                } else {
                    self.resolve_player_ability(target, effect, None)?;
                }
            }
            StackItem::GraveyardRecovery(pending) => self.finish_graveyard_recovery(pending),
            StackItem::TriggeredRecovery(pending) => self.finish_triggered_recovery(pending),
            StackItem::LifeGainRecovery(pending) => {
                self.finish_life_gain_return(pending, selection)?
            }
            StackItem::LifeChange(pending) => pending.resolve(self),
            StackItem::GraveyardAbility(action) => self.resolve_graveyard_ability(action)?,
            StackItem::ReturnExiledToGraveyard(group) => self.return_exile_group(group),
            StackItem::DelayedCast(controller, spell, to) => {
                self.resolve_delayed_cast(controller, spell, to)?
            }
            StackItem::ExileAtEnd(seat, id) => self.exile_unearthed(seat, id)?,
            StackItem::SacrificePermanent(seat, id) => {
                self.sacrifice_permanent_id(seat, id);
            }
            StackItem::PhaseUntilLeaves {
                actor,
                source,
                target,
                colors,
            } => {
                self.phase_until_source_leaves(actor, source, target, colors);
            }
            StackItem::ExileUntilLeaves {
                seat,
                source,
                colors,
                target,
            } => self.exile_until_leaves(seat, source, colors, target),
            StackItem::CumulativeUpkeep(seat, id, cost) => {
                self.settle_cumulative_upkeep(seat, id, *cost, None)
            }
            StackItem::Fade(source) => self.resolve_fade(source),
            StackItem::GraveyardShuffle(owner, rule, visit) => {
                self.resolve_graveyard_shuffle(owner, rule, visit)
            }
            StackItem::CastExtraTurns(seat, n) => self
                .pending_extra
                .extend(std::iter::repeat_n((seat, false), usize::from(n))),
            StackItem::Annihilator(defender, count) => {
                self.annihilator_sacrifice(defender, count, None)
            }
            StackItem::ExertExtraCombat(seat, source) => {
                self.resolve_exert_extra_combat(seat, source)
            }
            StackItem::BottomTargetGraveyard(target) => {
                if let Some(player) = target.filter(|&s| !self.player(s).protected_until_next_turn)
                {
                    let mut moved = std::mem::take(&mut self.player_mut(player).graveyard);
                    self.rng.shuffle(&mut moved);
                    for card in moved {
                        self.move_card(player, card, super::Destination::Library(-1));
                    }
                }
            }
            StackItem::ExilePlayerGraveyard(pending) => pending.resolve(self),
            StackItem::TargetedOpponent(pending) => pending.resolve(self, selection),
            StackItem::UpkeepCopy(trigger) => {
                self.copy_at_upkeep(trigger, None);
            }
            StackItem::ExileCopyOrigin(card) => {
                if let Some(index) = self
                    .player(card.owner)
                    .graveyard
                    .iter()
                    .position(|c| c.graveyard_id == Some(card.id))
                {
                    let origin = self.player_mut(card.owner).graveyard.remove(index);
                    self.move_card(card.owner, origin, super::Destination::Exile);
                }
            }
            StackItem::AttackMill { target, count, .. } => {
                if !self.player(target).protected_until_next_turn {
                    self.mill(target, usize::from(count));
                }
            }
            StackItem::CastMassReturn(seat, source) => self.cast_mass_return(seat, source),
            StackItem::LootAndStun(entry) => {
                self.loot_and_stun(entry, |g, n| g.choose_discards(entry.seat, n))?
            }
            StackItem::StunTargets(targets) => self.resolve_stun_targets(targets),
            StackItem::GraveyardSpellCopies(pending) => {
                self.finish_graveyard_spell_copies(*pending, selection)?;
            }
            StackItem::ReturnBeheld(link) => self.return_beheld_card(link),
            StackItem::CutLibraries(keep) => {
                for seat in [self.active, self.active.opponent()] {
                    while self.player(seat).library.len() > usize::from(keep) {
                        let card = self.player_mut(seat).library.pop().unwrap();
                        let before = self.player(seat).exile.len();
                        self.move_card(seat, card, super::Destination::Exile);
                        if let Some(exiled) = self.player_mut(seat).exile.get_mut(before) {
                            exiled.face_down = true;
                        }
                    }
                }
            }
            StackItem::ReanimateEnchanted(caster, source) => {
                self.resolve_reanimating_aura(caster, source);
            }
            StackItem::SacrificeReanimated(visit) => {
                if let Some(target) = visit.find(self) {
                    self.sacrifice_permanent_id(target.controller, target.id);
                }
            }
            StackItem::AuraTap(seat, target, fee) => {
                // Forge accepts the optional payment when the enchanted object has already left.
                let pay = self
                    .player(target.controller)
                    .battlefield
                    .iter()
                    .find(|b| b.id == target.id)
                    .is_none_or(|b| target.controller != seat && !b.tapped);
                if pay && let Some(plan) = self.player(seat).pay_ability(fee, 0, Default::default())
                {
                    self.tap_enchanted(seat, target, plan);
                }
            }
            StackItem::TriggeredModes(ability) => {
                if !ability.needs_no_tapped_lands
                    || !self
                        .player(ability.controller)
                        .battlefield
                        .iter()
                        .any(|b| b.tapped && b.card.is_land())
                {
                    self.resolve_modes(
                        ability.controller,
                        &ability.spec,
                        ability.source,
                        ability.choices.as_deref().expect("announced trigger modes"),
                        selection,
                    )?;
                }
            }
            StackItem::EntryPump(trigger) => self.apply_entry_pump(trigger, selection),
            StackItem::HandPermanentUpToValue { source, limit } => {
                let chosen = self.choose_hand_permanent(source.controller, limit);
                self.put_hand_permanent(source, chosen);
            }
            StackItem::ProtectPlayer(seat) => {
                self.player_mut(seat).protected_until_next_turn = true
            }
            StackItem::PeekSlowtrip { seat, target } => {
                if !self.player(target).protected_until_next_turn {
                    self.next_upkeep_draws[seat as usize] += 1;
                }
            }
            StackItem::ArtifactRecursion(event) => self.resolve_artifact_recursion(event),
            StackItem::BecomeMonarch(seat) => self.become_monarch(seat),
            StackItem::ExploreReward(seat, source, effect) => {
                self.resolve_explore_reward(seat, source, effect, selection)
            }
            StackItem::TakeInitiative(seat, edition) => self.take_initiative(seat, edition),
            StackItem::VentureUndercity(seat) => self.resolve_undercity_venture(seat, selection),
            StackItem::UndercityRoom(room) => {
                self.resolve_undercity_room(room, selection, library_choice)?
            }
            StackItem::Oath(active) => self.oath(active, self.wants_oath(active)),
            StackItem::TopDraw(source) => self.top_draw(source),
            StackItem::Rearrange(seat, n) => self.arrange_for_ai(seat, n),
            StackItem::ExileLibraryTop(seat) => {
                if let Some(c) = self.player_mut(seat).library.pop() {
                    self.move_card(seat, c, super::Destination::Exile);
                }
            }
            StackItem::StateSacrifice(seat, visit) => {
                if let Some(target) = visit.find(self).filter(|target| target.controller == seat) {
                    self.sacrifice_permanent_id(seat, target.id);
                }
            }
            StackItem::SacrificeCreature(seat) => {
                let chosen = match selection {
                    super::ResolutionChoice::SacrificeCreature(id) => Some(id),
                    _ => None,
                };
                self.sacrifice_chosen_creature(seat, chosen);
            }
            StackItem::DeathSacrifice(controller, rule) => {
                let mut sacrifices = Vec::new();
                for seat in self.turn_order() {
                    if seat == controller
                        || self.player_result(seat) != Some(super::PlayerResult::Playing)
                        || rule == DeathSacrifice::Opponents && self.allied(controller, seat)
                    {
                        continue;
                    }
                    let board = &mut self.player_mut(seat).battlefield;
                    if let Some(id) = crate::state_evaluator::choose_fodder(
                        board.iter().filter(|body| body.power_toughness().is_some()),
                    )
                    .map(|body| body.id)
                    {
                        let index = board
                            .iter()
                            .position(|body| body.id == id)
                            .expect("chosen creature");
                        sacrifices.push((seat, board.remove(index)));
                    }
                }
                self.leave_together(sacrifices, super::Destination::Graveyard);
            }
            StackItem::Madness(seat, id) => self.finish_madness(seat, id)?,
            StackItem::DiscardPump(seat, id, a, color) => {
                self.resolve_discard_pump(seat, id, a, color)
            }
            StackItem::DiscardForText(seat) => self.resolve_discard_for_text(seat)?,
            StackItem::DrawDiscard {
                seat,
                draw,
                discard,
                targeted,
            } => {
                self.draw_then_discard(seat, draw, discard, targeted, |game, n| {
                    game.choose_discards(seat, n)
                })?;
            }
            StackItem::PeekTransform(seat, source, transforms) => {
                self.peek_and_transform(seat, source, transforms, selection);
            }
            StackItem::RevealTopForLife(seat) => {
                let turn = self.turn;
                if let Some(mut top) = self.player_mut(seat).library.pop() {
                    self.change_life(
                        seat,
                        -i32::try_from(top.printed_mana_value()).unwrap_or(i32::MAX),
                    );
                    top.seen_in_hand_by = self.opponents(seat).next().map(|viewer| (viewer, turn));
                    let name = top.name.into();
                    self.player_mut(seat).hand.push(top);
                    self.log_reveal(super::GameLogEntry::Revealed { player: seat, name });
                }
            }
            StackItem::DamageAttackedWalker(controller, id, n, source) => {
                if self
                    .player(controller)
                    .battlefield
                    .iter()
                    .any(|b| b.id == id && b.is_planeswalker())
                {
                    self.deal_damage(Target::Creature { controller, id }, n, true, source);
                }
            }
            StackItem::DamagePlayer(affected, n, source) => {
                self.deal_damage(Target::Player(affected), n, true, source)
            }
            StackItem::DamageReceived(pending) => {
                self.resolve_damage_received(pending, selection)?
            }
            StackItem::CountedPlayerDamage(controller, rule, source) => {
                self.damage_counted_players(controller, rule, source)
            }
            StackItem::DamageOpponents(controller, n, source) => {
                let mut counters = super::damage::DamageCounters::default();
                for seat in self.seat_order_from(controller).skip(1) {
                    if !self.allied(controller, seat)
                        && self.player_result(seat) == Some(super::PlayerResult::Playing)
                    {
                        self.apply_damage(
                            Target::Player(seat),
                            n,
                            true,
                            source,
                            None,
                            &mut counters,
                        );
                    }
                }
                counters.place(self, true);
            }
            StackItem::CauldronExile(e) => self.cauldron_exile(e, None),
            StackItem::CauldronCounter(e, id) => self.cauldron_counter(e, id),
            StackItem::Burden(effect) => self.resolve_burden(effect),
            StackItem::VaultAction(pending) => self.resolve_vault_action(pending),
            StackItem::FadeExile(event) => self.resolve_fade_exile(event),
            StackItem::ReturnLinkedExile(source, visit) => self.return_linked_exile(
                source,
                visit,
                match selection {
                    super::ResolutionChoice::LinkedExileAttachments(choices) => choices,
                    _ => &[],
                },
            ),
            StackItem::CounterLandAction(action) => self.resolve_counter_land_action(action, None),
            StackItem::SacrificeForToken(seat, id, edition, effect) => {
                if self.sacrifice_permanent_id(seat, id) {
                    self.make_tokens(seat, edition, effect, 0)?;
                }
            }
            StackItem::LibraryTutor(seat, rule, name) => self.library_tutor(
                seat,
                rule,
                name,
                match selection {
                    super::ResolutionChoice::LibraryTutor(depths, hand) => Some((depths, hand)),
                    _ => None,
                },
            ),
            StackItem::FetchLand(seat, rule, gain_life) => {
                if let super::ResolutionChoice::FetchedLands(depths) = selection {
                    self.fetch_lands(seat, depths, rule.tapped);
                } else {
                    self.resolve_fetch_lands(seat, rule);
                }
                if gain_life != 0 {
                    self.change_life_from_ability(seat, i32::from(gain_life), seat);
                    self.stack_pending_triggers();
                }
            }
            StackItem::LandPlayTrigger(pending) => {
                self.resolve_land_play_trigger(pending, selection)?
            }
            StackItem::LandEntrySacrifice(pending) => {
                let choice = match selection {
                    super::ResolutionChoice::LandEntry(choice) => Some(choice),
                    _ => None,
                };
                self.settle_land_entry_sacrifice(pending, choice)?;
            }
            StackItem::FetchLandTapped(seat) => {
                let chosen = self.preferred_search_land(seat);
                self.fetch_permanent(seat, chosen, true);
            }
            StackItem::DiceTrigger(pending) => self.resolve_dice_trigger(pending, selection)?,
            StackItem::RollDice {
                controller,
                source,
                edition,
                plan,
                treasure_mana,
            } => {
                let mut provided = match selection {
                    super::ResolutionChoice::Library(choices) => Some(choices.iter()),
                    _ => None,
                };
                let dice_choices = selection.dice_choices();
                let mut choose = |game: &mut Self, seat, rule: super::LibrarySelection| {
                    let choice = provided
                        .as_mut()
                        .map(|choices| choices.next().ok_or("missing dice library choice"))
                        .transpose()?;
                    dice_choices.select_library(game, seat, rule, choice)
                };
                self.resolve_dice_plan(
                    controller,
                    source,
                    edition,
                    &plan,
                    &mut choose,
                    super::dice::RollOptions {
                        x: 0,
                        treasure: treasure_mana,
                        ignore: dice_choices.ignore,
                    },
                )?;
                if provided.is_some_and(|choices| choices.len() != 0) {
                    return Err("unused dice library choice");
                }
            }
            StackItem::ChooseIgnoredDie { chooser, roller } => {
                if self.legal_die_replacement_target(roller) {
                    self.player_mut(roller).die_ignore_choosers.push(chooser);
                }
            }
            StackItem::OpenAttractions(seat, amount) => self.open_attractions(seat, amount),
            StackItem::FindCreaturesWithinBudget(seat, budget) => {
                self.find_creatures_within_budget(seat, budget, selection)
            }
            StackItem::Draw(s, n) => self.draw_cards(s, n),
            StackItem::DrawLifeLoss {
                controller,
                drawer,
                amount,
            } => {
                self.change_life_from_ability(drawer, -i32::from(amount), controller);
            }
            StackItem::PayForDeathDraw(seat, cost, amount) => {
                let pay = match selection {
                    super::ResolutionChoice::PayForDeathDraw(pay) => Some(pay),
                    _ => None,
                };
                if pay
                    .unwrap_or_else(|| self.can_draw(seat) && !self.player(seat).library.is_empty())
                {
                    if let Some(payment) =
                        self.player(seat).pay_ability(cost, 0, Default::default())
                    {
                        self.spend_mana_sources(seat, payment);
                        self.draw_cards(seat, amount);
                    } else if pay == Some(true) {
                        return Err("cannot pay for the draw");
                    }
                }
            }
            StackItem::PayForEntryCounters {
                controller,
                entrant,
                cost,
                kind,
                matching,
                otherwise,
            } => {
                let pay = match selection {
                    super::ResolutionChoice::PayForEntryCounters(pay) => Some(pay),
                    _ => None,
                };
                let target = entrant.find(self);
                if pay.unwrap_or_else(|| {
                    target.is_some_and(|target| self.allied(controller, target.controller))
                }) {
                    if let Some(payment) =
                        self.player(controller)
                            .pay_ability(cost, 0, Default::default())
                    {
                        self.spend_mana_sources(controller, payment);
                        if let Some(target) = entrant.find(self) {
                            let n = if self
                                .permanent_by_ref(target)
                                .is_some_and(|b| b.card.has_type(kind))
                            {
                                matching
                            } else {
                                otherwise
                            };
                            self.put_plus_counters(controller, target.controller, target.id, n);
                        }
                    } else if pay == Some(true) {
                        return Err("cannot pay for the entry counters");
                    }
                }
            }
            StackItem::DrawThenPlace(seat, n, placement) => {
                self.draw_cards(seat, n);
                let chooser = match hand_choice {
                    Some(super::HandChoice::Placement(choose)) => Some(choose),
                    _ => None,
                };
                self.place_from_hand(seat, placement, 0, chooser)?;
            }
            StackItem::ConditionalEntryDraw(pending) => {
                self.resolve_conditional_entry_draw(pending)
            }
            StackItem::TargetedPermanents(pending) => {
                self.resolve_targeted_permanents(pending, selection)?
            }
            StackItem::AttachmentTransfer(pending) => {
                self.perform_attachment_transfer(pending, selection);
            }
            StackItem::RefillHand(seat, n) => {
                let missing = usize::from(n).saturating_sub(self.player(seat).hand.len());
                self.draw_cards(seat, missing as u16);
            }
            StackItem::DiscardHand(s) => self.discard_hand(s),
            StackItem::Chapter(pending) => self.resolve_chapter(pending, selection)?,
            StackItem::CombatDraws(caster, victim, n) => {
                self.draw_for_players_in_turn_order(n, |seat| seat == caster || seat == victim);
            }
            StackItem::OptionalTokens(s, edition, effect) => {
                if !effect.opponent {
                    self.make_tokens(s, edition, effect, 0)?;
                }
            }
            StackItem::AttackingTokens(trigger) => {
                if !trigger.optional || self.allied(trigger.source.controller, trigger.attacker) {
                    self.make_attacking_tokens(trigger, None)?;
                }
            }
            StackItem::AttackGroupTokens {
                source,
                edition,
                effect,
            } => {
                self.make_attack_group_tokens(source, edition, effect)?;
            }
            StackItem::TokenThenExile {
                caster,
                victim,
                source,
                edition,
                tokens,
                damage,
            } => {
                self.make_tokens(caster, edition, tokens, damage)?;
                self.exile_top_until_end_of_turn(
                    caster,
                    victim,
                    1,
                    source,
                    edition,
                    super::exile_grant::PlayMode::Cast,
                );
            }
            StackItem::Tokens(s, edition, effect, x) => {
                self.make_tokens(s, edition, effect, x)?;
            }
            StackItem::CountedTokens(s, edition, effect, count) => {
                let owner = if effect.opponent { s.opponent() } else { s };
                let count = self.token_count(owner, count)?;
                self.create_token_batch(owner, edition, effect, count)?;
            }
            StackItem::Entry {
                controller,
                source,
                source_visit,
                entering_controller,
                entering,
                entrant_visit,
                edition,
                trigger,
                x,
                kicks,
                cast_treasure,
                ..
            } => {
                if trigger.condition_met(self.player(controller))
                    && !(trigger.optional
                        && matches!(
                            selection,
                            super::ResolutionChoice::OptionalPermanentTrigger(false)
                        ))
                {
                    use super::EntryAction::*;
                    match trigger.action {
                        Explore { amount, entrant } => {
                            let (visit, seat) = if entrant {
                                (entrant_visit, entering_controller)
                            } else {
                                (source_visit, controller)
                            };
                            self.explore(visit, seat, amount.count(x), selection);
                        }
                        Bolster(count) => self.resolve_bolster(controller, count, selection)?,
                        AnimateSource(rule) => {
                            if let Some(target) = source_visit.and_then(|visit| visit.find(self)) {
                                self.resolve_animation(target, std::sync::Arc::new(rule));
                            }
                        }
                        LandEntrySacrifice(_) => {
                            unreachable!(
                                "land sacrifice triggers track the source's battlefield visit"
                            )
                        }
                        TransformOnLandCount(_)
                        | Airbend(_)
                        | Attach(_)
                        | AttachmentTransfer(_)
                        | ImprintFromHand(_)
                        | ImprintLibraries(_)
                        | GiveToOpponent => {
                            unreachable!("the ability stores its source's battlefield visit")
                        }
                        CopyCreature(_) => {
                            unreachable!("the ability stores its entering card snapshot")
                        }
                        RevealCreaturesAndGiveToOpponents => {
                            let choices = match selection {
                                super::ResolutionChoice::GoadRecipients(choose) => Some(choose),
                                _ => None,
                            };
                            self.reveal_creatures_and_give_to_opponents(controller, choices)?;
                        }
                        PlayTopFromExile => self.exile_top_until_end_of_turn(
                            controller,
                            controller,
                            1,
                            source,
                            edition,
                            super::exile_grant::PlayMode::Play,
                        ),
                        ExileGraveyards => {
                            for seat in self.turn_order() {
                                if self.player_result(seat) == Some(super::PlayerResult::Playing) {
                                    self.exile_graveyard(
                                        seat,
                                        super::graveyard_exiler::GraveyardFilter::All,
                                        source_visit,
                                    );
                                }
                            }
                        }
                        ExileOtherControlledPermanents => {
                            if let Some(visit) = source_visit {
                                self.exile_other_controlled_permanents(controller, visit);
                            }
                        }
                        PumpControlledCreatures {
                            pump,
                            exclude_source,
                        } => {
                            let stamp = self.next_effect_timestamp();
                            for body in &mut self.player_mut(controller).battlefield {
                                if (!exclude_source
                                    || super::control::Visit::of(body) != source_visit)
                                    && body.power_toughness().is_some()
                                {
                                    pump.apply(body, stamp);
                                }
                            }
                        }
                        UntapControlledCreatures => {
                            for body in &mut self.players[controller as usize].battlefield {
                                if body.power_toughness().is_some() {
                                    body.untap(&mut self.events);
                                }
                            }
                        }
                        UntapSource => {
                            if let Some(source) = source_visit.and_then(|visit| visit.find(self))
                                && let Some(body) = self.players[source.controller as usize]
                                    .battlefield
                                    .iter_mut()
                                    .find(|body| body.id == source.id)
                            {
                                body.untap(&mut self.events);
                            }
                        }
                        PumpSource(power, toughness, keywords) => {
                            if let Some(source) = source_visit.and_then(|visit| visit.find(self)) {
                                let stamp = self.next_effect_timestamp();
                                if let Some(body) = self
                                    .player_mut(source.controller)
                                    .battlefield
                                    .iter_mut()
                                    .find(|b| b.id == source.id)
                                {
                                    super::batch_entry::TargetPump {
                                        keywords,
                                        ..Default::default()
                                    }
                                    .apply_with_bonus(body, stamp, power, toughness);
                                }
                            }
                        }
                        UntapLandsUpTo(limit) => self.untap_preferred_lands(controller, limit),
                        Amass(rule) => self.amass(controller, edition, rule, selection)?,
                        BecomeMonarch => self.become_monarch(controller),
                        TakeInitiative => self.take_initiative(controller, edition),
                        ReturnControlledLand | ReturnEnteringControllerLand => {
                            let chooser = trigger
                                .action
                                .land_return_chooser(controller, entering_controller)
                                .unwrap();
                            if let Some(id) = self.land_to_return(chooser, entering) {
                                self.remove_target(
                                    Target::Creature {
                                        controller: chooser,
                                        id,
                                    },
                                    super::Destination::Hand,
                                );
                            }
                        }
                        RevealByType(n) => self.auto_type_reveal(controller, n),
                        SearchArtifactToGraveyard => {
                            let p = self.player(controller);
                            let depth = p.engineer_pick(p.library.iter().rev()).or_else(|| {
                                p.library
                                    .iter()
                                    .rev()
                                    .enumerate()
                                    .filter(|(_, c)| c.has_type("Artifact"))
                                    .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
                                    .map(|(i, _)| i)
                            });
                            if depth.is_some() {
                                self.engineer_search(controller, depth);
                            }
                        }
                        SelectLibrary(rule) => {
                            self.select_library(controller, rule, library_choice)?
                        }
                        SacrificeUnlessPower(minimum) => {
                            let ids = self.sacrifice_power_choice(controller, entering, minimum);
                            self.sacrifice_for_power(controller, entering, minimum, &ids);
                        }
                        OpenAttractions(n) => self.open_attractions(controller, n),
                        RollDice(ref plan) => self.resolve_dice_plan(
                            controller,
                            source_visit,
                            edition,
                            plan,
                            &mut |game, seat, rule| {
                                selection.dice_choices().select_library(
                                    game,
                                    seat,
                                    rule,
                                    library_choice,
                                )
                            },
                            super::dice::RollOptions {
                                x,
                                treasure: cast_treasure,
                                ignore: selection.dice_choices().ignore,
                            },
                        )?,
                        Tokens(effect) => self.make_tokens(controller, edition, effect, x)?,
                        EquipNewToken(effect) => {
                            self.equip_new_token(
                                controller,
                                edition,
                                effect,
                                source_visit,
                                selection,
                            )?;
                        }
                        TokensPerKick(mut effect) => {
                            effect.count = TokenCount::Fixed(kicks);
                            self.make_tokens(controller, edition, effect, x)?;
                        }
                        TokensForCastMana(mut effect) => {
                            effect.count = TokenCount::Fixed(cast_treasure);
                            self.make_tokens(controller, edition, effect, 0)?;
                        }
                        Draw(n) => self.draw_cards(controller, n),
                        DrawForEveryone { cards, discard } => {
                            self.draw_then_discard_for_players(cards, discard, &mut hand_choice)?;
                        }
                        ExileFromEnteringControllerThenDraw { exile, draw } => {
                            self.exile_top_cards(entering_controller, exile);
                            self.draw_cards(controller, draw);
                        }
                        DrawEnteringController(n) => self.draw_cards(entering_controller, n),
                        OptionalDraw(n) => {
                            let draw = match selection {
                                super::ResolutionChoice::OptionalPermanentTrigger(choice) => choice,
                                _ => {
                                    self.player(controller).library.len() >= usize::from(n)
                                        && self.can_draw(controller)
                                }
                            };
                            if draw {
                                self.draw_cards(controller, n);
                            }
                        }
                        CountersOnSource { amount, draw } => {
                            if let Some(r) = source_visit.and_then(|visit| visit.find(self)) {
                                self.put_plus_counters(controller, r.controller, r.id, amount);
                            }
                            self.draw_cards(controller, draw);
                        }
                        CountersOnEnchanted(amount) => {
                            if let Some(target) = source_visit
                                .and_then(|source| self.enchanted_for_resolution(source))
                                .and_then(super::control::Visit::of)
                                .and_then(|visit| visit.find(self))
                            {
                                self.put_plus_counters(
                                    controller,
                                    target.controller,
                                    target.id,
                                    amount,
                                );
                            }
                        }
                        CountersThenMillForX => {
                            if let Some(r) = source_visit.and_then(|visit| visit.find(self)) {
                                self.put_plus_counters(controller, r.controller, r.id, x);
                            }
                            self.mill(controller, 2 * usize::from(x));
                        }
                        DrawThenLoseLife { cards, life } => {
                            self.draw_cards(controller, cards);
                            self.change_life(controller, -i32::from(life));
                        }
                        Mana(ref mana) => {
                            self.resolve_entry_mana_effect(controller, mana, selection)
                        }
                        ManaForSharedCreatureTypes => {
                            unreachable!("shared type mana tracks the creature that entered")
                        }
                        DiscardHandThenDraw(n) => {
                            self.discard_hand(controller);
                            self.draw_cards(controller, n);
                        }
                        GainLife(n) => {
                            self.change_life_from_ability(controller, i32::from(n), controller)
                        }
                        GainLifeAndDraw { life, cards } => {
                            self.change_life_from_ability(controller, i32::from(life), controller);
                            self.draw_cards(controller, cards);
                        }
                        GainLifeAndEnergy { life, energy } => {
                            self.change_life_from_ability(controller, i32::from(life), controller);
                            self.gain_energy(controller, energy);
                        }
                        EnteringControllerChangesLife(n) => {
                            self.change_life_from_ability(entering_controller, n, controller)
                        }
                        ControllerLife(rule) => rule.resolve(self, controller),
                        DiscardToSearch(filter) => {
                            self.discard_to_search(
                                controller,
                                filter,
                                source.map_or("", |(name, _)| name),
                                selection,
                            )?;
                        }
                        TutorToTop { rule, optional } => {
                            if !(optional
                                && matches!(selection, super::ResolutionChoice::DeclineSearch))
                            {
                                let choice = match selection {
                                    super::ResolutionChoice::LibraryTutor(depths, hand) => {
                                        Some((depths, hand))
                                    }
                                    _ => None,
                                };
                                self.library_tutor(
                                    controller,
                                    rule,
                                    source.map_or("", |s| s.0),
                                    choice,
                                );
                            }
                        }
                        ReturnGraveyardLandsTapped => {
                            let origin = super::counters::EntryOrigin::from_graveyard(
                                &self.player(controller).graveyard,
                                None,
                            );
                            let restrictions = self.graveyard_and_library_entries();
                            let mut returning = [Vec::new(), Vec::new()];
                            returning[controller as usize] = self
                                .player_mut(controller)
                                .graveyard
                                .extract_if(.., |c| c.is_land() && restrictions.allows(c))
                                .collect();
                            self.enter_simultaneously(returning, [origin; 2], true);
                        }
                        SearchBasicToHand => match selection {
                            super::ResolutionChoice::DeclineSearch => {}
                            super::ResolutionChoice::Land(choice) => {
                                self.basic_lands_to_hand(controller, 1, Some(choice.as_slice()))?
                            }
                            _ if self.choose_basic_land(controller).is_some() => {
                                self.basic_lands_to_hand(controller, 1, None)?
                            }
                            _ => {}
                        },
                        SearchTwoBasicsTapped => match selection {
                            super::ResolutionChoice::FetchedLands(depths) => {
                                self.fetch_lands(controller, depths, true);
                            }
                            _ => self.resolve_fetch_lands(
                                controller,
                                super::land_search::SEARCH_TWO_BASICS_TAPPED,
                            ),
                        },
                        DrainOpponents { loss, gain } => {
                            self.drain_opponent(controller, loss, gain);
                        }
                        DrainForDevotion(color) => {
                            let devotion = self.player(controller).devotion(color);
                            let mut lost = 0i32;
                            for opponent in self.seat_order_from(controller).skip(1) {
                                if self.allied(controller, opponent) {
                                    continue;
                                }
                                let before = self.player(opponent).life;
                                self.change_life(
                                    opponent,
                                    -i32::try_from(devotion).unwrap_or(i32::MAX),
                                );
                                lost = lost.saturating_add(
                                    before.saturating_sub(self.player(opponent).life),
                                );
                            }
                            self.change_life_from_ability(controller, lost, controller);
                        }
                        MillThroughLand
                        | Blink(_)
                        | MoveGraveyardCards(_)
                        | RevealDiscard(_)
                        | TargetOpponent(_)
                        | PerpetualHandReplacement(_)
                        | HalfStartingLife
                        | ReplaceHandCard
                        | PreventDamageToController
                        | Modes(_)
                        | TargetPump(_)
                        | TargetCounters(..)
                        | PayForCountersOnEntering { .. }
                        | CopyEnteringPermanent(_)
                        | ForestPump(_)
                        | SearchToHand(_)
                        | HandPermanentUpToManaValue
                        | PhaseUntilLeaves
                        | DestroyTarget(..)
                        | TargetPermanent { .. }
                        | RemoveCombatant
                        | ExileOpposingNonland
                        | ExilePermanent
                        | ReturnOtherNonlands(_)
                        | CounterStack { .. }
                        | BottomTargetGraveyard
                        | ExilePlayerGraveyard(_)
                        | TargetedDamage(..)
                        | EnteringPowerDamage
                        | DamageEnteringController(_)
                        | CountedPlayerDamage(_)
                        | DrawIfEntrantMatches(..)
                        | DamageOpponents(_) => {
                            unreachable!("target selected when trigger went on stack")
                        }
                        GainEnergy(n) => self.gain_energy(controller, n),
                        GainTickets(n) => self.gain_tickets(controller, n),
                        GainExperience(n) => self.gain_experience(controller, n),
                        DigForDevotionWin(color) => {
                            self.resolve_default_devotion(controller, color)
                        }
                        CountersOnEntering(n) => {
                            self.put_plus_counters(controller, entering_controller, entering, n)
                        }
                    }
                }
            }
            StackItem::Equip {
                controller,
                source,
                target,
                kind,
            } => {
                if target.controller == controller
                    && self.gear_can_attach(source, target)
                    && self.permanent_by_ref(target).is_some_and(|b| {
                        let colors = self.permanent_by_ref(source).unwrap().card.colors;
                        kind.matches(b)
                            && b.permanent_targetable_from(controller, target.controller, colors)
                    })
                {
                    self.player_mut(source.controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == source.id)
                        .unwrap()
                        .attach_equipment(source.controller, target);
                }
            }
            StackItem::Spell(..) => unreachable!("spell has its own resolution path"),
        }
        self.check_losses();
        Ok(())
    }
}

impl super::Game<'_> {
    pub(super) fn modify_stats(&mut self, source: PermanentRef, power: i32, toughness: i32) {
        if let Some(body) = self
            .player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
        {
            body.until_end_power = body.until_end_power.saturating_add(power);
            body.until_end_toughness = body.until_end_toughness.saturating_add(toughness);
        }
    }
}
impl super::Game<'_> {
    pub(super) fn refresh_equipment(&mut self) {
        if !self.players.iter().flat_map(|p| &p.battlefield).any(|b| {
            b.attached_to.is_some()
                || b.enchanted.is_some() && b.card.equipment.is_some()
                || b.bonus_power != 0
                || b.bonus_toughness != 0
                || b.equipment_keywords != EquipmentKeywords::default()
                || b.fortified_tap_triggers.is_some()
        }) {
            return;
        }
        let mut bonuses = Vec::new();
        for &controller in self.seats() {
            for b in &mut self.players[controller as usize].battlefield {
                b.bonus_power = 0;
                b.bonus_toughness = 0;
                b.equipment_keywords = EquipmentKeywords::default();
                b.equipment_flying_at = 0;
                b.fortified_tap_triggers = None;
                if let Some(target) = b.equipment_target(controller) {
                    if b.equipment_attached_at == 0 {
                        self.last_effect_timestamp += 1;
                        b.equipment_attached_at = self.last_effect_timestamp;
                    }
                    bonuses.push((
                        PermanentRef {
                            controller,
                            id: b.id,
                        },
                        target,
                        b.card.equipment,
                        b.card.fortification,
                        b.card.colors,
                        b.equipment_attached_at,
                    ));
                }
            }
        }
        for (source, target, equipment, fortification, colors, stamp) in bonuses {
            if self.gear_can_attach(source, target)
                && let Some(b) = self
                    .player_mut(target.controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == target.id)
            {
                if let Some(eq) = equipment {
                    b.bonus_power = b.bonus_power.saturating_add(eq.power);
                    b.bonus_toughness = b.bonus_toughness.saturating_add(eq.toughness);
                    if stamp > b.ability_loss_timestamp() {
                        b.equipment_keywords.add(eq.grants);
                    }
                    if eq.grants.flying {
                        b.equipment_flying_at = b.equipment_flying_at.max(stamp);
                    }
                }
                // Forge's Land.FortifiedBy filter tests the link, which still exists
                // if the attached permanent became Equipment on a land creature.
                if let Some(fort) = fortification
                    && b.card.is_land()
                {
                    b.equipment_keywords.indestructible |=
                        fort.indestructible && stamp > b.ability_loss_timestamp();
                    if let Some(rule) = fort.when_land_taps {
                        std::sync::Arc::make_mut(
                            b.fortified_tap_triggers
                                .get_or_insert_with(Default::default),
                        )
                        .push(super::artifact_attachments::TapTrigger {
                            source,
                            colors,
                            rule,
                        });
                    }
                }
            } else if let Some(e) = self
                .player_mut(source.controller)
                .battlefield
                .iter_mut()
                .find(|b| b.id == source.id)
            {
                e.attached_to = None;
                e.attached_controller = None;
                e.equipment_attached_at = 0;
            }
        }
    }
}
impl InPlay<'_> {
    pub(super) fn attach_equipment(&mut self, controller: Seat, target: PermanentRef) {
        if self.equipment_target(controller) != Some(target) {
            self.equipment_attached_at = 0;
            if self.card.aura.is_some() {
                self.enchanted = Some(target);
            } else {
                self.attached_controller = Some(target.controller);
                self.attached_to = Some(target.id);
            }
        }
    }
    pub fn equipment_target(&self, controller: Seat) -> Option<super::depths::PermanentRef> {
        self.attached_to
            .map(|id| super::depths::PermanentRef {
                controller: self.attached_controller.unwrap_or(controller),
                id,
            })
            .or_else(|| {
                if self.card.equipment.is_some() {
                    self.enchanted
                } else {
                    None
                }
            })
    }
}
