//! Forge's mana-base check and repair for generated AI decks, using printed cards.
use crate::{
    catalog::Catalog,
    deck::{Printed, front_colors},
    printing::{Paper, PrintDb},
};
use std::collections::HashMap;

const BASIC: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
const SYMBOLS: &[u8; 6] = b"WUBRGC";
fn color(symbol: u8) -> u8 {
    SYMBOLS
        .iter()
        .position(|&s| s == symbol)
        .map_or(0, |i| 1 << i)
}

struct Rules {
    land: bool,
    basic: bool,
    unique: bool,
    fetch: bool,
    removed: bool,
    subtypes: u8,
    deck_colors: u8,
    produces: u8,
    pips: [usize; 5],
    faces: Vec<Vec<u8>>,
}
impl Rules {
    fn read(script: &str, flat_mc: bool) -> Result<Self, String> {
        let card = Printed::read(script)?;
        let oracle = card.oracle.to_ascii_lowercase();
        let land = card.has_type("Land");
        let mut subtypes = 0;
        let mut deck_colors = card.identity;
        for (i, basic) in BASIC.iter().enumerate() {
            if card.has_type(basic) {
                subtypes |= 1 << i;
            }
            if oracle.contains(&basic.to_ascii_lowercase()) {
                deck_colors |= 1 << i;
            }
        }
        // The reference scans the Oracle "Add ..." clause up to the next period.
        let mut produces = 0;
        for sentence in card.oracle.split('.') {
            let Some((_, output)) = sentence.split_once("Add ") else {
                continue;
            };
            let words = output.to_ascii_lowercase();
            if words.contains("any color") || words.contains("any one color") {
                produces = 31;
                break;
            }
            for symbol in output.as_bytes().windows(3) {
                if symbol[0] == b'{' && symbol[2] == b'}' {
                    produces |= color(symbol[1]);
                }
            }
        }
        let mut pips = [0; 5];
        let split = script.lines().any(|l| l == "AlternateMode:Split");
        let mut faces = Vec::new();
        for face in script.split("ALTERNATE").take(if split { 2 } else { 1 }) {
            let field = |k: &str| face.lines().find_map(|l| l.strip_prefix(k));
            let cost = field("ManaCost:").unwrap_or("no cost");
            let mut required = Vec::new();
            if cost == "no cost" {
                let colors = front_colors(
                    cost,
                    field("Colors:"),
                    face.lines().any(|l| l == "K:Devoid"),
                )?;
                required.extend((0..5).map(|i| 1 << i).filter(|b| colors & b != 0));
            } else {
                for shard in cost.split_whitespace() {
                    let mut mask = 0;
                    for ch in shard.bytes() {
                        let m = color(ch);
                        if m != 0 && m < 32 {
                            pips[m.trailing_zeros() as usize] += 1;
                        }
                        mask |= m;
                    }
                    if mask != 0 && !shard.contains(['P', '2']) {
                        required.push(mask);
                    }
                }
            }
            faces.push(required);
        }
        let removed = crate::deck_ai::Hints::read(script).removed_from_ai(card.name, flat_mc);
        Ok(Self {
            land,
            basic: land && card.has_type("Basic"),
            unique: card.has_type("Legendary") || card.has_type("Planeswalker"),
            fetch: land && card.oracle.contains("Search your library"),
            removed,
            subtypes,
            deck_colors,
            produces,
            pips,
            faces,
        })
    }
    fn castable(&self, colors: u8) -> bool {
        !self.removed
            && self
                .faces
                .iter()
                .any(|face| face.iter().all(|pip| pip & colors != 0))
    }
}

/// Main-deck quantities stay attached to their edition, art and finish. Removed copies
/// can be appended to an existing sideboard by calling `fix`.
pub struct ManaBase<'a> {
    main: Vec<(Paper<'a>, usize)>,
    rules: HashMap<&'a str, Rules>,
    prints: &'a PrintDb,
}
impl<'a> ManaBase<'a> {
    pub fn new(
        main: &[Paper<'a>],
        catalog: &'a Catalog,
        prints: &'a PrintDb,
        flat_mc: bool,
    ) -> Result<Self, String> {
        Self::from_counts(
            main.iter().copied().map(|p| (p, 1)),
            catalog,
            prints,
            flat_mc,
        )
    }
    pub(crate) fn from_counts(
        main: impl IntoIterator<Item = (Paper<'a>, usize)>,
        catalog: &'a Catalog,
        prints: &'a PrintDb,
        flat_mc: bool,
    ) -> Result<Self, String> {
        let mut db = Self {
            main: Vec::new(),
            rules: HashMap::new(),
            prints,
        };
        for (paper, n) in main {
            if n == 0 {
                continue;
            }
            let name = paper.print.name.as_str();
            if let std::collections::hash_map::Entry::Vacant(e) = db.rules.entry(name) {
                let script = catalog
                    .get(name)
                    .ok_or_else(|| format!("missing rules for {name}"))?;
                e.insert(Rules::read(script, flat_mc)?);
            }
            db.add(paper, n);
        }
        for name in BASIC {
            if let std::collections::hash_map::Entry::Vacant(e) = db.rules.entry(name)
                && let Some(script) = catalog.get(name)
            {
                e.insert(Rules::read(script, flat_mc)?);
            }
        }
        Ok(db)
    }
    pub fn counts(&self) -> &[(Paper<'a>, usize)] {
        &self.main
    }
    pub fn main(&self) -> impl Iterator<Item = Paper<'a>> + '_ {
        self.main
            .iter()
            .flat_map(|&(paper, n)| std::iter::repeat_n(paper, n))
    }
    fn add(&mut self, paper: Paper<'a>, n: usize) {
        if let Some(e) = self.main.iter_mut().find(|(c, _)| *c == paper) {
            e.1 += n;
        } else {
            self.main.push((paper, n));
        }
    }
    fn rules(&self, paper: Paper) -> &Rules {
        &self.rules[paper.print.name.as_str()]
    }
    fn name_count(&self, name: &str) -> usize {
        self.main
            .iter()
            .filter(|(p, _)| p.print.name == name)
            .map(|(_, n)| n)
            .sum()
    }
    pub fn land_colors(&self) -> u8 {
        let mut colors = 0;
        let mut types = 0;
        for &(p, _) in &self.main {
            let r = self.rules(p);
            if r.land && !r.fetch {
                colors |= r.deck_colors | r.produces;
                types |= r.subtypes;
            }
        }
        for &(p, _) in &self.main {
            let r = self.rules(p);
            if r.fetch {
                colors |= types
                    & if r.deck_colors == 0 {
                        31
                    } else {
                        r.deck_colors
                    };
            }
        }
        colors
    }
    pub fn available_colors(&self) -> u8 {
        let mut colors = self.land_colors();
        loop {
            let old = colors;
            for &(p, _) in &self.main {
                let r = self.rules(p);
                if !r.land && r.castable(colors) {
                    colors |= r.produces;
                }
            }
            if colors == old {
                return colors;
            }
        }
    }
    pub fn uncastable(&self) -> Vec<Paper<'a>> {
        let available = self.available_colors();
        self.main
            .iter()
            .map(|e| e.0)
            .filter(|p| {
                let r = self.rules(*p);
                !r.land && !r.castable(available)
            })
            .collect()
    }
    fn basic(&self, i: usize) -> Option<Paper<'a>> {
        let name = BASIC[i];
        self.rules.get(name)?;
        self.main
            .iter()
            .find(|(p, _)| p.print.name == name)
            .map(|e| e.0)
            .or_else(|| {
                self.main
                    .iter()
                    .find(|(p, _)| self.rules(*p).basic)
                    .and_then(|(p, _)| {
                        self.prints
                            .from_set(name, &p.edition.code, None, None, false)
                    })
            })
            .or_else(|| self.prints.request(name))
    }
    fn add_basics(&mut self, color: usize) -> usize {
        let Some(basic) = self.basic(color) else {
            return 0;
        };
        let mut changed = 0;
        for _ in 0..4 {
            let mut best = None;
            let mut high = 5;
            for (i, &(p, _)) in self.main.iter().enumerate() {
                let r = self.rules(p);
                let count = self.name_count(&p.print.name);
                if r.basic && r.subtypes & (1 << color) == 0 && count > high {
                    best = Some(i);
                    high = count;
                }
            }
            let Some(i) = best else {
                break;
            };
            self.main[i].1 -= 1;
            if self.main[i].1 == 0 {
                self.main.remove(i);
            }
            self.add(basic, 1);
            changed += 2;
        }
        changed
    }
    fn shortest_basic(&self, colors: u8) -> Option<Paper<'a>> {
        let mut sources = [0; 5];
        let mut demand = [0; 5];
        for &(p, n) in &self.main {
            let r = self.rules(p);
            for i in 0..5 {
                if r.land {
                    sources[i] += n * usize::from(r.deck_colors & (1 << i) != 0);
                } else {
                    demand[i] += n * r.pips[i];
                }
            }
        }
        let best = (0..5)
            .filter(|&i| colors & (1 << i) != 0 && demand[i] > 0)
            .max_by(|&i, &j| {
                let a = demand[i] as u128 * (sources[j] as u128 + 1);
                let b = demand[j] as u128 * (sources[i] as u128 + 1);
                a.cmp(&b).then_with(|| j.cmp(&i))
            })?;
        self.basic(best)
    }
    fn refill(&self) -> Option<Paper<'a>> {
        let colors = self.available_colors();
        let lands: usize = self
            .main
            .iter()
            .filter(|(p, _)| self.rules(*p).land)
            .map(|e| e.1)
            .sum();
        if lands < 25
            && let Some(basic) = self.shortest_basic(colors)
        {
            return Some(basic);
        }
        let mut best = None;
        let mut most = 0;
        for &(p, _) in &self.main {
            let r = self.rules(p);
            let n = self.name_count(&p.print.name);
            if !r.land && r.castable(colors) && n > most && n < if r.unique { 1 } else { 4 } {
                best = Some(p);
                most = n;
            }
        }
        best.or_else(|| self.shortest_basic(colors))
    }
    pub fn fix(&mut self, sideboard: &mut Vec<Paper<'a>>) -> usize {
        self.fix_with(|p, n| sideboard.extend(std::iter::repeat_n(p, n)))
    }
    pub(crate) fn fix_with(&mut self, mut set_aside: impl FnMut(Paper<'a>, usize)) -> usize {
        let mut changed = 0;
        for _ in 0..2 {
            let colors = self.available_colors();
            let mut needed = [0; 5];
            for &(p, n) in &self.main {
                let r = self.rules(p);
                if r.land || r.removed || r.castable(colors) {
                    continue;
                }
                for (i, want) in needed.iter_mut().enumerate() {
                    if r.pips[i] > 0 && colors & (1 << i) == 0 {
                        *want += n;
                    }
                }
            }
            let Some(i) = (0..5)
                .filter(|&i| needed[i] >= 5)
                .max_by_key(|&i| (needed[i], std::cmp::Reverse(i)))
            else {
                break;
            };
            changed += self.add_basics(i);
        }
        let dead = self.uncastable();
        let mut missing = 0;
        self.main.retain(|&(p, n)| {
            if !dead.contains(&p) {
                return true;
            }
            set_aside(p, n);
            missing += n;
            false
        });
        changed += missing;
        for _ in 0..missing {
            let Some(p) = self.refill() else {
                break;
            };
            self.add(p, 1);
            changed += 1;
        }
        changed
    }
}
