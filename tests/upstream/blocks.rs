use super::*;
use forge_native::duel::choose_blocks;
#[test]
fn noBlockingVsDeathtouch() {
    let mut g = combat_board(&[BITER], &[BEARS]);
    at(&mut g, 1, Phase::Combat);
    assert_eq!(choose_blocks(&g, One, &[0]).unwrap(), [(0, None)]);
}
const SLAGWURM: &str = include_str!("../../fixtures/cards/engulfing_slagwurm.txt");
const WURM: &str = include_str!("../../fixtures/cards/craw_wurm.txt");
const WALL: &str = include_str!("../../fixtures/cards/wall_of_stone.txt");
fn blockers_against(threat: &str, ability: &str, life: i32, blocker: &str, count: usize) -> usize {
    use forge_native::duel::{choose_block_groups, parse_card};
    let mut a = player();
    let mut b = player();
    let mut threat = parse_card(threat).unwrap();
    threat.keywords.trample |= ability == "Trample";
    threat.keywords.menace |= ability == "Menace";
    a.put_in_play(threat);
    b.life = life;
    for _ in 0..count {
        b.put_in_play(parse_card(blocker).unwrap());
    }
    let mut game = Game::new([a, b]);
    at(&mut game, 1, Phase::Combat);
    let blocks = choose_block_groups(&game, One, &[0]).unwrap();
    game.combat_groups(&blocks).unwrap();
    blocks[0].blockers.len()
}
#[test]
fn noGangBlockAgainstBlockerDestroyer() {
    assert_eq!(blockers_against(SLAGWURM, "", 20, WURM, 3), 0);
    assert_eq!(blockers_against(SLAGWURM, "", 9, WURM, 3), 1);
}
#[test]
fn noChumpBlockAgainstTramplingBlockerDestroyer() {
    assert_eq!(blockers_against(SLAGWURM, "Trample", 9, WURM, 3), 0);
}
#[test]
fn noNonLethalGangBlockAgainstBlockerDestroyer() {
    assert_eq!(blockers_against(SLAGWURM, "Menace", 20, WALL, 2), 0);
    assert_eq!(blockers_against(WURM, "Menace", 20, WALL, 2), 2);
}
