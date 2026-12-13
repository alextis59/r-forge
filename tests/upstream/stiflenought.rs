//! Opening hands, available mana and reserved answers from Forge's FlatMonteCarloStifleTest.
use super::{card_database, installed_card, player};
use forge_native::{
    game::{CastFrom, Game, Phase, Seat::Two},
    opening_hand::{HandCard, StifleRole, stiflenought_hand_bonus},
};
const DREAD: &str = "Phyrexian Dreadnought";
const CONSIGN: &str = "Consign to Memory";
fn hand_card(name: &str) -> HandCard<'static> {
    HandCard::from_script(card_database().get(name).unwrap()).unwrap()
}
fn bonus(names: &[&str]) -> u8 {
    stiflenought_hand_bonus(&names.iter().map(|n| hand_card(n)).collect::<Vec<_>>())
}
fn board(lands: &[&str], hand: &[&str]) -> Game<'static> {
    let mut p = player();
    for &land in lands {
        p.put_in_play(installed_card(land));
    }
    p.hand = hand.iter().map(|n| installed_card(n)).collect();
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main1;
    g
}
#[test]
fn stiflenoughtPiecesAreReadFromTheCards() {
    assert_eq!(hand_card(DREAD).stifle_role, StifleRole::SacrificeOnEntry);
    assert_ne!(
        hand_card("Swords to Plowshares").stifle_role,
        StifleRole::SacrificeOnEntry
    );
    for name in ["Stifle", CONSIGN] {
        assert_eq!(hand_card(name).stifle_role, StifleRole::AbilityCounter);
    }
    for name in ["Force of Will", "Daze", "Disallow"] {
        assert_ne!(hand_card(name).stifle_role, StifleRole::AbilityCounter);
    }
}
#[test]
fn aDreadnoughtWithAConsignAndTwoLandsIsAHandWorthKeeping() {
    assert_eq!(
        bonus(&[
            "Island",
            "Tundra",
            DREAD,
            CONSIGN,
            "Brainstorm",
            "Swords to Plowshares",
            "Ponder"
        ]),
        25
    );
}
#[test]
fn aDreadnoughtWithAStifleAndTwoLandsIsAHandWorthKeeping() {
    assert_eq!(
        bonus(&[
            "Island",
            "Tundra",
            DREAD,
            "Stifle",
            "Brainstorm",
            "Swords to Plowshares",
            "Ponder"
        ]),
        25
    );
    assert_eq!(
        bonus(&[
            "Island",
            "Tundra",
            DREAD,
            "Brainstorm",
            "Swords to Plowshares",
            "Ponder",
            "Daze"
        ]),
        0
    );
    assert_eq!(
        bonus(&[
            "Island",
            DREAD,
            "Stifle",
            "Brainstorm",
            "Swords to Plowshares",
            "Ponder",
            "Daze"
        ]),
        0
    );
}
fn ready(counter: &str) {
    let g = board(&["Underground Sea", "Tundra"], &[DREAD, counter]);
    let cast = CastFrom::Hand(0);
    assert!(g.ready_stiflenought(Two, cast));
    assert_eq!(g.sure_stiflenought(Two, [cast]), Some(cast));
}
#[test]
fn theDreadnoughtIsCastWithAConsignInHand() {
    ready(CONSIGN);
}
#[test]
fn theDreadnoughtIsCastOnceItAndTheStifleCanBothBePaidFor() {
    ready("Stifle");
}
fn waits(counter: &str) {
    let cast = CastFrom::Hand(0);
    assert!(!board(&["Underground Sea"], &[DREAD, counter]).ready_stiflenought(Two, cast));
    assert!(board(&["Underground Sea", "Tundra"], &[DREAD, counter]).ready_stiflenought(Two, cast));
}
#[test]
fn theDreadnoughtWaitsForTheSecondLandWithAConsign() {
    waits(CONSIGN);
}
#[test]
fn theDreadnoughtWaitsForTheSecondLandAndForTheStifle() {
    waits("Stifle");
}
fn holds(counter: &str) {
    let one = board(&[], &[counter]);
    assert!(!one.holds_stifle(Two, &one.player(Two).hand[0]));
    let both = board(&[], &[counter, DREAD]);
    assert!(both.holds_stifle(Two, &both.player(Two).hand[0]));
}
#[test]
fn theConsignIsHeldWhileTheDreadnoughtIsInHand() {
    holds(CONSIGN);
}
#[test]
fn theStifleIsHeldWhileTheDreadnoughtIsInHand() {
    holds("Stifle");
}
