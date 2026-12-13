//! Forge edition files, printed cards, and art selection. Dates are ISO calendar dates.
use crate::card_request::Request;
use crate::catalog::{Catalog, forge_home};
use regex::Regex;
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    sync::LazyLock,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Edition {
    pub code: String,
    pub code2: String,
    pub scryfall: String,
    pub name: String,
    pub date: String,
    pub kind: String,
    pub border: String,
}
impl Edition {
    pub(crate) fn from_meta(meta: &HashMap<String, &str>) -> Result<Self, String> {
        let get = |k: &str| meta.get(k).copied().unwrap_or("");
        let code = meta
            .get("code")
            .copied()
            .filter(|c| !c.is_empty())
            .ok_or("missing set code")?;
        let fallback = |k: &str| meta.get(k).copied().unwrap_or(code);
        Ok(Self {
            code: code.into(),
            code2: fallback("code2").into(),
            scryfall: fallback("scryfallcode").to_lowercase(),
            name: get("name").into(),
            date: get("date").into(),
            kind: get("type").to_ascii_uppercase(),
            border: meta
                .get("border")
                .copied()
                .unwrap_or("Black")
                .to_ascii_uppercase(),
        })
    }
    pub fn regular(&self) -> bool {
        matches!(self.kind.as_str(), "CORE" | "EXPANSION" | "REPRINT")
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Preference {
    Latest,
    LatestRegular,
    Original,
    OriginalRegular,
    OriginalBlack,
    OriginalBlackRegular,
}
use Preference::*;
impl Preference {
    pub const ALL: [Self; 6] = [
        Latest,
        LatestRegular,
        Original,
        OriginalRegular,
        OriginalBlack,
        OriginalBlackRegular,
    ];
    pub fn new(latest: bool, regular: bool, black: bool) -> Self {
        match (latest, regular, black) {
            (true, false, _) => Latest,
            (true, true, _) => LatestRegular,
            (false, false, false) => Original,
            (false, true, false) => OriginalRegular,
            (false, false, true) => OriginalBlack,
            (false, true, true) => OriginalBlackRegular,
        }
    }
    pub fn from_setting(value: &str) -> Self {
        let setting = value.to_ascii_lowercase();
        let latest = setting.contains("latest")
            || !(setting.contains("original") || setting.contains("earliest"));
        Self::new(latest, setting.contains("core"), setting.contains("black"))
    }
    pub fn latest(self) -> bool {
        matches!(self, Latest | LatestRegular)
    }
    pub fn regular(self) -> bool {
        matches!(self, LatestRegular | OriginalRegular | OriginalBlackRegular)
    }
    pub fn black(self) -> bool {
        matches!(self, OriginalBlack | OriginalBlackRegular)
    }
    pub fn accepts(self, e: Option<&Edition>) -> bool {
        e.is_some_and(|e| {
            (!self.regular() || e.regular()) && (!self.black() || e.border == "BLACK")
        })
    }
    pub fn rank(self, e: Option<&Edition>) -> u8 {
        match e.map(|ed| ed.kind.as_str()) {
            None | Some("CORE" | "EXPANSION") => 0,
            _ if !self.black() => 0,
            Some(
                "REPRINT" | "PROMO" | "COLLECTOR_EDITION" | "ONLINE" | "BOXED_SET" | "DUEL_DECK",
            ) => 2,
            _ => 1,
        }
    }
    pub fn compare(self, a: &Edition, b: &Edition) -> Ordering {
        (self.regular() && !a.regular())
            .cmp(&(self.regular() && !b.regular()))
            .then_with(|| {
                (self.black() && a.border != "BLACK").cmp(&(self.black() && b.border != "BLACK"))
            })
            .then_with(|| self.rank(Some(a)).cmp(&self.rank(Some(b))))
            .then_with(|| {
                if self.latest() {
                    b.date.cmp(&a.date)
                } else {
                    a.date.cmp(&b.date)
                }
            })
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Print {
    pub name: String,
    pub collector: String,
    pub rarity: char,
    pub art: usize,
    pub artist: String,
    pub variant: String,
    pub flavor_name: String,
    pub conventional: bool,
    edition: usize,
    basic: bool,
}
impl Print {
    fn unassigned(name: String, basic: bool, edition: usize) -> Self {
        Self {
            name,
            basic,
            edition,
            art: 1,
            rarity: 'S',
            collector: "N.A.".into(),
            artist: String::new(),
            variant: String::new(),
            flavor_name: String::new(),
            conventional: false,
        }
    }
    pub fn display_name(&self) -> &str {
        if self.flavor_name.is_empty() {
            &self.name
        } else {
            &self.flavor_name
        }
    }
    pub fn is_basic_land(&self) -> bool {
        self.basic
    }
}
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Paper<'a> {
    pub print: &'a Print,
    pub edition: &'a Edition,
    pub foil: bool,
}
impl AsRef<str> for Paper<'_> {
    fn as_ref(&self) -> &str {
        &self.print.name
    }
}
impl Paper<'_> {
    pub fn request(&self) -> String {
        let p = self.print;
        let marker = if self.foil { "+" } else { "" };
        format!(
            "{}{marker}|{}|{}|[{}]",
            p.name, self.edition.code, p.art, p.collector
        )
    }
}
#[derive(Clone, Copy, Default)]
pub struct Selection<'a> {
    pub preference: Option<Preference>,
    pub art: Option<usize>,
    pub before: Option<&'a str>,
    pub after: Option<&'a str>,
    pub sets: Option<&'a [&'a str]>,
}
pub struct PrintDb {
    images: local_images::LocalImages,
    pub editions: Vec<Edition>,
    pub prints: Vec<Print>,
    codes: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
    aliases: HashMap<String, String>,
    conjured: HashMap<usize, HashSet<String>>,
}
static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(.?[0-9A-Z-]+\S*[A-Z]*)\s)?(?:([SCURML])\s)?([^@$]+?)(?: @([^$]*?))?(?: \$\{(.+)\})?$").unwrap()
});
static PARAM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""([^"]+)"\s*:\s*"([^"]+)""#).unwrap());
const SECTIONS: &[&str] = &[
    "cards",
    "special slot",
    "precon product",
    "borderless",
    "etched",
    "showcase",
    "full art",
    "extended art",
    "alternate art",
    "retro frame",
    "buy a box",
    "promo",
    "prerelease promo",
    "bundle",
    "box topper",
    "jumpstart",
    "rebalanced",
    "eternal",
    "conjured",
    "scheme",
    "printsheets",
];

fn collector_key(s: &str) -> String {
    if s.is_empty() {
        return "50000".into();
    }
    if let Ok(n) = s.parse::<i32>() {
        return format!("{n:05}");
    }
    let digits = s.chars().filter(char::is_ascii_digit).collect::<String>();
    let rest = s
        .chars()
        .filter(|c| !c.is_ascii_digit())
        .collect::<String>();
    let n = digits.parse::<u32>().unwrap_or(0);
    if n > 0 && s.starts_with(&digits) {
        format!("{n:05}{rest}")
    } else {
        format!("{rest}{n:05}")
    }
}
fn number_base(n: &str) -> u32 {
    let digits = n.bytes().take(9).take_while(u8::is_ascii_digit).count();
    n[..digits].parse().unwrap_or(u32::MAX)
}
impl PrintDb {
    pub fn installed(cards: &Catalog) -> Result<Self, String> {
        let mut db = Self::open(&forge_home().join("res/editions"), cards)?;
        db.set_card_picture_directory(local_images::default_directory());
        Ok(db)
    }
    pub fn open(path: &Path, cards: &Catalog) -> Result<Self, String> {
        Self::with_options(path, cards, false, true)
    }
    pub fn with_options(
        path: &Path,
        cards: &Catalog,
        include_nonlegal: bool,
        include_unassigned: bool,
    ) -> Result<Self, String> {
        let mut db = Self {
            images: Default::default(),
            editions: vec![],
            prints: vec![],
            codes: HashMap::new(),
            by_name: HashMap::new(),
            aliases: HashMap::new(),
            conjured: HashMap::new(),
        };
        let mut paths = fs::read_dir(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .map(|r| r.map(|v| v.path()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        paths.sort();
        // Index names once. Some split cards have their two faces printed as one name.
        let mut rules = HashMap::new();
        let mut primary = Vec::new();
        let mut filtered = HashSet::new();
        for script in cards.scripts() {
            let names: Vec<_> = script
                .lines()
                .filter_map(|s| s.trim_start_matches('\u{feff}').strip_prefix("Name:"))
                .map(str::trim)
                .collect();
            let Some(&first) = names.first() else {
                continue;
            };
            let basic = script
                .lines()
                .find_map(|s| s.strip_prefix("Types:"))
                .is_some_and(|t| t.split_whitespace().any(|t| t == "Basic"));
            let full_name = crate::catalog::printed_name(script, first).into_owned();
            primary.push((full_name, basic));
            rules.insert(first.to_lowercase(), basic);
            if names.len() > 1 {
                rules.insert(names.join(" // ").to_lowercase(), basic);
            }
            for &face in names.iter().skip(1) {
                db.aliases
                    .entry(face.to_lowercase())
                    .or_insert_with(|| first.to_lowercase());
            }
        }
        for path in paths
            .iter()
            .filter(|p| p.extension().is_some_and(|ext| ext == "txt"))
        {
            let contents =
                fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            db.add_edition(&contents, &rules, cards, &mut filtered)
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        if !include_nonlegal {
            db.prints.retain(|p| p.basic || !filtered.contains(&p.name));
        }
        if include_unassigned {
            let edition = db.unknown_edition();
            let present: HashSet<_> = db.prints.iter().map(|p| p.name.as_str()).collect();
            let orphan: Vec<_> = primary
                .into_iter()
                .filter(|(name, basic)| {
                    !present.contains(name.as_str())
                        && (include_nonlegal || *basic || !filtered.contains(name))
                })
                .collect();
            for (name, basic) in orphan {
                db.prints.push(Print::unassigned(name, basic, edition));
            }
        }
        for id in 0..db.prints.len() {
            db.index_name(id);
        }
        // A primary set code takes precedence over a secondary code used by another set.
        for (i, e) in db.editions.iter().enumerate() {
            db.codes.insert(e.code.to_ascii_uppercase(), i);
        }
        if db.prints.is_empty() {
            return Err("no edition printings found".into());
        }
        Ok(db)
    }
    fn add_edition(
        &mut self,
        contents: &str,
        rules: &HashMap<String, bool>,
        cards: &Catalog,
        filtered: &mut HashSet<String>,
    ) -> Result<(), String> {
        let mut section = "";
        let mut meta = HashMap::new();
        let mut pending = Vec::new();
        let ed = self.editions.len();
        for line in contents
            .lines()
            .map(|l| l.trim_start_matches('\u{feff}').trim())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            if let Some(title) = line.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
                section = title;
                continue;
            }
            if section.eq_ignore_ascii_case("metadata") {
                if let Some((k, v)) = line.split_once('=') {
                    meta.insert(k.trim().to_ascii_lowercase(), v.trim());
                }
                continue;
            }
            if !SECTIONS.contains(&section) {
                continue;
            }
            let Some(c) = ROW.captures(line) else {
                continue;
            };
            let field = |i| c.get(i).map_or("", |m| m.as_str().trim());
            let raw = field(3);
            let key = raw.to_lowercase();
            let (name, basic) = if let Some(&b) = rules.get(&key) {
                (raw, b)
            } else if let Some(script) = cards.get(raw) {
                (
                    script
                        .lines()
                        .find_map(|l| l.strip_prefix("Name:"))
                        .unwrap_or(raw),
                    false,
                )
            } else {
                continue;
            };
            let mut variant = String::new();
            let mut flavor_name = String::new();
            for param in PARAM.captures_iter(field(5)) {
                match param[1].to_ascii_lowercase().as_str() {
                    "variant" => variant = param[2].to_owned(),
                    "flavorname" => flavor_name = param[2].to_owned(),
                    _ => {}
                }
            }
            if !variant.is_empty()
                && let Some(script) = cards.get(name)
            {
                let mut variants = script
                    .lines()
                    .filter_map(|l| l.strip_prefix("Variant:")?.split_once(':').map(|v| v.0));
                if variants.clone().next().is_some() && !variants.any(|v| v == variant) {
                    continue;
                }
            }
            if name != raw {
                flavor_name = raw.to_owned();
            }
            if let Some((front, back)) = flavor_name.split_once(" // ")
                && !name.contains(" // ")
            {
                self.aliases
                    .insert(back.to_lowercase(), front.to_lowercase());
                flavor_name = front.to_owned();
            }
            if !basic
                && section != "eternal"
                && (meta
                    .get("border")
                    .is_some_and(|s| s.eq_ignore_ascii_case("silver"))
                    || meta
                        .get("type")
                        .is_some_and(|s| s.eq_ignore_ascii_case("funny")))
            {
                filtered.insert(raw.into());
            }
            if section.eq_ignore_ascii_case("conjured") {
                self.conjured.entry(ed).or_default().insert(name.to_owned());
            }
            pending.push((
                key,
                Print {
                    name: name.to_owned(),
                    collector: field(1).into(),
                    rarity: field(2).chars().next().unwrap_or('S'),
                    art: 0,
                    artist: field(4).into(),
                    variant,
                    flavor_name,
                    edition: ed,
                    conventional: section == "cards",
                    basic,
                },
            ));
        }
        let get = |k: &str| meta.get(k).copied().unwrap_or("");
        let code = get("code");
        if code.is_empty() {
            return Err("missing set code".into());
        }
        let fallback = |k: &str| meta.get(k).copied().unwrap_or(code);
        for alias in [fallback("code2"), fallback("scryfallcode"), get("alias")]
            .into_iter()
            .filter(|a| !a.is_empty())
        {
            self.codes.entry(alias.to_ascii_uppercase()).or_insert(ed);
        }
        self.editions.push(Edition::from_meta(&meta)?);
        pending
            .sort_by_cached_key(|(name, p)| (name.clone(), collector_key(&p.collector), p.rarity));
        let mut last = String::new();
        let mut art = 0;
        for (raw, mut p) in pending {
            if raw != last {
                last = raw;
                art = 0;
            }
            art += 1;
            p.art = art;
            self.prints.push(p);
        }
        Ok(())
    }
    fn unknown_edition(&mut self) -> usize {
        if let Some(&id) = self.codes.get("???") {
            return id;
        }
        let edition = self.editions.len();
        self.editions.push(Edition {
            code: "???".into(),
            code2: "??".into(),
            scryfall: "???".into(),
            name: "UNKNOWN".into(),
            date: "1990-01-01".into(),
            kind: "UNKNOWN".into(),
            border: "BLACK".into(),
        });
        self.codes.insert("???".into(), edition);
        self.codes.insert("??".into(), edition);
        edition
    }
    /// Add a card without an edition entry, as Forge does for user-supplied rules.
    pub fn add_unassigned(&mut self, name: String, basic: bool) -> &Print {
        let edition = self.unknown_edition();
        let id = self.prints.len();
        self.prints.push(Print::unassigned(name, basic, edition));
        self.index_name(id);
        &self.prints[id]
    }
    fn index_name(&mut self, id: usize) {
        let p = &self.prints[id];
        let key = p.name.to_lowercase();
        if !p.flavor_name.is_empty() {
            self.by_name
                .entry(p.flavor_name.to_lowercase())
                .or_default()
                .push(id);
        }
        self.by_name.entry(key.clone()).or_default().push(id);
        if let Some((first, second)) = key.split_once(" // ") {
            for face in [first, second] {
                self.aliases.insert(face.into(), key.clone());
            }
        }
    }
    pub fn edition(&self, code: &str) -> Option<&Edition> {
        self.codes
            .get(&code.to_ascii_uppercase())
            .map(|&i| &self.editions[i])
    }
    pub fn prints_of(&self, name: &str) -> impl Iterator<Item = &Print> + Clone {
        let key = name.to_lowercase();
        self.by_name
            .get(&key)
            .or_else(|| self.aliases.get(&key).and_then(|a| self.by_name.get(a)))
            .into_iter()
            .flatten()
            .map(|&i| &self.prints[i])
    }
    pub fn rules_prints(&self, name: &str) -> impl Iterator<Item = &Print> {
        let key = name.to_lowercase();
        self.by_name
            .get(&key)
            .into_iter()
            .flatten()
            .map(|&id| &self.prints[id])
            .filter(move |print| {
                print.name.eq_ignore_ascii_case(name) || print.name.to_lowercase() == key
            })
    }

    /// Match the edition on the physical printing. Forge's set lists contain primary codes.
    pub fn legal_in_sets(&self, sets: &[&str]) -> impl Fn(&Print) -> bool + use<> {
        let editions: HashSet<_> = sets
            .iter()
            .filter_map(|code| {
                self.codes
                    .get(*code)
                    .copied()
                    .filter(|&i| self.editions[i].code == *code)
            })
            .collect();
        move |card| editions.contains(&card.edition)
    }

    /// Match all printings of a card with an obtainable printing in one of these editions.
    pub fn printed_in_sets<'a>(&'a self, sets: &[&str]) -> impl Fn(&Print) -> bool + use<'a> {
        let legal = self.legal_in_sets(sets);
        let names: HashSet<_> = self
            .prints
            .iter()
            .filter(|p| {
                legal(p)
                    && !self
                        .conjured
                        .get(&p.edition)
                        .is_some_and(|cards| cards.contains(&p.name))
            })
            .map(|p| p.name.as_str())
            .collect();
        move |card| names.contains(card.name.as_str())
    }

    pub fn max_art(&self, name: &str) -> Option<usize> {
        self.max_art_index(Some(name))
    }
    pub fn max_art_index(&self, name: Option<&str>) -> Option<usize> {
        self.prints_of(name?).map(|p| p.art).max()
    }
    pub fn art_count(&self, name: Option<&str>, set: Option<&str>, variant: Option<&str>) -> usize {
        let (Some(name), Some(set)) = (name, set) else {
            return 0;
        };
        self.rules_prints(name)
            .filter(|p| {
                self.edition_of(p).code.eq_ignore_ascii_case(set)
                    && variant
                        .filter(|s| !s.is_empty())
                        .is_none_or(|v| v == p.variant)
            })
            .count()
    }
    pub fn edition_of(&self, p: &Print) -> &Edition {
        &self.editions[p.edition]
    }
    pub fn from_set(
        &self,
        name: &str,
        set: &str,
        art: Option<usize>,
        collector: Option<&str>,
        foil: bool,
    ) -> Option<Paper<'_>> {
        let r = Request::parse(name);
        let e = *self.codes.get(&set.to_ascii_uppercase())?;
        let candidates = self.prints_of(r.name).filter(|p| {
            p.edition == e
                && art.filter(|&n| n > 0).is_none_or(|n| p.art == n)
                && collector
                    .filter(|s| !s.is_empty() && *s != "N.A.")
                    .is_none_or(|n| p.collector == n)
        });
        let exact = candidates
            .clone()
            .any(|p| p.name.eq_ignore_ascii_case(r.name));
        let mut candidates = candidates.filter(|p| !exact || p.name.eq_ignore_ascii_case(r.name));
        let first = candidates.next()?;
        let selected = std::iter::once(first)
            .chain(candidates)
            .find(|p| self.paper(p, false).has_image(self))
            .unwrap_or(first);
        Some(self.paper(selected, foil || r.foil))
    }
    pub fn from_edition(
        &self,
        name: Option<&str>,
        edition: Option<&Edition>,
        art: Option<i32>,
        collector: Option<&str>,
        foil: bool,
    ) -> Option<Paper<'_>> {
        self.from_set(
            name?,
            &edition?.code,
            art.and_then(|i| usize::try_from(i).ok()),
            collector,
            foil,
        )
    }
    fn paper<'a>(&'a self, p: &'a Print, foil: bool) -> Paper<'a> {
        Paper {
            print: p,
            edition: self.edition_of(p),
            foil,
        }
    }
    pub fn traditional_prints<'a>(&'a self, p: &Print) -> Vec<&'a Print> {
        let mut choices: Vec<_> = self
            .prints_of(&p.name)
            .filter(|other| {
                other.edition == p.edition && other.conventional && other.variant == p.variant
            })
            .collect();
        if !p.basic
            && let Some(min) = choices.iter().map(|p| number_base(&p.collector)).min()
        {
            choices.retain(|p| {
                let base = number_base(&p.collector);
                base == min || base == u32::MAX
            });
        }
        choices.sort_by_key(|p| p.art);
        choices
    }
    pub fn is_traditional(&self, p: &Print) -> bool {
        p.conventional
            && (p.basic
                || self
                    .traditional_prints(p)
                    .iter()
                    .any(|other| other.collector.eq_ignore_ascii_case(&p.collector)))
    }
    pub fn traditional<'a>(&'a self, p: &'a Print) -> &'a Print {
        if self.is_traditional(p) {
            return p;
        }
        let choices = self.traditional_prints(p);
        if choices.is_empty() {
            p
        } else {
            choices[(p.art - 1) % choices.len()]
        }
    }
    /// Resolve a saved deck's explicit printing without silently changing its edition.
    pub fn request(&self, text: &str) -> Option<Paper<'_>> {
        let r = Request::parse(text);
        if let Some(set) = r.edition.filter(|s| !s.is_empty()) {
            return self.from_set(r.name, set, r.art.map(usize::from), r.collector, r.foil);
        }
        if let Some(cn) = r.collector {
            let p = self
                .prints_of(r.name)
                .filter(|p| p.collector == cn && r.art.is_none_or(|n| p.art == usize::from(n)))
                .max_by_key(|p| &self.edition_of(p).date)?;
            return Some(self.paper(p, r.foil));
        }
        self.select(text, Selection::default())
    }
    pub fn select(&self, name: &str, s: Selection) -> Option<Paper<'_>> {
        self.select_filtered(Some(name), s, |_| true)
    }
    pub fn select_filtered(
        &self,
        name: Option<&str>,
        s: Selection,
        filter: impl Fn(&Print) -> bool,
    ) -> Option<Paper<'_>> {
        let r = Request::parse(name?);
        let pref = s.preference.unwrap_or(Latest);
        let art = s
            .art
            .filter(|&a| a > 1)
            .unwrap_or(usize::from(r.art.unwrap_or(1)));
        let valid = |p: &&Print| {
            let e = self.edition_of(p);
            p.art == art
                && filter(p)
                && s.sets
                    .is_none_or(|sets| sets.iter().any(|c| c.eq_ignore_ascii_case(&e.code)))
                && s.before.is_none_or(|d| e.date.as_str() < d)
                && s.after.is_none_or(|d| e.date.as_str() > d)
        };
        // Forge prioritizes candidates printed under the requested name before applying
        // an edition preference. A reskin can still win if the filter leaves only reskins.
        let candidates = self.prints_of(r.name).filter(valid);
        let exact = candidates.clone().any(|p| p.display_name() == r.name);
        let p = candidates
            .filter(|p| !exact || p.display_name() == r.name)
            .min_by(|a, b| {
                let (ea, eb) = (self.edition_of(a), self.edition_of(b));
                pref.accepts(Some(eb))
                    .cmp(&pref.accepts(Some(ea)))
                    .then_with(|| pref.rank(Some(ea)).cmp(&pref.rank(Some(eb))))
                    .then_with(|| {
                        if pref.latest() {
                            eb.date.cmp(&ea.date)
                        } else {
                            ea.date.cmp(&eb.date)
                        }
                    })
                    .then_with(|| {
                        if pref.latest() {
                            eb.name.cmp(&ea.name)
                        } else {
                            ea.name.cmp(&eb.name)
                        }
                    })
            })?;
        Some(self.paper(
            if r.collector.is_some() {
                p
            } else {
                self.traditional(p)
            },
            r.foil,
        ))
    }
}

/// A user's unique-print lookup. Views share an immutable catalog and can use independent settings.
pub struct ArtView<'a> {
    db: &'a PrintDb,
    pub preference: Preference,
    preferred_art: HashMap<String, String>,
    language: Option<Box<LanguageAvailability<'a>>>,
}
type LanguageAvailability<'a> = dyn Fn(&str, &str) -> bool + 'a;
impl<'a> ArtView<'a> {
    pub fn new(db: &'a PrintDb, preference: Preference) -> Self {
        Self {
            db,
            preference,
            preferred_art: HashMap::new(),
            language: None,
        }
    }
    /// General CardDb lookup. A missing requested printing falls back to the current
    /// preference using the same art index; explicit deck imports use PrintDb::request.
    pub fn get_card(&self, text: Option<&str>) -> Option<Paper<'a>> {
        let parsed = Request::parse(text?);
        let saved = parsed
            .edition
            .is_none()
            .then(|| self.preferred_art.get(parsed.name))
            .flatten();
        let preferred = saved.map(|s| Request::parse(s));
        let request = preferred.as_ref().unwrap_or(&parsed);
        let mut paper = request
            .edition
            .and_then(|set| {
                self.db.from_set(
                    request.name,
                    set,
                    request.art.map(usize::from),
                    request.collector,
                    request.foil,
                )
            })
            .or_else(|| {
                self.db.select(
                    request.name,
                    Selection {
                        preference: Some(self.preference),
                        art: request.art.map(usize::from),
                        ..Default::default()
                    },
                )
            })?;
        paper.foil |= parsed.foil || request.foil;
        Some(paper)
    }
    pub fn from_editions(&self, name: &str, selection: Selection) -> Option<Paper<'a>> {
        self.db.select(
            name,
            Selection {
                preference: selection.preference.or(Some(self.preference)),
                ..selection
            },
        )
    }
    pub fn set_preferred_art(&mut self, name: &str, set: &str, art: i32) -> bool {
        let text = crate::card_request::compose(
            Some(name),
            Some(set),
            crate::card_request::Printing::Art(art),
        );
        if self.get_card(Some(&text)).is_none() {
            return false;
        }
        self.preferred_art.insert(name.to_owned(), text);
        true
    }
    pub fn set_language(&mut self, language: Option<Box<LanguageAvailability<'a>>>) {
        self.language = language;
    }
    pub fn unique(&self, name: &str) -> Option<Paper<'a>> {
        if let Some(request) = self.preferred_art.get(name) {
            return self.get_card(Some(request));
        }
        let pref = self.preference;
        let mut prints = self.db.prints_of(name);
        let first = prints.next()?;
        let key = |p: &Print| {
            let ed = self.db.edition_of(p);
            (
                pref.black() && ed.border != "BLACK",
                !self
                    .language
                    .as_ref()
                    .is_some_and(|f| f(&ed.scryfall, &p.collector)),
            )
        };
        let best = std::iter::once(first)
            .chain(prints)
            .filter(|p| p.rarity != 'S')
            .min_by(|a, b| {
                key(a)
                    .cmp(&key(b))
                    .then_with(|| pref.compare(self.db.edition_of(a), self.db.edition_of(b)))
                    .then_with(|| self.db.is_traditional(b).cmp(&self.db.is_traditional(a)))
                    .then_with(|| a.collector.cmp(&b.collector))
            })
            .unwrap_or(first);
        Some(self.db.paper(best, false))
    }
}

pub mod art_language;
pub mod image_cache;
pub mod lazy;
mod local_images;
mod pool;
pub mod set_sync;

mod portable;
pub use portable::PortablePrinting;
