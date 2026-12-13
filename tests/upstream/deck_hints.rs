//! Port of forge.item.DeckHintsTest using the same pinned card scripts.
use super::{card_database, list_file};
use forge_native::deck_hints::{HintCard, HintIndex, HintType};
fn read(name: &str) -> HintCard<'static> {
    HintCard::read(card_database().get(name).unwrap())
}
fn index() -> HintIndex<'static> {
    // The Java fixture initializes GuiBase only and has no loaded StaticData token database.
    HintIndex::new(&list_file("TypeLists.txt"), None)
}
#[test]
fn test() {
    let c = read("Griffin Rider");
    assert_eq!(c.name(), "Griffin Rider");
    let h = c.hints.unwrap();
    assert!(h.is_valid());
    let pool = [read("Assault Griffin"), read("Auramancer")];
    let result = h.filter(&pool, &index());
    assert_eq!(result.len(), 1);
    assert_eq!(pool[result[0]].name(), "Assault Griffin");
}
#[test]
fn testCards() {
    let c = read("Throne of Empires");
    assert_eq!(c.name(), "Throne of Empires");
    let h = c.hints.unwrap();
    assert!(h.is_valid());
    let pool = ["Assault Griffin", "Scepter of Empires", "Crown of Empires"].map(read);
    assert_eq!(h.filter(&pool, &index()).len(), 2);
}
#[test]
fn testKeywords() {
    let h = read("Mwonvuli Beast Tracker").hints.unwrap();
    assert!(h.is_valid());
    let pool = ["Acidic Slime", "Ajani's Sunstriker"].map(read);
    assert_eq!(h.filter(&pool, &index()).len(), 1);
}
#[test]
fn testColor() {
    let h = read("Wurm's Tooth").needs.unwrap();
    assert!(h.is_valid());
    let pool = ["Llanowar Elves", "Unsummon"].map(read);
    assert_eq!(h.filter(&pool, &index()).len(), 1);
}
#[test]
fn testNoFilter() {
    let c = read("Assault Griffin");
    assert_eq!(c.name(), "Assault Griffin");
    assert!(c.hints.is_none());
}
#[test]
fn testMultiple() {
    let h = read("Ruination Guide").hints.unwrap();
    assert!(h.is_valid());
    let pool = [
        "Assault Griffin",
        "Breaker of Armies",
        "Benthic Infiltrator",
    ]
    .map(read);
    let hits = h.filter_by_type(&pool, &index());
    assert_eq!(hits[&HintType::Keyword].len(), 1);
    assert_eq!(hits[&HintType::Color].len(), 1);
}
#[test]
fn testDeckHasAbility() {
    let c = read("Kozilek's Channeler");
    assert!(c.has.is_some());
    let h = read("Kozilek's Pathfinder").hints.unwrap();
    assert_eq!(h.filter(&[c, read("Assault Griffin")], &index()).len(), 1);
}
