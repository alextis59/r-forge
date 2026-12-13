use super::{card_database, print_database};
use forge_native::recognizer::{
    self, CardToken, Format, Format::*, Recognizer, Section, Status, Token,
};
enum Capture<'a> {
    Exact(&'a str),
    Absent,
    Present,
}
use Capture::*;
fn check(format: Format, line: &str, expected: &[(&str, Capture<'_>)]) {
    let c = format
        .pattern()
        .captures(line)
        .unwrap_or_else(|| panic!("{format:?}: {line:?}"));
    for (key, want) in expected {
        let v = c.name(key).map(|m| m.as_str());
        match want {
            Exact(s) => assert_eq!(v, Some(*s), "{format:?}: {line:?} / {key}"),
            Absent => assert!(v.is_none(), "{line:?} / {key}"),
            Present => assert!(v.is_some(), "{line:?} / {key}"),
        }
    }
}
fn reject(format: Format, line: &str) {
    assert!(!format.pattern().is_match(line), "{format:?}: {line:?}");
}
#[test]
fn testValidMatchCardSetLine() {
    check(
        CardSet,
        "1 Power Sink TMP",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink TMP",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink tmp",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("tmp")),
        ],
    );
    check(
        CardSet,
        "10 Power Sink TMP",
        &[
            ("count", Exact("10")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "12x Power Sink TMP",
        &[
            ("count", Exact("12")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink|TMP",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink (TMP)",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink ")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink|TMP",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink [TMP]",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink ")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink|TMP",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink {TMP}",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink ")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink (TMP",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink ")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink(TMP)",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink|TMP",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink [TMP)",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink ")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "Power Sink TMP]",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
}

#[test]
fn testInvalidMatchCardSetLine() {
    check(
        CardSet,
        "Power Sink ",
        &[
            ("count", Absent),
            ("cardname", Exact("Power")),
            ("setcode", Present),
            ("setcode", Exact("Sink")),
        ],
    );
    check(
        CardSet,
        "22 Power Sink",
        &[
            ("count", Exact("22")),
            ("cardname", Exact("Power")),
            ("setcode", Present),
            ("setcode", Exact("Sink")),
        ],
    );
}

#[test]
fn testValidMatchSetCardLine() {
    check(
        SetCard,
        "1 TMP Power Sink",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        SetCard,
        "TMP Power Sink",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        SetCard,
        "tmp Power Sink",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("tmp")),
        ],
    );
    check(
        SetCard,
        "10 TMP Power Sink",
        &[
            ("count", Exact("10")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        SetCard,
        "12x TMP Power Sink",
        &[
            ("count", Exact("12")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        SetCard,
        "TMP|Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "(TMP)Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "[TMP]Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "{TMP}Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "TMP    Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "(TMP|Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "(TMP]Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "TMP]Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "TMP]    Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
    check(
        SetCard,
        "(TMP Power Sink",
        &[("cardname", Exact("Power Sink")), ("setcode", Exact("TMP"))],
    );
}

#[test]
fn testInvalidMatchSetCardLine() {
    check(
        SetCard,
        "Power Sink",
        &[
            ("count", Absent),
            ("cardname", Exact("Sink")),
            ("setcode", Present),
            ("setcode", Exact("Power")),
        ],
    );
    check(
        SetCard,
        "22 Power Sink",
        &[
            ("count", Exact("22")),
            ("cardname", Exact("Sink")),
            ("setcode", Present),
            ("setcode", Exact("Power")),
        ],
    );
}

#[test]
fn testMatchFullCardSetRequest() {
    check(
        CardSetCollector,
        "1 Power Sink TMP 78",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        CardSetCollector,
        "1 Power Sink|TMP 78",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        CardSetCollector,
        "1 Power Sink (TMP) 78",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Power Sink ")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        CardSetCollector,
        "Power Sink (TMP) 78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink ")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        CardSetCollector,
        "Power Sink (TMP)|78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink ")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        CardSetCollector,
        "Power Sink|TMP|78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
}

#[test]
fn testInvalidMatchFullCardSetRequest() {
    check(
        CardSetCollector,
        "1 Power Sink TMP",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Power")),
            ("setcode", Exact("Sink")),
            ("collnr", Exact("TMP")),
        ],
    );
    reject(CardSetCollector, "1 TMP Power Sink");
}

#[test]
fn testMatchFullSetCardRequest() {
    check(
        SetCardCollector,
        "1 TMP Power Sink 78",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "4x TMP Power Sink 78",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "TMP Power Sink 78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "(TMP) Power Sink 78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "TMP|Power Sink 78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "[TMP] Power Sink 78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "TMP| Power Sink 78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "tmp Power Sink 78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("tmp")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "(TMP} Power Sink 78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "(TMP} Power Sink|78",
        &[
            ("count", Absent),
            ("cardname", Exact("Power Sink")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
}

#[test]
fn testInvalidMatchFullSetCardRequest() {
    check(
        SetCardCollector,
        "1 Power Sink TMP",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Sink")),
            ("setcode", Exact("Power")),
            ("collnr", Exact("TMP")),
        ],
    );
    reject(SetCardCollector, "1 TMP Power Sink");
}

#[test]
fn testMatchCardOnlyRequest() {
    check(
        Card,
        "4x Power Sink",
        &[("cardname", Exact("Power Sink")), ("count", Exact("4"))],
    );
    check(
        Card,
        "Power Sink",
        &[("cardname", Exact("Power Sink")), ("count", Absent)],
    );
    reject(Card, "");
    check(
        Card,
        "TMP",
        &[("cardname", Exact("TMP")), ("count", Absent)],
    );
    check(Card, "78", &[("cardname", Exact("78")), ("count", Absent)]);
}

#[test]
fn testMatchFoilCardRequest() {
    check(
        CardSetCollector,
        "4x Power Sink+ (TMP) 78",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Power Sink+ ")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCardCollector,
        "4x (TMP) Power Sink+ 78",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Power Sink+")),
            ("setcode", Exact("TMP")),
            ("collnr", Exact("78")),
        ],
    );
    check(
        SetCard,
        "4x (TMP) Power Sink+",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Power Sink+")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        CardSet,
        "4x Power Sink+ (TMP)",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Power Sink+ ")),
            ("setcode", Exact("TMP")),
        ],
    );
    check(
        Card,
        "4x Power Sink+",
        &[("count", Exact("4")), ("cardname", Exact("Power Sink+"))],
    );
}

#[test]
fn testMatchFoilCardRequestMTGGoldfishFormat() {
    reject(CardSetCollector, "4 Aspect of Hydra [BNG] (F)");
    check(
        CardSetCollector,
        "4 Aspect of Hydra [BNG] 117 (F)",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Aspect of Hydra ")),
            ("setcode", Exact("BNG")),
            ("collnr", Exact("117")),
            ("foil", Present),
        ],
    );
    reject(SetCardCollector, "4 [BNG] Aspect of Hydra (F)");
    check(
        SetCardCollector,
        "4 [BNG] Aspect of Hydra 117 (F)",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Aspect of Hydra")),
            ("setcode", Exact("BNG")),
            ("collnr", Exact("117")),
            ("foil", Present),
        ],
    );
    check(
        SetCard,
        "4 [BNG] Aspect of Hydra (F)",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Aspect of Hydra ")),
            ("setcode", Exact("BNG")),
            ("foil", Exact("(F)")),
        ],
    );
    check(
        CardSet,
        "4 Aspect of Hydra [BNG] (F)",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Aspect of Hydra ")),
            ("setcode", Exact("BNG")),
            ("foil", Exact("(F)")),
        ],
    );
    check(
        Card,
        "4 Aspect of Hydra (F)",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Aspect of Hydra ")),
            ("foil", Exact("(F)")),
        ],
    );
}

#[test]
fn testMatchFoilCardRequestMoxfieldFormat() {
    check(
        CardSetCollector,
        "4 Aspect of Hydra (BNG) 117 *F*",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Aspect of Hydra ")),
            ("setcode", Exact("BNG")),
            ("collnr", Exact("117")),
            ("foil", Exact("*F*")),
        ],
    );
    check(
        CardSetCollector,
        "4 Aspect of Hydra (BNG) 117 *E*",
        &[("foil", Exact("*E*"))],
    );
    check(
        CardSet,
        "4 Aspect of Hydra [BNG] *F*",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Aspect of Hydra ")),
            ("setcode", Exact("BNG")),
            ("foil", Exact("*F*")),
        ],
    );
    check(
        Card,
        "4 Aspect of Hydra *F*",
        &[
            ("count", Exact("4")),
            ("cardname", Exact("Aspect of Hydra ")),
            ("foil", Exact("*F*")),
        ],
    );
}

#[test]
fn testFoilRequestInMTGGoldfishExportFormat() {
    check(
        CardCollectorSet,
        "18 Forest <254> [THB]",
        &[
            ("count", Exact("18")),
            ("cardname", Exact("Forest")),
            ("setcode", Exact("THB")),
            ("collnr", Exact("254")),
            ("foil", Absent),
        ],
    );
    check(
        CardCollectorSet,
        "18 Forest <254> [THB] (F)",
        &[
            ("count", Exact("18")),
            ("cardname", Exact("Forest")),
            ("setcode", Exact("THB")),
            ("collnr", Exact("254")),
            ("foil", Present),
        ],
    );
    reject(CardCollectorSet, "18 Forest [THB]");
    reject(CardCollectorSet, "18 [THB] Forest");
    reject(CardCollectorSet, "18 Forest [THB] (F)");
    reject(CardCollectorSet, "18 [THB] Forest (F)");
    reject(CardCollectorSet, "18 Forest 254 [THB] (F)");
    reject(CardCollectorSet, "18 Forest 254 [THB]");
    reject(CardCollectorSet, "18 [THB] Forest 254");
}

#[test]
fn testMatchCardRequestXMageFormat() {
    check(
        XMage,
        "1 [LRW:51] Amoeboid Changeling",
        &[
            ("count", Exact("1")),
            ("cardname", Exact("Amoeboid Changeling")),
            ("setcode", Exact("LRW")),
            ("collnr", Exact("51")),
            ("foil", Absent),
        ],
    );
    reject(CardSet, "1 [LRW:51] Amoeboid Changeling");
    reject(SetCard, "1 [LRW:51] Amoeboid Changeling");
    reject(CardSetCollector, "1 [LRW:51] Amoeboid Changeling");
    reject(SetCardCollector, "1 [LRW:51] Amoeboid Changeling");
    reject(CardCollectorSet, "1 [LRW:51] Amoeboid Changeling");
    reject(Card, "1 [LRW:51] Amoeboid Changeling");
}

use forge_native::printing::Preference;
fn reader() -> Recognizer<'static> {
    Recognizer::new(print_database(), card_database())
}
fn token(t: Option<Token<'static>>) -> CardToken<'static> {
    match t {
        Some(Token::Card(c)) => c,
        other => panic!("expected card, got {other:?}"),
    }
}
fn known(
    t: Option<Token<'static>>,
    name: &str,
    qty: u8,
    edition: Option<&str>,
    foil: bool,
) -> CardToken<'static> {
    let c = token(t);
    assert_eq!(c.status, Status::Legal);
    assert_eq!(c.quantity, qty);
    assert_eq!(c.paper.print.name, name);
    assert!(c.section.is_some());
    assert_eq!(c.paper.foil, foil);
    assert_eq!(c.explicit_set, edition.is_some());
    if let Some(e) = edition {
        assert_eq!(c.paper.edition.code, e);
    }
    c
}
fn unknown(line: &str) {
    assert!(
        matches!(reader().card(line, None), Some(Token::UnknownCard(..))),
        "{line}"
    );
}
fn latest_date(name: &str) -> &'static str {
    print_database()
        .prints_of(name)
        .map(|p| print_database().edition_of(p).date.as_str())
        .max()
        .unwrap()
}
#[test]
fn testCrossRexForDifferentLineRequests() {
    for line in [
        "4x Power Sink TMP 78",
        "4x TMP Power Sink 78",
        "4x Power Sink TMP",
        "4x TMP Power Sink",
    ] {
        for f in [CardSetCollector, SetCardCollector] {
            assert_eq!(f.pattern().is_match(line), line != "4x TMP Power Sink");
        }
        for f in [CardSet, SetCard] {
            assert!(f.pattern().is_match(line));
        }
    }
}
#[test]
fn testCardQuantityRequest() {
    let re = regex::Regex::new(&format!("^{}$", recognizer::COUNT)).unwrap();
    for s in ["0", "2", "12", "4", "8x", "12x"] {
        let cnt = re.captures(s).unwrap();
        let expected = s.trim_end_matches('x');
        assert_eq!(&cnt["count"], expected);
        assert_eq!(
            cnt["count"].parse::<u8>().unwrap(),
            expected.parse::<u8>().unwrap()
        );
    }
    for s in ["-2", "-23", "NO", "133"] {
        assert!(!re.is_match(s));
    }
}
#[test]
fn testMatchingFoilCardName() {
    let re = regex::Regex::new(&format!("^{}$", recognizer::CARD_NAME)).unwrap();
    assert_eq!(
        &re.captures("Counter spell+").unwrap()["cardname"],
        "Counter spell+"
    );
}
#[test]
fn testMatchAllCardNamesInForgeDB() {
    let re = regex::Regex::new(&format!("^{}$", recognizer::CARD_NAME)).unwrap();
    let names: std::collections::BTreeSet<_> = print_database()
        .prints
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    for n in names {
        if !n.contains(['(', ')']) {
            assert_eq!(
                re.captures(n)
                    .and_then(|c| c.name("cardname"))
                    .map(|m| m.as_str()),
                Some(n),
                "{n}"
            );
        }
    }
}
#[test]
fn testMatchAllSetCodesAndAlternateCodesInForgeDB() {
    let re = regex::Regex::new(&format!("^{}$", recognizer::SET_CODE)).unwrap();
    for e in &print_database().editions {
        if e.code != "???" {
            for code in [&e.code, &e.scryfall] {
                assert_eq!(&re.captures(code).unwrap()["setcode"], code);
            }
        }
    }
}
#[test]
fn testMatchAllPossibleCollectorNumbersInForgeDB() {
    let re = regex::Regex::new(&format!("^{}$", recognizer::COLLECTOR)).unwrap();
    let numbers: std::collections::BTreeSet<_> = print_database()
        .prints
        .iter()
        .map(|p| p.collector.as_str())
        .collect();
    for cn in numbers {
        if cn != "N.A." {
            assert_eq!(
                re.captures(cn)
                    .and_then(|c| c.name("collnr"))
                    .map(|m| m.as_str()),
                Some(cn)
            );
        }
    }
}
#[test]
fn testRecogniseCardToken() {
    let r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    for (line, qty, foil) in [
        ("4x Power Sink+ (TMP) 78", 4, true),
        ("4x Power Sink TMP 78", 4, false),
        ("4x TMP Power Sink 78", 4, false),
        ("4x TMP Power Sink", 4, false),
        ("4x Power Sink TMP", 4, false),
        ("Power Sink TMP", 1, false),
        ("[TMP] Power Sink", 1, false),
    ] {
        let c = known(r.card(line, None), "Power Sink", qty, Some("TMP"), foil);
        assert_eq!(c.paper.print.collector, "78");
    }
    for (line, qty, foil) in [
        ("4x Power Sink", 4, false),
        ("4x Power Sink+", 4, true),
        ("Power Sink+", 1, true),
    ] {
        known(r.card(line, None), "Power Sink", qty, None, foil);
    }
}
#[test]
fn testSingleWordCardNameMatchesCorrectly() {
    let r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    known(
        r.card("2x Counterspell ICE", None),
        "Counterspell",
        2,
        Some("ICE"),
        false,
    );
    known(
        r.card("2x Counterspell", None),
        "Counterspell",
        2,
        None,
        false,
    );
}
#[test]
fn testRecognisingCardFromSetUsingAlternateCode() {
    let c = known(
        reader().card("4x Power Sink+ TE 78", None),
        "Power Sink",
        4,
        Some("TMP"),
        true,
    );
    assert_eq!(c.paper.print.collector, "78");
}
#[test]
fn testMoxfieldFoilCardLineIsImportedAsFoil() {
    let c = known(
        reader().card("4 Power Sink (TMP) 78 *F*", None),
        "Power Sink",
        4,
        Some("TMP"),
        true,
    );
    assert_eq!(c.paper.print.collector, "78");
}
#[test]
fn testPassingInArtIndexRatherThanCollectorNumber() {
    let c = known(
        reader().card("20x Mountain MIR 3", None),
        "Mountain",
        20,
        Some("MIR"),
        false,
    );
    assert_eq!(
        (c.paper.print.art, c.paper.print.collector.as_str()),
        (3, "345")
    );
}
#[test]
fn testCollectorNumberIsNotConfusedAsArtIndexInstead() {
    let c = known(
        reader().card("2x Auspicious Ancestor MIR 3", None),
        "Auspicious Ancestor",
        2,
        Some("MIR"),
        false,
    );
    assert_eq!(
        (c.paper.print.art, c.paper.print.collector.as_str()),
        (1, "3")
    );
}
#[test]
fn testCardRequestWithWrongCollectorNumberStillReturnsTheCardFromSetIfAny() {
    let c = known(
        reader().card("3 Jayemdae Tome (LEB) 231", None),
        "Jayemdae Tome",
        3,
        Some("LEB"),
        false,
    );
    assert_eq!(c.paper.print.collector, "255");
    unknown("3 Jayemdae Tome (TMP)");
}
#[test]
fn testRequestingCardFromTheWrongSetReturnsUnknownCard() {
    unknown("2x Counterspell FEM");
}
#[test]
fn testRequestingCardFromNonExistingSetReturnsUnknownCard() {
    unknown("2x Counterspell BOU");
}
#[test]
fn testUknonwCardIsReturnedForAnExistingCardFromTheWrongSet() {
    unknown("Counterspell FEM");
}
#[test]
fn testUknownCardIsReturnedForLineRequestsThatLooksLikeACardButAreNotSupported() {
    for line in [
        "2x Counterspelling TMP",
        "2x Counterspelling",
        "2x Counterspell FEM ",
        "SB: 2x Counterspelling TMP",
        "SB: 2x Counterspelling TMP (F)",
        "SB: 2x Counterspelling+ TMP",
    ] {
        unknown(line);
    }
}
#[test]
fn testRequestingCardWithReleaseDateConstraints() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    for (date, name, set) in [
        ("2002-02-01", "Ancestral Recall", "2ED"),
        ("1999-11-01", "Counterspell", "MMQ"),
    ] {
        r.limits.before = Some(date);
        let c = known(r.card(name, None), name, 1, None, false);
        assert_eq!(c.paper.edition.code, set);
    }
}
#[test]
fn testInvalidCardRequestWhenReleaseDateConstraintsAreUp() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    known(
        r.card("Counterspell|MH2", None),
        "Counterspell",
        1,
        Some("MH2"),
        false,
    );
    r.limits.before = Some("1999-11-01");
    let c = token(r.card("Counterspell|MH2", None));
    assert_eq!(c.status, Status::AfterCutoff);
    assert!(c.explicit_set);
}
#[test]
fn testChangesInArtPreference() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    let c = known(r.card("Counterspell", None), "Counterspell", 1, None, false);
    assert_eq!(c.paper.edition.date, latest_date("Counterspell"));
    r.limits.preference = Some(Preference::Original);
    let c = known(r.card("Counterspell", None), "Counterspell", 1, None, false);
    assert_eq!(c.paper.edition.code, "LEA");
}
#[test]
fn testCardRequestVariesUponChangesInArtPreference() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    let c = known(r.card("4x Power Sink+", None), "Power Sink", 4, None, true);
    assert_eq!(c.paper.edition.date, latest_date("Power Sink"));
    r.limits.preference = Some(Preference::OriginalRegular);
    for (line, n, f) in [("4x Power Sink+", 4, true), ("Power Sink", 1, false)] {
        assert_eq!(
            known(r.card(line, None), "Power Sink", n, None, f)
                .paper
                .edition
                .code,
            "LEA"
        );
    }
}
#[test]
fn testRequestingCardWithRestrictionsOnSetsFromGameFormat() {
    let mut r = reader();
    r.limits.sets = Some(&["USG", "ULG", "UDS", "PUDS", "PULG", "PUSG"]);
    for (line, explicit) in [("2x Counterspell ICE", true), ("2x Counterspell", false)] {
        let c = token(r.card(line, None));
        assert_eq!(c.status, Status::WrongSet);
        assert_eq!(c.explicit_set, explicit);
    }
}
#[test]
fn testCardRecognisedMTGGoldfishFormat() {
    let r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    known(
        r.card("4 Aspect of Hydra [BNG] (F)", None),
        "Aspect of Hydra",
        4,
        Some("BNG"),
        true,
    );
    known(
        r.card("18 Forest <254> [THB] (F)", None),
        "Forest",
        18,
        Some("THB"),
        true,
    );
}
#[test]
fn testPurgeLinksInLineRequests() {
    for label in ["* 1 [Ancestral Recall]", "1 [Ancestral Recall]"] {
        let line =
            format!("{label}(http://tappedout.nethttp://tappedout.net/mtg-card/ancestral-recall/)");
        assert_eq!(recognizer::purge_links(&line), label);
    }
}
#[test]
fn testCardNameEntryInMarkDownExportFromTappedOut() {
    let r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    let line = "* 1 [Ancestral Recall](http://tappedout.nethttp://tappedout.net/mtg-card/ancestral-recall/)";
    known(r.line(line, None), "Ancestral Recall", 1, None, false);
}
#[test]
fn testRecognizeCardTokenInXMageFormatRequest() {
    let c = known(
        reader().card("1 [LRW:51] Amoeboid Changeling", None),
        "Amoeboid Changeling",
        1,
        Some("LRW"),
        false,
    );
    assert_eq!(c.paper.print.collector, "51");
}
#[test]
fn testRecognizeCommanderCardInDeckstatsExportFormat() {
    for current in [None, Some(Section::Main)] {
        let c = known(
            reader().line("1 Sliver Overlord #!Commander", current),
            "Sliver Overlord",
            1,
            None,
            false,
        );
        assert_eq!(c.section, Some(Section::Commander));
    }
}
#[test]
fn testRecognizeDoubleSidedCards() {
    for line in [
        "Afflicted Deserter",
        "Werewolf Ransacker",
        "Afflicted Deserter // Werewolf Ransacker",
    ] {
        let c = known(
            reader().card(line, None),
            "Afflicted Deserter",
            1,
            None,
            false,
        );
        assert_eq!(c.section, Some(Section::Main));
    }
}
#[test]
fn testCardTokenIsAssignedToCorrectDeckSection() {
    use Section::*;
    let r = reader();
    for (line, current, sec) in [
        ("2x Counterspell |TMP", None, None),
        ("2x Counterspell |TMP", Some(Main), Some(Main)),
        ("2x Counterspell |TMP", Some(Sideboard), Some(Sideboard)),
        ("SB: 2x Counterspell|TMP", None, Some(Sideboard)),
        ("SB: 2x Counterspell|TMP", Some(Main), Some(Sideboard)),
    ] {
        let c = known(r.card(line, current), "Counterspell", 2, Some("TMP"), false);
        if sec.is_some() {
            assert_eq!(c.section, sec);
        }
    }
}
#[test]
fn testCardSectionIsAdaptedToCardRegardlessOfCurrentSection() {
    for current in [None, Some(Section::Main)] {
        let c = known(
            reader().card("2x All in good time", current),
            "All in Good Time",
            2,
            None,
            false,
        );
        assert_eq!(c.section, Some(Section::Schemes));
    }
}
#[test]
fn testCardSectionIsAdpatedToCardRegardlessOfSectionInCardRequest() {
    for current in [None, Some(Section::Sideboard)] {
        known(
            reader().card("CM: 4x Incinerate", current),
            "Incinerate",
            4,
            None,
            false,
        );
    }
}
#[test]
fn testDeckSectionTokenValidationAlsoAppliesToNonLegalCards() {
    let mut r = reader();
    r.limits.banned = &["Incinerate"];
    for current in [None, Some(Section::Sideboard)] {
        let c = token(r.card("CM: 4x Incinerate", current));
        assert_eq!(c.status, Status::Banned);
        assert!(c.section.is_some());
        assert_eq!((c.paper.print.name.as_str(), c.quantity), ("Incinerate", 4));
    }
}
#[test]
fn testCornerCaseWhenThereIsNoCurrentSectionAndMatchedSectionIsNotAllowedButCouldMatchMain() {
    use Section::*;
    let mut r = reader();
    let check = |r: &Recognizer<'static>, line, current, section| {
        let c = token(r.card(line, current));
        assert_eq!(c.status, Status::Legal);
        assert_eq!(c.section, Some(section));
    };
    for current in [None, Some(Main)] {
        check(&r, "All in Good Time", current, Schemes);
    }
    check(&r, "1 Anowon, the Ruin Thief", Some(Main), Main);
    check(&r, "1 Anowon, the Ruin Thief", None, Commander);
    r.limits.sections = Some(&[Main, Sideboard]);
    check(&r, "1 Anowon, the Ruin Thief", None, Main);
    check(&r, "All in Good Time", None, Schemes);
}

include!("import_constraints.rs");
include!("import_headings.rs");
include!("import_lists.rs");

use forge_native::recognizer::TokenKey;
fn validated_key(t: &Token<'static>) -> TokenKey {
    let k = t.key().unwrap();
    let c = card_ref(t);
    let name = if c.paper.foil {
        format!("{}+", c.paper.print.name)
    } else {
        c.paper.print.name.clone()
    };
    assert_eq!(k.name, name);
    assert_eq!(k.set, c.paper.edition.code);
    assert_eq!(k.collector, c.paper.print.collector);
    assert_eq!(k.section, c.section);
    assert_eq!(k.kind, t.kind());
    let limited = match c.status {
        Status::Restricted | Status::Banned => Some(c.status),
        _ => None,
    };
    assert_eq!(k.limited, limited);
    k
}
fn sandstalker_key() -> TokenKey {
    let t = reader().card("Viashino Sandstalker", None).unwrap();
    let c = card_ref(&t);
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(c.section, Some(Section::Main));
    assert_eq!(c.quantity, 1);
    assert_eq!(
        (&*c.paper.print.name, &*c.paper.edition.code),
        ("Viashino Sandstalker", "PLST")
    );
    validated_key(&t)
}
#[test]
fn testTokenKeyForLegalCard() {
    sandstalker_key();
}
#[test]
fn testTokenKeyFromString() {
    let k = sandstalker_key();
    assert_eq!(k.to_string().parse::<TokenKey>().unwrap(), k);
}
fn mountain_key() -> TokenKey {
    let t = reader().card("Mountain|M21 (F)", None).unwrap();
    let c = card_ref(&t);
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(c.quantity, 1);
    assert!(c.paper.foil);
    assert_eq!(
        (&*c.paper.print.name, &*c.paper.edition.code),
        ("Mountain", "M21")
    );
    let k = validated_key(&t);
    assert!(k.name.ends_with('+'));
    k
}
#[test]
fn testTokenKeyWithFoiledCard() {
    mountain_key();
}
#[test]
fn testTokenKeyFoilCardFromString() {
    let k = mountain_key();
    assert_eq!(k.to_string().parse::<TokenKey>().unwrap(), k);
}
#[test]
fn testTokenKeyWithGameConstraints() {
    let mut r = reader();
    r.set_game_format(
        &["MIR", "VIS", "WTH"],
        &["Squandered Resources"],
        &["Viashino Sandstalker"],
    );
    for (line, name, n, status) in [
        (
            "2x Viashino Sandstalker",
            "Viashino Sandstalker",
            2,
            Status::Restricted,
        ),
        (
            "Squandered Resources",
            "Squandered Resources",
            1,
            Status::Banned,
        ),
    ] {
        let t = r.card(line, None).unwrap();
        let c = card_ref(&t);
        assert_eq!(t.kind(), K::Limited);
        assert_eq!(c.section, Some(Section::Main));
        assert_eq!(c.status, status);
        assert_eq!(
            (
                c.paper.print.name.as_str(),
                c.quantity,
                c.paper.edition.code.as_str()
            ),
            (name, n, "VIS")
        );
        validated_key(&t);
    }
}
#[test]
fn testTokenKeyWithNonCardTokens() {
    let mut r = reader();
    for (line, kind) in [
        ("Name: Test Deck", K::DeckName),
        ("// THIS IS A COMMENT", K::Comment),
        ("Unknown Text to be ignored", K::Text),
        ("Main", K::Section),
        ("Black", K::Mana),
        ("2x Counterspell FEM", K::UnknownCard),
    ] {
        let t = r.line(line, None).unwrap();
        assert_eq!(t.kind(), kind);
        assert_eq!(t.for_deck(), kind == K::DeckName);
        assert!(t.section().is_none());
        assert!(t.key().is_none());
        assert!(!matches!(t, Token::Card(_)));
    }
    r.limits.before = Some("1994-03-01");
    let t = r.line("Viashino Sandstalker|VIS", None).unwrap();
    assert_eq!(t.kind(), K::AfterCutoff);
    assert!(!t.for_deck());
    assert!(card_ref(&t).section.is_none());
    validated_key(&t);
    r.set_game_format(&["MIR", "VIS"], &[], &[]);
    let t = r.line("Viashino Sandstalker|PLST", None).unwrap();
    assert_eq!(t.kind(), K::WrongSet);
    assert!(!t.for_deck());
    assert!(card_ref(&t).section.is_none());
    validated_key(&t);
}
