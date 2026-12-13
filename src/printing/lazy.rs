//! On-demand visibility of printings backed by the immutable installed edition index.
use super::{Paper, Preference, Print, PrintDb, Selection};
use crate::card_request::Request;
use std::collections::{HashMap, HashSet};

pub struct LazyPrintDb<'a> {
    source: &'a PrintDb,
    loaded: HashMap<&'a str, HashSet<usize>>,
    missing: HashSet<String>,
    pub preference: Preference,
}
impl<'a> LazyPrintDb<'a> {
    pub fn new(source: &'a PrintDb) -> Self {
        Self {
            source,
            loaded: HashMap::new(),
            missing: HashSet::new(),
            preference: Preference::Latest,
        }
    }
    pub fn reset(&mut self) {
        self.loaded.clear();
        self.missing.clear();
    }
    fn visible(&self, print: &Print) -> bool {
        self.loaded
            .get(print.name.as_str())
            .is_some_and(|sets| sets.contains(&print.edition))
    }
    /// Checking membership doesn't load rules or register printings.
    pub fn contains(&self, name: &str) -> bool {
        self.source.prints_of(name).any(|p| self.visible(p))
    }
    /// A recognized set restricts the load. An absent or unknown set requests every edition.
    pub fn load(&mut self, name: &str, set: Option<&str>) {
        let key = name.to_lowercase();
        if self.missing.contains(&key) {
            return;
        }
        let set = set
            .and_then(|s| self.source.edition(s))
            .filter(|e| e.code != "???");
        let mut prints = self.source.prints_of(name).peekable();
        if prints.peek().is_none() {
            self.missing.insert(key);
            return;
        }
        let names: HashSet<_> = prints.map(|p| p.name.as_str()).collect();
        for primary in names {
            let loaded = self.loaded.entry(primary).or_default();
            for p in self.source.rules_prints(primary) {
                let edition = self.source.edition_of(p);
                if edition.code != "???" && set.is_none_or(|e| e == edition) {
                    loaded.insert(p.edition);
                }
            }
        }
    }
    pub fn load_all(&mut self) {
        // StaticData's bulk reader skips rules already encountered by a set-specific load.
        let known: HashSet<_> = self.loaded.keys().copied().collect();
        for p in &self.source.prints {
            if !known.contains(p.name.as_str())
                || p.collector == "N.A." && self.source.edition_of(p).code == "???"
            {
                self.loaded.entry(&p.name).or_default().insert(p.edition);
            }
        }
    }
    fn ensure_present(&mut self, name: &str) {
        if !self.contains(name) {
            self.load(name, None);
        }
    }
    pub fn from_set(
        &mut self,
        name: &str,
        set: &str,
        art: Option<usize>,
        collector: Option<&str>,
        foil: bool,
    ) -> Option<Paper<'a>> {
        self.source.edition(set)?;
        self.ensure_present(Request::parse(name).name);
        self.source
            .from_set(name, set, art, collector, foil)
            .filter(|p| self.visible(p.print))
    }
    pub fn get_card(&mut self, request: &str) -> Option<Paper<'a>> {
        let r = Request::parse(request);
        if let Some(set) = r.edition
            && let Some(found) =
                self.from_set(r.name, set, r.art.map(usize::from), r.collector, r.foil)
        {
            return Some(found);
        }
        self.ensure_present(r.name);
        let mut selected = self.source.select_filtered(
            Some(r.name),
            Selection {
                preference: Some(self.preference),
                art: r.art.map(usize::from),
                ..Default::default()
            },
            |p| self.visible(p),
        )?;
        selected.foil = r.foil;
        Some(selected)
    }
}
