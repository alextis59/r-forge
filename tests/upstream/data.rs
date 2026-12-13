use super::{card_database, list_file};
use forge_native::ai_lists::{Pair, ROLES, fields};
use std::collections::HashSet;
#[test]
fn roleFileUsesKnownRolesAndRealCards() {
    let catalog = card_database();
    for line in list_file("ai-card-roles.txt").lines() {
        let f = fields(line);
        if f.is_empty() {
            continue;
        }
        assert!(
            f.len() >= 2 && ROLES.contains(&f[0].to_ascii_uppercase().as_str()),
            "{line}"
        );
        for name in &f[1..] {
            assert!(catalog.contains_printed_name(name), "{name}");
        }
    }
}
#[test]
fn comboFileHasRealCardsAndNoBracketDuplicates() {
    let catalog = card_database();
    let mut seen = HashSet::new();
    for source in ["commander-bracket-combos.txt", "ai-commander-combos.txt"] {
        for line in list_file(source).lines() {
            let f = fields(line);
            if f.is_empty() {
                continue;
            }
            assert!(f.len() >= 3);
            let p = Pair::new(f[1], f[2]);
            let (a, b) = p.key();
            let fresh = seen.insert((a.to_string(), b.to_string()));
            if source == "ai-commander-combos.txt" {
                assert!(fresh, "{line}");
                assert!(
                    catalog.contains_printed_name(f[1]) && catalog.contains_printed_name(f[2]),
                    "{line}"
                );
            }
        }
    }
}
