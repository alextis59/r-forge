use forge_native::ai_lists::*;
fn roles(text: &str) -> AiLists {
    AiLists::parse(text, [])
}
#[test]
fn rolesAreReadIgnoringCaseAccentsAndSpaces() {
    let l = roles("# a comment\n\nbig_target | Griselbrand | Éomer,  Marshal   # trailing comment");
    for name in ["griselbrand", "Eomer, Marshal"] {
        assert!(l.has("BIG_TARGET", Some(name)));
    }
    assert!(!l.has("BIG_TARGET", Some("Emrakul")));
    assert!(!l.has("BIG_TARGET", None));
    assert_eq!(l.names("OVERRUN").count(), 0);
}
#[test]
fn roleKeyAcceptsDashesAndCase() {
    let l = roles("Big-Target | Griselbrand\nSTORM PAYOFF | Tendrils of Agony");
    assert!(l.has("BIG_TARGET", Some("Griselbrand")));
    assert!(l.has("STORM_PAYOFF", Some("Tendrils of Agony")));
}
#[test]
fn unknownRolesAndMalformedLinesAreIgnored() {
    let l = roles(
        "not_a_role | Griselbrand\nbig_target\nbig_target | \nbig_target | Archon of Cruelty",
    );
    assert_eq!(l.names("BIG_TARGET").count(), 1);
    assert!(l.has("BIG_TARGET", Some("Archon of Cruelty")));
}
#[test]
fn aRoleCanBeSplitOverSeveralLines() {
    let l = roles("big_target | Griselbrand\nbig_target | Archon of Cruelty");
    assert_eq!(l.names("BIG_TARGET").count(), 2);
}
#[test]
fn missingFilesGiveEmptyLists() {
    let missing =
        std::env::temp_dir().join(format!("absent-forge-role-list-{}", std::process::id()));
    for files in [
        ListFiles::new(None, vec![]),
        ListFiles::new(Some(missing.clone()), vec![missing]),
    ] {
        let l = files.get();
        assert_eq!(l.names("BIG_TARGET").count(), 0);
        assert_eq!(l.pair_count(), 0);
    }
}
const PAIR: &str = "early_game | Palinchron | Peregrine Drake";
#[test]
fn pairsAreDedupedAcrossFilesInEitherOrder() {
    let l = AiLists::parse(
        "",
        [
            &format!("{PAIR}\nlate_game | Thassa's Oracle | Demonic Consultation"),
            "early_game | peregrine drake | PALINCHRON\nearly_game | Devoted Druid | Melira, Sylvok Outcast",
        ],
    );
    assert_eq!(l.pair_count(), 3);
}
#[test]
fn theFirstFileWinsADuplicate() {
    let l = AiLists::parse("", [PAIR, "late_game | Peregrine Drake | Palinchron"]);
    let p = l.combos_in(&deck_keys(["Palinchron", "Peregrine Drake"]));
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].first, "Palinchron");
}
#[test]
fn aPairNeedsBothCardsAndIsFoundOnce() {
    let l = AiLists::parse("", [PAIR]);
    assert!(l.combos_in(&deck_keys(["Palinchron"])).is_empty());
    assert_eq!(
        l.combos_in(&deck_keys(["Peregrine Drake", "Palinchron", "Island"]))
            .len(),
        1
    );
}
#[test]
fn malformedPairsAreIgnored() {
    let l = AiLists::parse(
        "",
        [
            "early_game | Palinchron\nearly_game | Same | same\nearly_game |  | Peregrine Drake\ngarbage",
        ],
    );
    assert_eq!(l.pair_count(), 0);
}
#[test]
fn facesOfADoubleFacedOrSplitCardMatch() {
    let l = AiLists::parse("", ["early_game | Fire | Thassa's Oracle"]);
    let k = deck_keys(["Fire // Ice", "Thassa's Oracle"]);
    for n in ["fire // ice", "fire", "ice"] {
        assert!(k.contains(n));
    }
    assert_eq!(l.combos_in(&k).len(), 1);
}
#[test]
fn normalizeIsStable() {
    assert_eq!(normalize("  Éomer,   Marshal "), "eomer, marshal");
    assert_eq!(normalize("Lim-Dûl's Vault"), "lim-dul's vault");
    assert_eq!(deck_keys(["A // B"]).len(), 3);
}
#[test]
fn reloadReadsTheFilesAgain() {
    let path = std::env::temp_dir().join(format!("forge-roles-{}.txt", std::process::id()));
    std::fs::write(&path, "big_target | Griselbrand").unwrap();
    let mut files = ListFiles::new(Some(path.clone()), vec![]);
    assert!(files.get().has("BIG_TARGET", Some("Griselbrand")));
    std::fs::write(&path, "big_target | Archon of Cruelty").unwrap();
    assert!(files.get().has("BIG_TARGET", Some("Griselbrand")));
    files.reload();
    assert!(!files.get().has("BIG_TARGET", Some("Griselbrand")));
    assert!(files.get().has("BIG_TARGET", Some("Archon of Cruelty")));
    std::fs::remove_file(path).unwrap();
}
