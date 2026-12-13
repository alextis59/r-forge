//! Forge's Limited card rankings, with edition and custom rank files and deck synergy.
use crate::{
    catalog::forge_home,
    deck::Printed,
    deck_ai::Hints,
    deck_hints::{HintCard, HintIndex, HintType},
};
use std::{collections::HashMap, fs, path::Path, sync::OnceLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

fn unaccented(name: &str) -> String {
    name.nfd()
        .filter(|&c| !is_combining_mark(c))
        .map(|c| match c {
            'Ł' => 'L',
            'ł' => 'l',
            other => other,
        })
        .collect()
}

#[derive(Default)]
struct SetRanks {
    highest: i32,
    entries: HashMap<String, i32>,
}
#[derive(Default)]
pub struct Rankings {
    sets: HashMap<String, SetRanks>,
}
impl Rankings {
    pub fn installed() -> Result<&'static Self, String> {
        static RANKS: OnceLock<Result<Rankings, String>> = OnceLock::new();
        RANKS
            .get_or_init(|| Self::from_dir(&forge_home().join("res/draft/rankings")))
            .as_ref()
            .map_err(Clone::clone)
    }
    pub fn from_dir(path: &Path) -> Result<Self, String> {
        let mut result = Self::default();
        let mut files = fs::read_dir(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        files.sort_by_key(|f| f.file_name());
        for file in files {
            if file.path().is_file() {
                let bytes =
                    fs::read(file.path()).map_err(|e| format!("{}: {e}", file.path().display()))?;
                result
                    .read_lines(&String::from_utf8_lossy(&bytes))
                    .map_err(|e| format!("{}: {e}", file.path().display()))?;
            }
        }
        Ok(result)
    }
    pub fn from_text(input: &str) -> Result<Self, String> {
        let mut ranks = Self::default();
        ranks.read_lines(input)?;
        Ok(ranks)
    }
    fn read_lines(&mut self, input: &str) -> Result<(), String> {
        for (line_no, line) in input.lines().enumerate() {
            if line.is_empty() {
                break;
            }
            if line.starts_with("//") {
                continue;
            }
            let mut fields = line.split('|').map(str::trim);
            let rank = fields
                .next()
                .and_then(|s| s.chars().next().map(|c| &s[c.len_utf8()..]));
            let (Some(name), Some(_rarity), Some(set)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return Err(format!("incomplete ranking on line {}", line_no + 1));
            };
            let Some(rank) = rank.and_then(|s| s.parse::<i32>().ok()) else {
                continue;
            };
            let set = self.sets.entry(set.to_owned()).or_default();
            set.highest = if set.entries.is_empty() {
                rank
            } else {
                set.highest.max(rank)
            };
            set.entries.insert(unaccented(name), rank);
        }
        Ok(())
    }
    pub fn relative(&self, name: &str, edition: &str) -> Option<f64> {
        let set = self.sets.get(edition)?;
        let name = unaccented(name).replace(" // ", " ");
        Some(f64::from(*set.entries.get(&name)?) / f64::from(set.highest))
    }
}

pub struct DraftCard<'a> {
    pub rules: Printed<'a>,
    pub name: std::borrow::Cow<'a, str>,
    pub edition: &'a str,
    pub custom: bool,
}
impl<'a> DraftCard<'a> {
    pub fn read(script: &'a str, edition: &'a str) -> Result<Self, String> {
        let rules = Printed::read(script)?;
        Ok(Self {
            name: crate::catalog::printed_name(script, rules.name),
            rules,
            edition,
            custom: false,
        })
    }
    fn colors(&self) -> Result<u8, String> {
        if self.rules.has_type("Land") {
            let mut colors = self.rules.identity;
            let oracle = self.rules.oracle.to_ascii_lowercase();
            for (i, ty) in ["plains", "island", "swamp", "mountain", "forest"]
                .iter()
                .enumerate()
            {
                if oracle.contains(ty) {
                    colors |= 1 << i;
                }
            }
            return Ok(colors);
        }
        let mut colors = self.rules.front_colors()?;
        if let Some((_, back)) = self.rules.script.split_once("ALTERNATE") {
            let cost = back
                .lines()
                .find_map(|line| line.strip_prefix("ManaCost:"))
                .unwrap_or("");
            colors |= crate::deck::front_colors(cost, None, false)?;
        }
        Ok(colors)
    }
}

pub struct Ranker<'a> {
    pub normal: &'a Rankings,
    pub custom: Option<&'a Rankings>,
    pub hints: &'a HintIndex<'a>,
    pub flat_mc_allowlist: bool,
}
impl Ranker<'_> {
    pub fn raw(&self, card: &DraftCard) -> f64 {
        let name = card.name.as_ref();
        if matches!(name, "Plains" | "Island" | "Swamp" | "Mountain" | "Forest") {
            return -100.0;
        }
        let regular = || self.normal.relative(name, card.edition);
        let rank = if let Some(custom) = self.custom {
            let r = custom
                .relative(name, "CUSTOM")
                .or_else(|| regular().map(|n| if card.custom { n } else { n + 1.0 }));
            r.map(|n| if card.custom { n } else { n / 2.0 })
        } else {
            regular()
        };
        rank.map_or(-100.0, |r| 100.0 - 100.0 * r)
    }
    fn score(
        &self,
        card: &DraftCard,
        candidate: &HintCard,
        pool: &[HintCard],
        skip: Option<usize>,
    ) -> f64 {
        let mut score = self.raw(card);
        if Hints::read(card.rules.script).removed_from_ai(&card.name, self.flat_mc_allowlist) {
            score -= 20.0;
        }
        for (i, other) in pool.iter().enumerate() {
            if Some(i) == skip {
                continue;
            }
            if let Some(hints) = &other.hints {
                for (kind, matches) in
                    hints.filter_by_type(std::slice::from_ref(candidate), self.hints)
                {
                    score += matches.len() as f64 * weights(kind).0;
                }
            }
        }
        if let Some(needs) = &candidate.needs {
            for (kind, matches) in needs.filter_by_type(pool, self.hints) {
                let count = matches.iter().filter(|&&i| Some(i) != skip).count();
                let (weight, threshold) = weights(kind);
                score -= threshold.saturating_sub(count) as f64 / threshold as f64 * weight;
            }
        }
        score
    }
    /// Return input indices and scores in decreasing score order. Ties retain input order.
    pub fn rank_deck(&self, cards: &[DraftCard]) -> Vec<(usize, f64)> {
        let pool: Vec<_> = cards
            .iter()
            .map(|c| HintCard::read(c.rules.script))
            .collect();
        let mut scores: Vec<_> = cards
            .iter()
            .zip(&pool)
            .enumerate()
            .map(|(i, (card, hint))| (i, self.score(card, hint, &pool, Some(i))))
            .collect();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        scores
    }
    pub fn rank_pack(
        &self,
        pack: &[DraftCard],
        deck: &[DraftCard],
        chosen_colors: u8,
        can_add_colors: bool,
    ) -> Result<Vec<(usize, f64)>, String> {
        let pool: Vec<_> = deck
            .iter()
            .map(|c| HintCard::read(c.rules.script))
            .collect();
        let mut scores = Vec::with_capacity(pack.len());
        for (i, c) in pack.iter().enumerate() {
            let mut score = self.score(c, &HintCard::read(c.rules.script), &pool, None);
            if !can_add_colors && c.colors()? & !chosen_colors != 0 {
                score -= 50.0;
            }
            scores.push((i, score));
        }
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(scores)
    }
}
fn weights(kind: HintType) -> (f64, usize) {
    match kind {
        HintType::Ability => (3.0, 5),
        HintType::Color => (1.0, 10),
        HintType::Keyword | HintType::Type => (3.0, 8),
        HintType::Name => (10.0, 2),
        HintType::None => (0.0, 1),
    }
}
