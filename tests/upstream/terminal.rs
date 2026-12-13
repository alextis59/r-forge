use super::*;
use forge_native::state_evaluator::{is_winning, terminal};

fn score(turn: u32, wins: bool) -> i32 {
    // A resolved damage spell takes life to zero and runs the same state-based check.
    let mut a = player();
    let mut b = player();
    let loser = if wins { &mut b } else { &mut a };
    loser.life = 3;
    a.hand.push(
        forge_native::duel::parse_card(include_str!("../../fixtures/cards/lightning_bolt.txt"))
            .unwrap(),
    );
    let mut g = Game::new([a, b]);
    g.advance().unwrap();
    g.turn = turn;
    cast(&mut g, One, if wins { Two } else { One });
    assert_ne!(g.outcome, Outcome::InProgress);
    terminal(&g, One).unwrap()
}
#[test]
fn winsSoonerScoreHigher() {
    assert!(score(2, true) > score(12, true));
}
#[test]
fn lossesLaterScoreHigher() {
    assert!(score(12, false) > score(2, false));
}
#[test]
fn everyWinBeatsEveryLoss() {
    assert!(score(999, true) > score(1, false));
}
#[test]
fn aLossIsNotMistakenForAFailedSimulation() {
    assert!(score(1, false) > i32::MIN);
}
#[test]
fn winsStillStopTheSearch() {
    assert!(is_winning(score(1, true)));
    assert!(is_winning(score(40, true)));
    assert!(!is_winning(score(1, false)));
    assert!(!is_winning(0));
}
