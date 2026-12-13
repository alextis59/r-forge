//! Match state, rules, and operations for both scenarios and interactive matches.
use crate::game::ability_loss::TemporaryKeyword;
use crate::mana::{Color, ManaCost, ManaSource, Payment, PermanentMana, SacrificeCost};
mod activated;
pub mod activation_cost;
mod ai_choice;
pub use ai_choice::PlayerChoice;
mod history;
pub use history::priority::{UndoMemory, UndoMode, UndoRequest};
pub use history::{GameCheckpoint, GameHistory};
mod additional_cost;
mod alternate_mana;
pub mod alternative_cost;
pub use additional_cost::AdditionalCost;
mod heist;
pub use alternate_mana::AlternateMana;
pub mod animation;
mod ascendancy;
pub mod bloodrush;
pub mod cast_restriction;
pub mod channel;
pub(crate) mod characteristic_amount;
pub(crate) mod characteristics;
pub mod chosen_type;
mod copy_activation;
pub mod copy_tokens;
pub use characteristics::{GraveyardCount, Graveyards};
pub mod battle;
pub mod ninjutsu;
pub mod omen;
pub mod player_ability;
pub mod prepared;
pub mod saga;
pub mod split_card;
pub mod tap_creatures;
mod transform;
pub mod ward;
pub(crate) use activated::CastKickerCondition;
use activated::StackItem;
pub use activated::{
    CastTokenAmount, CastTrigger, CastTriggerAction, CastTriggerPlayer, DeathSacrifice,
    DrawAbility, DrawCount, Equipment, EquipmentKeywords, SelfCastZoneAction, SelfCastZoneTrigger,
    SelfPump, SpellTriggerEvent, TokenAbility, TokenCount, TokenEffect,
};
pub use transform::{CardFace, TransformingFaces, WerewolfCondition};
pub mod cauldron;
mod combat;
pub mod combat_hit;
mod counter;
mod damage;
pub mod damage_received;
mod guarded;
pub mod target_trigger;
pub mod targeted_opponent;
mod targeted_permanents;
pub mod trigger_sources;
pub use damage::{
    CountedPlayerDamage, CounterChange, CounterPrevention, DamageMultiplier, LifeFloor,
    Replacement as DamageReplacement, Rules as DamageRules, SelfDamagePrevention,
};
mod damage_x;
pub mod draw;
pub mod draw_exile;
pub mod human_combat;
pub mod intrinsic_traits;
pub mod mana_loops;
pub mod runaway;
use counter::Spell;
pub use counter::{
    CastCounter, CastCounterFollowUp, CounterFee, CounterManaValue, CounterProtection,
    CounterSpell, CounterTargets, CyclingCounter, DiscardCounter, SpellFilter,
};
pub(crate) mod cantrip;
mod converge;
mod counter_events;
mod counters;
pub use converge::Action as ConvergeAction;
pub mod evidence;
pub mod loyalty;
pub(crate) use counter_events::PlusCounterEffect;
pub use counter_events::{PlusCounterTrigger, StatCounter};
pub mod cumulative_upkeep;
pub mod phase_sacrifice;
pub mod phase_trigger;
pub mod priority;
mod proliferate;
pub mod rule_counters;
pub mod skipped_step;
mod speed;
pub use counters::{
    AttackCounterDoubler, AttackTrigger, CounterFilter, CounterModifier, CounterReplacement,
    CounterScope, EntryCounters, TokenMultiplier,
};
pub use proliferate::CounterRecipient;
mod commander;
pub mod enchantment_triggers;
mod exile_grant;
pub use exile_grant::ExiledCard;
pub use exile_grant::ExiledLand;
mod events;
pub mod explore;
pub mod land_play;
pub use events::GameEvent;
pub use land_play::LandOrigin;
mod goad;
mod graveyard_cast;
pub use graveyard_cast::AttackCast as GraveyardAttackCast;
pub mod graveyard_departure;
mod graveyard_text;
pub(crate) mod protection;
mod regeneration;
pub mod ring;
pub mod rooms;
pub mod stickers;
pub use protection::ProtectionChoices;
pub use regeneration::RegenerationCost;
pub mod depths;
mod discard;
mod fading;
pub use fading::FadeTarget;
pub mod doomsday;
pub mod graveyard_ability;
mod graveyard_triggers;
pub(crate) mod hand_entry;
mod hand_mana;
mod hand_reveal_mana;
pub mod storm;
pub use hand_entry::{EntryFilter, EntryWindow, HandEntry};
pub mod anthem;
pub(crate) mod artifact_attachments;
pub use artifact_attachments::EquipPayment;
pub mod artifact_control;
pub mod artifact_recursion;
mod artifact_search;
pub mod atog;
pub mod attachment_transfer;
pub mod attraction;
mod bargain;
pub mod card_identity;
pub mod coin_flip;
pub mod control;
pub mod dice;
pub mod donate;
pub mod imprint;
pub mod initiative;
mod knowledge_pool;
pub(crate) mod land_exchange;
mod library_out;
pub mod library_play;
mod library_search;
mod library_selection;
mod library_tutor;
pub mod madness;
pub mod modal;
pub mod monarch;
mod nonland_bounce;
pub use nonland_bounce::SpellOrPermanentTargets;
mod one_play;
mod possibility_storm;
mod turn_control;
mod tutor_variants;
pub(crate) mod validity;
pub use one_play::FreeCastDecision;
mod paradox_outcome;
mod phasing;
pub mod player_effect;
mod slowtrip;
pub mod source_choice;
pub mod spell_cost;
pub mod vault;
pub(crate) use library_selection::DigDestination;
pub use library_selection::{
    FilteredDig, LibraryChoice, LibraryGraveyardAction, LibrarySelection, ScrySettings,
};
pub use library_tutor::{CreatureTutor, LibraryTutor, SacrificeTutor};
mod life_draw;
pub mod life_gain;
pub mod life_recovery;
pub mod life_trigger;
pub use graveyard_triggers::{
    DelayedEntryReturn, EntryReturn, GraveyardDeathAction, GraveyardTriggerOrder,
};
mod named_discard;
mod noted_types;
pub mod perpetual;
pub mod power_up;
mod reveal_discard;
pub use reveal_discard::{HandFilter, RevealDiscard};
mod consultation;
mod oath;
mod oracle;
pub mod pact;
pub mod raker;
pub(crate) mod reanimation_plan;
pub use library_out::LibraryOutPlan;
pub use named_discard::{GameLogEntry, GameLogVerbosity};
pub mod blink;
mod blitz;
mod creature_timing;
mod dash;
pub mod entry_card_choice;
mod evoke;
pub use blitz::{BlitzCost, BlitzOrigin, PermanentCastCost};
pub use evoke::EvokeCost;
pub mod ability_loss;
pub mod behold;
pub mod death_recovery;
pub mod dredge;
pub mod graveyard_exiler;
pub mod graveyard_recovery;
pub mod graveyard_spell_copies;
mod library_cut;
pub mod library_mana;
pub mod meld;
pub mod modular;
pub mod monstrosity;
pub mod morph;
pub mod mutate;
pub(crate) mod named_group;
pub mod sacrifice_counters;
pub mod sacrifice_scry;
pub use discard::{DiscardAmount, DiscardFee, DrawForDiscards, GroupDiscard};
/// Choose the mana cost for an otherwise permitted spell.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SpellMana {
    #[default]
    Auto,
    Printed,
    Dash,
    Mutate,
    Warp,
    Blitz(BlitzOrigin),
    Evoke(Option<card_identity::CardId>),
    Alternative(usize),
    WithoutMana,
    FromPermanent(depths::PermanentRef),
}
#[derive(Default, Clone, Copy)]
struct CastCosts<'c> {
    tender: Option<mana_refund::Tender<'c>>,
    behold: Option<card_identity::CardId>,
    additional_choice: Option<usize>,
    waive_hand_mana_cost: bool,
    assembly_fallback: bool,
    room_door: Option<rooms::Door>,
    alternative_objects: Option<&'c [u64]>,
    escape_exiles: Option<&'c [u64]>,
    delve_exiles: Option<&'c [u64]>,
    evidence: Option<&'c [u64]>,
    ai: bool,
    face_down: bool,
    x: u16,
    repeats: u16,
    kicks: u16,
    second_kick: bool,
    discards: Option<&'c [usize]>,
    sacrifice: Option<(land_search::SacrificeKind, u64)>,
    discount_sacrifices: Option<&'c [u64]>,
    preferred_land: Option<card_identity::CardId>,
    bargain: Option<u64>,
    blight: Option<u64>,
    permanent_targets: &'c [depths::PermanentRef],
    graveyard_targets: Option<&'c [cauldron::GraveyardCard]>,
    division: Option<&'c [(Target, u16)]>,
    modes: Option<&'c [modal::ModeChoice]>,
    defer_mode_selection: bool,
    phyrexian_choice: Option<&'c ManaCost>,
    mana: SpellMana,
}
#[derive(Clone, Copy)]
enum ResolutionChoice<'c, 'a> {
    Explore(&'c explore::BuryChoice<'c>),
    ExploreLand(Option<usize>),
    UndercityRoom(initiative::Room, Option<Target>),
    ThroneCreature(usize),
    DungeonUntap(u64),
    CastDefeatedBattle(Option<Target>),
    SagaSacrifice(&'c [Option<u64>]),
    SagaDiscards(&'c [Vec<usize>; Seat::MAX]),
    SagaArtifact(Option<usize>),
    TutorThenGiveSource {
        depth: Option<usize>,
        opponent: Seat,
    },
    TargetDraw(bool),
    Bolster(depths::PermanentRef),
    LandEntry(land_entry_sacrifice::LandEntryChoice<'c>),
    LifeGainRecovery(bool),
    SourceChoices(&'c source_choice::Chooser<'c>),
    GoadRecipients(&'c goad::RecipientChooser<'c>),
    MutateOnTop(bool),
    MeldPartner(u64),
    Evidence(&'c evidence::Pick<'c>, &'c evidence::Copies<'c>),
    RevealPeeked(bool),
    PhasePeek(phase_trigger::PeekChoice, Option<library_play::Choice<'c>>),
    PhaseStickerReward(phase_trigger::StickerReward, Option<stickers::Placement>),
    PhaseDiscards(Option<bool>, &'c phase_trigger::ChooseDiscards<'c>),
    WithdrawAttacker(bool),
    DefendingPlayerPaysDraw(bool),
    DamageSacrifice(Option<u64>),
    AttackTap(bool),
    OptionalPermanentTrigger(bool),
    CombatExileCounter(&'c combat_hit::ExileCounterChooser<'c>),
    ExiledCard(exile_grant::ExiledCard),
    UpkeepGraveyardReturn(Option<u64>),
    CastLoot(bool),
    LibraryWindowCast(Option<library_play::WindowCast<'c>>),
    SideboardCasts(&'c [sideboard_play::Cast<'c>]),
    LinkedExileAttachments(&'c [aura::GraveyardAttachment]),
    GraveyardAuraAttachment(cauldron::GraveyardCard),
    EntryMana(&'c [u8]),
    AttachmentTransfer(attachment_transfer::Choice<'c>),
    LoyaltyCombatKeyword(loyalty::CombatKeyword),
    Prepare(Option<&'c [u64]>),
    BlightRecipient(u64),
    Rearrange(&'c [usize], bool),
    StickerEntry(&'c [Option<stickers::Placement>], Option<&'c LibraryChoice>),
    StickerReanimation(Option<stickers::Placement>, Option<u64>),
    StickerLetter(u8),
    SpellSticker(Option<stickers::Placement>),
    SetStickerStats(bool),
    LibraryPermanents(&'c [usize]),
    ImprintedCasts(&'c [imprint::Cast<'c>]),
    PoolCast(Option<imprint::Cast<'c>>),
    LandExchange(&'c [u64], &'c [usize]),
    HandPermanents(&'c HandPermanentChooser<'c>),
    CopyActivation {
        pay: bool,
        targets: Option<board_ability::Targets>,
    },
    CopyArtifactAbility(Option<board_ability::Targets>),
    DiscardForDraw(&'c [usize]),
    MilledPermanent(&'c dredge::MilledCardChooser<'c>),
    ModalGraveyardLand(&'c dredge::MilledCardChooser<'c>),
    DiscardToSearch {
        discard: Option<usize>,
        depth: Option<usize>,
    },
    Replay(Option<Target>),
    AttackGraveyardCast(Option<graveyard_cast::AttackCast<'c>>),
    Auto,
    CopyOf(spell_copy::CopyTargets<'c>),
    ChainCopy(Option<(u64, Option<Target>)>),
    FreeChainCopy(Option<Target>),
    DiscardForCopy {
        discard: Option<usize>,
        target: Option<Target>,
    },
    PaidCopy {
        pay: bool,
        target: Option<Target>,
    },
    Beseech(Option<usize>, Option<Target>),
    Name(&'c Card<'a>),
    Color(Color),
    CreatureType(&'static str),
    Player(Seat),
    Library(&'c [LibraryChoice]),
    Dice(dice::Choices<'c>),
    Coin(&'c coin_flip::ChooseFace<'c>),
    SeekRedraw(&'c seek::RedrawChoice<'c>),
    Pile(&'c [doomsday::PileCard]),
    GreenCreature(Option<usize>),
    CreatureTutor(Option<usize>),
    GraveyardFuel(Option<usize>),
    LibraryTutor(&'c [usize], Option<usize>),
    RevealMatchTutor {
        reveal: Option<usize>,
        depth: Option<usize>,
    },
    Wish(Option<usize>),
    Exhume([Option<u64>; 2]),
    CopyPermanent {
        source: Option<depths::PermanentRef>,
        attachment: Option<Target>,
    },
    CopyGraveyard(Option<cauldron::GraveyardCard>),
    DiscardLandForEntry(Option<usize>),
    ShowAndTell([Option<usize>; 2]),
    Land(Option<usize>),
    FetchedLands([Option<usize>; 2]),
    DeclineSearch,
    SacrificeCreature(u64),
    Army(usize),
    TokenAttachments(&'c [(u64, usize)]),
    GraveyardMana(Color),
    LoyaltyOptional(loyalty::OptionalChoice),
    SilverCard(card_identity::CardId),
    OwnedArtifact(Option<card_identity::CardId>),
    LoyaltyCast(Option<(Target, SpellMana, u16)>),
    LoyaltyLoss(loyalty::LossChoice<'c>),
    BasicLands(&'c [&'c [usize]]),
    Artifact(Option<usize>),
    RevealedDiscard(Option<usize>),
    RevealedExile(Option<usize>),
    CreatureToExile(Option<u64>),
    DamageSource(pact::Source),
    NoteCreatureType(&'static str),
    MillTarget(Option<Seat>),
    PayCounterFee(bool),
    CyclingCounter {
        accept: bool,
        pay: Option<bool>,
    },
    Ward(Option<&'c [usize]>),
    GraveyardSpellCopies(&'c [graveyard_spell_copies::Cast<'c>]),
    PayDiscardFee(bool),
    PayForDeathDraw(bool),
    PayForEntryCounters(bool),
    PayForEntryCopy(bool),
    TapOrUntap(bool),
    TapOrUntapClauses(&'c [bool]),
}
pub(crate) type HandChooser<'a, 'f> = dyn FnMut(&[Card<'a>], usize) -> Vec<usize> + 'f;
type GroupDiscardChooser<'a, 'f> = dyn FnMut(Seat, &[Card<'a>], usize) -> Vec<usize> + 'f;
type HandPermanentChooser<'f> = dyn Fn(&[Card<'_>], usize) -> Vec<usize> + 'f;
enum HandChoice<'c, 'a, 'f> {
    Discard(&'c mut HandChooser<'a, 'f>),
    GroupDiscard(&'c mut GroupDiscardChooser<'a, 'f>),
    ReturnToLibrary(&'c mut HandChooser<'a, 'f>),
    Placement(hand_entry::PlacementDecision<'c>),
}
pub use commander::{CastFrom, Commander, CommanderId, GraveyardCost};
pub(crate) mod land_types;
pub use land_types::{BasicLandType, LandManaTrigger, LandTypeEffect};
mod block_requirements;
mod donation;
pub(crate) mod landwalk;
pub mod mana_refund;
mod payment;
mod reservation;
mod state_trigger;
use payment::{PaymentPlan, Restrictions};
pub use reservation::ReserveUntil;
pub mod amass;
pub mod aura;
pub mod batch_entry;
pub mod deferral;
pub mod delve;
mod entry_copy;
mod entry_restriction;
pub use entry_restriction::EntryRestriction;
pub mod stun;
pub use entry_copy::{CopyEntryRule, GraveyardCopy};
pub mod airbend;
pub mod entry_damage;
mod entry_mana;
pub use entry_mana::EntryMana;
mod entry_life;
mod entry_reveal;
mod exile_cast;
pub mod forecast;
mod graveyard_keyword;
mod graveyard_search;
pub mod rebound;
pub use graveyard_keyword::{CreatureCastCost, EscapeGrant, GraveyardKeyword};
pub mod activation_guard;
pub(crate) mod activation_restriction;
pub mod board_ability;
pub mod hand_search;
pub mod land_entry_sacrifice;
mod land_search;
pub use land_search::{BasicLandSearch, LandSearchFilter};
pub mod mass_reanimation;
mod outlast;
pub mod replenish;
mod retaliation;
pub mod riot;
mod rollback;
pub mod seek;
pub(crate) mod show_and_tell;
pub mod sideboard_play;
mod spell_copy;
pub use spell_copy::ChainCopy;
mod spell_return;
pub mod split_damage;
mod stack;
mod stiflenought;
pub mod zone_counter;
pub mod zone_triggers;
pub use stack::{AbilityKind, StackAbility};
mod tokens;
pub use tokens::{
    AttackTokens, CombatTokens, DeclarationTokens, EntryAction, EntryActivationLimit,
    EntryDrawCondition, EntryPermanentEffect, EntrySubject, EntryTrigger, TapOnEntry, UpkeepTokens,
};
mod table;
pub mod table_match;
mod zone;
pub use combat::{
    Attack, BlockDeclaration, CombatDefender, Engagement, TableAttack, TableBlock, Withdrawal,
};
pub(crate) use damage::DestroyDamageSource;
pub use rollback::{CastFailures, MAX_ILLEGAL_ADDITIONS_PER_TURN, RollbackMark};
pub use table::PlayerResult;
pub use zone::GraveyardShuffle;
pub use zone::{
    Destination, GraveyardExileRule, GraveyardReturn, LifeAmount, Reanimation, ReanimationLimit,
    ReanimationTarget,
};
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Seat {
    One,
    Two,
    Three,
    Four,
}
impl Seat {
    pub(crate) const MAX: usize = 4;
    pub const ALL: [Self; Self::MAX] = [Self::One, Self::Two, Self::Three, Self::Four];

    pub fn opponent(self) -> Self {
        match self {
            Self::One => Self::Two,
            Self::Two => Self::One,
            Self::Three | Self::Four => panic!("a multiplayer seat requires an explicit opponent"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    None,
    Spell(u64),
    Ability(u64),
    HandCard {
        controller: Seat,
        index: usize,
    },
    Graveyard {
        owner: Seat,
        first: u64,
        second: Option<u64>,
    },
    Player(Seat),
    Gift {
        recipient: Seat,
        permanent: depths::PermanentRef,
    },
    Creature {
        controller: Seat,
        id: u64,
    },
}
impl From<Seat> for Target {
    fn from(s: Seat) -> Self {
        Self::Player(s)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Outcome {
    InProgress,
    Win(Seat),
    Draw,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameEndReason {
    AllHumansLost,
}

/// Whether the caller can close its match view immediately.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MatchExit {
    Stay,
    Close,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Restarted,
    Upkeep,
    Draw,
    Main1,
    Combat,
    CombatEnd,
    Main2,
    End,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CombatStep {
    #[default]
    Begin,
    DeclareAttackers,
    DeclareBlockers,
    FirstStrikeDamage,
    Damage,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CopyBonus {
    Controlled,
    Battlefield,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect<'a> {
    OpenAttractions(u16),
    RollDice(usize),
    FlipCoin(usize),
    Seek(seek::Rule<'a>, Option<seek::FollowUp>),
    SeekBranch(seek::Branch<'a>),
    NoMaximumHandSize,
    /// A variable counter count uses the spell's paid X.
    Manifest {
        amount: u16,
        plus_counters: Option<u16>,
        target_controller: bool,
    },
    Doomsday,
    ChooseCreatureType(chosen_type::Rule),
    PlayFromGraveyard,
    BonusLandMana(land_types::LandManaTrigger),
    ShamansTrance,
    GrantChannelMana(u16),
    TransformCreaturesOfType(&'a str),
    CopyChosenCreatureUntilCleanup,
    TemporaryCopiesPaidX,
    WarpPermanent,
    AirbendNonland,
    AwakenLand {
        counters: u16,
        types: &'a str,
        name: &'a str,
    },
    PreventCombatDamage,
    PreventNonWolfCombatDamage,
    MnemonicBetrayal,
    ReplayOpposingSpell,
    PreventCasting {
        targeted: bool,
    },
    PreventAttacksIfKicked,
    Beseech,
    ReturnXNonlands,
    BouncePermanent {
        nonland: bool,
        exact_x: bool,
    },
    OfferChainCopy,
    OfferFreeChainCopy(ChainCopy),
    OfferDiscardToCopy,
    OfferPaidCopy(ManaCost),
    ReturnPermanentsAndDraw,
    PhaseControlledNonlands,
    PhaseControlledPermanents,
    LookAtHand,
    ControlNextTurn,
    FreezeLifeUntilNextTurn,
    ProtectPlayerUntilNextTurn,
    PhaseOut {
        creature_only: bool,
        plus_counters: u16,
    },
    PactDebt(pact::PactCost<'a>),
    SearchGreenCreature,
    SearchCreatureByManaValue(library_tutor::CreatureTutor),
    SearchGraveyardFuel,
    LibraryTutor(LibraryTutor<'a>),
    RevealMatchTutor,
    Wish(&'a str),
    Exhume,
    ShowAndTell,
    SearchLandSacrificingLand,
    FetchBasicLand {
        tapped: bool,
    },
    SearchArtifactSacrificingArtifact,
    PreventNextFromSource,
    DestroyNonblack,
    AddMana {
        color: u8,
        normal: u16,
        threshold: u16,
    },
    CreateTokens(TokenEffect<'a>),
    Investigate {
        amount: u16,
        target_controller: bool,
    },
    PutCountersOnControlledCreatures(u16),
    Amass(amass::Amass),
    PumpCreature(i32, i32),
    GrantFlying,
    GrantDeathtouch,
    GrantDoubleStrike,
    GrantUnblockable,
    ReturnGraveyardCard(graveyard_recovery::Selection<'a>),
    PlaceCounters(StatCounter, u16),
    PlaceRuleCounters(rule_counters::Kind, u16),
    UntapTarget,
    UntapControlledNonlands,
    TapPermanent {
        filter: board_ability::Filter<'a>,
        may_untap: bool,
    },
    GrantBoardAbility(&'a str),
    SkipTargetUntap,
    SkipControlledLandUntap,
    ResetStartingLife,
    PoisonOnDeath(u16),
    PumpControlledCreatures(u16, u16),
    PreventBlocking,
    GrantShroud,
    GrantHexproof {
        controlled_only: bool,
    },
    DestroyNonblackNoRegeneration {
        nonartifact: bool,
    },
    DamageTarget(u16),
    RestrictDamageThisTurn {
        no_prevention: bool,
        no_life_gain: bool,
    },
    DamageCreature(u16),
    DamageCreatureWithFlying {
        amount: u16,
        flying: bool,
    },
    DividedDamage {
        total: u16,
        min: u16,
        max: u16,
    },
    DamageX,
    EvenlyDividedX,
    Converge(ConvergeAction<'a>),
    Prevent(u16),
    Counter(counter::CounterSpell),
    DamageAllX(Option<bool>),
    DamageGroup {
        amount: u16,
        flying: Option<bool>,
        players: bool,
    },
    CountedPlayerDamage(CountedPlayerDamage<'a>),
    CreatureDealsPowerToOthers {
        turn_up: bool,
    },
    CreatureBrawlsWithAllies,
    DiscardRandom {
        amount: DiscardAmount<'a>,
        opponent_only: bool,
        fee: Option<discard::DiscardFee>,
    },
    DiscardChosen(DiscardAmount<'a>),
    TargetDiscards(DiscardAmount<'a>),
    EachDiscards(GroupDiscard),
    EachDiscardsHand,
    DiscardOwnHand,
    EachDraws(u16),
    EachDrawsX,
    DamagePlayer(u16),
    DamagePlayerOrWalker(u16),
    PoisonOpponent(u16),
    LoseLife(u16),
    EachLosesLife(u16),
    LoseTargetLife(u16),
    DrainOpponentsForDoubleX,
    DrawIfControlledTarget,
    DrawForDiscards(DrawForDiscards),
    GainLife(u16),
    Draw(u16),
    PlaceFromHand(hand_entry::Placement),
    AdditionalLandPlays(u16),
    DrawPlayer(u16),
    VariableDraw {
        targeted: bool,
        amount: draw::Amount,
    },
    LoseHalfTargetLife,
    PutHandOnTop(u16),
    PutHandOnBottom(u16),
    Bolster(u16),
    SelectLibrary(LibrarySelection),
    LookForCard {
        rule: library_selection::FilteredDig<'a>,
    },
    RearrangeTop {
        look: u16,
        may_shuffle: bool,
    },
    Mill {
        amount: u16,
        targeted: bool,
    },
    RecoverMilledPermanent {
        amount: u16,
        subtype: &'a str,
        token: TokenEffect<'a>,
    },
    NameNonland,
    ConsultNamedLibrary(u16),
    DiscardNamed,
    TargetSacrificesCreature,
    RevealDiscard(RevealDiscard<'a>),
    MoveCreature(Destination),
    SetFace(morph::FaceEffect),
    ExileDamageDealer,
    ExileChosenCreatureAndGraveyard,
    DestroyDamageDealers,
    CopyInstantOrSorcery,
    ReturnSpellOrPermanent(SpellOrPermanentTargets<'a>),
    Reanimate(zone::Reanimation),
    LivingDeath,
    ReturnFromGraveyards(GraveyardReturn<'a>),
    ShuffleGraveyardCreatures,
    Proliferate,
    ExileGraveyard {
        creatures_only: bool,
    },
    ExilePlayerGraveyard(graveyard_exiler::PlayerGraveyardExile),
    BottomResolvingSpell,
    ShuffleResolvingSpell,
    ExileResolvingSpell,
    DeployLibraryPermanents(u16),
    ExchangeLands(land_exchange::Rule),
    GainControl(control::Gain<'a>),
    GiveControl {
        opponent_only: bool,
    },
    SearchBasicForTargetController {
        tapped: bool,
    },
    DestroyCreature,
    DestroyCreatureUpTo(u16),
    GainLifeIfOptionalCostPaid(u16),
    DestroyWithRevolt {
        normal: u16,
        revolt: u16,
    },
    DestroyMatchingPermanent {
        restriction: &'a str,
        regenerate: bool,
    },
    AffectNamedGroup(named_group::Rule<'a>),
    ExtractAfterEvidence,
    DestroyAllLands,
    StripAndDestroyUpToX,
    DestroyAllCreatures {
        no_regeneration: bool,
    },
    DestroyAllPermanents {
        kinds: &'a str,
        no_regeneration: bool,
    },
    GainTargetControllerLife(LifeAmount),
    ExtraTurnWithEndLoss,
    ExtraTurns(u16),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Permanent {
    Plain,
    BasicLand(Color),
    Land,
    Creature {
        power: u16,
        toughness: u16,
        lifelink: bool,
        deathtouch: bool,
    },
    Planeswalker {
        starting_loyalty: u16,
    },
    Siege {
        starting_defense: u16,
    },
    WinAtUpkeepAtLife(i32),
    Enchantment,
    Artifact,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum DefinedStats<'a> {
    FaceDownCreatures,
    ControlledType(&'a str),
    ControlledPower(&'a str),
    ControllerLife,
    Graveyard {
        zones: Graveyards,
        count: GraveyardCount<'a>,
        toughness_bonus: u16,
    },
    Formula(std::sync::Arc<characteristics::Formula<'a>>),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Keywords {
    pub compleated: bool,
    pub phasing: bool,
    pub ascend: bool,
    pub storied: bool,
    pub starts_engines: bool,
    pub partner: bool,
    pub protection_colors: u8,
    pub protection_from_colored_spells: bool,
    pub protection_qualities: u8,
    pub landwalk: u16,
    pub flanking: u16,
    pub battle_cry: u16,
    pub mentor: u16,
    pub provoke: u16,
    pub must_be_blocked: u16,
    pub exalted: u16,
    pub prowess: u16,
    pub training: u16,
    pub riot: u16,
    pub bloodthirst: u16,
    pub bloodthirst_x: u16,
    pub storm: bool,
    pub bargain: bool,
    pub unblockable: bool,
    pub toxic: u16,
    pub infect: bool,
    pub wither: bool,
    pub lifelink: bool,
    pub deathtouch: bool,
    pub persist: bool,
    pub undying: bool,
    pub flying: bool,
    pub shadow: bool,
    pub fear: bool,
    pub intimidate: bool,
    pub horsemanship: bool,
    pub skulk: bool,
    pub shroud: bool,
    pub hexproof: bool,
    pub flash: bool,
    pub reach: bool,
    pub trample: bool,
    pub vigilance: bool,
    pub haste: bool,
    pub menace: bool,
    pub first_strike: bool,
    pub double_strike: bool,
    pub indestructible: bool,
    pub defender: bool,
    pub cant_block: bool,
    pub blocks_only_flying: bool,
    pub lure: bool,
}

#[derive(Clone, Debug)]
#[derive_where::derive_where(Eq, PartialEq)]
pub struct Card<'a> {
    /// Template comparisons use card characteristics. Compare game IDs to track an individual card.
    #[derive_where(skip)]
    pub game_id: Option<card_identity::CardId>,
    pub transforming: Option<TransformingFaces<'a>>,
    /// Holds alternate spells and records which characteristics apply on the stack.
    pub omen: Option<omen::Face<'a>>,
    pub prepared_face: Option<std::sync::Arc<Card<'a>>>,
    pub enters_prepared: bool,
    pub prepare_on_attack: Option<prepared::Attack>,
    pub is_castable_copy: bool,
    pub is_boon: bool,
    pub printed_ward: Option<std::sync::Arc<[ward::Cost]>>,
    pub room: Option<std::sync::Arc<rooms::Room<'a>>>,
    pub attraction: Option<std::sync::Arc<attraction::Attraction<'a>>>,
    /// Bit positions are the light numbers for the selected printing.
    pub attraction_lights: u8,
    pub dice_triggers: std::sync::Arc<[dice::Trigger<'a>]>,
    pub coin_triggers: std::sync::Arc<[coin_flip::Trigger<'a>]>,
    pub seek_token_triggers: std::sync::Arc<[TokenEffect<'a>]>,
    pub spell_rolls: std::sync::Arc<[dice::Plan<'a>]>,
    pub spell_flips: std::sync::Arc<[coin_flip::Plan<'a>]>,
    pub extra_die_ignore_lowest: bool,
    pub doubles_coin_flips: bool,
    pub sticker_entry: Option<stickers::Entry>,
    pub sticker_reanimation_aura: Option<std::sync::Arc<aura::Aura>>,
    pub counters_on_ability_sticker: Option<u16>,
    pub optional_attack_tap: bool,
    pub exert_for_extra_combat: bool,
    pub attach_on_attack: Option<std::sync::Arc<artifact_attachments::AttachTrigger<'a>>>,
    pub combat_attachment_transfer: Option<std::sync::Arc<attachment_transfer::Rule<'a>>>,
    pub attack_draw_to_withdraw: bool,
    pub withdraw_when_blocked: Option<Withdrawal>,
    pub printed_afflict: Option<std::sync::Arc<[u16]>>,
    pub bushido: std::sync::Arc<[u16]>,
    pub sticker_grant: Option<stickers::Grant>,
    pub inherited_stickers: Option<std::sync::Arc<[crate::sticker::Sticker<'a>]>>,
    pub name_sticker_attack: bool,
    pub sets_stats_from_stickers_at_combat: bool,
    pub sticker_sheet: Option<std::sync::Arc<crate::sticker::Sheet<'a>>>,
    pub applied_stickers: Option<std::sync::Arc<stickers::OnCard<'a>>>,
    pub room_view: rooms::View,
    pub enchantment_triggers: std::sync::Arc<[enchantment_triggers::Rule<'a>]>,
    pub land_play_triggers: std::sync::Arc<[land_play::Rule]>,
    pub room_designations: u8,
    pub room_key: Option<std::sync::Arc<ManaCost>>,
    pub werewolf_upkeep: Option<WerewolfCondition>,
    pub chapters: std::sync::Arc<[saga::Chapter<'a>]>,
    pub name: &'a str,
    pub script: &'a str,
    pub edition: &'a str,
    pub collector: &'a str,
    pub colors: u8,
    pub types: &'a str,
    pub battlefield_types: Option<std::sync::Arc<str>>,
    pub land_on_battlefield: bool,
    pub stack_enchantment_types: Option<std::sync::Arc<str>>,
    pub tap_creatures: Option<std::sync::Arc<tap_creatures::Ability<'a>>>,
    pub tap_power: Option<tap_creatures::PowerRule>,
    pub controller_turn_form: Option<std::sync::Arc<animation::Animation<'a>>>,
    pub empty_library_form: Option<std::sync::Arc<animation::Animation<'a>>>,
    pub self_damage_prevention: std::sync::Arc<[SelfDamagePrevention]>,
    pub self_animation: Option<std::sync::Arc<animation::Animation<'a>>>,
    pub all_creature_types: bool,
    /// Rule 305.7 removes intrinsic abilities when a land type is replaced.
    pub intrinsic_abilities_removed: bool,
    pub land_type_effect: Option<LandTypeEffect>,
    pub creature_ability_loss: Option<ability_loss::Rule>,
    pub copy_creature_on_entry: bool,
    pub copy_entry_rule: CopyEntryRule<'a>,
    pub graveyard_copy: Option<GraveyardCopy<'a>>,
    pub graveyard_text_discard: Option<std::sync::Arc<ManaCost>>,
    pub equipment: Option<Equipment>,
    pub fortification: Option<artifact_attachments::Fortification>,
    pub artifacts_become_equipment: bool,
    pub lattice_rules: artifact_attachments::LatticeRules,
    pub before_lattice_color: Option<u8>,
    pub copy_bonus: Option<CopyBonus>,
    pub defined_stats: Option<DefinedStats<'a>>,
    pub discard_to_copy: Option<std::sync::Arc<ManaCost>>,
    pub shrinks_by_controller_life: bool,
    pub grows_by_graveyard_creatures: bool,
    pub grows_by_equipment: bool,
    pub grows_by_controlled_type: Option<&'a str>,
    pub grows_by_controlled_colors: bool,
    pub presence_pumps: std::sync::Arc<[anthem::PresencePump<'a>]>,
    pub haste_if_opponent_life_at_most: Option<i32>,
    pub tap_tokens: Option<TokenAbility<'a>>,
    pub on_cast: std::sync::Arc<[CastTrigger<'a>]>,
    pub entry_trigger: Option<EntryTrigger<'a>>,
    pub experience_on_nondeath_departure: Option<u16>,
    pub counters_on_other_departure: Option<u16>,
    pub energy_on_permanent_graveyard: Option<u16>,
    pub remove_counters_on_owned_graveyard: Option<zone_triggers::GraveyardCounterRemoval>,
    pub other_entry_triggers: std::sync::Arc<[EntryTrigger<'a>]>,
    pub draw_triggers: std::sync::Arc<[draw::Trigger<'a>]>,
    pub win_on_empty_draw: bool,
    pub draw_limit: Option<draw::Limit>,
    pub controls_opposing_searches: bool,
    pub draw_replacement: Option<draw::GroupReplacement>,
    pub single_draw_replacement: Option<draw::Replacement<'a>>,
    pub life_gain_replacement: Option<life_gain::Replacement>,
    pub life_change_triggers: std::sync::Arc<[life_trigger::Rule<'a>]>,
    pub power_up_modifier: Option<power_up::Modifier>,
    pub refuels_exhaust: bool,
    pub boasts_twice: bool,
    pub discount_boast_per_dragon: bool,
    pub combat_draw_both: bool,
    pub on_combat_player_hit: Option<ninjutsu::Hit>,
    pub target_triggers: Option<std::sync::Arc<[target_trigger::Rule]>>,
    pub combat_hit_effects: Option<std::sync::Arc<[combat_hit::Effect<'a>]>>,
    pub additional_combat_hits: Option<std::sync::Arc<[ninjutsu::Hit]>>,
    pub on_ninja_player_hit: Option<ninjutsu::Hit>,
    pub combat_tokens: Option<CombatTokens<'a>>,
    pub death_transform: Option<TokenEffect<'a>>,
    pub combat_graveyard_return: Option<std::sync::Arc<ManaCost>>,
    pub graveyard_entry_return: Option<EntryReturn>,
    pub graveyard_entry_delays: std::sync::Arc<[DelayedEntryReturn]>,
    pub exile_color_for_upkeep_return: Option<u8>,
    pub grant_entry_counters: Option<EntryCounters<'a>>,
    pub counter_replacements: Vec<CounterReplacement>,
    pub token_multiplier: Option<TokenMultiplier>,
    pub attack_trigger: Option<AttackTrigger>,
    pub attack_counter_doubler: Option<AttackCounterDoubler>,
    pub attack_mill: Option<u16>,
    pub draw_for_chosen_type_attack: Option<u16>,
    pub entry_loot_stun: Option<stun::Loot>,
    pub attack_tokens: Option<TokenEffect<'a>>,
    pub discard_batch_tokens: std::sync::Arc<[TokenEffect<'a>]>,
    pub attack_graveyard: Option<entry_card_choice::GraveyardMove<'a>>,
    pub tokens_enter_attacking: bool,
    pub typed_attack_tokens: Option<tokens::AttackTokens<'a>>,
    pub declared_attack_tokens: Option<tokens::DeclarationTokens<'a>>,
    pub attack_explore: Option<explore::Attack<'a>>,
    pub explore_rewards: std::sync::Arc<[explore::Reward<'a>]>,
    pub explore_replacement: Option<explore::Replacement>,
    pub damage_per_attacking_creature: Option<u16>,
    pub proliferate_cost: Option<ManaCost>,
    pub proliferate_taps: bool,
    pub tap_on_entry: Option<TapOnEntry<'a>>,
    pub perpetual: perpetual::Changes,
    pub player_effect: Option<player_effect::PlayerEffect>,
    pub effect_source: Option<(&'a str, card_identity::CardId)>,
    pub is_token: bool,
    pub failures: CastFailures,
    pub discard_cost: u16,
    pub additional_costs: Box<[AdditionalCost<'a>]>,
    pub optional_blight: Option<u16>,
    pub optional_evidence: Option<u16>,
    pub flashback_sacrifice: bool,
    pub flashback_three_creatures: bool,
    pub flashback_mana: Option<ManaCost>,
    pub flashback_life: u16,
    pub discard_land_to_enter: bool,
    pub land_entry_replacement: Option<land_entry_sacrifice::Replacement<'a>>,
    pub may_begin_on_battlefield: bool,
    pub opening_counter_fee: Option<u16>,
    pub aura: Option<std::sync::Arc<aura::Aura>>,
    pub aura_board_ability: Option<std::sync::Arc<board_ability::Ability<'a>>>,
    pub equipment_board_ability: Option<std::sync::Arc<board_ability::Ability<'a>>>,
    pub controlled_board_grant: Option<std::sync::Arc<board_ability::ControlledGrant<'a>>>,
    pub creature_cast: Option<std::sync::Arc<(GraveyardKeyword, ManaCost)>>,
    pub escape: Option<std::sync::Arc<(ManaCost, u16)>>,
    pub escape_grant: Option<EscapeGrant<'a>>,
    pub entry_restriction: Option<EntryRestriction>,
    pub escaped: bool,
    pub escape_entry_counters: Option<(u16, u16)>,
    pub counters_unless_cast_from_hand: u16,
    pub replicate: Option<&'a str>,
    pub player_ability: Option<std::sync::Arc<player_ability::Ability>>,
    pub spell_cast_mill: Option<std::sync::Arc<player_ability::CastMill>>,
    pub board_abilities: std::sync::Arc<[board_ability::Ability<'a>]>,
    pub tap_damage: Option<u16>,
    pub counter_damage: Option<u16>,
    pub sacrifice_creature_damage: Option<u16>,
    pub sacrifice_scry: Option<std::sync::Arc<sacrifice_scry::Ability<'a>>>,
    pub sacrifice_to_mill: Option<ManaCost>,
    pub basic_land_search: Option<BasicLandSearch>,
    pub sacrifice_tutor: Option<std::sync::Arc<library_tutor::SacrificeTutor<'a>>>,
    pub sacrifice_creature_for_land: bool,
    pub spell_cost_rules: Vec<spell_cost::Rule<'a>>,
    pub named_costs: spell_cost::NamedCosts,
    pub anthems: std::sync::Arc<[anthem::Anthem<'a>]>,
    pub domain_discount: bool,
    pub sacrifice_cost_reduction: u16,
    pub graveyard_discount: Option<spell_cost::GraveyardDiscount>,
    pub discard_discount: u16,
    pub exiled_by: Option<(Seat, u64)>,
    pub exiled_by_visit: Option<control::Visit>,
    pub hand_entry: Option<HandEntry>,
    pub cumulative_upkeep: Option<std::sync::Arc<cumulative_upkeep::Cost>>,
    pub fading: Option<u16>,
    pub fade_exile: Option<FadeTarget>,
    pub vault: vault::Abilities,
    pub ring: ring::Abilities,
    pub cauldron: cauldron::Abilities,
    pub gains_graveyard_abilities: bool,
    pub gains_opposing_creature_abilities: bool,
    pub library_top: raker::Abilities,
    pub noncreature_spell_pump: Option<(u16, u16)>,
    pub outlast_cost: Option<std::sync::Arc<ManaCost>>,
    pub retaliation_cost: Option<std::sync::Arc<ManaCost>>,
    pub outlast_token: Option<TokenEffect<'a>>,
    pub upkeep_tokens: Option<UpkeepTokens<'a>>,
    pub end_step_token: Option<tokens::PhaseTokens<'a>>,
    pub colorless_cast_token: Option<TokenEffect<'a>>,
    pub exile_cast_token: Option<TokenEffect<'a>>,
    pub spell_token: Option<TokenEffect<'a>>,
    pub returns_linked_exile: bool,
    pub charge_at_upkeep: bool,
    pub storage_upkeep: bool,
    pub oath_upkeep: bool,
    pub reveal_upkeep: bool,
    pub peek_transform: bool,
    pub upkeep_copy_triggers: u16,
    pub turn_down_others_on_entry: bool,
    pub crown_cost: Option<monarch::CrownCost>,
    pub peek_slowtrip: bool,
    pub artifact_recursion: Option<artifact_recursion::Method>,
    pub draw_ability: Option<DrawAbility>,
    pub self_pump: Option<SelfPump>,
    pub twice_loyalty: bool,
    pub loyalty_abilities: std::sync::Arc<[loyalty::Ability<'a>]>,
    pub sacrifice_damage_x: Option<ManaCost>,
    pub tap_prevent: Option<u16>,
    pub tap_protection: Option<ProtectionChoices>,
    pub black_x_sweep: bool,
    pub enters_with_ice: u16,
    pub remove_ice_cost: Option<u16>,
    pub sacrifice_wipes_counters: bool,
    pub destroy_land: Option<depths::LandDestruction>,
    pub copy_land_cost: Option<u16>,
    /// Extra copy abilities acquired from resolved land-copy effects.
    pub granted_land_copy_abilities: u16,
    pub zero_ice_token: Option<TokenEffect<'a>>,
    pub enters_with_counters: u16,
    pub entry_rule_counters: rule_counters::Amounts,
    pub modular: std::sync::Arc<[modular::Amount]>,
    pub enters_with_minus_counters: u16,
    pub graveyard_creature_counters: bool,
    pub counters_for_delved_spells: bool,
    pub graveyard_departure_counters: Option<graveyard_departure::Counters<'a>>,
    pub regeneration: Option<RegenerationCost>,
    pub destroys_combat_victim: bool,
    pub enters_with_x_charge: bool,
    pub enters_with_charge: u16,
    pub enters_with_depletion: u16,
    pub enters_with_mining: u16,
    pub enters_with_storage: u16,
    pub enters_with_wish: u16,
    pub sunburst: Option<(StatCounter, u16)>,
    pub enters_with_x_plus: bool,
    pub spell_cast_counter: Option<CastCounter>,
    pub cast_refill_to: Option<u16>,
    pub cast_exile_permanents: u16,
    pub self_cast_zone_triggers: Option<std::sync::Arc<[SelfCastZoneTrigger<'a>]>>,
    pub cost_per_extra_target: bool,
    pub discard_counter: Option<counter::DiscardCounter>,
    pub uncounterable_from_x: Option<u16>,
    pub uncounterable: bool,
    pub counter_protection: Option<counter::CounterProtection>,
    pub riot_grant: Option<riot::Grant>,
    pub unpreventable_from_x: Option<u16>,
    pub commander: Option<CommanderId>,
    pub graveyard_id: Option<u64>,
    pub exile_id: Option<u64>,
    pub silver_counters: u16,
    pub void_counters: u16,
    /// The player who can cast this exile visit using Mnemonic Betrayal.
    pub exile_cast_by: Option<Seat>,
    pub draw_exile_link: Option<draw_exile::Link>,
    pub draw_exile_permission: Option<draw_exile::Permission>,
    pub face_down: bool,
    pub hidden_face: morph::HiddenFace<'a>,
    pub blitz_cost: Option<std::sync::Arc<BlitzCost>>,
    pub blitz_from_graveyard: bool,
    pub grant_blitz_minimum: Option<u32>,
    pub meld: Option<std::sync::Arc<meld::Face<'a>>>,
    pub mutate_cost: Option<std::sync::Arc<ManaCost>>,
    pub mutate_triggers: std::sync::Arc<[mutate::Trigger<'a>]>,
    pub evoke_cost: Option<std::sync::Arc<EvokeCost>>,
    pub alternative_costs: std::sync::Arc<[alternative_cost::AlternativeCost<'a>]>,
    pub dash_cost: Option<std::sync::Arc<ManaCost>>,
    pub warp_cost: Option<std::sync::Arc<PermanentCastCost>>,
    pub morph: Option<std::sync::Arc<morph::Morph>>,
    pub turned_up: Option<std::sync::Arc<morph::TurnUpEffect<'a>>>,
    pub gain_dealt_damage: bool,
    pub damage_life_loss_transform: bool,
    pub damage_received: std::sync::Arc<[damage_received::Rule<'a>]>,
    pub red_damage_counters: u16,
    pub damage_rules: DamageRules,
    pub grants_spell_lifelink: bool,
    pub split_damage: Option<std::sync::Arc<split_damage::Ability<'a>>>,
    pub spell_return_cost: Option<std::sync::Arc<ManaCost>>,
    pub halves_incoming_damage: bool,
    pub counter_prevention: Option<CounterPrevention>,
    pub redirects_incoming_damage: bool,
    pub damage_multiplier: Option<DamageMultiplier>,
    pub counters_on_life_gain: u16,
    pub graveyard_life_return: Option<life_recovery::Rule>,
    pub devotion_creature: Option<(u8, u16)>,
    pub devotion_bonus: u16,
    pub targets_life_gain_counters: bool,
    pub counters_on_prevented_damage: bool,
    pub forecast: Option<std::sync::Arc<forecast::Forecast>>,
    pub forecast_turn: Option<u32>,
    pub forecast_revealed: bool,
    pub channel: Option<std::sync::Arc<channel::Ability<'a>>>,
    pub ninjutsu: Option<std::sync::Arc<ninjutsu::Ninjutsu>>,
    /// Distinguishes successive zone visits by the same physical card.
    #[derive_where(skip)]
    pub zone_changes: u64,
    pub bloodrush: Option<std::sync::Arc<bloodrush::Bloodrush>>,
    pub reinforce: Option<std::sync::Arc<zone_counter::Reinforce>>,
    pub graveyard_ability: Option<std::sync::Arc<graveyard_ability::Ability>>,
    pub scavenge: Option<std::sync::Arc<ManaCost>>,
    pub deferred_on_turn: Option<u32>,
    pub deferral: Option<std::sync::Arc<deferral::Deferral>>,
    pub suspend: Option<(u16, ManaCost)>,
    pub rebound: bool,
    pub time_counters: u16,
    pub cascade: u16,
    pub annihilator: Box<[u16]>,
    pub cast_extra_turns: u16,
    pub cast_with_suspend_haste: bool,
    pub draw_on_death: u16,
    pub paid_draw_on_death: Option<(ManaCost, u16)>,
    pub copy_activation: Option<std::sync::Arc<ManaCost>>,
    pub activation_cost_reductions: Box<[activation_cost::Rule<'a>]>,
    pub death_creature_budget: Option<u16>,
    pub suspend_on_death: Option<u16>,
    pub return_to_hand_on_death: Option<death_recovery::SelfReturn>,
    pub return_with_stun_on_death: Option<u16>,
    pub gained_suspend: bool,
    pub library_graveyard_action: Option<LibraryGraveyardAction>,
    pub seen_in_hand_by: Option<(Seat, u32)>,
    pub revealed_in_hand: bool,
    pub colors_before_reanimation: Option<u8>,
    pub life_on_death: Option<LifeAmount>,
    pub legendary_death_copy: Option<copy_tokens::Characteristics<'a>>,
    pub dies_tokens: Option<std::sync::Arc<zone_triggers::DeathTokens<'a>>>,
    pub dies_open_attractions: Option<u16>,
    pub cast_recovery: Option<std::sync::Arc<death_recovery::Rule<'a>>>,
    pub death_recovery: Option<std::sync::Arc<death_recovery::Rule<'a>>>,
    pub artifact_death_recovery: Option<std::sync::Arc<death_recovery::Rule<'a>>>,
    pub dies_exile_permanent: bool,
    pub graveyard_exile_rule: Option<GraveyardExileRule>,
    pub shuffle_instead_of_graveyard: bool,
    pub graveyard_shuffle_trigger: Option<GraveyardShuffle>,
    pub exile_death_token: Option<TokenEffect<'a>>,
    pub sacrifice_counters: Option<std::sync::Arc<sacrifice_counters::Ability<'a>>>,
    pub self_graveyard_cast: bool,
    pub grave_cast_with_type: Option<&'a str>,
    pub death_forces_sacrifice: Option<DeathSacrifice>,
    pub leaves_life_change: Option<zone_triggers::LifeChange<'a>>,
    pub leaves_opponent_draw: Option<u16>,
    pub lose_on_leaving: bool,
    pub upkeep_life_change: Option<zone_triggers::LifeChange<'a>>,
    pub upkeep_life_tutor: Option<u16>,
    pub prevents_nonland_untap: bool,
    pub skips_all_untap_steps: bool,
    pub partner_cast_preference: Option<&'a str>,
    pub graveyard_death_tokens: Option<TokenEffect<'a>>,
    pub graveyard_opponent_death_exiles: bool,
    pub ai_never_cast: bool,
    pub ai_targets_large_creatures: bool,
    pub graveyard_source: Option<(Seat, u64)>,
    pub owner: Option<Seat>,
    pub combo_weight: i32,
    pub legendary: bool,
    pub ignore_legend_rule: bool,
    pub unlimited_hand: bool,
    pub prevent_player_counters: bool,
    pub prevent_permanent_counters: bool,
    pub free_hand_spells: bool,
    pub alternate_mana: Option<AlternateMana>,
    pub time_at_upkeep: bool,
    pub zone_trigger_rules: std::sync::Arc<[zone_triggers::Rule<'a>]>,
    pub source_trigger_rules: std::sync::Arc<[trigger_sources::Rule<'a>]>,
    pub adds_chosen_creature_type: bool,
    pub artifact_control: Option<std::sync::Arc<artifact_control::Abilities>>,
    pub artifact_entry_damage: bool,
    pub counter_on_token_batch: bool,
    pub counter_draw_type: Option<&'a str>,
    pub plus_counter_trigger: Option<PlusCounterTrigger<'a>>,
    pub draw_on_land_graveyard: bool,
    pub land_graveyard_trigger: Option<zone_triggers::LandGraveyard>,
    pub upkeep_sacrifice_land: bool,
    pub phase_sacrifices: std::sync::Arc<[phase_sacrifice::Rule<'a>]>,
    pub phase_triggers: std::sync::Arc<[phase_trigger::Rule<'a>]>,
    pub extra_land_plays: u16,
    pub unlimited_land_plays: bool,
    pub heist_on_entry: bool,
    pub heist_at_upkeep: bool,
    pub cast_entry_wheel: Option<u16>,
    pub cast_library_cut: Option<u16>,
    pub cast_graveyard_copies: Option<u16>,
    pub behold_exile: Option<&'a str>,
    pub return_beheld_to_hand: bool,
    pub beheld_card: Option<Box<behold::Exiled>>,
    pub cast_mass_return: bool,
    pub controller_upkeep_draw: Option<u16>,
    pub cost: ManaCost,
    pub hand_searches: Vec<hand_search::HandSearch<'a>>,
    pub cycling: Option<ManaCost>,
    pub cycling_life: u16,
    pub cycling_random_discard: Option<u16>,
    pub cycling_counter: Option<CyclingCounter>,
    pub dredge: Option<u16>,
    pub madness_cost: Option<ManaCost>,
    pub discard_pump: Option<madness::DiscardPump>,
    pub graveyard_pump: Option<atog::GraveyardPump>,
    pub returns_when_milled: bool,
    pub returns_on_land_entry: bool,
    pub returns_on_cast_from_outside_hand: bool,
    pub x_choice: crate::x_choice::XChoice,
    pub x_paid: u16,
    pub cast_mana: crate::mana::SpentMana,
    pub phyrexian_life_paid: u32,
    pub ai_avoids_phyrexian_life: bool,
    pub kicker: Option<Kicker<'a>>,
    pub second_kicker: Option<&'a str>,
    pub times_kicked: u16,
    pub second_kicker_paid: bool,
    pub no_mana_cost: bool,
    pub mana_ability: Option<PermanentMana>,
    pub monstrosity: Option<std::sync::Arc<monstrosity::Monstrosity>>,
    pub monstrous_keywords: monstrosity::MonstrousKeywords,
    pub graveyard_recovery: std::sync::Arc<[graveyard_recovery::Ability<'a>]>,
    pub graveyard_exilers: std::sync::Arc<[graveyard_exiler::Ability<'a>]>,
    pub library_mana: Option<std::sync::Arc<library_mana::LibraryMana>>,
    pub additional_mana: Vec<PermanentMana>,
    pub landwalk_qualities: u16,
    pub hand_exile_mana: Option<u8>,
    pub black_lotus_ai: bool,
    pub hand_discard_mana: Option<PermanentMana>,
    pub dynamic_mana: Option<crate::mana::DynamicMana>,
    /// Mana colors chosen for the current battlefield visit, in WUBRG order.
    pub chosen_mana_colors: u8,
    pub mana_filters: Vec<crate::mana::ManaFilter>,
    pub convoke: bool,
    pub prohibits_mana_for_cast: bool,
    pub delve: bool,
    pub delve_cards: Option<std::sync::Arc<[delve::Exiled]>>,
    pub assist: bool,
    pub improvise: bool,
    pub affinities: std::sync::Arc<[spell_cost::Affinity<'a>]>,
    pub marked_for_sacrifice: bool,
    pub creature_trigger_score: i32,
    pub opening: crate::opening_hand::HandCard<'a>,
    pub hold: crate::monte_carlo::HoldProfile,
    pub keywords: Keywords,
    pub destroy_blocker_gain_life: bool,
    pub destroy_attacker_gain_life: bool,
    pub must_attack: bool,
    pub opponent_must_attack: bool,
    pub no_wall_blockers: bool,
    pub no_smaller_power_blockers: bool,
    pub excludes_blockers_through_power: Option<i32>,
    pub wall: bool,
    pub attack_tax: u16,
    pub max_attackers: Option<u16>,
    pub max_blockers: Option<u16>,
    pub cant_attack_controller_by_type: Option<&'a str>,
    pub attack_requires_defender_land: u16,
    pub state_sacrifice: Option<std::sync::Arc<board_ability::Filter<'a>>>,
    pub end_step_donation: Option<u16>,
    pub draw_owned_opposing_attacker: u16,
    pub grants_haste: bool,
    pub grants_owned_creatures_flash: bool,
    pub grants_spells_flash: bool,
    pub grants_attachment_spells_flash: bool,
    pub equip_timing: Option<artifact_attachments::EquipTiming>,
    pub first_equip_free: Option<artifact_attachments::FirstEquip>,
    pub grants_graveyard_lands: bool,
    pub spend_as_any_color: bool,
    pub prohibits_own_creature_spells: bool,
    pub restrict_named_activations: bool,
    pub battlefield_activation_restriction: Option<activation_restriction::BattlefieldRule<'a>>,
    pub cast_restrictions: Option<std::sync::Arc<[cast_restriction::Rule]>>,
    pub entry_choice: Option<cast_restriction::ChoiceKind>,
    pub cant_win: bool,
    pub cant_lose: bool,
    pub opponents_cant_win: bool,
    pub opponents_cant_lose: bool,
    pub permanent: Permanent,
    pub spell: std::sync::Arc<[Effect<'a>]>,
    pub target_clauses: Option<std::sync::Arc<modal::SpellChoiceSpec<'a>>>,
    pub modal: Option<std::sync::Arc<modal::ModalSpell<'a>>>,
    pub death_modes: Option<std::sync::Arc<modal::SpellChoiceSpec<'a>>>,
}
impl<'a> Card<'a> {
    /// Base creature stats in a public zone. Battlefield layers and counters are evaluated on InPlay.
    pub fn base_creature_stats(&self) -> Option<(u16, u16)> {
        if let Permanent::Creature {
            power, toughness, ..
        } = self.permanent
        {
            Some(self.sticker_stats().unwrap_or((power, toughness)))
        } else {
            None
        }
    }
    fn counted_pump_type(&self) -> Option<&'a str> {
        self.grows_by_controlled_type
            .or(self.grows_by_equipment.then_some("Equipment"))
    }
    pub(crate) fn is_permanent_card(&self) -> bool {
        self.current_types().split_whitespace().any(|ty| {
            matches!(
                ty,
                "Artifact" | "Battle" | "Creature" | "Enchantment" | "Land" | "Planeswalker"
            )
        })
    }
    pub fn is_land(&self) -> bool {
        matches!(self.permanent, Permanent::BasicLand(_) | Permanent::Land) || self.has_type("Land")
    }
    pub fn mana_production(&self) -> Option<PermanentMana> {
        match self.permanent {
            Permanent::BasicLand(c) => Some(PermanentMana::tap(1 << c as u8)),
            _ => self
                .mana_ability
                .and_then(|mana| mana.for_color_choice(self.chosen_mana_colors)),
        }
    }

    pub fn mana_abilities(&self) -> impl Iterator<Item = PermanentMana> + '_ {
        self.mana_production()
            .into_iter()
            .chain(self.additional_mana_abilities())
    }

    pub(crate) fn additional_mana_abilities(&self) -> impl Iterator<Item = PermanentMana> + '_ {
        self.additional_mana
            .iter()
            .filter_map(|mana| mana.for_color_choice(self.chosen_mana_colors))
    }
    pub fn gifted_to(&self, ai: Seat, controller: Seat) -> bool {
        controller != ai
            && self.owner == Some(ai)
            && self
                .script
                .lines()
                .any(|line| line.starts_with("SVar:DonateMe:"))
    }
    pub(crate) fn destruction_condition_met(&self, target: &InPlay, has_revolt: bool) -> bool {
        self.spell.iter().all(|effect| match *effect {
            Effect::DestroyWithRevolt { normal, revolt } => {
                target.card.printed_mana_value()
                    <= u32::from(if has_revolt { revolt } else { normal })
            }
            _ => true,
        })
    }

    pub(crate) fn prefers_ai_target(&self, target: &InPlay, revolt: bool) -> bool {
        if !self.destruction_condition_met(target, revolt) {
            return false;
        }
        !self.ai_targets_large_creatures
            || target.card.printed_mana_value() >= 3
            || target
                .power_toughness()
                .is_some_and(|(power, _)| power >= 3)
    }

    pub(super) fn mana_value_on_stack(&self) -> u32 {
        self.printed_mana_value() + u32::from(self.x_paid) * u32::from(self.cost.x_symbols)
    }

    pub fn printed_mana_value(&self) -> u32 {
        if let Some(value) = self.split_mana_value() {
            return value;
        }
        if let Some(meld::Face::Combined(value)) = self.meld.as_deref() {
            return *value;
        }
        if let Some(room) = &self.room {
            return self.room_mana_value(room);
        }
        if self.displayed_face() == CardFace::Back
            && !self.is_modal_double_faced()
            && let Some(front) = self.other_face()
        {
            return if self
                .transforming
                .as_ref()
                .is_some_and(|faces| faces.copied_permanent)
            {
                0
            } else {
                front.printed_mana_value()
            };
        }
        if self.no_mana_cost {
            return 0;
        }
        if self.script.is_empty() {
            self.cost.remaining()
        } else {
            crate::mana::printed_mana_value(self.script)
        }
    }
    pub fn can_be_countered(&self) -> bool {
        !self.uncounterable
            && !self.cast_mana.prevents_countering
            && self
                .uncounterable_from_x
                .is_none_or(|min| self.x_paid < min)
    }
    pub fn has_type(&self, t: &str) -> bool {
        (self.all_creature_types && animation::creature_type(t))
            || (t == "Zombie" && self.colors_before_reanimation.is_some())
            || (t == "Time Lord"
                && self
                    .current_types()
                    .split_whitespace()
                    .zip(self.current_types().split_whitespace().skip(1))
                    .any(|pair| pair == ("Time", "Lord")))
            || self.current_types().split_whitespace().any(|s| s == t)
    }
    pub(crate) fn choice_spec(&self) -> Option<&modal::SpellChoiceSpec<'a>> {
        self.modal.as_deref().or(self.target_clauses.as_deref())
    }
    fn has_spell_ability(&self) -> bool {
        self.is_castable_spell() || self.morph.is_some() || self.split_name().is_some()
    }
    fn is_castable_spell(&self) -> bool {
        (!self.is_token || self.is_castable_copy)
            && !self.is_land()
            && (self.permanent != Permanent::Plain
                || !self.spell.is_empty()
                || self.choice_spec().is_some())
    }
    pub fn plain(name: &'a str) -> Self {
        Self {
            transforming: None,
            omen: None,
            prepared_face: None,
            enters_prepared: false,
            prepare_on_attack: None,
            is_castable_copy: false,
            is_boon: false,
            printed_ward: None,
            room: None,
            attraction: None,
            attraction_lights: 0,
            dice_triggers: Default::default(),
            coin_triggers: Default::default(),
            seek_token_triggers: Default::default(),
            spell_rolls: Default::default(),
            spell_flips: Default::default(),
            extra_die_ignore_lowest: false,
            doubles_coin_flips: false,
            sticker_entry: None,
            sticker_reanimation_aura: None,
            counters_on_ability_sticker: None,
            printed_afflict: None,
            bushido: Default::default(),
            withdraw_when_blocked: None,
            optional_attack_tap: false,
            exert_for_extra_combat: false,
            attach_on_attack: None,
            combat_attachment_transfer: None,
            attack_draw_to_withdraw: false,
            sticker_grant: None,
            inherited_stickers: None,
            name_sticker_attack: false,
            sets_stats_from_stickers_at_combat: false,
            sticker_sheet: None,
            applied_stickers: None,
            room_view: rooms::View::Printed,
            enchantment_triggers: Default::default(),
            land_play_triggers: Default::default(),
            room_designations: 0,
            room_key: None,
            werewolf_upkeep: None,
            chapters: Default::default(),
            name,
            game_id: None,
            script: "",
            edition: "???",
            collector: "",
            colors: 0,
            types: "",
            battlefield_types: None,
            land_on_battlefield: false,
            stack_enchantment_types: None,
            tap_creatures: None,
            tap_power: None,
            controller_turn_form: None,
            empty_library_form: None,
            self_damage_prevention: Default::default(),
            self_animation: None,
            all_creature_types: false,
            intrinsic_abilities_removed: false,
            land_type_effect: None,
            creature_ability_loss: None,
            copy_creature_on_entry: false,
            copy_entry_rule: CopyEntryRule::Creature,
            graveyard_copy: None,
            graveyard_text_discard: None,
            equipment: None,
            fortification: None,
            artifacts_become_equipment: false,
            lattice_rules: Default::default(),
            before_lattice_color: None,
            copy_bonus: None,
            defined_stats: None,
            discard_to_copy: None,
            shrinks_by_controller_life: false,
            grows_by_graveyard_creatures: false,
            grows_by_equipment: false,
            grows_by_controlled_type: None,
            grows_by_controlled_colors: false,
            presence_pumps: Default::default(),
            haste_if_opponent_life_at_most: None,
            tap_tokens: None,
            on_cast: Default::default(),
            entry_trigger: None,
            experience_on_nondeath_departure: None,
            counters_on_other_departure: None,
            energy_on_permanent_graveyard: None,
            remove_counters_on_owned_graveyard: None,
            other_entry_triggers: Default::default(),
            draw_triggers: Default::default(),
            win_on_empty_draw: false,
            draw_limit: None,
            controls_opposing_searches: false,
            draw_replacement: None,
            single_draw_replacement: None,
            life_gain_replacement: None,
            life_change_triggers: Default::default(),
            power_up_modifier: None,
            refuels_exhaust: false,
            boasts_twice: false,
            discount_boast_per_dragon: false,
            combat_draw_both: false,
            on_combat_player_hit: None,
            target_triggers: None,
            combat_hit_effects: None,
            additional_combat_hits: None,
            on_ninja_player_hit: None,
            combat_tokens: None,
            death_transform: None,
            combat_graveyard_return: None,
            graveyard_entry_return: None,
            graveyard_entry_delays: Default::default(),
            exile_color_for_upkeep_return: None,
            grant_entry_counters: None,
            counter_replacements: Vec::new(),
            token_multiplier: None,
            attack_trigger: None,
            attack_counter_doubler: None,
            attack_mill: None,
            draw_for_chosen_type_attack: None,
            entry_loot_stun: None,
            attack_tokens: None,
            discard_batch_tokens: Default::default(),
            attack_graveyard: None,
            tokens_enter_attacking: false,
            typed_attack_tokens: None,
            declared_attack_tokens: None,
            attack_explore: None,
            explore_rewards: Default::default(),
            explore_replacement: None,
            damage_per_attacking_creature: None,
            proliferate_cost: None,
            proliferate_taps: true,
            tap_on_entry: None,
            perpetual: Default::default(),
            player_effect: None,
            effect_source: None,
            is_token: false,
            failures: Default::default(),
            discard_cost: 0,
            additional_costs: Box::default(),
            optional_blight: None,
            optional_evidence: None,
            flashback_sacrifice: false,
            flashback_three_creatures: false,
            flashback_mana: None,
            flashback_life: 0,
            discard_land_to_enter: false,
            land_entry_replacement: None,
            may_begin_on_battlefield: false,
            opening_counter_fee: None,
            aura: None,
            aura_board_ability: None,
            equipment_board_ability: None,
            controlled_board_grant: None,
            creature_cast: None,
            escape: None,
            escape_grant: None,
            entry_restriction: None,
            escaped: false,
            escape_entry_counters: None,
            counters_unless_cast_from_hand: 0,
            replicate: None,
            board_abilities: Default::default(),
            tap_damage: None,
            counter_damage: None,
            player_ability: None,
            spell_cast_mill: None,
            sacrifice_creature_damage: None,
            sacrifice_scry: None,
            sacrifice_to_mill: None,
            basic_land_search: None,
            sacrifice_tutor: None,
            sacrifice_creature_for_land: false,
            spell_cost_rules: Vec::new(),
            named_costs: Default::default(),
            anthems: Default::default(),
            domain_discount: false,
            sacrifice_cost_reduction: 0,
            graveyard_discount: None,
            discard_discount: 0,
            exiled_by: None,
            exiled_by_visit: None,
            hand_entry: None,
            cumulative_upkeep: None,
            fading: None,
            fade_exile: None,
            vault: Default::default(),
            ring: Default::default(),
            cauldron: Default::default(),
            gains_graveyard_abilities: false,
            gains_opposing_creature_abilities: false,
            library_top: Default::default(),
            outlast_cost: None,
            retaliation_cost: None,
            outlast_token: None,
            upkeep_tokens: None,
            end_step_token: None,
            colorless_cast_token: None,
            exile_cast_token: None,
            spell_token: None,
            noncreature_spell_pump: None,
            returns_linked_exile: false,
            charge_at_upkeep: false,
            storage_upkeep: false,
            oath_upkeep: false,
            reveal_upkeep: false,
            peek_transform: false,
            upkeep_copy_triggers: 0,
            turn_down_others_on_entry: false,
            crown_cost: None,
            peek_slowtrip: false,
            artifact_recursion: None,
            draw_ability: None,
            self_pump: None,
            twice_loyalty: false,
            loyalty_abilities: Default::default(),
            sacrifice_damage_x: None,
            tap_prevent: None,
            tap_protection: None,
            black_x_sweep: false,
            enters_with_ice: 0,
            remove_ice_cost: None,
            sacrifice_wipes_counters: false,
            destroy_land: None,
            copy_land_cost: None,
            granted_land_copy_abilities: 0,
            zero_ice_token: None,
            enters_with_counters: 0,
            entry_rule_counters: Default::default(),
            modular: Default::default(),
            enters_with_minus_counters: 0,
            graveyard_creature_counters: false,
            counters_for_delved_spells: false,
            graveyard_departure_counters: None,
            regeneration: None,
            destroys_combat_victim: false,
            enters_with_x_charge: false,
            enters_with_charge: 0,
            enters_with_depletion: 0,
            enters_with_mining: 0,
            enters_with_storage: 0,
            enters_with_wish: 0,
            sunburst: None,
            enters_with_x_plus: false,
            spell_cast_counter: None,
            cast_refill_to: None,
            cast_exile_permanents: 0,
            self_cast_zone_triggers: None,
            cost_per_extra_target: false,
            discard_counter: None,
            uncounterable_from_x: None,
            uncounterable: false,
            counter_protection: None,
            riot_grant: None,
            unpreventable_from_x: None,
            commander: None,
            graveyard_id: None,
            exile_id: None,
            silver_counters: 0,
            void_counters: 0,
            exile_cast_by: None,
            draw_exile_link: None,
            draw_exile_permission: None,
            face_down: false,
            hidden_face: Default::default(),
            morph: None,
            meld: None,
            mutate_cost: None,
            mutate_triggers: Default::default(),
            evoke_cost: None,
            alternative_costs: Default::default(),
            dash_cost: None,
            warp_cost: None,
            blitz_cost: None,
            blitz_from_graveyard: false,
            grant_blitz_minimum: None,
            turned_up: None,
            gain_dealt_damage: false,
            damage_life_loss_transform: false,
            damage_received: Default::default(),
            red_damage_counters: 0,
            damage_rules: Default::default(),
            grants_spell_lifelink: false,
            spell_return_cost: None,
            split_damage: None,
            halves_incoming_damage: false,
            counter_prevention: None,
            redirects_incoming_damage: false,
            damage_multiplier: None,
            counters_on_life_gain: 0,
            graveyard_life_return: None,
            devotion_creature: None,
            devotion_bonus: 0,
            targets_life_gain_counters: false,
            counters_on_prevented_damage: false,
            forecast: None,
            forecast_turn: None,
            forecast_revealed: false,
            channel: None,
            ninjutsu: None,
            zone_changes: 0,
            bloodrush: None,
            reinforce: None,
            scavenge: None,
            graveyard_ability: None,
            deferred_on_turn: None,
            deferral: None,
            suspend: None,
            rebound: false,
            time_counters: 0,
            cascade: 0,
            annihilator: Box::default(),
            cast_extra_turns: 0,
            cast_with_suspend_haste: false,
            draw_on_death: 0,
            paid_draw_on_death: None,
            copy_activation: None,
            activation_cost_reductions: Box::default(),
            death_creature_budget: None,
            suspend_on_death: None,
            return_to_hand_on_death: None,
            return_with_stun_on_death: None,
            gained_suspend: false,
            library_graveyard_action: None,
            seen_in_hand_by: None,
            revealed_in_hand: false,
            colors_before_reanimation: None,
            life_on_death: None,
            legendary_death_copy: None,
            dies_tokens: None,
            dies_open_attractions: None,
            cast_recovery: None,
            death_recovery: None,
            artifact_death_recovery: None,
            dies_exile_permanent: false,
            graveyard_exile_rule: None,
            shuffle_instead_of_graveyard: false,
            graveyard_shuffle_trigger: None,
            exile_death_token: None,
            sacrifice_counters: None,
            self_graveyard_cast: false,
            grave_cast_with_type: None,
            death_forces_sacrifice: None,
            leaves_life_change: None,
            leaves_opponent_draw: None,
            lose_on_leaving: false,
            upkeep_life_change: None,
            upkeep_life_tutor: None,
            prevents_nonland_untap: false,
            skips_all_untap_steps: false,
            partner_cast_preference: None,
            graveyard_death_tokens: None,
            graveyard_opponent_death_exiles: false,
            ai_never_cast: false,
            ai_targets_large_creatures: false,
            graveyard_source: None,
            owner: None,
            combo_weight: 0,
            legendary: false,
            ignore_legend_rule: false,
            unlimited_hand: false,
            prevent_player_counters: false,
            prevent_permanent_counters: false,
            free_hand_spells: false,
            alternate_mana: None,
            time_at_upkeep: false,
            zone_trigger_rules: Default::default(),
            source_trigger_rules: Default::default(),
            adds_chosen_creature_type: false,
            artifact_control: None,
            artifact_entry_damage: false,
            counter_on_token_batch: false,
            counter_draw_type: None,
            plus_counter_trigger: None,
            draw_on_land_graveyard: false,
            land_graveyard_trigger: None,
            upkeep_sacrifice_land: false,
            phase_sacrifices: Default::default(),
            phase_triggers: Default::default(),
            extra_land_plays: 0,
            unlimited_land_plays: false,
            heist_on_entry: false,
            heist_at_upkeep: false,
            cast_entry_wheel: None,
            cast_library_cut: None,
            cast_graveyard_copies: None,
            behold_exile: None,
            return_beheld_to_hand: false,
            beheld_card: None,
            cast_mass_return: false,
            controller_upkeep_draw: None,
            cost: ManaCost::ZERO,
            cycling: None,
            hand_searches: Vec::new(),
            cycling_life: 0,
            cycling_random_discard: None,
            cycling_counter: None,
            dredge: None,
            madness_cost: None,
            discard_pump: None,
            graveyard_pump: None,
            returns_when_milled: false,
            returns_on_land_entry: false,
            returns_on_cast_from_outside_hand: false,
            x_choice: Default::default(),
            x_paid: 0,
            phyrexian_life_paid: 0,
            cast_mana: Default::default(),
            ai_avoids_phyrexian_life: false,
            kicker: None,
            second_kicker: None,
            times_kicked: 0,
            second_kicker_paid: false,
            no_mana_cost: false,
            mana_ability: None,
            monstrosity: None,
            monstrous_keywords: Default::default(),
            library_mana: None,
            graveyard_recovery: Default::default(),
            graveyard_exilers: Default::default(),
            additional_mana: Vec::new(),
            landwalk_qualities: 0,
            hand_exile_mana: None,
            black_lotus_ai: false,
            hand_discard_mana: None,
            dynamic_mana: None,
            chosen_mana_colors: 0,
            mana_filters: Vec::new(),
            convoke: false,
            prohibits_mana_for_cast: false,
            delve: false,
            delve_cards: None,
            assist: false,
            improvise: false,
            affinities: Default::default(),
            marked_for_sacrifice: false,
            creature_trigger_score: 0,
            hold: Default::default(),
            opening: Default::default(),
            keywords: Keywords::default(),
            destroy_blocker_gain_life: false,
            destroy_attacker_gain_life: false,
            must_attack: false,
            opponent_must_attack: false,
            no_wall_blockers: false,
            no_smaller_power_blockers: false,
            excludes_blockers_through_power: None,
            wall: false,
            attack_tax: 0,
            max_attackers: None,
            max_blockers: None,
            cant_attack_controller_by_type: None,
            attack_requires_defender_land: 0,
            state_sacrifice: None,
            end_step_donation: None,
            draw_owned_opposing_attacker: 0,
            grants_haste: false,
            grants_owned_creatures_flash: false,
            grants_spells_flash: false,
            grants_attachment_spells_flash: false,
            equip_timing: None,
            first_equip_free: None,
            grants_graveyard_lands: false,
            spend_as_any_color: false,
            prohibits_own_creature_spells: false,
            restrict_named_activations: false,
            battlefield_activation_restriction: None,
            cast_restrictions: None,
            entry_choice: None,
            cant_win: false,
            cant_lose: false,
            opponents_cant_win: false,
            opponents_cant_lose: false,
            permanent: Permanent::Plain,
            spell: Default::default(),
            modal: None,
            death_modes: None,
            target_clauses: None,
        }
    }
}
#[derive(PartialEq, Clone, Debug)]
pub struct InPlay<'a> {
    components: Option<Box<mutate::Components<'a>>>,
    transforms: u64,
    pub entry_choice: Option<cast_restriction::Chosen>,
    additional_named_cards: Vec<std::sync::Arc<str>>,
    imprinted: Vec<(Seat, u64)>,
    imprinted_mana_colors: u8,
    noted_types: Option<std::sync::Arc<Vec<&'static str>>>,
    pub prepared: Option<prepared::Link>,
    pub chosen_letter: Option<char>,
    chosen_sources: std::sync::Arc<[card_identity::CardId]>,
    remembered_sources: Option<std::sync::Arc<Vec<card_identity::CardId>>>,
    pub card: Card<'a>,
    pub id: u64,
    class_level: u8,
    damage: u32,
    dealt_damage_to: [bool; Seat::MAX],
    shield: u32,
    lethal_touch: bool,
    regeneration_shields: u16,
    removed_from_combat: bool,
    declared_attacker: bool,
    must_attack_this_combat: bool,
    attacked_this_turn: bool,
    declared_blocker: bool,
    combat_defender: Option<CombatDefender>,
    had_first_strike_step: bool,
    prevent_combat_damage: bool,
    pub tapped: bool,
    pub summoning_sick: bool,
    goaded_by: u8,
    throne_hexproof: Option<(Seat, u64)>,
    sacrifice_forbidden_at: u64,
    entered_since_untap: bool,
    board_activations: board_ability::Uses<'a>,
    entered_on_turn: u32,
    entered_from_graveyard: bool,
    entered_by_graveyard_cast: bool,
    granted_haste: bool,
    effect_haste: bool,
    mana_haste_until_leaves: u64,
    artifact_type_effect: bool,
    artifact_equipment_layer: bool,
    lattice_artifact: bool,
    lattice_colorless_at: u64,
    layered_color_at: u64,
    fortified_tap_triggers: Option<std::sync::Arc<Vec<artifact_attachments::TapTrigger>>>,
    enchant_nonlands: bool,
    riot_haste: bool,
    pub evoked: bool,
    delayed_cast: Option<(u64, SpellMana)>,
    unearthed: bool,
    pub attached_to: Option<u64>,
    attached_controller: Option<Seat>,
    pub enchanted: Option<depths::PermanentRef>,
    pub enchanted_player: Option<Seat>,
    pub enchanted_graveyard: Option<cauldron::GraveyardCard>,
    reanimated_by_aura: Option<(Seat, control::Visit)>,
    became_reanimation_aura: bool,
    copy_origin_to_exile: Option<cauldron::GraveyardCard>,
    aura_bonus: aura::Bonus,
    activation_discounts: activation_cost::Discounts,
    pub monstrous: bool,
    pub saddled: bool,
    station_active: bool,
    pub plus_one_counters: u16,
    pub minus_one_counters: u16,
    pub charge_counters: u16,
    pub depletion_counters: u16,
    pub mining_counters: u16,
    pub storage_counters: u16,
    pub wish_counters: u16,
    storage_untap_choice: Option<(Seat, bool)>,
    pub ice_counters: u16,
    pub loyalty_counters: u16,
    pub defense_counters: u16,
    battle_protector: Option<Seat>,
    loyalty_uses: Option<(u32, u8)>,
    loyalty_extra_uses: Option<(u32, u8)>,
    infect_removed: bool,
    pub(crate) persist_sacrifice_preferred: bool,
    pub age_counters: u16,
    pub fade_counters: u16,
    pub stun_counters: u16,
    pub shield_counters: u16,
    pub finality_counters: u16,
    pub lore_counters: u16,
    pub burden_counters: u16,
    alternate_mana_turn: Option<u32>,
    effect_timestamp: u64,
    world_since: u64,
    before_ability_grants: Option<Box<Card<'a>>>,
    sticker_grants: Option<std::sync::Arc<Vec<stickers::Granted<'a>>>>,
    preferred_ability: Option<cauldron::Definition>,
    granted_pump: Option<cauldron::Definition>,
    granted_pump_uses: Option<std::sync::Arc<Vec<(cauldron::Definition, u16)>>>,
    animations: Option<std::sync::Arc<[animation::TimedAnimation<'a>]>>,
    amass_types: u8,
    last_counter_draw: Option<u32>,
    before_land_type: Option<Box<Card<'a>>>,
    graveyard_text: Option<std::sync::Arc<Card<'a>>>,
    abilities_removed_at: u64,
    creature_layers: ability_loss::Layers,
    own_turn_form_active: bool,
    empty_library_form_active: bool,
    below_creature_devotion: bool,
    printed_before_copy: Option<Box<Card<'a>>>,
    before_temporary_copy: Option<Box<Card<'a>>>,
    copies: u16,
    defined_stats_values: (i32, i32),
    fixed_base_stats: Option<(u64, (i32, i32))>,
    layered_base_stamp: u64,
    until_next_turn: [loyalty::TeamBonus; Seat::MAX],
    flying_granted_at: u64,
    temporary_keywords: Vec<(ability_loss::TemporaryKeyword, u64)>,
    flying_removed_at: u64,
    aura_flying_at: u64,
    equipment_flying_at: u64,
    equipment_attached_at: u64,
    equipped_subtypes: Option<std::sync::Arc<[(u64, &'static str)]>>,
    until_end_cant_block: bool,
    forbidden_block_attackers: Option<std::sync::Arc<Vec<control::Visit>>>,
    until_end_unblockable: bool,
    skip_next_untap: bool,
    mana_untap_locks: u8,
    mana_untap_return: u64,
    exerted_this_turn: bool,
    exerted_by: u8,
    until_end_power: i32,
    temporary_color: Option<(u64, u8)>,
    reanimation_color_at: u64,
    switched_power_toughness: bool,
    pump_activations: u16,
    until_end_toughness: i32,
    anthem_bonus: anthem::Bonus,
    bonus_power: u16,
    bonus_toughness: u16,
    equipment_keywords: activated::EquipmentKeywords,
}

impl<'a> InPlay<'a> {
    fn from_card(id: u64, card: Card<'a>, counters: counters::Counters) -> Self {
        Self {
            components: None,
            transforms: 0,
            additional_named_cards: Vec::new(),
            imprinted: Vec::new(),
            imprinted_mana_colors: 0,
            noted_types: None,
            prepared: None,
            entry_choice: None,
            chosen_letter: None,
            chosen_sources: Default::default(),
            remembered_sources: Default::default(),
            id,
            card,
            class_level: 1,
            damage: 0,
            dealt_damage_to: [false; Seat::MAX],
            shield: 0,
            lethal_touch: false,
            regeneration_shields: 0,
            removed_from_combat: false,
            declared_attacker: false,
            must_attack_this_combat: false,
            attacked_this_turn: false,
            declared_blocker: false,
            combat_defender: None,
            had_first_strike_step: false,
            prevent_combat_damage: false,
            tapped: false,
            summoning_sick: false,
            goaded_by: 0,
            throne_hexproof: None,
            sacrifice_forbidden_at: 0,
            entered_since_untap: false,
            board_activations: Default::default(),
            entered_on_turn: 0,
            entered_from_graveyard: false,
            entered_by_graveyard_cast: false,
            granted_haste: false,
            effect_haste: false,
            mana_haste_until_leaves: 0,
            artifact_type_effect: false,
            artifact_equipment_layer: false,
            lattice_artifact: false,
            lattice_colorless_at: 0,
            layered_color_at: 0,
            fortified_tap_triggers: None,
            enchant_nonlands: false,
            riot_haste: false,
            evoked: false,
            delayed_cast: None,
            unearthed: false,
            attached_to: None,
            attached_controller: None,
            enchanted: None,
            enchanted_player: None,
            enchanted_graveyard: None,
            reanimated_by_aura: None,
            became_reanimation_aura: false,
            copy_origin_to_exile: None,
            aura_bonus: Default::default(),
            activation_discounts: Default::default(),
            monstrous: false,
            saddled: false,
            station_active: false,
            plus_one_counters: counters.plus,
            minus_one_counters: counters.minus,
            charge_counters: counters.charge,
            depletion_counters: counters.depletion,
            mining_counters: counters.mining,
            storage_counters: counters.storage,
            wish_counters: counters.wish,
            storage_untap_choice: None,
            ice_counters: counters.ice,
            loyalty_counters: counters.loyalty,
            defense_counters: counters.defense,
            battle_protector: None,
            loyalty_uses: None,
            loyalty_extra_uses: None,
            infect_removed: false,
            persist_sacrifice_preferred: false,
            age_counters: counters.age,
            fade_counters: counters.fade,
            stun_counters: counters.stun,
            shield_counters: counters.shield,
            finality_counters: counters.finality,
            lore_counters: counters.lore,
            burden_counters: counters.burden,
            alternate_mana_turn: None,
            effect_timestamp: 0,
            world_since: 0,
            animations: None,
            before_land_type: None,
            graveyard_text: None,
            abilities_removed_at: 0,
            creature_layers: Default::default(),
            own_turn_form_active: false,
            empty_library_form_active: false,
            below_creature_devotion: false,
            amass_types: 0,
            last_counter_draw: None,
            before_ability_grants: None,
            sticker_grants: None,
            preferred_ability: None,
            granted_pump: None,
            granted_pump_uses: None,
            printed_before_copy: None,
            before_temporary_copy: None,
            copies: 0,
            defined_stats_values: (0, 0),
            fixed_base_stats: None,
            layered_base_stamp: 0,
            until_next_turn: Default::default(),
            flying_granted_at: 0,
            temporary_keywords: Vec::new(),
            flying_removed_at: 0,
            aura_flying_at: 0,
            equipment_flying_at: 0,
            equipment_attached_at: 0,
            equipped_subtypes: None,
            until_end_cant_block: false,
            forbidden_block_attackers: None,
            until_end_unblockable: false,
            skip_next_untap: false,
            mana_untap_locks: 0,
            mana_untap_return: 0,
            exerted_this_turn: false,
            exerted_by: 0,
            until_end_power: 0,
            temporary_color: None,
            reanimation_color_at: 0,
            switched_power_toughness: false,
            pump_activations: 0,
            until_end_toughness: 0,
            anthem_bonus: Default::default(),
            bonus_power: 0,
            bonus_toughness: 0,
            equipment_keywords: Default::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controller {
    Ai,
    Human,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SimulationKind {
    Standard,
    Rollout,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Kicker<'a> {
    pub cost: &'a str,
    pub multiple: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct KickerPayment {
    pub first: u16,
    pub second: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KickerKind {
    First,
    Second,
}

impl Card<'_> {
    pub fn paid_kicker(&self, kind: KickerKind) -> bool {
        match kind {
            KickerKind::First => self.times_kicked > u16::from(self.second_kicker_paid),
            KickerKind::Second => self.second_kicker_paid,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Player<'a> {
    pub starting_life: i32,
    pub life: i32,
    lands_skip_next_untap: bool,
    speed: u8,
    speed_trigger_turn: Option<u32>,
    seen_start_engines: bool,
    pub poison: u16,
    pub scry_this_turn: u32,
    pub explored_this_turn: u32,
    explore_replacement_order: Vec<control::Visit>,
    pub surveil_this_turn: u32,
    pub dice_results: Vec<i32>,
    die_ignore_choosers: Vec<Seat>,
    pub energy: u16,
    pub experience: u16,
    pub tickets: u16,
    pub sticker_sheets: Vec<std::sync::Arc<crate::sticker::Sheet<'a>>>,
    shield: u32,
    pub mana_pool: Vec<crate::mana::PoolMana>,
    pub restricted_mana_pool: Vec<crate::mana::RestrictedMana>,
    // Command-zone mana triggers affecting this player during a payment.
    land_mana_triggers: Vec<land_types::LandManaTrigger>,
    pub controller: Controller,
    pub ai_mode: crate::deck_ai::AiMode,
    pub monte_carlo: crate::monte_carlo::CircuitBreaker,
    pub danger_thresholds: (u8, u8),
    pub play_aggro: bool,
    pub scry_settings: ScrySettings,
    pub deck_plan: crate::deck_plan::DeckPlan,
    pub registered_key_cards: std::sync::Arc<[String]>,
    pub(crate) registered_mana_demand: Option<crate::state_evaluator::ManaDemand>,
    pub(crate) response_search: (
        Option<crate::monte_carlo::Config>,
        crate::monte_carlo::Strength,
    ),
    pub library: Vec<Card<'a>>,
    pub sideboard: Vec<Card<'a>>,
    pub attraction_deck: Vec<Card<'a>>,
    pub junkyard: Vec<Card<'a>>,
    revealed_top: Option<(card_identity::CardId, u64)>,
    peeked_top: Vec<(card_identity::CardId, u64)>,
    revealed_bottom: Vec<(card_identity::CardId, u64)>,
    pub hand: Vec<Card<'a>>,
    pub graveyard: Vec<Card<'a>>,
    pub exile: Vec<Card<'a>>,
    pub command_zone: Vec<Card<'a>>,
    initiative_effect: Option<(card_identity::CardId, &'a str)>,
    dungeons_completed: u32,
    pub commanders: Vec<Commander<'a>>,
    pub commander_plan: Option<std::sync::Arc<crate::commander_plan::CommanderPlan>>,
    commander_damage: Vec<(CommanderId, u32)>,
    pending_commander_returns: Vec<CommanderId>,
    pub battlefield: Vec<InPlay<'a>>,
    failed_draw: bool,
    life_lost_since_priority: bool,
    life_lost_this_turn: u32,
    damage_received_this_turn: u32,
    life_gained_this_turn: u32,
    descended_this_turn: u32,
    nonland_entries_this_turn: u32,
    land_entries_this_turn: u32,
    next_permanent: u64,
    next_graveyard: u64,
    next_exile: u64,
    graveyard_has_watched_deaths: bool,
    graveyard_has_entry_returns: bool,
    graveyard_has_combat_returns: bool,
    phased: Vec<phasing::Phased<'a>>,
    has_phasing: bool,
    had_draw_trigger: bool,
    seen_draw_limit: bool,
    seen_draw_replacement: bool,
    seen_single_draw_replacement: bool,
    seen_life_gain_replacement: bool,
    seen_life_change_trigger: bool,
    draws_this_turn: u32,
    extra_draws_this_turn: u32,
    pub(crate) discards_this_turn: u32,
    has_anthem_source: bool,
    graveyard_anthem_visits: Vec<(u64, u64)>,
    seen_world: bool,
    seen_ward: bool,
    seen_target_triggers: bool,
    seen_room: bool,
    seen_sacrifice_tutor: bool,
    seen_enchantment_trigger: bool,
    seen_phase_sacrifice: bool,
    seen_phase_trigger: bool,
    seen_attack_counter_doubler: bool,
    seen_spell_copy_trigger: bool,
    has_combat_token_trigger: bool,
    has_discard_batch_trigger: bool,
    has_cost_source: bool,
    seen_activation_restriction: bool,
    seen_battlefield_activation_restriction: bool,
    battlefield_activation_blocks: Vec<(card_identity::CardId, activation_restriction::Blocked)>,
    has_cast_restrictions: bool,
    seen_equip_permission: bool,
    last_equip_turn: Option<u32>,
    has_granted_exile: bool,
    has_alternate_mana: bool,
    has_auras: bool,
    seen_artifact_equipment_layer: bool,
    seen_equipped_subtype: bool,
    lattice_colorless: bool,
    lattice_mana: bool,
    seen_control_aura: bool,
    seen_damage_rules: bool,
    seen_red_damage_counters: bool,
    seen_graveyard_text: bool,
    seen_conditional_characteristics: bool,
    seen_creature_ability_loss: bool,
    creature_layers: ability_loss::Layers,
    cannot_gain_life: bool,
    damage_withers: bool,
    damage_unpreventable: bool,
    pub(crate) has_damage_replacement: bool,
    damage_replacement_order: Vec<damage::Replacement>,
    damage_graveyard_exile_order: Vec<card_identity::CardId>,
    life_gain_replacement_order: Vec<depths::PermanentRef>,
    life_loss_replacement_order: Vec<depths::PermanentRef>,
    has_life_gain_triggers: bool,
    pending_life_triggers: Vec<counters::PendingLifeTrigger<'a>>,
    entry_choices: std::collections::VecDeque<(cast_restriction::Chosen, bool)>,
    entry_life_choices: std::collections::VecDeque<bool>,
    entry_look_choices: std::collections::VecDeque<Seat>,
    entry_reveal_choices: std::collections::VecDeque<Option<card_identity::CardId>>,
    entry_sacrifice_choices: std::collections::VecDeque<Option<Vec<u64>>>,
    riot_choices: std::collections::VecDeque<bool>,
    seen_land_graveyard_trigger: bool,
    seen_graveyard_departure: bool,
    seen_land_play_trigger: bool,
    seen_extra_land_plays: bool,
    last_power_up_turn: Option<u32>,
    last_exhaust_turn: Option<u32>,
    seen_zone_trigger_rule: bool,
    seen_source_trigger_rule: bool,
    seen_add_chosen_type: bool,
    seen_batch_entry_trigger: bool,
    seen_departure_experience: bool,
    seen_departure_counters: bool,
    seen_permanent_graveyard_energy: bool,
    seen_owned_graveyard_counter_removal: bool,
    seen_artifact_death_recovery: bool,
    seen_opposing_death_tokens: bool,
    seen_counter_draw: bool,
    seen_plus_counter_trigger: bool,
    seen_training: bool,
    seen_loyalty: bool,
    seen_board_abilities: bool,
    seen_controlled_board_grant: bool,
    seen_state_sacrifice: bool,
    seen_donation_rules: bool,
    seen_equipment_board_grant: bool,
    seen_counter_transfer: bool,
    seen_saga: bool,
    seen_battle: bool,
    seen_transforming: bool,
    seen_defined_stats: bool,
    seen_graveyard_exiler: bool,
    seen_graveyard_recovery: bool,
    seen_graveyard_exile_rule: bool,
    seen_ability_grant_source: bool,
    seen_opposing_creature_grants: bool,
    seen_sticker_grant_source: bool,
    seen_riot_grant: bool,
    seen_blitz_grant: bool,
    seen_counter_protection: bool,
    cast_counts: cast_restriction::CastCounts,
    applicable_spell_costs: Vec<spell_cost::Rule<'a>>,
    named_costs: Vec<spell_cost::NamedCost>,
    has_ability_grants: bool,
    graveyard_has_cast_triggers: bool,
    graveyard_has_land_triggers: bool,
    graveyard_has_life_return: bool,
    pub graveyard_trigger_order: GraveyardTriggerOrder,
    pub(crate) lands_played_this_turn: u32,
    lands_played_last_own_turn: u32,
    pub(crate) play_from_graveyard: bool,
    graveyard_cast_permissions: Vec<u64>,
    pub protected_until_next_turn: bool,
    life_frozen_until_next_turn: bool,
    life_frozen_by_permanent: bool,
    pub(crate) opposing_land_colors: u8,
    pub(crate) controlled_land_mana_types: u8,
    mana_reservations: Vec<(u64, ReserveUntil)>,
}
impl Default for Player<'_> {
    fn default() -> Self {
        Self {
            starting_life: 20,
            life: 20,
            lands_skip_next_untap: false,
            speed: 0,
            speed_trigger_turn: None,
            seen_start_engines: false,
            poison: 0,
            scry_this_turn: 0,
            explored_this_turn: 0,
            explore_replacement_order: Vec::new(),
            surveil_this_turn: 0,
            energy: 0,
            experience: 0,
            tickets: 0,
            sticker_sheets: Vec::new(),
            shield: 0,
            mana_pool: vec![],
            restricted_mana_pool: vec![],
            land_mana_triggers: Vec::new(),
            controller: Controller::Ai,
            ai_mode: crate::deck_ai::AiMode::Heuristic,
            monte_carlo: Default::default(),
            danger_thresholds: (4, 4),
            play_aggro: false,
            scry_settings: Default::default(),
            deck_plan: Default::default(),
            registered_key_cards: Default::default(),
            registered_mana_demand: None,
            response_search: Default::default(),
            library: vec![],
            sideboard: vec![],
            dice_results: vec![],
            die_ignore_choosers: Vec::new(),
            attraction_deck: vec![],
            junkyard: vec![],
            revealed_top: None,
            peeked_top: Vec::new(),
            revealed_bottom: Vec::new(),
            hand: vec![],
            graveyard: vec![],
            exile: vec![],
            command_zone: vec![],
            initiative_effect: None,
            dungeons_completed: 0,
            commanders: vec![],
            commander_plan: None,
            commander_damage: vec![],
            pending_commander_returns: vec![],
            battlefield: vec![],
            failed_draw: false,
            life_lost_since_priority: false,
            life_lost_this_turn: 0,
            damage_received_this_turn: 0,
            life_gained_this_turn: 0,
            descended_this_turn: 0,
            nonland_entries_this_turn: 0,
            land_entries_this_turn: 0,
            next_permanent: 0,
            next_graveyard: 0,
            next_exile: 0,
            graveyard_has_watched_deaths: false,
            graveyard_has_entry_returns: false,
            graveyard_has_combat_returns: false,
            phased: Vec::new(),
            has_phasing: false,
            had_draw_trigger: false,
            seen_draw_limit: false,
            seen_draw_replacement: false,
            seen_single_draw_replacement: false,
            seen_life_gain_replacement: false,
            seen_life_change_trigger: false,
            draws_this_turn: 0,
            extra_draws_this_turn: 0,
            discards_this_turn: 0,
            has_anthem_source: false,
            graveyard_anthem_visits: Vec::new(),
            seen_world: false,
            seen_ward: false,
            seen_target_triggers: false,
            seen_room: false,
            seen_sacrifice_tutor: false,
            seen_enchantment_trigger: false,
            seen_phase_sacrifice: false,
            seen_phase_trigger: false,
            seen_attack_counter_doubler: false,
            seen_spell_copy_trigger: false,
            has_combat_token_trigger: false,
            has_discard_batch_trigger: false,
            has_cost_source: false,
            seen_activation_restriction: false,
            seen_battlefield_activation_restriction: false,
            battlefield_activation_blocks: Vec::new(),
            has_cast_restrictions: false,
            seen_equip_permission: false,
            last_equip_turn: None,
            has_granted_exile: false,
            has_alternate_mana: false,
            has_auras: false,
            seen_artifact_equipment_layer: false,
            seen_equipped_subtype: false,
            lattice_colorless: false,
            lattice_mana: false,
            seen_control_aura: false,
            seen_damage_rules: false,
            seen_red_damage_counters: false,
            seen_graveyard_text: false,
            seen_conditional_characteristics: false,
            seen_creature_ability_loss: false,
            creature_layers: Default::default(),
            cannot_gain_life: false,
            damage_withers: false,
            damage_unpreventable: false,
            has_damage_replacement: false,
            damage_replacement_order: Vec::new(),
            damage_graveyard_exile_order: Vec::new(),
            life_gain_replacement_order: Vec::new(),
            life_loss_replacement_order: Vec::new(),
            has_life_gain_triggers: false,
            pending_life_triggers: Vec::new(),
            entry_choices: Default::default(),
            entry_life_choices: Default::default(),
            entry_look_choices: Default::default(),
            entry_reveal_choices: Default::default(),
            entry_sacrifice_choices: Default::default(),
            riot_choices: Default::default(),
            last_power_up_turn: None,
            last_exhaust_turn: None,
            seen_zone_trigger_rule: false,
            seen_graveyard_departure: false,
            seen_source_trigger_rule: false,
            seen_add_chosen_type: false,
            seen_batch_entry_trigger: false,
            seen_departure_experience: false,
            seen_departure_counters: false,
            seen_permanent_graveyard_energy: false,
            seen_owned_graveyard_counter_removal: false,
            seen_artifact_death_recovery: false,
            seen_opposing_death_tokens: false,
            seen_counter_draw: false,
            seen_plus_counter_trigger: false,
            seen_training: false,
            seen_loyalty: false,
            seen_board_abilities: false,
            seen_controlled_board_grant: false,
            seen_state_sacrifice: false,
            seen_donation_rules: false,
            seen_equipment_board_grant: false,
            seen_counter_transfer: false,
            seen_saga: false,
            seen_battle: false,
            seen_transforming: false,
            seen_defined_stats: false,
            seen_graveyard_exiler: false,
            seen_graveyard_recovery: false,
            seen_graveyard_exile_rule: false,
            seen_ability_grant_source: false,
            seen_opposing_creature_grants: false,
            seen_sticker_grant_source: false,
            seen_land_graveyard_trigger: false,
            seen_land_play_trigger: false,
            seen_extra_land_plays: false,
            seen_riot_grant: false,
            seen_blitz_grant: false,
            seen_counter_protection: false,
            cast_counts: Default::default(),
            applicable_spell_costs: Vec::new(),
            named_costs: Vec::new(),
            has_ability_grants: false,
            graveyard_has_cast_triggers: false,
            graveyard_has_land_triggers: false,
            graveyard_has_life_return: false,
            graveyard_trigger_order: Default::default(),
            lands_played_this_turn: 0,
            lands_played_last_own_turn: 0,
            play_from_graveyard: false,
            graveyard_cast_permissions: Vec::new(),
            protected_until_next_turn: false,
            life_frozen_until_next_turn: false,
            life_frozen_by_permanent: false,
            opposing_land_colors: 0,
            controlled_land_mana_types: 0,
            mana_reservations: Vec::new(),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum PaymentPolicy {
    Player,
    HumanEstimate,
    AiBeforeCombat,
    AiOther,
}
impl<'a> Player<'a> {
    fn life_total_frozen(&self) -> bool {
        self.life_frozen_until_next_turn || self.life_frozen_by_permanent
    }
    pub fn can_pay_life(&self, life: i32) -> bool {
        life == 0 || life > 0 && !self.life_total_frozen() && life <= self.life
    }
    fn set_life(&mut self, value: i32) {
        if self.life_total_frozen() || self.cannot_gain_life && value > self.life {
            return;
        }
        if value > self.life && self.has_life_gain_triggers {
            self.pending_life_triggers
                .extend(self.battlefield.iter().filter_map(|b| {
                    let count = b.card.counters_on_life_gain;
                    if count == 0 {
                        return None;
                    }
                    Some(if b.card.targets_life_gain_counters {
                        counters::PendingLifeTrigger::Targeted {
                            source: control::Visit::of(b)?,
                            colors: b.card.colors,
                            count,
                        }
                    } else {
                        counters::PendingLifeTrigger::OnSource(b.id, count)
                    })
                }));
        }
        self.life_lost_since_priority |= value < self.life;
        if value < self.life {
            self.life_lost_this_turn = self
                .life_lost_this_turn
                .saturating_add(self.life.abs_diff(value));
        }
        if value > self.life {
            self.life_gained_this_turn = self
                .life_gained_this_turn
                .saturating_add(self.life.abs_diff(value));
        }
        self.update_life_total(value);
    }
    fn update_life_total(&mut self, value: i32) {
        self.life = value;
        if self.has_anthem_source {
            for body in &mut self.battlefield {
                if body.card.defined_stats == Some(DefinedStats::ControllerLife) {
                    body.defined_stats_values = (self.life, self.life);
                }
                if body.card.shrinks_by_controller_life {
                    body.anthem_bonus.life_penalty = self.life.max(0);
                }
            }
        }
    }
    pub fn put_in_play(&mut self, card: Card<'a>) {
        self.put_in_play_on_turn(card, 1);
    }
    fn put_in_play_on_turn(&mut self, card: Card<'a>, turn: u32) {
        let effects: Vec<_> = self
            .battlefield
            .iter()
            .filter_map(|b| b.card.land_type_effect)
            .collect();
        let entering = card.as_entering(self, &effects, false);
        let count = self.riot_instances(&entering);
        let haste = count > 0
            && self
                .battlefield
                .iter()
                .any(|b| counters::Recipient::Card(&entering, None).prohibited_by(&b.card));
        let counters = counters::Counters::entering(
            [Some(self), None],
            Seat::One,
            &entering,
            counters::EntryOrigin::Hand,
            if haste { 0 } else { count },
            Default::default(),
            0,
        );
        self.enter(card, false, counters, turn);
        if haste {
            self.battlefield.last_mut().unwrap().riot_haste = true;
        }
    }
    fn observe_permanent_abilities(&mut self, card: &Card) {
        self.has_discard_batch_trigger |= !card.discard_batch_tokens.is_empty();
        self.seen_spell_copy_trigger |= card.cast_triggers().any(CastTrigger::observes_copies);
        self.seen_graveyard_text |= card.graveyard_text_discard.is_some();
        self.seen_source_trigger_rule |= !card.source_trigger_rules.is_empty();
        self.seen_add_chosen_type |= card.adds_chosen_creature_type;
        self.seen_equipped_subtype |= card.anthems.iter().any(|a| a.equipped_subtype.is_some());
        self.seen_room |= card.room.is_some();
        self.seen_sacrifice_tutor |= card.sacrifice_tutor.is_some();
        self.seen_enchantment_trigger |= !card.enchantment_triggers.is_empty();
        self.seen_world |= card.has_type("World");
        self.seen_ward |= card.printed_ward.is_some()
            || card.anthems.iter().any(|a| {
                a.keywords.contains(anthem::Grant::WardOne)
                    || a.keywords.contains(anthem::Grant::WardLifeTwo)
            });
        self.seen_target_triggers |= card.target_triggers.is_some();
        self.seen_phase_sacrifice |= !card.phase_sacrifices.is_empty();
        self.seen_phase_trigger |=
            !card.phase_triggers.is_empty() || card.combat_attachment_transfer.is_some();
        self.seen_attack_counter_doubler |= card.attack_counter_doubler.is_some();
        self.seen_creature_ability_loss |= card.creature_ability_loss.is_some();
        self.seen_conditional_characteristics |= card.devotion_creature.is_some()
            || card.controller_turn_form.is_some()
            || card.empty_library_form.is_some();
        self.has_phasing |= card.keywords.phasing;
        self.seen_blitz_grant |= card.grant_blitz_minimum.is_some();
        self.seen_land_graveyard_trigger |= card.on_land_graveyard().is_some();
        self.seen_land_play_trigger |= !card.land_play_triggers.is_empty();
        self.seen_extra_land_plays |= card.extra_land_plays > 0 || card.unlimited_land_plays;
        self.seen_counter_draw |= card.counter_draw_type.is_some();
        self.seen_plus_counter_trigger |= card.plus_counter_trigger.is_some();
        self.seen_ability_grant_source |=
            card.cauldron.grant.is_some() || card.gains_graveyard_abilities;
        self.seen_opposing_creature_grants |= card.gains_opposing_creature_abilities;
        self.seen_sticker_grant_source |= card.sticker_grant.is_some();
        self.seen_graveyard_exile_rule |= card.graveyard_exile_rule.is_some();
        self.seen_graveyard_recovery |= !card.graveyard_recovery.is_empty();
        self.seen_artifact_death_recovery |= card.artifact_death_recovery.is_some();
        self.seen_opposing_death_tokens |= card
            .dies_tokens
            .as_ref()
            .is_some_and(|rule| rule.subject == zone_triggers::DeathTokenSubject::OpposingCreature);
        self.seen_graveyard_exiler |= !card.graveyard_exilers.is_empty();
        self.seen_loyalty |= !card.loyalty_abilities.is_empty();
        self.seen_board_abilities |= !card.board_abilities.is_empty();
        self.seen_controlled_board_grant |= card.controlled_board_grant.is_some();
        self.seen_state_sacrifice |= card.state_sacrifice.is_some();
        self.seen_donation_rules |=
            card.end_step_donation.is_some() || card.draw_owned_opposing_attacker > 0;
        self.seen_equipment_board_grant |= card.equipment_board_ability.is_some();
        self.seen_start_engines |= card.keywords.starts_engines;
        self.seen_counter_transfer |= card
            .board_abilities
            .iter()
            .any(|rule| rule.counter_transfer_margin.is_some());
        self.seen_saga |= !card.chapters.is_empty();
        self.seen_battle |= matches!(card.permanent, Permanent::Siege { .. });
        self.seen_transforming |= card.is_transforming_card();
        self.seen_defined_stats |= card.defined_stats.is_some();
        self.seen_training |= card.keywords.training != 0;
        self.seen_departure_experience |= card.experience_on_nondeath_departure.is_some();
        self.seen_departure_counters |= card.counters_on_other_departure.is_some();
        self.seen_permanent_graveyard_energy |= card.energy_on_permanent_graveyard.is_some();
        self.seen_owned_graveyard_counter_removal |=
            card.remove_counters_on_owned_graveyard.is_some();
        self.seen_batch_entry_trigger |=
            card.artifact_entry_damage || card.counter_on_token_batch || card.has_group_entry();
        self.seen_zone_trigger_rule |= !card.zone_trigger_rules.is_empty();
        self.seen_graveyard_departure |= card.graveyard_departure_counters.is_some();
        self.seen_riot_grant |= card.riot_grant.is_some();
        self.seen_counter_protection |= card.counter_protection.is_some();
        self.has_combat_token_trigger |= card.combat_tokens.is_some()
            || card.typed_attack_tokens.is_some()
            || card.declared_attack_tokens.is_some();
        self.had_draw_trigger |= !card.draw_triggers.is_empty();
        self.seen_draw_limit |= card.draw_limit.is_some();
        self.seen_draw_replacement |= card.draw_replacement.is_some();
        self.seen_single_draw_replacement |= card.single_draw_replacement.is_some();
        self.seen_life_gain_replacement |= card.life_gain_replacement.is_some();
        self.seen_life_change_trigger |= !card.life_change_triggers.is_empty();
        self.has_anthem_source |= !card.anthems.is_empty()
            || card.defined_stats == Some(DefinedStats::ControllerLife)
            || card.shrinks_by_controller_life
            || card.grows_by_graveyard_creatures
            || card.grows_by_equipment
            || card.grows_by_controlled_type.is_some()
            || card.grows_by_controlled_colors
            || !card.presence_pumps.is_empty()
            || card.haste_if_opponent_life_at_most.is_some();
        self.seen_activation_restriction |= card.restrict_named_activations;
        self.seen_battlefield_activation_restriction |=
            card.battlefield_activation_restriction.is_some();
        self.has_cast_restrictions |= card.cast_restrictions.is_some()
            || card.grants_owned_creatures_flash
            || card.grants_spells_flash
            || card.grants_attachment_spells_flash;
        self.seen_equip_permission |=
            card.equip_timing.is_some() || card.first_equip_free.is_some();
        self.has_auras |= card.aura.is_some() || card.sticker_reanimation_aura.is_some();
        self.seen_artifact_equipment_layer |= card.artifacts_become_equipment
            || card.lattice_rules != artifact_attachments::LatticeRules::default();
        self.seen_control_aura |= card.aura.as_deref().is_some_and(|a| a.controls_enchanted);
        self.seen_damage_rules |= card.damage_rules != DamageRules::default();
        self.seen_red_damage_counters |= card.red_damage_counters != 0;
        self.has_damage_replacement |= card.has_damage_replacement();
        self.has_life_gain_triggers |= card.counters_on_life_gain != 0;
        self.has_alternate_mana |= card.free_hand_spells || card.alternate_mana.is_some();
        self.has_cost_source |=
            !card.spell_cost_rules.is_empty() || card.named_costs != Default::default();
        for sticker in card.sticker_abilities() {
            self.seen_ward |= sticker.ward.is_some();
            self.seen_target_triggers |= sticker.heroic.is_some();
            self.seen_phase_trigger |= sticker.phase.is_some();
            self.has_anthem_source |= sticker.anthem.is_some();
            self.seen_batch_entry_trigger |= sticker
                .entry
                .as_deref()
                .is_some_and(|trigger| trigger.group);
        }
    }
    fn enter(
        &mut self,
        mut card: Card<'a>,
        entered_since_untap: bool,
        counters: counters::Counters,
        turn: u32,
    ) {
        card.zone_changes += 1;
        if card.room.is_some() {
            let open = match card.room_view {
                rooms::View::Casting(d) => 1 << (d as u8),
                _ => 0,
            };
            card.set_room_view(rooms::View::Battlefield(open));
        }
        self.observe_permanent_abilities(&card);
        let id = self.next_permanent;
        self.next_permanent += 1;
        card.graveyard_id = None;
        card.exile_id = None;
        card.silver_counters = 0;
        card.void_counters = 0;
        card.exile_cast_by = None;
        card.draw_exile_link = None;
        card.revealed_in_hand = false;
        card.time_counters = 0;
        card.gained_suspend = false;
        let effect_haste = std::mem::take(&mut card.cast_with_suspend_haste);
        card.library_graveyard_action = None;
        card.graveyard_source = None;
        card.exiled_by = None;
        card.exiled_by_visit = None;
        card.x_paid = 0;
        card.phyrexian_life_paid = 0;
        let grants_haste = card.grants_haste;
        let granted_haste = grants_haste || self.battlefield.iter().any(|b| b.card.grants_haste);
        let summoning_sick =
            entered_since_untap && matches!(card.permanent, Permanent::Creature { .. });
        let life_penalty = if card.shrinks_by_controller_life {
            self.life.max(0)
        } else {
            0
        };
        let mut body = InPlay::from_card(id, card, counters);
        body.summoning_sick = summoning_sick;
        body.entered_since_untap = entered_since_untap;
        body.entered_on_turn = turn;
        body.granted_haste = granted_haste;
        body.effect_haste = effect_haste;
        body.anthem_bonus.life_penalty = life_penalty;
        self.battlefield.push(body);
        if grants_haste {
            self.refresh_granted_haste();
        }
    }
    pub fn permanent_colors(&self) -> u8 {
        self.battlefield
            .iter()
            .fold(0, |mask, b| mask | b.card.colors)
            & crate::mana::COLORS
    }
    pub fn mana_filter_output<'b>(
        &self,
        filter: &'b crate::mana::ManaFilter,
    ) -> std::borrow::Cow<'b, crate::mana::ManaOutput> {
        use crate::mana::ManaOutput;
        static NO_MANA: ManaOutput = ManaOutput::Fixed(Vec::new());
        if filter.requires_max_speed && !self.at_max_speed() {
            std::borrow::Cow::Borrowed(&NO_MANA)
        } else {
            filter.output_for(self.battlefield.iter())
        }
    }
    pub(crate) fn effective_mana(&self, card: &Card) -> Option<PermanentMana> {
        if !self.mana_ability_allowed(card) {
            return None;
        }
        self.mana_for_land_drop(card, self.lands_played_this_turn > 0)
            .filter(|ability| self.meets_mana_artifact_requirement(*ability, |_| true))
    }

    fn meets_mana_artifact_requirement(
        &self,
        ability: PermanentMana,
        includes: impl Fn(usize) -> bool,
    ) -> bool {
        let needed = usize::from(ability.required_artifacts);
        needed == 0
            || self
                .battlefield
                .iter()
                .enumerate()
                .filter(|(index, body)| includes(*index) && body.card.has_type("Artifact"))
                .take(needed)
                .count()
                == needed
    }

    fn available_additional_mana<'b>(
        &self,
        card: &'b Card,
    ) -> impl Iterator<Item = PermanentMana> + 'b {
        let required = card
            .additional_mana
            .iter()
            .map(|ability| ability.required_artifacts)
            .max()
            .unwrap_or(0);
        let artifacts = if required == 0 {
            0
        } else {
            self.battlefield
                .iter()
                .filter(|body| body.card.has_type("Artifact"))
                .take(usize::from(required))
                .count()
        };
        card.additional_mana_abilities()
            .filter(move |ability| usize::from(ability.required_artifacts) <= artifacts)
    }
    pub(crate) fn mana_for_land_drop(
        &self,
        card: &Card,
        land_played: bool,
    ) -> Option<PermanentMana> {
        let colors = match card.dynamic_mana {
            None => return card.mana_production(),
            Some(crate::mana::DynamicMana::RevealHandArtifacts) => {
                return Some(self.artifact_reveal_mana(None));
            }
            Some(crate::mana::DynamicMana::ImprintedColors) => self
                .battlefield
                .iter()
                .find(|host| {
                    std::ptr::eq(&host.card, card)
                        || card.game_id.is_some() && host.card.game_id == card.game_id
                })
                .map_or(0, |host| host.imprinted_mana_colors),
            Some(crate::mana::DynamicMana::ControlledLandTypes { required, colors }) => {
                let base = card.mana_production().map_or(0, |a| a.colors);
                base | if self.controls_land_type(required) {
                    colors
                } else {
                    0
                }
            }
            Some(crate::mana::DynamicMana::CommanderIdentity) => self.commander_color_identity(),
            Some(crate::mana::DynamicMana::UrzaLands {
                complete,
                incomplete,
            }) => {
                let assembled = ["Mine", "Power-Plant", "Tower"].into_iter().all(|ty| {
                    self.battlefield
                        .iter()
                        .any(|b| b.card.has_type("Urza's") && b.card.has_type(ty))
                });
                let amount = if assembled { complete } else { incomplete };
                return (amount > 0).then_some(PermanentMana {
                    amount,
                    ..PermanentMana::tap(1 << Color::Colorless as u8)
                });
            }

            Some(crate::mana::DynamicMana::OpposingLandColors) => self.opposing_land_colors,
            Some(crate::mana::DynamicMana::ControlledLandManaTypes) => {
                self.controlled_land_mana_types
            }
            Some(crate::mana::DynamicMana::LandDrop { before, after }) => {
                if land_played {
                    after
                } else {
                    before
                }
            }
        };
        (colors != 0).then_some(PermanentMana::tap(colors))
    }
    pub(crate) fn effective_abilities<'b>(
        &self,
        card: &'b Card,
    ) -> impl Iterator<Item = PermanentMana> + 'b {
        let allowed = self.mana_ability_allowed(card);
        self.effective_mana(card)
            .into_iter()
            .chain(self.available_additional_mana(card))
            .filter(move |_| allowed)
    }
    fn bonus_mana<'p>(&'p self, card: &'p Card, taps: bool) -> impl Iterator<Item = u8> + 'p {
        self.land_mana_triggers
            .iter()
            .filter(move |rule| taps && card.has_type(rule.land.name()))
            .map(|rule| rule.mana)
    }
    fn planned_abilities<'b>(
        &self,
        card: &'b Card,
        excluded: Option<usize>,
    ) -> impl Iterator<Item = PermanentMana> + 'b {
        let allowed = self.mana_ability_allowed(card);
        let primary = if allowed
            && card.dynamic_mana == Some(crate::mana::DynamicMana::RevealHandArtifacts)
        {
            let ability = self.artifact_reveal_mana(excluded);
            (ability.amount != 0).then_some(ability)
        } else {
            self.effective_mana(card).filter(|a| {
                a.needs_activation_plan() || self.bonus_mana(card, a.taps).next().is_some()
            })
        };
        primary
            .into_iter()
            .chain(self.available_additional_mana(card))
            .filter(move |_| allowed)
    }
    fn payment_sources(
        &self,
        convoke: bool,
        improvise: bool,
    ) -> impl Iterator<Item = ManaSource> + '_ {
        self.battlefield
            .iter()
            .enumerate()
            .filter_map(move |(index, b)| {
                let creature = matches!(b.card.permanent, Permanent::Creature { .. });
                let ability = self
                    .effective_mana(&b.card)
                    .filter(|a| {
                        !a.needs_activation_plan()
                            && self.bonus_mana(&b.card, a.taps).next().is_none()
                    })
                    .filter(|a| !a.taps || b.can_pay_tap_cost());
                let convoke = (convoke && creature && !b.tapped).then_some(b.card.colors);
                let improvise = improvise && !b.tapped && b.card.has_type("Artifact");
                if ability.is_none() && convoke.is_none() && !improvise {
                    return None;
                }
                Some(ManaSource {
                    index,
                    mana: ability.map_or(0, |a| {
                        a.colors | if b.card.has_type("Snow") { 64 } else { 0 }
                    }),
                    taps: ability.is_some_and(|a| a.taps),
                    sacrifices: ability.is_some_and(|a| a.sacrifice == SacrificeCost::Source),
                    convoke,
                    improvise,
                })
            })
    }
    fn refresh_granted_haste(&mut self) {
        let granted = self.battlefield.iter().any(|b| b.card.grants_haste);
        for body in &mut self.battlefield {
            body.granted_haste = granted;
        }
    }
    pub(crate) fn deck_cards(&self) -> impl Iterator<Item = &Card<'a>> + Clone {
        self.library
            .iter()
            .chain(&self.hand)
            .chain(&self.graveyard)
            .chain(&self.exile)
            .chain(
                self.command_zone
                    .iter()
                    .filter(|c| c.player_effect.is_none()),
            )
            .chain(self.battlefield_including_phased().map(|b| &b.card))
    }
    fn permits_spell(&self, card: &Card) -> bool {
        card.is_castable_spell()
            && (!card.has_type("Creature")
                || !self
                    .battlefield
                    .iter()
                    .any(|b| b.card.prohibits_own_creature_spells))
    }
    pub(crate) fn mana_sources(&self) -> impl Iterator<Item = ManaSource> + '_ {
        self.payment_sources(false, false)
    }
    /// Query the same payment as a cast without committing lands, creatures, or sacrifices.
    pub fn plan_spell_payment(
        &self,
        card: &Card,
        cost: ManaCost,
        extra: u32,
    ) -> Option<Vec<Payment>> {
        self.spell_payment(
            card,
            cost,
            extra,
            PaymentPolicy::Player,
            &[],
            Default::default(),
        )
        .map(|p| p.actions)
    }
    fn spell_payment(
        &self,
        card: &Card,
        cost: ManaCost,
        extra: u32,
        policy: PaymentPolicy,
        held_blockers: &[usize],
        limits: Restrictions,
    ) -> Option<PaymentPlan> {
        let limits = Restrictions {
            spell: Some(card),
            protected_hand_card: limits
                .protected_hand_card
                .or_else(|| self.hand.iter().position(|c| std::ptr::eq(c, card))),
            ..limits
        };
        if let Some(kind) = card.sacrifice_kind() {
            return self.sacrifice_payment(card, cost, extra, policy, (kind, None), limits);
        }
        let (cost, extra) = self.adjusted_spell_cost(card, cost, extra, limits)?;
        let (cost, extra, delved) = self.apply_delve(card, cost, extra, limits)?;
        if cost.remaining() == 0 && extra == 0 {
            return limits
                .phyrexian_choice
                .is_none_or(|c| *c == ManaCost::ZERO)
                .then(|| PaymentPlan::default().with_delve(delved));
        }
        let held = self
            .hand
            .iter()
            .filter(|c| !std::ptr::eq(*c, card))
            .fold(0, |mask, c| mask | c.colors);
        let prefer_colors = limits.tender.is_none() && card.uses_converge();
        let choose = |units: &[ManaSource], prefer_convoke| {
            let plan = |price, generic| {
                self.plan_sources(
                    price,
                    generic,
                    held,
                    prefer_convoke,
                    units,
                    Restrictions {
                        extra_cards_to_keep: (limits.extra_cards_to_keep
                            + usize::from(card.discard_cost)
                            + limits.spell_mana.extra_discard(card))
                        .saturating_sub(
                            limits.protected_discards.len() - limits.protected_exile_count,
                        ),
                        single_use_outlets: policy == PaymentPolicy::HumanEstimate,
                        respect_reservations: matches!(
                            policy,
                            PaymentPolicy::AiBeforeCombat | PaymentPolicy::AiOther
                        ),
                        max_victim_value: if policy != PaymentPolicy::Player
                            && self.battlefield.iter().any(|b| {
                                b.card
                                    .mana_abilities()
                                    .any(|a| a.sacrifice.chooses_permanent())
                            }) {
                            self.sacrifice_ceiling(crate::state_evaluator::PaymentFor::Spell(card))
                        } else {
                            None
                        },
                        ..limits
                    },
                )
            };
            if prefer_colors {
                converge::prefer_colors(cost, extra, plan)
            } else {
                plan(cost, extra)
            }
            .map(|mut plan| {
                plan.delve_exiles.clone_from(&delved);
                plan
            })
        };
        if card.prohibits_mana_for_cast {
            return choose(&[], true);
        }
        let before_combat_ai = policy == PaymentPolicy::AiBeforeCombat;
        let sources = |convoke| {
            self.payment_sources(convoke, card.improvise)
                .filter_map(|mut s| {
                    let b = &self.battlefield[s.index];
                    if matches!(
                        policy,
                        PaymentPolicy::AiBeforeCombat | PaymentPolicy::AiOther
                    ) {
                        if self.effective_mana(&b.card).is_some()
                            || !b.card.mana_filters.is_empty()
                            || held_blockers.contains(&s.index)
                        {
                            s.convoke = None;
                            s.improvise = false;
                        }
                        if before_combat_ai
                            && matches!(b.card.permanent, Permanent::Creature { .. })
                        {
                            s.improvise = false;
                        }
                    }
                    (s.mana != 0 || s.improvise || s.convoke.is_some()).then_some(s)
                })
        };
        if policy == PaymentPolicy::AiOther && card.convoke {
            return choose(&sources(true).collect::<Vec<_>>(), true);
        }
        let mut regular: Vec<_> = if card.improvise {
            sources(false).collect()
        } else {
            self.mana_sources().collect()
        };
        let paid = choose(&regular, false);
        if paid.is_some() || !card.convoke {
            return paid;
        }
        if before_combat_ai {
            // Forge keeps mana creatures on their normal abilities and reserves attackers until needed.
            if card.cost.x_symbols != 0 {
                return None;
            }
            let mut kept: Vec<_> = sources(true)
                .filter(|s| {
                    s.convoke.is_some()
                        && self
                            .effective_mana(&self.battlefield[s.index].card)
                            .is_none()
                        && self.battlefield[s.index].card.mana_filters.is_empty()
                })
                .collect();
            kept.sort_by_cached_key(|s| {
                let b = &self.battlefield[s.index];
                let can_attack = !b.card.keywords.defender && (!b.summoning_sick || b.has_haste());
                (can_attack, crate::state_evaluator::creature(b))
            });
            for source in kept {
                regular.push(source);
                if let Some(paid) = choose(&regular, false) {
                    return Some(paid);
                }
            }
            return None;
        }
        choose(&sources(true).collect::<Vec<_>>(), false)
    }
    pub(crate) fn protects_opponent(&self) -> bool {
        self.battlefield.iter().any(|b| b.card.opponents_cant_lose)
    }
    fn forbids_win(&self) -> bool {
        self.battlefield.iter().any(|b| b.card.cant_win)
    }
}

#[derive(Debug)]
struct BoardId(u64);
impl Default for BoardId {
    fn default() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}
impl Clone for BoardId {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Clone, Debug)]
pub struct Game<'a> {
    has_activation_discounts: bool,
    search_statistics: Option<crate::monte_carlo::statistics::StatisticsRecorder>,
    players: table::Players<'a>,
    table: Option<table::Table>,
    board_id: BoardId,
    last_card_id: u64,
    undo_enabled: bool,
    undo_marks: u64,
    undo_epoch: u64,
    priority_undo: history::priority::UndoState<'a>,
    rng: crate::duel::Rng,
    pub match_strength: crate::monte_carlo::Strength,
    search_simulation: bool,
    checking_one_play: bool,
    seen_imprinted_mana: bool,
    deferring_payment_triggers: bool,
    observed_damage: Option<Vec<(Target, u32)>>,
    events: events::EventLog,
    land_effects: Vec<LandTypeEffect>,
    activated_ability_grants: Vec<board_ability::AbilityGrant<'a>>,
    characteristic_sources: Vec<card_identity::CardId>,
    applied_anthems: Vec<anthem::Applied>,
    inherited_anthems: Vec<anthem::Applied>,
    last_effect_timestamp: u64,
    land_animation_stamps: land_types::AnimationStamps,
    pub turn: u32,
    starting_player: Seat,
    turns_started: [u32; Seat::MAX],
    turn_control: turn_control::TurnControl,
    animations_until_next_turn: [bool; Seat::MAX],
    activation_history: runaway::History<'a>,
    entry_activation_counts: tokens::EntryActivationCounts<'a>,
    blink_history: blink::History,
    log: Vec<GameLogEntry>,
    pub active: Seat,
    pub phase: Phase,
    pub combat_step: CombatStep,
    extra_combats: u32,
    declared_blocks: Option<std::sync::Arc<[Engagement]>>,
    proposed_blocks: Option<std::sync::Arc<[Engagement]>>,
    block_requirements: Vec<block_requirements::Requirement>,
    pub outcome: Outcome,
    end_reason: Option<GameEndReason>,
    token_pins: std::collections::HashMap<&'a str, &'static str>,
    pending_extra: Vec<(Seat, bool)>,
    normal_next: Seat,
    delayed_loss: bool,
    graveyard_moves: Option<zone_triggers::GraveyardMoves>,
    control: control::Layers,
    end_step_casts: Vec<(Seat, u64, Destination)>,
    end_step_tokens: [Vec<copy_tokens::DelayedTokens>; Seat::MAX],
    turn_damage_restrictions: damage::TurnRestrictions,
    end_step_land_untaps: [Vec<u16>; Seat::MAX],
    end_step_card_returns: [Vec<graveyard_triggers::DelayedReturn>; Seat::MAX],
    delayed_poison: Vec<(control::Visit, Seat, u16)>,
    end_exiles: Vec<(Seat, u64)>,
    loyalty_exiles: Vec<(control::Visit, Seat, u64)>,
    end_graveyard_returns: Vec<(Seat, exile_grant::ExileGroup)>,
    end_sacrifices: Vec<(Seat, u64)>,
    first_draw_in_step_done: [bool; Seat::MAX],
    stack: history::Tracked<stack::Stack<'a>>,
    next_spell: u64,
    spells_cast_this_turn: usize,
    spells_cast_last_turn: [u32; Seat::MAX],
    departure_turn: u32,
    creature_damage_this_turn: Vec<(control::Visit, control::Visit)>,
    battlefield_graveyard_visits: [Vec<u64>; Seat::MAX],
    departed: Vec<zone::Departure<'a>>,
    prefer_death_token_replacement: [bool; Seat::MAX],
    prefer_void_counter_replacement: [bool; Seat::MAX],
    pacts: pact::Pacts<'a>,
    next_upkeep_draws: [usize; Seat::MAX],
    next_upkeep_rebounds: [Vec<u64>; Seat::MAX],
    expire_team_pumps: [bool; Seat::MAX],
    pending_triggers: history::Tracked<[Vec<StackItem<'a>>; Seat::MAX]>,
    dredge_decks: [dredge::DredgePlan; Seat::MAX],
    madness_decks: [std::sync::Arc<madness::MadnessPlan<'a>>; Seat::MAX],
    library_out_decks: [LibraryOutPlan; Seat::MAX],
    doomsday_decks: [bool; Seat::MAX],
}
impl<'a> Game<'a> {
    pub fn new(players: [Player<'a>; 2]) -> Self {
        Self::with_starting_player(players, Seat::One)
    }
    pub fn with_starting_player(players: [Player<'a>; 2], first: Seat) -> Self {
        let mut game = Self::before_first_upkeep(players, first);
        game.upkeep();
        game
    }

    /// Resolve optional battlefield entries from the final kept hands, in each
    /// player's chosen order, before either player gets priority.
    pub fn from_kept_hands(
        players: [Player<'a>; 2],
        first: Seat,
        choices: [Vec<usize>; 2],
    ) -> Result<Self, &'static str> {
        let mut game = Self::before_first_upkeep(players, first);
        game.apply_opening_actions(&choices)?;
        game.upkeep();
        Ok(game)
    }

    fn apply_opening_actions(&mut self, choices: &[Vec<usize>]) -> Result<(), &'static str> {
        for seat in self.turn_order() {
            let hand = &self.player(seat).hand;
            let mut ids = Vec::new();
            for &index in &choices[seat as usize] {
                let id = hand
                    .get(index)
                    .filter(|card| {
                        card.may_begin_on_battlefield || card.opening_counter_fee.is_some()
                    })
                    .and_then(|card| card.game_id)
                    .ok_or("invalid opening hand action")?;
                if ids.contains(&id) {
                    return Err("duplicate opening hand action");
                }
                ids.push(id);
            }
            for id in ids {
                let Some(index) = self
                    .player(seat)
                    .hand
                    .iter()
                    .position(|c| c.game_id == Some(id))
                else {
                    continue;
                };
                let card = &self.player(seat).hand[index];
                if let Some(fee) = card.opening_counter_fee {
                    let (name, edition) = (card.name, card.edition);
                    self.log_reveal(GameLogEntry::Revealed {
                        player: seat,
                        name: name.to_owned(),
                    });
                    let opponents: Vec<_> = self.opponents(seat).collect();
                    for opponent in opponents {
                        self.add_source_effect(
                            opponent,
                            player_effect::PlayerEffect::CounterFirstSpell(fee),
                            Some((name, id)),
                            edition,
                        );
                    }
                } else if self.can_enter_attached(seat, card) {
                    let card = self.player_mut(seat).hand.remove(index);
                    self.enter_permanents(seat, card, false, 1, counters::EntryOrigin::Hand);
                }
            }
        }
        Ok(())
    }

    /// Initialize card identities and continuous types before any state-based actions or upkeep triggers.
    pub fn before_first_upkeep(players: [Player<'a>; 2], first: Seat) -> Self {
        assert!(
            matches!(first, Seat::One | Seat::Two),
            "invalid starting seat in a duel"
        );
        Self::setup_players(table::Players::Duel(players), first, None)
    }

    fn setup_players(
        mut players: table::Players<'a>,
        first: Seat,
        table: Option<table::Table>,
    ) -> Self {
        for p in &mut players {
            if p.deck_plan == crate::deck_plan::DeckPlan::default() {
                let plan = crate::deck_plan::DeckPlan::read(
                    p.deck_cards(),
                    crate::deck_plan::Setting::Auto,
                );
                p.deck_plan = plan;
            }
        }
        let dredge_decks = std::array::from_fn(|i| {
            players.get(i).map_or_else(Default::default, |p| {
                dredge::detect_game_deck(p.deck_cards(), p.deck_plan.dredge)
            })
        });
        let library_out_decks = std::array::from_fn(|i| {
            players
                .get(i)
                .map_or_else(Default::default, |p| LibraryOutPlan::detect(p.deck_cards()))
        });
        let normal_next = Seat::ALL[(first as usize + 1) % players.len()];
        let mut game = Self {
            has_activation_discounts: false,
            madness_decks: std::array::from_fn(|i| {
                players.get(i).map_or_else(Default::default, |p| {
                    std::sync::Arc::new(madness::MadnessPlan::from_cards(p.deck_cards()))
                })
            }),
            dredge_decks,
            library_out_decks,
            doomsday_decks: std::array::from_fn(|i| {
                players.get(i).is_some_and(doomsday::is_doomsday_deck)
            }),
            players,
            table,
            board_id: BoardId::default(),
            last_card_id: 0,
            undo_enabled: true,
            undo_marks: 0,
            undo_epoch: 0,
            priority_undo: Default::default(),
            rng: crate::duel::Rng::new(0),
            match_strength: Default::default(),
            search_simulation: false,
            checking_one_play: false,
            seen_imprinted_mana: false,
            deferring_payment_triggers: false,
            observed_damage: None,
            events: Default::default(),
            land_effects: Vec::new(),
            characteristic_sources: Vec::new(),
            applied_anthems: Vec::new(),
            inherited_anthems: Vec::new(),
            last_effect_timestamp: 0,
            land_animation_stamps: Default::default(),
            turn: 1,
            starting_player: first,
            turns_started: [0; Seat::MAX],
            turn_control: Default::default(),
            animations_until_next_turn: [false; Seat::MAX],
            log: Vec::new(),
            active: first,
            phase: Phase::Upkeep,
            search_statistics: None,
            combat_step: CombatStep::Begin,
            extra_combats: 0,
            declared_blocks: None,
            proposed_blocks: None,
            block_requirements: Vec::new(),
            outcome: Outcome::InProgress,
            end_reason: None,
            normal_next,
            activation_history: Default::default(),
            entry_activation_counts: Default::default(),
            blink_history: Default::default(),
            token_pins: Default::default(),
            pending_extra: vec![],
            delayed_loss: false,
            graveyard_moves: None,
            control: Default::default(),
            end_step_casts: Vec::new(),
            end_step_tokens: Default::default(),
            activated_ability_grants: Vec::new(),
            turn_damage_restrictions: Default::default(),
            end_step_land_untaps: Default::default(),
            end_step_card_returns: Default::default(),
            delayed_poison: Vec::new(),
            end_exiles: Vec::new(),
            loyalty_exiles: Vec::new(),
            end_graveyard_returns: Vec::new(),
            end_sacrifices: Vec::new(),
            first_draw_in_step_done: [false; Seat::MAX],
            stack: Default::default(),
            next_spell: 0,
            spells_cast_this_turn: 0,
            spells_cast_last_turn: [0; Seat::MAX],
            departure_turn: 1,
            creature_damage_this_turn: Vec::new(),
            battlefield_graveyard_visits: Default::default(),
            departed: Vec::new(),
            prefer_death_token_replacement: [false; Seat::MAX],
            prefer_void_counter_replacement: [false; Seat::MAX],
            pacts: Default::default(),
            pending_triggers: Default::default(),
            next_upkeep_draws: [0; Seat::MAX],
            next_upkeep_rebounds: Default::default(),
            expire_team_pumps: [false; Seat::MAX],
        };
        if game.is_two_headed_giant() {
            game.normal_next = game.next_regular_player(first).expect("seated opponents");
        }
        for seat in game.turn_players() {
            game.turns_started[seat as usize] = 1;
        }
        for p in &mut game.players {
            for card in &mut p.exile {
                card.exile_id = Some(p.next_exile);
                p.next_exile += 1;
            }
            for card in &mut p.graveyard {
                p.graveyard_has_watched_deaths |= card.watches_deaths_from_graveyard();
                p.graveyard_has_entry_returns |= card.watches_entries_from_graveyard();
                p.graveyard_has_combat_returns |= card.combat_graveyard_return.is_some();
                p.graveyard_has_cast_triggers |= card.returns_on_cast_from_outside_hand;
                p.graveyard_has_land_triggers |= card.returns_on_land_entry;
                p.graveyard_has_life_return |= card.graveyard_life_return.is_some();
                card.graveyard_id = Some(p.next_graveyard);
                p.has_anthem_source |= card.record_graveyard_anthem(
                    p.next_graveyard,
                    &mut p.graveyard_anthem_visits,
                    &mut game.last_effect_timestamp,
                );
                p.next_graveyard += 1;
            }
        }
        for &seat in game.seats() {
            if game
                .player(seat)
                .battlefield
                .iter()
                .any(|b| b.card.entry_choice.is_some())
            {
                for i in 0..game.player(seat).battlefield.len() {
                    if let Some(kind) =
                        game.entry_choice_kind(seat, &game.player(seat).battlefield[i].card)
                    {
                        game.look_before_naming(seat, Some(kind));
                        let choice = game.default_entry_choice(
                            seat,
                            kind,
                            &game.player(seat).battlefield[i].card,
                        );
                        game.player_mut(seat).battlefield[i].set_entry_choice(Some(choice));
                    }
                }
            }
        }
        game.assign_initial_card_ids();
        game.refresh_land_mana_triggers();
        game.refresh_graveyard_text();
        game.refresh_chosen_creature_types();
        game.refresh_conditional_characteristics();
        game.refresh_land_types();
        game.refresh_creature_ability_loss();
        game.refresh_room_types();
        game.refresh_artifact_layers();
        game.start_engines();
        if game.players.iter().any(|p| p.seen_opposing_creature_grants) {
            game.refresh_granted_abilities();
        }
        game.refresh_reflected_mana();
        game.update_spell_costs();
        game.refresh_activation_costs();
        game.refresh_activation_restrictions();
        game.refresh_target_sources();
        game
    }
    fn refresh_reflected_mana(&mut self) {
        use crate::mana::DynamicMana;
        let reflects = self.player_slots().map(|player| {
            player.is_some_and(|p| {
                p.battlefield.iter().any(|b| {
                    b.card.is_land() && b.card.dynamic_mana == Some(DynamicMana::OpposingLandColors)
                })
            })
        });
        let direct = self.player_slots().map(|player| {
            let Some(p) = player else { return 0 };
            p.battlefield
                .iter()
                .filter(|b| {
                    b.card.is_land()
                        && !matches!(
                            b.card.dynamic_mana,
                            Some(
                                DynamicMana::OpposingLandColors
                                    | DynamicMana::ControlledLandManaTypes
                            )
                        )
                })
                .fold(0, |colors, b| {
                    colors
                        | p.mana_for_land_drop(&b.card, p.lands_played_this_turn > 0)
                            .into_iter()
                            .chain(b.card.additional_mana_abilities())
                            .fold(0, |m, a| m | a.colors)
                        | match b.card.dynamic_mana {
                            Some(DynamicMana::ControlledLandTypes { colors, .. }) => colors,
                            _ => 0,
                        }
                        | b.card
                            .mana_filters
                            .iter()
                            .fold(0, |m, f| m | p.mana_filter_output(f).colors())
                })
        });
        // With two opponents reflecting one another, only independently produced colors seed the cycle.
        let opposing_colors = |seat: Seat, colors: [u8; Seat::MAX]| {
            self.seats()
                .iter()
                .copied()
                .filter(|&other| !self.allied(seat, other))
                .fold(0, |all, other| all | colors[other as usize])
                & crate::mana::COLORS
        };
        let produced = Seat::ALL.map(|seat| {
            direct[seat as usize]
                | if reflects[seat as usize] {
                    opposing_colors(seat, direct)
                } else {
                    0
                }
        });
        let opposed = Seat::ALL.map(|seat| opposing_colors(seat, produced));
        for (seat, player) in self.players.iter_mut().enumerate() {
            player.controlled_land_mana_types = produced[seat];
            player.opposing_land_colors = opposed[seat];
        }
    }
    pub fn sample_hidden_for(&self, seat: Seat, seed: u64) -> Self {
        let mut rng = crate::duel::Rng::new(seed);
        let mut copy = self.sample_hidden(seat, |cards| rng.shuffle(cards));
        copy.set_random_seed(rng.next());
        copy
    }
    pub fn is_search_simulation(&self) -> bool {
        self.search_simulation
    }
    /// Stand-ins for human players use the full search in ordinary simulations.
    /// Rollouts use heuristic controllers for both seats, including a copied AI opponent.
    pub fn simulation_copy(&self, kind: SimulationKind, copy_stack: bool) -> Self {
        use crate::deck_ai::AiMode;
        let mut copy = self.clone();
        // Forge's activation counters are keyed by the game instance.
        copy.activation_history = runaway::History::default();
        copy.activation_history.simulation = true;
        copy.search_statistics = None;
        copy.events.observed = None;
        copy.match_strength = Default::default();
        if !copy_stack {
            copy.stack = Default::default();
        }
        for p in &mut copy.players {
            p.restore_simulation_faces();
            p.response_search.1 = Default::default();
            if p.controller == Controller::Human {
                p.controller = Controller::Ai;
                p.ai_mode = AiMode::FullSimulation;
            }
            if kind == SimulationKind::Rollout {
                p.ai_mode = AiMode::Heuristic;
                p.monte_carlo.set_enabled_override(Some(false));
                p.response_search = Default::default();
            }
        }
        copy.search_simulation |= kind == SimulationKind::Rollout;
        copy.copy_departure_states();
        copy.retain_unmapped_anthem_effects();
        copy.check_state_effects();
        copy
    }
    /// Sample unknown zones on an independent game while preserving both hand sizes.
    pub(crate) fn sample_hidden(
        &self,
        seat: Seat,
        mut shuffle: impl FnMut(&mut [Card<'a>]),
    ) -> Self {
        let mut copy = self.simulation_copy(SimulationKind::Rollout, true);
        let own = copy.player_mut(seat);
        let unknown = own.library.len() - own.known_top_count();
        let bottom = own.public_library_bottom().len().min(unknown);
        shuffle(&mut own.library[bottom..unknown]);
        let opponent = seat.opponent();
        let visible_hand = copy.can_view_hand(seat, opponent);
        let opp = copy.player(opponent);
        let revealed: Vec<_> = opp
            .hand
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                (visible_hand
                    || c.revealed_in_hand
                    || c.seen_in_hand_by.is_some_and(|(viewer, _)| viewer == seat)
                    || c.forecast_revealed
                    || copy.ninjutsu_revealed(opponent, c))
                .then_some(i)
            })
            .collect();
        let opp = copy.player_mut(opponent);
        let bottom = opp.public_library_bottom().len();
        let top = if opp.public_library_top().is_some() {
            opp.library.pop()
        } else {
            None
        };
        let n = opp.library.len();
        let mut known = Vec::with_capacity(revealed.len());
        for &i in revealed.iter().rev() {
            known.push((i, opp.hand.remove(i)));
        }
        opp.library.append(&mut opp.hand);
        shuffle(&mut opp.library[bottom.min(n)..]);
        opp.hand = opp.library.split_off(n);
        opp.library.extend(top);
        for (i, card) in known.into_iter().rev() {
            opp.hand.insert(i, card);
        }
        for player in &mut copy.players {
            if player.attraction_deck.len() > 1 {
                shuffle(&mut player.attraction_deck);
            }
        }
        copy
    }
    pub(crate) fn search_seed(&self) -> u64 {
        self.rng.state ^ (u64::from(self.turn) << 32) ^ self.next_spell
    }
    pub fn set_random_seed(&mut self, seed: u64) {
        self.rng.state = seed;
    }
    pub fn player(&self, seat: Seat) -> &Player<'a> {
        &self.players[seat as usize]
    }
    pub fn set_rollout_override(&mut self, seat: Seat, enabled: Option<bool>) {
        self.player_mut(seat)
            .monte_carlo
            .set_enabled_override(enabled);
    }
    pub fn observe_searches(&mut self) -> crate::monte_carlo::statistics::StatisticsRecorder {
        self.search_statistics
            .get_or_insert_with(Default::default)
            .clone()
    }
    /// Record this game's searches in a collector that can span multiple games.
    pub fn record_searches_into(
        &mut self,
        recorder: &crate::monte_carlo::statistics::StatisticsRecorder,
    ) {
        self.search_statistics = Some(recorder.clone());
        self.note_search_stats(|s| {
            for &seat in self.seats() {
                s.note_deck_plan(&self.player(seat).deck_plan);
            }
        });
    }
    pub(crate) fn note_search_stats(
        &self,
        update: impl FnMut(&mut crate::monte_carlo::statistics::Statistics),
    ) {
        if !self.is_search_simulation() {
            crate::monte_carlo::statistics::update(self.search_statistics.as_ref(), update);
        }
    }
    pub(crate) fn record_rollouts(
        &mut self,
        seat: Seat,
        outcome: crate::monte_carlo::DecisionOutcome,
        elapsed: std::time::Duration,
        decision: crate::monte_carlo::statistics::Decision,
        target_variants: usize,
    ) {
        let turn = self.turn;
        let brain = &mut self.player_mut(seat).monte_carlo;
        brain.variants = brain.variants.saturating_add(target_variants as u64);
        brain.samples = brain.samples.saturating_add(decision.rollouts as u64);
        brain.record(turn, outcome, elapsed);
        self.note_search_stats(|s| {
            s.record(decision, elapsed);
            s.note_target_variants(target_variants);
        });
    }
    pub(crate) fn note_unsimulatable(&self, card: &str) {
        self.note_search_stats(|s| s.note_unsimulatable(card));
    }
    pub(crate) fn record_search_failure(
        &mut self,
        seat: Seat,
        elapsed: std::time::Duration,
        message: &str,
    ) {
        self.note_search_stats(|s| s.note_failure(message));
        self.record_rollouts(
            seat,
            crate::monte_carlo::DecisionOutcome::Error,
            elapsed,
            crate::monte_carlo::statistics::Decision {
                reason: "error",
                decided_by_rollouts: false,
                rollouts: 0,
                pruned: 0,
            },
            0,
        );
    }
    pub fn record_search(
        &mut self,
        seat: Seat,
        outcome: crate::monte_carlo::DecisionOutcome,
        elapsed: std::time::Duration,
    ) {
        use crate::monte_carlo::DecisionOutcome::*;
        let reason = match outcome {
            Completed => "kept-heuristic",
            Deadline => "deadline",
            TooSlow => "too-slow",
            NoTime => "no-time",
            Error => return self.record_search_failure(seat, elapsed, "error"),
        };
        self.record_rollouts(
            seat,
            outcome,
            elapsed,
            crate::monte_carlo::statistics::Decision {
                reason,
                decided_by_rollouts: false,
                rollouts: 0,
                pruned: 0,
            },
            0,
        );
    }
    pub(crate) fn player_mut(&mut self, seat: Seat) -> &mut Player<'a> {
        &mut self.players[seat as usize]
    }
    fn refresh_copy_bonuses(&mut self) {
        if !self
            .players
            .iter()
            .any(|p| p.battlefield.iter().any(|b| b.card.copy_bonus.is_some()))
        {
            return;
        }
        let mut counts = std::collections::HashMap::new();
        for (seat, p) in self.players.iter().enumerate() {
            for b in &p.battlefield {
                if b.power_toughness().is_some() {
                    counts.entry(b.card.name).or_insert([0usize; Seat::MAX])[seat] += 1;
                }
            }
        }
        for (seat, p) in self.players.iter_mut().enumerate() {
            for b in &mut p.battlefield {
                if let Some(scope) = b.card.copy_bonus {
                    let totals = counts.get(b.card.name).copied().unwrap_or_default();
                    let count = match scope {
                        CopyBonus::Controlled => totals[seat],
                        CopyBonus::Battlefield => totals.iter().sum(),
                    };
                    b.copies = count.saturating_sub(1).try_into().unwrap_or(u16::MAX);
                }
            }
        }
    }
    pub(crate) fn loss_prevented(&self, seat: Seat) -> bool {
        std::iter::once(seat)
            .chain(self.shared_partner(seat))
            .any(|member| {
                self.player(member)
                    .battlefield
                    .iter()
                    .any(|b| b.card.cant_lose)
            })
            || self
                .opponents(seat)
                .any(|other| self.player(other).protects_opponent())
    }
    pub(crate) fn win_prevented(&self, seat: Seat) -> bool {
        self.player(seat).forbids_win()
            || self
                .shared_partner(seat)
                .is_some_and(|member| self.player(member).forbids_win())
            || self.opponents(seat).any(|other| {
                self.player(other)
                    .battlefield
                    .iter()
                    .any(|b| b.card.opponents_cant_win)
            })
    }
    /// Perform state-based actions and put waiting triggers on the stack after a standalone effect resolves.
    pub fn check_state_effects(&mut self) {
        self.check_losses();
    }
    // Permanents gaining world together share a timestamp. A tie for newest keeps none.
    fn refresh_world_timestamps(&mut self) -> u64 {
        if !self.players.iter().any(|p| p.seen_world) {
            return 0;
        }
        let next = self.last_effect_timestamp + 1;
        let mut newest = 0;
        let mut tied = false;
        for b in self.players.iter_mut().flat_map(|p| &mut p.battlefield) {
            if !b.card.has_type("World") {
                b.world_since = 0;
                continue;
            }
            if b.world_since == 0 {
                b.world_since = next;
            }
            if b.world_since > newest {
                newest = b.world_since;
                tied = false;
            } else if b.world_since == newest {
                tied = true;
            }
        }
        if newest == next {
            self.last_effect_timestamp = next;
        }
        if tied { 0 } else { newest }
    }
    fn refresh_characteristics(&mut self) {
        self.refresh_control();
        self.refresh_imprinted_mana();
        self.refresh_graveyard_text();
        self.refresh_chosen_creature_types();
        self.refresh_conditional_characteristics();
        self.refresh_creature_ability_loss();
        self.refresh_room_types();
        self.refresh_artifact_layers();
        self.refresh_damage_rules();
        self.refresh_stations();
        self.refresh_equipped_subtypes();
        self.refresh_granted_abilities();
        self.refresh_copy_bonuses();
        self.refresh_defined_stats();
        self.update_designations();
        self.update_spell_costs();
        self.refresh_anthems();
        self.refresh_activation_restrictions();
        self.refresh_target_sources();
    }

    fn settle_battlefield(&mut self) {
        loop {
            self.refresh_characteristics();
            self.start_engines();
            let mut changed = self.check_auras();
            let ignore_legends = self
                .players
                .iter()
                .any(|p| p.battlefield.iter().any(|b| b.card.ignore_legend_rule));
            self.refresh_equipment();
            let newest_world = self.refresh_world_timestamps();
            let mut deaths = Vec::new();
            for &seat in self.seats() {
                let conflicting = if ignore_legends {
                    Vec::new()
                } else {
                    self.player(seat).legend_rule_conflicts()
                };
                let sagas = self.completed_sagas(seat);
                self.refresh_battle_protectors(seat);
                let battles = self.battles_to_graveyard(seat);
                self.players[seat as usize].battlefield.retain_mut(|b| {
                    let duplicate = conflicting.contains(&b.id);
                    let dead = b.power_toughness().is_some_and(|(_, toughness)| {
                        toughness == 0
                            || (b.damage >= u32::from(toughness) || b.lethal_touch)
                                && b.destroy_after_replacements(true, &mut self.events)
                    });
                    let no_loyalty = b.loyalty_counters == 0 && b.is_planeswalker();
                    let old_world = b.world_since != 0 && b.world_since != newest_world;
                    if duplicate
                        || old_world
                        || dead
                        || no_loyalty
                        || sagas.contains(&b.id)
                        || battles.contains(&b.id)
                    {
                        deaths.push((seat, b.clone()));
                        false
                    } else {
                        let cancel = b.plus_one_counters.min(b.minus_one_counters);
                        b.plus_one_counters -= cancel;
                        b.minus_one_counters -= cancel;
                        true
                    }
                });
            }
            changed |= !deaths.is_empty();
            self.leave_together(deaths, Destination::Graveyard);
            if !changed {
                self.refresh_activation_costs();
                break;
            }
        }
    }

    fn check_losses(&mut self) {
        for p in &mut self.players {
            if !p.revealed_bottom.is_empty() {
                p.revealed_bottom.truncate(p.public_library_bottom().len());
            }
            if p.revealed_top.is_some() && p.public_library_top().is_none() {
                p.revealed_top = None;
            }
            if !p.peeked_top.is_empty() {
                let unknown = p.peeked_top.len() - p.private_top_count();
                p.peeked_top.drain(..unknown);
            }
        }
        if self.outcome != Outcome::InProgress {
            return;
        }
        self.collect_activation_copy_triggers();
        self.settle_battlefield();
        self.complete_finished_dungeons();
        for p in &mut self.players {
            p.resolve_commander_returns();
        }
        self.expire_exile_effects();
        self.queue_zero_ice();
        self.queue_state_sacrifices();
        self.stack_pending_triggers();
        if self.stack.mandatory_draw {
            self.outcome = Outcome::Draw;
            return;
        }
        if self.stack.is_empty() && !self.stack.has_priority_triggers() {
            self.clear_trigger_repeats();
        }
        let poison_limit = if self.is_two_headed_giant() { 15 } else { 10 };
        let losses = self.seats().iter().copied().map(|seat| {
            let p = self.player(seat);
            (p.life <= 0
                || p.poison >= poison_limit
                || p.failed_draw
                || p.commander_damage.iter().any(|(_, n)| *n >= 21))
                && !self.loss_prevented(seat)
        });
        let mut table_losses = [false; Seat::MAX];
        for (index, lost) in losses.enumerate() {
            table_losses[index] = lost;
        }
        for p in &mut self.players {
            p.failed_draw = false;
        }
        if self.apply_game_losses(table_losses) && self.outcome == Outcome::InProgress {
            self.check_losses();
        }
    }

    fn apply_game_losses(&mut self, losses: [bool; Seat::MAX]) -> bool {
        if self.outcome != Outcome::InProgress {
            return false;
        }
        if self.table.is_some() {
            self.set_table_losses(losses)
        } else {
            self.outcome = match (losses[0], losses[1]) {
                (true, true) => Outcome::Draw,
                (true, false) => Outcome::Win(Seat::Two),
                (false, true) => Outcome::Win(Seat::One),
                _ => Outcome::InProgress,
            };
            self.outcome != Outcome::InProgress
        }
    }
    /// Set a life total and apply state-based actions before the next priority decision.
    pub fn set_life_total(&mut self, seat: Seat, life: i32) {
        self.set_life_from(seat, life, None);
        self.check_losses();
    }
    fn set_life_from(&mut self, seat: Seat, life: i32, ability_controller: Option<Seat>) {
        if let Some(draw) = self.set_life_with_deferred_draw(seat, life, ability_controller, false)
        {
            self.draw_many(seat, draw);
        }
    }
    fn set_life_with_deferred_draw(
        &mut self,
        seat: Seat,
        life: i32,
        ability_controller: Option<Seat>,
        damage: bool,
    ) -> Option<usize> {
        let player = self.player(seat);
        let previous = player.life;
        let delta = if life > previous {
            if player.life_total_frozen() || player.cannot_gain_life {
                return None;
            }
            match self.replace_life_gain(
                seat,
                i64::from(life) - i64::from(previous),
                ability_controller,
            ) {
                life_gain::Result::Life(amount) => amount,
                life_gain::Result::Draw(count) => return Some(count),
            }
        } else {
            i64::from(life) - i64::from(previous)
        };
        let delta = if delta < 0 {
            -self.replace_life_loss(seat, -delta, damage)
        } else {
            delta
        };
        if delta == 0 {
            return None;
        }
        let life = i64::from(previous)
            .saturating_add(delta)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let player = self.player_mut(seat);
        let first_gain = player.life_gained_this_turn == 0;
        let first_loss = player.life_lost_this_turn == 0;
        player.set_life(life);
        let changed = i64::from(player.life) - i64::from(previous);
        if let Some(partner) = self.shared_partner(seat) {
            let shared = self.player(seat).life;
            self.player_mut(partner).update_life_total(shared);
        }
        if changed > 0 {
            self.queue_graveyard_life_returns(seat, first_gain);
        } else if changed < 0 {
            self.queue_speed_for_life_loss(seat);
        }
        self.queue_life_change_triggers(
            seat,
            changed,
            if changed > 0 { first_gain } else { first_loss },
        );
        None
    }
    fn change_life(&mut self, seat: Seat, delta: i32) {
        self.set_life_from(seat, self.player(seat).life.saturating_add(delta), None);
    }

    fn lose_life_from_damage(&mut self, seat: Seat, amount: u16) {
        let life = self.player(seat).life.saturating_sub(i32::from(amount));
        let _ = self.set_life_with_deferred_draw(seat, life, None, true);
    }

    fn lose_half_life(&mut self, seat: Seat, round_up: bool) {
        if self.player_result(seat) == Some(PlayerResult::Playing) {
            let life = self.player(seat).life.max(0);
            self.change_life(seat, -(life / 2 + i32::from(round_up && life % 2 != 0)));
        }
    }

    fn change_life_from_ability(&mut self, seat: Seat, delta: i32, controller: Seat) {
        self.set_life_from(
            seat,
            self.player(seat).life.saturating_add(delta),
            Some(controller),
        );
    }

    fn change_opponents_life(&mut self, seat: Seat, delta: i32) {
        for opponent in self.seat_order_from(seat).skip(1) {
            if !self.allied(seat, opponent)
                && self.player_result(opponent) == Some(PlayerResult::Playing)
            {
                self.change_life_from_ability(opponent, delta, seat);
            }
        }
    }
    pub fn concede(&mut self, seat: Seat) {
        if self.outcome == Outcome::InProgress
            && self.player_result(seat) == Some(PlayerResult::Playing)
        {
            if self.table.is_some() {
                let mut losses = [false; Seat::MAX];
                losses[seat as usize] = true;
                self.set_table_losses(losses);
                self.check_losses();
                self.place_priority_triggers();
            } else {
                self.outcome = Outcome::Win(seat.opponent());
            }
            self.record_event(GameEvent::PlayerConceded(seat));
        }
    }
    fn upkeep(&mut self) {
        self.phase = Phase::Upkeep;
        self.queue_phase_melds();
        for seat in self.turn_players() {
            for debt in self.pacts.due[seat as usize].drain(..) {
                self.stack.trigger(seat, StackItem::PactPayment(seat, debt));
            }
        }
        self.check_losses();
        if self.outcome == Outcome::InProgress {
            if let Some(holder) = self.initiative().filter(|&seat| self.is_player_turn(seat)) {
                self.queue_undercity_venture(holder);
            }
            for seat in self.turn_players() {
                self.queue_controller_upkeep(seat);
                self.queue_upkeep_graveyard_returns(seat);
                self.queue_opposing_upkeep(seat);
                self.queue_upkeep_copy_triggers(seat);
                self.queue_oaths(seat);
                self.queue_rebounds(seat);
            }
            for seat in self.turn_order() {
                let triggers = self.players[seat as usize]
                    .battlefield
                    .iter()
                    .filter_map(|b| {
                        b.card
                            .werewolf_upkeep
                            .filter(|condition| condition.matches(self.spells_cast_last_turn))?;
                        Some(StackItem::Transform(
                            control::Visit::of(b)?,
                            b.transforms,
                            None,
                        ))
                    });
                self.pending_triggers[seat as usize].extend(triggers);
                self.queue_phase_sacrifices(seat);
                for _ in 0..std::mem::take(&mut self.next_upkeep_draws[seat as usize]) {
                    self.pending_triggers[seat as usize].push(StackItem::Draw(seat, 1));
                }
            }
            self.queue_phase_triggers();
            self.stack_pending_triggers();
        }
    }
    fn queue_controller_upkeep(&mut self, seat: Seat) {
        let p = &self.players[seat as usize];
        self.stack.triggers(
            seat,
            p.battlefield.iter().filter_map(|b| {
                Some(StackItem::UpkeepLifeTutor(
                    seat,
                    b.card.name,
                    b.card.upkeep_life_tutor?,
                ))
            }),
        );
        self.stack.triggers(
            seat,
            p.battlefield.iter().filter_map(|b| {
                Some(StackItem::ControllerLifeTrigger(
                    seat,
                    b.card.upkeep_life_change?,
                ))
            }),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.upkeep_sacrifice_land)
                .map(|b| StackItem::SacrificeUnlessLand(seat, b.id)),
        );
        self.stack.triggers(
            seat,
            p.battlefield.iter().filter_map(|b| {
                let rule = b.card.upkeep_tokens?;
                Some(rule.trigger(seat, b.card.edition))
            }),
        );
        if let Some(target) = self.heist_target(seat) {
            self.stack.triggers(
                seat,
                p.battlefield
                    .iter()
                    .filter(|b| b.card.heist_at_upkeep)
                    .map(|b| StackItem::Heist(heist::Heist::new(seat, target, b))),
            );
        }
        self.stack.triggers(
            seat,
            p.battlefield.iter().filter_map(|b| {
                Some(StackItem::CumulativeUpkeep(
                    seat,
                    control::Visit::of(b)?,
                    b.card.cumulative_upkeep.clone()?,
                ))
            }),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.fading.is_some())
                .map(|b| {
                    StackItem::Fade(depths::PermanentRef {
                        controller: seat,
                        id: b.id,
                    })
                }),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.charge_at_upkeep)
                .map(|b| StackItem::UpkeepCharge(seat, b.id)),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.storage_upkeep && b.tapped)
                .filter_map(control::Visit::of)
                .map(StackItem::UpkeepStorage),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.time_at_upkeep)
                .map(|b| StackItem::UpkeepTime(seat, b.id)),
        );
        self.stack.triggers(
            seat,
            p.exile
                .iter()
                .filter(|c| c.is_suspended())
                .filter_map(|c| c.exile_id)
                .map(|id| StackItem::SuspendUpkeep(seat, id)),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.ring.burden_upkeep)
                .map(|b| {
                    StackItem::Burden(ring::Burden {
                        source: depths::PermanentRef {
                            controller: seat,
                            id: b.id,
                        },
                        last_count: b.burden_counters,
                        draw: false,
                    })
                }),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.reveal_upkeep)
                .map(|_| StackItem::RevealTopForLife(seat)),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.peek_transform)
                .filter_map(|b| {
                    Some(StackItem::PeekTransform(
                        seat,
                        control::Visit::of(b)?,
                        b.transforms,
                    ))
                }),
        );
        let life = p.life;
        self.stack.triggers(
            seat,
            p.battlefield.iter().filter_map(|b| {
                b.card
                    .controller_upkeep_draw
                    .map(|n| StackItem::Draw(seat, n))
            }),
        );
        self.stack.triggers(
            seat,
            p.battlefield
                .iter()
                .filter(|b| b.card.permanent == Permanent::WinAtUpkeepAtLife(life))
                .map(|_| StackItem::WinAtLife(seat, life)),
        );
    }

    fn queue_opposing_upkeep(&mut self, seat: Seat) {
        for other in self.seat_order_from(seat).skip(1) {
            if self.allied(seat, other) {
                continue;
            }
            let emblems = self
                .player(other)
                .command_zone
                .iter()
                .filter(|c| {
                    matches!(
                        c.player_effect,
                        Some(player_effect::PlayerEffect::Emblem {
                            trigger: Some(player_effect::EmblemTrigger::OpponentUpkeepSacrifice),
                            ..
                        })
                    )
                })
                .count();
            self.pending_triggers[other as usize].extend(std::iter::repeat_n(
                StackItem::SacrificeCreature(seat),
                emblems,
            ));
        }
    }

    fn empty_mana_pools(&mut self) {
        for p in &mut self.players {
            p.mana_pool
                .retain(|unit| unit & crate::mana::PERSISTENT != 0);
            p.restricted_mana_pool.clear();
        }
    }
    /// Give both AI seats priority over effects pending at either side of a phase change.
    pub(crate) fn advance_with_responses(&mut self) -> Result<(), &'static str> {
        self.advance_with_end_policy(crate::duel::AiPolicy::default())
    }
    pub(crate) fn advance_with_end_policy(
        &mut self,
        policy: crate::duel::AiPolicy,
    ) -> Result<(), &'static str> {
        self.resolve_with_responses()?;
        if self.phase == Phase::CombatEnd && self.outcome == Outcome::InProgress {
            let seat = self.active;
            while let Some(play) = self.preferred_extra_combat(seat) {
                self.activate_board_ability_for_ai(play)?;
                self.resolve_with_responses()?;
                if self.outcome != Outcome::InProgress {
                    return Ok(());
                }
            }
        }
        if self.phase == Phase::Upkeep && self.outcome == Outcome::InProgress {
            self.play_upkeep_scry()?;
            self.play_forecasts()?;
            while self.outcome == Outcome::InProgress
                && let Some(play) = self.preferred_upkeep_untap(self.active)
            {
                self.activate_board_ability_for_ai(play)?;
                self.resolve_with_responses()?;
            }
            let seat = self.active.opponent();
            while self.outcome == Outcome::InProgress
                && let Some((source, target)) = self.upkeep_restriction(seat)
            {
                self.cast_upkeep_restriction(seat, source, target)?;
                self.resolve_with_responses()?;
            }
            if self.outcome == Outcome::InProgress
                && let Some(play) = self.preferred_imprinted_copy(seat)
            {
                self.activate_board_ability_for_ai(play)?;
                self.resolve_with_responses()?;
            }
        }
        if self.phase == Phase::End && self.outcome == Outcome::InProgress {
            if crate::duel::preferred_secondary_spell(self, self.active).is_some() {
                crate::duel::play_end_step_priority(self, self.active, policy)?;
            }
            crate::duel::play_end_step_priority(self, self.active.opponent(), policy)?;
            self.play_hand_entries(self.active.opponent(), &[])?;
        }
        if self.outcome == Outcome::InProgress {
            self.advance()?;
            self.resolve_with_responses()?;
        }
        Ok(())
    }
    pub fn advance(&mut self) -> Result<(), &'static str> {
        self.advance_skips(&[])
    }
    fn advance_skips(&mut self, skips: &[depths::PermanentRef]) -> Result<(), &'static str> {
        self.advance_with_die_choice(skips, None)
    }
    fn advance_with_die_choice(
        &mut self,
        skips: &[depths::PermanentRef],
        ignore: Option<&dice::IgnoreChooser<'_>>,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if self.stack.needs_priority_trigger_order() {
            return Err("simultaneous triggers must be ordered");
        }
        if !self.stack.is_empty() {
            return Err("stack must be resolved");
        }
        self.reset_table_priority();
        self.priority_barrier("Phase Begin.");
        self.empty_mana_pools();
        match self.phase {
            Phase::Restarted => self.begin_restarted_game()?,
            Phase::Upkeep => {
                for seat in self.turn_players() {
                    for card in &mut self.player_mut(seat).hand {
                        card.forecast_revealed = false;
                    }
                }
                if self.turn == 1
                    && (self.table.is_none()
                        || self.is_two_headed_giant()
                        || self.playing_seats().count() == 2)
                {
                    self.begin_precombat_main(ignore)?;
                } else {
                    self.phase = Phase::Draw;
                    self.first_draw_in_step_done = [false; Seat::MAX];
                    for seat in self.turn_players() {
                        self.draw_cards(seat, 1);
                    }
                    self.queue_draw_discard_emblems();
                    self.queue_phase_triggers();
                }
                self.check_losses();
            }
            Phase::Draw => self.begin_precombat_main(ignore)?,
            Phase::Main1 => self.begin_combat_phase(),
            Phase::Combat if self.table.is_some() => self.advance_table_combat()?,
            Phase::Combat if self.pending_combat_damage() => self.pass_blocker_priority()?,
            Phase::Combat
                if self.declared_blocks.is_some()
                    && matches!(
                        self.combat_step,
                        CombatStep::FirstStrikeDamage | CombatStep::Damage
                    ) =>
            {
                self.advance_combat_damage()?
            }
            Phase::Combat => {
                self.release_blocker_mana();
                self.phase = Phase::CombatEnd;
            }
            Phase::CombatEnd => {
                self.end_combat();
                if self.extra_combats > 0 {
                    self.extra_combats -= 1;
                    self.begin_combat_phase();
                } else {
                    self.phase = Phase::Main2;
                    for p in &mut self.players {
                        p.release_mana(ReserveUntil::Main2);
                    }
                    if self.queue_phase_triggers() {
                        self.check_losses();
                    }
                }
            }
            Phase::Main2 => {
                self.phase = Phase::End;
                self.queue_phase_melds();
                self.queue_draw_discard_emblems();
                for seat in self.turn_players() {
                    self.stack.triggers(
                        seat,
                        self.players[seat as usize]
                            .battlefield
                            .iter()
                            .filter_map(|b| {
                                Some(b.card.end_step_token?.trigger(seat, b.card.edition))
                            }),
                    );
                }
                for seat in self.turn_order() {
                    self.queue_graveyard_returns(seat);
                    self.queue_room_end(seat);
                    self.stack.triggers(
                        seat,
                        self.end_step_land_untaps[seat as usize]
                            .drain(..)
                            .map(|limit| StackItem::UntapLands(seat, limit)),
                    );
                    self.queue_phase_sacrifices(seat);
                    self.stack.triggers(
                        seat,
                        self.end_step_card_returns[seat as usize]
                            .drain(..)
                            .map(|id| StackItem::EndStepGraveyardReturn(seat, id)),
                    );
                    self.stack.triggers(
                        seat,
                        self.end_step_tokens[seat as usize]
                            .drain(..)
                            .map(StackItem::RemoveDelayedTokens),
                    );
                    self.stack.triggers(
                        seat,
                        self.end_step_casts
                            .iter()
                            .filter(|(caster, _, _)| *caster == seat)
                            .map(|&(controller, spell, to)| {
                                StackItem::DelayedCast(controller, spell, to)
                            }),
                    );
                    if self.monarch() == Some(seat) && self.is_player_turn(seat) {
                        self.stack.trigger(seat, StackItem::Draw(seat, 1));
                    }
                    self.stack.triggers(
                        seat,
                        self.end_sacrifices
                            .iter()
                            .filter(|(controller, _)| *controller == seat)
                            .map(|&(_, id)| StackItem::SacrificePermanent(seat, id)),
                    );
                    self.stack.triggers(
                        seat,
                        self.end_exiles
                            .iter()
                            .filter(|(controller, _)| *controller == seat)
                            .map(|&(_, id)| StackItem::ExileAtEnd(seat, id)),
                    );
                }
                self.end_step_casts.clear();
                self.end_exiles.clear();
                self.end_graveyard_returns.clear();
                self.end_sacrifices.clear();
                self.queue_donation_triggers();
                self.queue_phase_triggers();
                self.stack_pending_triggers();
                if self.delayed_loss && !self.loss_prevented(self.active) {
                    if self.table.is_some() {
                        let mut losses = [false; Seat::MAX];
                        losses[self.active as usize] = true;
                        self.set_table_losses(losses);
                    } else {
                        self.outcome = Outcome::Win(self.active.opponent());
                    }
                }
            }
            Phase::End => {
                self.creature_damage_this_turn.clear();
                self.activated_ability_grants
                    .retain(|grant| !grant.until_cleanup);
                if self.turn_damage_restrictions != damage::TurnRestrictions::default() {
                    self.turn_damage_restrictions = Default::default();
                    self.refresh_damage_rules();
                }
                for seat in self.turn_players() {
                    let player = self.player(seat);
                    if !player.has_unlimited_hand() && player.hand.len() > 7 {
                        let count = player.hand.len() - 7;
                        let indices = self.choose_discards(seat, count);
                        self.discard_cards(seat, count, &indices)?;
                    }
                }
                self.delayed_poison.clear();
                self.expire_control();
                self.pacts.shields.iter_mut().for_each(Vec::clear);
                let mut copies_expired = false;
                for player in &mut self.players {
                    let mut restored = Vec::new();
                    player.play_from_graveyard = false;
                    player.graveyard_cast_permissions.clear();
                    player.die_ignore_choosers.clear();
                    player.land_mana_triggers.clear();
                    player.command_zone.retain(|c| {
                        !matches!(
                            c.player_effect,
                            Some(
                                player_effect::PlayerEffect::CombatRestriction { .. }
                                    | player_effect::PlayerEffect::PreventAllDamageTo(_)
                                    | player_effect::PlayerEffect::PreventCombatDamage
                                    | player_effect::PlayerEffect::PreventNonWolfCombatDamage
                                    | player_effect::PlayerEffect::PreventDamageToController
                                    | player_effect::PlayerEffect::PreventSourceOnce(_)
                                    | player_effect::PlayerEffect::PlayExiledThisTurn { .. }
                                    | player_effect::PlayerEffect::PlayExiledFreeThisTurn { .. }
                                    | player_effect::PlayerEffect::CastExiledThisTurn { .. }
                                    | player_effect::PlayerEffect::PreventBlocking(_)
                                    | player_effect::PlayerEffect::DiscountSpells { .. }
                                    | player_effect::PlayerEffect::AdditionalLandPlays(_)
                                    | player_effect::PlayerEffect::CannotCast(_)
                                    | player_effect::PlayerEffect::BonusLandMana(_)
                                    | player_effect::PlayerEffect::ShamansTrance
                                    | player_effect::PlayerEffect::ChannelMana(_)
                                    | player_effect::PlayerEffect::SplitDamage(_)
                                    | player_effect::PlayerEffect::NextHandSpell
                                    | player_effect::PlayerEffect::ReturnResolvingSpell { .. }
                                    | player_effect::PlayerEffect::NoAttacks
                            )
                        )
                    });
                    player.shield = 0;
                    player.life_lost_this_turn = 0;
                    player.damage_received_this_turn = 0;
                    player.life_gained_this_turn = 0;
                    player.descended_this_turn = 0;
                    player.nonland_entries_this_turn = 0;
                    player.land_entries_this_turn = 0;
                    for permanent in player
                        .battlefield
                        .iter_mut()
                        .chain(player.phased.iter_mut().map(|p| &mut p.body))
                    {
                        permanent.damage = 0;
                        permanent.dealt_damage_to = [false; Seat::MAX];
                        permanent.shield = 0;
                        permanent.lethal_touch = false;
                        permanent.regeneration_shields = 0;
                        permanent.removed_from_combat = false;
                        permanent.declared_attacker = false;
                        permanent.attacked_this_turn = false;
                        permanent.exerted_this_turn = false;
                        permanent.declared_blocker = false;
                        permanent.combat_defender = None;
                        permanent.prevent_combat_damage = false;
                        let restore_abilities =
                            std::mem::take(&mut permanent.abilities_removed_at) != 0;
                        let restore_color = permanent.temporary_color.take().is_some();
                        if permanent.expire_animations(animation::Expiration::Cleanup)
                            || restore_abilities
                            || restore_color
                        {
                            permanent
                                .apply_land_types(&self.land_effects, self.land_animation_stamps);
                        }
                        permanent.saddled = false;
                        permanent.clear_end_step_keywords();
                        permanent.flying_removed_at = 0;
                        permanent.until_end_cant_block = false;
                        permanent.forbidden_block_attackers = None;
                        permanent.until_end_unblockable = false;
                        permanent.until_end_power = 0;
                        permanent.switched_power_toughness = false;
                        permanent.pump_activations = 0;
                        permanent.granted_pump_uses = None;
                        permanent.until_end_toughness = 0;
                        if permanent
                            .expire_creature_copy(&self.land_effects, self.land_animation_stamps)
                        {
                            restored.push(permanent.card.clone());
                        }
                    }
                    if !restored.is_empty() {
                        copies_expired = true;
                        for card in restored {
                            player.observe_permanent_abilities(&card);
                        }
                        player.refresh_granted_haste();
                    }
                }
                if copies_expired {
                    self.refresh_land_types();
                }
                if self
                    .pending_triggers
                    .iter()
                    .any(|events| !events.is_empty())
                {
                    self.check_losses();
                    if !self.stack.is_empty()
                        || self.stack.has_priority_triggers()
                        || self.outcome != Outcome::InProgress
                    {
                        return Ok(());
                    }
                }
                let mut next = self.next_scheduled_turn();
                for source in skips {
                    if source.controller != next.0
                        && self.shared_partner(next.0) != Some(source.controller)
                    {
                        return Err("only a player taking the incoming turn can skip it");
                    }
                    let body = self.players[source.controller as usize]
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == source.id && b.tapped && b.card.vault.skip_to_untap)
                        .ok_or("expected a tapped turn-skip permanent")?;
                    body.untap(&mut self.events);
                    next = self.next_scheduled_turn();
                }
                for seat in self.turn_players() {
                    let outgoing = self.player_mut(seat);
                    outgoing.lands_played_last_own_turn = outgoing.lands_played_this_turn;
                }
                if self.active != next.0 {
                    self.expire_absent_players_animations(self.active, next.0);
                }
                (self.active, self.delayed_loss) = next;
                self.begin_turn_control();
                for seat in self.turn_players() {
                    self.expire_goad_and_throne_hexproof(seat);
                    self.expire_turn_animations(seat);
                    self.expire_loyalty_pumps(seat);
                    let incoming = self.player_mut(seat);
                    incoming.protected_until_next_turn = false;
                    incoming.life_frozen_until_next_turn = false;
                    if incoming.has_cast_restrictions {
                        incoming.command_zone.retain(|c| {
                            c.player_effect != Some(player_effect::PlayerEffect::SorceriesHaveFlash)
                        });
                    }
                }
                self.turn += 1;
                self.block_requirements.clear();
                for p in &mut self.players {
                    p.mana_pool.clear();
                }
                for seat in self.turn_players() {
                    self.turns_started[seat as usize] += 1;
                }
                for p in &mut self.players {
                    p.draws_this_turn = 0;
                    p.extra_draws_this_turn = 0;
                    p.discards_this_turn = 0;
                }
                self.update_draw_discounts();
                self.reset_departures();
                self.spells_cast_this_turn = 0;
                for (casts, player) in self.spells_cast_last_turn.iter_mut().zip(&self.players) {
                    *casts = player.cast_counts.all;
                }
                for player in &mut self.players {
                    player.cast_counts = Default::default();
                }
                self.pacts.cast_this_turn.iter_mut().for_each(Vec::clear);
                for p in &mut self.players {
                    p.lands_played_this_turn = 0;
                    p.scry_this_turn = 0;
                    p.explored_this_turn = 0;
                    p.dice_results.clear();
                    p.surveil_this_turn = 0;
                    p.mana_reservations.clear();
                }
                self.untap_active_players();
                self.upkeep();
            }
        }
        Ok(())
    }
    fn untap_active_players(&mut self) {
        let skipped = self
            .players
            .iter()
            .flat_map(|p| &p.battlefield)
            .any(|b| b.card.skips_all_untap_steps)
            || self.consume_skip(self.active, skipped_step::Step::Untap);
        if !skipped {
            for seat in self.turn_players() {
                self.phase_before_untap(seat);
            }
            let mut returning = Vec::new();
            for seat in self.turn_players() {
                returning.extend(
                    self.players[seat as usize]
                        .battlefield
                        .extract_if(.., |body| {
                            body.mana_untap_return > body.ability_loss_timestamp()
                        })
                        .map(|body| (seat, body)),
                );
            }
            self.leave_together(returning, Destination::Hand);
        }
        self.refresh_reflected_mana();
        let lock_nonlands = self
            .players
            .iter()
            .flat_map(|p| &p.battlefield)
            .any(|b| b.card.prevents_nonland_untap);
        for seat in self.turn_players() {
            let locked = self.aura_untap_locks(seat);
            let player = &mut self.players[seat as usize];
            let other_lands = if !skipped
                && player.controller == Controller::Ai
                && player
                    .battlefield
                    .iter()
                    .any(|b| b.tapped && b.card.storage_upkeep)
            {
                player
                    .battlefield
                    .iter()
                    .filter(|b| {
                        b.card.is_land()
                            && (player.effective_abilities(&b.card).next().is_some()
                                || !b.card.mana_filters.is_empty())
                    })
                    .count()
                    .saturating_sub(1)
            } else {
                0
            };
            for b in &mut player.battlefield {
                let frozen = !skipped && std::mem::take(&mut b.skip_next_untap);
                let land_locked = player.lands_skip_next_untap && b.card.is_land();
                if !skipped
                    && !frozen
                    && !land_locked
                    && b.mana_untap_locks & (1 << seat as u8) == 0
                    && b.exerted_by & (1 << seat as u8) == 0
                    && !b.card.vault.stays_tapped
                    && !locked.contains(&b.id)
                    && (!lock_nonlands || b.card.is_land())
                {
                    let choice = b.storage_untap_choice.take();
                    let can_untap = !b.tapped
                        || !b.card.storage_upkeep
                        || choice.filter(|&(who, _)| who == seat).map_or_else(
                            || {
                                player.controller != Controller::Ai
                                    || player.hand.iter().any(|c| {
                                        let cost = c.printed_mana_value() as usize;
                                        (other_lands + 1
                                            ..=other_lands + usize::from(b.storage_counters))
                                            .contains(&cost)
                                    })
                            },
                            |(_, untap)| untap,
                        );
                    if can_untap {
                        b.untap(&mut self.events);
                    }
                }
                b.summoning_sick = false;
                b.entered_since_untap = false;
            }
        }
        if !skipped {
            let untapping = self
                .turn_players()
                .fold(0, |mask, seat| mask | (1 << seat as u8));
            // Forge's end-of-untap commands use the player whose turn it is.
            let expired = 1 << self.active as u8;
            self.players[self.active as usize].lands_skip_next_untap = false;
            for player in self.players.iter_mut() {
                for body in &mut player.battlefield {
                    body.exerted_by &= !untapping;
                    body.mana_untap_locks &= !expired;
                }
                for phased in &mut player.phased {
                    phased.body.mana_untap_locks &= !expired;
                }
            }
        }
    }
    /// Record the controller's choice for this land's next applicable untap step.
    pub fn choose_storage_untap(
        &mut self,
        source: depths::PermanentRef,
        untap: bool,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress || !self.seats().contains(&source.controller) {
            return Err("unavailable storage controller");
        }
        let body = self
            .player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id && b.card.storage_upkeep)
            .ok_or("expected a land with an optional untap")?;
        body.storage_untap_choice = Some((source.controller, untap));
        Ok(())
    }
    // Upstream CastSpellFromHandAction supplies the spell without paying its cost.
    pub fn cast_without_paying(
        &mut self,
        caster: Seat,
        hand_index: usize,
        target: impl Into<Target>,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let target = target.into();
        let card = self
            .player(caster)
            .hand
            .get(hand_index)
            .ok_or("missing card")?;
        if !card.additional_costs.is_empty() || card.behold_exile.is_some() {
            return self.commit_cast(
                caster,
                CastFrom::Hand(hand_index),
                target,
                CastCosts {
                    waive_hand_mana_cost: true,
                    ..Default::default()
                },
                |_, _| {},
            );
        }
        if card.room.is_some() && card.room_view == rooms::View::Printed {
            let door = self
                .ranked_doors(caster, card)
                .into_iter()
                .find(|&d| {
                    let mut face = card.clone();
                    face.set_room_view(rooms::View::Casting(d));
                    self.permits_spell(caster, &face, CastFrom::Hand(hand_index))
                })
                .ok_or("cannot cast either Room door")?;
            return self.cast_room_without_paying(caster, hand_index, door, target);
        }
        if !self.valid_target(caster, card, target) {
            self.record_invalid_cast(caster, CastFrom::Hand(hand_index), false, true);
            return Err("invalid target");
        }
        if !self.permits_spell(caster, card, CastFrom::Hand(hand_index)) {
            return Err("cannot cast this spell");
        }
        let choices = if card.choice_spec().is_some() {
            Some(
                self.select_modes(caster, card, 0, |g, choices| {
                    g.put_hand_spell_on_stack(caster, hand_index, target, Some(choices))
                })
                .ok_or("no playable mode combination")?,
            )
        } else {
            None
        };
        self.put_hand_spell_on_stack(caster, hand_index, target, choices.as_deref())
    }
    fn put_hand_spell_on_stack(
        &mut self,
        caster: Seat,
        mut hand_index: usize,
        target: Target,
        modes: Option<&[modal::ModeChoice]>,
    ) -> Result<(), &'static str> {
        let p = self.player(caster);
        let card = &p.hand[hand_index];
        if !self.permits_spell(caster, card, CastFrom::Hand(hand_index)) {
            return Err("cannot cast this spell");
        }
        let mut spent_mana = crate::mana::SpentMana::default();
        let mut phyrexian_life_paid = 0;
        let mut mana_effects = false;
        let mut delved = None;
        if let Some(spec) = card
            .modal
            .as_ref()
            .filter(|s| s.costs != modal::Costs::None)
        {
            let extra = spec
                .extra_cost(modes.ok_or("missing chosen modes")?)
                .ok_or("mode cost overflow")?;
            let mut plan = p
                .spell_payment(
                    card,
                    extra,
                    0,
                    PaymentPolicy::Player,
                    &[],
                    Default::default(),
                )
                .ok_or("cannot pay additional mode cost")?;
            hand_index -= plan.exiles_before(hand_index);
            spent_mana = plan.spent_mana;
            phyrexian_life_paid = plan.phyrexian_life_paid;
            mana_effects = plan.has_mana_effects();
            let delve_exiles = std::mem::take(&mut plan.delve_exiles);
            self.spend_mana_sources(caster, plan);
            delved = self.pay_delve(caster, delve_exiles);
        }
        let mut card = self.player_mut(caster).hand.remove(hand_index);
        card.phyrexian_life_paid = phyrexian_life_paid;
        let has_delve_exiles = delved.is_some();
        card.delve_cards = delved;
        self.add_spell(
            caster,
            card,
            target,
            CastFrom::Hand(hand_index),
            spent_mana,
            CastCosts {
                modes,
                ..Default::default()
            },
        );
        if mana_effects || has_delve_exiles {
            self.check_losses();
        }
        Ok(())
    }
    /// A targeting decision replaces its previous target only after checking the new one.
    pub fn aim_spell(
        &self,
        caster: Seat,
        card: &Card,
        current: &mut Target,
        target: Target,
    ) -> bool {
        if (self.valid_target(caster, card, Target::None) && card.reanimation().is_none())
            || !self.valid_target(caster, card, target)
        {
            return false;
        }
        *current = target;
        true
    }
    /// Other legal single targets on the side chosen by the heuristic. The player is the
    /// first burn target, followed by creatures in descending threat order.
    pub fn alternative_spell_targets(
        &self,
        caster: Seat,
        card: &Card,
        current: Target,
        max: usize,
    ) -> Vec<Target> {
        if max == 0
            || self.valid_target(caster, card, Target::None)
            || !self.valid_target(caster, card, current)
        {
            return Vec::new();
        }
        let side = match current {
            Target::Player(s) | Target::Creature { controller: s, .. } => s,
            _ => return Vec::new(),
        };
        let mut alternatives = Vec::new();
        let face = Target::Player(side);
        if face != current && self.valid_target(caster, card, face) {
            alternatives.push((100000, face));
        }
        for b in &self.player(side).battlefield {
            let target = Target::Creature {
                controller: side,
                id: b.id,
            };
            if target != current
                && card.prefers_ai_target(b, self.revolt(caster))
                && self.valid_target(caster, card, target)
            {
                let danger = crate::combo_catalog::Catalog::bundled()
                    .target_rank(self, caster, side, &b.card);
                alternatives.push((
                    crate::state_evaluator::creature(b)
                        .unwrap_or(0)
                        .saturating_add(i64::from(danger)),
                    target,
                ));
            }
        }
        alternatives.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        alternatives
            .into_iter()
            .take(max)
            .map(|(_, target)| target)
            .collect()
    }
    pub(crate) fn valid_target(&self, caster: Seat, card: &Card, target: Target) -> bool {
        self.valid_target_at_x(caster, card, target, card.x_paid)
    }

    fn valid_target_at_x(&self, caster: Seat, card: &Card, target: Target, x: u16) -> bool {
        if card.is_consultation() {
            return target == Target::None;
        }
        if card.spell.contains(&Effect::ControlNextTurn) {
            return matches!(target, Target::Player(player) if self.player_result(player) == Some(PlayerResult::Playing)
                && !self.spell_protection_blocks(target, card, x)
                && !self.player(player).protected_until_next_turn);
        }
        if self.spell_protection_blocks(target, card, x) {
            return false;
        }
        if card
            .spell
            .contains(&Effect::ExileChosenCreatureAndGraveyard)
        {
            return target == Target::Player(caster.opponent());
        }
        if let Some(filter) = card.spell.iter().find_map(|e| match e {
            Effect::TapPermanent { filter, .. } => Some(*filter),
            Effect::GrantBoardAbility(_) => Some(board_ability::Filter {
                kind: "Creature",
                ..Default::default()
            }),
            _ => None,
        }) {
            return matches!(target, Target::Creature { controller, id } if
                self.permanent_by_ref(depths::PermanentRef { controller, id }).is_some_and(|b|
                    filter.matches(b,controller,caster,None,self.turn) && b.permanent_targetable_from(caster,controller,card.colors)));
        }
        if card.spell.contains(&Effect::TemporaryCopiesPaidX) {
            return matches!(target, Target::Creature { controller, id } if controller == caster
                && self.permanent_by_ref(depths::PermanentRef { controller, id }).is_some_and(|b|
                    (b.power_toughness().is_some() || b.card.has_type("Artifact"))
                        && b.permanent_targetable_from(caster, controller, card.colors)));
        }
        if card.spell.contains(&Effect::AirbendNonland) {
            return self.bounce_legal(caster, card, target, None);
        }
        if card.spell.contains(&Effect::WarpPermanent) {
            return matches!(target, Target::Creature { controller, id }
                if self.permanent_by_ref(depths::PermanentRef { controller, id })
                    .is_some_and(|body| body.permanent_targetable_from(caster, controller, card.colors)));
        }
        if card
            .spell
            .iter()
            .any(|e| matches!(e, Effect::AwakenLand { .. }))
        {
            return matches!(target, Target::Creature { controller, id } if controller == caster
                && self.player(controller).battlefield.iter().any(|b| b.id == id && b.card.is_land()
                    && b.permanent_targetable_from(caster, controller, card.colors)));
        }
        if let Some(types) = card.destruction_types() {
            return matches!(target,Target::Creature{controller,id} if self.player(controller).battlefield.iter().any(|b|
                b.id == id && validity::battlefield_card_matches(self, b, types, controller, caster, card.game_id)
                && b.permanent_targetable_from(caster,controller,card.colors)));
        }
        if card.converge_removal() {
            return self.converge_target_legal(caster, card, target);
        }
        if let Some(rule) = card.named_group() {
            return rule.legal_target(self, caster, card, target);
        }
        if card
            .spell
            .iter()
            .any(|e| matches!(e, Effect::CreatureDealsPowerToOthers { .. }))
        {
            return matches!(target, Target::Creature { controller, .. } if controller == caster)
                && self.damage_target_legal(caster, target, card.colors);
        }
        if card.spell.contains(&Effect::CreatureBrawlsWithAllies) {
            return matches!(target, Target::Creature { controller, id } if controller != caster
                && self.player(controller).battlefield.iter().any(|b| b.id == id && b.targetable_from(caster,controller,card.colors)));
        }
        if card.bounce_exact_x().is_some() {
            return self.bounce_legal(caster, card, target, None);
        }
        if let Some(rule) = card.spell_return_targets() {
            return rule.legal(self, caster, card, target);
        }
        if card.gift_recipient_rule().is_some() {
            return self.gift_legality(caster, card, target) == (true, true);
        }
        if let Some(rule) = card.control_spell() {
            return rule.legal(self, caster, card, target);
        }
        if card.aura.is_some() {
            return self.aura_target_legal(caster, card, target);
        }
        if card.spell.contains(&Effect::ReplayOpposingSpell) {
            return matches!(target, Target::Graveyard { owner, first, second: None } if owner != caster && self.spell_from_play_effect(owner, first).is_some_and(|c| c.has_type("Instant") || c.has_type("Sorcery")));
        }
        if card.spell.contains(&Effect::CopyInstantOrSorcery) {
            return matches!(target, Target::Spell(id) if self.spell(id).is_some_and(|s| s.card.has_type("Instant") || s.card.has_type("Sorcery")));
        }
        if let Some(modal) = card.choice_spec() {
            return target == Target::None && modal.playable(self, caster, card.colors, x);
        }
        if matches!(target, Target::Player(p) if self.player(p).protected_until_next_turn) {
            return false;
        }
        if let Some((_, min, _)) = card.damage_division() {
            return (min == 0 && target == Target::None)
                || self.damage_target_legal(caster, target, card.colors);
        }
        if card.spell.contains(&Effect::EvenlyDividedX) {
            return target == Target::None || self.damage_target_legal(caster, target, card.colors);
        }
        if let Some(creature_only) = card.spell.iter().find_map(|e| match e {
            Effect::PhaseOut { creature_only, .. } => Some(*creature_only),
            _ => None,
        }) {
            let Target::Creature { controller, id } = target else {
                return false;
            };
            return self
                .player(controller)
                .battlefield
                .iter()
                .find(|b| b.id == id)
                .is_some_and(|b| {
                    (b.card.has_type("Creature")
                        || !creature_only && (b.card.is_land() || b.card.has_type("Artifact")))
                        && !b.has_shroud()
                        && (controller == caster || !b.has_hexproof())
                        && !b.keywords().protected_from(card.colors)
                });
        }
        if let Some(effect) = card.spell.iter().find_map(|e| {
            if let Effect::SetFace(rule) = e {
                Some(*rule)
            } else {
                None
            }
        }) {
            let Target::Creature { controller, id } = target else {
                return false;
            };
            return self
                .permanent_by_ref(depths::PermanentRef { controller, id })
                .is_some_and(|b| {
                    b.targetable_from(caster, controller, card.colors)
                        && effect.permits(caster, controller, &b.card)
                });
        }
        if card.targets_controlled_nonlands() {
            return target == Target::None;
        }
        if card
            .spell
            .contains(&Effect::LibraryTutor(LibraryTutor::Intuition))
        {
            return target == Target::Player(caster.opponent());
        }
        if let Some(rule) = card.reveal_discard() {
            return matches!(target, Target::Player(p) if !rule.opponents_only || !self.allied(caster, p));
        }
        if card
            .spell
            .contains(&Effect::DrawForDiscards(DrawForDiscards::TargetOpponent))
        {
            return matches!(target, Target::Player(p) if self.opponents(caster).any(|opponent| opponent == p));
        }
        if let Some(opponent_only) = card.spell.iter().find_map(|e| match e {
            Effect::DiscardRandom { opponent_only, .. } => Some(*opponent_only),
            _ => None,
        }) {
            return matches!(target, Target::Player(p) if !opponent_only || p != caster);
        }
        if card
            .spell
            .contains(&Effect::OfferFreeChainCopy(ChainCopy::AfterDiscard))
        {
            return matches!(target, Target::Player(seat) if self.legal_discard_target(seat));
        }
        if let Some(rule) = card.return_to_hand_rule() {
            return rule.index(self, caster, target).is_some();
        }
        if let Some(creatures_only) = card.graveyard_exile() {
            return matches!(target, Target::Graveyard{owner, first, second:None} if self.player(owner).graveyard.iter().any(|c| c.graveyard_id == Some(first) && (!creatures_only || c.has_type("Creature"))));
        }
        if let Some(rule) = card.player_graveyard_exile() {
            return matches!(target, Target::Player(player) if rule.legal(self, caster, player));
        }
        if let Some(rule) = card.reanimation() {
            return rule.valid(self, caster, target, true);
        }
        if let Some(filter) = card.spell.iter().find_map(|e| {
            if let Effect::Counter(rule) = e {
                let f = rule.targets;
                Some(f)
            } else {
                None
            }
        }) {
            return filter.valid(self, target);
        }
        if card.spell.contains(&Effect::ExileDamageDealer) {
            return matches!(target,Target::Creature{controller,id} if self.player(controller).battlefield.iter().any(|b| b.id==id && b.targetable_damage_dealer(caster,controller,card.colors)));
        }
        let creature_only = card.spell.iter().any(|e| {
            matches!(
                e,
                Effect::DestroyCreature
                    | Effect::DestroyCreatureUpTo(_)
                    | Effect::CopyChosenCreatureUntilCleanup
                    | Effect::DamageCreature(_)
                    | Effect::DamageCreatureWithFlying { .. }
                    | Effect::DestroyWithRevolt { .. }
                    | Effect::DestroyNonblack
                    | Effect::DestroyNonblackNoRegeneration { .. }
                    | Effect::MoveCreature(_)
                    | Effect::PlaceCounters(..)
                    | Effect::PlaceRuleCounters(..)
                    | Effect::UntapTarget
                    | Effect::PumpCreature(..)
                    | Effect::GrantFlying
                    | Effect::GrantDeathtouch
                    | Effect::GrantDoubleStrike
                    | Effect::GrantUnblockable
                    | Effect::PreventBlocking
                    | Effect::GrantShroud
                    | Effect::GrantHexproof { .. }
            )
        });
        let player_only = card.spell.iter().any(|e| {
            matches!(
                e,
                Effect::LookAtHand
                    | Effect::DamagePlayer(_)
                    | Effect::LoseTargetLife(_)
                    | Effect::DrawPlayer(_)
                    | Effect::VariableDraw { targeted: true, .. }
                    | Effect::PreventCasting { targeted: true }
                    | Effect::ShuffleGraveyardCreatures
                    | Effect::DiscardNamed
                    | Effect::TargetSacrificesCreature
                    | Effect::TargetDiscards(_)
                    | Effect::Mill { targeted: true, .. }
            )
        });
        let player_or_walker = card
            .spell
            .iter()
            .any(|e| matches!(e, Effect::DamagePlayerOrWalker(_)));
        let any_target = card.spell.iter().any(|e| {
            matches!(
                e,
                Effect::DamageTarget(_)
                    | Effect::DamageX
                    | Effect::Prevent(_)
                    | Effect::Converge(ConvergeAction::DamageTarget)
            )
        });
        match target {
            Target::HandCard { .. } | Target::Graveyard { .. } | Target::Gift { .. } => false,
            Target::Spell(_) | Target::Ability(_) => false,
            Target::None => !(creature_only || player_only || player_or_walker || any_target),
            Target::Player(_) => {
                !creature_only
                    && (player_only || player_or_walker || any_target || card.pact_cost().is_none())
            }
            Target::Creature { controller, id } => {
                !player_only
                    && (controller == caster
                        || !card.spell.contains(&Effect::GrantHexproof {
                            controlled_only: true,
                        }))
                    && (any_target || player_or_walker || creature_only)
                    && self.player(controller).battlefield.iter().any(|b| {
                        b.id == id
                            && (!player_or_walker || b.is_planeswalker())
                            && (b.targetable_from(caster, controller, card.colors)
                                || (any_target || player_or_walker)
                                    && !creature_only
                                    && (b.is_planeswalker() || any_target && b.is_battle())
                                    && b.permanent_targetable_from(caster, controller, card.colors))
                            && card.permits_creature_target(b)
                    })
            }
        }
    }
    pub fn resolve_top(&mut self) -> Result<(), &'static str> {
        self.resolve_top_naming(None)
    }
    /// Supply a printed card permitted by the naming effect, or use its AI choice.
    pub fn resolve_top_naming(&mut self, choice: Option<&Card>) -> Result<(), &'static str> {
        self.resolve_top_choices(
            choice.map_or(ResolutionChoice::Auto, ResolutionChoice::Name),
            None,
        )
    }
    fn resolve_top_choices(
        &mut self,
        selection: ResolutionChoice,
        mut hand_choice: Option<HandChoice<'_, 'a, '_>>,
    ) -> Result<(), &'static str> {
        let choice = if let ResolutionChoice::Name(c) = selection {
            Some(c)
        } else {
            None
        };
        if choice.is_some_and(|card| !self.accepts_resolving_name(card)) {
            return Err("invalid card name for the resolving spell");
        }
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if self.stack.needs_priority_trigger_order() {
            return Err("simultaneous triggers must be ordered");
        }
        let item = self.stack.pop().ok_or("stack empty")?;
        let StackItem::Spell(spell) = item else {
            return self.resolve_ability(item, selection, hand_choice);
        };
        let chain_original = spell
            .card
            .spell
            .iter()
            .any(|e| {
                matches!(
                    e,
                    Effect::OfferChainCopy
                        | Effect::OfferFreeChainCopy(_)
                        | Effect::OfferPaidCopy(_)
                        | Effect::OfferDiscardToCopy
                )
            })
            .then(|| spell.clone());
        let Spell {
            id,
            caster,
            mut card,
            target,
            cast_keyword,
            cast_from_hand,
            cast_from_graveyard,
            exile_instead_of_graveyard,
            bloodthirst_granted,
            mana,
            copied,
            bargained,
            optional_cost_paid,
            evidence_collected,
            preferred_land,
            permanent_targets,
            graveyard_targets,
            division,
            modes,
            ..
        } = *spell;
        let exile_on_leave = card.exiles_keyword_spell(cast_keyword);
        if let Some(spec) = card.choice_spec() {
            let source = modal::ModeSource::new(&card, self.spell_damage_source(caster, &card, id));
            let resolved = self.resolve_modes(caster, spec, source, &modes, selection)?;
            if !copied {
                self.finish_spell(
                    caster,
                    card,
                    exile_on_leave,
                    exile_instead_of_graveyard,
                    resolved.then_some(id),
                    cast_from_hand,
                );
            }
            self.check_losses();
            return Ok(());
        }
        let target = if mana == SpellMana::Mutate {
            if copied {
                card.is_token = true;
            }
            if let Some(host) = self.mutate_target(caster, &card, target) {
                self.merge_mutating_spell(caster, host, card, copied, selection);
                self.check_losses();
                return Ok(());
            }
            // CR 702.140b. Resolve as an ordinary creature when the target is illegal.
            Target::None
        } else {
            target
        };
        let legal = match card.reanimation() {
            Some(rule) if rule.requires_distinct_mana_values() => {
                graveyard_targets.is_empty()
                    || graveyard_targets.iter().any(|&chosen| {
                        rule.eligible_target(self, caster, chosen, card.x_paid)
                            .is_some()
                    })
            }
            Some(rule) => rule.valid(self, caster, target, false),
            None if !division.is_empty() => division
                .iter()
                .any(|&(recipient, _)| self.valid_target(caster, &card, recipient)),
            None if card.gift_recipient_rule().is_some() => {
                let (player, permanent) = self.gift_legality(caster, &card, target);
                player || permanent
            }
            None if card.bounce_exact_x().is_some() => {
                self.bounce_legal(caster, &card, target, Some(card.x_paid))
            }
            None => self.valid_target(caster, &card, target),
        };
        let all_targets_gone = !permanent_targets.is_empty()
            && !permanent_targets
                .iter()
                .any(|&p| self.legal_permanent_target(caster, &card, p));
        if !legal || all_targets_gone {
            if !copied {
                self.finish_spell(
                    caster,
                    card,
                    exile_on_leave,
                    exile_instead_of_graveyard,
                    None,
                    cast_from_hand,
                );
            }
            self.check_losses();
            return Ok(());
        }
        let last_known = match target {
            Target::Creature { controller, id } => self
                .player(controller)
                .battlefield
                .iter()
                .find(|b| b.id == id)
                .and_then(|b| b.power_toughness())
                .map(|(p, t)| (controller, p, t)),
            _ => None,
        };
        let mut library_choices = match selection {
            ResolutionChoice::Library(choices) => Some(choices.iter()),
            _ => None,
        };
        for effect in card.spell.iter() {
            match *effect {
                Effect::Manifest {
                    amount,
                    plus_counters,
                    target_controller,
                } => {
                    let recipient = if target_controller {
                        last_known.map(|(controller, _, _)| controller)
                    } else {
                        Some(caster)
                    };
                    if let Some(seat) = recipient {
                        self.manifest_top(seat, amount, plus_counters.unwrap_or(card.x_paid));
                    }
                }
                Effect::DeployLibraryPermanents(look) => {
                    let chosen = match selection {
                        ResolutionChoice::LibraryPermanents(indices) => Some(indices),
                        _ => None,
                    };
                    self.deploy_library_permanents(caster, look, chosen)?;
                }
                Effect::ExchangeLands(rule) => {
                    self.exchange_lands(caster, rule, selection)?;
                }
                Effect::ExileResolvingSpell => {}
                Effect::RearrangeTop { look, may_shuffle } => {
                    self.rearrange_top(caster, look, may_shuffle, selection)?
                }
                Effect::LookForCard { rule } => {
                    let chosen = match &mut library_choices {
                        Some(choices) => ResolutionChoice::Library(std::slice::from_ref(
                            choices.next().ok_or("missing library choice")?,
                        )),
                        None => ResolutionChoice::Auto,
                    };
                    self.resolve_filtered_dig(caster, rule, chosen)?;
                }
                Effect::SelectLibrary(rule) => {
                    let order = match &mut library_choices {
                        Some(choices) => Some(choices.next().ok_or("missing library choice")?),
                        None => None,
                    };
                    self.select_library(caster, rule, order)?;
                }
                Effect::PactDebt(cost) => self.pacts.due[caster as usize].push(cost),
                Effect::PreventNextFromSource => {
                    let source = if let ResolutionChoice::DamageSource(s) = selection {
                        Some(s)
                    } else {
                        self.choose_pact_source(caster)
                    };
                    if let Some(s) = source {
                        self.pacts.shields[caster as usize].push(s);
                    }
                }
                Effect::GainControl(rule) => {
                    self.resolve_control_spell(caster, target, rule, card.cast_mana)
                }
                Effect::SkipControlledLandUntap => {
                    self.player_mut(caster).lands_skip_next_untap = true;
                }
                Effect::GiveControl { .. } => {
                    if let Target::Gift {
                        recipient,
                        permanent,
                    } = target
                        && self.gift_legality(caster, &card, target) == (true, true)
                    {
                        self.gain_control(permanent, recipient, false);
                    }
                }
                Effect::SearchBasicForTargetController { .. }
                    if matches!(selection, ResolutionChoice::DeclineSearch) => {}
                Effect::SearchBasicForTargetController { tapped } => {
                    let Target::Creature {
                        controller: seat, ..
                    } = target
                    else {
                        continue;
                    };
                    let depth = if let ResolutionChoice::Land(selected) = selection {
                        selected
                    } else {
                        self.choose_basic_land(seat)
                    };
                    self.fetch_permanent(seat, depth, tapped);
                }
                Effect::FetchBasicLand { tapped } => {
                    let depth = if let ResolutionChoice::Land(depth) = selection {
                        depth
                    } else {
                        self.choose_basic_land(caster)
                    };
                    self.fetch_permanent(caster, depth, tapped);
                }
                Effect::SearchLandSacrificingLand => {
                    let depth = if let ResolutionChoice::Land(depth) = selection {
                        depth
                    } else {
                        preferred_land
                            .and_then(|id| {
                                self.player(caster)
                                    .library
                                    .iter()
                                    .rev()
                                    .position(|c| c.game_id == Some(id) && c.is_land())
                            })
                            .or_else(|| self.preferred_search_land(caster))
                    };
                    self.fetch_permanent(caster, depth, false);
                }
                Effect::SearchArtifactSacrificingArtifact => {
                    let depth = if let ResolutionChoice::Artifact(depth) = selection {
                        depth
                    } else {
                        self.preferred_search_artifact(caster)
                    };
                    self.fetch_permanent(caster, depth, false);
                }
                Effect::SearchCreatureByManaValue(rule) => {
                    self.search_creature_by_mana_value(caster, rule, card.x_paid, selection)
                }
                Effect::SearchGreenCreature => self.search_green_creature(
                    caster,
                    if let ResolutionChoice::GreenCreature(depth) = selection {
                        Some(depth)
                    } else {
                        None
                    },
                ),
                Effect::Doomsday => self.apply_doomsday(
                    caster,
                    if let ResolutionChoice::Pile(p) = selection {
                        Some(p)
                    } else {
                        None
                    },
                ),
                Effect::AddMana {
                    color,
                    normal,
                    threshold,
                } => {
                    let p = self.player_mut(caster);
                    let count = if p.graveyard.len() >= 7 {
                        threshold
                    } else {
                        normal
                    };
                    p.mana_pool
                        .extend(std::iter::repeat_n(u16::from(color), usize::from(count)));
                }
                Effect::PlaceCounters(kind, n) => {
                    if let Target::Creature { controller, id } = target {
                        self.place_stat_counters(caster, controller, id, kind, n);
                    }
                }
                Effect::PlaceRuleCounters(kind, n) => {
                    if let Target::Creature { controller, id } = target
                        && self
                            .player(controller)
                            .battlefield
                            .iter()
                            .any(|b| b.id == id)
                    {
                        self.put_rule_counters(depths::PermanentRef { controller, id }, kind, n)?;
                    }
                }
                Effect::TapPermanent { may_untap, .. } => {
                    if let Target::Creature { controller, id } = target
                        && let Some(b) = self.players[controller as usize]
                            .battlefield
                            .iter_mut()
                            .find(|b| b.id == id)
                    {
                        b.set_tapped_by_effect(
                            !may_untap || !matches!(selection, ResolutionChoice::TapOrUntap(false)),
                            &mut self.events,
                        );
                    }
                }
                Effect::GrantBoardAbility(rule) => {
                    if let Target::Creature { controller, id } = target {
                        let ability = crate::spell_script::board_ability::compile(rule)
                            .expect("validated spell ability grant");
                        self.grant_board_ability_until_cleanup(
                            depths::PermanentRef { controller, id },
                            std::sync::Arc::new(ability),
                        );
                    }
                }
                Effect::UntapControlledNonlands => {
                    for body in &mut self.players[caster as usize].battlefield {
                        if !body.card.is_land() {
                            body.untap(&mut self.events);
                        }
                    }
                }
                Effect::UntapTarget => {
                    if let Target::Creature { controller, id } = target
                        && let Some(body) = self.players[controller as usize]
                            .battlefield
                            .iter_mut()
                            .find(|b| b.id == id)
                    {
                        body.untap(&mut self.events);
                    }
                }
                Effect::PoisonOnDeath(n) => {
                    if let Target::Creature { controller, id } = target
                        && let Some(visit) = self
                            .permanent_by_ref(depths::PermanentRef { controller, id })
                            .and_then(control::Visit::of)
                    {
                        self.delayed_poison.push((visit, caster, n));
                    }
                }
                Effect::PhaseOut { plus_counters, .. } => {
                    if let Target::Creature { controller, id } = target {
                        if plus_counters > 0 {
                            self.put_plus_counters(caster, controller, id, plus_counters);
                        }
                        self.phase_out_in_resolution(depths::PermanentRef { controller, id });
                    }
                }
                Effect::Counter(rule) => self.resolve_counter_fee(
                    caster,
                    target,
                    rule.fee,
                    card.x_paid,
                    rule.destination,
                    match selection {
                        ResolutionChoice::PayCounterFee(pay) => Some(pay),
                        _ => None,
                    },
                )?,
                Effect::CreatureDealsPowerToOthers { turn_up } => {
                    if let Target::Creature { controller, id } = target {
                        self.creature_deals_power_to_others(controller, id, turn_up);
                    }
                }
                Effect::CreatureBrawlsWithAllies => {
                    if let Target::Creature { controller, id } = target {
                        self.brawl_with_allies(controller, id);
                    }
                }
                Effect::RestrictDamageThisTurn {
                    no_prevention,
                    no_life_gain,
                } => {
                    self.turn_damage_restrictions.no_prevention |= no_prevention;
                    self.turn_damage_restrictions.no_life_gain |= no_life_gain;
                    self.refresh_damage_rules();
                }
                Effect::DamageGroup {
                    amount,
                    flying,
                    players,
                } => self.damage_group(
                    amount,
                    flying,
                    if players {
                        damage::Group::All
                    } else {
                        damage::Group::Creatures
                    },
                    self.spell_damage_source(caster, &card, id),
                ),
                Effect::CountedPlayerDamage(rule) => self.damage_counted_players(
                    caster,
                    rule,
                    self.spell_damage_source(caster, &card, id),
                ),
                Effect::DamageAllX(flying) => self.damage_all(
                    card.x_paid,
                    flying,
                    self.spell_damage_source(caster, &card, id),
                ),
                Effect::Converge(action) => {
                    self.resolve_converge(caster, &card, target, action, id)?
                }
                Effect::EachDiscardsHand => {
                    for seat in [self.active, self.active.opponent()] {
                        self.discard_hand(seat);
                    }
                }
                Effect::DiscardOwnHand => self.discard_hand(caster),
                Effect::EachDiscards(discard) => {
                    self.discard_for_players_in_turn_order(discard, &mut hand_choice)?;
                }
                Effect::EachDraws(_) | Effect::EachDrawsX => {
                    let n = if let Effect::EachDraws(n) = *effect {
                        n
                    } else {
                        card.x_paid
                    };
                    self.draw_for_players_in_turn_order(n, |_| true);
                }
                Effect::DiscardChosen(amount) | Effect::TargetDiscards(amount) => {
                    let chooser = if matches!(effect, Effect::TargetDiscards(_)) {
                        let Target::Player(victim) = target else {
                            unreachable!("validated player target")
                        };
                        victim
                    } else {
                        caster
                    };
                    let count = if amount == DiscardAmount::SpentColors {
                        card.cast_mana.color_count()
                    } else {
                        card.x_paid
                    };
                    self.resolve_discard_amount(chooser, amount, count, &mut hand_choice)?;
                }
                Effect::PutHandOnTop(n) | Effect::PutHandOnBottom(n) => {
                    let hand = &self.player(caster).hand;
                    let count = hand.len().min(usize::from(n));
                    let order = match &mut hand_choice {
                        Some(HandChoice::ReturnToLibrary(choose)) => choose(hand, count),
                        _ => self.choose_hand_returns(caster, count),
                    };
                    let position = if matches!(effect, Effect::PutHandOnBottom(_)) {
                        -1
                    } else {
                        0
                    };
                    self.put_hand_in_library(caster, count, &order, position)?;
                }
                Effect::DiscardRandom { amount, fee, .. } => {
                    let Target::Player(seat) = target else {
                        unreachable!("validated discard target")
                    };
                    let count = amount.count(
                        self.player(seat).hand.len(),
                        card.x_paid,
                        self.player(caster),
                    );
                    if let Some(fee) = fee
                        && self.pay_discard_fee(
                            seat,
                            fee,
                            count,
                            &card,
                            self.spell_damage_source(caster, &card, id),
                            selection,
                        )?
                    {
                        continue;
                    }
                    self.discard_random(seat, count);
                }
                Effect::DividedDamage { .. } | Effect::EvenlyDividedX => {
                    let legal: Vec<_> = division
                        .iter()
                        .copied()
                        .filter(|(t, _)| self.valid_target(caster, &card, *t))
                        .collect();
                    let even = (*effect == Effect::EvenlyDividedX).then(|| {
                        usize::from(card.x_paid)
                            .checked_div(legal.len())
                            .unwrap_or(0) as u16
                    });
                    let source = self.spell_damage_source(caster, &card, id);
                    let mut counters = damage::DamageCounters::default();
                    for (recipient, assigned) in legal {
                        self.apply_damage(
                            recipient,
                            even.unwrap_or(assigned),
                            true,
                            source,
                            None,
                            &mut counters,
                        );
                    }
                    counters.place(self, true);
                }
                effect @ (Effect::DamageCreature(_)
                | Effect::DamageCreatureWithFlying { .. }
                | Effect::DamageTarget(_)
                | Effect::DamagePlayer(_)
                | Effect::DamagePlayerOrWalker(_)
                | Effect::DamageX) => {
                    let n = match effect {
                        Effect::DamageCreature(n)
                        | Effect::DamageCreatureWithFlying { amount: n, .. }
                        | Effect::DamageTarget(n)
                        | Effect::DamagePlayer(n)
                        | Effect::DamagePlayerOrWalker(n) => n,
                        _ => card.x_paid,
                    };
                    let preventable = card
                        .unpreventable_from_x
                        .is_none_or(|min| card.x_paid < min);
                    self.deal_damage(
                        target,
                        n,
                        preventable,
                        self.spell_damage_source(caster, &card, id),
                    );
                }
                e @ (Effect::GrantShroud
                | Effect::GrantHexproof { .. }
                | Effect::GrantDoubleStrike
                | Effect::GrantDeathtouch) => {
                    let stamp = self.next_effect_timestamp();
                    if let Target::Creature { controller, id } = target
                        && let Some(b) = self
                            .player_mut(controller)
                            .battlefield
                            .iter_mut()
                            .find(|p| p.id == id)
                    {
                        let keyword = match e {
                            Effect::GrantShroud => TemporaryKeyword::Shroud,
                            Effect::GrantHexproof { .. } => TemporaryKeyword::Hexproof,
                            Effect::GrantDoubleStrike => TemporaryKeyword::DoubleStrike,
                            _ => TemporaryKeyword::Deathtouch,
                        };
                        b.grant_until_cleanup(keyword, stamp);
                    }
                }
                Effect::GrantUnblockable | Effect::SkipTargetUntap => {
                    if let Target::Creature { controller, id } = target
                        && let Some(b) = self
                            .player_mut(controller)
                            .battlefield
                            .iter_mut()
                            .find(|b| b.id == id)
                    {
                        match effect {
                            Effect::GrantUnblockable => b.until_end_unblockable = true,
                            _ => b.skip_next_untap = true,
                        }
                    }
                }
                Effect::PreventBlocking => {
                    if let Target::Creature { controller, id } = target
                        && let Some(b) = self
                            .player_mut(controller)
                            .battlefield
                            .iter_mut()
                            .find(|b| b.id == id)
                    {
                        b.until_end_cant_block = true;
                    }
                }
                Effect::PumpControlledCreatures(power, toughness) => {
                    for b in self
                        .player_mut(caster)
                        .battlefield
                        .iter_mut()
                        .filter(|b| b.power_toughness().is_some())
                    {
                        b.until_end_power = b.until_end_power.saturating_add(i32::from(power));
                        b.until_end_toughness =
                            b.until_end_toughness.saturating_add(i32::from(toughness));
                    }
                }
                Effect::ReturnGraveyardCard(rule) => {
                    if let Some((owner, index)) = rule.index(self, caster, target) {
                        let found = self.player_mut(owner).graveyard.remove(index);
                        self.move_card(owner, found, Destination::Hand);
                    }
                }
                Effect::GrantFlying => {
                    if let Target::Creature { controller, id } = target {
                        self.grant_flying_until_cleanup(controller, id);
                    }
                }
                Effect::PumpCreature(power, toughness) => {
                    if let Target::Creature { controller, id } = target
                        && let Some(b) = self
                            .player_mut(controller)
                            .battlefield
                            .iter_mut()
                            .find(|b| b.id == id)
                    {
                        b.until_end_power = b.until_end_power.saturating_add(power);
                        b.until_end_toughness = b.until_end_toughness.saturating_add(toughness);
                    }
                }
                Effect::Prevent(n) => self.add_shield(target, n),
                Effect::GainLife(n) => self.change_life_from_ability(caster, i32::from(n), caster),
                Effect::ResetStartingLife => {
                    self.set_life_from(caster, self.player(caster).starting_life, Some(caster));
                }
                Effect::LookAtHand => {
                    if let Target::Player(player) = target
                        && player != caster
                    {
                        self.priority_barrier("Information revealed");
                        let turn = self.turn;
                        for c in &mut self.player_mut(player).hand {
                            c.seen_in_hand_by = Some((caster, turn));
                        }
                    }
                }
                Effect::ControlNextTurn => {
                    if let Target::Player(player) = target {
                        self.control_next_turn(caster, player);
                    }
                }
                Effect::Draw(n) => self.draw_cards(caster, n),
                Effect::DrawForDiscards(amount) => {
                    self.draw_many(caster, amount.count(self, caster, target));
                }
                Effect::Bolster(count) => self.resolve_bolster(caster, count, selection)?,
                Effect::Seek(rule, follow_up) => {
                    let cards = self.seek(caster, rule, card.x_paid);
                    match follow_up {
                        Some(seek::FollowUp::Battlefield { tapped, kicked })
                            if !kicked || card.times_kicked > 0 =>
                        {
                            self.put_sought_onto_battlefield(caster, &cards, tapped);
                        }
                        Some(seek::FollowUp::Redraw) => {
                            self.redraw_sought(caster, &cards, rule, card.x_paid, selection)
                        }
                        _ => {}
                    }
                }
                Effect::SeekBranch(branch) => {
                    self.resolve_seek_branch(caster, branch, card.x_paid, card.cast_mana)
                }
                Effect::NoMaximumHandSize => self.add_source_effect(
                    caster,
                    player_effect::PlayerEffect::UnlimitedHand,
                    card.game_id.map(|id| (card.name, id)),
                    card.edition,
                ),
                Effect::PlaceFromHand(placement) => {
                    if !placement.kicked || card.times_kicked > 0 {
                        let chooser = match &hand_choice {
                            Some(HandChoice::Placement(choose)) => Some(*choose),
                            _ => None,
                        };
                        self.place_from_hand(caster, placement, card.x_paid, chooser)?;
                    }
                }
                Effect::AdditionalLandPlays(n) => self.add_source_effect(
                    caster,
                    player_effect::PlayerEffect::AdditionalLandPlays(n),
                    card.game_id.map(|id| (card.name, id)),
                    card.edition,
                ),
                Effect::ChooseCreatureType(rule) => rule.resolve(self, caster, selection),
                Effect::VariableDraw { targeted, amount } => {
                    let who = if targeted {
                        let Target::Player(who) = target else {
                            return Err("draw requires a player target");
                        };
                        who
                    } else {
                        caster
                    };
                    let draws = amount.count(card.x_paid, self.player(who).library.len());
                    self.draw_many(who, draws);
                }
                Effect::LoseHalfTargetLife => {
                    if let Target::Player(who) = target {
                        self.lose_half_life(who, true);
                    }
                }
                Effect::TargetSacrificesCreature => {
                    if let Target::Player(seat) = target {
                        let chosen = match selection {
                            ResolutionChoice::SacrificeCreature(id) => Some(id),
                            _ => None,
                        };
                        self.sacrifice_chosen_creature(seat, chosen);
                    }
                }
                Effect::DrawPlayer(n) => {
                    if let Target::Player(who) = target {
                        self.draw_cards(who, n);
                    }
                }
                Effect::Mill { amount, targeted } => {
                    let seat = if targeted {
                        let Target::Player(seat) = target else {
                            return Err("mill requires a player target");
                        };
                        seat
                    } else {
                        caster
                    };
                    self.mill(seat, usize::from(amount));
                }
                Effect::RecoverMilledPermanent {
                    amount,
                    subtype,
                    token,
                } => {
                    let pick = match selection {
                        ResolutionChoice::MilledPermanent(choose) => choose,
                        _ => &|cards: &[&Card]| {
                            cards
                                .iter()
                                .enumerate()
                                .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
                                .map(|(i, _)| i)
                        },
                    };
                    let recovered_subtype = self
                        .mill_and_recover(caster, amount, Card::is_permanent_card, pick)?
                        .is_some_and(|c| c.has_type(subtype));
                    if recovered_subtype
                        || self
                            .player(caster)
                            .battlefield
                            .iter()
                            .any(|b| b.card.has_type(subtype))
                    {
                        self.make_tokens(caster, card.edition, token, card.x_paid)?;
                    }
                }
                Effect::ExtractAfterEvidence => {
                    if evidence_collected {
                        self.extract_after_evidence(caster, selection)?;
                    }
                }
                Effect::StripAndDestroyUpToX => self.strip_and_destroy_up_to(card.x_paid),
                Effect::DestroyAllLands => self.move_permanents_to_graveyard(|b, events| {
                    b.card.is_land() && b.would_be_destroyed(true, events)
                }),
                Effect::DestroyAllCreatures { no_regeneration } => {
                    self.destroy_all_creatures(!no_regeneration)
                }
                Effect::DestroyAllPermanents {
                    kinds,
                    no_regeneration,
                } => {
                    self.move_permanents_to_graveyard(|body, events| {
                        zone::permanent_matches_sweep(body, kinds)
                            && body.would_be_destroyed(!no_regeneration, events)
                    });
                }
                Effect::GainLifeIfOptionalCostPaid(life) => {
                    if optional_cost_paid {
                        self.change_life_from_ability(caster, i32::from(life), caster);
                    }
                }
                Effect::DestroyWithRevolt { .. } => {
                    if let Target::Creature { controller, id } = target
                        && self
                            .player(controller)
                            .battlefield
                            .iter()
                            .find(|b| b.id == id)
                            .is_some_and(|b| card.destruction_condition_met(b, self.revolt(caster)))
                    {
                        self.destroy_target(target, true);
                    }
                }
                Effect::DestroyNonblack
                | Effect::DestroyCreature
                | Effect::DestroyCreatureUpTo(_)
                | Effect::DestroyMatchingPermanent { .. }
                | Effect::DestroyNonblackNoRegeneration { .. } => self.destroy_target(
                    target,
                    !matches!(
                        effect,
                        Effect::DestroyNonblackNoRegeneration { .. }
                            | Effect::DestroyMatchingPermanent {
                                regenerate: false,
                                ..
                            }
                    ),
                ),
                Effect::AffectNamedGroup(rule) => {
                    rule.resolve(self, caster, card.edition, target)?
                }
                Effect::ExileGraveyard { .. } => {
                    self.exile_target_in_graveyard(target);
                }
                Effect::ExilePlayerGraveyard(rule) => {
                    if let Target::Player(player) = target {
                        rule.resolve(self, caster, player, None);
                    }
                }
                Effect::ShuffleGraveyardCreatures => {
                    if let Target::Player(seat) = target {
                        self.shuffle_graveyard_creatures(seat);
                    }
                }
                Effect::Proliferate => self.proliferate_for_ai(caster)?,
                Effect::PoisonOpponent(n) => self.give_poison(caster.opponent(), n, true),
                Effect::BouncePermanent { .. } => self.bounce_nonland(target),
                Effect::DrawIfControlledTarget => {
                    if matches!(target, Target::Creature { controller, .. } if controller == caster)
                    {
                        self.draw_cards(caster, 1);
                    }
                }
                Effect::WarpPermanent => self.warp_permanent(target),
                Effect::AirbendNonland => self.exile_airbent_targets(
                    &[target],
                    card.game_id.map(|id| (card.name, id)),
                    card.edition,
                ),
                Effect::OfferChainCopy => {
                    if let (Target::Creature { controller, .. }, Some(original)) =
                        (target, &chain_original)
                    {
                        self.offer_chain_copy(controller, original, &selection);
                    }
                }
                Effect::OfferFreeChainCopy(rule) => {
                    if let Some(original) = &chain_original {
                        self.offer_free_chain_copy(original, rule, selection)?;
                    }
                }
                Effect::OfferDiscardToCopy => {
                    if let Some(original) = &chain_original {
                        self.offer_discard_to_copy(original, selection)?;
                    }
                }
                Effect::OfferPaidCopy(cost) => {
                    if let Some(original) = &chain_original {
                        self.offer_paid_copy(original, cost, &selection);
                    }
                }
                Effect::ReturnXNonlands => {
                    self.return_targeted_permanents(caster, &card, &permanent_targets)
                }
                Effect::PhaseControlledPermanents => self.phase_all_controlled(caster),
                Effect::FreezeLifeUntilNextTurn => {
                    self.player_mut(caster).life_frozen_until_next_turn = true
                }
                Effect::ProtectPlayerUntilNextTurn => {
                    self.player_mut(caster).protected_until_next_turn = true
                }
                Effect::PhaseControlledNonlands => {
                    self.phase_controlled_nonlands(caster, &card, &permanent_targets);
                }
                Effect::ReturnPermanentsAndDraw => {
                    self.return_permanents_and_draw(caster, &card, &permanent_targets)
                }
                Effect::Beseech => self.beseech(
                    caster,
                    bargained,
                    match selection {
                        ResolutionChoice::Beseech(depth, cast) => Some((depth, cast)),
                        _ => None,
                    },
                )?,
                Effect::PreventCasting { targeted } => {
                    let affected = if targeted {
                        let Target::Player(seat) = target else {
                            return Err("expected restricted player");
                        };
                        seat
                    } else {
                        caster.opponent()
                    };
                    self.add_source_effect(
                        caster,
                        player_effect::PlayerEffect::CannotCast(affected),
                        card.game_id.map(|id| (card.name, id)),
                        card.edition,
                    );
                }
                Effect::PreventAttacksIfKicked => {
                    if card.times_kicked > 0 {
                        self.add_source_effect(
                            caster,
                            player_effect::PlayerEffect::NoAttacks,
                            card.game_id.map(|id| (card.name, id)),
                            card.edition,
                        );
                    }
                }
                Effect::MnemonicBetrayal => self.mnemonic_betrayal(caster),
                Effect::TransformCreaturesOfType(kind) => self.transform_creatures_of_type(kind),
                Effect::AwakenLand {
                    counters,
                    types,
                    name,
                } => {
                    if let Target::Creature { controller, id } = target {
                        self.put_plus_counters(caster, controller, id, counters);
                        self.resolve_animation(
                            depths::PermanentRef { controller, id },
                            std::sync::Arc::new(animation::Animation {
                                types,
                                name: Some(name),
                                permanent: true,
                                keywords: Keywords {
                                    haste: true,
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        );
                    }
                }
                Effect::CopyChosenCreatureUntilCleanup => {
                    if let Target::Creature { controller, id } = target {
                        self.resolve_temporary_copy(
                            caster,
                            depths::PermanentRef { controller, id },
                            selection,
                        );
                    }
                }
                Effect::PreventCombatDamage => self.add_source_effect(
                    caster,
                    player_effect::PlayerEffect::PreventCombatDamage,
                    card.game_id.map(|id| (card.name, id)),
                    card.edition,
                ),
                Effect::PreventNonWolfCombatDamage => self.add_source_effect(
                    caster,
                    player_effect::PlayerEffect::PreventNonWolfCombatDamage,
                    card.game_id.map(|id| (card.name, id)),
                    card.edition,
                ),
                Effect::BonusLandMana(rule) => self.add_source_effect(
                    caster,
                    player_effect::PlayerEffect::BonusLandMana(rule),
                    card.game_id.map(|id| (card.name, id)),
                    card.edition,
                ),
                Effect::ShamansTrance => self.add_source_effect(
                    caster,
                    player_effect::PlayerEffect::ShamansTrance,
                    card.game_id.map(|id| (card.name, id)),
                    card.edition,
                ),
                Effect::GrantChannelMana(floor) => self.add_source_effect(
                    caster,
                    player_effect::PlayerEffect::ChannelMana(floor),
                    card.game_id.map(|id| (card.name, id)),
                    card.edition,
                ),
                Effect::ReplayOpposingSpell => {
                    self.replay_opposing_spell(caster, target, selection)?
                }
                Effect::PlayFromGraveyard => self.player_mut(caster).play_from_graveyard = true,
                Effect::LoseTargetLife(n) => {
                    if let Target::Player(seat) = target {
                        self.change_life(seat, -i32::from(n));
                    }
                }
                Effect::LoseLife(n) => self.change_life(caster, -i32::from(n)),
                Effect::DrainOpponentsForDoubleX => {
                    let mut lost = 0i32;
                    for seat in self.seat_order_from(caster).skip(1) {
                        if !self.allied(caster, seat)
                            && self.player_result(seat) == Some(PlayerResult::Playing)
                        {
                            let before = self.player(seat).life;
                            self.change_life_from_ability(
                                seat,
                                -2 * i32::from(card.x_paid),
                                caster,
                            );
                            lost = lost.saturating_add(
                                before.saturating_sub(self.player(seat).life).max(0),
                            );
                        }
                    }
                    self.change_life_from_ability(caster, lost, caster);
                }
                Effect::EachLosesLife(n) => {
                    for seat in self.turn_order() {
                        if self.player_result(seat) == Some(PlayerResult::Playing) {
                            self.change_life_from_ability(seat, -i32::from(n), caster);
                        }
                    }
                }
                Effect::ShowAndTell => self.show_and_tell(match selection {
                    ResolutionChoice::ShowAndTell(ids) => Some(ids),
                    _ => None,
                }),
                Effect::LivingDeath => self.living_death(),
                Effect::ReturnFromGraveyards(rule) => self.return_from_graveyards(caster, rule),
                Effect::Exhume => self.exhume(match selection {
                    ResolutionChoice::Exhume(ids) => ids,
                    _ => self.exhume_choices(),
                }),
                Effect::LibraryTutor(rule) => self.library_tutor(
                    caster,
                    rule,
                    card.display_name(),
                    match selection {
                        ResolutionChoice::LibraryTutor(pile, selected) => Some((pile, selected)),
                        _ => None,
                    },
                ),
                Effect::RevealMatchTutor => self.reveal_match_tutor(caster, card.name, selection),
                Effect::Wish(kind) => self.wish(caster, kind, selection),
                Effect::SearchGraveyardFuel => self.entomb(
                    caster,
                    match selection {
                        ResolutionChoice::GraveyardFuel(depth) => depth,
                        _ => self.entomb_choice(caster),
                    },
                ),
                Effect::Reanimate(rule) if rule.requires_distinct_mana_values() => self
                    .reanimate_targets(
                        caster,
                        rule,
                        card.x_paid,
                        graveyard_targets.iter().copied(),
                    ),
                Effect::Reanimate(rule) => self.reanimate(caster, rule, target),
                Effect::BottomResolvingSpell | Effect::ShuffleResolvingSpell => {}
                Effect::MoveCreature(to) => self.remove_target(target, to),
                Effect::SetFace(effect) => self.resolve_face_effect(effect, target),
                Effect::ExileChosenCreatureAndGraveyard => {
                    let Target::Player(affected) = target else {
                        unreachable!()
                    };
                    self.exile_chosen_creature_and_graveyard(affected, selection);
                }
                Effect::ExileDamageDealer => self.remove_target(target, Destination::Exile),
                Effect::DestroyDamageDealers => self.destroy_damage_dealers(caster),
                Effect::CopyInstantOrSorcery => {
                    if let Target::Spell(original) = target {
                        let choices = if let ResolutionChoice::CopyOf(choices) = selection {
                            Some(choices)
                        } else {
                            None
                        };
                        self.push_targeted_copy(caster, original, choices);
                    }
                }
                Effect::ReturnSpellOrPermanent(_) => match target {
                    Target::Spell(id) => self.move_spell_from_stack(id, Destination::Hand),
                    _ => self.remove_target(target, Destination::Hand),
                },
                Effect::GainTargetControllerLife(amount) => {
                    let (controller, power, toughness) =
                        last_known.expect("validated creature target");
                    let n = match amount {
                        LifeAmount::Literal(n) => n,
                        LifeAmount::Power => power,
                        LifeAmount::Toughness => toughness,
                    };
                    self.change_life_from_ability(controller, i32::from(n), caster);
                }
                Effect::NameNonland => {}
                Effect::ConsultNamedLibrary(skip) => {
                    self.consult_named_library(caster, skip, choice.map(|named| named.name));
                }
                Effect::RevealDiscard(rule) => {
                    if let Target::Player(seat) = target {
                        if rule.reveals(card.cast_mana) {
                            let selected = if let ResolutionChoice::RevealedDiscard(i) = selection {
                                Some(i)
                            } else {
                                None
                            };
                            self.revealed_discard(caster, seat, rule, selected)?;
                        } else {
                            self.resolve_discard_amount(
                                seat,
                                DiscardAmount::Fixed(1),
                                0,
                                &mut hand_choice,
                            )?;
                        }
                    }
                }
                Effect::DiscardNamed => {
                    let Target::Player(victim) = target else {
                        unreachable!("validated discard target")
                    };
                    let name = choice
                        .map(|c| c.name)
                        .or_else(|| self.named_discard_name(caster, Some(&card), target))
                        .unwrap_or(card.name);
                    self.priority_barrier("Information revealed");
                    self.log.push(GameLogEntry::NamedCard {
                        player: caster,
                        name: name.to_owned(),
                    });
                    let turn = self.turn;
                    for revealed in &mut self.player_mut(victim).hand {
                        revealed.seen_in_hand_by = Some((victim.opponent(), turn));
                    }
                    let discarded = self
                        .player_mut(victim)
                        .hand
                        .extract_if(.., |c| c.is_named(name))
                        .collect::<Vec<_>>();
                    self.discard_many(victim, discarded);
                }
                Effect::Amass(rule) => self.amass(caster, card.edition, rule, selection)?,
                Effect::TemporaryCopiesPaidX => {
                    let Target::Creature { controller, id } = target else {
                        unreachable!()
                    };
                    let original = self
                        .permanent_by_ref(depths::PermanentRef { controller, id })
                        .expect("validated copy target");
                    self.create_token_copies(
                        caster,
                        original.copyable_card().copy_characteristics(),
                        copy_tokens::CopyEffect::GrantedHasteSacrifice,
                        usize::from(card.x_paid),
                    )?;
                }
                Effect::OpenAttractions(n) => self.open_attractions(caster, n),
                Effect::FlipCoin(index) => {
                    let source =
                        control::Visit::from_card(&card).ok_or("missing coin flip spell ID")?;
                    self.resolve_coin_effect(
                        phase_trigger::ActionContext {
                            source,
                            controller: caster,
                            active: self.active,
                            edition: card.edition,
                            damage: self.spell_damage_source(caster, &card, id),
                        },
                        &card.spell_flips[index],
                        selection,
                    )?;
                }
                Effect::RollDice(index) => self.resolve_dice_plan(
                    caster,
                    None,
                    card.edition,
                    &card.spell_rolls[index],
                    &mut |game, seat, rule| {
                        selection.dice_choices().select_library(
                            game,
                            seat,
                            rule,
                            library_choices.as_mut().and_then(Iterator::next),
                        )
                    },
                    dice::RollOptions {
                        x: card.x_paid,
                        treasure: card.cast_mana.treasure_count(),
                        ignore: selection.dice_choices().ignore,
                    },
                )?,
                Effect::CreateTokens(effect) => {
                    self.make_tokens(caster, card.edition, effect, card.x_paid)?;
                }
                Effect::Investigate {
                    amount,
                    target_controller,
                } => {
                    let investigator = if target_controller {
                        match target {
                            Target::Creature { controller, .. } => Some(controller),
                            Target::Spell(id) => self.spell(id).map(|spell| spell.caster),
                            _ => None,
                        }
                    } else {
                        Some(caster)
                    };
                    if let Some(seat) = investigator {
                        self.investigate(seat, card.edition, usize::from(amount))?;
                    }
                }
                Effect::PutCountersOnControlledCreatures(count) => {
                    let ids: Vec<_> = self
                        .player(caster)
                        .battlefield
                        .iter()
                        .filter(|b| b.power_toughness().is_some())
                        .map(|b| b.id)
                        .collect();
                    for id in ids {
                        self.put_plus_counters(caster, caster, id, count);
                    }
                }
                Effect::ExtraTurnWithEndLoss => self.pending_extra.push((caster, true)),
                Effect::ExtraTurns(n) => self
                    .pending_extra
                    .extend(std::iter::repeat_n((caster, false), usize::from(n))),
            }
        }
        if card.permanent != Permanent::Plain && card.spell.is_empty() {
            card.is_token |= copied;
            let room_view = card.room_view;
            let x = card.x_paid;
            let origin = counters::EntryOrigin::Stack {
                from_hand: cast_from_hand && !copied,
                from_graveyard: cast_from_graveyard && !copied,
                bloodthirst_granted,
            };
            let mut entry = self.prepare_entry(caster, card, origin, false, Some(selection));
            if entry.card.aura.is_some() && target != Target::None {
                if let Target::Creature { controller, id } = target {
                    entry.enchanted = Some(depths::PermanentRef { controller, id });
                }
                if let Target::Player(player) = target {
                    entry.enchanted_player = Some(player);
                }
                entry.enchanted_graveyard = cauldron::GraveyardCard::from_target(target);
            }
            match selection {
                ResolutionChoice::Color(color) => {
                    entry.chosen = Some(cast_restriction::Chosen::Color(color))
                }
                ResolutionChoice::Name(c) => {
                    entry.chosen = Some(cast_restriction::Chosen::Name(c.name.into()))
                }
                _ => {}
            }
            let discard = match selection {
                ResolutionChoice::DiscardLandForEntry(index) => Some(index),
                _ => None,
            };
            let Some(entry) = self.admit_entry(caster, entry, origin, discard) else {
                self.check_losses();
                return Ok(());
            };
            let land = entry.card.is_land();
            self.player_mut(caster).enter_prepared(entry);
            if let Some(origin) = self
                .player_mut(caster)
                .battlefield
                .last_mut()
                .and_then(|b| b.copy_origin_to_exile.take())
            {
                self.pending_triggers[caster as usize].push(StackItem::ExileCopyOrigin(origin));
            }
            if matches!(mana, SpellMana::Evoke(_)) {
                let body = self.player_mut(caster).battlefield.last_mut().unwrap();
                body.evoked = true;
                let id = body.id;
                let host = self.player(caster).battlefield.last().unwrap();
                let copies = self
                    .zone_trigger_modifiers(zone_triggers::Event::Entry, &[])
                    .single(caster, true, caster, host);
                self.pending_triggers[caster as usize].extend(std::iter::repeat_n(
                    StackItem::SacrificePermanent(caster, id),
                    copies,
                ));
            }
            let host = self.player(caster).battlefield.last().unwrap();
            if !copied
                && (host.card.ring.cast_protection
                    || host.card.cast_entry_wheel.is_some()
                    || host.card.cast_mass_return
                    || host.card.cast_library_cut.is_some()
                    || host.card.cast_graveyard_copies.is_some())
            {
                let copies = self
                    .zone_trigger_modifiers(zone_triggers::Event::Entry, &[])
                    .single(caster, true, caster, host);
                let wheel = host.card.cast_entry_wheel;
                let cut = host.card.cast_library_cut;
                let copy_limit = host.card.cast_graveyard_copies;
                let mass_return = host
                    .card
                    .cast_mass_return
                    .then(|| control::Visit::of(host))
                    .flatten();
                let protect = host.card.ring.cast_protection;
                if let Some(source) = mass_return {
                    self.pending_triggers[caster as usize].extend(std::iter::repeat_n(
                        StackItem::CastMassReturn(caster, source),
                        copies,
                    ));
                }
                if protect {
                    self.pending_triggers[caster as usize].extend(std::iter::repeat_n(
                        StackItem::ProtectPlayer(caster),
                        copies,
                    ));
                }
                if let Some(limit) = copy_limit {
                    let trigger = graveyard_spell_copies::Pending::new(caster, limit);
                    self.pending_triggers[caster as usize].extend(std::iter::repeat_n(
                        StackItem::GraveyardSpellCopies(Box::new(trigger)),
                        copies,
                    ));
                }
                if let Some(keep) = cut {
                    self.pending_triggers[caster as usize]
                        .extend(std::iter::repeat_n(StackItem::CutLibraries(keep), copies));
                }
                if let Some(count) = wheel {
                    self.pending_triggers[caster as usize].extend(std::iter::repeat_n(
                        StackItem::ShuffleHandAndGraveyard(caster, count),
                        copies,
                    ));
                }
            }
            if let Some(to) = mana.end_step_destination() {
                // Forge's riot preview evaluates the entering card before this cast takes effect.
                self.player_mut(caster)
                    .battlefield
                    .last_mut()
                    .unwrap()
                    .delayed_cast = Some((id, mana));
                self.end_step_casts.push((caster, id, to));
            }
            let id = self.player(caster).battlefield.last().unwrap().id;
            self.finish_entries_from(caster, 1, land, x, !copied, None);
            if let rooms::View::Casting(door) = room_view {
                self.queue_door_unlock(
                    depths::PermanentRef {
                        controller: caster,
                        id,
                    },
                    door,
                );
            }
        } else {
            if card.spell.contains(&Effect::ShuffleResolvingSpell) {
                let owner = card.owner.unwrap_or(caster);
                if copied || exile_on_leave {
                    if !copied {
                        self.move_card(owner, card, Destination::Exile);
                    }
                    self.shuffle_library(owner);
                } else {
                    self.move_card(owner, card, Destination::ShuffleIntoLibrary);
                }
            } else if !copied {
                if card.spell.contains(&Effect::MnemonicBetrayal)
                    || card.spell.contains(&Effect::ExileResolvingSpell)
                {
                    self.move_card(caster, card, Destination::Exile);
                } else if !exile_on_leave && card.spell.contains(&Effect::BottomResolvingSpell) {
                    self.move_card(caster, card, Destination::Library(-1));
                } else {
                    self.finish_spell(
                        caster,
                        card,
                        exile_on_leave,
                        exile_instead_of_graveyard,
                        Some(id),
                        cast_from_hand,
                    );
                }
            }
        }
        self.check_losses();
        Ok(())
    }
}

impl<'a> Game<'a> {
    fn finish_spell(
        &mut self,
        seat: Seat,
        card: Card<'a>,
        exile_on_leave: bool,
        exile_instead_of_graveyard: bool,
        resolved: Option<u64>,
        cast_from_hand: bool,
    ) {
        if exile_on_leave {
            self.move_card(seat, card, Destination::Exile);
        } else if resolved.is_some() && card.is_adventure_spell() {
            self.send_on_adventure(seat, card);
        } else if resolved.is_some() && card.is_omen_spell() {
            self.move_card(seat, card, Destination::ShuffleIntoLibrary);
        } else if resolved.is_some_and(|id| self.return_resolving_spell(seat, id)) {
            self.move_card(seat, card, Destination::Hand);
        } else if resolved.is_some()
            && cast_from_hand
            && card.rebound
            && card.owner.unwrap_or(seat) == seat
        {
            self.exile_for_rebound(seat, card);
        } else if exile_instead_of_graveyard {
            self.move_card(seat, card, Destination::Exile);
        } else {
            self.send_to_graveyard(seat, card);
        }
    }
    fn main_with_priority(&self) -> bool {
        self.outcome == Outcome::InProgress
            && matches!(self.phase, Phase::Main1 | Phase::Main2)
            && self.stack.is_empty()
    }
    fn main_with_priority_for(&self, seat: Seat) -> bool {
        self.is_player_turn(seat) && self.main_with_priority()
    }
    pub fn can_play_land(&self) -> bool {
        self.can_play_land_for(self.active)
    }
    fn can_play_land_for(&self, seat: Seat) -> bool {
        self.main_with_priority_for(seat) && self.player(seat).remaining_land_plays() > 0
    }
    pub fn play_land(&mut self, index: usize) -> Result<(), &'static str> {
        self.play_default_land(LandOrigin::Hand(index))
    }

    pub fn play_land_from_top(&mut self) -> Result<(), &'static str> {
        self.play_default_land(LandOrigin::LibraryTop)
    }
    pub fn play_graveyard_land(&mut self, id: u64) -> Result<(), &'static str> {
        self.play_land_from_graveyard(self.active, id)
    }
    pub fn play_land_from_graveyard(&mut self, owner: Seat, id: u64) -> Result<(), &'static str> {
        self.play_default_land(LandOrigin::Graveyard {
            owner,
            id,
            grant: None,
        })
    }
    /// Indices of cards in hand with a legal land play, cast, or cycling activation.
    /// Like Forge's priority-window scan, expiry conservatively includes the unvisited cards.
    pub fn actionable_hand(&self, seat: Seat, timeout: std::time::Duration) -> Vec<usize> {
        if self.outcome != Outcome::InProgress {
            return Vec::new();
        }
        let player = self.player(seat);
        let started = std::time::Instant::now();
        let mut indices: Vec<_> = (0..player.hand.len()).collect();
        indices.sort_by_key(|&i| player.hand[i].cost.remaining());
        indices.retain(|&i| {
            if started.elapsed() >= timeout {
                return true;
            }
            let card = &player.hand[i];
            if card.first_land_face().is_some() && self.can_play_land_for(seat) {
                return true;
            }
            if card.hand_exile_mana.is_some() {
                return true;
            }
            if card.cycling.is_some() && self.can_cycle_hand_card(seat, i) {
                return true;
            }
            if card.suspend.is_some() && self.suspend_payment(seat, i).is_some() {
                return true;
            }
            if self.actionable_hand_spell(seat, i) {
                return true;
            }
            if card.split_name().is_some() {
                return split_card::Half::ALL.into_iter().any(|half| {
                    let mut preview = self.clone();
                    preview
                        .select_split_half(seat, CastFrom::Hand(i), half)
                        .is_ok()
                        && preview.actionable_hand_spell(seat, i)
                });
            }
            if card.secondary_spell().is_none() {
                return false;
            }
            let mut preview = self.clone();
            preview
                .select_secondary_for_cast(
                    seat,
                    CastFrom::Hand(i),
                    card.adventure_spell().is_some(),
                )
                .is_ok()
                && preview.actionable_hand_spell(seat, i)
        });
        indices
    }
    fn actionable_hand_spell(&self, seat: Seat, i: usize) -> bool {
        let card = &self.player(seat).hand[i];
        if !card.is_castable_spell() {
            return false;
        }
        let creatures = [Seat::One, Seat::Two].into_iter().flat_map(|controller| {
            self.player(controller)
                .battlefield
                .iter()
                .map(move |b| Target::Creature {
                    controller,
                    id: b.id,
                })
        });
        let spells = self.stack.iter().filter_map(|item| match item {
            StackItem::Spell(s) => Some(Target::Spell(s.id)),
            _ => None,
        });
        [
            Target::None,
            Target::Player(seat),
            Target::Player(seat.opponent()),
        ]
        .into_iter()
        .chain(creatures)
        .chain(spells)
        .chain(self.abilities_on_stack().map(|a| Target::Ability(a.id)))
        .find_map(|target| {
            let x = u16::from(
                card.cost.x_symbols % 2 == 1 && self.protected_from_spell_quality(target, card, 0),
            );
            self.valid_target_at_x(seat, card, target, x)
                .then_some((target, x))
        })
        .is_some_and(|(target, x)| {
            self.payment_from_x(seat, CastFrom::Hand(i), target, x, true)
                .is_ok()
        })
    }
    pub(crate) fn payment_from(
        &self,
        source: CastFrom,
        target: Target,
    ) -> Result<PaymentPlan, &'static str> {
        let x = if source
            .card_in(self, self.active)
            .is_some_and(|c| c.bounce_exact_x() == Some(true) || c.converge_removal())
        {
            self.ai_x(source, target)
        } else {
            0
        };
        self.payment_from_x(self.active, source, target, x, true)
    }
    pub fn can_pay_ai_spell(&self, seat: Seat, source: CastFrom, target: Target, x: u16) -> bool {
        self.payment_from_x(seat, source, target, x, true).is_ok()
    }

    /// Validate a hand cast that requires neither X nor a separate mode or division choice.
    pub(crate) fn can_cast_printed_hand_spell(
        &self,
        seat: Seat,
        index: usize,
        target: Target,
    ) -> bool {
        self.player(seat).hand.get(index).is_some_and(|card| {
            card.is_castable_spell()
                && card.cost.x_symbols == 0
                && card.choice_spec().is_none()
                && card.divided_damage().is_none()
                && card.room.is_none()
        }) && self
            .payment_for_cast(
                seat,
                CastFrom::Hand(index),
                target,
                CastCosts {
                    mana: SpellMana::Printed,
                    ..Default::default()
                },
            )
            .is_ok()
    }

    pub(crate) fn payment_from_x(
        &self,
        active: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        ai: bool,
    ) -> Result<PaymentPlan, &'static str> {
        if ai
            && let Target::Graveyard {
                owner,
                first,
                second,
            } = target
            && let Some(card) = source.card_in(self, active)
            && card.reanimation().is_some()
            && let Some(problem) = self
                .player(owner)
                .graveyard
                .iter()
                .filter(|c| {
                    c.graveyard_id == Some(first) || second.is_some() && c.graveyard_id == second
                })
                .find_map(|c| self.reanimation_target_problem(active, card, c))
        {
            return Err(problem);
        }
        if ai
            && let Some(card) = source.card_in(self, active)
            && let Some(problem) = self
                .pact_problem(active, card, true)
                .or_else(|| self.consultation_cast_problem(active, card))
                .or_else(|| self.counter_wall_problem(card, source))
        {
            return Err(problem);
        }
        self.payment_for_cast(
            active,
            source,
            target,
            CastCosts {
                x,
                ai,
                discards: None,
                repeats: 0,
                ..Default::default()
            },
        )
    }
    /// Forge's full picker starts a simulation for an affordable Charm before choosing its modes.
    pub(crate) fn can_attempt_modal_cast(&self, seat: Seat, source: CastFrom) -> bool {
        self.payment_for_cast(
            seat,
            source,
            Target::None,
            CastCosts {
                ai: true,
                defer_mode_selection: true,
                ..Default::default()
            },
        )
        .is_ok()
    }
    fn payment_for_cast(
        &self,
        active: Seat,
        source: CastFrom,
        target: Target,
        costs: CastCosts,
    ) -> Result<PaymentPlan, &'static str> {
        let CastCosts {
            room_door,
            behold,
            tender,
            additional_choice,
            waive_hand_mana_cost,
            assembly_fallback,
            alternative_objects,
            face_down,
            escape_exiles,
            delve_exiles,
            evidence,
            x,
            ai,
            discards,
            repeats,
            kicks,
            second_kick,
            sacrifice,
            discount_sacrifices,
            preferred_land: _,
            bargain,
            blight,
            permanent_targets,
            graveyard_targets,
            division,
            modes,
            defer_mode_selection,
            phyrexian_choice,
            mana,
        } = costs;
        let p = self.player(active);
        let mask;
        let card = if face_down {
            let printed = self
                .morph_source(active, source)
                .ok_or("cannot use morph from this zone")?;
            mask = printed.morph_characteristics();
            &mask
        } else {
            source
                .card_for_mana(self, active, mana)
                .ok_or("missing card")?
        };
        let room_face;
        let card = if card.room.is_some() && !face_down {
            let Some(door) = room_door else {
                return self
                    .choose_room_payment(active, source, target, costs, card)
                    .map(|(_, plan)| plan);
            };
            let mut chosen = card.clone();
            chosen.set_room_view(rooms::View::Casting(door));
            room_face = chosen;
            &room_face
        } else if room_door.is_some() {
            return Err("expected Room spell");
        } else {
            card
        };
        if delve_exiles.is_some() && !card.delve {
            return Err("spell has no delve ability");
        }
        if ai && x == 0 && card.has_announced_counter_fee() {
            return Err("AI counter fee needs a positive X");
        }
        let per_creature_discount = u32::from(card.sacrifice_cost_reduction);
        if discount_sacrifices.is_some() && per_creature_discount == 0 {
            return Err("spell has no creature sacrifice discount");
        }
        if ai && let Some(problem) = p.donate_cast_problem(card) {
            return Err(problem);
        }
        let beheld = match (card.behold_exile, behold) {
            (Some(kind), None) => {
                return self
                    .behold_candidates(active, card, kind)
                    .into_iter()
                    .find_map(|id| {
                        self.payment_for_cast(
                            active,
                            source,
                            target,
                            CastCosts {
                                behold: Some(id),
                                ..costs
                            },
                        )
                        .ok()
                    })
                    .ok_or("no eligible card to behold and exile");
            }
            (Some(kind), Some(id)) => Some(
                self.behold_payment(active, card, kind, id)
                    .ok_or("invalid card to behold")?,
            ),
            (None, Some(_)) => return Err("spell has no behold cost"),
            (None, None) => None,
        };
        if ai && let Some(problem) = self.library_cut_problem(active, card) {
            return Err(problem);
        }
        let permanent_cost = if let SpellMana::Blitz(origin) = mana {
            Some(
                self.blitz_cost_for(active, card, origin, x)
                    .ok_or("no applicable blitz cost")?,
            )
        } else if mana == SpellMana::Warp {
            if !matches!(source, CastFrom::Hand(_)) {
                return Err("warp requires casting from hand");
            }
            Some(*card.warp_cost.as_deref().ok_or("no printed warp cost")?)
        } else {
            None
        };
        let alternative = if let SpellMana::Alternative(index) = mana {
            if face_down || !source.accepts_alternate_mana() {
                return Err("cannot combine alternative casting costs");
            }
            let rule = card
                .alternative_costs
                .get(index)
                .copied()
                .filter(|rule| rule.available(self, active, source))
                .ok_or("missing alternative cost")?;
            Some(rule)
        } else {
            None
        };
        if let Some((owner, id, count)) = source.escape_payment(card) {
            if !matches!(mana, SpellMana::Auto | SpellMana::Printed) || face_down {
                return Err("incompatible escape cost");
            }
            self.check_escape_payment(active, owner, id, count, escape_exiles)?;
        }
        let evoke = if let SpellMana::Evoke(exile) = mana {
            let cost = card.evoke_cost.as_deref().ok_or("no printed evoke cost")?;
            Some((cost, cost.payment(p, card, exile)?))
        } else {
            None
        };
        if (mana.end_step_destination().is_some() || evoke.is_some() || mana == SpellMana::Mutate)
            && (!source.accepts_alternate_mana()
                || mana == SpellMana::Dash && card.dash_cost.is_none()
                || mana == SpellMana::Mutate && card.mutate_cost.is_none()
                || face_down
                || matches!(source, CastFrom::Command(_)) && card.commander.is_none())
        {
            return Err("invalid alternative creature cast");
        }
        if self.outcome != Outcome::InProgress
            || self.phase == Phase::Restarted
            || (!waive_hand_mana_cost
                && !matches!(
                    source,
                    CastFrom::EffectExile(_)
                        | CastFrom::EffectGraveyard(_)
                        | CastFrom::EffectLibrary(_)
                        | CastFrom::EffectSideboard(_)
                )
                && !self.main_with_priority_for(active)
                && !card.has_type("Instant")
                && !self.can_cast_as_instant(active, source.zone_owner(active), card))
        {
            return Err("cannot cast now");
        }
        if matches!(source, CastFrom::Airbent(_))
            && (face_down || x != 0 || !matches!(mana, SpellMana::Auto | SpellMana::Printed))
        {
            return Err("airbending requires the fixed alternate mana cost");
        }
        let exiled_free = matches!(source, CastFrom::FreeExile { .. });
        if exiled_free
            && (face_down || x != 0 || !matches!(mana, SpellMana::Auto | SpellMana::WithoutMana))
        {
            return Err("exile permission requires casting without paying the mana cost");
        }
        let sideboard_free = matches!(source, CastFrom::EffectSideboard(_));
        if sideboard_free
            && (face_down || x != 0 || !matches!(mana, SpellMana::Auto | SpellMana::WithoutMana))
        {
            return Err("sideboard permission requires casting without paying the mana cost");
        }
        if matches!(source, CastFrom::Deferred(_))
            && (card.owner.is_some_and(|owner| owner != active)
                || card.deferred_on_turn.is_none_or(|t| t >= self.turn)
                || matches!(card.deferral.as_deref(), Some(deferral::Deferral::Plot(_)))
                    && !self.main_with_priority_for(active))
        {
            return Err("cannot cast a deferred card now");
        }
        if !defer_mode_selection
            && modes.is_none()
            && let Some(spec) = card
                .modal
                .as_ref()
                .filter(|s| s.costs != modal::Costs::None)
        {
            let mut payment = None;
            spec.visit_choices(self, active, card.colors, x, |choices| {
                payment = self
                    .payment_for_cast(
                        active,
                        source,
                        target,
                        CastCosts {
                            modes: Some(choices),
                            ..costs
                        },
                    )
                    .ok();
                payment.is_none()
            });
            return payment.ok_or("no payable mode combination");
        }
        if ai
            && !defer_mode_selection
            && modes.is_none()
            && card
                .choice_spec()
                .is_some_and(|spec| !spec.has_worthwhile_targets(self, active, card))
        {
            return Err("AI has no worthwhile targets for this spell");
        }
        let valid = match (card.choice_spec(), modes) {
            (Some(modal), Some(choices)) => {
                target == Target::None
                    && modal.valid_choices(self, active, card.colors, choices, x)
                    && choices
                        .iter()
                        .flat_map(|choice| &choice.targets)
                        .all(|&(target, _)| {
                            !self.protected_from_spell_quality(target, card, x)
                                && !matches!(target, Target::Graveyard { owner, first, .. }
                                    if card.graveyard_id == Some(first)
                                        && card.owner.unwrap_or(active) == owner)
                        })
            }
            (None, Some(_)) => false,
            (Some(_), None) if defer_mode_selection => target == Target::None,
            (_, None) => self.valid_spell_target_at_x(active, card, target, mana, x),
        };
        if !valid
            || card.bounce_exact_x().is_some() && !self.bounce_legal(active, card, target, Some(x))
            || !self.legal_permanent_targets(active, card, permanent_targets, x)
            || graveyard_targets.is_some_and(|targets| {
                !card
                    .reanimation()
                    .is_some_and(|rule| rule.valid_distinct_targets(self, active, x, targets))
            })
            || division.is_none() && card.damage_division().is_some_and(|(_, min, _)| min > 1)
            || division.is_some_and(|shares| !self.valid_damage_division(active, card, x, shares))
        {
            return Err("invalid target");
        }
        let allowed = if assembly_fallback {
            card.is_castable_spell()
        } else {
            self.permits_spell_at_x(active, card, source, x)
        };
        if !allowed {
            return Err("cannot cast this spell");
        }
        if let Some(rule) = alternative
            && alternative_objects.is_none()
        {
            let targeted_land = match target {
                Target::Creature { controller, id } if controller == active => Some(id),
                _ => None,
            };
            return rule
                .choose(p, card, ai, targeted_land, |ids| {
                    self.payment_for_cast(
                        active,
                        source,
                        target,
                        CastCosts {
                            alternative_objects: Some(ids),
                            ..costs
                        },
                    )
                    .ok()
                })
                .ok_or("cannot pay alternative cost");
        }
        if additional_choice.is_none() && !card.additional_costs.is_empty() {
            return (0..card.additional_costs.len())
                .find_map(|i| {
                    let mut plan = self
                        .payment_for_cast(
                            active,
                            source,
                            target,
                            CastCosts {
                                additional_choice: Some(i),
                                ..costs
                            },
                        )
                        .ok()?;
                    plan.additional_choice = Some(i);
                    Some(plan)
                })
                .ok_or("cannot pay any of the additional costs");
        }
        let fee = additional_choice
            .map(|i| {
                card.additional_costs
                    .get(i)
                    .copied()
                    .ok_or("invalid additional cost choice")
            })
            .transpose()?;
        let extra_discard = fee.map_or(0, AdditionalCost::discards);
        let extra_life = i32::from(fee.map_or(0, AdditionalCost::life));
        if extra_life > 0
            && (!p.can_pay_life(extra_life)
                || ai && p.life - extra_life < 4 && !self.loss_prevented(active))
        {
            return Err("cannot pay additional life cost");
        }
        let discard_count =
            usize::from(card.discard_cost) + mana.extra_discard(card) + extra_discard;
        if fee.is_some()
            && let Some(indices) = discards
        {
            discard::cost_indices(p.hand.len(), source, discard_count, indices)?;
        }
        if let Some(ids) = evidence {
            self.check_evidence(active, source, card, ids, costs.escape_exiles)?;
        }
        let evidence_exiles = evidence.unwrap_or_default();
        let default_escape = if card.delve
            && escape_exiles.is_none()
            && let Some((owner, spell, count)) = source.escape_payment(card)
        {
            self.choose_escape_payment(active, owner, spell, count, evidence_exiles)
        } else {
            Vec::new()
        };
        let delve_reserved = [evidence_exiles, escape_exiles.unwrap_or(&default_escape)];
        let blight_index = if let Some(id) = blight {
            if card.optional_blight.is_none() {
                return Err("spell has no blight cost");
            }
            Some(
                self.blightable_creature(active, id)
                    .ok_or("choose a controlled creature that can receive minus counters")?,
            )
        } else {
            None
        };
        if p.hand
            .len()
            .saturating_sub(usize::from(matches!(source, CastFrom::Hand(_))))
            < discard_count
        {
            return Err("not enough cards to discard");
        }
        if permanent_cost.is_some_and(|b| !p.can_pay_life(i32::from(b.life))) {
            return Err("cannot pay alternative life cost");
        }
        let mut additional = if repeats > 0 {
            let repeat: ManaCost = card
                .replicate
                .ok_or("spell has no replicate cost")?
                .parse()?;
            Some(repeat.multiplied(repeats).ok_or("mana cost overflow")?)
        } else {
            None
        };
        if let (Some(spec), Some(choices)) = (&card.modal, modes)
            && spec.costs != modal::Costs::None
        {
            let fee = spec.extra_cost(choices).ok_or("mode cost overflow")?;
            additional = Some(
                additional
                    .unwrap_or(ManaCost::ZERO)
                    .combined(fee)
                    .ok_or("mana cost overflow")?,
            );
        }
        if card.cost_per_extra_target {
            let count = division.map_or(usize::from(target != Target::None), <[_]>::len);
            let fee = u16::try_from(count.saturating_sub(1)).map_err(|_| "too many targets")?;
            additional = Some(
                additional
                    .unwrap_or(ManaCost::ZERO)
                    .combined(ManaCost::generic(fee))
                    .ok_or("mana cost overflow")?,
            );
        }
        if let Some(AdditionalCost::Mana(raw)) = fee {
            additional = Some(
                additional
                    .unwrap_or(ManaCost::ZERO)
                    .combined(raw.parse()?)
                    .ok_or("mana cost overflow")?,
            );
        }
        if kicks > 0 {
            let kicker = card.kicker.ok_or("spell has no kicker cost")?;
            if kicks > 1 && !kicker.multiple {
                return Err("cannot pay a single kicker twice");
            }
            let fee: ManaCost = kicker.cost.parse()?;
            let total = fee.multiplied(kicks).ok_or("mana cost overflow")?;
            additional = Some(
                additional
                    .unwrap_or(ManaCost::ZERO)
                    .combined(total)
                    .ok_or("mana cost overflow")?,
            );
        }
        if second_kick {
            let fee: ManaCost = card
                .second_kicker
                .ok_or("spell has no second kicker cost")?
                .parse()?;
            additional = Some(
                additional
                    .unwrap_or(ManaCost::ZERO)
                    .combined(fee)
                    .ok_or("mana cost overflow")?,
            );
        }
        let grant = if !face_down && !waive_hand_mana_cost && !sideboard_free && x == 0 {
            self.alternate_mana_for(active, source, card, mana)
        } else {
            None
        };
        let free = grant.is_some() || waive_hand_mana_cost || exiled_free || sideboard_free;
        if matches!(mana, SpellMana::WithoutMana | SpellMana::FromPermanent(_)) && !free {
            return Err("no permission to cast without paying mana");
        }
        if ai && card.discard_land_to_enter && !p.hand.iter().any(Card::is_land) {
            return Err("no land to discard for entry");
        }
        let sacrifices = source.sacrifices();
        if !sacrifices.is_empty() {
            let expected = if card.flashback_three_creatures {
                3
            } else {
                usize::from(card.flashback_sacrifice)
            };
            if x != 0
                || sacrifices.len() != expected
                || sacrifices.iter().enumerate().any(|(i, id)| {
                    sacrifices[..i].contains(id)
                        || !p.battlefield.iter().any(|b| {
                            b.id == *id && b.power_toughness().is_some() && b.can_be_sacrificed()
                        })
                })
            {
                return Err("invalid flashback cost");
            }
            let (total, extra) = p
                .adjusted_spell_cost(
                    card,
                    additional.unwrap_or(ManaCost::ZERO),
                    0,
                    Restrictions {
                        reserved_life: extra_life,
                        cast_from_outside_hand: true,
                        ..Default::default()
                    },
                )
                .ok_or("mana cost overflow")?;
            let (total, extra, delved) = p
                .apply_delve(
                    card,
                    total,
                    extra,
                    Restrictions {
                        delve_exiles,
                        delve_reserved,
                        ..Default::default()
                    },
                )
                .ok_or("invalid delve payment")?;
            return if total.remaining() != 0 || extra != 0 {
                let reserved: Vec<_> = p
                    .battlefield
                    .iter()
                    .enumerate()
                    .filter(|(i, b)| sacrifices.contains(&b.id) || Some(*i) == blight_index)
                    .map(|(i, _)| i)
                    .collect();
                p.pay_ability(
                    total,
                    extra,
                    Restrictions {
                        spell: card.prohibits_mana_for_cast.then_some(card),
                        no_sacrifice: &reserved,
                        reserved_life: extra_life,
                        protected_discards: discards.unwrap_or_default(),
                        extra_cards_to_keep: discard_count
                            .saturating_sub(discards.map_or(0, <[_]>::len)),
                        ..Default::default()
                    },
                )
                .map(|plan| plan.with_delve(delved))
                .ok_or("cannot pay additional spell cost")
            } else {
                Ok(PaymentPlan::default().with_delve(delved))
            };
        }
        if free
            && !waive_hand_mana_cost
            && mana == SpellMana::Auto
            && self.players.iter().any(|p| {
                p.battlefield
                    .iter()
                    .any(|b| b.card.spell_cast_counter == Some(CastCounter::NoColoredMana))
            })
            && let Ok(plan) = self.payment_for_cast(
                active,
                source,
                target,
                CastCosts {
                    mana: SpellMana::Printed,
                    ..costs
                },
            )
            && plan.spent_mana.has_color()
        {
            return Ok(plan);
        }
        let mut cost = if face_down {
            ManaCost::generic(3)
        } else if let Some(rule) = alternative {
            rule.mana
        } else if let Some(cost) = permanent_cost {
            cost.mana
        } else if let Some((cost, _)) = evoke {
            cost.mana
        } else if mana == SpellMana::Mutate {
            *card.mutate_cost.as_deref().expect("validated mutate cost")
        } else if mana == SpellMana::Dash {
            *card.dash_cost.as_deref().expect("validated dash cost")
        } else if free {
            ManaCost::ZERO
        } else {
            source.mana_cost(card).ok_or("no payable mana cost")?
        };
        if let Some(additional) = additional {
            cost = cost.combined(additional).ok_or("mana cost overflow")?;
        }
        if x != 0 && cost.x_symbols == 0 {
            return Err("spell has no X mana cost");
        }
        let tax = if matches!(source, CastFrom::Command(_)) {
            self.commander_tax(card)?
        } else {
            0
        };
        let mut reserved = None;
        let mut tap = false;
        let mut cost_reduction = 0;
        let sticker_life = source.sticker_life(self, active, card);
        if !p.can_pay_life(i32::from(sticker_life)) {
            return Err("cannot pay graveyard casting cost");
        }
        if source.is_flashback() && !p.can_pay_life(i32::from(card.flashback_life)) {
            return Err("cannot pay flashback life cost");
        }
        if let CastFrom::CreatureGraveyard { cost, .. } = source
            && let Some(id) = cost.creature()
        {
            let index = p
                .battlefield
                .iter()
                .position(|b| b.id == id)
                .ok_or("missing creature for graveyard cast")?;
            let power = self
                .creature_cast_power(active, index, cost)
                .ok_or("illegal creature for graveyard cast")?;
            reserved = Some(index);
            tap = matches!(cost, CreatureCastCost::Harmonize(_));
            if tap {
                cost_reduction = u32::from(power);
            }
        }
        let pitch = evoke.and_then(|(_, pitch)| pitch);
        let mut protected = std::borrow::Cow::Borrowed(discards.unwrap_or_default());
        let indices = alternative
            .map(|rule| rule.validate(p, card, alternative_objects.unwrap_or_default()))
            .transpose()?
            .unwrap_or_default();
        let objects = alternative.map_or(alternative_cost::Objects::None, |rule| rule.objects);
        let exile_indices = if matches!(objects, alternative_cost::Objects::ExileColor(_)) {
            indices.as_slice()
        } else {
            pitch.as_slice()
        };
        let mut exile_indices = std::borrow::Cow::Borrowed(exile_indices);
        if let Some(behold::Payment::Hand(index)) = beheld {
            if exile_indices.contains(&index) {
                return Err("duplicate card for exile costs");
            }
            exile_indices.to_mut().push(index);
        }
        for index in exile_indices.iter() {
            if protected.contains(index) {
                return Err("card cannot be exiled and discarded for the same spell");
            }
            protected.to_mut().push(*index);
        }
        if !exile_indices.is_empty()
            && p.hand.len()
                < exile_indices.len()
                    + usize::from(matches!(source, CastFrom::Hand(_)))
                    + discard_count
        {
            return Err("not enough cards for all hand costs");
        }
        // Returning a land also reserves it against sacrifice to a mana ability.
        let reserved_lands = matches!(objects, alternative_cost::Objects::Land { .. });
        let mut no_sacrifice = std::borrow::Cow::Borrowed(if reserved_lands {
            indices.as_slice()
        } else {
            reserved.as_slice()
        });
        if let Some(behold::Payment::Permanent(index)) = beheld {
            if no_sacrifice.contains(&index) {
                return Err("permanent reserved for another cost");
            }
            no_sacrifice.to_mut().push(index);
        }
        if let Some(index) = blight_index {
            no_sacrifice.to_mut().push(index);
        }
        let chosen_sacrifices = discount_sacrifices.unwrap_or_default();
        for &id in chosen_sacrifices {
            let index = p
                .battlefield
                .iter()
                .position(|body| {
                    body.id == id && body.card.has_type("Creature") && body.can_be_sacrificed()
                })
                .ok_or("sacrifice a creature you control")?;
            if no_sacrifice.contains(&index) {
                return Err("permanent reserved for another cost");
            }
            no_sacrifice.to_mut().push(index);
        }
        cost_reduction = cost_reduction.saturating_add(
            per_creature_discount
                .saturating_mul(u32::try_from(chosen_sacrifices.len()).unwrap_or(u32::MAX)),
        );
        let additional_life = extra_life
            + i32::from(sticker_life)
            + i32::from(if source.is_flashback() {
                card.flashback_life
            } else {
                0
            })
            + i32::from(evoke.map_or(0, |(rule, _)| rule.life))
            + i32::from(permanent_cost.map_or(0, |rule| rule.life))
            + i32::from(alternative.map_or(0, |rule| rule.life));
        if !p.can_pay_life(additional_life) {
            return Err("cannot pay combined spell life costs");
        }
        let limits = Restrictions {
            extra_cards_to_keep: extra_discard,
            protected_hand_card: match source {
                CastFrom::Hand(index) => Some(index),
                _ => None,
            },
            tender,
            ai_channel: ai.then(|| {
                p.command_mana_sources().any(|effect| {
                    crate::combo_catalog::Catalog::bundled()
                        .can_use_command_mana_for(self, active, effect, card)
                })
            }),
            reserved_life: additional_life + i32::from(ai),
            phyrexian_choice: if ai && card.ai_avoids_phyrexian_life {
                Some(&ManaCost::ZERO)
            } else {
                phyrexian_choice
            },
            no_sacrifice: &no_sacrifice,
            no_tap: if tap { reserved.as_slice() } else { &[] },
            cost_reduction,
            delve_exiles,
            delve_reserved,
            own_graveyard_or_exile: source.is_from_own_graveyard_or_exile(active),
            cast_from_outside_hand: !matches!(source, CastFrom::Hand(_)),
            spell_mana: mana,
            opponents_turn: !self.is_player_turn(active),
            protected_discards: &protected,
            protected_exile_count: exile_indices.len(),
            spend_as_any_type: source.grants_any_mana(self, card, active),
            ..Default::default()
        };
        let record_grant = |mut plan: PaymentPlan| {
            if !exile_indices.is_empty() {
                plan.hand_exiles.extend(exile_indices.iter().copied());
                plan.hand_exiles.sort_unstable();
            }
            if let alternative_cost::Objects::Land { destination, .. } = objects {
                plan.land_cost = Some((
                    destination,
                    alternative_objects.unwrap_or_default().to_vec(),
                ));
            }
            plan.beheld = behold;
            plan.discount_sacrifices
                .extend_from_slice(chosen_sacrifices);
            plan.limited_grant = grant.filter(|(_, limited)| *limited).map(|(host, _)| host);
            plan
        };
        if let Some(id) = bargain {
            if !card.keywords.bargain {
                return Err("spell has no bargain cost");
            }
            return p
                .sacrifice_payment(
                    card,
                    cost,
                    tax,
                    PaymentPolicy::Player,
                    (land_search::SacrificeKind::Bargain, Some(id)),
                    limits,
                )
                .map(record_grant)
                .ok_or("cannot pay selected bargain cost");
        }
        if let Some((kind, id)) = sacrifice {
            if card.sacrifice_kind() != Some(kind) {
                return Err("spell has no matching sacrifice cost");
            }
            return p
                .sacrifice_payment(
                    card,
                    cost,
                    tax,
                    PaymentPolicy::Player,
                    (kind, Some(id)),
                    limits,
                )
                .map(record_grant)
                .ok_or("cannot pay selected sacrifice");
        }
        let before_combat = self.active == active && self.phase == Phase::Main1;
        let hold_blockers = ai
            && (card.convoke || card.improvise)
            && !before_combat
            && (self.active == active
                || matches!(self.phase, Phase::Upkeep | Phase::Draw | Phase::Main1))
            && p.battlefield
                .iter()
                .any(|b| b.power_toughness().is_some() && !b.tapped);
        let held_blockers = if hold_blockers {
            crate::duel::likely_blockers(self, active)
        } else {
            Vec::new()
        };
        let extra_mana = tax
            .checked_add(u32::from(x) * u32::from(cost.x_symbols))
            .ok_or("mana cost overflow")?;
        let policy = if !ai {
            PaymentPolicy::Player
        } else if before_combat {
            PaymentPolicy::AiBeforeCombat
        } else {
            PaymentPolicy::AiOther
        };
        let pay = |limits: Restrictions<'_>| {
            p.spell_payment(card, cost, extra_mana, policy, &held_blockers, limits)
                .map(record_grant)
        };
        let pay_discounted = || {
            if discount_sacrifices.is_some() || per_creature_discount == 0 {
                return None;
            }
            let (adjusted, extra) = p.adjusted_spell_cost(card, cost, extra_mana, limits)?;
            let generic_due = extra.saturating_add(u32::from(adjusted.generic_component()));
            p.pay_with_creature_discount(
                per_creature_discount,
                generic_due,
                &no_sacrifice,
                ai,
                |objects, reduction| {
                    let reserved = if objects.is_empty() {
                        std::borrow::Cow::Borrowed(limits.no_sacrifice)
                    } else {
                        std::borrow::Cow::Owned([limits.no_sacrifice, objects].concat())
                    };
                    pay(Restrictions {
                        no_sacrifice: &reserved,
                        cost_reduction: limits.cost_reduction.saturating_add(reduction),
                        ..limits
                    })
                },
            )
        };
        let plan = if ai {
            pay_discounted().or_else(|| pay(limits))
        } else {
            pay(limits).or_else(pay_discounted)
        };
        let plan = plan.ok_or("cannot pay cost")?;
        if ai && card.uses_converge() {
            self.check_converge_payment(active, card, target, &plan)?;
        }
        Ok(plan)
    }

    /// Cast a spell with the named creatures paying its variable sacrifice cost.
    pub fn cast_with_discount_sacrifices(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        sacrifices: &[u64],
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            target,
            CastCosts {
                discount_sacrifices: Some(sacrifices),
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub fn cast_hand_with_mana(
        &mut self,
        seat: Seat,
        index: usize,
        target: Target,
        x: u16,
        mana: SpellMana,
    ) -> Result<(), &'static str> {
        self.cast_from_with_mana(seat, CastFrom::Hand(index), target, x, mana)
    }

    /// Pay the specified printed Phyrexian symbols with life. Zero chooses mana for every symbol.
    pub fn cast_paying_phyrexian(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        mana: SpellMana,
        life_shards: ManaCost,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            target,
            CastCosts {
                x,
                mana,
                phyrexian_choice: Some(&life_shards),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub fn cast_from_with_mana(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        mana: SpellMana,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            target,
            CastCosts {
                x,
                mana,
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub fn cast_main(
        &mut self,
        index: usize,
        target: impl Into<Target>,
    ) -> Result<(), &'static str> {
        self.cast_from(CastFrom::Hand(index), target)
    }
    pub fn cast_from(
        &mut self,
        source: CastFrom,
        target: impl Into<Target>,
    ) -> Result<(), &'static str> {
        self.cast_from_x(source, target.into(), 0)
    }
    pub fn cast_from_x(
        &mut self,
        source: CastFrom,
        target: Target,
        x: u16,
    ) -> Result<(), &'static str> {
        self.cast_with_priority(self.active, source, target, x)
    }
    pub fn ai_x(&self, source: CastFrom, target: Target) -> u16 {
        self.ai_x_for(self.active, source, target)
    }

    pub fn ai_x_for(&self, seat: Seat, source: CastFrom, target: Target) -> u16 {
        self.ai_x_with_payment(seat, source, target, |x| {
            self.payment_from_x(seat, source, target, x, true)
        })
    }

    fn ai_x_with_payment(
        &self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        payment: impl Fn(u16) -> Result<PaymentPlan, &'static str>,
    ) -> u16 {
        let p = self.player(seat);
        let Some(card) = source.card_in(self, seat) else {
            return 0;
        };
        if card.bounce_exact_x() == Some(true) {
            return match target {
                Target::Creature { controller, id } => self
                    .permanent_by_ref(depths::PermanentRef { controller, id })
                    .and_then(|b| b.card.printed_mana_value().try_into().ok())
                    .unwrap_or(0),
                _ => 0,
            };
        }
        if card.spell.contains(&Effect::ReturnXNonlands) {
            return self.preferred_bounce_targets(seat, source).len() as u16;
        }
        let x_symbols = source.mana_cost(card).map_or(0, |cost| cost.x_symbols);
        if x_symbols == 0 || (self.dredge_plan(seat).active() && dredge::is_refill(card)) {
            return 0;
        }
        if card.uses_converge() {
            return self.choose_converge_x(seat, source, card, payment);
        }
        let payable = |x| payment(x).is_ok();
        if card.has_announced_counter_fee() {
            let Target::Spell(id) = target else {
                return 0;
            };
            return self
                .spell(id)
                .and_then(|spell| {
                    let mana = self.player(spell.caster).available_mana_estimate();
                    u16::try_from(mana.saturating_add(1)).ok()
                })
                .filter(|&x| payable(x))
                .unwrap_or(0);
        }
        let protected_at_zero = self.protected_from_spell_quality(target, card, 0);
        let parity_restricted = card.cost.x_symbols % 2 == 1
            && protected_at_zero != self.protected_from_spell_quality(target, card, 1);
        let first = u16::from(parity_restricted && protected_at_zero);
        let step = if parity_restricted { 2 } else { 1 };
        if !payable(first) {
            return 0;
        }
        let convoke = card.convoke && (self.phase != Phase::Main1 || self.active != seat);
        let harmonize = match source {
            CastFrom::CreatureGraveyard {
                cost: CreatureCastCost::Harmonize(Some(id)),
                ..
            } => p
                .battlefield
                .iter()
                .find(|b| b.id == id)
                .and_then(|b| b.power_toughness())
                .map_or(0, |(power, _)| u32::from(power)),
            _ => 0,
        };
        let (_, reduction) = p
            .spell_cost_modifiers(
                card,
                Restrictions {
                    own_graveyard_or_exile: source.is_from_own_graveyard_or_exile(seat),
                    cast_from_outside_hand: !matches!(source, CastFrom::Hand(_)),
                    opponents_turn: !self.is_player_turn(seat),
                    cost_reduction: harmonize,
                    ..Default::default()
                },
            )
            .unwrap_or_default();
        let maximum = p
            .mana_bound(convoke, card.improvise)
            .saturating_add(reduction as usize)
            .saturating_add(if card.delve { p.graveyard.len() } else { 0 })
            / usize::from(x_symbols);
        let mut last = u16::try_from(maximum)
            .unwrap_or(u16::MAX)
            .saturating_sub(first)
            / step;
        if !payable(first + step * last) {
            let mut low = 0;
            while low < last {
                let mid = low + (last - low).div_ceil(2);
                if payable(first + step * mid) {
                    low = mid;
                } else {
                    last = mid - 1;
                }
            }
        }
        let maximum = first + step * last;
        if let Some(Effect::SearchCreatureByManaValue(rule)) = card.spell.first() {
            return rule.ai_limit(p, maximum);
        }
        if let Some(rule) = card
            .reanimation()
            .filter(|rule| rule.requires_distinct_mana_values())
        {
            return rule
                .preferred_distinct_targets(self, seat, maximum)
                .last()
                .map_or(0, |(_, value)| *value as u16);
        }
        let x = card.x_choice.adjust(self, seat, maximum);
        let draw_for_self = matches!(card.spell.first(), Some(Effect::VariableDraw {
            amount: draw::Amount::PaidX, targeted
        }) if !targeted || target == Target::Player(seat));
        if draw_for_self && !p.battlefield.iter().any(|b| b.card.win_on_empty_draw) {
            let mut draw = usize::from(x);
            if !self.loss_prevented(seat) {
                draw = draw.min(p.library.len().saturating_sub(1));
            }
            if !p.has_unlimited_hand() {
                let spent = usize::from(matches!(source, CastFrom::Hand(_)));
                draw = draw.min((7 + spent).saturating_sub(p.hand.len()));
            }
            return draw as u16;
        }
        first + step * (x.saturating_sub(first) / step)
    }
    fn commit_cast(
        &mut self,
        active: Seat,
        source: CastFrom,
        mut target: Target,
        costs: CastCosts,
        mut on_tapped: impl FnMut(&InPlay, &mut Target),
    ) -> Result<(), &'static str> {
        self.opponent_priority_action(active, "Opponent acted");
        let CastCosts {
            ai, x, discards, ..
        } = costs;
        if !costs.face_down
            && costs.modes.is_none()
            && let Some(card) = source
                .card_in(self, active)
                .filter(|c| c.choice_spec().is_some())
        {
            if target != Target::None {
                return Err("choose targets for each mode");
            }
            let modes = self
                .best_modes(active, source, card, costs)
                .ok_or("no playable mode combination")?;
            return self.commit_cast(
                active,
                source,
                target,
                CastCosts {
                    modes: Some(&modes),
                    ..costs
                },
                on_tapped,
            );
        }
        let planned_targets = if !costs.face_down
            && costs.graveyard_targets.is_none()
            && let Some(rule) = source
                .card_for_mana(self, active, costs.mana)
                .and_then(Card::reanimation)
                .filter(|rule| rule.requires_distinct_mana_values())
        {
            Some(
                rule.preferred_distinct_targets(self, active, x)
                    .into_iter()
                    .map(|(target, _)| target)
                    .collect::<Vec<_>>(),
            )
        } else {
            None
        };
        let mut costs = CastCosts {
            graveyard_targets: costs.graveyard_targets.or(planned_targets.as_deref()),
            ..costs
        };
        let payment = if costs.room_door.is_none()
            && !costs.face_down
            && let Some(c) = source
                .card_for_mana(self, active, costs.mana)
                .filter(|c| c.room.is_some())
        {
            self.choose_room_payment(active, source, target, costs, c)
                .map(|(door, plan)| {
                    costs.room_door = Some(door);
                    plan
                })
        } else {
            self.payment_for_cast(active, source, target, costs)
        };
        let mut payment = payment.inspect_err(|&e| {
            if e == "invalid target" {
                self.record_invalid_cast(active, source, ai, !ai);
            }
        })?;
        let sticker_life = if matches!(
            source,
            CastFrom::Graveyard(_) | CastFrom::OtherGraveyard { .. }
        ) {
            source
                .card_in(self, active)
                .map_or(0, |c| source.sticker_life(self, active, c))
        } else {
            0
        };
        let spent_mana = payment.spent_mana;
        if costs.tender.is_some_and(|t| t.len() != payment.tendered) {
            return Err("unused mana in spell payment");
        }
        let escape_payment = if source.is_escape() {
            let (owner, id, count) = source
                .card_for_mana(self, active, costs.mana)
                .and_then(|card| source.escape_payment(card))
                .ok_or("missing escape ability")?;
            costs.escape_exiles.map_or_else(
                || {
                    self.choose_escape_payment(
                        active,
                        owner,
                        id,
                        count,
                        costs.evidence.unwrap_or_default(),
                    )
                },
                <[u64]>::to_vec,
            )
        } else {
            Vec::new()
        };
        let flashback = source.is_flashback();
        let p = self.player(active);
        let (discard_cost, extra_life) = if costs.face_down {
            (0, 0)
        } else {
            let card = source
                .card_for_mana(self, active, costs.mana)
                .expect("validated spell");
            let fee = costs
                .additional_choice
                .or(payment.additional_choice)
                .map(|i| card.additional_costs[i]);
            (
                usize::from(card.discard_cost)
                    + costs.mana.extra_discard(card)
                    + fee.map_or(0, AdditionalCost::discards),
                i32::from(fee.map_or(0, AdditionalCost::life)),
            )
        };
        let mut chosen = discards
            .map(|indices| discard::cost_indices(p.hand.len(), source, discard_cost, indices))
            .transpose()?;
        let event_count = self.events.lengths();
        let p = &mut self.players[active as usize];
        let restore = payment.iter().any(|part| part.untaps).then(|| {
            payment
                .iter()
                .filter(|part| part.taps || part.untaps)
                .map(|part| (part.index, p.battlefield[part.index].tapped))
                .collect::<Vec<_>>()
        });
        for part in &payment.actions {
            let i = part.index;
            if part.taps {
                p.battlefield[i].set_tapped(true, &mut self.events);
                on_tapped(&p.battlefield[i], &mut target);
            }
            if part.untaps {
                p.battlefield[i].set_tapped(false, &mut self.events);
            }
        }
        let valid_after_payment = if costs.face_down {
            target == Target::None
        } else {
            self.valid_spell_target_at_x(
                active,
                source
                    .card_for_mana(self, active, costs.mana)
                    .expect("validated spell"),
                target,
                costs.mana,
                x,
            )
        };
        if let Some(restore) = &restore {
            // Alternating taps and untaps must be replayed exactly once by the
            // real payment after the target check. Ordinary taps are idempotent.
            let p = self.player_mut(active);
            for &(index, tapped) in restore {
                p.battlefield[index].tapped = tapped;
            }
            self.events.truncate(event_count);
        }
        if !valid_after_payment {
            if restore.is_none() {
                for part in payment.actions {
                    let permanent = &mut self.player_mut(active).battlefield[part.index];
                    if part.taps {
                        permanent.tapped = false;
                    }
                }
            }
            self.events.truncate(event_count);
            self.record_invalid_cast(active, source, ai, true);
            return Err("invalid target after payment");
        }
        if let (Some(after_cast), Some(before_cast)) = (&mut chosen, discards) {
            for (shifted, &original) in after_cast.iter_mut().zip(before_cast) {
                *shifted -= payment.exiles_before(original);
            }
        }
        let source = match source {
            CastFrom::Hand(i) => CastFrom::Hand(i - payment.exiles_before(i)),
            other => other,
        };
        let phyrexian_life_paid = payment.phyrexian_life_paid;
        let beheld = payment.beheld;
        let discount_sacrifices = std::mem::take(&mut payment.discount_sacrifices);
        let delve_exiles = std::mem::take(&mut payment.delve_exiles);
        let mana_effects = payment.has_mana_effects();
        let payment_changed_zones = beheld.is_some()
            || payment.land_cost.is_some()
            || !payment.hand_exiles.is_empty()
            || !escape_payment.is_empty()
            || !delve_exiles.is_empty()
            || !discount_sacrifices.is_empty()
            || payment.iter().any(|p| p.sacrifices);
        // A spell from a graveyard is announced before its mana abilities resolve.
        let announced = self.take_announced_graveyard_spell(active, source);
        let announced_from_graveyard = announced.is_some();
        self.spend_mana_sources(active, payment);
        if let Some(id) = beheld
            && let Some(index) = self
                .player(active)
                .battlefield
                .iter()
                .position(|b| b.card.game_id == Some(id))
        {
            let body = self.player_mut(active).battlefield.remove(index);
            self.leave_battlefield(active, body, Destination::Exile);
        }
        let p = self.player_mut(active);
        let mut card = if let Some(card) = announced {
            card
        } else {
            match source {
                CastFrom::Hand(i) => p.hand.remove(i),
                CastFrom::LibraryTop => p.library.pop().expect("validated library spell"),
                CastFrom::EffectLibrary(grant) => {
                    let i = grant.index(&p.library).expect("validated library spell");
                    self.take_peeked_library_card(active, i).0
                }
                CastFrom::EffectSideboard(grant) => {
                    let i = grant
                        .index(&p.sideboard)
                        .expect("validated sideboard spell");
                    p.sideboard.remove(i)
                }
                CastFrom::Command(i) => p.command_zone.remove(i),
                CastFrom::Airbent(id) | CastFrom::Deferred(id) => {
                    let i = p
                        .exile
                        .iter()
                        .position(|c| c.exile_id == Some(id))
                        .expect("validated deferred spell");
                    let mut card = p.exile.remove(i);
                    card.exile_id = None;
                    card.silver_counters = 0;
                    card.void_counters = 0;
                    card.face_down = false;
                    // The Foretold designation is observable on the spell. Plotted ends as it is cast.
                    if !card.is_foretold() {
                        card.deferred_on_turn = None;
                    }
                    card
                }
                CastFrom::EffectExile(from) => {
                    let owner = from.owner.unwrap_or(active);
                    let exile = &mut self.player_mut(owner).exile;
                    let index = exile
                        .iter()
                        .position(|c| c.exile_id == Some(from.id))
                        .expect("validated exile spell");
                    let mut card = exile.remove(index);
                    card.exile_id = None;
                    card.owner.get_or_insert(owner);
                    card.silver_counters = 0;
                    card.void_counters = 0;
                    card.time_counters = 0;
                    card.cast_with_suspend_haste = from.permission
                        == commander::ExilePermission::Suspend
                        && card.has_type("Creature");
                    card
                }
                CastFrom::GrantedExile { owner, id } | CastFrom::FreeExile { owner, id } => {
                    let exile = &mut self.player_mut(owner).exile;
                    let index = exile
                        .iter()
                        .position(|c| c.exile_id == Some(id))
                        .expect("validated exile grant");
                    let mut card = exile.remove(index);
                    if card.is_castable_copy {
                        self.unprepare_after_cast(prepared::Link {
                            owner,
                            exile_id: id,
                        });
                    }
                    card.exile_id = None;
                    card.silver_counters = 0;
                    card.void_counters = 0;
                    card.face_down = false;
                    card.exiled_by = None;
                    card.owner.get_or_insert(owner);
                    card
                }
                CastFrom::Graveyard(_)
                | CastFrom::ManaFlashback(_)
                | CastFrom::Flashback { .. }
                | CastFrom::FlashbackThree { .. }
                | CastFrom::Escape { .. }
                | CastFrom::GrantedEscape { .. }
                | CastFrom::CreatureGraveyard { .. }
                | CastFrom::OtherGraveyard { .. }
                | CastFrom::EffectGraveyard(_) => unreachable!("graveyard spell already announced"),
            }
        };
        card.gained_suspend = false;
        card.time_counters = 0;
        card.beheld_card = beheld.and_then(|id| self.find_beheld(id)).map(Box::new);
        card.escaped = source.is_escape();
        card.delve_cards = self.pay_delve(active, delve_exiles);
        for id in escape_payment {
            let yard = &mut self.player_mut(active).graveyard;
            let i = yard
                .iter()
                .position(|c| c.graveyard_id == Some(id))
                .expect("validated escape payment");
            let paid = yard.remove(i);
            self.move_card(active, paid, Destination::Exile);
        }
        if matches!(costs.mana, SpellMana::Evoke(_))
            && let Some(evoke) = card.evoke_cost.as_deref()
        {
            self.change_life(active, -i32::from(evoke.life));
        }
        if let SpellMana::Alternative(index) = costs.mana {
            self.change_life(active, -i32::from(card.alternative_costs[index].life));
        }
        if let Some(cost) = costs.mana.printed_permanent_cost(&card)
            && cost.life != 0
        {
            self.change_life(active, -i32::from(cost.life));
        }
        if extra_life != 0 {
            self.change_life(active, -extra_life);
        }
        if sticker_life != 0 {
            self.change_life(active, -i32::from(sticker_life));
        }
        if flashback && card.flashback_life != 0 {
            self.change_life(active, -i32::from(card.flashback_life));
        }
        if let CastFrom::CreatureGraveyard { cost, .. } = source
            && let Some(id) = cost.creature()
        {
            let p = &mut self.players[active as usize];
            let i = p
                .battlefield
                .iter()
                .position(|b| b.id == id)
                .expect("reserved casting cost");
            match cost {
                CreatureCastCost::BeamUp(_) => {
                    let body = p.battlefield.remove(i);
                    self.leave_battlefield(active, body, Destination::Hand);
                }
                CreatureCastCost::Harmonize(_) => {
                    p.battlefield[i].set_tapped(true, &mut self.events)
                }
            }
        }
        let sacrifices = source.sacrifices();
        if !sacrifices.is_empty() || !discount_sacrifices.is_empty() {
            let bodies = self
                .player_mut(active)
                .battlefield
                .extract_if(.., |b| {
                    sacrifices.contains(&b.id) || discount_sacrifices.contains(&b.id)
                })
                .map(|body| (active, body))
                .collect::<Vec<_>>();
            self.leave_together(bodies, Destination::Graveyard);
        }
        if let (CastFrom::Command(_), Some(id)) = (source, card.commander) {
            self.player_mut(id.owner).commanders[id.index].command_casts += 1;
        }
        if discard_cost > 0 {
            let indices = chosen.unwrap_or_else(|| self.choose_discards(active, discard_cost));
            self.discard_cards(active, discard_cost, &indices)
                .expect("validated additional cost");
        }
        if let Some(ids) = costs.evidence {
            self.collect_evidence(active, ids);
        }
        if let Some(id) = costs.blight {
            self.place_blight_cost(
                active,
                id,
                card.optional_blight.expect("validated optional blight"),
            );
        }
        if costs.face_down {
            card = card.face_down_morph().expect("validated morph");
        }
        card.x_paid = if card.sacrifice_cost_reduction != 0 {
            u16::try_from(discount_sacrifices.len()).unwrap_or(u16::MAX)
        } else {
            x
        };
        card.phyrexian_life_paid = phyrexian_life_paid;
        card.times_kicked = costs.kicks.saturating_add(u16::from(costs.second_kick));
        card.second_kicker_paid = costs.second_kick;
        card.graveyard_id = None;
        card.exile_cast_by = None;
        card.draw_exile_link = None;
        card.exiled_by_visit = None;
        card.library_graveyard_action = None;
        self.add_spell(active, card, target, source, spent_mana, costs);
        if source.is_from_exile() {
            self.expire_exile_effects();
            self.update_spell_costs();
        }
        if announced_from_graveyard
            || payment_changed_zones
            || mana_effects
            || !self.events.fortified_taps.is_empty()
            || costs.blight.is_some()
            || phyrexian_life_paid != 0
            || extra_life != 0
            || discard_cost != 0
            || matches!(
                costs.mana,
                SpellMana::Evoke(_)
                    | SpellMana::Alternative(_)
                    | SpellMana::Blitz(BlitzOrigin::Printed)
            )
        {
            self.check_losses();
        }
        Ok(())
    }
    pub fn stack_cards_of(&self, seat: Seat) -> impl Iterator<Item = &Card<'a>> {
        self.stack.iter().filter_map(move |item| match item {
            StackItem::Spell(s) if seat == s.caster => Some(&s.card),
            _ => None,
        })
    }
    pub fn stack_cards(&self) -> impl Iterator<Item = &Card<'a>> {
        self.stack.iter().filter_map(|item| match item {
            StackItem::Spell(s) => Some(&s.card),
            _ => None,
        })
    }
}

impl<'a> Player<'a> {
    pub fn opening_hand(mut shuffled_library: Vec<Card<'a>>) -> Result<Self, &'static str> {
        if shuffled_library.len() < 7 {
            return Err("need at least seven cards");
        }
        let hand = shuffled_library.split_off(shuffled_library.len() - 7);
        Ok(Player {
            hand,
            library: shuffled_library,
            ..Self::default()
        })
    }
}
