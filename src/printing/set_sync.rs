//! Populate Forge's on-disk image index from paginated Scryfall card searches.
use super::image_cache::{ImageCache, ImageEntry};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use ureq::{Agent, http::Uri};

const SEARCH: &str = "https://api.scryfall.com/cards/search";
static PACE: Mutex<(Option<Instant>, Option<Instant>)> = Mutex::new((None, None));

#[derive(Clone)]
pub struct SetSync {
    pub cache: ImageCache,
    endpoint: Uri,
    language: String,
    http: Agent,
    worker: Arc<AtomicBool>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    data: Vec<Value>,
    #[serde(default)]
    has_more: bool,
    next_page: Option<String>,
}

fn uuid(face: &Value) -> Option<String> {
    let uri = face
        .get("image_uris")?
        .get("normal")?
        .as_str()?
        .parse::<Uri>()
        .ok()?;
    if uri.host() != Some("cards.scryfall.io") {
        return None;
    }
    let name = uri.path().rsplit('/').next()?;
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    (stem.len() >= 2).then(|| stem.to_owned())
}

pub fn image_entry(card: &Value) -> Option<ImageEntry> {
    if matches!(
        card.get("image_status").and_then(Value::as_str),
        Some("missing" | "placeholder")
    ) {
        return None;
    }
    let (front, back) = if card.get("image_uris").is_some_and(Value::is_object) {
        (uuid(card)?, None)
    } else {
        let faces = card.get("card_faces")?.as_array()?;
        (uuid(faces.first()?)?, faces.get(1).and_then(uuid))
    };
    Some(ImageEntry {
        collector: card.get("collector_number")?.as_str()?.into(),
        language: card.get("lang")?.as_str()?.into(),
        front,
        back,
    })
}

impl SetSync {
    pub fn new(directory: impl Into<PathBuf>, language: &str) -> Self {
        Self::with_endpoint(ImageCache::new(directory), language, SEARCH)
            .expect("Scryfall search URL")
    }

    pub fn with_endpoint(cache: ImageCache, language: &str, endpoint: &str) -> io::Result<Self> {
        let endpoint = endpoint.parse::<Uri>().map_err(io::Error::other)?;
        if !matches!(endpoint.scheme_str(), Some("http" | "https")) || endpoint.host().is_none() {
            return Err(io::Error::other("expected an HTTP(S) search URL"));
        }
        let config = Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent("MagicWorld-ForgeNative/0.1")
            .build();
        Ok(Self {
            cache,
            endpoint,
            language: language.into(),
            http: config.into(),
            worker: Default::default(),
        })
    }

    fn page(&self, uri: &Uri, first: Option<&str>) -> io::Result<Option<Page>> {
        let api = uri.host() == Some("api.scryfall.com");
        if api {
            let mut gate = PACE.lock().unwrap();
            if gate.1.is_some_and(|until| until > Instant::now()) {
                return Err(io::Error::other("Scryfall rate limit is active"));
            }
            if let Some(last) = gate.0 {
                std::thread::sleep(Duration::from_millis(500).saturating_sub(last.elapsed()));
            }
            gate.0 = Some(Instant::now());
        }
        let mut request = self
            .http
            .get(uri.to_string())
            .header("Accept", "application/json");
        if let Some(set) = first {
            let query = if self.language.is_empty() || self.language.eq_ignore_ascii_case("en") {
                format!("set:{set} lang:en")
            } else {
                format!("set:{set} (lang:en or lang:{})", self.language)
            };
            request = request.query("unique", "prints").query("q", &query);
        }
        let mut response = request.call().map_err(io::Error::other)?;
        match response.status().as_u16() {
            200 => response
                .body_mut()
                .with_config()
                .limit(32 * 1024 * 1024)
                .read_json()
                .map(Some)
                .map_err(io::Error::other),
            404 => Ok(None),
            429 => {
                let wait = response
                    .headers()
                    .get("Retry-After")
                    .and_then(|s| s.to_str().ok()?.parse::<u64>().ok())
                    .filter(|s| *s > 0)
                    .unwrap_or(30);
                if api {
                    PACE.lock().unwrap().1 = Instant::now().checked_add(Duration::from_secs(wait));
                }
                Err(io::Error::other("Scryfall returned HTTP 429"))
            }
            status => Err(io::Error::other(format!("Scryfall returned HTTP {status}"))),
        }
    }

    fn entries(&self, set: &str) -> io::Result<Vec<ImageEntry>> {
        let mut uri = self.endpoint.clone();
        let mut first = Some(set);
        let mut visited = HashSet::new();
        let mut entries = HashMap::new();
        loop {
            if uri.scheme() != self.endpoint.scheme()
                || uri.authority() != self.endpoint.authority()
                || !visited.insert(uri.clone())
            {
                return Err(io::Error::other("invalid Scryfall pagination URL"));
            }
            let page = match self.page(&uri, first.take()) {
                Ok(Some(page)) => page,
                Ok(None) => break,
                Err(_) if !entries.is_empty() => break,
                Err(e) => return Err(e),
            };
            for entry in page.data.iter().filter_map(image_entry) {
                entries.insert((entry.collector.clone(), entry.language.clone()), entry);
            }
            if !page.has_more {
                break;
            }
            let Some(next) = page.next_page else {
                break;
            };
            uri = next.parse::<Uri>().map_err(io::Error::other)?;
        }
        Ok(entries.into_values().collect())
    }

    pub fn sync_set(&self, set: &str) -> io::Result<bool> {
        let entries = self.entries(set)?;
        if entries.is_empty() {
            return Ok(false);
        }
        self.cache.merge(set, entries)?;
        Ok(true)
    }

    pub fn sync_pending(&self) -> io::Result<()> {
        self.cache.sync_pending(|set| self.entries(set))
    }

    /// Return local data immediately; the shared worker fetches cold sets in the background.
    pub fn lookup(
        &self,
        set: &str,
        cn: &str,
        lang: &str,
        side: &str,
        size: &str,
    ) -> io::Result<Option<String>> {
        let url = self.cache.url(Some(set), Some(cn), lang, side, size)?;
        if self.cache.has_pending() && !self.worker.swap(true, Ordering::AcqRel) {
            let service = self.clone();
            std::thread::spawn(move || {
                loop {
                    let result = service.sync_pending();
                    service.worker.store(false, Ordering::Release);
                    if result.is_err()
                        || !service.cache.has_pending()
                        || service.worker.swap(true, Ordering::AcqRel)
                    {
                        break;
                    }
                }
            });
        }
        Ok(url)
    }
}
