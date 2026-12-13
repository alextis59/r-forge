//! Text deck imports. Match the most specific deck-line format first, then resolve
//! ambiguous groups against the installed card and edition databases.
use crate::{
    card_request::Request,
    catalog::Catalog,
    deck::Printed,
    printing::{Paper, Preference, PrintDb, Selection},
};
use regex::Regex;
use std::sync::LazyLock;

pub const CARD_NAME: &str = r#"\[?(?<cardname>[_a-zA-Z0-9à-ÿÀ-Ÿ&',.:!?+"/\-\s]+)\]?"#;
pub const SET_CODE: &str = r"(?<setcode>[a-zA-Z0-9_]{2,7})";
pub const COLLECTOR: &str =
    r"(?<collnr>\*?(?:[0-9A-Za-z]*[0-9][0-9A-Za-z]*|[0-9A-Z]+[a-z]?)(?:[-_★☇†Φ][0-9A-Za-z]*)*)";
pub const COUNT: &str = r"(?<count>[0-9]{1,2})(?<mult>x)?";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Format {
    CardSetCollector,
    SetCardCollector,
    CardCollectorSet,
    XMage,
    CardSet,
    SetCard,
    Card,
}
impl Format {
    pub const ALL: [Self; 7] = [
        Self::CardSetCollector,
        Self::SetCardCollector,
        Self::CardCollectorSet,
        Self::XMage,
        Self::CardSet,
        Self::SetCard,
        Self::Card,
    ];
    pub fn pattern(self) -> &'static Regex {
        &PATTERNS[self as usize]
    }
}
static PATTERNS: LazyLock<[Regex; 7]> = LazyLock::new(|| {
    let start = format!(r"^(?:(?<decsec>MB|SB|CM)\s*:\s*)?(?:{COUNT}\s)?\s*");
    let foil = r"(?<foil>\(F\)|\*[FE]\*)?";
    let card = CARD_NAME;
    let set = SET_CODE;
    let col = COLLECTOR;
    [
        format!(
            r"{card}\s*(?:\||\(|\[|\{{|\s){set}(?:\s|\)|\]|\}})?(?:\s+|\|\s*){col}\s*{foil}\s*"
        ),
        format!(r"(?:\(|\[|\{{)?{set}(?:\s+|\)|\]|\}}|\|)\s*{card}(?:\s+|\|\s*){col}\s*{foil}"),
        format!(r"{card}\s+<{col}>\s*(?:\(|\[|\{{)?{set}(?:\s+|\)|\]|\}}|\|)\s*{foil}"),
        format!(r"\[?{set}:{col}\]\s+{card}\s*{foil}"),
        format!(r"{card}\s*(?:\s|\||\(|\[|\{{)\s?{set}(?:\s|\)|\]|\}})?\s*{foil}"),
        format!(r"(?:\(|\[|\{{)?{set}(?:\s+|\)|\]|\}}|\|)\s*{card}\s*{foil}\s*"),
        format!(r"{card}\s*{foil}"),
    ]
    .map(|body| Regex::new(&format!("{start}{body}$")).unwrap())
});
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Main,
    Sideboard,
    Commander,
    Avatar,
    Planes,
    Schemes,
    Conspiracy,
    Dungeon,
    Attractions,
    Contraptions,
    Stickers,
}
impl Section {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "main" | "mainboard" | "deck" | "card" => Self::Main,
            "side" | "sideboard" | "sb" => Self::Sideboard,
            "commander" => Self::Commander,
            "avatar" => Self::Avatar,
            "planes" => Self::Planes,
            "schemes" => Self::Schemes,
            "conspiracy" => Self::Conspiracy,
            "dungeon" => Self::Dungeon,
            "attractions" => Self::Attractions,
            "contraptions" => Self::Contraptions,
            "stickers" => Self::Stickers,
            _ => return None,
        })
    }
    pub fn natural(card: Printed<'_>) -> Self {
        for (ty, sec) in [
            ("Conspiracy", Self::Conspiracy),
            ("Scheme", Self::Schemes),
            ("Vanguard", Self::Avatar),
            ("Plane", Self::Planes),
            ("Phenomenon", Self::Planes),
            ("Dungeon", Self::Dungeon),
            ("Attraction", Self::Attractions),
            ("Contraption", Self::Contraptions),
            ("Stickers", Self::Stickers),
        ] {
            if card.has_type(ty) {
                return sec;
            }
        }
        Self::Main
    }
    fn accepts(self, card: Printed<'_>) -> bool {
        match self {
            Self::Main | Self::Sideboard => !matches!(
                Self::natural(card),
                Self::Planes | Self::Schemes | Self::Avatar | Self::Dungeon | Self::Conspiracy
            ),
            Self::Commander => {
                card.can_lead()
                    || ["Planeswalker", "Instant", "Sorcery"]
                        .iter()
                        .any(|ty| card.has_type(ty))
            }
            other => other == Self::natural(card),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Legal,
    WrongSet,
    AfterCutoff,
    Banned,
    Restricted,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardToken<'a> {
    pub paper: Paper<'a>,
    pub quantity: u8,
    pub section: Option<Section>,
    pub explicit_set: bool,
    pub status: Status,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token<'a> {
    Card(CardToken<'a>),
    UnknownCard(String, u8),
    UnsupportedCard(String, u8),
    Section(Section),
    DeckName(String),
    Heading(Heading, String),
    Comment(String),
    Text(String),
    UnsupportedSection(String),
}
#[derive(Default)]
pub struct Limits<'a> {
    pub preference: Option<Preference>,
    pub before: Option<&'a str>,
    pub sets: Option<&'a [&'a str]>,
    pub banned: &'a [&'a str],
    pub restricted: &'a [&'a str],
    pub tiny_leaders: bool,
    pub sections: Option<&'a [Section]>,
}
type DeckSections = std::collections::BTreeMap<Section, std::collections::BTreeMap<String, u32>>;
struct ImportedDeck<'a> {
    name: String,
    metadata: Vec<&'a str>,
    sections: DeckSections,
}
pub struct Recognizer<'a> {
    pub prints: &'a PrintDb,
    pub cards: &'a Catalog,
    pub limits: Limits<'a>,
}
impl<'a> Recognizer<'a> {
    pub fn new(prints: &'a PrintDb, cards: &'a Catalog) -> Self {
        Self {
            prints,
            cards,
            limits: Limits::default(),
        }
    }
    pub fn set_game_format(
        &mut self,
        sets: &'a [&'a str],
        banned: &'a [&'a str],
        restricted: &'a [&'a str],
    ) {
        self.limits.sets = (!sets.is_empty()).then_some(sets);
        self.limits.banned = banned;
        self.limits.restricted = restricted;
    }
    pub fn preference(&self) -> Preference {
        self.limits.preference.unwrap_or(Preference::Latest)
    }
    fn section_allowed(&self, s: Section) -> bool {
        self.limits
            .sections
            .is_none_or(|allowed| allowed.contains(&s))
    }
    fn locate(&self, name: &str, set: Option<&str>, col: Option<&str>) -> Option<Paper<'a>> {
        if let Some(code) = set {
            return col
                .and_then(|cn| self.prints.from_set(name, code, None, Some(cn), false))
                .or_else(|| {
                    col.and_then(|cn| cn.parse().ok())
                        .and_then(|art| self.prints.from_set(name, code, Some(art), None, false))
                })
                .or_else(|| self.prints.from_set(name, code, None, None, false));
        }
        let sel = Selection {
            preference: Some(self.preference()),
            before: self.limits.before,
            sets: self.limits.sets.filter(|s| !s.is_empty()),
            ..Selection::default()
        };
        let choose = |sets| {
            self.prints
                .select(name, Selection { sets, ..sel })
                .or_else(|| {
                    sel.before.and_then(|_| {
                        self.prints.select(
                            name,
                            Selection {
                                sets,
                                before: None,
                                ..sel
                            },
                        )
                    })
                })
        };
        choose(sel.sets).or_else(|| sel.sets.and_then(|_| choose(None)))
    }
    fn classify(
        &self,
        p: Paper<'a>,
        quantity: u8,
        prefix: Option<Section>,
        current: Option<Section>,
        explicit_set: bool,
    ) -> CardToken<'a> {
        let ed = p.edition;
        let name = p.print.name.as_str();
        let status = if self
            .limits
            .sets
            .is_some_and(|s| !s.is_empty() && !s.contains(&ed.code.as_str()))
        {
            Status::WrongSet
        } else if self.limits.before.is_some_and(|d| ed.date.as_str() >= d) {
            Status::AfterCutoff
        } else if self.limits.banned.contains(&name)
            || (self.limits.tiny_leaders
                && self
                    .cards
                    .get(name)
                    .is_some_and(|s| !tiny_leaders_legal(name, s)))
        {
            Status::Banned
        } else if quantity > 1 && self.limits.restricted.contains(&name) {
            Status::Restricted
        } else {
            Status::Legal
        };
        let section = if matches!(status, Status::WrongSet | Status::AfterCutoff) {
            None
        } else {
            self.cards
                .get(name)
                .and_then(|s| Printed::read(s).ok())
                .map(|card| {
                    let natural = Section::natural(card);
                    if let Some(valid) = prefix.filter(|s| s.accepts(card)) {
                        return valid;
                    }
                    if let Some(section) = current {
                        return if section.accepts(card) {
                            section
                        } else {
                            natural
                        };
                    }
                    if natural == Section::Main
                        && self.section_allowed(Section::Commander)
                        && Section::Commander.accepts(card)
                    {
                        Section::Commander
                    } else if !self.section_allowed(natural) && Section::Main.accepts(card) {
                        Section::Main
                    } else {
                        natural
                    }
                })
        };
        CardToken {
            paper: p,
            quantity,
            section,
            explicit_set,
            status,
        }
    }
    pub fn card(&self, text: &str, current: Option<Section>) -> Option<Token<'a>> {
        let mut unknown = None;
        for format in Format::ALL {
            let Some(c) = format.pattern().captures(text.trim()) else {
                continue;
            };
            let get = |key| c.name(key).map(|m| m.as_str().trim());
            let raw = get("cardname")?;
            let req = Request::parse(raw);
            let qty = get("count").and_then(|v| v.parse().ok()).unwrap_or(1);
            let mut name = req.name;
            if self.prints.prints_of(name).next().is_none() {
                if let Some(found) = name.split_once("//").and_then(|(l, r)| {
                    [l.trim(), r.trim()]
                        .into_iter()
                        .find(|s| self.prints.prints_of(s).next().is_some())
                }) {
                    name = found;
                } else {
                    if get("count").is_some() {
                        unknown = Some(Token::UnknownCard(text.into(), 0));
                    }
                    continue;
                }
            }
            let set = get("setcode");
            let Some(mut paper) = self.locate(name, set, get("collnr")) else {
                if let Some(code) = set {
                    unknown = Some(Token::UnknownCard(format!("{name} [{code}]"), qty));
                }
                continue;
            };
            paper.foil |= req.foil || get("foil").is_some();
            let prefix = match get("decsec") {
                Some("CM") => Some(Section::Commander),
                Some("SB") => Some(Section::Sideboard),
                Some("MB") => Some(Section::Main),
                _ => None,
            };
            return Some(Token::Card(self.classify(
                paper,
                qty,
                prefix,
                current,
                set.is_some(),
            )));
        }
        unknown
    }
}
static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:https?|ftp|file):(?://|\\)+[\w:#@%/;$~_?+\-=\\.&]*").unwrap()
});
pub fn purge_links(line: &str) -> String {
    let result = URL.replace_all(line, "");
    let stripped = result.trim();
    stripped.strip_suffix("()").unwrap_or(stripped).to_owned()
}

pub mod headings;
mod token;
pub use token::{TokenKey, TokenKind};
fn tiny_leaders_legal(name: &str, script: &str) -> bool {
    const BANNED: &[&str] = &[
        "Ancestral Recall",
        "Balance",
        "Black Lotus",
        "Black Vise",
        "Channel",
        "Chaos Orb",
        "Contract From Below",
        "Counterbalance",
        "Darkpact",
        "Demonic Attorney",
        "Demonic Tutor",
        "Earthcraft",
        "Edric, Spymaster of Trest",
        "Falling Star",
        "Fastbond",
        "Flash",
        "Goblin Recruiter",
        "Grindstone",
        "Hermit Druid",
        "Imperial Seal",
        "Jeweled Bird",
        "Karakas",
        "Library of Alexandria",
        "Mana Crypt",
        "Mana Drain",
        "Mana Vault",
        "Metalworker",
        "Mind Twist",
        "Mishra's Workshop",
        "Mox Emerald",
        "Mox Jet",
        "Mox Pearl",
        "Mox Ruby",
        "Mox Sapphire",
        "Najeela, the Blade Blossom",
        "Necropotence",
        "Shahrazad",
        "Skullclamp",
        "Sol Ring",
        "Strip Mine",
        "Survival of the Fittest",
        "Sword of Body and Mind",
        "Time Vault",
        "Time Walk",
        "Timetwister",
        "Timmerian Fiends",
        "Tolarian Academy",
        "Umezawa's Jitte",
        "Vampiric Tutor",
        "Wheel of Fortune",
        "Yawgmoth's Will",
    ];
    !BANNED.contains(&name)
        && script
            .split("\nALTERNATE")
            .all(|face| crate::mana::printed_mana_value(face) <= 3)
}
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Heading {
    Mana,
    Type,
    Rarity,
    ManaValue,
}

impl<'a> Recognizer<'a> {
    pub fn non_card(&self, text: &str) -> Option<Token<'a>> {
        self.non_card_with_labels(text, |label| label)
    }
    pub fn non_card_with_labels(
        &self,
        text: &str,
        translate: impl Fn(&'static str) -> &str,
    ) -> Option<Token<'a>> {
        if let Some(sec) = headings::section_name(text) {
            return Some(if self.section_allowed(sec) {
                Token::Section(sec)
            } else {
                Token::UnsupportedSection(headings::word(text).unwrap_or(text).into())
            });
        }
        if let Some(n) = headings::cmc(text) {
            return Some(Token::Heading(Heading::ManaValue, format!("CMC: {n}")));
        }
        if let Some(s) = headings::rarity(text) {
            return (!s.trim().is_empty()).then(|| Token::Heading(Heading::Rarity, s.to_owned()));
        }
        if let Some(s) = headings::card_type(text) {
            return Some(Token::Heading(Heading::Type, s.to_owned()));
        }
        if let Some(s) = headings::mana_label(text, translate) {
            return Some(Token::Heading(Heading::Mana, s));
        }
        headings::deck_name(text).map(|s| Token::DeckName(s.trim().into()))
    }
    pub fn line(&self, raw: &str, current: Option<Section>) -> Option<Token<'a>> {
        if raw.trim().is_empty() {
            return None;
        }
        let clean = purge_links(&raw.trim().replace('’', "'"));
        let mut text = if clean.starts_with('#') {
            clean.replace('#', "")
        } else {
            clean.trim().to_owned()
        };
        if !text.contains("Summon:")
            && let Some((i, _)) = text.match_indices('/').find(|(i, _)| {
                *i > 0
                    && *i + 1 < text.len()
                    && text.as_bytes()[*i - 1] != b'/'
                    && text.as_bytes()[*i + 1] != b'/'
            })
        {
            text = format!("{} // {}", text[..i].trim_end(), text[i + 1..].trim_start());
        }
        if let Some(s) = text.strip_prefix("* ") {
            text = s.into();
        }
        if let Some(s) = text.strip_suffix("#!Commander") {
            text = format!("CM:{}", s.trim());
        } else if text.trim() == "[Conspiracy]" {
            text = format!("/ {text}");
        }
        self.card(&text, current)
            .or_else(|| self.non_card(&text))
            .or_else(|| {
                Some(if clean.starts_with("//") || clean.starts_with('#') {
                    Token::Comment(clean)
                } else {
                    Token::Text(clean)
                })
            })
    }
    pub fn parse_list(&self, lines: &[&str], include_limited: bool) -> Vec<Token<'a>> {
        let mut tokens = Vec::new();
        let mut section = None;
        for &line in lines {
            let Some(token) = self.line(line, section) else {
                continue;
            };
            match &token {
                Token::DeckName(_) => {
                    tokens.insert(0, token);
                    continue;
                }
                Token::Section(s) => section = Some(*s),
                Token::Card(c)
                    if c.status == Status::Legal
                        || (include_limited
                            && matches!(c.status, Status::Banned | Status::Restricted)) =>
                {
                    if let Some(s) = c.section {
                        if !self.section_allowed(s) {
                            tokens.push(Token::UnsupportedCard(
                                format!("{} [{}]", c.paper.print.name, c.paper.edition.code),
                                c.quantity,
                            ));
                            continue;
                        }
                        if section != Some(s) {
                            let pos = tokens.len()
                                - usize::from(matches!(tokens.last(), Some(Token::Heading(..))));
                            tokens.insert(pos, Token::Section(s));
                            section = Some(s);
                        }
                    }
                }
                _ => {}
            }
            tokens.push(token);
        }
        tokens
    }
    /// Import an exported text list. The CLI starts in Main so a heading-free list
    /// of spells can be played as constructed. Explicit CM/SB prefixes take precedence.
    pub fn import(&self, text: &str, default_name: &str) -> Result<String, String> {
        self.import_with_policy(text, default_name, false)
    }
    /// Apply Forge's generated-deck mana repair to Main and append removed printings to Sideboard.
    pub fn repair_mana_base(&self, text: &str, default_name: &str) -> Result<String, String> {
        self.import_with_policy(text, default_name, true)
    }
    fn read_deck<'t>(&self, text: &'t str, default_name: &str) -> Result<ImportedDeck<'t>, String> {
        use std::collections::BTreeMap;
        let mut name = default_name.to_owned();
        let mut current = Some(Section::Main);
        let mut metadata = Vec::new();
        let mut reading_metadata = false;
        let mut sectioned = false;
        let mut sections = BTreeMap::<Section, BTreeMap<String, u32>>::new();
        for (idx, line) in text.lines().enumerate() {
            let error = |why: &str| format!("line {}: {why}: {line}", idx + 1);
            let line = line.trim();
            if line.eq_ignore_ascii_case("[metadata]") {
                reading_metadata = true;
                sectioned = true;
                continue;
            }
            if let Some(sec) = line
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .and_then(Section::named)
            {
                reading_metadata = false;
                sectioned = true;
                current = Some(sec);
                continue;
            }
            if reading_metadata {
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let (key, value) = line
                    .split_once('=')
                    .ok_or_else(|| error("invalid deck metadata"))?;
                if key.trim().eq_ignore_ascii_case("name") {
                    name = value.trim().into();
                } else {
                    metadata.push(line);
                }
                continue;
            }
            if sectioned
                && let Some((count, raw)) = line.split_once(char::is_whitespace)
                && let Ok(n) = count.parse::<u32>()
            {
                if raw.contains("|#") {
                    return Err(error("unsupported card flags"));
                }
                let raw = raw.trim();
                if raw.contains('|') || self.prints.request(raw).is_some() {
                    let p = self
                        .prints
                        .request(raw)
                        .ok_or_else(|| error("unknown printing"))?;
                    let section = current.unwrap_or(Section::Main);
                    if n == 0 || n > 10000 || !self.section_allowed(section) {
                        return Err(error("invalid deck entry"));
                    }
                    let count = sections
                        .entry(section)
                        .or_default()
                        .entry(p.request())
                        .or_default();
                    *count = count
                        .checked_add(n)
                        .ok_or_else(|| error("quantity overflow"))?;
                    continue;
                }
            }
            match self.line(line, current) {
                None | Some(Token::Comment(_) | Token::Heading(..)) => {}
                Some(Token::DeckName(n)) => name = n,
                Some(Token::Section(sec)) => current = Some(sec),
                Some(Token::Card(t)) if t.status == Status::Legal && t.quantity > 0 => {
                    let sec = t.section.ok_or_else(|| error("unrecognized card type"))?;
                    if !self.section_allowed(sec) {
                        return Err(error("unsupported deck section"));
                    }
                    *sections
                        .entry(sec)
                        .or_default()
                        .entry(t.paper.request())
                        .or_default() += u32::from(t.quantity);
                    current = Some(sec);
                }
                _ => return Err(error("cannot import entry")),
            }
        }
        if sections.is_empty() {
            return Err("deck contains no cards".into());
        }
        Ok(ImportedDeck {
            name,
            metadata,
            sections,
        })
    }

    pub fn ai_deck_complaints(
        &self,
        text: &str,
        mode: crate::deck_ai::AiMode,
        allow_flat_mc_cards: bool,
    ) -> Result<crate::deck_ai::Complaints, String> {
        let deck = self.read_deck(text, "")?;
        crate::deck_ai::complaints(
            &deck.sections,
            self.cards,
            self.prints,
            mode,
            allow_flat_mc_cards,
        )
    }
    /// Resolve a main deck and its sideboard to individual printings for match play.
    pub fn match_cards(
        &self,
        text: &str,
        default_name: &str,
    ) -> Result<crate::deck::DeckList<crate::printing::Paper<'a>>, String> {
        let deck = self.read_deck(text, default_name)?;
        let cards = |sec| {
            let mut cards = Vec::new();
            for (request, &count) in deck.sections.get(&sec).into_iter().flatten() {
                let paper = self
                    .prints
                    .request(request)
                    .ok_or_else(|| format!("unknown printing {request}"))?;
                cards.extend(std::iter::repeat_n(paper, count as usize));
            }
            Ok::<_, String>(cards)
        };
        let mut result = crate::deck::DeckList::new(deck.name, cards(Section::Main)?);
        result.sideboard = cards(Section::Sideboard)?;
        result.stickers = cards(Section::Stickers)?;
        result.attractions = cards(Section::Attractions)?;
        result.commanders = cards(Section::Commander)?;
        Ok(result)
    }
    fn import_with_policy(
        &self,
        text: &str,
        default_name: &str,
        repair: bool,
    ) -> Result<String, String> {
        let ImportedDeck {
            name,
            metadata,
            mut sections,
        } = self.read_deck(text, default_name)?;
        if repair && let Some(entries) = sections.get(&Section::Main) {
            let main = entries
                .iter()
                .map(|(key, &n)| {
                    self.prints
                        .request(key)
                        .map(|p| (p, n as usize))
                        .ok_or_else(|| format!("missing printing {key}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut base =
                crate::deck_mana_base::ManaBase::from_counts(main, self.cards, self.prints, true)?;
            let mut moved = Vec::new();
            if base.fix_with(|p, n| moved.push((p, n))) != 0 {
                let main = base
                    .counts()
                    .iter()
                    .map(|&(p, n)| {
                        u32::try_from(n)
                            .map(|n| (p.request(), n))
                            .map_err(|_| "quantity overflow")
                    })
                    .collect::<Result<_, _>>()?;
                sections.insert(Section::Main, main);
                for (p, n) in moved {
                    let count = sections
                        .entry(Section::Sideboard)
                        .or_default()
                        .entry(p.request())
                        .or_default();
                    *count = count
                        .checked_add(n.try_into().map_err(|_| "quantity overflow")?)
                        .ok_or("quantity overflow")?;
                }
            }
        }
        let mut out = format!("[metadata]\nName={name}\n");
        for line in metadata {
            out += line;
            out.push('\n');
        }
        for (sec, entries) in sections {
            out += &format!("[{sec:?}]\n");
            for (entry, n) in entries {
                out += &format!("{n} {entry}\n");
            }
        }
        Ok(out)
    }
}
