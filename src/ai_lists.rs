//! Card roles and known two-card combos used by Forge's planning AI.
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::OnceLock,
};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub fn normalize(name: &str) -> String {
    if name.is_ascii() && !name.contains("  ") && !name.contains(['\t', '\n', '\r']) {
        return name.trim().to_ascii_lowercase();
    }
    name.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn deck_keys<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for name in names {
        keys.insert(normalize(name));
        if name.contains("//") {
            keys.extend(name.split("//").map(normalize));
        }
    }
    keys
}
pub fn fields(line: &str) -> Vec<&str> {
    let body = line.split('#').next().unwrap_or("").trim();
    if body.is_empty() {
        return vec![];
    }
    body.split('|').map(str::trim).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub first: String,
    pub second: String,
    pub keys: [String; 2],
}
impl Pair {
    pub fn new(a: &str, b: &str) -> Self {
        Self {
            first: a.to_owned(),
            second: b.to_owned(),
            keys: [normalize(a), normalize(b)],
        }
    }
    pub fn key(&self) -> (&str, &str) {
        let [a, b] = &self.keys;
        if a < b { (a, b) } else { (b, a) }
    }
    pub fn count_in(&self, keys: &BTreeSet<String>) -> usize {
        self.keys.iter().filter(|k| keys.contains(*k)).count()
    }
}
#[derive(Default, Debug)]
pub struct AiLists {
    roles: HashMap<&'static str, BTreeSet<String>>,
    playable: HashSet<String>,
    pairs: Vec<Pair>,
    by_card: HashMap<String, Vec<usize>>,
}
pub const ROLES: &[&str] = &[
    "ANTI_COMBO_KEY",
    "ANTI_COMBO_PIECE",
    "ANTI_COMBO_SEEN",
    "GIVES_OPPONENT_CREATURE",
    "DOOMSDAY",
    "DOOMSDAY_DRAW",
    "DOOMSDAY_MANA",
    "FLAT_MC_PLAYS",
    "MASS_PAYOFF",
    "REANIMATION_SPELL",
    "BIG_TARGET",
    "STORM_PAYOFF",
    "CHEAT_SPELL",
    "CHEAT_TARGET",
    "OVERRUN",
    "COPY_ENGINE",
    "COPY_TARGET",
    "MILL_PAYOFF",
    "DREDGE_PAYOFF",
    "COMBO_ENGINE",
    "HAND_CHEAT",
    "FREE_CAST_ENGINE",
    "FREE_CAST_TARGET",
    "ARTIFACT_ENGINE",
    "ARTIFACT_PAYOFF",
    "FINISHER_TUTOR",
    "LIBRARY_OUT_PAYOFF",
    "SELF_MILL_OUTLET",
    "LIBRARY_OUT_RECURSION",
    "PAIR_ENGINE",
    "PAIR_PARTNER",
    "DREDGE_REFILL",
    "LIBRARY_CUT",
    "LIBRARY_CUT_FINISHER",
    "AIRBEND_REDUCER",
    "AIRBEND_PAYOFF",
];
pub fn role_key(role: &str) -> Option<&'static str> {
    let k = role.trim().to_ascii_uppercase().replace(['-', ' '], "_");
    ROLES.iter().copied().find(|&r| r == k)
}
impl AiLists {
    pub fn parse<'a>(role_text: &str, combo_files: impl IntoIterator<Item = &'a str>) -> Self {
        let mut lists = Self::default();
        for line in role_text.lines() {
            let f = fields(line);
            let [role, names @ ..] = f.as_slice() else {
                continue;
            };
            if let Some(key) = role_key(role) {
                let set = lists.roles.entry(key).or_default();
                for n in names.iter().filter(|s| !s.is_empty()) {
                    let n = normalize(n);
                    if key != "ANTI_COMBO_SEEN" {
                        lists.playable.insert(n.clone());
                    }
                    set.insert(n);
                }
            }
        }
        let mut seen = HashSet::new();
        for file in combo_files {
            for line in file.lines() {
                let f = fields(line);
                let [_, a, b, ..] = f.as_slice() else {
                    continue;
                };
                if a.is_empty() || b.is_empty() {
                    continue;
                }
                let pair = Pair::new(a, b);
                let (x, y) = pair.key();
                if x == y || !seen.insert((x.to_string(), y.to_string())) {
                    continue;
                }
                for key in &pair.keys {
                    lists
                        .by_card
                        .entry(key.clone())
                        .or_default()
                        .push(lists.pairs.len());
                }
                lists.pairs.push(pair);
            }
        }
        lists
    }
    pub fn bundled() -> &'static Self {
        static DATA: OnceLock<AiLists> = OnceLock::new();
        DATA.get_or_init(|| {
            Self::parse(
                include_str!("../resources/lists/ai-card-roles.txt"),
                [
                    include_str!("../resources/lists/commander-bracket-combos.txt"),
                    include_str!("../resources/lists/ai-commander-combos.txt"),
                ],
            )
        })
    }
    pub fn names(&self, role: &str) -> impl Iterator<Item = &str> {
        self.roles
            .get(role)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }
    pub fn has(&self, role: &str, name: Option<&str>) -> bool {
        name.is_some_and(|n| {
            self.roles
                .get(role)
                .is_some_and(|s| s.contains(&normalize(n)))
        })
    }
    pub fn playable(&self, name: &str) -> bool {
        self.playable.contains(&normalize(name))
    }
    pub fn pair_count(&self) -> usize {
        self.pairs.len()
    }
    pub fn all_pairs(&self) -> Vec<&Pair> {
        let mut pairs: Vec<_> = self.pairs.iter().collect();
        pairs.sort_by_key(|p| p.key());
        pairs
    }
    pub fn combos_in(&self, keys: &BTreeSet<String>) -> Vec<&Pair> {
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for key in keys {
            for &index in self.by_card.get(key).into_iter().flatten() {
                if seen.insert(index) && self.pairs[index].count_in(keys) == 2 {
                    found.push(&self.pairs[index]);
                }
            }
        }
        found
    }
}
pub struct ListFiles {
    roles: Option<PathBuf>,
    combos: Vec<PathBuf>,
    cache: OnceLock<AiLists>,
}
impl ListFiles {
    pub fn new(roles: Option<PathBuf>, combos: Vec<PathBuf>) -> Self {
        Self {
            roles,
            combos,
            cache: OnceLock::new(),
        }
    }
    pub fn get(&self) -> &AiLists {
        self.cache.get_or_init(|| {
            let roles = self
                .roles
                .as_ref()
                .and_then(|p| fs::read_to_string(p).ok())
                .unwrap_or_default();
            let combos: Vec<_> = self
                .combos
                .iter()
                .filter_map(|p| fs::read_to_string(p).ok())
                .collect();
            AiLists::parse(&roles, combos.iter().map(String::as_str))
        })
    }
    pub fn reload(&mut self) {
        self.cache.take();
    }
}
