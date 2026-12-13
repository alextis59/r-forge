use forge_native::mana_sources::{Profile, Source, analyze, usable_mana};
const SIGNET: &str = include_str!("../../fixtures/cards/azorius_signet.txt");
const DIMIR: &str = include_str!("../../fixtures/cards/dimir_signet.txt");
const GATE: &str = include_str!("../../fixtures/cards/mystic_gate.txt");
const PLAINS: &str = include_str!("../../fixtures/cards/plains.txt");
const MOUNTAIN: &str = include_str!("../../fixtures/cards/mountain.txt");
const ISLAND: &str = include_str!("../../fixtures/cards/island.txt");
fn sources(cards: &[&str]) -> Vec<Source> {
    cards.iter().map(|c| Source::parse(c).unwrap()).collect()
}
fn profile(cards: &[&str]) -> Profile {
    analyze(&sources(cards), true)
}
#[test]
fn aSignetAndAFilterLandAreConverters() {
    let s = sources(&[SIGNET, GATE, PLAINS]);
    for c in &s[..2] {
        assert!(c.abilities.iter().any(|a| a.is_converter()));
    }
    assert!(s[2].abilities.iter().all(|a| !a.is_converter()));
}
#[test]
fn aLoneSignetMakesNoMana() {
    let p = profile(&[SIGNET]);
    assert_eq!((p.mana, p.colors), (0, 0));
    assert_eq!(p.locked, [(0, 0)]);
    assert_eq!(p.dead, [0]);
}
#[test]
fn aSignetWithALandIsOneMoreManaAndTwoColors() {
    let p = profile(&[SIGNET, MOUNTAIN]);
    assert_eq!(p.mana, 2);
    assert_eq!(p.colors, 1 | 2 | 8);
    assert!(p.locked.is_empty());
    assert!(p.dead.is_empty());
}
#[test]
fn aLandCanStartAChainOfSignets() {
    let p = profile(&[SIGNET, DIMIR, MOUNTAIN]);
    assert_eq!(p.mana, 3);
    assert_eq!(p.usable.len(), 2);
    assert!(p.locked.is_empty());
}
#[test]
fn aSignetCannotPayForItself() {
    let p = profile(&[SIGNET, DIMIR]);
    assert_eq!(p.mana, 0);
    assert_eq!(p.locked.len(), 2);
}
#[test]
fn aFilterLandWorksWhenTheRightColorGoesIn() {
    let p = profile(&[GATE, ISLAND]);
    assert!(p.locked.is_empty());
    assert_eq!(p.colors, 3);
    assert_eq!(p.mana, 2);
}
#[test]
fn aFilterLandWithTheWrongColorStaysLocked() {
    let p = profile(&[GATE, MOUNTAIN]);
    assert_eq!(p.locked, [(0, 1)]);
    assert_eq!(p.colors, 8);
    assert!(p.dead.is_empty());
    assert_eq!(p.mana, 2);
}
#[test]
fn aLoneFilterLandOnlyMakesColorless() {
    let p = profile(&[GATE]);
    assert_eq!(p.locked, [(0, 1)]);
    assert_eq!(p.mana, 1);
    assert_eq!(p.colors, 0);
}
#[test]
fn tappedSourcesCountOnlyInTheManaBaseView() {
    let mut board = sources(&[SIGNET, MOUNTAIN]);
    board[1].tapped = true;
    assert_eq!(analyze(&board, true).mana, 2);
    let now = analyze(&board, false);
    assert_eq!(now.mana, 0);
    assert_eq!(now.locked, [(0, 0)]);
}
#[test]
fn usableManaIsWhatTheEvaluatorsRead() {
    assert_eq!(usable_mana(&sources(&[SIGNET])), 0);
    assert_eq!(usable_mana(&sources(&[SIGNET, PLAINS])), 2);
}
