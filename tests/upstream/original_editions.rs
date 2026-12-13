use super::print_database;
use forge_native::printing::{Preference, Selection};

fn check(preference: Preference, editions: [&str; 5]) {
    let db = print_database();
    let names = [
        "Shivan Dragon",
        "Animate Wall",
        "Balance",
        "Blessing",
        "Force of Will",
    ];
    let mut pool = Vec::new();
    for (name, expected) in names.into_iter().zip(editions) {
        let p = db
            .select(
                name,
                Selection {
                    preference: Some(preference),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(p.edition.code, expected, "{name}");
        pool.push(p.print);
    }
    assert_eq!(db.latest_original_edition(pool).code, "ALL");
}
#[test]
fn testGetTheLatestOfAllTheOriginalEditionsOfCardsInPoolWithLatestArtSets() {
    check(Preference::Latest, ["FDN", "30A", "30A", "30A", "SOA"]);
}
#[test]
fn testGetTheLatestOfAllTheOriginalEditionsOfCardsInPoolWithOriginalSets() {
    check(Preference::Original, ["LEA", "LEA", "LEA", "LEA", "ALL"]);
}
