use super::*;
use forge_native::{
    ai_timeout::Sessions,
    duel::{choose_block_groups, declare_attackers, parse_card},
};
use std::time::{Duration, Instant};
const JUG: &str = include_str!("../../fixtures/cards/juggernaut.txt");
const ELF: &str = include_str!("../../fixtures/cards/taunting_elf.txt");
const TAX: &str = include_str!("../../fixtures/cards/propaganda.txt");
fn expired(seat: Seat) -> Sessions {
    let s = Sessions::default();
    s.begin(seat as u64, Duration::from_millis(1));
    std::thread::sleep(Duration::from_millis(20));
    s
}
#[test]
fn mustAttackCreatureAttacksNormally_control() {
    let g = combat_board(&[JUG], &[]);
    assert_eq!(declare_attackers(&g, One, true, &Sessions::default()), [0]);
}
#[test]
fn mustAttackCreatureStillAttacksWhenDeadlineAlreadyPassed() {
    let g = combat_board(&[JUG], &[]);
    let s = expired(One);
    let now = Instant::now();
    assert_eq!(declare_attackers(&g, One, true, &s), [0]);
    assert!(now.elapsed() < Duration::from_secs(1));
}
#[test]
fn lateWorkersNeverTouchCombatAfterDeadline() {
    let g = combat_board(&[JUG; 8], &[]);
    let attackers = declare_attackers(&g, One, true, &expired(One));
    let count = attackers.len();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(attackers.len(), count);
    assert_eq!(count, 8);
}
fn checks_lure(s: Sessions) {
    let mut g = combat_board(&[ELF], &[BEARS; 2]);
    at(&mut g, 1, Phase::Combat);
    let groups = s
        .with_session(Two as u64, Duration::from_secs(10), || {
            choose_block_groups(&g, One, &[0])
        })
        .unwrap();
    assert_eq!(groups[0].blockers, [0, 1]);
    g.combat_groups(&groups).unwrap();
}
#[test]
fn lureForcesBlocksNormally_control() {
    checks_lure(Sessions::default());
}
#[test]
fn lureStillForcesBlocksWhenDeadlineAlreadyPassed() {
    checks_lure(expired(Two));
}
#[test]
fn lethalAttackIsChumpedWhenDeadlineAlreadyPassed() {
    let mut a = player();
    let mut b = player();
    b.life = 3;
    for _ in 0..2 {
        a.put_in_play(parse_card(BEARS).unwrap());
    }
    b.put_in_play(parse_card(BEARS).unwrap());
    let mut g = Game::new([a, b]);
    at(&mut g, 1, Phase::Combat);
    let mut unblocked = g.clone();
    unblocked.combat(&[(0, None), (1, None)]).unwrap();
    assert!(unblocked.player(Two).life <= 0);
    let groups = expired(Two)
        .with_session(Two as u64, Duration::from_secs(10), || {
            choose_block_groups(&g, One, &[0, 1])
        })
        .unwrap();
    assert!(groups.iter().any(|g| !g.blockers.is_empty()));
    g.combat_groups(&groups).unwrap();
    assert!(g.player(Two).life > 0);
}
#[test]
fn unpayableAttackCostIsRespected_control() {
    let g = combat_board(&[JUG], &[TAX]);
    assert!(declare_attackers(&g, One, true, &Sessions::default()).is_empty());
}
#[test]
fn unpayableAttackCostIsRespectedWhenDeadlineAlreadyPassed() {
    let g = combat_board(&[JUG], &[TAX]);
    assert!(declare_attackers(&g, One, true, &expired(One)).is_empty());
}
#[test]
fn predictingHumanAttackDoesNotTrackTimer() {
    let s = Sessions::default();
    let g = combat_board(&[BEARS], &[BEARS]);
    declare_attackers(&g, One, false, &s);
    assert!(!s.tracked(One as u64));
    declare_attackers(&g, Two, true, &s);
    assert!(s.tracked(Two as u64));
    assert!(!s.active(Two as u64));
}
