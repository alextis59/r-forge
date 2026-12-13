use super::FlatMonteCarloVintageDoomsdayTest::{BOARD, card, game, reported, setup, verdict};
#[test]
fn theCreatureWaitsForDoomsday() {
    let g = game(reported(true));
    assert_eq!(verdict(&g, "Street Wraith", false), Some("doomsday-first"));
}
#[test]
fn theCyclingWaitsForDoomsday() {
    let g = game(reported(true));
    assert_eq!(verdict(&g, "Street Wraith", true), Some("doomsday-first"));
}
#[test]
fn doomsdayItselfAndItsManaAreNotHeldBack() {
    let g = game(reported(true));
    for name in ["Doomsday", "Dark Ritual", "Misdirection"] {
        assert_eq!(verdict(&g, name, false), None);
    }
}
#[test]
fn nothingWaitsWithoutDoomsdayInHand() {
    let g = game(setup(&BOARD, &["Dark Ritual", "Street Wraith"]));
    assert_eq!(verdict(&g, "Street Wraith", false), None);
}
#[test]
fn nothingWaitsWhenNoPileWins() {
    let g = game(setup(&["Swamp"; 3], &["Doomsday", "Street Wraith"]));
    assert_eq!(verdict(&g, "Street Wraith", false), None);
}
#[test]
fn nothingWaitsWithTooLittleLifeForDoomsday() {
    let mut p = reported(true);
    p.life = 3;
    assert_eq!(verdict(&game(p), "Street Wraith", false), None);
}
#[test]
fn theCreatureStillWaitsOnceTheRitualHasBeenCast() {
    let mut p = setup(&BOARD, &["Doomsday", "Misdirection", "Street Wraith"]);
    p.battlefield[0].tapped = true;
    p.graveyard.push(card("Dark Ritual"));
    p.mana_pool = vec![4; 3];
    let g = game(p);
    assert_eq!(verdict(&g, "Street Wraith", false), Some("doomsday-first"));
    assert_eq!(verdict(&g, "Doomsday", false), None);
}
