use super::*;
use forge_native::duel::choose_attackers;
#[test]
fn assaultForLethal() {
    let g = combat_board(&[BEARS; 5], &[]);
    assert_eq!(choose_attackers(&g, One).len(), 5);
}
#[test]
fn assaultWhenAheadIncludesTrade() {
    let g = combat_board(&[BEARS; 2], &[BEARS]);
    assert_eq!(choose_attackers(&g, One).len(), 2);
}
#[test]
fn assaultWhenAheadAgainstDeathtouch() {
    let g = combat_board(&[BEARS; 3], &[BITER]);
    assert_eq!(choose_attackers(&g, One).len(), 3);
}
#[test]
fn noAttackAgainstDeathtouchTrade() {
    let g = combat_board(&[BEARS], &[BITER]);
    assert!(choose_attackers(&g, One).is_empty());
}
