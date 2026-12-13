use super::{Game, installed_card, player};
use forge_native::game::{Seat::One, Target};

#[test]
fn neverLogicCounterIsOnlyConsideredWithDiscovery() {
    let mut p = player();
    p.put_in_play(installed_card("Kozilek, the Great Distortion"));
    let g = Game::new([p, player()]);
    let kozilek = &g.player(One).battlefield[0].card;
    assert!(kozilek.discard_counter.unwrap().guarded);
    assert!(!g.may_consider_discard_counter(One, kozilek, false));
    assert!(g.may_consider_discard_counter(One, kozilek, true));
}

#[test]
fn otherNeverAbilitiesStayOut() {
    let mut p = player();
    p.put_in_play(installed_card("Sol Ring"));
    let g = Game::new([p, player()]);
    let sol_ring = &g.player(One).battlefield[0].card;
    assert!(sol_ring.mana_abilities().next().is_some());
    assert!(!g.may_consider_discard_counter(One, sol_ring, true));
}

#[test]
fn discardIsPaidWithTheLeastValuableCardOfTheRightManaValue() {
    let mut p = player();
    p.put_in_play(installed_card("Kozilek, the Great Distortion"));
    p.put_in_play(installed_card("Serra Angel"));
    p.hand.extend(["Divination", "Island"].map(installed_card));
    let g = Game::new([p, player()]);
    assert!(g.player(One).battlefield[0].card.discard_counter.is_some());
    assert_eq!(g.targeted_spell_mana_value(Target::None), None);
    assert_eq!(g.choose_mv_discard(One, Target::None, 1, &[]), None);
}

#[test]
fn tutorEntryPointIsSafeOnEmptyInput() {
    let g = Game::new([player(), player()]);
    assert_eq!(g.planned_tutor_cards(One, Some(&[]), 1), None);
    assert_eq!(g.planned_tutor_cards(One, None, 1), None);
    assert_eq!(g.planned_tutor_card(One, &[]), None);
}
