use super::evaluation_card as card;
use forge_native::{
    deck_plan::{DeckPlan, Setting},
    game::Player,
};

fn deck() -> Player<'static> {
    let mut p = Player::default();
    for (name, count) in [
        ("Replenish", 4),
        ("Intuition", 3),
        ("Attunement", 4),
        ("Opalescence", 3),
        ("Parallax Wave", 4),
        ("Decree of Silence", 3),
        ("Seal of Cleansing", 2),
        ("Abeyance", 2),
        ("Frantic Search", 3),
        ("Swords to Plowshares", 4),
        ("Island", 8),
    ] {
        p.library.extend(std::iter::repeat_n(card(name), count));
    }
    p.deck_plan = DeckPlan::read(p.library.iter(), Setting::Auto);
    p
}
#[test]
fn theDeckIsReadAsAReplenishCombo() {
    assert!(deck().deck_plan.replenish.strength > 0);
}
#[test]
fn replenishWaitsForAGraveyardWorthIt() {
    let mut p = deck();
    p.hand.push(card("Replenish"));
    assert!(p.deck_plan.replenish.must_wait(&p, &p.hand[0]));
    p.graveyard.push(card("Parallax Wave"));
    assert!(p.deck_plan.replenish.must_wait(&p, &p.hand[0]));
    p.graveyard.push(card("Opalescence"));
    assert!(!p.deck_plan.replenish.must_wait(&p, &p.hand[0]));
}
#[test]
fn intuitionAsksForThreeDifferentEnchantments() {
    let mut p = deck();
    p.hand.push(card("Replenish"));
    let chosen = p
        .deck_plan
        .replenish
        .tutor_picks(&p, &p.library, 3)
        .unwrap();
    assert_eq!(chosen.len(), 3);
    let names: std::collections::BTreeSet<_> = chosen
        .iter()
        .map(|&i| {
            assert!(p.library[i].has_type("Enchantment"));
            p.library[i].name
        })
        .collect();
    assert_eq!(names.len(), 3);
}
#[test]
fn aSingleCardTutorFetchesReplenishFirstThenAnEnchantment() {
    let mut p = deck();
    let pick = |p: &Player| p.deck_plan.replenish.tutor_picks(p, &p.library, 1).unwrap()[0];
    assert_eq!(p.library[pick(&p)].name, "Replenish");
    p.hand.push(card("Replenish"));
    assert!(p.library[pick(&p)].has_type("Enchantment"));
}
#[test]
fn discardsThrowAwayEnchantmentsAndKeepReplenish() {
    let mut p = deck();
    p.hand
        .extend(["Replenish", "Opalescence", "Island"].map(card));
    assert_eq!(
        p.deck_plan.replenish.preferred_discards(&p, &p.hand, 1),
        Some(vec![1])
    );
}
