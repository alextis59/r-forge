use forge_native::recognizer::TokenKind as K;
fn as_card<'a>(t: &'a Option<Token<'static>>) -> Option<&'a CardToken<'static>> {
    match t {
        Some(Token::Card(c)) => Some(c),
        _ => None,
    }
}
fn card<'a>(t: &'a Option<Token<'static>>) -> &'a CardToken<'static> {
    as_card(t).unwrap()
}
#[test]
fn testRequestingCardWithRestrictionsOnDeckFormat() {
    let mut r = reader();
    let t = r.card("Ancestral Recall", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert_eq!(card(&t).paper.print.name, "Ancestral Recall");
    assert_eq!(r.preference(), Preference::Latest);
    assert_eq!(card(&t).paper.edition.code, "30A");
    assert!(!card(&t).explicit_set);
    r.limits.tiny_leaders = true;
    let t = r.card("Ancestral Recall", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert!(as_card(&t).is_some());
    assert!(
        t.as_ref()
            .and_then(|t| t.key())
            .and_then(|k| k.limited)
            .is_some()
    );
    assert_eq!(card(&t).status, Status::Banned);
    assert!(!card(&t).explicit_set);
}

#[test]
fn testCardRequestUnderGameConstraints() {
    let mut r = reader();
    const FORMAT_0: &[&str] = &[
        "RTR", "GTC", "DGM", "M14", "THS", "BNG", "JOU", "M15", "KTK", "FRF", "DTK", "ORI", "BFZ",
        "OGW", "SOI", "EMN", "KLD", "AER", "AKH", "HOU", "XLN", "RIX", "DOM", "M19", "G18", "GRN",
        "RNA", "WAR", "M20", "ELD", "THB", "IKO", "M21", "ZNR", "KHM", "STX", "AFR", "MID", "VOW",
    ];
    const FORMAT_1: &[&str] = &[
        "Balustrade Spy",
        "Bloodstained Mire",
        "Felidar Guardian",
        "Field of the Dead",
        "Flooded Strand",
        "Inverter of Truth",
        "Kethis, the Hidden Hand",
        "Leyline of Abundance",
        "Nexus of Fate",
        "Oko, Thief of Crowns",
        "Once Upon a Time",
        "Polluted Delta",
        "Smuggler's Copter",
        "Teferi, Time Raveler",
        "Undercity Informer",
        "Underworld Breach",
        "Uro, Titan of Nature's Wrath",
        "Veil of Summer",
        "Walking Ballista",
        "Wilderness Reclamation",
        "Windswept Heath",
        "Wooded Foothills",
    ];
    r.set_game_format(FORMAT_0, FORMAT_1, &[]);
    let t = r.card("4 ONS Bloodstained Mire", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::WrongSet);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().quantity(), 4);
    assert!(as_card(&t).and_then(|c| c.section).is_none());
    assert_eq!(card(&t).paper.print.name, "Bloodstained Mire");
    assert_eq!(card(&t).paper.edition.code, "ONS");
    assert_eq!(t.as_ref().unwrap().text(), "Bloodstained Mire [ONS] #313");
    assert!(card(&t).explicit_set);
    let t = r.card("4 Bloodstained Mire", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert_eq!(card(&t).status, Status::Banned);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().quantity(), 4);
    assert!(as_card(&t).and_then(|c| c.section).is_some());
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert_eq!(card(&t).paper.print.name, "Bloodstained Mire");
    assert_eq!(card(&t).paper.edition.code, "KTK");
    assert_eq!(t.as_ref().unwrap().text(), "Bloodstained Mire [KTK] #230");
    assert!(!card(&t).explicit_set);
}

#[test]
fn testGameFormatRestrictionsAlsoWithRestrictedCardList() {
    let mut r = reader();
    const FORMAT_0: &[&str] = &[
        "7ED", "9ED", "ORI", "M14", "M15", "6ED", "8ED", "M11", "3ED", "M10", "M12", "10E", "M13",
        "G18", "M21", "M20", "M19", "5ED", "2ED", "4ED", "LEB", "LEA", "5DN", "SOM", "KTK", "THS",
        "DIS", "JOU", "MOR", "TMP", "SOI", "FEM", "USG", "ALL", "ROE", "EXO", "TSP", "LRW", "TOR",
        "ALA", "RIX", "DGM", "DKA", "MBS", "AER", "RNA", "GTC", "CSP", "HML", "NPH", "OGW", "ZNR",
        "EMN", "UDS", "SHM", "BNG", "SOK", "EVE", "INV", "THB", "DOM", "NMS", "VIS", "WAR", "GRN",
        "PCY", "SCG", "MRD", "XLN", "ONS", "IKO", "MMQ", "CHK", "ULG", "AKH", "MIR", "ISD", "AVR",
        "KLD", "APC", "RTR", "WWK", "PLC", "HOU", "LEG", "AFR", "ARN", "ICE", "STX", "LGN", "ARB",
        "KHM", "CFX", "TSB", "ZEN", "ELD", "JUD", "GPT", "BFZ", "BOK", "DTK", "FRF", "FUT", "WTH",
        "ODY", "RAV", "ATQ", "DRK", "PLS", "STH", "DST", "TD2", "HA1", "ME4", "HA3", "HA2", "HA5",
        "HA4", "ME1", "ANB", "ME3", "KLR", "PZ2", "ANA", "PRM", "PZ1", "AJMP", "ME2", "TD1", "TD0",
        "TPR", "VMA", "AKR", "MBP", "PZEN", "PGTW", "PL21", "PFUT", "PWAR", "PAL01", "PJUD",
        "PAL00", "PTKDF", "PWOR", "PWP12", "PSTH", "POGW", "PFRF", "PG07", "PSUS", "PUST", "J18",
        "PWP10", "PAL02", "PAL03", "PWP11", "J19", "PGRN", "PM10", "PDP14", "PRTR", "PMPS06",
        "PBNG", "PJ21", "G09", "PNPH", "PM15", "PAL06", "G08", "PDST", "J20", "PMBS", "PMPS07",
        "PEXO", "PDOM", "PONS", "PRW2", "PMPS11", "PMPS", "PM19", "PWWK", "PCEL", "PAL04", "PAL05",
        "PMPS10", "PDTK", "PALP", "F10", "F04", "PMOR", "PAL99", "PEMN", "PCNS", "PPLC", "PRAV",
        "PPP1", "PI14", "PXLN", "PF20", "PTSP", "F05", "F11", "PSCG", "PBOOK", "F07", "F13",
        "PODY", "PM12", "P08", "PSS1", "P2HG", "P09", "PTOR", "PDP13", "F12", "F06", "PALA",
        "PXTC", "F02", "F16", "PHOU", "PSOM", "PI13", "PCON", "PDGM", "PIDW", "PMRD", "PRNA",
        "P9ED", "PHEL", "F17", "F03", "PURL", "F15", "F01", "PWOS", "PPC1", "PBOK", "PTMP", "PS19",
        "PS18", "PF19", "PGPT", "PCHK", "FNM", "F14", "PISD", "PAKH", "PDP15", "PRIX", "PS15",
        "PPCY", "OLGC", "OVNT", "PLGN", "PS14", "P03", "PDTP", "PM14", "FS", "PPLS", "MPR", "PKTK",
        "PS16", "PRWK", "PS17", "PBFZ", "PSS2", "PINV", "G03", "P8ED", "PARL", "P04", "P10",
        "PSDC", "JGP", "G99", "WW", "P11", "P05", "PDIS", "PROE", "PDP10", "F08", "P10E", "PELP",
        "PMH1", "P07", "P5DN", "PGRU", "SHC", "PM11", "P06", "PUSG", "PCMP", "PULG", "F09", "PUDS",
        "PARB", "DRC94", "PMPS09", "PORI", "J12", "G06", "PMMQ", "G07", "J13", "PMPS08", "PM20",
        "PSOI", "PJSE", "G05", "G11", "PNAT", "PSOK", "PEVE", "PRED", "G10", "G04", "PSHM", "PPRO",
        "PAPC", "PJJT", "ARENA", "PKLD", "G00", "J14", "PLGM", "P15A", "PCSP", "PWPN", "PJAS",
        "PWP21", "PWP09", "PDKA", "PNEM", "PPTK", "J15", "G01", "PG08", "PLRW", "PMEI", "PM13",
        "PHJ", "PGTC", "J17", "PRES", "PWCQ", "PJOU", "PDP12", "PAER", "PAVR", "PTHS", "G02",
        "J16", "PSUM", "PGPX", "UGF", "PSS3", "MM2", "MM3", "MB1", "A25", "2XM", "MMA", "PLIST",
        "CHR", "EMA", "IMA", "TSR", "UMA", "PUMA", "E02", "DPA", "ATH", "MD1", "GK1", "GK2", "CST",
        "BRB", "BTD", "DKM", "FVE", "V17", "V13", "STA", "MPS_RNA", "V16", "SLD", "V12", "CC1",
        "MPS_GRN", "DRB", "FVR", "SS3", "SS1", "MPS_AKH", "FVL", "V15", "MPS_KLD", "ZNE", "PDS",
        "SS2", "PD3", "SLU", "V14", "PD2", "EXP", "MPS_WAR", "DDQ", "DDE", "GS1", "DDS", "DDU",
        "DD1", "DDL", "DDF", "DDP", "DD2", "DDR", "DDH", "DDT", "DDK", "DDG", "DDC", "DDM", "DDJ",
        "DDO", "GVL", "JVC", "DDI", "DVD", "DDN", "EVG", "DDD", "C18", "C19", "C21", "C20", "C13",
        "CMA", "C14", "C15", "KHC", "ZNC", "AFC", "C17", "C16", "COM", "CM1", "CM2", "PO2", "S99",
        "W16", "W17", "S00", "PTK", "CP3", "POR", "CP1", "CP2", "CMR", "MH2", "H1R", "CNS", "BBD",
        "MH1", "CN2", "JMP", "PCA", "GNT", "ARC", "GN2", "PC2", "E01", "HOP", "PLG20", "PLG21",
        "CC2", "MID", "MIC", "VOW", "VOC",
    ];
    const FORMAT_1: &[&str] = &[
        "Ancestral Recall",
        "Balance",
        "Black Lotus",
        "Brainstorm",
        "Chalice of the Void",
        "Channel",
        "Demonic Consultation",
        "Demonic Tutor",
        "Dig Through Time",
        "Flash",
        "Gitaxian Probe",
        "Golgari Grave-Troll",
        "Gush",
        "Imperial Seal",
        "Karn, the Great Creator",
        "Library of Alexandria",
        "Lion's Eye Diamond",
        "Lodestone Golem",
        "Lotus Petal",
        "Mana Crypt",
        "Mana Vault",
        "Memory Jar",
        "Mental Misstep",
        "Merchant Scroll",
        "Mind's Desire",
        "Monastery Mentor",
        "Mox Emerald",
        "Mox Jet",
        "Mox Pearl",
        "Mox Ruby",
        "Mox Sapphire",
        "Mystic Forge",
        "Mystical Tutor",
        "Narset, Parter of Veils",
        "Necropotence",
        "Ponder",
        "Sol Ring",
        "Strip Mine",
        "Thorn of Amethyst",
        "Time Vault",
        "Time Walk",
        "Timetwister",
        "Tinker",
        "Tolarian Academy",
        "Treasure Cruise",
        "Trinisphere",
        "Vampiric Tutor",
        "Wheel of Fortune",
        "Windfall",
        "Yawgmoth's Will",
    ];
    r.set_game_format(FORMAT_0, &["Adriana's Valor; Advantageous Proclamation; Assemble the Rank and Vile; Backup Plan; Brago's Favor; Double Stroke; Echoing Boon; Emissary's Ploy; Hired Heist; Hold the Perimeter; Hymn of the Wilds; Immediate Action; Incendiary Dissent; Iterative Analysis; Muzzio's Preparations; Natural Unity; Power Play; Secret Summoning; Secrets of Paradise; Sentinel Dispatch; Sovereign's Realm; Summoner's Bond; Unexpected Potential; Weight Advantage; Worldknit; Amulet of Quoz; Bronze Tablet; Contract from Below; Darkpact; Demonic Attorney; Jeweled Bird; Rebirth; Tempest Efreet; Timmerian Fiends; Chaos Orb; Falling Star; Shahrazad; Cleanse; Crusade; Imprison; Invoke Prejudice; Jihad; Pradesh Gypsies; Stone-Throwing Devils"], FORMAT_1);
    assert_eq!(r.preference(), Preference::Latest);
    let t = r.card("Ancestral Recall", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Ancestral Recall");
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert_eq!(card(&t).paper.edition.code, "VMA");
    assert!(!card(&t).explicit_set);
    let t = r.card("4x Ancestral Recall", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert_eq!(card(&t).status, Status::Restricted);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Ancestral Recall");
    assert_eq!(t.as_ref().unwrap().quantity(), 4);
    assert_eq!(card(&t).paper.edition.code, "VMA");
    assert!(!card(&t).explicit_set);
}

#[test]
fn testSettingPartialConstraintsOnGameFormatsAreStillApplied() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    r.set_game_format(&[], &[], &["Viashino Sandstalker"]);
    let t = r.card("Viashino Sandstalker", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Viashino Sandstalker");
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert_eq!(card(&t).paper.edition.code, "PLST");
    assert!(!card(&t).explicit_set);
    let t = r.card("4x Viashino Sandstalker", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert_eq!(card(&t).status, Status::Restricted);
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Viashino Sandstalker");
    assert_eq!(t.as_ref().unwrap().quantity(), 4);
    assert_eq!(card(&t).paper.edition.code, "PLST");
    assert!(!card(&t).explicit_set);
    let t = r.card("Squandered Resources", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Squandered Resources");
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert_eq!(card(&t).paper.edition.code, "VIS");
    assert!(!card(&t).explicit_set);
    r.set_game_format(&["MIR", "VIS", "WTH"], &[], &[]);
    let t = r.card("4x Viashino Sandstalker", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Viashino Sandstalker");
    assert_eq!(t.as_ref().unwrap().quantity(), 4);
    assert_eq!(card(&t).paper.edition.code, "VIS");
    assert!(!card(&t).explicit_set);
    r.set_game_format(&[], &["Squandered Resources"], &[]);
    let t = r.card("4x Viashino Sandstalker", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Viashino Sandstalker");
    assert_eq!(t.as_ref().unwrap().quantity(), 4);
    assert_eq!(card(&t).paper.edition.code, "PLST");
    assert!(!card(&t).explicit_set);
    let t = r.card("Squandered Resources", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert!(
        t.as_ref()
            .and_then(|t| t.key())
            .and_then(|k| k.limited)
            .is_some()
    );
    assert_eq!(card(&t).status, Status::Banned);
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Squandered Resources");
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert_eq!(card(&t).paper.edition.code, "VIS");
    assert!(!card(&t).explicit_set);
    r.set_game_format(&["MIR", "VIS", "WTH"], &[], &["Viashino Sandstalker"]);
    let t = r.card("4x Viashino Sandstalker", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert_eq!(card(&t).status, Status::Restricted);
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Viashino Sandstalker");
    assert_eq!(t.as_ref().unwrap().quantity(), 4);
    assert_eq!(card(&t).paper.edition.code, "VIS");
    assert!(!card(&t).explicit_set);
}

#[test]
fn testCardMatchWithDateANDGameFormatConstraints() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    let t = r.card("2x Lightning Dragon", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert_eq!(card(&t).paper.print.name, "Lightning Dragon");
    assert_eq!(card(&t).paper.edition.code, "VMA");
    assert!(!card(&t).explicit_set);
    r.limits.before = Some("2000-01-01");
    r.set_game_format(&["USG", "ULG", "UDS"], &[], &[]);
    let t = r.card("2x Lightning Dragon|USG", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert_eq!(card(&t).paper.print.name, "Lightning Dragon");
    assert_eq!(card(&t).paper.edition.code, "USG");
    assert!(card(&t).explicit_set);
    let t = r.card("2x Lightning Dragon", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Lightning Dragon");
    assert_eq!(card(&t).paper.edition.code, "USG");
    assert!(!card(&t).explicit_set);
    r.limits.before = Some("1998-01-01");
    let t = r.card("2x Lightning Dragon|USG", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::AfterCutoff);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert!(card(&t).explicit_set);
    let t = r.card("2x Lightning Dragon", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::AfterCutoff);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Lightning Dragon [USG] #202");
    assert!(!card(&t).explicit_set);
    r.limits.before = Some("2015-01-01");
    r.set_game_format(&["ULG", "UDS"], &[], &[]);
    let t = r.card("2x Lightning Dragon|USG", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::WrongSet);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert!(card(&t).explicit_set);
    let t = r.card("2x Lightning Dragon", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::WrongSet);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert!(!card(&t).explicit_set);
    r.limits.before = Some("2015-01-01");
    r.set_game_format(&["VMA", "ULG", "UDS"], &[], &[]);
    let t = r.card("2x Lightning Dragon", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Lightning Dragon");
    assert_eq!(card(&t).paper.edition.code, "VMA");
    assert!(!card(&t).explicit_set);
}

#[test]
fn testCardMatchWithDateANDdeckFormatConstraints() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    let t = r.card("Flash", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert_eq!(card(&t).paper.print.name, "Flash");
    assert_eq!(card(&t).paper.edition.date, latest_date("Flash"));
    assert!(!card(&t).explicit_set);
    r.limits.before = Some("2012-01-01");
    r.limits.tiny_leaders = true;
    let t = r.card("Flash", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Flash [6ED] #67");
    assert!(
        t.as_ref()
            .and_then(|t| t.key())
            .and_then(|k| k.limited)
            .is_some()
    );
    assert_eq!(card(&t).status, Status::Banned);
    assert!(!card(&t).explicit_set);
    let t = r.card("2x Cancel", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Cancel");
    assert_eq!(card(&t).paper.edition.code, "M12");
    assert!(!card(&t).explicit_set);
    let t = r.card("2x Cancel|M21", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::AfterCutoff);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Cancel [M21] #46");
    assert!(card(&t).explicit_set);
}

#[test]
fn testCardMatchWithGameANDdeckFormatConstraints() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    let t = r.card("Flash", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert_eq!(card(&t).paper.print.name, "Flash");
    assert_eq!(card(&t).paper.edition.date, latest_date("Flash"));
    assert!(!card(&t).explicit_set);
    r.set_game_format(&["MIR", "VIS", "WTH"], &[], &[]);
    r.limits.tiny_leaders = true;
    let t = r.card("Flash", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Flash [MIR] #66");
    assert!(
        t.as_ref()
            .and_then(|t| t.key())
            .and_then(|k| k.limited)
            .is_some()
    );
    assert_eq!(card(&t).status, Status::Banned);
    assert!(!card(&t).explicit_set);
    let t = r.card("2x Femeref Knight", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Femeref Knight");
    assert_eq!(card(&t).paper.edition.code, "MIR");
    assert!(!card(&t).explicit_set);
    let t = r.card("2x Incinerate", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert_eq!(t.as_ref().unwrap().quantity(), 2);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Incinerate");
    assert_eq!(card(&t).paper.edition.code, "MIR");
    assert!(!card(&t).explicit_set);
    let t = r.card("Noble Elephant", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Noble Elephant [MIR] #30");
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(
        t.as_ref()
            .and_then(|t| t.key())
            .and_then(|k| k.limited)
            .is_some()
    );
    assert_eq!(card(&t).status, Status::Banned);
    assert!(!card(&t).explicit_set);
    let t = r.card("Incinerate|ICE", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::WrongSet);
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Incinerate [ICE] #194");
    assert!(card(&t).explicit_set);
}

#[test]
fn testCardMatchWitDateANDgameANDdeckFormatConstraints() {
    let mut r = reader();
    assert_eq!(r.preference(), Preference::Latest);
    let t = r.card("Flash", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().quantity(), 1);
    assert_eq!(card(&t).paper.print.name, "Flash");
    assert_eq!(card(&t).paper.edition.date, latest_date("Flash"));
    assert!(!card(&t).explicit_set);
    r.set_game_format(&["MIR", "VIS", "WTH"], &[], &[]);
    r.limits.tiny_leaders = true;
    r.limits.before = Some("1999-03-01");
    let t = r.card("Flash", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Flash [MIR] #66");
    assert!(as_card(&t).and_then(|c| c.section).is_some());
    assert!(
        t.as_ref()
            .and_then(|t| t.key())
            .and_then(|k| k.limited)
            .is_some()
    );
    assert_eq!(card(&t).status, Status::Banned);
    assert!(!card(&t).explicit_set);
    let t = r.card("Ardent Militia", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Limited);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Ardent Militia [WTH] #5");
    assert_eq!(card(&t).section.unwrap(), Section::Main);
    assert!(
        t.as_ref()
            .and_then(|t| t.key())
            .and_then(|k| k.limited)
            .is_some()
    );
    assert_eq!(card(&t).status, Status::Banned);
    assert!(!card(&t).explicit_set);
    let t = r.card("Buried Alive|UMA", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::WrongSet);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Buried Alive [UMA] #88");
    assert!(card(&t).explicit_set);
    let t = r.card("Buried Alive", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::Legal);
    assert!(as_card(&t).is_some());
    assert_eq!(card(&t).paper.print.name, "Buried Alive");
    assert_eq!(card(&t).paper.edition.code, "WTH");
    assert!(!card(&t).explicit_set);
    r.limits.before = Some("1997-03-01");
    let t = r.card("Buried Alive", None);
    assert!(t.as_ref().is_some());
    assert_eq!(t.as_ref().unwrap().kind(), K::AfterCutoff);
    assert!(as_card(&t).is_some());
    assert_eq!(t.as_ref().unwrap().text(), "Buried Alive [WTH] #63");
    assert!(!card(&t).explicit_set);
}
