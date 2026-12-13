//! Discover and import preconstructed decks from an installed Forge resource directory.
use super::DeckList;
use crate::{
    card_request::Request,
    catalog::forge_home,
    duel::Rng,
    printing::{Paper, PrintDb},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const MAX_ATTEMPTS: usize = 10;
const MIN_MAIN: usize = 60;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PreconCard<'a> {
    Printed(Paper<'a>),
    Unavailable(Box<str>),
}

pub struct QuestPrecons {
    directory: PathBuf,
}

impl QuestPrecons {
    pub fn installed() -> Self {
        Self::new(forge_home().join("res/quest/precons"))
    }

    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn names(&self) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(Vec::new());
            }
            Err(error) => return Err(error),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry?;
            if let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".dck"))
                && entry.path().is_file()
            {
                names.push(name.to_owned());
            }
        }
        names.sort_unstable();
        Ok(names)
    }

    pub fn load<'a>(
        &self,
        name: &str,
        prints: &'a PrintDb,
    ) -> Result<DeckList<PreconCard<'a>>, String> {
        if Path::new(name).file_name().and_then(|n| n.to_str()) != Some(name) || name.contains('\\')
        {
            return Err(format!("invalid preconstructed deck name {name:?}"));
        }
        let path = self.directory.join(format!("{name}.dck"));
        let contents =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut in_shop = false;
        let mut sections = String::new();
        for line in contents
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
        {
            if line.starts_with('[') {
                in_shop = line.eq_ignore_ascii_case("[shop]");
            }
            if !in_shop && !line.starts_with(';') {
                sections.push_str(line);
                sections.push('\n');
            }
        }
        DeckList::parse_entries(&sections, |entry| {
            let request = Request::parse(entry);
            let print = prints.request(entry).or_else(|| {
                prints.from_set(request.name, request.edition?, Some(1), None, request.foil)
            });
            Ok(match print {
                Some(paper) => PreconCard::Printed(paper),
                None => PreconCard::Unavailable(entry.into()),
            })
        })
        .and_then(|deck| {
            if deck.name.is_empty() {
                return Err("missing deck metadata name".into());
            }
            Ok(deck)
        })
        .map_err(|reason| format!("{}: {reason}", path.display()))
    }

    /// Shuffle once, try up to ten distinct choices, and return the first choice if none qualify.
    pub fn select<'a>(
        &self,
        seed: u64,
        prints: &'a PrintDb,
    ) -> Result<DeckList<PreconCard<'a>>, String> {
        let mut names = self
            .names()
            .map_err(|error| format!("{}: {error}", self.directory.display()))?;
        Rng::new(seed).shuffle(&mut names);
        let mut choices = names.iter().take(MAX_ATTEMPTS);
        let name = choices
            .next()
            .ok_or_else(|| format!("no preconstructed decks in {}", self.directory.display()))?;
        let first = self.load(name, prints)?;
        if first.main.len() >= MIN_MAIN {
            return Ok(first);
        }
        for name in choices {
            let deck = self.load(name, prints)?;
            if deck.main.len() >= MIN_MAIN {
                return Ok(deck);
            }
        }
        Ok(first)
    }
}
