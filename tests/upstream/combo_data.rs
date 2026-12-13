use super::*;
use forge_native::combo_catalog::Catalog;
use std::collections::HashSet;
#[test]
fn everyLineIsAComboWithRealCardsAndNoRepeat() {
    let text = list_file("ai-combos.txt");
    assert!(!text.is_empty());
    let cat = Catalog::parse(&text);
    assert!(cat.problems.is_empty(), "{:?}", cat.problems);
    let mut names = HashSet::new();
    let mut sets = HashSet::new();
    for e in &cat.entries {
        assert!(names.insert(e.name.to_lowercase()));
        let mut sorted = e.specs.clone();
        sorted.sort();
        assert!(sets.insert(sorted.join("|").to_lowercase()));
        for card in e.specs.iter().flat_map(|s| s.split(" / ")) {
            assert!(
                card_database().contains_printed_name(card.trim()),
                "{}: {card}",
                e.name
            );
        }
    }
}
