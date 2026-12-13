fn card_ref<'a>(token: &'a Token<'static>) -> &'a CardToken<'static> {
    let Token::Card(c) = token else {
        panic!("expected card: {token:?}");
    };
    c
}
#[test]
fn testParsingCardListNoConstraint() {
    let r = reader();
    let lines = [
        "//Sideboard",
        "2x Counterspell FEM",
        "4x Incinerate|ICE",
        "Gibberish to ignore",
        "#Comment to report",
    ];
    let list = r.parse_list(&lines, false);
    assert_eq!(list.len(), 5);
    let t = &list[0];
    assert_eq!(t.kind(), K::Section);
    assert!(t.section().is_none());
    assert_eq!(t.text(), "Sideboard");
    let t = &list[1];
    assert_eq!(t.kind(), K::UnknownCard);
    let t = &list[3];
    assert_eq!(t.kind(), K::Text);
    let t = &list[2];
    assert!(matches!(t, Token::Card(_)));
    assert!(card_ref(t).explicit_set);
    assert_eq!(t.quantity(), 4);
    assert_eq!(card_ref(t).paper.print.name, "Incinerate");
    assert_eq!(card_ref(t).paper.edition.code, "ICE");
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(card_ref(t).section.unwrap(), Section::Sideboard);
    let t = &list[4];
    assert_eq!(t.kind(), K::Comment);
}

#[test]
fn testParseCardListWithAllowedSectionsRaisesUnsupportedCardsAndSection() {
    let mut r = reader();
    let lines = ["//Sideboard", "All in Good Time", "4x Incinerate|ICE"];
    r.limits.sections = Some(&[Section::Main, Section::Commander]);
    let list = r.parse_list(&lines, false);
    assert_eq!(list.len(), 4);
    let t = &list[0];
    assert!(!matches!(t, Token::Section(_)));
    assert_eq!(t.kind(), K::UnsupportedSection);
    assert!(t.section().is_none());
    let t = &list[1];
    assert_eq!(t.kind(), K::UnsupportedCard);
    let t = &list[2];
    assert!(matches!(t, Token::Section(_)));
    let t = &list[3];
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 4);
    assert_eq!(card_ref(t).paper.print.name, "Incinerate");
    assert_eq!(card_ref(t).paper.edition.code, "ICE");
    assert_eq!(t.kind(), K::Legal);
}

#[test]
fn testCardListWithDeckNameHasDeckNameOnTop() {
    let r = reader();
    let lines = ["//Sideboard", "Name: Test deck", "4x Incinerate|ICE"];
    let list = r.parse_list(&lines, false);
    assert_eq!(list.len(), 3);
    let t = &list[0];
    assert_eq!(t.kind(), K::DeckName);
    assert_eq!(t.text(), "Test deck");
    let t = &list[1];
    assert!(matches!(t, Token::Section(_)));
    assert_eq!(t.kind(), K::Section);
    assert_eq!(t.text(), "Sideboard");
    let t = &list[2];
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 4);
    assert_eq!(card_ref(t).paper.print.name, "Incinerate");
    assert_eq!(card_ref(t).paper.edition.code, "ICE");
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(card_ref(t).section.unwrap(), Section::Sideboard);
}

#[test]
fn testCardsInDifferentSectionsWillAddAlsoDeckSectionPlaceholders() {
    let r = reader();
    let lines = [
        "2x Counterspell | TMP",
        "SB:4x Incinerate|ICE",
        "2x Fireball 5ED",
    ];
    let list = r.parse_list(&lines, false);
    assert_eq!(list.len(), 5);
    let t = &list[0];
    assert_eq!(t.kind(), K::Section);
    assert!(matches!(t, Token::Section(_)));
    let t = &list[1];
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 2);
    assert_eq!(card_ref(t).paper.print.name, "Counterspell");
    assert_eq!(card_ref(t).paper.edition.code, "TMP");
    assert_eq!(t.kind(), K::Legal);
    let t = &list[2];
    assert_eq!(t.kind(), K::Section);
    assert!(matches!(t, Token::Section(_)));
    assert_eq!(t.text(), "Sideboard");
    let t = &list[3];
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 4);
    assert_eq!(card_ref(t).paper.print.name, "Incinerate");
    assert_eq!(card_ref(t).paper.edition.code, "ICE");
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(card_ref(t).section.unwrap(), Section::Sideboard);
    let t = &list[4];
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 2);
    assert_eq!(card_ref(t).paper.print.name, "Fireball");
    assert_eq!(card_ref(t).paper.edition.code, "5ED");
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(card_ref(t).section.unwrap(), Section::Sideboard);
}

#[test]
fn testDeckSectionValidationForTokensAddPlaceholderAndRestoresMainSection() {
    let r = reader();
    let lines = [
        "2x Counterspell | TMP",
        "All in Good Time",
        "2x Fireball 5ED",
    ];
    let list = r.parse_list(&lines, false);
    assert_eq!(list.len(), 6);
    let t = &list[0];
    assert_eq!(t.kind(), K::Section);
    assert!(matches!(t, Token::Section(_)));
    let t = &list[1];
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 2);
    assert_eq!(card_ref(t).paper.print.name, "Counterspell");
    assert_eq!(card_ref(t).paper.edition.code, "TMP");
    assert_eq!(t.kind(), K::Legal);
    let t = &list[2];
    assert_eq!(t.kind(), K::Section);
    assert!(matches!(t, Token::Section(_)));
    assert_eq!(t.text(), "Schemes");
    let t = &list[3];
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 1);
    assert_eq!(card_ref(t).paper.print.name, "All in Good Time");
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(card_ref(t).section.unwrap(), Section::Schemes);
    let t = &list[4];
    assert_eq!(t.kind(), K::Section);
    assert!(matches!(t, Token::Section(_)));
    let t = &list[5];
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 2);
    assert_eq!(card_ref(t).paper.print.name, "Fireball");
    assert_eq!(card_ref(t).paper.edition.code, "5ED");
    assert_eq!(t.kind(), K::Legal);
}

#[test]
fn testUnsupportedCardIsReturnedOnlyWhenNoOtherOptionExistForSectionMatching() {
    let mut r = reader();
    r.limits.sections = Some(&[Section::Main, Section::Sideboard]);
    let lines = ["1 Anowon, the Ruin Thief", "All in Good Time"];
    let list = r.parse_list(&lines, false);
    assert_eq!(list.len(), 3);
    let t = &list[0];
    assert!(matches!(t, Token::Section(_)));
    assert_eq!(t.kind(), K::Section);
    assert_eq!(t.text(), "Main");
    let t = &list[1];
    assert_eq!(t.kind(), K::Legal);
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(card_ref(t).section.unwrap(), Section::Main);
    let t = &list[2];
    assert_eq!(t.kind(), K::UnsupportedCard);
}

#[test]
fn testRecognizeLines() {
    let r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    let t = &r.line("// MainBoard", None).unwrap();
    assert_eq!(t.kind(), K::Section);
    assert_eq!(t.text(), "Main");
    let t = &r.line("## Sideboard (15)", None).unwrap();
    assert_eq!(t.kind(), K::Section);
    assert_eq!(t.text(), "Sideboard");
    let t = &r.line("Normal Text", None).unwrap();
    assert_eq!(t.kind(), K::Text);
    assert_eq!(t.text(), "Normal Text");
    let t = &r.line("//Creatures", None).unwrap();
    assert_eq!(t.kind(), K::Type);
    assert_eq!(t.text(), "Creatures");
    let t = &r.line("//Lands", None).unwrap();
    assert_eq!(t.kind(), K::Type);
    assert_eq!(t.text(), "Lands");
    let t = &r.line("//Land", None).unwrap();
    assert_eq!(t.kind(), K::Rarity);
    assert_eq!(t.text(), "Land");
    let t = &r.line("//Creatures with text", None).unwrap();
    assert_eq!(t.kind(), K::Comment);
    assert_eq!(t.text(), "//Creatures with text");
    let t = &r.line("SB: Ancestral Recall", None).unwrap();
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(t.text(), "Ancestral Recall [30A] #47");
    assert!(matches!(t, Token::Card(_)));
    assert!(card_ref(t).section.is_some());
    assert_eq!(card_ref(t).section.unwrap(), Section::Sideboard);
    assert!(!card_ref(t).explicit_set);
    let t = &r.line("SB:Ancestral Recall", None).unwrap();
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(t.text(), "Ancestral Recall [30A] #47");
    assert!(matches!(t, Token::Card(_)));
    assert!(card_ref(t).section.is_some());
    assert_eq!(card_ref(t).section.unwrap(), Section::Sideboard);
    assert!(!card_ref(t).explicit_set);
    let t = &r.line("Ancestral Recall", None).unwrap();
    assert_eq!(t.kind(), K::Legal);
    assert_eq!(t.text(), "Ancestral Recall [30A] #47");
    assert!(matches!(t, Token::Card(_)));
    assert!(!card_ref(t).explicit_set);
    let t = &r
        .line(
            "* 4 [Counterspell](http://tappedout.nethttp://tappedout.net/mtg-card/counterspell/)",
            None,
        )
        .unwrap();
    assert_eq!(t.kind(), K::Legal);
    let _: String = t.text();
    assert!(matches!(t, Token::Card(_)));
    assert_eq!(t.quantity(), 4);
    assert!(!card_ref(t).explicit_set);
    let t = &r.line("### Instant (14)", None).unwrap();
    assert_eq!(t.kind(), K::Type);
    assert_eq!(t.text(), "Instant");
    let t = &r.line("### General line as comment", None).unwrap();
    assert_eq!(t.kind(), K::Comment);
    assert_eq!(t.text(), "### General line as comment");
}

#[test]
fn testMatchNonCardLine() {
    let r = reader();
    let t = &r.non_card_with_labels("//Lands", |_| "translated").unwrap();
    assert_eq!(t.kind(), K::Type);
    assert_eq!(t.text(), "Lands");
    assert_eq!(t.quantity(), 0);
    let t = &r.non_card_with_labels("//Land", |_| "translated").unwrap();
    assert_eq!(t.kind(), K::Rarity);
    assert_eq!(t.text(), "Land");
    assert_eq!(t.quantity(), 0);
    let t = &r.non_card_with_labels("[Main]", |_| "translated").unwrap();
    assert_eq!(t.kind(), K::Section);
    assert_eq!(t.text(), "Main");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels("## Mainboard (75)", |_| "translated")
        .unwrap();
    assert_eq!(t.kind(), K::Section);
    assert_eq!(t.text(), "Main");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels("### Artifact (3)", |_| "translated")
        .unwrap();
    assert_eq!(t.kind(), K::Type);
    assert_eq!(t.text(), "Artifact");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels("Enchantments", |_| "translated")
        .unwrap();
    assert_eq!(t.kind(), K::Type);
    assert_eq!(t.text(), "Enchantments");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels("//Name: Artifacts from DeckStats.net", |_| "translated")
        .unwrap();
    assert_eq!(t.kind(), K::DeckName);
    assert_eq!(t.text(), "Artifacts from DeckStats");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels(
            "Name: OLDSCHOOL 93-94 Red Green Aggro by Zombies with JetPack",
            |_| "translated",
        )
        .unwrap();
    assert_eq!(t.kind(), K::DeckName);
    assert_eq!(
        t.text(),
        "OLDSCHOOL 93-94 Red Green Aggro by Zombies with JetPack"
    );
    assert_eq!(t.quantity(), 0);
    let t = &r.non_card_with_labels("CMC0", |_| "translated").unwrap();
    assert_eq!(t.kind(), K::ManaValue);
    assert_eq!(t.text(), "CMC: 0");
    assert_eq!(t.quantity(), 0);
    let t = &r.non_card_with_labels("CC1", |_| "translated").unwrap();
    assert_eq!(t.kind(), K::ManaValue);
    assert_eq!(t.text(), "CMC: 1");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels("//Common", |_| "translated")
        .unwrap();
    assert_eq!(t.kind(), K::Rarity);
    assert_eq!(t.text(), "Common");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels("(mythic rare)", |_| "translated")
        .unwrap();
    assert_eq!(t.kind(), K::Rarity);
    assert_eq!(t.text(), "mythic rare");
    assert_eq!(t.quantity(), 0);
    let t = &r.non_card_with_labels("//Blue", |_| "translated").unwrap();
    assert_eq!(t.kind(), K::Mana);
    assert_eq!(t.text(), "translated {U}");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels("(Colorless)", |_| "translated")
        .unwrap();
    assert_eq!(t.kind(), K::Mana);
    assert_eq!(t.text(), "translated {C}");
    assert_eq!(t.quantity(), 0);
    let t = &r
        .non_card_with_labels("//Planes", |_| "translated")
        .unwrap();
    assert_eq!(t.kind(), K::Section);
    assert_eq!(t.text(), "Planes");
    assert_eq!(t.quantity(), 0);
}
