//! Round trips through the standalone executable exercise both import and game entry points.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_forge-native"))
        .args(args)
        .output()
        .unwrap()
}
fn success(r: Output) -> String {
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    String::from_utf8(r.stdout).unwrap()
}
fn woodlands() -> &'static str {
    concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/decks/woodland.dck")
}
struct Temp(std::path::PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("forge-native-{}-{label}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, name: &str, content: &str) -> std::path::PathBuf {
        let path = self.0.join(name);
        fs::write(&path, content).unwrap();
        path
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn moxfield_to_forge_round_trips_the_same_prints_and_seeded_games() {
    let temp = Temp::new("import");
    let text = "Name: Vintage Red\n20 Mountain (MIR) 3\n8 Lightning Bolt (LEA) 161 *F*\n12 Hill Giant (LEA)\n";
    let deck = temp.write("red.txt", text);
    let saved = success(run(&["--import-deck", path(&deck)]));
    assert!(saved.contains("Name=Vintage Red"));
    assert!(saved.contains("20 Mountain|MIR|3|[345]"));
    assert!(saved.contains("8 Lightning Bolt+|LEA|1|[161]"));
    let dck = temp.write("red.dck", &saved);
    assert_eq!(success(run(&["--import-deck", path(&dck)])), saved);
    let games = success(run(&[path(&deck), woodlands(), "10", "42"]));
    assert!(games.starts_with("games=10 "));
    assert_eq!(success(run(&[path(&dck), woodlands(), "10", "42"])), games);
}
#[test]
fn incorrect_canonical_print_fails_before_simulation() {
    let temp = Temp::new("invalid");
    let bad = temp.write("bad.dck", "[main]\n   20 Forest|TMP|1|[99999]\n");
    let r = run(&[path(&bad), woodlands(), "1", "7"]);
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("unknown printing Forest|TMP|1|[99999]"));
    assert!(r.stdout.is_empty());
}
#[test]
fn import_preserves_sideboard_finish_and_additional_deck_metadata() {
    let temp = Temp::new("sideboard");
    let dck=temp.write("import.dck","[metadata]\nName=Burn\nAltCommanders=Isamaru, Hound of Konda\n[Main]\n24 Mountain|MIR|3|[345]\n[Sideboard]\n2 Power Sink+|TMP|1|[78]\n");
    let output = success(run(&["--import-deck", path(&dck)]));
    assert_eq!(output, fs::read_to_string(dck).unwrap());
}

#[test]
fn cached_image_languages_honor_negative_entries_sides_and_windows_device_names() {
    use flate2::{Compression, write::GzEncoder};
    use forge_native::printing::art_language::ImageLanguages;
    use std::io::Write;
    let temp = Temp::new("images");
    let cache = fs::File::create(temp.0.join("set-con.json.gz")).unwrap();
    let mut gz = GzEncoder::new(cache, Compression::fast());
    gz.write_all(
        br#"{"9":{"de":["front","back"],"it":"front","es":{"miss":"2023-05-12T14:17:00Z"}}}"#,
    )
    .unwrap();
    gz.finish().unwrap();
    let mut langs = ImageLanguages::new(&temp.0);
    assert_eq!(langs.resolve(Some("de"), "CON", "9", "en"), "de");
    assert!(langs.available(Some("con"), "9", "IT"));
    assert_eq!(langs.resolve(Some("es"), "con", "9", "en"), "en");
    assert_eq!(langs.resolve(Some("de"), "con", "10", "en"), "en");
}

#[test]
fn annotating_a_card_print_preserves_the_seeded_match_order() {
    let temp = Temp::new("order");
    let meadow = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/decks/meadow.dck");
    let list = fs::read_to_string(woodlands()).unwrap();
    let annotated = temp.write("art.dck", &list.replace("17 Forest", "17 Forest|LEA"));
    let baseline = success(run(&[woodlands(), meadow, "25", "13"]));
    assert_eq!(
        success(run(&[path(&annotated), meadow, "25", "13"])),
        baseline
    );
}

#[test]
fn repairing_mana_preserves_printings_metadata_and_sideboard_and_is_idempotent() {
    let temp = Temp::new("mana-repair");
    let input = "[metadata]\nName=Two colors\nComment=local test\n[Main]\n12 Mountain|MIR|3|[345]\n4 Lightning Bolt\n1 Power Sink+|TMP|1|[78]\n[Sideboard]\n2 Power Sink+|TMP|1|[78]\n";
    let dck = temp.write("input.dck", input);
    let fixed = success(run(&["--fix-mana-base", path(&dck)]));
    assert!(fixed.contains("Comment=local test"));
    assert!(fixed.contains("13 Mountain|MIR|3|[345]"));
    assert!(fixed.contains("[Sideboard]\n3 Power Sink+|TMP|1|[78]"));
    assert_eq!(fs::read_to_string(&dck).unwrap(), input);
    let second = temp.write("fixed.dck", &fixed);
    assert_eq!(success(run(&["--fix-mana-base", path(&second)])), fixed);
}

#[test]
fn image_url_cli_uses_per_face_artwork_and_preserves_read_only_cache_misses() {
    use forge_native::printing::image_cache::{ImageCache, ImageEntry};
    let temp = Temp::new("image-url");
    let cache = ImageCache::new(&temp.0);
    cache
        .merge(
            "con",
            [ImageEntry {
                collector: "4".into(),
                language: "en".into(),
                front: "abcd".into(),
                back: Some("1234".into()),
            }],
        )
        .unwrap();
    let output = success(run(&[
        "--image-url",
        path(&temp.0),
        "CON",
        "4",
        "ja",
        "back",
        "normal",
    ]));
    assert_eq!(
        output.trim(),
        "https://cards.scryfall.io/normal/back/1/2/1234.jpg"
    );
    let before = fs::read(temp.0.join("set-con.json.gz")).unwrap();
    assert!(
        !run(&[
            "--image-url",
            path(&temp.0),
            "con",
            "404",
            "en",
            "front",
            "normal"
        ])
        .status
        .success()
    );
    assert_eq!(fs::read(temp.0.join("set-con.json.gz")).unwrap(), before);
}

#[test]
fn independent_image_cache_writers_merge_without_losing_printings() {
    use forge_native::printing::image_cache::{ImageCache, ImageEntry};
    let temp = Temp::new("concurrent-images");
    let count = 8;
    let gate = std::sync::Barrier::new(count);
    std::thread::scope(|scope| {
        for i in 0..count {
            let dir = &temp.0;
            let gate = &gate;
            scope.spawn(move || {
                let c = ImageCache::new(dir);
                gate.wait();
                c.merge(
                    "lea",
                    [ImageEntry {
                        collector: i.to_string(),
                        language: "en".into(),
                        front: format!("ab{i}"),
                        back: None,
                    }],
                )
                .unwrap();
            });
        }
    });
    let c = ImageCache::new(&temp.0);
    for i in 0..count {
        assert!(c.available(Some("LEA"), &i.to_string(), "en"));
    }
}

#[test]
fn background_image_sync_retains_completed_pages_when_a_later_request_fails() {
    use forge_native::printing::{image_cache::ImageCache, set_sync::SetSync};
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        time::{Duration, Instant},
    };
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let face = |id: &str| serde_json::json!({"collector_number":"8","lang":"fr","image_uris":{"normal":format!("https://cards.scryfall.io/normal/front/a/b/{id}.jpg")}});
        // The API can repeat a printing on successive pages. Its last record wins within a fetch.
        for (page,(status,body)) in [
            ("200 OK",serde_json::json!({"data":[face("abba")],"has_more":true,"next_page":format!("http://{address}/p2")})),
            ("200 OK",serde_json::json!({"data":[face("abcd")],"has_more":true,"next_page":format!("http://{address}/p3")})),
            ("503 Unavailable",serde_json::json!({})),
        ].into_iter().enumerate() {
            let (mut stream,_)=listener.accept().unwrap();
            let mut input=BufReader::new(&stream);
            let mut line=String::new();
            input.read_line(&mut line).unwrap();
            if page==0 {let query=line.to_ascii_lowercase().replace("%3a",":");assert!(query.contains("lang:en") && query.contains("lang:fr"));}
            loop {line.clear(); if input.read_line(&mut line).unwrap()==0 || line=="\r\n"{break;}}
            let body=body.to_string();
            write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let temp = Temp::new("background-image-sync");
    let service = SetSync::with_endpoint(
        ImageCache::new(&temp.0),
        "fr",
        &format!("http://{address}/"),
    )
    .unwrap();
    assert!(
        service
            .lookup("neo", "8", "fr", "front", "normal")
            .unwrap()
            .is_none()
    );
    let until = Instant::now() + Duration::from_secs(5);
    while !service.cache.available(Some("neo"), "8", "fr") {
        assert!(Instant::now() < until, "background sync did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    let url = service
        .cache
        .cached_url(Some("neo"), Some("8"), "fr", "front", "normal")
        .unwrap();
    assert_eq!(url, "https://cards.scryfall.io/normal/front/a/b/abcd.jpg");
    server.join().unwrap();
}

#[test]
fn ai_deck_review_keeps_registered_combo_pieces_and_reports_each_other_print_once_per_section() {
    let dir = Temp::new("ai-deck-review");
    let deck = dir.0.join("review.dck");
    fs::write(&deck,"[Main]\n4 Reanimate\n4 Exhume\n4 Entomb\n4 Griselbrand\n3 Archon of Cruelty\n4 Faithless Looting\n2 Careful Study\n14 Swamp\n[Sideboard]\n2 Faithless Looting\n1 Mindbreak Trap\n1 Mindbreak Trap\n").unwrap();
    let scan = |flat| {
        let mut args = vec!["--ai-deck-check", path(&deck)];
        if flat {
            args.push("--flat-mc");
        }
        success(run(&args))
    };
    let default = scan(false);
    assert_eq!(
        default
            .lines()
            .filter(|l| l.starts_with("Faithless Looting|"))
            .count(),
        2
    );
    let flat = scan(true);
    assert_eq!(
        flat.lines()
            .filter(|l| l.starts_with("Faithless Looting|"))
            .count(),
        0
    );
    assert_eq!(
        flat.lines()
            .filter(|l| l.starts_with("Mindbreak Trap|"))
            .count(),
        1
    );
    assert!(flat.contains("[Sideboard]"));
}

#[test]
fn registered_key_cards_survive_a_deck_file_round_trip() {
    use forge_native::deck::DeckList;
    let input = "[metadata]\nName=Needle\nKeyCards= Island ; Goblin Bombardment; ;Island\n[Main]\n1 Island\n";
    let deck = DeckList::parse(input, |name| Ok(name.to_owned())).unwrap();
    assert_eq!(deck.key_cards, ["Island", "Goblin Bombardment"]);
    let saved = deck.to_dck(String::as_str);
    assert!(
        saved
            .lines()
            .any(|line| line == "KeyCards=Island;Goblin Bombardment")
    );
    let loaded = DeckList::parse(&saved, |name| Ok(name.to_owned())).unwrap();
    assert_eq!(loaded.key_cards, deck.key_cards);
}
