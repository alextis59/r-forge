//! Forge deck sections and the printed rules used when choosing commanders.
use crate::card_request::Request;
use std::collections::{BTreeMap, BTreeSet};

pub mod generation;
pub mod precons;

#[derive(Clone, Debug)]
pub struct DeckList<C> {
    pub name: String,
    pub main: Vec<C>,
    pub sideboard: Vec<C>,
    pub commanders: Vec<C>,
    pub avatars: Vec<C>,
    pub stickers: Vec<C>,
    pub attractions: Vec<C>,
    pub alt_commanders: Vec<String>,
    pub key_cards: Vec<String>,
}
impl<C> DeckList<C> {
    pub fn new(name: impl Into<String>, main: Vec<C>) -> Self {
        Self {
            name: name.into(),
            main,
            sideboard: Vec::new(),
            commanders: Vec::new(),
            avatars: Vec::new(),
            stickers: Vec::new(),
            attractions: Vec::new(),
            alt_commanders: Vec::new(),
            key_cards: Vec::new(),
        }
    }
    pub fn add_alternate(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !self.alt_commanders.iter().any(|x| x == name) {
            self.alt_commanders.push(name.into());
        }
    }
    pub fn parse(
        text: &str,
        mut resolve: impl FnMut(&str) -> Result<C, String>,
    ) -> Result<Self, String>
    where
        C: Clone,
    {
        Self::parse_entries(text, |raw| resolve(Request::parse(raw).name))
    }
    /// Resolve complete Forge requests, retaining their printing and finish.
    pub fn parse_entries(
        text: &str,
        mut resolve: impl FnMut(&str) -> Result<C, String>,
    ) -> Result<Self, String>
    where
        C: Clone,
    {
        let mut deck = Self::new("", vec![]);
        let mut section = String::new();
        for line in text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            if line.starts_with('[') {
                section = line.to_ascii_lowercase();
                if !matches!(
                    section.as_str(),
                    "[main]"
                        | "[sideboard]"
                        | "[commander]"
                        | "[avatar]"
                        | "[stickers]"
                        | "[attractions]"
                        | "[metadata]"
                ) {
                    return Err(format!("unsupported deck section {line}"));
                }
            } else if section == "[metadata]" {
                if let Some((key, value)) = line.split_once('=') {
                    if key.trim().eq_ignore_ascii_case("Name") {
                        deck.name = value.trim().into();
                    }
                    if key.trim().eq_ignore_ascii_case("KeyCards") {
                        for name in value.split(';').map(str::trim).filter(|n| !n.is_empty()) {
                            if !deck.key_cards.iter().any(|k| k == name) {
                                deck.key_cards.push(name.to_owned());
                            }
                        }
                    }
                    if key.trim().eq_ignore_ascii_case("AltCommanders") {
                        for name in value.split(';') {
                            deck.add_alternate(name);
                        }
                    }
                }
            } else {
                let dst = match section.as_str() {
                    "[main]" => &mut deck.main,
                    "[sideboard]" => &mut deck.sideboard,
                    "[stickers]" => &mut deck.stickers,
                    "[attractions]" => &mut deck.attractions,
                    "[commander]" => &mut deck.commanders,
                    "[avatar]" => &mut deck.avatars,
                    _ => return Err("expected deck section".into()),
                };
                let (count, raw) = line
                    .split_once(char::is_whitespace)
                    .ok_or("expected quantity and card")?;
                if raw.contains("|#") {
                    return Err("unsupported card flags".into());
                }
                let n = count.parse::<usize>().map_err(|_| "invalid quantity")?;
                if n == 0 || n > 10000 - dst.len() {
                    return Err("invalid or oversized deck".into());
                }
                let card = resolve(raw.trim())?;
                dst.extend(std::iter::repeat_n(card, n));
            }
        }
        Ok(deck)
    }
    pub fn to_dck(&self, name: impl Fn(&C) -> &str) -> String {
        let mut out = format!("[metadata]\nName={}\n", self.name);
        if !self.key_cards.is_empty() {
            out += &format!("KeyCards={}\n", self.key_cards.join(";"));
        }
        if !self.alt_commanders.is_empty() {
            out += &format!("AltCommanders={}\n", self.alt_commanders.join(";"));
        }
        for (section, cards) in [
            ("Commander", &self.commanders),
            ("Main", &self.main),
            ("Sideboard", &self.sideboard),
            ("Avatar", &self.avatars),
            ("Stickers", &self.stickers),
            ("Attractions", &self.attractions),
        ] {
            if section != "Main" && cards.is_empty() {
                continue;
            }
            out += &format!("[{section}]\n");
            let mut counts = BTreeMap::new();
            for card in cards {
                *counts.entry(name(card)).or_insert(0usize) += 1;
            }
            for (card, n) in counts {
                out += &format!("{n} {card}\n");
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Printed<'a> {
    pub name: &'a str,
    pub types: &'a str,
    pub oracle: &'a str,
    pub identity: u8,
    pub script: &'a str,
}
fn mask(c: char) -> u8 {
    match c {
        'W' => 1,
        'U' => 2,
        'B' => 4,
        'R' => 8,
        'G' => 16,
        _ => 0,
    }
}
pub(crate) fn front_colors(
    cost: &str,
    indicator: Option<&str>,
    devoid: bool,
) -> Result<u8, String> {
    if devoid {
        return Ok(0);
    }
    let Some(colors) = indicator else {
        return Ok(if cost.eq_ignore_ascii_case("no cost") {
            0
        } else {
            cost.chars()
                .fold(0, |a, c| a | mask(c.to_ascii_uppercase()))
        });
    };
    colors.split(',').try_fold(0, |mask, name| {
        Ok(mask
            | match name.trim().to_ascii_lowercase().as_str() {
                "white" | "w" => 1,
                "blue" | "u" => 2,
                "black" | "b" => 4,
                "red" | "r" => 8,
                "green" | "g" => 16,
                "all" => 31,
                "colorless" => 0,
                _ => return Err(format!("unsupported color {name}")),
            })
    })
}
fn text_identity(oracle: &str) -> u8 {
    let (mut reminder, mut symbol, mut colors) = (false, false, 0);
    for (i, c) in oracle.char_indices() {
        match c {
            '(' => reminder = i > 0,
            ')' => reminder = false,
            '{' => symbol = true,
            '}' => symbol = false,
            _ if symbol && !reminder => colors |= mask(c),
            _ => {}
        }
    }
    colors
}
/// Forge CoreType's game piece classification, independent of deck section.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GamePieceType {
    Card,
    Planar,
    Scheme,
    Dungeon,
    StickerSheet,
    Avatar,
}
impl<'a> Printed<'a> {
    pub fn game_piece_type(self) -> GamePieceType {
        self.types
            .split_whitespace()
            .find_map(|t| {
                Some(match t {
                    "Plane" | "Phenomenon" => GamePieceType::Planar,
                    "Scheme" => GamePieceType::Scheme,
                    "Dungeon" => GamePieceType::Dungeon,
                    "Stickers" => GamePieceType::StickerSheet,
                    "Vanguard" => GamePieceType::Avatar,
                    _ => return None,
                })
            })
            .unwrap_or(GamePieceType::Card)
    }
    pub fn is_variant(self) -> bool {
        crate::recognizer::Section::natural(self) != crate::recognizer::Section::Main
    }
    pub fn read(script: &'a str) -> Result<Self, String> {
        let field = |prefix| script.lines().find_map(|l| l.strip_prefix(prefix));
        let name = field("Name:").ok_or("missing name")?;
        let types = field("Types:").ok_or("missing types")?;
        let oracle = field("Oracle:").unwrap_or("");
        let mut identity = 0;
        for face in script.split("ALTERNATE") {
            let face_field = |k| face.lines().find_map(|l| l.strip_prefix(k));
            let cost = face_field("ManaCost:").unwrap_or("");
            let face_color = if let Some(colors) = face_field("Colors:") {
                colors
                    .split(',')
                    .map(|s| match s.trim().to_ascii_lowercase().as_str() {
                        "white" | "w" => 1,
                        "blue" | "u" => 2,
                        "black" | "b" => 4,
                        "red" | "r" => 8,
                        "green" | "g" => 16,
                        _ => 0,
                    })
                    .fold(0, |a, b| a | b)
            } else {
                cost.chars().fold(0, |a, c| a | mask(c))
            };
            identity |= face_color | text_identity(face_field("Oracle:").unwrap_or(""));
        }
        if script.lines().any(|l| {
            l.starts_with("S:")
                && l.contains("CharacteristicDefining$ True")
                && l.contains("SetColor$ All")
        }) {
            identity = 31;
        }
        Ok(Self {
            name,
            types,
            oracle,
            identity,
            script,
        })
    }
    /// Actual color of the front face in hand. Rules text and other faces only contribute to identity.
    pub fn front_colors(&self) -> Result<u8, String> {
        let face = self.script.split("ALTERNATE").next().unwrap_or("");
        let field = |prefix| face.lines().find_map(|l| l.strip_prefix(prefix));
        front_colors(
            field("ManaCost:").unwrap_or(""),
            field("Colors:"),
            self.keyword("Devoid"),
        )
    }
    pub fn has_type(&self, ty: &str) -> bool {
        self.types.split_whitespace().any(|s| s == ty)
    }
    fn keywords(&self) -> impl Iterator<Item = &str> {
        self.script
            .lines()
            .take_while(|l| *l != "ALTERNATE")
            .filter_map(|l| l.strip_prefix("K:"))
    }
    pub fn keyword(&self, key: &str) -> bool {
        self.keywords().any(|s| s == key)
    }
    pub fn can_lead(&self) -> bool {
        self.oracle.contains("can be your commander")
            || self.has_type("Background")
            || self.has_type("Legendary")
                && (self.has_type("Creature")
                    || self.has_type("Vehicle")
                    || self.has_type("Spacecraft")
                        && self.script.lines().any(|l| l.starts_with("PT:")))
    }
    fn doctor(&self) -> bool {
        self.types.ends_with("Creature Time Lord Doctor")
    }
    fn partner_field(&self, prefix: &str) -> Option<&str> {
        self.keywords()
            .find_map(|k| k.strip_prefix(prefix))
            .and_then(|s| s.split(':').next())
    }
    pub fn partners(&self, other: &Self) -> bool {
        if self.name == other.name {
            return false;
        }
        self.keyword("Partner") && other.keyword("Partner")
            || self.partner_field("Partner with:") == Some(other.name)
                && other.partner_field("Partner with:") == Some(self.name)
            || self
                .partner_field("Partner:")
                .is_some_and(|p| Some(p) == other.partner_field("Partner:"))
            || self.keyword("Choose a Background") && other.has_type("Background")
            || other.keyword("Choose a Background") && self.has_type("Background")
            || self.keyword("Doctor's companion") && other.doctor()
            || other.keyword("Doctor's companion") && self.doctor()
    }
    fn wild_color(&self) -> bool {
        self.script.lines().any(|l| {
            l.contains("CharacteristicDefining$ True") && l.contains("SetColor$ ChosenColor")
        })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Default,
    Suggested,
    Other,
}
#[derive(Clone, Debug)]
pub struct CommanderOption<'a> {
    pub cards: Vec<Printed<'a>>,
    pub kind: Kind,
}

impl<'a> DeckList<Printed<'a>> {
    pub fn with_commanders(&self, cards: &[Printed<'a>]) -> Result<Self, String> {
        let mut deck = self.clone();
        deck.main.append(&mut deck.commanders);
        for &card in cards {
            let i = deck
                .main
                .iter()
                .position(|c| c.name == card.name)
                .ok_or_else(|| format!("{} is absent from deck", card.name))?;
            deck.commanders.push(deck.main.remove(i));
        }
        Ok(deck)
    }
    /// Only the commander's eligibility, partnership and color identity. A short test deck can satisfy these.
    pub fn commander_problem(&self) -> Option<String> {
        let commanders = &self.commanders;
        if commanders.is_empty() {
            return Some("is missing a commander".into());
        }
        if commanders.len() > 2 {
            return Some("has too many commanders".into());
        }
        if commanders.iter().any(|c| !c.can_lead()) {
            return Some("has an illegal commander".into());
        }
        if commanders.len() == 2 && !commanders[0].partners(&commanders[1]) {
            return Some("has an illegal commander partnership".into());
        }
        let mut colors = commanders.iter().fold(0, |a, c| a | c.identity);
        let mut wild = commanders.iter().filter(|c| c.wild_color()).count() as u32;
        let mut basic_names = BTreeSet::new();
        let mut bad = BTreeSet::new();
        for c in &self.main {
            if colors == 0 && c.has_type("Basic") && c.has_type("Land") {
                basic_names.insert(c.name);
                if basic_names.len() < 2 {
                    continue;
                }
            }
            let missing = c.identity & !colors;
            if missing.count_ones() > wild {
                bad.insert(c.name);
            } else {
                colors |= missing;
                wild -= missing.count_ones();
            }
        }
        if bad.is_empty() {
            None
        } else {
            Some(format!(
                "contains one or more cards that do not match the commanders color identity:\n{}",
                bad.into_iter().collect::<Vec<_>>().join("\n")
            ))
        }
    }
    pub fn conformance_problem(&self) -> Option<String> {
        if let Some(p) = self.commander_problem() {
            return Some(p);
        }
        if self.main.len() + self.commanders.len() != 100 {
            return Some("must contain exactly 100 cards including commanders".into());
        }
        static BANNED: std::sync::OnceLock<BTreeSet<&str>> = std::sync::OnceLock::new();
        let banned = BANNED.get_or_init(|| {
            include_str!("../resources/formats/Commander.txt")
                .lines()
                .filter_map(|line| line.strip_prefix("Banned:"))
                .flat_map(|cards| cards.split(';'))
                .map(str::trim)
                .collect()
        });
        let illegal: BTreeSet<_> = self
            .main
            .iter()
            .chain(&self.commanders)
            .map(|c| c.name)
            .filter(|name| banned.contains(name))
            .collect();
        if !illegal.is_empty() {
            return Some(format!(
                "contains the following illegal cards:\n{}",
                illegal.into_iter().collect::<Vec<_>>().join("\n")
            ));
        }
        let mut counts = BTreeMap::new();
        for c in self.main.iter().chain(&self.commanders) {
            if (c.has_type("Basic") && c.has_type("Land"))
                || c.keyword("A deck can have any number of cards named CARDNAME.")
            {
                continue;
            }
            let limit = c
                .keywords()
                .find_map(|k| {
                    k.strip_prefix("DeckLimit:")?
                        .split(':')
                        .next()?
                        .parse::<usize>()
                        .ok()
                })
                .unwrap_or(1);
            let count = counts.entry(c.name).or_insert(0);
            *count += 1;
            if *count > limit {
                return Some(format!(
                    "must not contain more than {limit} copies of {}",
                    c.name
                ));
            }
        }
        None
    }
    pub fn can_lead_alone(&self, c: Printed<'a>) -> bool {
        c.can_lead()
            && !c.has_type("Background")
            && self
                .with_commanders(&[c])
                .is_ok_and(|d| d.commander_problem().is_none())
    }
    pub fn partners_for(&self, c: Printed<'a>) -> Vec<Printed<'a>> {
        if !c.can_lead() {
            return vec![];
        }
        let mut partners = BTreeMap::new();
        for &p in self.main.iter().chain(&self.commanders) {
            if c.partners(&p)
                && self
                    .with_commanders(&[c, p])
                    .is_ok_and(|d| d.commander_problem().is_none())
            {
                partners.entry(p.name).or_insert(p);
            }
        }
        partners.into_values().collect()
    }
    pub fn options(&self) -> Vec<CommanderOption<'a>> {
        let mut options = Vec::new();
        if !self.commanders.is_empty() {
            options.push(CommanderOption {
                cards: self.commanders.clone(),
                kind: Kind::Default,
            });
        }
        let candidate = |c: Printed<'a>| {
            self.can_lead_alone(c)
                || c.can_lead() && !c.has_type("Background") && !self.partners_for(c).is_empty()
        };
        let mut add = |c, kind| {
            if candidate(c) {
                options.push(CommanderOption {
                    cards: vec![c],
                    kind,
                });
            }
        };
        if self.commanders.len() > 1 {
            let mut halves = self.commanders.clone();
            halves.sort_by_key(|c| c.name);
            for c in halves {
                add(c, Kind::Other);
            }
        }
        let mut pool = BTreeMap::new();
        for &c in &self.main {
            pool.entry(c.name.to_lowercase()).or_insert(c);
        }
        for c in &self.commanders {
            pool.remove(&c.name.to_lowercase());
        }
        for name in &self.alt_commanders {
            if let Some(c) = pool.remove(&name.to_lowercase()) {
                add(c, Kind::Suggested);
            }
        }
        let mut others: Vec<_> = pool.into_values().collect();
        others.sort_by_key(|c| c.name);
        for c in others {
            add(c, Kind::Other);
        }
        options
    }
}
