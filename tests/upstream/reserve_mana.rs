use super::*;
use forge_native::game::{CastFrom::Hand, ReserveUntil};

fn scenario(board: &[&str], spells: usize) -> Game<'static> {
    let mut ai = player();
    for &name in board {
        ai.put_in_play(installed_card(name));
    }
    ai.hand = vec![installed_card("Hill Giant"); spells];
    let mut g = Game::new([player(), ai]);
    g.active = Two;
    g.phase = Phase::Main1;
    g
}
#[test]
fn reservesWhenOneSourceMakesSeveralMana() {
    let mut g = scenario(&["Sol Ring", "Mountain", "Mountain"], 1);
    assert!(g.reserve_spell_mana(Two, Hand(0), ReserveUntil::Main2, None));
    assert_eq!(
        g.player(Two)
            .reserved_mana_sources(ReserveUntil::Main2)
            .count(),
        3
    );
    assert!(g.player(Two).battlefield.iter().all(|b| !b.tapped));
}
#[test]
fn doesNotReserveWhatItCannotPay() {
    let mut g = scenario(&["Mountain", "Mountain"], 1);
    assert!(!g.reserve_spell_mana(Two, Hand(0), ReserveUntil::Main2, None));
    assert_eq!(
        g.player(Two)
            .reserved_mana_sources(ReserveUntil::Main2)
            .count(),
        0
    );
}
#[test]
fn doesNotReserveSourcesTheChainedSpellNeeds() {
    let mut g = scenario(&["Mountain"; 4], 2);
    assert!(!g.reserve_spell_mana(Two, Hand(1), ReserveUntil::NextSpellChoice, Some(Hand(0))));
    assert_eq!(
        g.player(Two)
            .reserved_mana_sources(ReserveUntil::NextSpellChoice)
            .count(),
        0
    );
}
