//! Local per-set Scryfall image identifiers, in Forge's gzip cache format.
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};

type Cards = Map<String, Value>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImageEntry {
    pub collector: String,
    pub language: String,
    pub front: String,
    pub back: Option<String>,
}

#[derive(Default)]
struct State {
    sets: HashMap<String, Option<Cards>>,
    pending: HashSet<String>,
    syncing: HashSet<String>,
}

#[derive(Clone)]
pub struct ImageCache {
    directory: PathBuf,
    state: Arc<Mutex<State>>,
}

fn set_key(set: &str) -> Option<String> {
    (!set.is_empty()
        && set
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')))
    .then(|| set.to_ascii_lowercase())
}

fn stem(set: &str) -> String {
    let reserved = matches!(set, "con" | "prn" | "aux" | "nul")
        || set
            .strip_prefix("com")
            .or_else(|| set.strip_prefix("lpt"))
            .is_some_and(|s| s.len() == 1 && matches!(s.as_bytes()[0], b'1'..=b'9'));
    if reserved {
        format!("set-{set}")
    } else {
        set.to_owned()
    }
}

fn read(path: &Path) -> io::Result<Cards> {
    Ok(serde_json::from_reader(GzDecoder::new(File::open(path)?))?)
}

fn write(path: &Path, cards: &Cards) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (tmp, file) = loop {
        let tmp = path.with_extension(format!(
            "{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match File::create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        let mut gzip = GzEncoder::new(file, Compression::fast());
        serde_json::to_writer(&mut gzip, cards)?;
        gzip.finish()?.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn face(value: &Value, back: bool) -> Option<&str> {
    value.as_str().or_else(|| {
        let pair = value.as_array()?;
        pair.get(usize::from(back))
            .or_else(|| pair.first())
            .and_then(Value::as_str)
    })
}

fn stale(value: &Value, now: SystemTime) -> Option<bool> {
    let at = humantime::parse_rfc3339(value.get("miss")?.as_str()?).ok()?;
    Some(now.duration_since(at).unwrap_or_default() >= Duration::from_secs(86400))
}

pub fn cdn_url(uuid: &str, face: &str, size: &str) -> Option<String> {
    let mut chars = uuid.chars();
    let (a, b) = (chars.next()?, chars.next()?);
    let side = if face == "back" { "back" } else { "front" };
    Some(format!(
        "https://cards.scryfall.io/{size}/{side}/{a}/{b}/{uuid}.jpg"
    ))
}

impl ImageCache {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            state: Default::default(),
        }
    }
    fn file(&self, set: &str) -> PathBuf {
        self.directory.join(format!("{}.json.gz", stem(set)))
    }

    /// Read the existing file again when a read-only lookup previously found no set.
    fn load<'a>(
        &self,
        state: &'a mut State,
        set: &str,
        remember_absence: bool,
    ) -> Option<&'a Cards> {
        if !state.sets.contains_key(set) {
            let cards = read(&self.file(set)).ok();
            if cards.is_some() || remember_absence {
                state.sets.insert(set.into(), cards);
            }
        }
        state.sets.get(set)?.as_ref()
    }

    pub fn available(&self, set: Option<&str>, collector: &str, lang: &str) -> bool {
        let Some(set) = set.and_then(set_key) else {
            return false;
        };
        let mut state = self.state.lock().unwrap();
        self.load(&mut state, &set, false)
            .and_then(|cards| cards.get(collector)?.get(lang.to_ascii_lowercase()))
            .and_then(|v| face(v, false))
            .is_some()
    }

    pub fn cached_url(
        &self,
        set: Option<&str>,
        collector: Option<&str>,
        lang: &str,
        side: &str,
        size: &str,
    ) -> Option<String> {
        let set = set_key(set?)?;
        let mut state = self.state.lock().unwrap();
        Self::url_for(
            self.load(&mut state, &set, false)?,
            collector?,
            lang,
            side,
            size,
        )
    }
    fn url_for(cards: &Cards, cn: &str, lang: &str, side: &str, size: &str) -> Option<String> {
        let langs = cards.get(cn)?;
        let uuid = [lang, "en"]
            .into_iter()
            .find_map(|l| face(langs.get(l)?, side == "back"))?;
        cdn_url(uuid, side, size)
    }

    /// First-time misses are recorded on disk. Uncached sets and day-old misses go on the sync queue.
    pub fn url(
        &self,
        set: Option<&str>,
        collector: Option<&str>,
        lang: &str,
        side: &str,
        size: &str,
    ) -> io::Result<Option<String>> {
        let (Some(set), Some(cn)) = (set.and_then(set_key), collector) else {
            return Ok(None);
        };
        let mut state = self.state.lock().unwrap();
        let now = SystemTime::now();
        let newly_missing = !state.sets.contains_key(&set);
        let Some(cards) = self.load(&mut state, &set, true) else {
            if newly_missing && !state.syncing.contains(&set) {
                state.pending.insert(set);
            }
            return Ok(None);
        };
        if let Some(url) = Self::url_for(cards, cn, lang, side, size) {
            return Ok(Some(url));
        }
        match cards
            .get(cn)
            .and_then(|v| v.get(lang))
            .and_then(|v| stale(v, now))
        {
            Some(true) if !state.syncing.contains(&set) => {
                state.pending.insert(set);
            }
            Some(_) => {}
            None => self.update(&mut state, &set, |cards| {
                let langs = Self::languages(cards, cn);
                if langs.get(lang).and_then(|v| face(v, false)).is_some() {
                    return;
                }
                langs.insert(
                    lang.into(),
                    json!({"miss":humantime::format_rfc3339(now).to_string()}),
                );
            })?,
        }
        Ok(None)
    }

    fn languages<'a>(cards: &'a mut Cards, cn: &str) -> &'a mut Map<String, Value> {
        let v = cards.entry(cn).or_insert_with(|| Value::Object(Map::new()));
        if !v.is_object() {
            *v = Value::Object(Map::new());
        }
        v.as_object_mut().unwrap()
    }

    fn update(
        &self,
        state: &mut State,
        set: &str,
        edit: impl FnOnce(&mut Cards),
    ) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let path = self.file(set);
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let mut cards = match read(&path) {
            Ok(cards) => cards,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound
                        | io::ErrorKind::InvalidData
                        | io::ErrorKind::UnexpectedEof
                ) =>
            {
                Cards::new()
            }
            Err(e) => return Err(e),
        };
        edit(&mut cards);
        write(&path, &cards)?;
        state.sets.insert(set.into(), Some(cards));
        Ok(())
    }

    pub fn merge(
        &self,
        set: &str,
        entries: impl IntoIterator<Item = ImageEntry>,
    ) -> io::Result<()> {
        let set = set_key(set).ok_or_else(|| io::Error::other("invalid set code"))?;
        let mut state = self.state.lock().unwrap();
        self.update(&mut state, &set, |cards| {
            for e in entries {
                let langs = Self::languages(cards, &e.collector);
                if langs
                    .get(&e.language)
                    .and_then(|v| face(v, false))
                    .is_some()
                {
                    continue;
                }
                let value = match e.back {
                    Some(back) if back != e.front => json!([e.front, back]),
                    _ => Value::String(e.front),
                };
                langs.insert(e.language, value);
            }
        })
    }

    pub(super) fn has_pending(&self) -> bool {
        !self.state.lock().unwrap().pending.is_empty()
    }

    /// Claim queued sets once across callers. The fetch runs without holding the cache lock.
    pub fn sync_pending(
        &self,
        mut fetch: impl FnMut(&str) -> io::Result<Vec<ImageEntry>>,
    ) -> io::Result<()> {
        let sets = {
            let mut state = self.state.lock().unwrap();
            let sets = std::mem::take(&mut state.pending);
            state.syncing.extend(sets.iter().cloned());
            sets
        };
        let mut error = None;
        for set in sets {
            let result = fetch(&set).and_then(|entries| {
                if !entries.is_empty() {
                    self.merge(&set, entries)?;
                }
                let now = SystemTime::now();
                let mut state = self.state.lock().unwrap();
                if self.load(&mut state, &set, false).is_some_and(|m| {
                    m.values()
                        .filter_map(Value::as_object)
                        .flat_map(|l| l.values())
                        .any(|v| stale(v, now) == Some(true))
                }) {
                    self.update(&mut state, &set, |cards| {
                        for val in cards
                            .values_mut()
                            .filter_map(Value::as_object_mut)
                            .flat_map(|l| l.values_mut())
                        {
                            if stale(val, now) == Some(true) {
                                *val = json!({"miss":humantime::format_rfc3339(now).to_string()});
                            }
                        }
                    })?;
                }
                Ok(())
            });
            let mut state = self.state.lock().unwrap();
            state.syncing.remove(&set);
            if let Err(e) = result {
                state.pending.insert(set);
                error = Some(e);
            }
        }
        error.map_or(Ok(()), Err)
    }
}
