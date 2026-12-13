use super::print_database;
use forge_native::printing::{ArtView, Paper, Preference, PrintDb};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

fn unique_names(db: &PrintDb) -> BTreeSet<&str> {
    let mut names: BTreeSet<_> = db.prints.iter().map(|p| p.name.as_str()).collect();
    names.retain(|name| {
        let rules = super::card_database()
            .get(name)
            .expect("missing printed rules");
        !forge_native::deck::Printed::read(rules)
            .unwrap()
            .is_variant()
    });
    assert_eq!(names.len(), 33_575, "pinned common card database");
    names
}

// The original test fixture indexes every printing by case-insensitive name. A request
// without an art index draws without replacement until an image exists or one art remains.
// CardMockTestCase configures ImageKeys.hasImage to return true for every candidate.
struct LegacyCardDb<'a> {
    db: &'a PrintDb,
    by_name: BTreeMap<String, Vec<Paper<'a>>>,
    random: RandomState,
    draws: u64,
}

impl<'a> LegacyCardDb<'a> {
    fn new(db: &'a PrintDb, names: &BTreeSet<&str>) -> Self {
        let mut by_name = BTreeMap::<String, Vec<Paper>>::new();
        for print in db.prints.iter().filter(|p| names.contains(p.name.as_str())) {
            by_name
                .entry(print.name.to_lowercase())
                .or_default()
                .push(Paper {
                    print,
                    edition: db.edition_of(print),
                    foil: false,
                });
        }
        Self {
            db,
            by_name,
            random: RandomState::new(),
            draws: 0,
        }
    }

    fn get_card(&mut self, text: &str, has_image: impl Fn(Paper) -> bool) -> Option<Paper<'a>> {
        let name = text.strip_suffix('+').unwrap_or(text);
        let mut parts = name.split('|');
        let raw = parts.next()?;
        let foil = name != text || raw.ends_with('+');
        let name = raw.strip_suffix('+').unwrap_or(raw);
        let second = parts.next();
        let art = second
            .and_then(|v| v.parse::<usize>().ok())
            .or_else(|| parts.next().and_then(|v| v.parse().ok()))
            .unwrap_or(0);
        let edition = second
            .filter(|s| *s != "???" && !s.bytes().all(|c| c.is_ascii_digit()))
            .map(|code| self.db.edition(code).map_or(code, |ed| ed.code.as_str()));
        let prints = self.by_name.get(&name.to_lowercase())?;
        let mut paper = if art > 0 {
            let code = edition?;
            *prints
                .iter()
                .find(|p| p.edition.code.eq_ignore_ascii_case(code) && p.print.art == art)?
        } else {
            let mut candidates: Vec<_> = prints
                .iter()
                .copied()
                .filter(|p| edition.is_none_or(|code| p.edition.code.eq_ignore_ascii_case(code)))
                .collect();
            if candidates.is_empty() {
                return None;
            }
            loop {
                self.draws += 1;
                let index = (self.random.hash_one(self.draws) % candidates.len() as u64) as usize;
                let pick = candidates.swap_remove(index);
                if candidates.is_empty() || has_image(pick) {
                    break pick;
                }
            }
        };
        paper.foil = foil;
        Some(paper)
    }
}

fn lookup_all(names: &BTreeSet<&str>, mut lookup: impl FnMut(&str) -> bool) {
    for name in names {
        assert!(lookup(name), "{name}");
    }
}

fn measure(label: &str, names: &BTreeSet<&str>, mut lookup: impl FnMut(&str) -> bool) {
    let mut total = Duration::ZERO;
    let mut best = Duration::MAX;
    let mut worst = Duration::ZERO;
    for _ in 0..100 {
        let start = Instant::now();
        lookup_all(names, &mut lookup);
        let elapsed = start.elapsed();
        total += elapsed;
        best = best.min(elapsed);
        worst = worst.max(elapsed);
    }
    println!(
        "[{label}] Full database, 100 passes over {} unique names: total {total:?}, average {:?}, best {best:?}, worst {worst:?}",
        names.len(),
        total / 100
    );
}

#[test]
fn testGetCardFullDbNewImplementationToProfile() {
    let db = print_database();
    let view = ArtView::new(db, Preference::Latest);
    lookup_all(&unique_names(db), |name| {
        view.get_card(Some(name)).is_some()
    });
}

#[test]
fn testGetCardFullDbLegacyImplementationToProfile() {
    let db = print_database();
    let names = unique_names(db);
    let mut legacy = LegacyCardDb::new(db, &names);
    lookup_all(&names, |name| legacy.get_card(name, |_| true).is_some());
}

#[test]
#[ignore = "disabled in Forge's regular suite; exercised by the full parity audit"]
fn testBenchmarkFullDbGetCardLegacyImplementation() {
    let db = print_database();
    let names = unique_names(db);
    let mut legacy = LegacyCardDb::new(db, &names);
    measure("LEGACY", &names, |name| {
        legacy.get_card(name, |_| true).is_some()
    });
}

#[test]
#[ignore = "disabled in Forge's regular suite; exercised by the full parity audit"]
fn testBenchmarkFullDbGetCardNewDbImplementation() {
    let db = print_database();
    let view = ArtView::new(db, Preference::Latest);
    measure("NEW", &unique_names(db), |name| {
        view.get_card(Some(name)).is_some()
    });
}
