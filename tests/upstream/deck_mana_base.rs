use super::{card_database, print_database};
use forge_native::{deck_mana_base::ManaBase, printing::Paper};

type Pool = Vec<Paper<'static>>;
fn add(deck: &mut Pool, name: &str, n: usize) {
    deck.extend(std::iter::repeat_n(
        print_database().request(name).unwrap(),
        n,
    ));
}
fn deck(items: &[(&str, usize)]) -> Pool {
    let mut deck = vec![];
    for &(name, n) in items {
        add(&mut deck, name, n);
    }
    deck
}
fn control() -> Pool {
    deck(&[
        ("Creeping Tar Pit", 4),
        ("Drowned Catacomb", 4),
        ("Misty Rainforest", 4),
        ("Island", 8),
        ("Swamp", 4),
        ("Jace Beleren", 4),
        ("Sea Gate Oracle", 4),
        ("Inquisition of Kozilek", 4),
        ("Brainstorm", 4),
        ("Counterspell", 4),
        ("Explore", 3),
        ("Dark Ritual", 4),
        ("Fatal Push", 3),
        ("Opt", 2),
    ])
}
fn ramp() -> Pool {
    deck(&[
        ("Urza's Mine", 4),
        ("Urza's Tower", 4),
        ("Urza's Power Plant", 4),
        ("Forest", 6),
        ("Chromatic Star", 4),
        ("Chromatic Sphere", 3),
        ("Ancient Stirrings", 4),
        ("Karn Liberated", 2),
        ("Wurmcoil Engine", 4),
        ("Mind Stone", 4),
        ("Wayfarer's Bauble", 4),
        ("Oblivion Stone", 3),
    ])
}
fn analyze(pool: &[Paper<'static>]) -> ManaBase<'static> {
    ManaBase::new(pool, card_database(), print_database(), true).unwrap()
}
fn dead(pool: &ManaBase<'static>) -> Vec<&'static str> {
    pool.uncastable()
        .into_iter()
        .map(|p| p.print.name.as_str())
        .collect()
}
#[test]
fn landsOfBlueAndBlackMakeNoGreen() {
    assert_eq!(analyze(&control()).land_colors(), 2 | 4);
}
#[test]
fn aFetchLandFindsOnlyWhatIsInTheDeck() {
    let mut pool = control();
    assert_eq!(analyze(&pool).land_colors() & 16, 0);
    add(&mut pool, "Forest", 1);
    assert_eq!(analyze(&pool).land_colors() & 16, 16);
}
#[test]
fn detectsTheSpellsItCannotCast() {
    assert_eq!(dead(&analyze(&control())), ["Explore"]);
}
#[test]
fn swapsAFewStraySpellsForWhatTheDeckCanCast() {
    let pool = control();
    let mut a = analyze(&pool);
    let mut side = vec![];
    assert!(a.fix(&mut side) > 0);
    assert_eq!(a.main().count(), pool.len());
    assert!(a.uncastable().is_empty());
    assert!(!a.main().any(|c| c.print.name == "Explore"));
    assert_eq!(side.iter().filter(|c| c.print.name == "Explore").count(), 3);
}
#[test]
fn aDeckThatIsFineIsLeftAlone() {
    let mut pool = control();
    pool.retain(|c| c.print.name != "Explore");
    add(&mut pool, "Island", 3);
    let mut a = analyze(&pool);
    let before: Vec<_> = a.main().collect();
    assert_eq!(a.fix(&mut vec![]), 0);
    assert_eq!(a.main().collect::<Vec<_>>(), before);
}
#[test]
fn aColourThatManySpellsNeedGetsLandsInsteadOfBeingDropped() {
    let mut pool = control();
    pool.retain(|c| !matches!(c.print.name.as_str(), "Opt" | "Fatal Push"));
    add(&mut pool, "Explore", 4);
    add(&mut pool, "Rampant Growth", 1);
    let mut a = analyze(&pool);
    a.fix(&mut vec![]);
    assert_eq!(a.main().count(), pool.len());
    assert!(a.uncastable().is_empty());
    assert_eq!(a.main().filter(|c| c.print.name == "Explore").count(), 7);
    assert!(a.main().filter(|c| c.print.name == "Forest").count() >= 3);
}
#[test]
fn aManaCreatureThatCanBeCastMakesItsColourAvailable() {
    let mut pool = deck(&[
        ("Island", 12),
        ("Birds of Paradise", 4),
        ("Explore", 4),
        ("Brainstorm", 4),
    ]);
    assert_eq!(analyze(&pool).uncastable().len(), 2);
    add(&mut pool, "Forest", 4);
    assert!(analyze(&pool).uncastable().is_empty());
}
#[test]
fn colourlessCostsNeedColourlessLands() {
    let mut pool = deck(&[("Island", 12), ("Thought-Knot Seer", 4), ("Brainstorm", 4)]);
    assert_eq!(analyze(&pool).uncastable().len(), 1);
    add(&mut pool, "Eldrazi Temple", 4);
    assert!(analyze(&pool).uncastable().is_empty());
}
#[test]
fn anyColorLandsMakeEveryColour() {
    assert!(
        analyze(&deck(&[
            ("Mana Confluence", 4),
            ("Island", 8),
            ("Explore", 4),
            ("Lightning Bolt", 4)
        ]))
        .uncastable()
        .is_empty()
    );
}
#[test]
fn cardsTheAiNeverPlaysAreCountedAsDead() {
    let names = dead(&analyze(&ramp()));
    assert!(names.contains(&"Chromatic Star") && names.contains(&"Chromatic Sphere"));
    assert!(!names.contains(&"Mind Stone"));
}
#[test]
fn fixSwapsThemForCardsTheAiPlaysAndKeepsTheSize() {
    let pool = ramp();
    let mut a = analyze(&pool);
    a.fix(&mut vec![]);
    assert_eq!(a.main().count(), pool.len());
    assert!(
        !a.main()
            .any(|c| matches!(c.print.name.as_str(), "Chromatic Star" | "Chromatic Sphere"))
    );
    assert!(a.uncastable().is_empty());
}
