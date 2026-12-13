//! Printed tokens, including edition fallbacks and token scripts without a physical printing.
use crate::{catalog::forge_home, game::Card, printing::Edition};
use regex::Regex;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, OnceLock},
};

#[derive(Debug, PartialEq, Eq)]
pub struct TokenPrint {
    pub id: String,
    pub edition: String,
    pub collector: String,
    pub artist: Option<String>,
    pub art: usize,
}
struct TokenScript {
    source: String,
    compiled: OnceLock<Result<Card<'static>, String>>,
}
#[derive(Default)]
pub struct TokenDb {
    rules: HashMap<String, TokenScript>,
    editions: BTreeMap<String, Edition>,
    aliases: HashMap<String, String>,
    fallback: HashMap<String, String>,
    prints: HashMap<String, BTreeMap<String, Vec<TokenPrint>>>,
}
pub struct TokenPaper<'a> {
    pub id: &'a str,
    pub rules: &'a str,
    pub edition: &'a str,
    pub collector: &'a str,
    pub artist: Option<&'a str>,
    pub art: usize,
}
pub type EditionFilter<'a> = dyn Fn(&Edition) -> bool + 'a;
#[derive(Default)]
pub struct TokenArt<'a> {
    pub allowed: Option<&'a EditionFilter<'a>>,
    pub restricted: Option<&'a HashSet<String>>,
    pub match_era: bool,
}
static ROW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:(.?[0-9A-Z-]+\S?[A-Z☇]*)\s)?([^@]+?)(?: @(.*))?$").unwrap());

fn text_paths(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .map(|r| r.map(|v| v.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    paths.retain(|p| p.extension().is_some_and(|s| s == "txt"));
    paths.sort();
    Ok(paths)
}
// Civil date to a day number, for closest-printing comparisons across month and year boundaries.
fn day(date: &str) -> Option<i64> {
    let mut d = date.split('-').map(str::parse::<i64>);
    let y = d.next()?.ok()?;
    let m = d.next()?.ok()?;
    let day = d.next()?.ok()?;
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let year = y - era * 400;
    let m = if m > 2 { m - 3 } else { m + 9 };
    Some(era * 146097 + year * 365 + year / 4 - year / 100 + (153 * m + 2) / 5 + day - 1)
}
impl TokenDb {
    pub fn shared() -> Result<&'static Self, String> {
        static DB: OnceLock<Result<TokenDb, String>> = OnceLock::new();
        DB.get_or_init(|| Self::open(&forge_home().join("res")))
            .as_ref()
            .map_err(Clone::clone)
    }
    pub(crate) fn for_game() -> Result<&'static Self, String> {
        match Self::shared() {
            Ok(db) => Ok(db),
            Err(_)
                if !forge_home()
                    .join("res")
                    .try_exists()
                    .map_err(|e| e.to_string())? =>
            {
                static BUNDLED: OnceLock<TokenDb> = OnceLock::new();
                Ok(BUNDLED.get_or_init(|| {
                    let mut db = Self::default();
                    db.rules.insert(
                        "r_1_1_goblin".into(),
                        TokenScript {
                            source: include_str!("../resources/tokens/r_1_1_goblin.txt").into(),
                            compiled: OnceLock::new(),
                        },
                    );
                    db
                }))
            }
            Err(error) => Err(error),
        }
    }
    pub fn open(res: &Path) -> Result<Self, String> {
        let mut db = Self::default();
        for path in text_paths(&res.join("tokenscripts"))? {
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("invalid token filename")?;
            let source =
                fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            db.rules.insert(
                id.to_string(),
                TokenScript {
                    source,
                    compiled: OnceLock::new(),
                },
            );
        }
        for path in text_paths(&res.join("editions"))? {
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            db.add_edition(&text)
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(db)
    }
    fn add_edition(&mut self, text: &str) -> Result<(), String> {
        let mut section = "";
        let mut meta = HashMap::new();
        let mut rows = Vec::new();
        for line in text
            .lines()
            .map(|l| l.trim_start_matches('\u{feff}').trim())
        {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = s;
                continue;
            }
            if section.eq_ignore_ascii_case("metadata") {
                if let Some((k, v)) = line.split_once('=') {
                    meta.insert(k.trim().to_ascii_lowercase(), v.trim());
                }
            } else if section == "tokens" {
                rows.push(line);
            }
        }
        let ed = Edition::from_meta(&meta)?;
        for alias in [
            Some(ed.code2.as_str()),
            Some(ed.scryfall.as_str()),
            meta.get("alias").copied(),
        ]
        .into_iter()
        .flatten()
        {
            self.aliases
                .entry(alias.to_ascii_uppercase())
                .or_insert_with(|| ed.code.clone());
        }
        if let Some(&code) = meta.get("tokenfallbackcode") {
            self.fallback.insert(ed.code.clone(), code.into());
        }
        let mut local: HashMap<&str, Vec<TokenPrint>> = HashMap::new();
        for line in rows {
            let Some(c) = ROW.captures(line) else {
                continue;
            };
            let id = c.get(2).unwrap().as_str().trim();
            let col = c.get(1).map_or("", |m| m.as_str());
            let artist = c.get(3).map(|m| m.as_str().to_owned());
            local.entry(id).or_default().push(TokenPrint {
                id: id.into(),
                edition: ed.code.clone(),
                collector: col.into(),
                artist,
                art: 1,
            });
        }
        for (id, mut prints) in local {
            let mut counts = HashMap::new();
            for p in &prints {
                *counts.entry(p.collector.clone()).or_insert(0) += 1;
            }
            for p in &mut prints {
                if !p.collector.is_empty() {
                    p.art = counts[&p.collector];
                }
            }
            self.prints
                .entry(id.into())
                .or_default()
                .insert(ed.code.clone(), prints);
        }
        self.editions.insert(ed.code.clone(), ed);
        Ok(())
    }
    pub fn rules(&self, id: &str) -> Option<&str> {
        self.rule(id).map(|r| r.source.as_str())
    }
    fn rule(&self, id: &str) -> Option<&TokenScript> {
        self.rules
            .get(id)
            .or_else(|| self.rules.get(&id.to_ascii_lowercase()))
            .or_else(|| {
                matches!(id, "w_2_2_spirit" | "w_3_3_spirit")
                    .then(|| self.rules.get("w_x_x_spirit"))
                    .flatten()
            })
    }
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.rules.keys().map(String::as_str)
    }
    pub fn printings(&self) -> impl Iterator<Item = &TokenPrint> {
        self.prints
            .values()
            .flat_map(|sets| sets.values().flatten())
    }
    pub fn edition(&self, code: &str) -> Option<&Edition> {
        let key = code.to_ascii_uppercase();
        self.editions
            .get(&key)
            .or_else(|| self.aliases.get(&key).and_then(|a| self.editions.get(a)))
    }
    pub fn source_edition<'a>(&'a self, id: &str, host: &'a str) -> &'a str {
        let mut ed = self.edition(host);
        let mut seen = HashSet::new();
        while let Some(e) = ed {
            if self
                .prints
                .get(id)
                .is_some_and(|sets| sets.contains_key(&e.code))
            {
                return &e.code;
            }
            if !seen.insert(&e.code) {
                break;
            }
            ed = self.fallback.get(&e.code).and_then(|c| self.edition(c));
        }
        host
    }
    /// A direct host-set printing wins. Random indices are supplied by the caller's game RNG.
    pub fn get<'a>(
        &'a self,
        id: &str,
        host: &str,
        art: Option<usize>,
        policy: &TokenArt,
        mut choose: impl FnMut(usize) -> usize,
    ) -> Option<TokenPaper<'a>> {
        let rules = self.rules(id)?;
        let host = self.edition(host);
        let found = self.prints.get(id).and_then(|sets| {
            if let Some(local) = host.and_then(|e| sets.get(&e.code)) {
                return Some(
                    &local[art
                        .and_then(|n| n.checked_sub(1))
                        .filter(|&i| i < local.len())
                        .unwrap_or_else(|| choose(local.len()) % local.len())],
                );
            }
            let mut available = sets.iter().filter(|(code, _)| {
                !policy
                    .restricted
                    .is_some_and(|r| r.contains(&format!("{code}/{id}")))
                    && policy.allowed.is_none_or(|f| f(&self.editions[*code]))
            });
            let pool = if policy.allowed.is_none() {
                available.next()?.1
            } else if let Some(host_day) =
                host.and_then(|h| day(&h.date)).filter(|_| policy.match_era)
            {
                available
                    .min_by_key(|(code, _)| {
                        day(&self.editions[*code].date).map_or(u64::MAX, |d| host_day.abs_diff(d))
                    })?
                    .1
            } else {
                let candidates: Vec<_> = available.collect();
                if candidates.is_empty() {
                    return None;
                }
                candidates[choose(candidates.len()) % candidates.len()].1
            };
            Some(&pool[choose(pool.len()) % pool.len()])
        });
        Some(if let Some(p) = found {
            TokenPaper {
                id: &p.id,
                rules,
                edition: &p.edition,
                collector: &p.collector,
                artist: p.artist.as_deref(),
                art: p.art,
            }
        } else {
            TokenPaper {
                id: self
                    .rules
                    .get_key_value(id)
                    .or_else(|| self.rules.get_key_value(&id.to_ascii_lowercase()))?
                    .0,
                rules,
                edition: host.map_or("???", |e| &e.code),
                collector: "",
                artist: Some(""),
                art: 1,
            }
        })
    }
    pub(crate) fn compiled(&'static self, id: &str) -> Result<&'static Card<'static>, String> {
        let script = self
            .rule(id)
            .ok_or_else(|| format!("unknown token script {id}"))?;
        script
            .compiled
            .get_or_init(|| crate::duel::parse_rules(&script.source))
            .as_ref()
            .map_err(Clone::clone)
    }
}
