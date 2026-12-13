use super::print_database;
use forge_native::printing::{Preference, lazy::LazyPrintDb};

#[test]
fn testLoadAndGetBorrowing100_000ArrowsCardFromAllEditions() {
    let name = "Borrowing 100,000 Arrows";
    let mut db = LazyPrintDb::new(print_database());
    assert_eq!(db.preference, Preference::Latest);
    assert!(!db.contains(name));
    db.load(name, None);
    let p = db.get_card(name).unwrap();
    assert_eq!(
        (p.print.name.as_str(), p.edition.code.as_str()),
        (name, "PLST")
    );
    for set in ["PTK", "ME3", "C13", "CMA", "A25", "PLST"] {
        let p = db.get_card(&format!("{name}|{set}")).unwrap();
        assert_eq!(
            (p.print.name.as_str(), p.edition.code.as_str()),
            (name, set)
        );
    }
}
#[test]
fn testLoadAndGetAinokBondKinFromKTKWithCaseInsensitiveCardName() {
    let name = "aiNOk Bond-kin";
    let mut db = LazyPrintDb::new(print_database());
    assert_eq!(db.preference, Preference::Latest);
    assert!(!db.contains(name));
    db.load(name, Some("KTK"));
    let p = db.get_card(name).unwrap();
    assert_eq!(
        (p.print.name.as_str(), p.edition.code.as_str()),
        ("Ainok Bond-Kin", "KTK")
    );
    assert!(print_database().edition("IMA").is_some());
    assert!(
        db.from_set("Ainok Bond-Kin", "IMA", None, None, false)
            .is_none()
    );
    assert_eq!(
        db.get_card(&format!("{name}|IMA")).unwrap().edition.code,
        "KTK"
    );
}
#[test]
fn tesLoadAndGetAetherVialWithWrongCase() {
    let mut db = LazyPrintDb::new(print_database());
    assert!(!db.contains("AEther vial"));
    db.load("AEther vial", None);
    assert_eq!(
        db.get_card("AEther vial").unwrap().print.name,
        "Aether Vial"
    );
}
#[test]
fn tesLoadAndGetUnsupportedCardHavingWrongSetCode() {
    let name = "Dominating Licid";
    let mut db = LazyPrintDb::new(print_database());
    assert!(!db.contains(name));
    db.load(name, Some("AA"));
    let p = db.get_card(name).unwrap();
    assert_eq!(
        (
            p.print.name.as_str(),
            p.edition.code.as_str(),
            p.print.rarity
        ),
        (name, "EXO", 'R')
    );
}
