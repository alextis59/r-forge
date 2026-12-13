use forge_native::recognizer::{Format, headings};

#[test]
fn testPortablePatternFallback() {
    // Rust's regex engine supports named capture groups on each supported platform.
    for format in Format::ALL {
        let _ = format.pattern();
    }
    assert_eq!(
        headings::deck_name("Deck: Red Green Aggro"),
        Some("Red Green Aggro")
    );
    assert!(headings::section_name("Sideboard").is_some());
    assert!(headings::cmc("CMC 3").is_some());
    assert!(headings::rarity("Rare").is_some());
    for heading in ["Blue", "{U}"] {
        assert!(headings::mana_label(heading, |s| s).is_some());
    }

    let caps = Format::CardSetCollector
        .pattern()
        .captures("SB:4x Power Sink+ (TMP) 78 *F*")
        .unwrap();
    for (group, expected) in [
        ("decsec", "SB"),
        ("count", "4"),
        ("cardname", "Power Sink+ "),
        ("setcode", "TMP"),
        ("collnr", "78"),
        ("foil", "*F*"),
    ] {
        assert_eq!(&caps[group], expected, "{group}");
    }
}
