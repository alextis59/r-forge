use forge_native::card_request::{Printing::*, Request, compose, is_foil, with_foil};
const SHIVAN: &str = "Shivan Dragon";
const LIGHTNING: &str = "Lightning Dragon";
fn check(
    text: &str,
    name: &str,
    edition: Option<&str>,
    foil: bool,
    art: Option<u8>,
    collector: Option<&str>,
) {
    assert_eq!(
        Request::parse(text),
        Request {
            name,
            edition,
            foil,
            art,
            collector
        }
    );
}
#[test]
fn testComposeCardNameAndSet() {
    assert_eq!(compose(Some(SHIVAN), Some("2ED"), Set), "Shivan Dragon|2ED");
    assert_eq!(compose(None, Some("2ED"), Set), "|2ED");
    assert_eq!(compose(None, None, Set), "|");
    assert_eq!(
        compose(Some(LIGHTNING), Some("PUSG"), Set),
        "Lightning Dragon|PUSG"
    );
}
#[test]
fn testComposeCardNameSetAndArtIndex() {
    for (art, result) in [(2, 2), (-3, 1)] {
        assert_eq!(
            compose(Some(SHIVAN), Some("2ED"), Art(art)),
            format!("Shivan Dragon|2ED|{result}")
        );
    }
}
#[test]
fn testComposeCardNameSetAndCollectorNumber() {
    for n in ["175", "[175", "175]", "\t\t 175   "] {
        assert_eq!(
            compose(Some(SHIVAN), Some("2ED"), Collector(Some(n))),
            "Shivan Dragon|2ED|[175]"
        );
    }
    assert_eq!(
        compose(Some(SHIVAN), Some("2ED"), Collector(None)),
        "Shivan Dragon|2ED|"
    );
}
#[test]
fn testComposeFullRequest() {
    assert_eq!(
        compose(Some(SHIVAN), Some("2ED"), ArtAndCollector(1, Some("175"))),
        "Shivan Dragon|2ED|1|[175]"
    );
}
#[test]
fn testFromStringCardNameOnly() {
    check(SHIVAN, SHIVAN, None, false, Some(1), None);
}
#[test]
fn testFromStringCardNameAndSetCode() {
    check(
        "Shivan Dragon|2ED",
        SHIVAN,
        Some("2ED"),
        false,
        Some(1),
        None,
    );
    check(
        "Lightning Dragon+|PUSG",
        LIGHTNING,
        Some("PUSG"),
        true,
        Some(1),
        None,
    );
}
#[test]
fn testFromStringCardNameAndSetCodeAndArtIndex() {
    for n in [2, 20] {
        check(
            &format!("Shivan Dragon|2ED|{n}"),
            SHIVAN,
            Some("2ED"),
            false,
            Some(n),
            None,
        );
    }
    check(
        "Lightning Dragon+|PUSG|1",
        LIGHTNING,
        Some("PUSG"),
        true,
        Some(1),
        None,
    );
}
#[test]
fn testFromStringCardNameAndSetCodeAndCollectorNumber() {
    check(
        "Shivan Dragon|2ED|[175]",
        SHIVAN,
        Some("2ED"),
        false,
        None,
        Some("175"),
    );
    check(
        "Shivan Dragon|2ED|175",
        SHIVAN,
        Some("2ED"),
        false,
        Some(1),
        None,
    );
    check(
        "Lightning Dragon+|PUSG|[202]",
        LIGHTNING,
        Some("PUSG"),
        true,
        None,
        Some("202"),
    );
}
#[test]
fn fromStringFullInfo() {
    check(
        "Shivan Dragon|2ED|2|[175]",
        SHIVAN,
        Some("2ED"),
        false,
        Some(2),
        Some("175"),
    );
    check(
        "Shivan Dragon|2ED|2|175",
        SHIVAN,
        Some("2ED"),
        false,
        Some(2),
        None,
    );
    check(
        "Lightning Dragon+|PUSG|3|[202]",
        LIGHTNING,
        Some("PUSG"),
        true,
        Some(3),
        Some("202"),
    );
}
#[test]
fn testCreatingCardRequestUsingAnotherRequestStringAsCardName() {
    let first = compose(Some(SHIVAN), Some("2ED"), Art(1));
    check(&first, SHIVAN, Some("2ED"), false, Some(1), None);
    let new = compose(Some(&first), Some("PUSG"), Art(2));
    check(&new, SHIVAN, Some("PUSG"), false, Some(2), None);
}
#[test]
fn testCreatingCardRequestWithArtIndexGreaterThanNine() {
    check(
        &compose(Some("Island"), Some("SLD"), Art(13)),
        "Island",
        Some("SLD"),
        false,
        Some(13),
        None,
    );
}
#[test]
fn isFoilCardNameMethod() {
    for (name, expected) in [
        ("Counterspell+", true),
        ("Counterspell", false),
        ("   Counterspell+    ", true),
        ("   Counterspell    ", false),
    ] {
        assert_eq!(is_foil(name), expected);
    }
}
#[test]
fn testComposeCardRequestWithCardNameAndFoil() {
    for name in ["Counterspell", "Counterspell+"] {
        assert_eq!(with_foil(name, true), "Counterspell+");
        assert_eq!(with_foil(name, false), "Counterspell");
    }
}
