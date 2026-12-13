use super::*;
use forge_native::{
    duel::{parse_card, search_attacks},
    monte_carlo::Config,
};
const GIANT: &str = include_str!("../../fixtures/cards/hill_giant.txt");
const VANGUARD: &str = include_str!("../../fixtures/cards/elite_vanguard.txt");
fn attackers(threats: &[&'static str], defenders: &[&'static str], life: i32) -> Vec<&'static str> {
    let (mut a, mut b) = (player(), player());
    b.life = life;
    a.library = vec![parse_card(include_str!("../../fixtures/cards/mountain.txt")).unwrap(); 10];
    b.library = vec![parse_card(include_str!("../../fixtures/cards/plains.txt")).unwrap(); 10];
    for &s in threats {
        a.put_in_play(parse_card(s).unwrap());
    }
    for &s in defenders {
        b.put_in_play(parse_card(s).unwrap());
    }
    let mut g = Game::new([a, b]);
    at(&mut g, 1, Phase::Combat);
    let result = search_attacks(&g, &Config::default().maximized(), 42).unwrap();
    assert!(result.candidates >= 2 && result.samples >= 2);
    let mut names: Vec<_> = result
        .attackers
        .iter()
        .map(|&i| g.player(One).battlefield[i].card.name)
        .collect();
    names.sort_unstable();
    names
}
#[test]
fn attacksWithEverythingForLethal() {
    assert_eq!(
        attackers(&[GIANT, BEARS], &[], 5),
        ["Grizzly Bears", "Hill Giant"]
    );
}
#[test]
fn doesNotSendAFlimsyCreatureIntoABigBlocker() {
    assert!(
        attackers(
            &[include_str!("../../fixtures/cards/savannah_lions.txt")],
            &[include_str!("../../fixtures/cards/craw_wurm.txt")],
            20
        )
        .is_empty()
    );
}
#[test]
fn alphaStrikeWhenTheBlockerCannotStopLethal() {
    assert_eq!(attackers(&[GIANT; 3], &[VANGUARD], 6).len(), 3);
}
