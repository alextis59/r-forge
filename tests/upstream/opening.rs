use forge_native::opening_hand::Archetype;
use forge_native::opening_hand::{Archetype::*, HandCard, Library, at_least};

macro_rules! card {
    ($name:literal) => {
        include_str!(concat!("../../fixtures/cards/", $name, ".txt"))
    };
}
const ISLAND: &str = card!("island");
const MOUNTAIN: &str = card!("mountain");
const BEARS: &str = card!("grizzly_bears");
const GIANT: &str = card!("hill_giant");
const SHOCK: &str = card!("shock");
const AIR: &str = card!("air_elemental");
fn read(s: &str) -> HandCard<'_> {
    HandCard::from_script(s).unwrap()
}
fn library() -> Library {
    Library::new(
        [(ISLAND, 9), (MOUNTAIN, 8), (BEARS, 20)]
            .into_iter()
            .flat_map(|(script, n)| std::iter::repeat_n(read(script), n)),
    )
}
fn keeps(plan: Archetype, play: bool, hand: &[&str]) -> bool {
    library().keep(
        &hand.iter().map(|s| read(s)).collect::<Vec<_>>(),
        0,
        play,
        plan,
        5,
    )
}
#[test]
fn keepsThreeLandsAndFourSpells() {
    assert!(keeps(
        Midrange,
        true,
        &[ISLAND, ISLAND, MOUNTAIN, BEARS, GIANT, SHOCK, AIR]
    ));
}
#[test]
fn sendsBackAHandWithoutLands() {
    assert!(!keeps(
        Midrange,
        true,
        &[BEARS, GIANT, SHOCK, AIR, BEARS, GIANT, SHOCK]
    ));
}
#[test]
fn sendsBackAOneLanderOnThePlay() {
    assert!(!keeps(
        Midrange,
        true,
        &[ISLAND, BEARS, GIANT, SHOCK, AIR, BEARS, SHOCK]
    ));
}
#[test]
fn sendsBackAHandOfOnlyLands() {
    assert!(!keeps(
        Midrange,
        true,
        &[ISLAND, ISLAND, ISLAND, MOUNTAIN, MOUNTAIN, MOUNTAIN, ISLAND]
    ));
}
#[test]
fn sendsBackSixLandsAndOneSpell() {
    assert!(!keeps(
        Midrange,
        false,
        &[ISLAND, ISLAND, ISLAND, MOUNTAIN, MOUNTAIN, MOUNTAIN, SHOCK]
    ));
}
#[test]
fn anAggroDeckKeepsAHandOfTwoLandsAndCheapCreatures() {
    assert!(keeps(
        Aggro,
        false,
        &[MOUNTAIN, MOUNTAIN, BEARS, BEARS, SHOCK, BEARS, SHOCK]
    ));
}
#[test]
fn aControlDeckWantsMoreLandsThanItsHandOfTwoGives() {
    assert!(!keeps(
        Control,
        true,
        &[ISLAND, ISLAND, AIR, AIR, GIANT, GIANT, AIR]
    ));
}
#[test]
fn aSmallHandIsKeptWhenItCanPlayTheGame() {
    assert!(keeps(
        Midrange,
        true,
        &[ISLAND, MOUNTAIN, BEARS, SHOCK, GIANT]
    ));
}
#[test]
fn aMulliganToFourIsAlwaysKept() {
    assert!(keeps(Midrange, true, &[SHOCK; 4]));
}
#[test]
fn putsBackTheLandsWhenFlooded() {
    let hand = [ISLAND, ISLAND, ISLAND, MOUNTAIN, MOUNTAIN, BEARS, SHOCK].map(read);
    let bottom = library().to_bottom(&hand, 2, true, Midrange);
    assert_eq!(bottom.len(), 2);
    assert!(bottom.iter().all(|&i| hand[i].is_land()));
}
#[test]
fn putsBackTheSpellItCannotCastWhenShortOnLands() {
    let hand = [ISLAND, ISLAND, ISLAND, BEARS, AIR, SHOCK, GIANT].map(read);
    let bottom = library().to_bottom(&hand, 1, true, Midrange);
    assert_eq!(bottom.len(), 1);
    assert!(!hand[bottom[0]].is_land());
}
#[test]
fn landDropOddsAreExact() {
    assert!((1. - (23. / 40.) * (22. / 39.) - at_least(1, 2, 40, 17)).abs() < 1e-9);
    assert_eq!(at_least(0, 3, 40, 17), 1.);
    assert_eq!(at_least(3, 2, 40, 17), 0.);
}
#[test]
fn keyCardsFollowThePlan() {
    let [bolt, bears, elves, counter] = [
        card!("lightning_bolt"),
        BEARS,
        card!("llanowar_elves"),
        card!("counterspell"),
    ]
    .map(read);
    assert!(bolt.key(Burn));
    assert!(bears.key(Aggro));
    assert!(!bolt.key(Aggro));
    assert!(elves.key(Ramp));
    assert!(!bears.key(Ramp));
    assert!(counter.key(Control));
    assert!(!elves.key(Control));
}
