use forge_native::recognizer::headings as h;
#[test]
fn testMatchDeckSectionNames() {
    for entry in [
        "Main",
        "main",
        "Mainboard",
        "Sideboard",
        "Side",
        "Schemes",
        "Avatar",
        "avatar",
        "Commander",
        "Conspiracy",
        "card",
        "Planes",
        "Dungeon",
    ] {
        assert!(h::section_name(entry).is_some(), "{entry}");
    }
    for entry in ["## Sideboard (15)", "## Mainboard (86)"] {
        assert!(h::section_name(entry).is_some(), "{entry}");
    }
    for entry in ["[Main]", "[Sideboard]", "[Dungeon]"] {
        assert!(h::section_name(entry).is_some(), "{entry}");
    }
    assert!(h::section_name("Avatar of Hope").is_none());
    assert!(h::section_name("Conspiracy Theory").is_none());
    assert!(h::section_name("Planeswalker's Mischief").is_none());
    assert!(h::section_name("Demon of Dark Schemes").is_none());
}
#[test]
fn testOnlyContainingCardTypeWontMatchCardTypeToken() {
    for entry in [
        "Spell collection",
        "instants list",
        "creatures elves",
        "land list",
    ] {
        assert!(h::card_type(entry).is_none(), "{entry}");
    }
}
#[test]
fn testMatchCardTypes() {
    for entry in [
        "Spell",
        "instants",
        "Sorceries",
        "Sorcery",
        "Artifact",
        "creatures",
        "land",
    ] {
        assert!(h::card_type(entry).is_some(), "{entry}");
    }
    for entry in [
        "### Instant (14)",
        "### Sorcery (9)",
        "### Artifact (14)",
        "### Creature (2)",
        "### Land (21)",
    ] {
        assert!(h::card_type(entry).is_some(), "{entry}");
    }
    for entry in [
        "//Lands",
        "//Artifacts",
        "//Enchantments",
        "//Instants",
        "//Sorceries",
        "//Planeswalkers",
        "//Creatures",
    ] {
        assert!(h::card_type(entry).is_some(), "{entry}");
    }
}
#[test]
fn testCMCTokenMatch() {
    for entry in ["CC0", "CMC2", "CMC11", "cc3"] {
        assert!(h::cmc(entry).is_some(), "{entry}");
    }
    for entry in ["cc", "CMC", "cc322", "cmc111"] {
        assert!(h::cmc(entry).is_none(), "{entry}");
    }
}
#[test]
fn testRarityTypeTokenMatch() {
    for entry in [
        "Common",
        "uncommon",
        "rare",
        "mythic",
        "mythic rare",
        "land",
        "special",
    ] {
        assert!(h::rarity(entry).is_some(), "{entry}");
    }
    for entry in [
        "Common cards",
        "uncommon cards",
        "mythics",
        "rares",
        "lands",
    ] {
        assert!(h::rarity(entry).is_none(), "{entry}");
    }
}
#[test]
fn testMatchDeckName() {
    assert_eq!(
        h::deck_name("Deck: Red Green Aggro"),
        Some("Red Green Aggro")
    );
    assert_eq!(
        h::deck_name("Name: Red Green Aggro"),
        Some("Red Green Aggro")
    );
    assert_eq!(
        h::deck_name("Name:Red Green Aggro"),
        Some("Red Green Aggro")
    );
    assert_eq!(
        h::deck_name("Name:       Red Green Aggro"),
        Some("Red Green Aggro")
    );
    assert_eq!(
        h::deck_name("Deck:Red Green Aggro"),
        Some("Red Green Aggro")
    );
    assert_eq!(
        h::deck_name("deck: Red Green Aggro"),
        Some("Red Green Aggro")
    );
    assert_eq!(
        h::deck_name("Name=Sliver Overlord (Commander)"),
        Some("Sliver Overlord (Commander)")
    );
    assert_eq!(h::deck_name(":Red Green Aggro"), None);
    assert_eq!(h::deck_name("Red Green Aggro"), None);
    assert_eq!(h::deck_name("Name-Red Green Aggro"), None);
    assert_eq!(h::deck_name("Deck.Red Green Aggro"), None);
    assert_eq!(h::deck_name(":Red Green Aggro"), None);
}
#[test]
fn testDeckNameAsInNetDecksWithSymbols() {
    assert_eq!(
        h::deck_name("Name = [Standard] #02 - Dimir Rogues"),
        Some("[Standard] #02 - Dimir Rogues")
    );
}
#[test]
fn testSBshortAsPlaceholderForSideboard() {
    assert_eq!(h::section_name("SB:"), Some(Section::Sideboard));
    assert_eq!(
        reader().non_card("SB:"),
        Some(Token::Section(Section::Sideboard))
    );
}
fn mana(line: &str, want: &str) {
    assert!(h::mana_label(line, |s| s).is_some(), "{line}");
    let tok = reader()
        .non_card_with_labels(line, |_| "translated")
        .unwrap();
    assert_eq!(tok.kind(), K::Mana);
    assert_eq!(tok.text(), want, "{line}");
}
#[test]
fn testManaSymbolsMatches() {
    for sym in ["{C}", "{B}", "{U}", "{G}", "{R}", "{G}"] {
        let lower = sym.to_ascii_lowercase();
        for s in [sym, &lower] {
            assert!(h::mana_label(s, |s| s).is_some());
        }
        assert!(h::mana_label(&lower[1..], |s| s).is_none());
    }
    for s in ["{m}", "{M}"] {
        assert!(h::mana_label(s, |s| s).is_some());
    }
    for s in ["m", "ubwm"] {
        assert!(h::mana_label(s, |s| s).is_none());
    }
}
#[test]
fn testManaTokenMatch() {
    for (s, want) in [
        "Blue",
        "red",
        "White",
        "// Black",
        "       //Colorless----",
        "(green)",
        "// Multicolor",
        "// MultiColour",
    ]
    .into_iter()
    .zip([
        "translated {U}",
        "translated {R}",
        "translated {W}",
        "translated {B}",
        "translated {C}",
        "translated {G}",
        "translated {W}{U}{B}{R}{G}",
        "translated {W}{U}{B}{R}{G}",
    ]) {
        mana(s, want);
    }
    for s in ["blues", "red more words", "mainboard"] {
        assert!(h::mana_label(s, |s| s).is_none());
    }
}
#[test]
fn testManaTokensBiColors() {
    for (s, want) in [
        "Blue White",
        "red-black",
        "White green",
        "// Black Blue",
        "(green|red)",
    ]
    .into_iter()
    .zip([
        "translated/translated {WU}",
        "translated/translated {BR}",
        "translated/translated {GW}",
        "translated/translated {UB}",
        "translated/translated {RG}",
    ]) {
        mana(s, want);
    }
    for (s, want) in ["{U} {W}", "{r}-{b}", "{W} {g}", "// {B} {U}", "({g}|{r})"]
        .into_iter()
        .zip([
            "translated/translated {WU}",
            "translated/translated {BR}",
            "translated/translated {GW}",
            "translated/translated {UB}",
            "translated/translated {RG}",
        ])
    {
        mana(s, want);
    }
    for (s, want) in [
        "{u} White",
        "{R}-black",
        "White {g}",
        "// {b} Blue",
        "(green|{r})",
    ]
    .into_iter()
    .zip([
        "translated/translated {WU}",
        "translated/translated {BR}",
        "translated/translated {GW}",
        "translated/translated {UB}",
        "translated/translated {RG}",
    ]) {
        mana(s, want);
    }
}
#[test]
fn testTokenBiColorSymbols() {
    for (s, want) in [
        "{WU}", "{UB}", "{BR}", "{GW}", "{RG}", "{WB}", "{UR}", "{BG}", "{RW}", "{GU}",
    ]
    .into_iter()
    .zip([
        "translated/translated {WU}",
        "translated/translated {UB}",
        "translated/translated {BR}",
        "translated/translated {GW}",
        "translated/translated {RG}",
        "translated/translated {WB}",
        "translated/translated {UR}",
        "translated/translated {BG}",
        "translated/translated {RW}",
        "translated/translated {GU}",
    ]) {
        mana(s, want);
    }
}
#[test]
fn testMultiColourOrColourlessManaTokensWillBeHandledSeparately() {
    for (s, want) in [
        "Blue Colourless",
        "Red Multicolour",
        "Colorless White",
        "// Multicolour ",
        "(green|Colourless)",
    ]
    .into_iter()
    .zip([
        "translated {U} // translated {C}",
        "translated {R} // translated {W}{U}{B}{R}{G}",
        "translated {C} // translated {W}",
        "translated {W}{U}{B}{R}{G}",
        "translated {G} // translated {C}",
    ]) {
        mana(s, want);
    }
}
#[test]
fn testCornerCasesWithSpecialMulticolourAndColorlessTokens() {
    for (s, want) in [
        "Colorless Colourless",
        "Multicolor Multicolour",
        "Colorless colourless",
    ]
    .into_iter()
    .zip([
        "translated {C}",
        "translated {W}{U}{B}{R}{G}",
        "translated {C}",
    ]) {
        mana(s, want);
    }
}
#[test]
fn testManaTokensRepeatedAreIgnored() {
    for (s, symbol) in [
        "Blue Blue",
        "red-red",
        "White white",
        "// black BLACK",
        "(Green|grEEn)",
    ]
    .into_iter()
    .zip(["{U}", "{R}", "{W}", "{B}", "{G}"])
    {
        mana(s, &format!("translated {symbol}"));
    }
    for (s, symbol) in ["{u} {u}", "{R}-{R}", "{w} {W}", "// {b} {B}", "({G}|{g})"]
        .into_iter()
        .zip(["{U}", "{R}", "{W}", "{B}", "{G}"])
    {
        mana(s, &format!("translated {symbol}"));
    }
}
