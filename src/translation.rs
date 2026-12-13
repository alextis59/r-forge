//! Printed card text and in-game ability descriptions from Forge language resources.
use crate::catalog::forge_home;
use std::{collections::HashMap, fs, io::ErrorKind, path::Path};

mod activated;
mod oracle;

#[derive(Default)]
struct Entry {
    name: String,
    types: Option<String>,
    oracle: Option<String>,
}
#[derive(Default)]
pub struct CardTranslations {
    entries: HashMap<String, Entry>,
    labels: HashMap<String, String>,
    mappings: HashMap<String, Vec<(String, Option<String>)>>,
    shared: HashMap<String, String>,
    by_card: HashMap<String, HashMap<String, String>>,
}
impl CardTranslations {
    pub fn installed(locale: &str) -> Result<Self, String> {
        Self::open(locale, &forge_home().join("res/languages"))
    }
    pub fn open(locale: &str, directory: &Path) -> Result<Self, String> {
        let mut result = Self::default();
        if locale == "en-US" {
            return Ok(result);
        }
        if locale.is_empty()
            || !locale
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(format!("invalid locale {locale}"));
        }
        let read = |name: String| match fs::read_to_string(directory.join(name)) {
            Ok(s) => Ok(s),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(e.to_string()),
        };
        for line in read(format!("{locale}.properties"))?.lines() {
            if let Some((key, value)) = line.split_once('=')
                && key.starts_with("lbl")
            {
                result.labels.insert(key.to_owned(), value.to_owned());
            }
        }
        for line in read(format!("cardnames-{locale}.txt"))?.lines() {
            let mut parts = line.trim_end_matches('|').split('|');
            let (Some(raw), Some(name)) = (parts.next(), parts.next()) else {
                continue;
            };
            let key = if let Some((base, variant)) =
                raw.split_once('$').filter(|(base, _)| !base.is_empty())
            {
                let base = base.trim_end();
                result.entries.entry(base.to_owned()).or_default().name = name.to_owned();
                format!("{base} ${variant}")
            } else {
                raw.to_owned()
            };
            let entry = result.entries.entry(key).or_default();
            entry.name = name.to_owned();
            if let Some(types) = parts.next() {
                entry.types = Some(types.to_owned());
            }
            if let Some(oracle) = parts.next() {
                entry.oracle = Some(
                    oracle
                        .replace("//Level_2//\\n", "")
                        .replace("//Level_3//\\n", "")
                        .replace("\\n", "\r\n\r\n")
                        .replace("VERT", "|"),
                );
            }
        }
        Ok(result)
    }
    fn basic_name<'a>(&'a self, name: &'a str) -> &'a str {
        self.entries
            .get(name)
            .map(|e| e.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(name)
    }
    pub fn name(&self, name: &str) -> String {
        if let Some((left, right)) = name.split_once(" // ") {
            return format!("{} // {}", self.basic_name(left), self.basic_name(right));
        }
        let effect = match name {
            "The Ring" => Some("lblTheRing"),
            "The Monarch" => Some("lblTheMonarch"),
            "The Initiative" => Some("lblTheInitiative"),
            "City's Blessing" => Some("lblCityBlessing"),
            "Keyword Effects" => Some("lblKeywordEffects"),
            _ => None,
        };
        if let Some(value) = effect.and_then(|k| self.labels.get(k)) {
            return value.clone();
        }
        if let Some(base) = name.strip_suffix(" Token") {
            if let (Some(value), Some(token)) = (
                self.labels
                    .get(&format!("lbl{base}"))
                    .filter(|s| !s.is_empty()),
                self.labels.get("lblToken"),
            ) {
                return format!("{value} {token}");
            }
            return name.to_owned();
        }
        let qualified = if let Some(base) = name.strip_prefix("Emblem — ") {
            Some((base, "lblEmblem"))
        } else if let Some(base) = name.strip_suffix("'s Effect") {
            Some((base, "lblEffect"))
        } else {
            name.strip_suffix("'s Boon").map(|base| (base, "lblBoon"))
        };
        if let Some((base, key)) = qualified
            && !self.labels.is_empty()
        {
            let base = base.trim_end();
            if let (Some(entry), Some(kind)) = (
                self.entries.get(base).filter(|e| !e.name.is_empty()),
                self.labels.get(key),
            ) {
                return format!("{} {kind}", entry.name);
            }
            return if name.starts_with("Emblem — ") {
                name
            } else {
                base
            }
            .to_owned();
        }
        self.basic_name(name).to_owned()
    }
    pub fn types<'a>(&'a self, name: &str, original: &'a str) -> &'a str {
        self.entries
            .get(name)
            .and_then(|e| e.types.as_deref())
            .unwrap_or(original)
    }
    pub fn oracle(&self, name: &str) -> &str {
        self.entries
            .get(name)
            .and_then(|e| e.oracle.as_deref())
            .unwrap_or_default()
    }
}
