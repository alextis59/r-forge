//! Trigger and replacement parameter keys from Forge 2.0.16.
use std::collections::BTreeMap;
pub mod mana;

macro_rules! keys {
    ($($key:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum AbilityKey { $($key),+ }
        impl AbilityKey {
            pub const ALL: &'static [Self] = &[$(Self::$key),+];
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$key => stringify!($key)),+ }
            }
            pub fn parse(s: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|k| k.as_str().eq_ignore_ascii_case(s))
            }
        }
    };
}
pub type AbilityMap<T> = BTreeMap<AbilityKey, T>;
keys! {
    AbilityMana,
    Activator,
    Affected,
    AllVotes,
    Amount,
    AttachSource,
    AttachTarget,
    Attacked,
    Attacker,
    Attackers,
    AttackingPlayer,
    AttackedTarget,
    OneOfAttackingTeam,
    Blocker,
    Blockers,
    CanReveal,
    Card,
    CardState,
    Cards,
    CardsFiltered,
    CardLKI,
    Cause,
    Causer,
    Championed,
    ClassLevel,
    CostStack,
    CounterAmount,
    CounterNum,
    CounterMap,
    CounterTable,
    CounterType,
    Crew,
    CumulativeUpkeepPaid,
    CurrentCastSpells,
    CurrentStormCount,
    Cycling,
    DamageAmount,
    DamageMap,
    DamageSource,
    DamageSources,
    DamageTarget,
    DamageTargets,
    Defender,
    Defenders,
    DefendingPlayer,
    Destination,
    Devoured,
    DicePTExchanges,
    Discard,
    DiscardedBefore,
    DividedShieldAmount,
    EchoPaid,
    EffectOnly,
    Enlisted,
    Exploited,
    Explored,
    Explorer,
    ExtraDraws,
    ExtraTurn,
    Fighter,
    Fighters,
    FirstTime,
    Fizzle,
    FoundSearchingLibrary,
    Ignore,
    IgnoreChosen,
    IsCombat,
    IsCombatDamage,
    IsDamage,
    IndividualCostPaymentInstance,
    LastStateBattlefield,
    LastStateGraveyard,
    LifeAmount,
    LifeGained,
    LoseReason,
    Map,
    Mana,
    MergedCards,
    Mode,
    NaturalResult,
    NewCard,
    NewCounterAmount,
    NoPreventDamage,
    Num,
    Number,
    Object,
    Objects,
    OpponentVotedDiff,
    OpponentVotedSame,
    OtherAttackers,
    Origin,
    OriginalController,
    OriginalDefender,
    OriginalParams,
    PayingMana,
    Phase,
    Player,
    PreventedAmount,
    Produced,
    Random,
    Regeneration,
    ReplacementEffect,
    ReplacementResult,
    ReplacementResultMap,
    Result,
    RolledToVisitAttractions,
    RoomName,
    Scheme,
    ScryBottom,
    ScryNum,
    Sides,
    Source,
    Sources,
    SourceSA,
    SpellAbility,
    SpellAbilityTargets,
    StackSa,
    StickerKind,
    SurveilNum,
    Target,
    Targets,
    Token,
    TokenNum,
    Valiant,
    Won,
    InternalTriggerTable,
    SimultaneousETB,
}

pub(crate) fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split('|').find_map(|part| {
        let (name, value) = part.trim().split_once('$')?;
        (name.trim() == key).then(|| value.trim())
    })
}

pub(crate) fn front(script: &str) -> impl Iterator<Item = &str> {
    script
        .lines()
        .map(str::trim)
        .take_while(|l| *l != "ALTERNATE")
}
pub(crate) fn svar<'a>(script: &'a str, key: &str) -> Option<&'a str> {
    front(script)
        .filter_map(|l| l.strip_prefix("SVar:")?.split_once(':'))
        .find_map(|(name, definition)| (name == key).then_some(definition))
}
