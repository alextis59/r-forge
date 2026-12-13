use super::*;
use forge_native::{
    ai_timeout::{Expired, Sessions, with_deadline},
    duel::{
        choose_block_groups, choose_main_spell, complete_required_blocks, parse_card,
        predict_attackers,
    },
    game::Attack,
};
use std::time::{Duration, Instant};
const BRUTE: &str = include_str!("../../fixtures/cards/boggart_brute.txt");
fn board(n: usize, life: i32) -> Game<'static> {
    let mut a = player();
    let mut b = player();
    b.life = life;
    a.put_in_play(parse_card(BRUTE).unwrap());
    for _ in 0..n {
        b.put_in_play(parse_card(BEARS).unwrap());
    }
    let mut g = Game::new([a, b]);
    at(&mut g, 1, Phase::Combat);
    g
}
fn expired<T>(seat: Seat, go: impl FnOnce() -> T) -> T {
    let sessions = Sessions::default();
    sessions.begin(seat as u64, Duration::from_millis(1));
    std::thread::sleep(Duration::from_millis(20));
    let result = sessions.with_session(seat as u64, Duration::from_secs(10), go);
    sessions.end(seat as u64);
    result
}
#[test]
fn completeRequiredBlocksDropsSingleBlockOnMenaceAttacker() {
    let mut g = board(1, 20);
    let mut groups = [Attack {
        attacker: 0,
        blockers: vec![0],
    }];
    complete_required_blocks(&g, One, &mut groups).unwrap();
    assert!(groups[0].blockers.is_empty());
    g.combat_groups(&groups).unwrap();
}
#[test]
fn completeRequiredBlocksKeepsLegalDoubleBlock() {
    let mut g = board(2, 20);
    let mut groups = [Attack {
        attacker: 0,
        blockers: vec![0, 1],
    }];
    complete_required_blocks(&g, One, &mut groups).unwrap();
    assert_eq!(groups[0].blockers.len(), 2);
    g.combat_groups(&groups).unwrap();
}
#[test]
fn timeoutNeverLeavesSingleBlockOnMenaceAttacker() {
    let mut g = board(1, 3);
    let groups = expired(Two, || choose_block_groups(&g, One, &[0])).unwrap();
    assert_ne!(groups[0].blockers.len(), 1);
    g.combat_groups(&groups).unwrap();
}
#[test]
fn timeoutWithTwoBlockersKeepsBlocksLegal() {
    let mut g = board(2, 3);
    let groups = expired(Two, || choose_block_groups(&g, One, &[0])).unwrap();
    g.combat_groups(&groups).unwrap();
}
#[test]
fn spellChoiceAfterDeadlineLeavesNoHypotheticalCastSa() {
    let mut a = player();
    for _ in 0..2 {
        a.put_in_play(parse_card(include_str!("../../fixtures/cards/forest.txt")).unwrap());
    }
    a.hand.push(parse_card(BEARS).unwrap());
    let mut g = Game::new([a, player()]);
    at(&mut g, 1, Phase::Main1);
    assert_eq!(expired(One, || choose_main_spell(&g)), None);
    assert_eq!(g.player(One).hand.len(), 1);
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    assert_eq!(choose_main_spell(&g), None);
    assert_eq!(g.stack_size(), 0);
    g.phase = Phase::Main2;
    assert_eq!(choose_main_spell(&g), Some(0));
    g.advance().unwrap(); // no speculative spell was published to the stack
}
#[test]
fn cutShortPredictedCombatIsNotCached() {
    let mut g = combat_board(&[BEARS], &[]);
    at(&mut g, 1, Phase::Combat);
    assert_eq!(
        with_deadline(Instant::now() - Duration::from_nanos(1), false, || {
            predict_attackers(&g, One)
        }),
        Err(Expired)
    );
    assert_eq!(predict_attackers(&g, One).unwrap(), [0]);
}
