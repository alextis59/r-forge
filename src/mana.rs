//! Mana costs and payment from individually identifiable permanents.
use crate::game::{Card, InPlay, StatCounter};
use std::{fmt, str::FromStr};
mod phyrexian;

/// A floating mana unit carries color, snow status, persistence, and effects of spending it.
pub type PoolMana = u16;
pub(crate) const PERSISTENT: PoolMana = 1 << 7;
pub(crate) const TREASURE_ORIGIN: PoolMana = 1 << 8;
const CREATURE_HASTE: PoolMana = 1 << 9;
const DRAGON_HASTE: PoolMana = 1 << 10;
const LASTING_HASTE: PoolMana = 1 << 11;
pub(crate) const MANA_GRANTS: PoolMana = CREATURE_HASTE | DRAGON_HASTE | LASTING_HASTE;
const SYMBOLS: [&str; 37] = [
    "W", "U", "B", "R", "G", "C", "W/U", "W/B", "U/B", "U/R", "B/R", "B/G", "R/W", "R/G", "G/W",
    "G/U", "C/W", "C/U", "C/B", "C/R", "C/G", "S", "W/P", "U/P", "B/P", "R/P", "G/P", "B/G/P",
    "B/R/P", "G/U/P", "G/W/P", "R/G/P", "R/W/P", "U/B/P", "U/R/P", "W/B/P", "W/U/P",
];
const MASKS: [u8; 37] = [
    1, 2, 4, 8, 16, 32, 3, 5, 6, 10, 12, 20, 9, 24, 17, 18, 33, 34, 36, 40, 48, 64, 1, 2, 4, 8, 16,
    20, 12, 18, 17, 24, 9, 6, 10, 5, 3,
];
pub const COLORS: u8 = 31;
// Forge's convoke adjustment can remove a matching two-or-color shard or printed generic mana.
// The two generic mana in an unmatched shard still come from mana sources.
pub(crate) const MANA_ONLY: u8 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SacrificeCost {
    None,
    Source,
    Creature,
    Artifact,
}

impl SacrificeCost {
    pub(crate) fn chooses_permanent(self) -> bool {
        matches!(self, Self::Creature | Self::Artifact)
    }

    pub(crate) fn accepts(self, body: &InPlay) -> bool {
        body.can_be_sacrificed()
            && match self {
                Self::Creature => body.power_toughness().is_some(),
                Self::Artifact => body.card.has_type("Artifact"),
                Self::None | Self::Source => false,
            }
    }
}
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SpellRestriction {
    Creature,
    ChosenCreatureType,
    ChosenCreatureSpellOrAbility,
    ArtifactSpellOrOtherPayment,
    ArtifactSpellOrBattlefieldAbility,
    Noncreature,
    Artifact,
    Legendary,
    Planeswalker,
    InstantOrSorcery,
    LandAbility,
    SubtypeSpellOrBattlefieldAbility(&'static str),
    ColorlessSubtypeSpellOrBattlefieldAbility(&'static str),
}

#[derive(Clone, Copy)]
pub(crate) enum AbilityManaSource<'a, 'b> {
    Battlefield(&'a Card<'b>),
    OtherZone(&'a Card<'b>),
}

impl<'a, 'b> AbilityManaSource<'a, 'b> {
    fn card(self) -> &'a Card<'b> {
        match self {
            Self::Battlefield(card) | Self::OtherZone(card) => card,
        }
    }

    fn permanent(self) -> Option<&'a Card<'b>> {
        match self {
            Self::Battlefield(card) => Some(card),
            Self::OtherZone(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SpendingRule {
    pub spells: SpellRestriction,
    pub prevents_countering: bool,
}

/// The choice made by the source belongs to the unit even after that source leaves play.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RestrictedMana {
    pub mana: PoolMana,
    pub rule: SpendingRule,
    pub chosen_type: Option<&'static str>,
}

impl RestrictedMana {
    pub(crate) fn pays_for(
        self,
        spell: Option<&Card>,
        ability_source: Option<AbilityManaSource<'_, '_>>,
    ) -> bool {
        let Some(spell) = spell else {
            return match self.rule.spells {
                SpellRestriction::ArtifactSpellOrOtherPayment => true,
                SpellRestriction::ChosenCreatureSpellOrAbility => {
                    ability_source.is_some_and(|source| self.matches_chosen_creature(source.card()))
                }
                SpellRestriction::ArtifactSpellOrBattlefieldAbility => ability_source
                    .and_then(AbilityManaSource::permanent)
                    .is_some_and(|card| card.has_type("Artifact")),
                SpellRestriction::LandAbility => {
                    ability_source.is_some_and(|source| source.card().is_land())
                }
                SpellRestriction::SubtypeSpellOrBattlefieldAbility(ty) => ability_source
                    .and_then(AbilityManaSource::permanent)
                    .is_some_and(|card| card.has_type(ty)),
                SpellRestriction::ColorlessSubtypeSpellOrBattlefieldAbility(ty) => ability_source
                    .and_then(AbilityManaSource::permanent)
                    .is_some_and(|card| card.colors == 0 && card.has_type(ty)),
                _ => false,
            };
        };
        match self.rule.spells {
            SpellRestriction::LandAbility => false,
            SpellRestriction::SubtypeSpellOrBattlefieldAbility(ty) => spell.has_type(ty),
            SpellRestriction::ColorlessSubtypeSpellOrBattlefieldAbility(ty) => {
                spell.colors == 0 && spell.has_type(ty)
            }
            SpellRestriction::Creature => spell.has_type("Creature"),
            SpellRestriction::ChosenCreatureType
            | SpellRestriction::ChosenCreatureSpellOrAbility => self.matches_chosen_creature(spell),
            SpellRestriction::Noncreature => !spell.has_type("Creature"),
            SpellRestriction::Artifact
            | SpellRestriction::ArtifactSpellOrOtherPayment
            | SpellRestriction::ArtifactSpellOrBattlefieldAbility => spell.has_type("Artifact"),
            SpellRestriction::Legendary => spell.has_type("Legendary"),
            SpellRestriction::Planeswalker => spell.has_type("Planeswalker"),
            SpellRestriction::InstantOrSorcery => {
                spell.has_type("Instant") || spell.has_type("Sorcery")
            }
        }
    }

    fn matches_chosen_creature(self, card: &Card) -> bool {
        card.has_type("Creature") && self.chosen_type.is_some_and(|ty| card.has_type(ty))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterCost {
    pub kind: StatCounter,
    pub amount: u16,
    pub sacrifice_when_empty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaTapHelper {
    Creature { colors: u8 },
    Artifact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermanentMana {
    pub spending: Option<SpendingRule>,
    pub grant: Option<ManaGrant>,
    pub colors: u8,
    pub adds_chosen_color: bool,
    pub amount: u16,
    pub taps: bool,
    pub tap_helper: Option<ManaTapHelper>,
    pub life: u16,
    pub required_artifacts: u8,
    pub counter_cost: Option<CounterCost>,
    pub effect: Option<ManaEffect>,
    pub sacrifice: SacrificeCost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaGrant {
    CreatureHaste,
    DragonHaste,
    LastingHaste,
}

impl ManaGrant {
    pub(crate) fn provenance(self) -> PoolMana {
        match self {
            Self::CreatureHaste => CREATURE_HASTE,
            Self::DragonHaste => DRAGON_HASTE,
            Self::LastingHaste => LASTING_HASTE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HasteDuration {
    UntilCleanup,
    UntilLeaves,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManaLifeRecipient {
    Controller,
    Opponents,
    EachPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManaLifeCondition {
    Always,
    NoCityBlessing,
    Controls(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManaEffect {
    DamageController(u16),
    PoisonController(u16),
    Exert,
    SkipUntap,
    ReturnOnUntap,
    RevealArtifactHand {
        excluded: Option<usize>,
    },
    ChangeLife {
        delta: i32,
        recipient: ManaLifeRecipient,
        condition: ManaLifeCondition,
    },
}

impl ManaEffect {
    pub(crate) fn life_cost_for_ai(self) -> i32 {
        match self {
            Self::DamageController(n) => i32::from(n),
            Self::PoisonController(_)
            | Self::Exert
            | Self::SkipUntap
            | Self::ReturnOnUntap
            | Self::RevealArtifactHand { .. } => 0,
            Self::ChangeLife {
                delta,
                recipient: ManaLifeRecipient::Opponents,
                ..
            } => delta,
            Self::ChangeLife { delta, .. } => delta.saturating_neg(),
        }
    }
}

impl PermanentMana {
    pub fn tap(colors: u8) -> Self {
        Self {
            colors,
            adds_chosen_color: false,
            spending: None,
            grant: None,
            amount: 1,
            taps: true,
            tap_helper: None,
            life: 0,
            required_artifacts: 0,
            counter_cost: None,
            effect: None,
            sacrifice: SacrificeCost::None,
        }
    }
    pub fn needs_activation_plan(self) -> bool {
        self.spending.is_some()
            || self.grant.is_some()
            || self.amount != 1
            || self.tap_helper.is_some()
            || self.life > 0
            || self.required_artifacts > 0
            || self.counter_cost.is_some()
            || self.effect.is_some()
            || self.sacrifice.chooses_permanent()
    }

    pub(crate) fn accepts_tap_helper(self, body: &InPlay, is_source: bool) -> bool {
        (!is_source || !self.taps)
            && match self.tap_helper {
                Some(ManaTapHelper::Creature { colors }) => {
                    body.power_toughness().is_some()
                        && (colors == 0 || body.card.colors & colors != 0)
                }
                Some(ManaTapHelper::Artifact) => body.card.has_type("Artifact"),
                None => false,
            }
    }

    pub(crate) fn available_counters(self, body: &InPlay) -> u16 {
        self.counter_cost
            .map_or(0, |cost| body.counter_count(cost.kind))
    }

    pub(crate) fn can_pay_counters(self, body: &InPlay) -> bool {
        self.counter_cost
            .is_none_or(|cost| body.counter_count(cost.kind) >= cost.amount)
    }

    pub(crate) fn sacrifices_source(self, body: &InPlay, remaining_counters: u16) -> bool {
        body.can_be_sacrificed()
            && (self.sacrifice == SacrificeCost::Source
                || self.counter_cost.is_some_and(|cost| {
                    cost.sacrifice_when_empty && remaining_counters == cost.amount
                }))
    }

    pub(crate) fn may_sacrifice_source(self) -> bool {
        self.sacrifice == SacrificeCost::Source
            || self
                .counter_cost
                .is_some_and(|cost| cost.sacrifice_when_empty)
    }

    pub(crate) fn activations_with_counters(self, remaining_counters: u16) -> usize {
        self.counter_cost.map_or(1, |cost| {
            let count = remaining_counters / cost.amount;
            usize::from(if self.taps { count.min(1) } else { count })
        })
    }

    pub(crate) fn for_color_choice(mut self, chosen: u8) -> Option<Self> {
        if self.adds_chosen_color {
            self.colors |= chosen;
            self.adds_chosen_color = false;
            if self.colors == 0 {
                return None;
            }
        }
        Some(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicMana {
    RevealHandArtifacts,
    ImprintedColors,
    ControlledLandTypes { required: u8, colors: u8 },
    CommanderIdentity,
    OpposingLandColors,
    ControlledLandManaTypes,
    UrzaLands { complete: u16, incomplete: u16 },
    LandDrop { before: u8, after: u8 },
}
/// A Count$Valid expression evaluated after paying the activation cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermanentCount {
    kind: Box<str>,
    quality: CountQuality,
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum CountQuality {
    Any,
    Basic,
    Defender,
    Other,
    Named(Box<str>),
}

impl PermanentCount {
    pub(crate) fn parse(variable: &str) -> Option<Self> {
        let (kind, props) = variable.strip_prefix("Count$Valid ")?.split_once('.')?;
        if kind.is_empty()
            || !kind
                .bytes()
                .all(|c| c.is_ascii_alphabetic() || matches!(c, b'-' | b'\''))
        {
            return None;
        }
        let mut own = false;
        let mut quality = CountQuality::Any;
        for prop in props.split('+') {
            if prop == "YouCtrl" && !own {
                own = true;
                continue;
            }
            if quality != CountQuality::Any {
                return None;
            }
            quality = match prop {
                "Basic" => CountQuality::Basic,
                "withDefender" => CountQuality::Defender,
                "Other" => CountQuality::Other,
                _ => CountQuality::Named(
                    prop.strip_prefix("named")
                        .filter(|name| !name.is_empty())?
                        .into(),
                ),
            };
        }
        own.then(|| Self {
            kind: kind.into(),
            quality,
        })
    }
    fn matches(
        &self,
        types: impl Fn(&str) -> bool,
        name: &str,
        defender: impl FnOnce() -> bool,
        is_host: bool,
    ) -> bool {
        (matches!(self.kind.as_ref(), "Card" | "Permanent") || types(&self.kind))
            && match &self.quality {
                CountQuality::Any => true,
                CountQuality::Basic => types("Basic"),
                CountQuality::Defender => defender(),
                CountQuality::Other => !is_host,
                CountQuality::Named(wanted) => name == wanted.as_ref(),
            }
    }
    pub(crate) fn counts_body(&self, b: &crate::game::InPlay, is_host: bool) -> bool {
        self.matches(
            |t| b.card.has_type(t),
            b.card.name,
            || b.keywords().defender,
            is_host,
        )
    }
    pub(crate) fn counts_printed_host(&self, script: &str) -> bool {
        let field = |key| crate::ability::front(script).find_map(|s| s.strip_prefix(key));
        let types = field("Types:").unwrap_or("");
        self.matches(
            |t| types.split_whitespace().any(|ty| ty == t),
            field("Name:").unwrap_or(""),
            || crate::ability::front(script).any(|s| s == "K:Defender"),
            true,
        )
    }
}
/// A mana ability that pays a fee or produces a batch of mana.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaFilter {
    pub sacrifice_source: bool,
    pub untaps_source: bool,
    pub exerts_source: bool,
    pub grant: Option<ManaGrant>,
    pub requires_max_speed: bool,
    pub fee: ManaCost,
    pub output: ManaOutput,
    pub counted: Option<PermanentCount>,
    pub storage: Option<StorageMana>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageMana {
    pub taps: bool,
    pub spending: Option<SpendingRule>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManaOutput {
    Fixed(Vec<u8>),
    /// One unit of every color in the set. The printed ability starts with an empty set.
    EachControlledColor(u8),
    OneColor {
        colors: u8,
        amount: u16,
    },
    Combination {
        colors: u8,
        amount: u16,
    },
}
impl ManaFilter {
    pub(crate) fn taps(&self) -> bool {
        !self.untaps_source && self.storage.is_none_or(|storage| storage.taps)
    }

    pub(crate) fn storage_output(&self, amount: u16) -> ManaOutput {
        let colors = self.output.colors();
        if matches!(self.output, ManaOutput::Combination { .. }) {
            ManaOutput::Combination { colors, amount }
        } else {
            ManaOutput::OneColor { colors, amount }
        }
    }

    pub(crate) fn spending(&self) -> Option<SpendingRule> {
        self.storage.and_then(|storage| storage.spending)
    }

    pub(crate) fn output_for<'p, 'a: 'p>(
        &self,
        permanents: impl Iterator<Item = &'p crate::game::InPlay<'a>>,
    ) -> std::borrow::Cow<'_, ManaOutput> {
        use std::borrow::Cow;
        if let Some(count) = &self.counted {
            let amount = permanents
                .filter(|b| {
                    count.counts_body(
                        b,
                        matches!(count.quality, CountQuality::Other)
                            && b.card.mana_filters.iter().any(|f| std::ptr::eq(f, self)),
                    )
                })
                .count()
                .min(usize::from(u16::MAX)) as u16;
            return Cow::Owned(match self.output {
                ManaOutput::Combination { colors, .. } => {
                    ManaOutput::Combination { colors, amount }
                }
                _ => ManaOutput::OneColor {
                    colors: self.output.colors(),
                    amount,
                },
            });
        }
        if matches!(self.output, ManaOutput::EachControlledColor(_)) {
            return Cow::Owned(ManaOutput::EachControlledColor(
                permanents.fold(0, |mask, b| mask | b.card.colors) & COLORS,
            ));
        }
        Cow::Borrowed(&self.output)
    }
}
impl ManaOutput {
    pub fn colors(&self) -> u8 {
        match self {
            Self::Fixed(units) => units.iter().fold(0, |mask, c| mask | c),
            Self::EachControlledColor(colors) => *colors,
            Self::OneColor { colors, .. } | Self::Combination { colors, .. } => *colors,
        }
    }
    pub fn amount(&self) -> usize {
        match self {
            Self::Fixed(units) => units.len(),
            Self::EachControlledColor(colors) => colors.count_ones() as usize,
            Self::OneColor { amount, .. } | Self::Combination { amount, .. } => {
                usize::from(*amount)
            }
        }
    }
    pub fn permits(&self, units: &[u8]) -> bool {
        if units.len() != self.amount()
            || units
                .iter()
                .any(|c| c.count_ones() != 1 || self.colors() & c == 0)
        {
            return false;
        }
        match self {
            Self::Fixed(fixed) => (0..6).all(|i| {
                fixed.iter().filter(|&&c| c == 1 << i).count()
                    == units.iter().filter(|&&c| c == 1 << i).count()
            }),
            Self::OneColor { .. } => units.windows(2).all(|w| w[0] == w[1]),
            Self::EachControlledColor(colors) => {
                units.iter().fold(0, |mask, c| mask | c) == *colors
            }
            Self::Combination { .. } => true,
        }
    }
    /// Visit distinct multisets, stopping at the first successful activation.
    pub(crate) fn find<T>(&self, mut visit: impl FnMut(&[u8]) -> Option<T>) -> Option<T> {
        match self {
            Self::Fixed(units) => visit(units),
            Self::EachControlledColor(colors) => {
                let mut units = [0; 5];
                let mut n = 0;
                for bit in [1, 2, 4, 8, 16] {
                    if bit & colors != 0 {
                        units[n] = bit;
                        n += 1;
                    }
                }
                visit(&units[..n])
            }
            Self::OneColor { colors, amount } => (0..6)
                .map(|i| 1 << i)
                .filter(|bit| colors & bit != 0)
                .find_map(|bit| visit(&vec![bit; usize::from(*amount)])),
            Self::Combination { colors, amount } => {
                let allowed: Vec<u8> = (0..6)
                    .map(|i| 1 << i)
                    .filter(|bit| colors & bit != 0)
                    .collect();
                let mut units = vec![*allowed.first()?; usize::from(*amount)];
                // Advance the rightmost color that can increase, keeping the suffix sorted.
                loop {
                    if let Some(hit) = visit(&units) {
                        return Some(hit);
                    }
                    let last = *allowed.last()?;
                    let i = units.iter().rposition(|&c| c != last)?;
                    let next = allowed.iter().copied().find(|&c| c > units[i])?;
                    units[i..].fill(next);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ManaSource {
    pub index: usize,
    pub mana: u8,
    pub taps: bool,
    pub sacrifices: bool,
    /// A colorless creature may still convoke a generic pip.
    pub convoke: Option<u8>,
    pub improvise: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Payment {
    /// Source of the activation when this permanent paid an external sacrifice cost.
    pub sacrifice_outlet: Option<usize>,
    pub index: usize,
    pub taps: bool,
    pub untaps: bool,
    pub sacrifices: bool,
    pub convoked: bool,
    pub improvised: bool,
    /// Actual mana unit spent on this cost, excluding snow provenance and cost reductions.
    pub mana_spent: u8,
}
pub(crate) fn physical_mana(available: u8, pip: u8) -> u8 {
    let available = available & 63;
    let matching = available & pip;
    let choices = if matching == 0 { available } else { matching };
    choices & choices.wrapping_neg()
}
impl ManaSource {
    fn eligible(self, pip: u8) -> bool {
        if pip == 0 {
            self.mana != 0 || self.convoke.is_some() || self.improvise
        } else if pip == MANA_ONLY {
            self.mana != 0
        } else {
            self.mana & pip != 0 || (pip & !COLORS == 0 && self.convoke.unwrap_or(0) & pip != 0)
        }
    }
    pub fn payment(self, pip: u8) -> Payment {
        let improvised = self.improvise && pip == 0;
        let convoked =
            !improvised && (self.mana == 0 || pip != 0 && pip != MANA_ONLY && self.mana & pip == 0);
        Payment {
            sacrifice_outlet: None,
            index: self.index,
            taps: improvised || convoked || self.taps,
            untaps: false,
            sacrifices: !improvised && !convoked && self.sacrifices,
            convoked,
            improvised,
            mana_spent: if improvised || convoked {
                0
            } else {
                physical_mana(self.mana, pip)
            },
        }
    }
}
pub fn production_mask(raw: &str) -> Option<u8> {
    if raw == "Any" {
        return Some(COLORS);
    }
    let atom = |s: &str| {
        SYMBOLS[..6]
            .iter()
            .position(|&sym| s == sym)
            .map(|n| 1 << n)
    };
    if let Some(choices) = raw.strip_prefix("Combo ") {
        let mask = choices
            .split_whitespace()
            .try_fold(0, |mask, s| Some(mask | atom(s)?))?;
        (mask != 0).then_some(mask)
    } else {
        atom(raw)
    }
}

pub(crate) fn chosen_color_production(raw: &str) -> Option<u8> {
    if raw == "Chosen" {
        return Some(0);
    }
    let symbols = raw.strip_prefix("Combo ")?;
    let mut mask = 0;
    let mut chosen = false;
    for symbol in symbols.split_whitespace() {
        if symbol == "Chosen" {
            chosen = true;
        } else {
            mask |= production_mask(symbol)?;
        }
    }
    chosen.then_some(mask)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}
impl Color {
    pub(crate) fn from_unit(unit: u8) -> Option<Self> {
        match unit & 63 {
            1 => Some(Self::White),
            2 => Some(Self::Blue),
            4 => Some(Self::Black),
            8 => Some(Self::Red),
            16 => Some(Self::Green),
            32 => Some(Self::Colorless),
            _ => None,
        }
    }
}

/// Physical mana paid for a spell, including mana spent on generic costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpentMana {
    counts: [u32; 6],
    treasure: u32,
    grants: PoolMana,
    pub(crate) prevents_countering: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpentManaKind {
    Color(Color),
    Treasure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManaSpentCondition {
    pub(crate) kind: SpentManaKind,
    pub(crate) comparison: crate::game::validity::Comparison,
    pub(crate) amount: i64,
}

impl ManaSpentCondition {
    pub(crate) fn matches(self, spent: SpentMana) -> bool {
        self.comparison
            .test(i64::from(spent.count_kind(self.kind)), self.amount)
    }
}

impl SpentMana {
    pub fn count(self, color: Color) -> u32 {
        self.counts[color as usize]
    }

    pub fn color_count(self) -> u16 {
        self.counts[..5].iter().filter(|&&count| count != 0).count() as u16
    }

    pub(crate) fn total(self) -> u32 {
        self.counts.iter().sum()
    }

    pub(crate) fn count_kind(self, kind: SpentManaKind) -> u32 {
        match kind {
            SpentManaKind::Color(color) => self.count(color),
            SpentManaKind::Treasure => self.treasure,
        }
    }

    pub(crate) fn treasure_count(self) -> u16 {
        u16::try_from(self.treasure).unwrap_or(u16::MAX)
    }

    pub(crate) fn record(&mut self, unit: PoolMana) {
        self.grants |= unit & MANA_GRANTS;
        let kind = unit & 0x3f;
        if kind != 0 {
            debug_assert!(kind.is_power_of_two());
            self.counts[kind.trailing_zeros() as usize] += 1;
            self.treasure += u32::from(unit & TREASURE_ORIGIN != 0);
        }
    }

    pub(crate) fn haste(self, spell: &crate::game::Card) -> Option<HasteDuration> {
        if self.grants == 0 || !spell.has_type("Creature") {
            return None;
        }
        if self.grants & LASTING_HASTE != 0 {
            Some(HasteDuration::UntilLeaves)
        } else if self.grants & CREATURE_HASTE != 0
            || self.grants & DRAGON_HASTE != 0 && spell.has_type("Dragon")
        {
            Some(HasteDuration::UntilCleanup)
        } else {
            None
        }
    }

    pub(crate) fn has_color(self) -> bool {
        self.counts[..5].iter().any(|&count| count > 0)
    }

    pub(crate) fn is_empty(self) -> bool {
        self.counts.iter().all(|&count| count == 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManaCost {
    remaining: u32,
    generic: u16,
    two_or_color: [u16; 5],
    pub x_symbols: u16,
    symbols: [u16; 37],
}
impl Default for ManaCost {
    fn default() -> Self {
        Self::ZERO
    }
}
impl FromStr for ManaCost {
    type Err = &'static str;
    fn from_str(cost: &str) -> Result<Self, Self::Err> {
        let mut result = Self::default();
        if cost.trim().is_empty() {
            return Err("missing cost");
        }
        for token in cost.split_whitespace() {
            fn single(atom: u8) -> Option<usize> {
                match atom.to_ascii_uppercase() {
                    b'W' => Some(0),
                    b'U' => Some(1),
                    b'B' => Some(2),
                    b'R' => Some(3),
                    b'G' => Some(4),
                    b'C' => Some(5),
                    b'S' => Some(21),
                    _ => None,
                }
            }
            if token.eq_ignore_ascii_case("X") {
                result.x_symbols = result
                    .x_symbols
                    .checked_add(1)
                    .ok_or("cost exceeds counter capacity")?;
                continue;
            }
            let two_or_color = match token.as_bytes() {
                [b'2', c] | [b'2', b'/', c] | [c, b'2'] | [c, b'/', b'2'] => {
                    single(*c).filter(|&i| i < 5)
                }
                _ => None,
            };
            if let Some(i) = two_or_color {
                result.two_or_color[i] = result.two_or_color[i]
                    .checked_add(1)
                    .ok_or("cost exceeds counter capacity")?;
                result.remaining += 2;
                continue;
            }
            if token.ends_with(['P', 'p']) {
                let index = phyrexian::shard(token).ok_or("unsupported Phyrexian mana symbol")?;
                result.symbols[index] = result.symbols[index]
                    .checked_add(1)
                    .ok_or("cost exceeds counter capacity")?;
                result.remaining += 1;
                continue;
            }
            let shard = match token.as_bytes() {
                [a] => single(*a),
                [a, b] | [a, b'/', b] => single(*a).zip(single(*b)).and_then(|(a, b)| {
                    let mask = MASKS[a] | MASKS[b];
                    (a != b)
                        .then(|| MASKS.iter().position(|&v| v == mask))
                        .flatten()
                }),
                _ => None,
            };
            let (counter, n) = if let Some(i) = shard {
                (&mut result.symbols[i], 1)
            } else {
                (
                    &mut result.generic,
                    token
                        .parse::<u16>()
                        .map_err(|_| "unsupported mana symbol")?,
                )
            };
            *counter = counter
                .checked_add(n)
                .ok_or("cost exceeds counter capacity")?;
            result.remaining += u32::from(n);
        }
        Ok(result)
    }
}
impl ManaCost {
    pub(crate) fn multiplied(mut self, times: u16) -> Option<Self> {
        self.remaining = self.remaining.checked_mul(u32::from(times))?;
        self.generic = self.generic.checked_mul(times)?;
        self.x_symbols = self.x_symbols.checked_mul(times)?;
        for n in self.symbols.iter_mut().chain(&mut self.two_or_color) {
            *n = n.checked_mul(times)?;
        }
        Some(self)
    }
    pub(crate) fn combined(mut self, other: Self) -> Option<Self> {
        self.remaining = self.remaining.checked_add(other.remaining)?;
        self.generic = self.generic.checked_add(other.generic)?;
        self.x_symbols = self.x_symbols.checked_add(other.x_symbols)?;
        for (n, add) in self.symbols.iter_mut().zip(other.symbols) {
            *n = n.checked_add(add)?;
        }
        for (n, add) in self.two_or_color.iter_mut().zip(other.two_or_color) {
            *n = n.checked_add(add)?;
        }
        Some(self)
    }
    pub const fn generic(amount: u16) -> Self {
        Self {
            generic: amount,
            remaining: amount as u32,
            ..Self::ZERO
        }
    }
    pub const ZERO: Self = Self {
        remaining: 0,
        generic: 0,
        two_or_color: [0; 5],
        x_symbols: 0,
        symbols: [0; 37],
    };
    /// Select distinct basic lands, paying colored requirements before generic.
    pub fn select_lands(&self, lands: &[(usize, Color)]) -> Option<Vec<usize>> {
        self.select_with_additional_generic(lands, 0)
    }
    pub fn select_with_additional_generic(
        &self,
        lands: &[(usize, Color)],
        extra: u32,
    ) -> Option<Vec<usize>> {
        let units: Vec<_> = lands
            .iter()
            .map(|&(index, c)| ManaSource {
                index,
                mana: 1 << c as u8,
                taps: true,
                sacrifices: false,
                convoke: None,
                improvise: false,
            })
            .collect();
        Some(
            self.select_payment(&units, extra, 0)?
                .into_iter()
                .map(|p| p.index)
                .collect(),
        )
    }

    /// Choose distinct permanents, retaining the last source of colors needed by the hand.
    /// A candidate can only be used if the remaining sources can still cover every colored pip.
    pub fn select_payment(
        &self,
        units: &[ManaSource],
        extra: u32,
        held: u8,
    ) -> Option<Vec<Payment>> {
        self.select_with_convoke_priority(units, extra, held, false)
    }
    pub(crate) fn select_with_convoke_priority(
        &self,
        units: &[ManaSource],
        extra: u32,
        held: u8,
        prefer_convoke: bool,
    ) -> Option<Vec<Payment>> {
        let total = self.remaining().checked_add(extra)? as usize;
        if self.two_or_color != [0; 5] {
            let optional = self
                .two_or_color
                .iter()
                .map(|&n| usize::from(n))
                .sum::<usize>();
            if total - optional > units.len() {
                return None;
            }
            let (_, mut pips) = self.planned_pips();
            let fixed = pips.len();
            let matches = |pips: &mut Vec<u8>| {
                let mut matcher = crate::land_planner::PipMatcher::new(units.len());
                let eligible = |i: usize, pip| units[i].eligible(pip);
                if !pips.iter().all(|&pip| matcher.add(pip, &eligible)) {
                    return None;
                }
                let before = pips.len();
                for (i, &count) in self.two_or_color.iter().enumerate() {
                    for _ in 0..count {
                        let pip = 1 << i;
                        if !matcher.add(pip, &eligible) {
                            break;
                        }
                        pips.push(pip);
                    }
                }
                Some(pips.len() - before)
            };
            // Every additional matched colored alternative replaces two generic payments with one.
            let colored = matches(&mut pips)?;
            let amount = total - colored;
            if amount > units.len() {
                return None;
            }
            if colored < optional && units.iter().any(|s| s.convoke.is_some() || s.improvise) {
                pips.truncate(fixed);
                pips.resize(fixed + 2 * (optional - colored), MANA_ONLY);
                if matches(&mut pips)? != colored {
                    return None;
                }
            }
            return Self::choose_sources(units, held, pips, amount, prefer_convoke);
        }
        if total > units.len() {
            return None;
        }
        if total == 0 {
            return Some(Vec::new());
        }
        // A homogeneous set of mana sources needs no assignment search or tie-breaking.
        let first = units[0];
        if !first.improvise
            && first.convoke.is_none()
            && units.iter().all(|s| {
                !s.improvise
                    && s.convoke.is_none()
                    && s.mana == first.mana
                    && s.taps == first.taps
                    && s.sacrifices == first.sacrifices
            })
        {
            if first.mana == 0
                || self
                    .symbols
                    .iter()
                    .zip(MASKS)
                    .any(|(&n, mask)| n != 0 && first.mana & mask == 0)
            {
                return None;
            }
            if (first.mana & 63).count_ones() > 1 {
                let (_, pips) = self.planned_pips();
                return Some(
                    units[..total]
                        .iter()
                        .zip(pips.into_iter().chain(std::iter::repeat(0)))
                        .map(|(s, pip)| s.payment(pip))
                        .collect(),
                );
            }
            return Some(units[..total].iter().map(|s| s.payment(0)).collect());
        }
        Self::choose_sources(units, held, self.planned_pips().1, total, prefer_convoke)
    }
    fn choose_sources(
        units: &[ManaSource],
        held: u8,
        mut pips: Vec<u8>,
        total: usize,
        prefer_convoke: bool,
    ) -> Option<Vec<Payment>> {
        let colored = pips.len();
        pips.resize(total, 0);
        let mut available = units.to_vec();
        let mut paid = Vec::with_capacity(total);
        for (pos, &pip) in pips.iter().enumerate() {
            let mut seen = 0;
            let mut duplicated = 0;
            for s in &available {
                duplicated |= seen & s.mana;
                seen |= s.mana;
            }
            let last = seen & !duplicated & COLORS;
            let rank = |s: &ManaSource| {
                let p = s.payment(pip);
                let drained = last & s.mana;
                (
                    p.taps || p.sacrifices,
                    !p.improvised,
                    p.convoked != prefer_convoke,
                    p.sacrifices,
                    (drained & held).count_ones(),
                    drained.count_ones(),
                )
            };
            let mut candidates = (0..available.len()).filter(|&i| available[i].eligible(pip));
            let first = candidates.clone().min_by_key(|&i| rank(&available[i]))?;
            let feasible = |i: usize| {
                if pos + 1 >= colored {
                    return true;
                }
                let rest = &pips[pos + 1..colored];
                if rest.iter().all(|&p| p == rest[0]) {
                    return available
                        .iter()
                        .enumerate()
                        .filter(|(j, s)| *j != i && s.eligible(rest[0]))
                        .take(rest.len())
                        .count()
                        == rest.len();
                }
                crate::land_planner::match_pips(rest, available.len(), |index, pip| {
                    index != i && available[index].eligible(pip)
                })
            };
            let i = if feasible(first) {
                first
            } else {
                candidates
                    .by_ref()
                    .filter(|&i| i != first && feasible(i))
                    .min_by_key(|&i| rank(&available[i]))?
            };
            paid.push(available.remove(i).payment(pip));
        }
        Some(paid)
    }

    pub(crate) fn color_demand(&self) -> [usize; 6] {
        std::array::from_fn(|i| {
            self.symbols
                .iter()
                .zip(MASKS)
                .filter(|(_, m)| m & (1 << i) != 0)
                .map(|(&n, _)| usize::from(n))
                .sum::<usize>()
                + self.two_or_color.get(i).copied().map_or(0, usize::from)
        })
    }
    pub(crate) fn repeated(color: Color, n: u16) -> Self {
        let mut cost = Self::ZERO;
        cost.symbols[color as usize] = n;
        cost.remaining = u32::from(n);
        cost
    }
    /// Each colored or hybrid symbol contributes once to devotion to the given color.
    pub fn devotion(&self, color: Color) -> u32 {
        self.devotion_to(1 << color as u8)
    }
    /// A hybrid symbol shared by two requested colors contributes only once.
    pub fn devotion_to(&self, colors: u8) -> u32 {
        let colors = colors & COLORS;
        if colors == 0 || self.remaining == 0 {
            return 0;
        }
        self.two_or_color
            .iter()
            .enumerate()
            .filter(|(index, _)| colors & (1 << index) != 0)
            .map(|(_, &n)| u32::from(n))
            .sum::<u32>()
            + self
                .symbols
                .iter()
                .zip(MASKS)
                .filter(|(_, mask)| mask & colors != 0)
                .map(|(&count, _)| u32::from(count))
                .sum::<u32>()
    }
    /// The colors offered by each colored mana symbol, in mana-shard order.
    pub(crate) fn colored_symbols(&self) -> Vec<u8> {
        let mut pips = Vec::new();
        for (i, (mask, count)) in MASKS.iter().zip(self.symbols).enumerate() {
            if i == 16 {
                for (color, count) in self.two_or_color.iter().enumerate() {
                    pips.extend(std::iter::repeat_n(1 << color, usize::from(*count)));
                }
            }
            let mask = mask & COLORS;
            if mask != 0 {
                pips.extend(std::iter::repeat_n(mask, usize::from(count)));
            }
        }
        pips
    }
    /// Forge's color-availability check ignores quantities and the generic alternative on two-brid symbols.
    pub(crate) fn payable_with_colors(&self, colors: u8) -> bool {
        self.symbols[..phyrexian::FIRST]
            .iter()
            .zip(MASKS)
            .all(|(&count, mask)| count == 0 || mask & 63 == 0 || mask & colors != 0)
    }
    pub fn color_profile(&self) -> u8 {
        let colors = self
            .two_or_color
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .fold(0, |mask, (i, _)| mask | (1 << i));
        self.symbols
            .iter()
            .zip(MASKS)
            .filter(|(n, _)| **n > 0)
            .fold(colors, |mask, (_, pip)| mask | pip)
            & COLORS
    }
    pub fn planned_pips(&self) -> (usize, Vec<u8>) {
        let mut pips = Vec::new();
        for (i, &n) in self.symbols.iter().enumerate() {
            pips.extend(std::iter::repeat_n(MASKS[i], usize::from(n)));
        }
        (
            usize::from(self.generic)
                + self
                    .two_or_color
                    .iter()
                    .map(|&n| 2 * usize::from(n))
                    .sum::<usize>(),
            pips,
        )
    }
    pub fn convoke(&mut self, color: Color) -> bool {
        let shard = &mut self.symbols[color as usize];
        if color != Color::Colorless && *shard > 0 {
            *shard -= 1;
        } else if let Some(shard) = self.two_or_color.iter_mut().find(|n| **n > 0) {
            // ManaCostBeingPaid uses all possible uses for a convoke payment. Its two-or-color
            // shard priority is above ordinary hybrids, even for an off-color creature.
            *shard -= 1;
            self.remaining -= 2;
            return true;
        } else if color != Color::Colorless && self.symbols[phyrexian::FIRST + color as usize] > 0 {
            self.symbols[phyrexian::FIRST + color as usize] -= 1;
        } else if color != Color::Colorless
            && let Some((i, _)) = self.symbols[6..16]
                .iter()
                .enumerate()
                .find(|(i, n)| **n != 0 && MASKS[*i + 6] & (1 << color as u8) != 0)
        {
            self.symbols[i + 6] -= 1;
        } else if color != Color::Colorless
            && let Some(i) = (phyrexian::FIRST_HYBRID..self.symbols.len())
                .find(|&i| self.symbols[i] != 0 && MASKS[i] & (1 << color as u8) != 0)
        {
            self.symbols[i] -= 1;
        } else if self.generic > 0 {
            self.generic -= 1;
        } else {
            return false;
        }
        self.remaining -= 1;
        true
    }
    /// Forge removes identical printed shards, then applies unmatched shards against generic mana.
    pub(crate) fn subtract_printed(&mut self, printed: Self) {
        self.x_symbols = self.x_symbols.saturating_sub(printed.x_symbols);
        for (i, n) in printed
            .symbols
            .into_iter()
            .enumerate()
            .filter(|(_, n)| *n > 0)
        {
            let removed = self.symbols[i].min(n);
            self.symbols[i] -= removed;
            self.remaining -= u32::from(removed);
            // Each unmatched one-mana shard is a separate one-generic reduction.
            self.reduce_generic(n - removed);
        }
        for (i, n) in printed
            .two_or_color
            .into_iter()
            .enumerate()
            .filter(|(_, n)| *n > 0)
        {
            let removed = self.two_or_color[i].min(n);
            self.two_or_color[i] -= removed;
            self.remaining -= u32::from(removed) * 2;
            for _ in removed..n {
                self.subtract_generic_shards(2);
            }
        }
        self.subtract_generic_shards(u32::from(printed.generic));
    }

    pub(crate) fn subtract_generic_shards(&mut self, amount: u32) {
        let generic = amount.min(u32::from(self.generic));
        let mut pairs = (amount - generic) / 2;
        self.reduce_generic(generic as u16);
        if pairs == 0 {
            return;
        }
        for count in &mut self.two_or_color {
            let removed = u32::from(*count).min(pairs);
            *count -= removed as u16;
            self.remaining -= removed * 2;
            pairs -= removed;
        }
    }

    pub(crate) fn reduce_generic(&mut self, amount: u16) {
        let reduction = self.generic.min(amount);
        self.generic -= reduction;
        self.remaining -= u32::from(reduction);
    }
    pub fn remaining(&self) -> u32 {
        self.remaining
    }

    pub(crate) fn generic_component(self) -> u16 {
        self.generic
    }

    pub(crate) fn required_mana_colors(self) -> u8 {
        self.symbols[..5]
            .iter()
            .enumerate()
            .fold(0, |mask, (i, &n)| mask | (u8::from(n != 0) << i))
    }

    pub(crate) fn require_generic_colors(mut self, extra: u32, colors: u8) -> Option<(Self, u32)> {
        let colors = colors & COLORS;
        let count = colors.count_ones() as u16;
        let from_cost = self.generic.min(count);
        let extra = extra.checked_sub(u32::from(count - from_cost))?;
        self.reduce_generic(from_cost);
        for (i, symbol) in self.symbols[..5].iter_mut().enumerate() {
            if colors & (1 << i) != 0 {
                *symbol = symbol.checked_add(1)?;
            }
        }
        self.remaining = self.remaining.checked_add(u32::from(count))?;
        Some((self, extra))
    }
}
impl fmt::Display for ManaCost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.remaining() == 0 && self.x_symbols == 0 {
            return f.write_str("0");
        }
        for _ in 0..self.x_symbols {
            f.write_str("{X}")?;
        }
        if self.generic > 20 {
            for digit in self.generic.to_string().chars() {
                write!(f, "{{{digit}}}")?;
            }
        } else if self.generic > 0 {
            write!(f, "{{{}}}", self.generic)?;
        }
        for (i, (symbol, count)) in SYMBOLS.iter().zip(self.symbols).enumerate() {
            if i == 16 {
                for (color, &n) in SYMBOLS.iter().zip(&self.two_or_color) {
                    for _ in 0..n {
                        write!(f, "{{2/{color}}}")?;
                    }
                }
            }
            for _ in 0..count {
                write!(f, "{{{symbol}}}")?;
            }
        }
        Ok(())
    }
}

/// Printed mana value of the first face in Forge script notation, including hybrid and Phyrexian pips.
pub fn printed_mana_value(script: &str) -> u32 {
    let Some(cost) = script
        .lines()
        .find_map(|line| line.strip_prefix("ManaCost:"))
    else {
        return 0;
    };
    if cost == "no cost" {
        return 0;
    }
    cost.split_whitespace()
        .map(|pip| {
            if pip == "X" {
                0
            } else if let Ok(n) = pip.parse::<u32>() {
                n
            } else if pip.contains('2') {
                2
            } else {
                1
            }
        })
        .sum()
}
