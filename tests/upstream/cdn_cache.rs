use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use forge_native::printing::image_cache::{ImageCache, ImageEntry, cdn_url};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
pub(super) const EN: &str = "aaaaaaaa-bbbb-cccc-dddd-000000000001";
pub(super) const JA: &str = "aaaaaaaa-bbbb-cccc-dddd-000000000002";
pub(super) const FRONT: &str = "aaaaaaaa-bbbb-cccc-dddd-000000000003";
pub(super) const BACK: &str = "aaaaaaaa-bbbb-cccc-dddd-000000000004";

pub(super) struct Fixture {
    pub dir: PathBuf,
    pub cache: ImageCache,
}
impl Fixture {
    pub fn empty() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "forge-img-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self {
            cache: ImageCache::new(&dir),
            dir,
        }
    }
    pub fn seeded() -> Self {
        let f = Self::empty();
        f.seed(
            "tst",
            serde_json::json!({"1":{"en":EN,"ja":JA},"2":{"en":EN}}),
        );
        f.seed(
            "dfc",
            serde_json::json!({"1":{"en":[FRONT,BACK]},"2":{"en":[FRONT,FRONT]}}),
        );
        f
    }
    pub fn seed(&self, set: &str, value: serde_json::Value) {
        let mut gz = GzEncoder::new(
            File::create(self.dir.join(format!("{set}.json.gz"))).unwrap(),
            Compression::fast(),
        );
        gz.write_all(value.to_string().as_bytes()).unwrap();
        gz.finish().unwrap();
    }
    pub fn raw(&self, set: &str) -> String {
        let mut raw = String::new();
        GzDecoder::new(File::open(self.dir.join(format!("{set}.json.gz"))).unwrap())
            .read_to_string(&mut raw)
            .unwrap();
        raw
    }
    pub fn url(&self, set: &str, cn: &str, lang: &str, side: &str, size: &str) -> Option<String> {
        self.cache
            .url(Some(set), Some(cn), lang, side, size)
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn cdnUrl_matchesScryfallFormula() {
    let id = "4e7a547f-d1b0-4f4e-9a99-3c44fc89c048";
    for (side, size) in [("front", "normal"), ("back", "art_crop")] {
        assert_eq!(
            cdn_url(id, side, size),
            Some(format!(
                "https://cards.scryfall.io/{size}/{side}/4/e/{id}.jpg"
            ))
        );
    }
}

fn check(set: &str, cn: &str, lang: &str, side: &str, size: &str, uuid: &str) {
    assert_eq!(
        Fixture::seeded().url(set, cn, lang, side, size),
        cdn_url(uuid, side, size)
    );
}
#[test]
fn englishFront_returnsCorrectCdnUrl() {
    check("tst", "1", "en", "front", "normal", EN);
}
#[test]
fn artCropSize_reflectedInUrl() {
    check("tst", "1", "en", "front", "art_crop", EN);
}
#[test]
fn japaneseLang_returnsJaUuid() {
    check("tst", "1", "ja", "front", "normal", JA);
}
#[test]
fn unknownLang_fallsBackToEnglish() {
    check("tst", "1", "zz", "front", "normal", EN);
}
#[test]
fn cardWithOnlyEn_jaRequestFallsBack() {
    check("tst", "2", "ja", "front", "normal", EN);
}
#[test]
fn dfcDistinctFaces_frontUuid() {
    check("dfc", "1", "en", "front", "normal", FRONT);
}
#[test]
fn dfcDistinctFaces_backUuid() {
    check("dfc", "1", "en", "back", "normal", BACK);
}
#[test]
fn dfcSameUuid_backRequestStillUsesSharedUuid() {
    check("dfc", "2", "en", "back", "normal", FRONT);
}
#[test]
fn dfcEmptyFaceString_treatedAsFront() {
    let f = Fixture::seeded();
    assert_eq!(
        f.url("dfc", "1", "en", "", "normal"),
        f.url("dfc", "1", "en", "front", "normal")
    );
}
#[test]
fn uppercaseSetCode_lowercasedBeforeLookup() {
    check("TST", "1", "en", "front", "normal", EN);
}
#[test]
fn nullScryfallCode_returnsNull() {
    assert_eq!(
        Fixture::seeded()
            .cache
            .url(None, Some("1"), "en", "front", "normal")
            .unwrap(),
        None
    );
}
#[test]
fn nullCollectorNumber_returnsNull() {
    assert_eq!(
        Fixture::seeded()
            .cache
            .url(Some("tst"), None, "en", "front", "normal")
            .unwrap(),
        None
    );
}
#[test]
fn absentSet_returnsNull() {
    assert_eq!(
        Fixture::seeded().url("xyz", "1", "en", "front", "normal"),
        None
    );
}
#[test]
fn absentSetCachedAsMissing_secondCallAlsoNull() {
    let f = Fixture::seeded();
    assert_eq!(f.url("xyz", "1", "en", "front", "normal"), None);
    let mut syncs = 0;
    f.cache
        .sync_pending(|_| {
            syncs += 1;
            Ok(vec![])
        })
        .unwrap();
    assert_eq!(f.url("xyz", "99", "en", "front", "normal"), None);
    f.cache
        .sync_pending(|_| {
            syncs += 1;
            Ok(vec![])
        })
        .unwrap();
    assert_eq!(syncs, 1);
}
#[test]
fn unknownCollectorNumber_returnsNull() {
    assert_eq!(
        Fixture::seeded().url("tst", "9999", "en", "front", "normal"),
        None
    );
}
#[test]
fn missingEntry_isPersistedAsTimestampedMiss() {
    let f = Fixture::seeded();
    assert_eq!(f.url("tst", "9999", "en", "front", "normal"), None);
    let raw: serde_json::Value = serde_json::from_str(&f.raw("tst")).unwrap();
    humantime::parse_rfc3339(raw["9999"]["en"]["miss"].as_str().unwrap()).unwrap();
    assert_eq!(
        f.url("tst", "1", "en", "front", "normal"),
        cdn_url(EN, "front", "normal")
    );
}
#[test]
fn freshMiss_stillReturnsNullOnRepeatLookup() {
    let f = Fixture::seeded();
    for _ in 0..2 {
        assert_eq!(f.url("tst", "9999", "en", "front", "normal"), None);
    }
    f.cache
        .sync_pending(|_| panic!("fresh miss should not be retried"))
        .unwrap();
}
#[test]
fn recordedMiss_upgradesToRealEntryOnceMerged() {
    let f = Fixture::seeded();
    assert_eq!(f.url("tst", "7", "en", "front", "normal"), None);
    f.cache
        .merge(
            "tst",
            [ImageEntry {
                collector: "7".into(),
                language: "en".into(),
                front: EN.into(),
                back: None,
            }],
        )
        .unwrap();
    assert_eq!(
        f.url("tst", "7", "en", "front", "normal"),
        cdn_url(EN, "front", "normal")
    );
}
