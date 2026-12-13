use super::print_database as db;
use forge_native::printing::{Preference, Selection};

const HYMN: &str = "Hymn to Tourach";
const ARTS: [&str; 4] = ["38a", "38b", "38c", "38d"];
#[test]
fn testNewMethodGetCardByNameSetAndCollectorNumber() {
    for (name, set, cn, base, foil) in [
        ("Shivan Dragon", "2ED", "175", "Shivan Dragon", false),
        ("Lightning Dragon+", "PUSG", "202", "Lightning Dragon", true),
    ] {
        let p = db().from_set(name, set, None, Some(cn), false).unwrap();
        assert_eq!(
            (
                p.print.name.as_str(),
                p.edition.code.as_str(),
                p.print.collector.as_str(),
                p.foil
            ),
            (base, set, cn, foil)
        );
    }
    for (i, cn) in ARTS.into_iter().enumerate() {
        let p = db().from_set(HYMN, "FEM", None, Some(cn), false).unwrap();
        assert_eq!(
            (
                p.print.name.as_str(),
                p.edition.code.as_str(),
                p.print.collector.as_str(),
                p.print.art
            ),
            (HYMN, "FEM", cn, i + 1)
        );
    }
}
#[test]
fn testNewGetCardFromSet() {
    for foil in [false, true] {
        let p = db()
            .from_set("Shivan Dragon", "2ED", None, None, foil)
            .unwrap();
        assert_eq!(
            (p.print.name.as_str(), p.edition.code.as_str(), p.foil),
            ("Shivan Dragon", "2ED", foil)
        );
    }
}
#[test]
fn testNewGetCardFromSetWithCardNameFoilMarker() {
    assert!(
        db().from_set("Lightning Dragon+", "PUSG", None, None, false)
            .unwrap()
            .foil
    );
}
#[test]
fn testNewGetCardFromSetWithCollectorNumber() {
    for foil in [false, true] {
        let p = db()
            .from_set("Shivan Dragon", "2ED", None, Some("175"), foil)
            .unwrap();
        assert_eq!(
            (p.print.name.as_str(), p.edition.code.as_str(), p.foil),
            ("Shivan Dragon", "2ED", foil)
        );
    }
}
fn hymn_art_pair(cn: Option<&str>) {
    let p = db().from_set(HYMN, "FEM", Some(2), cn, false).unwrap();
    assert_eq!(
        (
            p.print.name.as_str(),
            p.edition.code.as_str(),
            p.print.collector.as_str(),
            p.print.art
        ),
        (HYMN, "FEM", ARTS[1], 2)
    );
    assert!(!p.foil);
    let foil = db().from_set(HYMN, "FEM", Some(2), cn, true).unwrap();
    assert!(foil.foil);
    assert_eq!(p.edition, foil.edition);
    assert_eq!(p.print, foil.print);
}
#[test]
fn testNewGetCardFromSetWithArtIndex() {
    hymn_art_pair(None);
}
#[test]
fn testNewGetCardFromSetWithAllInfo() {
    hymn_art_pair(Some(ARTS[1]));
}
#[test]
fn testGetIslandsFromEditionsWithSpecificArtIndex() {
    for (pref, code) in [
        (Preference::Latest, "SLD"),
        (Preference::OriginalRegular, "PRM"),
    ] {
        let p = db()
            .select(
                "Island",
                Selection {
                    preference: Some(pref),
                    art: Some(12),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            (p.print.name.as_str(), p.edition.code.as_str(), p.print.art),
            ("Island", code, 12)
        );
    }
}
#[test]
fn testMaxArtCountForBasicLand() {
    assert!(db().max_art("Island").unwrap() >= 14);
}

fn art_view() -> forge_native::printing::ArtView<'static> {
    forge_native::printing::ArtView::new(db(), Preference::Latest)
}

#[test]
fn testGetCardByNameWithNull() {
    assert!(art_view().get_card(None).is_none());
}

#[test]
fn testGetCardByNameAndSetWithNullSet() {
    let mut view = art_view();
    let newest = db()
        .prints_of(HYMN)
        .max_by_key(|p| &db().edition_of(p).date)
        .unwrap();
    let selected = view.get_card(Some(HYMN)).unwrap();
    assert_eq!(selected.print.name, HYMN);
    assert_eq!(view.preference, Preference::Latest);
    assert_eq!(selected.edition.code, db().edition_of(newest).code);
    view.preference = Preference::new(false, true, false);
    assert_eq!(view.preference, Preference::OriginalRegular);
    assert_eq!(view.get_card(Some(HYMN)).unwrap().edition.code, "FEM");
    view.preference = Preference::new(true, false, false);
    assert_eq!(view.preference, Preference::Latest);
}

#[test]
fn testGetCardByNameAndSetWitNegativeArtIndex() {
    use forge_native::card_request::{Printing, compose};
    let request = compose(Some(HYMN), Some("FEM"), Printing::Art(-10));
    let paper = art_view().get_card(Some(&request)).unwrap();
    assert_eq!(
        (
            paper.print.name.as_str(),
            paper.edition.code.as_str(),
            paper.print.collector.as_str(),
            paper.print.art
        ),
        (HYMN, "FEM", ARTS[0], 1)
    );
}

#[test]
fn testGetCardByNameAndSetWithWrongORNullCollectorNumber() {
    use forge_native::card_request::{Printing, compose};
    let view = art_view();
    let request = compose(Some(HYMN), Some("FEM"), Printing::Collector(Some("589b")));
    assert_eq!(view.get_card(Some(&request)).unwrap().print.name, HYMN);
    let request = compose(Some(HYMN), Some("FEM"), Printing::Collector(None));
    let first = view.get_card(Some(&request)).unwrap();
    assert_eq!(
        (
            first.print.name.as_str(),
            first.edition.code.as_str(),
            first.print.collector.as_str()
        ),
        (HYMN, "FEM", ARTS[0])
    );
    assert_eq!(view.preference, Preference::Latest);
}

#[test]
fn testGetCardFromSetWithNullValues() {
    let set = db().edition("2ED");
    assert!(db().from_edition(None, set, None, None, false).is_none());
    assert!(
        db().from_edition(Some("Shivan Dragon"), None, None, None, false)
            .is_none()
    );
    for art in [None, Some(-20)] {
        let p = db()
            .from_edition(Some("Shivan Dragon"), set, art, None, false)
            .unwrap();
        assert_eq!(
            (
                p.print.art,
                p.print.name.as_str(),
                p.edition.code.as_str(),
                p.print.collector.as_str()
            ),
            (1, "Shivan Dragon", "2ED", "175")
        );
    }
}

#[test]
fn testCardRequestWithSetCodeAllInLowercase() {
    let view = art_view();
    assert_eq!(view.preference, Preference::Latest);
    let paper = view.get_card(Some("Counterspell|tmp")).unwrap();
    assert_eq!(
        (paper.edition.code.as_str(), paper.print.name.as_str()),
        ("TMP", "Counterspell")
    );
}
#[test]
fn prepareTestCaseForSetPreferredArtTest() {
    let request = forge_native::card_request::compose(
        Some("Counterspell"),
        Some("3ED"),
        forge_native::card_request::Printing::Art(4),
    );
    assert_eq!(
        art_view().get_card(Some(&request)).unwrap().print.name,
        "Counterspell"
    );
}
#[test]
fn setPreferredArtForCard() {
    let mut view = art_view();
    assert!(view.set_preferred_art("Mountain", "3ED", 5));
    assert!(view.set_preferred_art("Mountain", "3ED", 1));
}
#[test]
fn testThatWithCardPreferenceSetAndNoRequestForSpecificEditionAlwaysReturnsPreferredArt() {
    let mut view = art_view();
    let expected = view.get_card(Some("Island|MIR|3")).unwrap();
    assert_eq!(
        (
            expected.print.name.as_str(),
            expected.edition.code.as_str(),
            expected.print.art
        ),
        ("Island", "MIR", 3)
    );
    assert!(view.set_preferred_art("Island", "MIR", 3));
    let explicit = view.get_card(Some("Island|TMP|1")).unwrap();
    assert_eq!(
        (
            explicit.print.name.as_str(),
            explicit.edition.code.as_str(),
            explicit.print.art
        ),
        ("Island", "TMP", 1)
    );
    assert_eq!(view.get_card(Some("Island")), Some(expected));
    let foil = view.get_card(Some("Island+")).unwrap();
    assert_eq!(
        (foil.print, foil.edition, foil.foil),
        (expected.print, expected.edition, true)
    );
}

const COUNTERSPELL_SETS: [&str; 12] = [
    "3ED", "4ED", "ICE", "5ED", "TMP", "S99", "MMQ", "BTD", "BRB", "A25", "MH2", "SLD",
];

fn newest_shivan_edition() -> &'static forge_native::printing::Edition {
    db().prints_of("Shivan Dragon")
        .map(|p| db().edition_of(p))
        .max_by_key(|e| &e.date)
        .unwrap()
}

#[test]
fn testGetAllCardsWithName() {
    let prints: Vec<_> = db().rules_prints("Counterspell").collect();
    assert!(!prints.is_empty());
    assert!(prints.iter().all(|p| p.name == "Counterspell"));
}
#[test]
fn testGetAllCardsThatWerePrintedInSets() {
    let predicate = db().printed_in_sets(&[&newest_shivan_edition().code]);
    let all: Vec<_> = db().prints.iter().filter(|p| predicate(p)).collect();
    assert!(all.iter().any(|p| p.name == "Shivan Dragon"));
}
#[test]
fn testGetAllCardsOfaGivenNameAndPrintedInSets() {
    let predicate = db().printed_in_sets(&COUNTERSPELL_SETS);
    let all: Vec<_> = db()
        .rules_prints("Counterspell")
        .filter(|p| predicate(p))
        .collect();
    assert!(all.len() > 1);
    assert!(all.iter().all(|p| p.name == "Counterspell"));
}
#[test]
fn testGetAllCardsLegalInSets() {
    let code = &newest_shivan_edition().code;
    let predicate = db().legal_in_sets(&[code]);
    let all: Vec<_> = db().prints.iter().filter(|p| predicate(p)).collect();
    assert!(!all.is_empty());
    assert!(all.iter().all(|p| &db().edition_of(p).code == code));
}
#[test]
fn testGetAllCardsOfaGivenNameAndLegalInSets() {
    let predicate = db().legal_in_sets(&COUNTERSPELL_SETS);
    let all: Vec<_> = db()
        .rules_prints("Counterspell")
        .filter(|p| predicate(p))
        .collect();
    assert!(all.len() > 1);
    assert!(all.iter().all(|p| p.name == "Counterspell"
        && COUNTERSPELL_SETS.contains(&db().edition_of(p).code.as_str())));
}

#[test]
fn testGetDualAndDoubleCards() {
    let view = art_view();
    assert_eq!(
        view.get_card(Some("Fire // Ice")).unwrap().print.name,
        "Fire // Ice"
    );
    assert!(
        view.get_card(Some("Afflicted Deserter // Werewolf Ransacker"))
            .is_none()
    );
    for name in ["Afflicted Deserter", "Werewolf Ransacker"] {
        assert_eq!(
            view.get_card(Some(name)).unwrap().print.name,
            "Afflicted Deserter"
        );
    }
}
#[test]
fn testGetCardFromEditionsWrongInputReturnsNull() {
    for pref in Preference::ALL {
        let base = Selection {
            preference: Some(pref),
            ..Default::default()
        };
        for name in [None, Some("ImaginaryMagicCard")] {
            assert!(db().select_filtered(name, base, |_| true).is_none());
        }
        for name in ["Shivan Dragon", HYMN] {
            let out_of_range = db().max_art(name).unwrap() + 1;
            assert!(
                db().select(
                    name,
                    Selection {
                        art: Some(out_of_range),
                        ..base
                    }
                )
                .is_none()
            );
        }
    }
}
#[test]
fn testGetCardFromEditionsWithFilteredPool() {
    assert_eq!(art_view().preference, Preference::Latest);
    let newest = newest_shivan_edition();
    let eligible = db().printed_in_sets(&[&newest.code, "LEA"]);
    for (preference, expected) in [
        (Preference::Latest, newest.code.as_str()),
        (Preference::Original, "LEA"),
    ] {
        let choice = db()
            .select_filtered(
                Some("Shivan Dragon"),
                Selection {
                    preference: Some(preference),
                    ..Default::default()
                },
                &eligible,
            )
            .unwrap();
        assert_eq!(
            (choice.print.name.as_str(), choice.edition.code.as_str()),
            ("Shivan Dragon", expected)
        );
    }
    let unavailable = db().printed_in_sets(&["FEM"]);
    assert!(
        db().select_filtered(Some("Shivan Dragon"), Selection::default(), unavailable)
            .is_none()
    );
}
#[test]
fn testGetCardsFromEditionsReleasedBeforeDateWithFilter() {
    assert_eq!(art_view().preference, Preference::Latest);
    let newest = newest_shivan_edition();
    let eligible = db().legal_in_sets(&[&newest.code, "LEA", "M10"]);
    for (before, preference, expected) in [
        (false, Preference::Latest, newest.code.as_str()),
        (false, Preference::Original, "M10"),
        (true, Preference::Latest, "LEA"),
        (true, Preference::Original, "LEA"),
    ] {
        let cutoff = "2007-07-13";
        let selection = Selection {
            preference: Some(preference),
            before: before.then_some(cutoff),
            after: (!before).then_some(cutoff),
            ..Default::default()
        };
        let p = db()
            .select_filtered(Some("Shivan Dragon"), selection, &eligible)
            .unwrap();
        assert_eq!(
            (p.print.name.as_str(), p.edition.code.as_str()),
            ("Shivan Dragon", expected)
        );
    }
}
#[test]
fn testNullAndBoundaryDateValuesForGetCardFromEditionsWithDateRestrictions() {
    assert_eq!(art_view().preference, Preference::Latest);
    let newest = newest_shivan_edition();
    for s in [
        Selection {
            before: None,
            ..Default::default()
        },
        Selection {
            after: None,
            ..Default::default()
        },
    ] {
        let p = db().select("Shivan Dragon", s).unwrap();
        assert_eq!(
            (p.print.name.as_str(), &p.edition.code),
            ("Shivan Dragon", &newest.code)
        );
    }
    assert!(
        db().select(
            "Shivan Dragon",
            Selection {
                before: Some("1993-08-05"),
                ..Default::default()
            }
        )
        .is_none()
    );
    assert!(
        db().select(
            "Shivan Dragon",
            Selection {
                after: Some(&newest.date),
                ..Default::default()
            }
        )
        .is_none()
    );
    let now = humantime::format_rfc3339(std::time::SystemTime::now()).to_string();
    let date = &now[..10];
    if date > newest.date.as_str() {
        assert!(
            db().select(
                "Shivan Dragon",
                Selection {
                    after: Some(date),
                    ..Default::default()
                }
            )
            .is_none()
        );
    }
}

use Preference::{Latest, LatestRegular, Original, OriginalRegular};
use forge_native::printing::{ArtView, Paper};

// Independent edition scan used by the original fixture to track newly released sets.
fn newest_set(name: &str) -> &'static str {
    db().rules_prints(name)
        .map(|p| db().edition_of(p))
        .max_by_key(|e| &e.date)
        .unwrap()
        .code
        .as_str()
}

// The old database compared printed names and editions directly and rejected an absent printing.
fn legacy_set(name: &str, set: &str, art: usize) -> Option<Paper<'static>> {
    let base = name.trim_end_matches('+');
    let p = db().prints.iter().find(|p| {
        p.name.eq_ignore_ascii_case(base)
            && db().edition_of(p).code.eq_ignore_ascii_case(set)
            && p.art == art
    })?;
    Some(Paper {
        print: p,
        edition: db().edition_of(p),
        foil: name.ends_with('+'),
    })
}

fn assert_paper(p: Paper, request_name: &str, set: &str, art: usize) {
    assert_eq!(
        (&*p.print.name, &*p.edition.code, p.print.art, p.foil),
        (
            request_name.trim_end_matches('+'),
            set,
            art,
            request_name.ends_with('+')
        )
    );
}

#[test]
fn testGetCardByName() {
    for name in ["Shivan Dragon", "Lightning Dragon+"] {
        let p = art_view().get_card(Some(name)).unwrap();
        assert_eq!(p.print.name, name.trim_end_matches('+'));
        assert_eq!(p.foil, name.ends_with('+'));
        assert_eq!(legacy_set(name, &p.edition.code, p.print.art), Some(p));
    }
}

#[test]
fn testGetCardByNameAndSet() {
    for (name, set, collector) in [
        ("Shivan Dragon", "2ED", "175"),
        ("Lightning Dragon+", "PUSG", "202"),
    ] {
        let p = art_view().get_card(Some(&format!("{name}|{set}"))).unwrap();
        assert_paper(p, name, set, 1);
        assert_eq!(p.print.collector, collector);
        assert_eq!(legacy_set(name, set, 1), Some(p));
    }
}

#[test]
fn testGetCardByNameSetAndArtIndex() {
    for (index, collector) in ARTS.iter().enumerate() {
        let art = index + 1;
        let p = art_view()
            .get_card(Some(&format!("{HYMN}|FEM|{art}")))
            .unwrap();
        assert_paper(p, HYMN, "FEM", art);
        assert_eq!(&p.print.collector, collector);
        assert_eq!(legacy_set(HYMN, "FEM", art), Some(p));
    }
}

#[test]
fn testNullIsReturnedWithWrongInfo() {
    assert!(legacy_set("Shivan Dragon", "M11", 1).is_none());
    assert!(
        db().from_set("Shivan Dragon", "M11", None, None, false)
            .is_none()
    );
    assert!(legacy_set("Shivan Dragon", "2ED", 3).is_none());
    for request in [
        "Shivan Dragon|M11",
        "Shivan Dragon|2ED|3",
        "Shivan Dragon|2ED|[wrongCN]",
    ] {
        assert_eq!(
            art_view().get_card(Some(request)).unwrap().print.name,
            "Shivan Dragon"
        );
    }
}

#[test]
fn testGetCardFromWrongEditionOrNonExistingEditionReturnsNullResult() {
    for set in ["LEA", "9TH"] {
        assert!(legacy_set("Blinding Angel", set, 1).is_none());
        assert_eq!(
            art_view()
                .get_card(Some(&format!("Blinding Angel|{set}")))
                .unwrap()
                .print
                .name,
            "Blinding Angel"
        );
    }
}

fn verify_name_case(input: &str, canonical: &str, set: &str) {
    let p = art_view().get_card(Some(input)).unwrap();
    assert_paper(p, canonical, set, 1);
    assert_eq!(legacy_set(canonical, set, 1), Some(p));
}
#[test]
fn testUpdatedCardDBAPICardNameWithWrongCaseWillStillReturnTheCorrectCard() {
    verify_name_case("AEther baRRIER|NMS", "Aether Barrier", "NMS");
}
#[test]
fn testWrongCaseInEditionSetCodeReturnsNull() {
    verify_name_case("Aether Barrier|nmS", "Aether Barrier", "NMS");
}
#[test]
fn testGetCardWithDashInNameAndWrongCaseToo() {
    verify_name_case("Ainok Bond-kin|KTK", "Ainok Bond-Kin", "KTK");
}
#[test]
fn testRetrievingBorrowing100_000ArrowsCard() {
    let name = "Borrowing 100,000 Arrows";
    let p = art_view().get_card(Some(name)).unwrap();
    assert_paper(p, name, newest_set(name), 1);
    assert_eq!(legacy_set(name, newest_set(name), 1), Some(p));
}

#[test]
fn testGetCardFromUnknownSet() {
    let name = "Unknown Card Name CardDbCardMockTestCase";
    let mut catalog = forge_native::printing::PrintDb::installed(super::card_database()).unwrap();
    let id = catalog.prints.len();
    catalog.add_unassigned(name.into(), false);
    assert_eq!(catalog.prints[id].name, name);
    assert_eq!(
        catalog.prints_of(name).collect::<Vec<_>>(),
        [&catalog.prints[id]]
    );
    let view = ArtView::new(&catalog, Latest);
    assert_paper(view.get_card(Some(name)).unwrap(), name, "???", 1);
}

#[test]
fn testGetMaxArtIndex() {
    assert_eq!(db().max_art_index(Some(HYMN)), Some(4));
    assert_eq!(db().max_art_index(Some("ImaginaryMagicCard")), None);
    assert_eq!(db().max_art_index(None), None);
    let mut counts = std::collections::HashMap::new();
    for p in db().prints.iter().filter(|p| p.name == HYMN) {
        *counts.entry(&db().edition_of(p).code).or_insert(0) += 1;
    }
    assert_eq!(db().max_art(HYMN), counts.values().max().copied());
}
#[test]
fn testGetArtCount() {
    for (name, set, count) in [
        (HYMN, "FEM", 4),
        ("Lightning Dragon", "PUSG", 1),
        ("Shivan Dragon", "PUSG", 0),
    ] {
        assert_eq!(db().art_count(Some(name), Some(set), None), count);
    }
    let legacy = db()
        .prints
        .iter()
        .filter(|p| p.name == HYMN && db().edition_of(p).code == "FEM")
        .count();
    assert_eq!(db().art_count(Some(HYMN), Some("FEM"), None), legacy);
}

#[test]
fn testSetCardArtPreference() {
    let mut view = art_view();
    for p in [Latest, LatestRegular, Original, OriginalRegular] {
        view.preference = Preference::new(p.latest(), p.regular(), false);
        assert_eq!(view.preference, p);
    }
    for (text, expected) in [
        ("LatestCoreExp", LatestRegular),
        ("Earliest", Original),
        ("EarliestCoreExp", OriginalRegular),
        ("Latest", Latest),
        ("Random", Latest),
        ("Earliest Editions", Original),
        (
            "Earliest Editions (Core Expansions Reprint)",
            OriginalRegular,
        ),
        ("Old Card Frame", Latest),
        ("Latest Editions", Latest),
        ("Latest Editions (Core Expansions Reprint)", LatestRegular),
        ("Latest (All Editions)", Latest),
        ("LATEST_ART_ALL_EDITIONS", Latest),
        ("ORIGINAL_ART_ALL_EDITIONS", Original),
        ("LATEST_ART_CORE_EXPANSIONS_REPRINT_ONLY", LatestRegular),
        ("ORIGINAL_ART_CORE_EXPANSIONS_REPRINT_ONLY", OriginalRegular),
        ("Non existing option", Latest),
    ] {
        view.preference = Preference::from_setting(text);
        assert_eq!(view.preference, expected, "{text}");
    }
}
#[test]
fn testSnowCoveredBasicLandsWithCartArtPreference() {
    let mut view = art_view();
    for (regular, code) in [(false, "MB2"), (true, "KHM")] {
        view.preference = Preference::new(true, regular, false);
        let expected = if regular { LatestRegular } else { Latest };
        assert_eq!(view.preference, expected);
        let card = view.get_card(Some("Snow-Covered Island")).unwrap();
        assert_eq!(
            (&*card.print.name, &*card.edition.code),
            ("Snow-Covered Island", code)
        );
    }
    view.preference = Preference::new(true, false, false);
    assert_eq!(view.preference, Latest);
}

#[test]
fn testGetCardFromEditionsUsingDefaultCardArtPreference() {
    let mut view = art_view();
    assert_eq!(view.preference, Latest);
    let name = "Shivan Dragon";
    assert_eq!(
        view.from_editions(name, Selection::default())
            .unwrap()
            .edition
            .code,
        newest_set(name)
    );
    view.preference = Preference::new(false, false, false);
    assert_eq!(view.preference, Original);
    assert_eq!(
        view.from_editions(name, Selection::default())
            .unwrap()
            .edition
            .code,
        "LEA"
    );
    view.preference = Preference::new(true, false, false);
    assert_eq!(view.preference, Latest);
}

const CARDS: [&str; 3] = ["Shivan Dragon", "Lightning Dragon+", HYMN];
const BEFORE: [&str; 3] = ["2008-10-01", "2008-10-01", "2015-01-01"];
const AFTER: [&str; 3] = ["2007-07-13", "2007-07-13", "1998-11-01"];
fn newest_editions() -> [&'static str; 3] {
    [newest_set(CARDS[0]), "VMA", newest_set(HYMN)]
}
fn expect_edition(name: &str, set: &str, s: Selection) -> Paper<'static> {
    let p = db().select(name, s).unwrap();
    assert_paper(p, name, set, s.art.unwrap_or(1));
    p
}
#[test]
fn testGetCardFromEditionsWithCardNameAndCardArtPreference() {
    for (pref, sets) in [
        (Latest, newest_editions()),
        (LatestRegular, ["FDN", "USG", "PLST"]),
        (Original, ["LEA", "USG", "FEM"]),
        (OriginalRegular, ["LEA", "USG", "FEM"]),
    ] {
        let s = Selection {
            preference: Some(pref),
            ..Default::default()
        };
        for (name, set) in CARDS.into_iter().zip(sets) {
            expect_edition(name, set, s);
        }
        expect_edition("Lightning Dragon", sets[1], s);
    }
}
#[test]
fn testGetCardFromEditionsWithCardNameAndFramePreferenceWithArtIndex() {
    for (pref, hymn, lightning) in [
        (Latest, newest_set(HYMN), "VMA"),
        (LatestRegular, "PLST", "USG"),
        (Original, "FEM", "USG"),
        (OriginalRegular, "FEM", "USG"),
    ] {
        let s = Selection {
            preference: Some(pref),
            art: Some(1),
            ..Default::default()
        };
        expect_edition("Lightning Dragon+", lightning, s);
        expect_edition(HYMN, hymn, s);
        if !pref.latest() {
            for (i, number) in ARTS.into_iter().enumerate() {
                assert_eq!(
                    expect_edition(
                        HYMN,
                        hymn,
                        Selection {
                            art: Some(i + 1),
                            ..s
                        }
                    )
                    .print
                    .collector,
                    number
                );
            }
        }
    }
}
#[test]
fn testGetCardFromEditionsWithCardNameAndCardArtPreferenceReleasedBeforeDate() {
    for (pref, sets) in before_sets() {
        for (i, name) in CARDS.into_iter().enumerate() {
            expect_edition(
                name,
                sets[i],
                Selection {
                    preference: Some(pref),
                    before: Some(BEFORE[i]),
                    ..Default::default()
                },
            );
        }
    }
}
#[test]
fn testGetCardFromEditionsWithCardNameAndCardArtPreferenceReleasedAfterDate() {
    for (pref, sets) in after_sets() {
        for (i, name) in CARDS.into_iter().enumerate() {
            expect_edition(
                name,
                sets[i],
                Selection {
                    preference: Some(pref),
                    after: Some(AFTER[i]),
                    ..Default::default()
                },
            );
        }
    }
}

// LegacyCardDb scans the card's printings chronologically and discards disallowed sets.
// The headless upstream fixture has no cached images, so the first eligible art wins.
fn legacy_edition(
    name: &str,
    pref: Preference,
    before: Option<&str>,
    art: usize,
) -> Option<Paper<'static>> {
    let base = name.trim_end_matches('+');
    let p = db()
        .prints
        .iter()
        .filter(|p| {
            let e = db().edition_of(p);
            p.name == base
                && p.art == art
                && (!pref.regular() || e.regular())
                && before.is_none_or(|date| e.date.as_str() < date)
        })
        .min_by(|a, b| {
            let a = db().edition_of(a);
            let b = db().edition_of(b);
            let order = (&a.date, &a.name).cmp(&(&b.date, &b.name));
            if pref.latest() {
                order.reverse()
            } else {
                order
            }
        })?;
    Some(Paper {
        print: p,
        edition: db().edition_of(p),
        foil: name.ends_with('+'),
    })
}

#[test]
fn testGetCardFromEditionsWithCardNameAndCardArtPreferenceComparedWithLegacy() {
    for preference in [Latest, LatestRegular, Original, OriginalRegular] {
        for name in ["Shivan Dragon", "Lightning Dragon", HYMN] {
            let result = db()
                .select(
                    name,
                    Selection {
                        preference: Some(preference),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(Some(result), legacy_edition(name, preference, None, 1));
        }
    }
}

fn before_sets() -> [(Preference, [&'static str; 3]); 4] {
    [
        (Latest, ["DRB", "MBP", "VMA"]),
        (LatestRegular, ["10E", "USG", "FEM"]),
        (Original, ["LEA", "USG", "FEM"]),
        (OriginalRegular, ["LEA", "USG", "FEM"]),
    ]
}

fn after_sets() -> [(Preference, [&'static str; 3]); 4] {
    [
        (Latest, newest_editions()),
        (LatestRegular, ["FDN", "VMA", "PLST"]),
        (Original, ["DRB", "VMA", "PRM"]),
        (OriginalRegular, ["M10", "VMA", "EMA"]),
    ]
}

fn compare_before_with_legacy(explicit_art: bool) {
    let mut view = art_view();
    assert_eq!(view.preference, Latest);
    for (pref, sets) in before_sets() {
        for (i, name) in ["Shivan Dragon", "Lightning Dragon", HYMN]
            .into_iter()
            .enumerate()
        {
            let selection = Selection {
                preference: Some(pref),
                before: Some(BEFORE[i]),
                art: explicit_art.then_some(1),
                ..Default::default()
            };
            let p = expect_edition(name, sets[i], selection);
            assert_eq!(Some(p), legacy_edition(name, pref, selection.before, 1));
        }
        if explicit_art && !pref.latest() {
            for (i, number) in ARTS.into_iter().enumerate() {
                let selection = Selection {
                    preference: Some(pref),
                    art: Some(i + 1),
                    before: Some(BEFORE[2]),
                    ..Default::default()
                };
                let p = expect_edition(HYMN, "FEM", selection);
                assert_eq!(&p.print.collector, number);
                assert_eq!(Some(p), legacy_edition(HYMN, pref, selection.before, i + 1));
                if pref == OriginalRegular {
                    view.preference = pref;
                    assert_eq!(
                        view.from_editions(
                            HYMN,
                            Selection {
                                preference: None,
                                ..selection
                            }
                        ),
                        Some(p)
                    );
                }
            }
        }
    }
    view.preference = Latest;
    assert_eq!(view.preference, Latest);
}
#[test]
fn testGetCardFromEditionsWithCardNameAndCardArtPreferenceReleasedBeforeDateComparedWithLegacy() {
    compare_before_with_legacy(false);
}
#[test]
fn testGetCardFromEditionsWithCardNameAndCardArtPreferenceReleasedBeforeDateComparedWithLegacyAlsoIncludingArtIndex()
 {
    compare_before_with_legacy(true);
}

fn check_after_art(view: &ArtView, pref: Preference, sets: [&str; 3], use_default: bool) {
    for (i, name) in CARDS.into_iter().enumerate() {
        let selection = Selection {
            preference: (!use_default).then_some(pref),
            after: Some(AFTER[i]),
            art: (!use_default).then_some(1),
            ..Default::default()
        };
        assert_paper(
            view.from_editions(name, selection).unwrap(),
            name,
            sets[i],
            1,
        );
    }
    if !pref.latest() {
        for (i, number) in ARTS.into_iter().enumerate() {
            let selection = Selection {
                preference: (!use_default).then_some(pref),
                after: Some("1993-08-05"),
                art: Some(i + 1),
                ..Default::default()
            };
            let p = view.from_editions(HYMN, selection).unwrap();
            assert_paper(p, HYMN, "FEM", i + 1);
            assert_eq!(p.print.collector, number);
        }
    }
}
#[test]
fn testGetCardFromEditionsWithCardNameAndCardArtPreferenceReleasedAfterDateAlsoIncludingArtIndex() {
    for (pref, sets) in after_sets() {
        check_after_art(&art_view(), pref, sets, false);
    }
}
#[test]
fn testGetCardFromEditionsAfterReleaseDateUsingDefaultCardArtPreference() {
    let mut view = art_view();
    assert_eq!(view.preference, Latest);
    for (pref, sets) in after_sets().into_iter().filter(|(p, _)| !p.latest()) {
        view.preference = Preference::new(false, pref.regular(), false);
        assert_eq!(view.preference, pref);
        check_after_art(&view, pref, sets, true);
    }
    view.preference = Preference::new(true, false, false);
    assert_eq!(view.preference, Latest);
}
#[test]
fn testCounterSpellManyEditionsAlsoWithDateRestrictionsAndCardArtPreferences() {
    let name = "Counterspell";
    let mut view = art_view();
    for set in [
        "3ED", "4ED", "ICE", "5ED", "TMP", "S99", "MMQ", "BTD", "BRB", "A25", "MH2", "SLD",
    ] {
        let p = view.get_card(Some(&format!("{name}|{set}"))).unwrap();
        assert_eq!((&*p.print.name, &*p.edition.code), (name, set));
    }
    for (pref, before, after, set) in [
        (Latest, Some("2018-03-15"), None, "MP2"),
        (Latest, Some("2016-06-10"), None, "TPR"),
        (LatestRegular, Some("2018-03-15"), None, "EMA"),
        (LatestRegular, Some("2016-06-10"), None, "7ED"),
        (Original, None, Some("2016-06-10"), "MP2"),
        (Original, None, Some("1999-11-12"), "G00"),
        (OriginalRegular, None, Some("2016-06-10"), "A25"),
        (OriginalRegular, None, Some("1999-11-12"), "7ED"),
    ] {
        view.preference = pref;
        for preference in [Some(pref), None] {
            let p = view
                .from_editions(
                    name,
                    Selection {
                        preference,
                        before,
                        after,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_paper(p, name, set, 1);
        }
    }
    view.preference = Latest;
    assert_eq!(view.preference, Latest);
}
#[test]
fn testThatCardRequestPassedInHaveNoSideEffectAndThatAreCorrectlyProcessed() {
    use forge_native::card_request::{Printing, compose};
    let request = compose(Some(HYMN), Some("FEM"), Printing::Art(3));
    let view = art_view();
    assert_paper(view.get_card(Some(&request)).unwrap(), HYMN, "FEM", 3);
    let latest = newest_set(HYMN);
    for (name, set, art) in [
        (HYMN, "FEM", 3),
        (&*request, "FEM", 3),
        (&*request, "FEM", 2),
        (&*request, latest, 1),
    ] {
        let specific = compose(Some(name), Some(set), Printing::Art(art));
        assert_paper(
            view.get_card(Some(&specific)).unwrap(),
            HYMN,
            set,
            art as usize,
        );
        assert_paper(
            db().from_set(name, set, Some(art as usize), None, false)
                .unwrap(),
            HYMN,
            set,
            art as usize,
        );
    }
    for (name, pref, art, set, expected_art) in [
        (HYMN, Original, None, "FEM", 1),
        (&*request, Original, None, "FEM", 3),
        (&*request, Latest, None, "FEM", 3),
        (&*request, LatestRegular, Some(2), "FEM", 2),
        (&*request, LatestRegular, Some(1), "FEM", 3),
        (HYMN, LatestRegular, None, "PLST", 1),
        (HYMN, Latest, Some(3), "FEM", 3),
    ] {
        let paper = view
            .from_editions(
                name,
                Selection {
                    preference: Some(pref),
                    art,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_paper(paper, HYMN, set, expected_art);
    }
    assert_eq!(request, "Hymn to Tourach|FEM|3");
}
#[test]
fn testCardsAlwaysReturnedEvenIfCardArtPreferenceIsTooStrictAlsoComparedWithLegacyDb() {
    let mut view = art_view();
    assert_eq!(view.preference, Latest);
    for (pref, sets) in [
        (Latest, ["ME4", "GNT", "CMM", "MKC"]),
        (LatestRegular, ["MRD", "GNT", "PLST", "MKC"]),
        (Original, ["ATQ", "PZ2", "PZ2", "C16"]),
        (OriginalRegular, ["ATQ", "PZ2", "PLST", "C16"]),
    ] {
        view.preference = Preference::new(pref.latest(), pref.regular(), false);
        assert_eq!(view.preference, pref);
        for (name, set) in ["Atog", "Militant Angel", "Loyal Unicorn", "Selfless Squire"]
            .into_iter()
            .zip(sets)
        {
            let p = view.get_card(Some(name)).unwrap();
            assert_paper(p, name, set, 1);
            if let Some(legacy) = legacy_edition(name, pref, None, 1) {
                assert_eq!(legacy, p);
            }
        }
    }
    view.preference = Latest;
    assert_eq!(view.preference, Latest);
}
