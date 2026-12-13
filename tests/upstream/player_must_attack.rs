use super::*;

fn combat(jace: bool) -> Game<'static> {
    let mut defender = player();
    defender.put_in_play(installed_card("Trove of Temptation"));
    defender.put_in_play(installed_card("Propaganda"));
    if jace {
        defender.put_in_play(installed_card("Jace Beleren"));
        defender.battlefield[2].loyalty_counters = 3;
    }
    let mut attacker = player();
    attacker.put_in_play(installed_card("Grizzly Bears"));
    attacker.battlefield[0].summoning_sick = false;
    let mut g = Game::new([defender, attacker]);
    g.active = Two;
    g.phase = Phase::Main1;
    g.advance().unwrap();
    g
}

#[test]
fn mustAttackThePlaneswalkerWhenAttackingThePlayerHasACost() {
    let mut g = combat(true);
    let jace = g.player(One).battlefield[2].id;
    assert!(g.declare_attackers(&[], |_| true).is_err());
    g.declare_attacks_at(&[0], &[(0, jace)], |_| true).unwrap();
}

#[test]
fn neverRequiredToPayForAnAttack() {
    combat(false).declare_attackers(&[], |_| true).unwrap();
}
