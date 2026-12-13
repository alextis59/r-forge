use super::CdnUuidCacheTest::Fixture;
use forge_native::printing::{
    image_cache::{ImageEntry, cdn_url},
    set_sync::SetSync,
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

const FIRST: &str = "11111111-1111-1111-1111-111111111111";
const SECOND: &str = "eeeeeeee-0000-0000-0000-000000000002";
const FOUND: &str = "99999999-0000-0000-0000-000000000009";
struct Server {
    address: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
    handle: Option<JoinHandle<()>>,
}
impl Server {
    fn new(pages: Vec<Vec<Value>>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let requests: Arc<Mutex<Vec<String>>> = Default::default();
        let seen = requests.clone();
        let handle = thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut input = BufReader::new(&stream);
                let mut request = String::new();
                if input.read_line(&mut request).unwrap() == 0 {
                    break;
                }
                let url = request.split_whitespace().nth(1).unwrap().to_owned();
                loop {
                    let mut line = String::new();
                    if input.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let n = url
                    .split("page=")
                    .nth(1)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1);
                seen.lock().unwrap().push(url);
                let (status, body) = match pages.get(n - 1) {
                    Some(items) => (
                        "200 OK",
                        json!({"data":items,"has_more":n<pages.len(),"next_page":format!("http://{address}/?page={}",n+1)}),
                    ),
                    None => ("404 Not Found", json!({"object":"error","status":404})),
                };
                let body = body.to_string();
                write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        Self {
            address,
            requests,
            handle: Some(handle),
        }
    }
    fn service(&self, f: &Fixture) -> SetSync {
        SetSync::with_endpoint(f.cache.clone(), "en", &format!("http://{}/", self.address)).unwrap()
    }
    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        drop(TcpStream::connect(self.address).unwrap());
        self.handle.take().unwrap().join().unwrap();
    }
}

fn single(id: &str, cn: &str) -> Value {
    json!({"id":id,"collector_number":cn,"lang":"en","image_uris":{"normal":cdn_url(id,"front","normal")}})
}
fn double(id: &str, cn: &str, a: &str, b: &str) -> Value {
    json!({"id":id,"collector_number":cn,"lang":"en","card_faces":[{"image_uris":{"normal":cdn_url(a,"front","normal")}},{"image_uris":{"normal":cdn_url(b,"front","normal")}}]})
}
fn sync(f: &Fixture, s: &Server, set: &str, cn: &str, side: &str) -> Option<String> {
    f.url(set, cn, "en", side, "normal");
    s.service(f).sync_pending().unwrap();
    f.url(set, cn, "en", side, "normal")
}
#[test]
fn singleFacedCard_resolvesViaCdnUuidCache() {
    let f = Fixture::empty();
    let s = Server::new(vec![vec![single(FIRST, "1")]]);
    assert_eq!(
        sync(&f, &s, "neo", "1", "front"),
        cdn_url(FIRST, "front", "normal")
    );
    assert!(f.dir.join("neo.json.gz").is_file());
}
#[test]
fn dfcWithDistinctArtworkUuids_bothFacesResolveIndependently() {
    let a = "aaaaaaaa-0000-0000-0000-000000000001";
    let b = "bbbbbbbb-0000-0000-0000-000000000002";
    let f = Fixture::empty();
    let s = Server::new(vec![vec![double(
        "22222222-2222-2222-2222-222222222222",
        "5",
        a,
        b,
    )]]);
    assert_eq!(
        sync(&f, &s, "sld", "5", "front"),
        cdn_url(a, "front", "normal")
    );
    assert_eq!(
        f.url("sld", "5", "en", "back", "normal"),
        cdn_url(b, "back", "normal")
    );
}
#[test]
fn dfcWithSharedArtworkUuid_backResolvesToSameUuid() {
    let id = "cccccccc-0000-0000-0000-000000000003";
    let f = Fixture::empty();
    let s = Server::new(vec![vec![double(
        "33333333-3333-3333-3333-333333333333",
        "6",
        id,
        id,
    )]]);
    assert_eq!(
        sync(&f, &s, "neo", "6", "back"),
        cdn_url(id, "back", "normal")
    );
}
#[test]
fn multiplePages_paginatesViaNextPageAndMergesAll() {
    let f = Fixture::empty();
    let s = Server::new(vec![
        vec![single("dddddddd-0000-0000-0000-000000000001", "1")],
        vec![single(SECOND, "2")],
    ]);
    assert!(sync(&f, &s, "neo", "1", "front").is_some());
    assert_eq!(
        f.url("neo", "2", "en", "front", "normal"),
        cdn_url(SECOND, "front", "normal")
    );
    assert_eq!(s.count(), 2);
}
#[test]
fn unknownSet_returns404_lookupIsNullWithoutThrowing() {
    let f = Fixture::empty();
    let s = Server::new(vec![]);
    assert_eq!(sync(&f, &s, "xyz", "1", "front"), None);
    assert!(!f.dir.join("xyz.json.gz").exists());
}
#[test]
fn sync_neverOverwritesExistingPrecomputedEntry() {
    let id = "ffffffff-0000-0000-0000-000000000001";
    let f = Fixture::empty();
    f.cache
        .merge(
            "neo",
            [ImageEntry {
                collector: "1".into(),
                language: "en".into(),
                front: id.into(),
                back: None,
            }],
        )
        .unwrap();
    let s = Server::new(vec![vec![single(FOUND, "1")]]);
    assert!(s.service(&f).sync_set("neo").unwrap());
    assert_eq!(
        f.url("neo", "1", "en", "front", "normal"),
        cdn_url(id, "front", "normal")
    );
}
#[test]
fn searchQuery_scopesToSetAndEnglish() {
    let f = Fixture::empty();
    let s = Server::new(vec![vec![single(
        "11111111-2222-3333-4444-555555555555",
        "1",
    )]]);
    sync(&f, &s, "ltr", "1", "front");
    let query = s.requests.lock().unwrap()[0]
        .to_ascii_lowercase()
        .replace("%3a", ":");
    assert!(
        query.contains("set:ltr") && query.contains("lang:en") && query.contains("unique=prints")
    );
}
#[test]
fn freshMiss_doesNotRetryScryfall() {
    let f = Fixture::empty();
    let s = Server::new(vec![]);
    f.seed("neo",json!({"1":{"en":FIRST},"9":{"en":{"miss":humantime::format_rfc3339(std::time::SystemTime::now()).to_string()}}}));
    assert_eq!(sync(&f, &s, "neo", "9", "front"), None);
    assert_eq!(s.count(), 0);
}
#[test]
fn staleMiss_retriesAndResolvesIfNowFound() {
    let f = Fixture::empty();
    let s = Server::new(vec![vec![single(FOUND, "9")]]);
    f.seed("neo", json!({"9":{"en":{"miss":"2020-01-01T00:00:00Z"}}}));
    assert_eq!(f.url("neo", "9", "en", "front", "normal"), None);
    assert_eq!(s.count(), 0);
    s.service(&f).sync_pending().unwrap();
    assert_eq!(
        f.url("neo", "9", "en", "front", "normal"),
        cdn_url(FOUND, "front", "normal")
    );
    assert_eq!(s.count(), 1);
}
#[test]
fn staleMiss_stillMissing_refreshesTimestampAndStopsRetrying() {
    let f = Fixture::empty();
    let s = Server::new(vec![]);
    f.seed("neo", json!({"9":{"en":{"miss":"2020-01-01T00:00:00Z"}}}));
    assert_eq!(sync(&f, &s, "neo", "9", "front"), None);
    assert_eq!(s.count(), 1);
    assert_eq!(sync(&f, &s, "neo", "9", "front"), None);
    assert_eq!(s.count(), 1);
}
