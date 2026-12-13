use super::{card_database, list_file};
use forge_native::ai_lists::fields;
#[test]
fn bracketCardNamesResolveInDatabase() {
    let catalog = card_database();
    for source in [
        "gamechangers.txt",
        "mass-land-denial.txt",
        "extra-turns.txt",
        "chained-extra-turns.txt",
        "commander-bracket-combos.txt",
    ] {
        let text = list_file(source);
        for (n, line) in text.lines().enumerate() {
            let f = fields(line);
            if f.is_empty() {
                continue;
            }
            let cols = if source == "commander-bracket-combos.txt" {
                assert!(f.len() >= 3);
                &f[1..3]
            } else {
                &f[..1]
            };
            for name in cols {
                assert!(catalog.get(name).is_some(), "{source}:{} {name}", n + 1);
            }
        }
    }
}
