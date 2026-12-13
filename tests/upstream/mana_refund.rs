use super::*;
use forge_native::{game::Target, mana::Color::Blue};

#[test]
fn testManaRefundsToManaPlayer() {
    let mut owner = player();
    owner.put_in_play(installed_card("Island"));
    let mut caster = player();
    caster.hand.push(installed_card("Bear Cub"));
    let mut g = Game::new([owner, caster]);
    g.activate_mana(One, 0, Blue, None).unwrap();
    let mut payment = g.begin_spell_payment(Two, 0).unwrap();
    let mana = payment.floating(One).next().unwrap();
    payment.pay(&[mana]).unwrap();
    payment.cancel();
    assert_eq!(g.player(One).mana_pool, [2]);
    assert!(g.player(Two).mana_pool.is_empty());
}

#[test]
fn testCancelledCastDoesNotRefundPaymentOfNonUndoableManaAbility() {
    let mut p = player();
    for name in ["Swamp", "Swamp", "Cabal Coffers"] {
        p.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card("Hymn to Tourach"));
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    let mut payment = g.begin_spell_payment(One, 0).unwrap();
    let mana = payment
        .activate(One, 2, forge_native::mana::Color::Black, None)
        .unwrap();
    let p = payment.game().player(One);
    assert!(p.battlefield.iter().all(|b| b.tapped));
    assert_eq!(p.mana_pool, [4, 4]);
    assert!(!payment.from_undoable_ability(mana[0]));
    payment.pay(&mana).unwrap();
    assert!(payment.can_cast(Target::Player(Two), 0));
    assert!(payment.game().player(One).mana_pool.is_empty());
    payment.cancel();
    assert_eq!(g.player(One).mana_pool, [4, 4]);
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
}
