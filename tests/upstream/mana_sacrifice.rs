use super::*;
use forge_native::state_evaluator::{creature, sacrifice_value};

fn permanent_in_play(name: &str) -> forge_native::game::InPlay<'static> {
    let mut p = player();
    p.put_in_play(installed_card(name));
    p.battlefield.pop().unwrap()
}
#[test]
fn aRealCreatureIsNotFodder() {
    assert!(sacrifice_value(&permanent_in_play("Grizzly Bears")) > 25);
}
#[test]
fn bigCreatureCostsMoreThanSmallCreature() {
    assert!(
        sacrifice_value(&permanent_in_play("Serra Angel"))
            > sacrifice_value(&permanent_in_play("Grizzly Bears"))
    );
}
#[test]
fn markedFodderCostsNothing() {
    let mut b = permanent_in_play("Grizzly Bears");
    b.card.marked_for_sacrifice = true;
    assert_eq!(sacrifice_value(&b), 0);
}
#[test]
fn aTokenCostsHalf() {
    let real = permanent_in_play("Grizzly Bears");
    let mut token = permanent_in_play("Grizzly Bears");
    token.card.is_token = true;
    let half = (creature(&token).unwrap() as f64 * 0.5).round() as i64;
    assert_eq!(sacrifice_value(&token), half);
    assert!(sacrifice_value(&token) < sacrifice_value(&real) / 2 + 1);
}

use forge_native::mana::{PermanentMana, SacrificeCost};
use forge_native::state_evaluator::PaymentFor::{Ability, Mana, Spell};

fn mana(name: &str) -> PermanentMana {
    installed_card(name).mana_production().unwrap()
}
fn board(names: &[&str]) -> Player<'static> {
    let mut p = player();
    for &name in names {
        p.put_in_play(installed_card(name));
    }
    p
}
#[test]
fn altarIsSacrificeManaButOrdinaryManaIsNot() {
    use forge_native::state_evaluator::is_sacrifice_mana as external;
    assert!(external(Some(mana("Ashnod's Altar"))));
    assert!(!external(Some(mana("Forest"))));
    assert!(!external(Some(mana("Llanowar Elves"))));
    assert!(!external(None));
}
#[test]
fn aNonCreatureCostsBySize() {
    let ring = permanent_in_play("Sol Ring");
    assert_eq!(
        sacrifice_value(&ring),
        i64::from(40 + 25 * ring.card.printed_mana_value())
    );
}
#[test]
fn aSpellIsWorthMoreThanAnAbility() {
    let p = player();
    assert_eq!(
        p.payment_worth(Ability(&evaluation_card("Wild Mongrel"))),
        40
    );
    assert!(p.payment_worth(Spell(&installed_card("Serra Angel"))) > 40);
}
#[test]
fn instantsAndPermanentsAreWorthTheirManaValue() {
    let p = player();
    for (name, base, per_mana) in [("Lightning Bolt", 40, 12), ("Sol Ring", 50, 30)] {
        let c = installed_card(name);
        assert_eq!(
            p.payment_worth(Spell(&c)),
            base + per_mana * i64::from(c.printed_mana_value())
        );
    }
}
#[test]
fn aCreatureSpellIsWorthItsEvaluation() {
    let angel = permanent_in_play("Serra Angel");
    assert_eq!(
        player().payment_worth(Spell(&angel.card)),
        creature(&angel).unwrap()
    );
}
#[test]
fn doesNotSacrificeARealCreatureForACheapSpell() {
    let p = board(&["Ashnod's Altar", "Grizzly Bears"]);
    assert!(!p.worth_sacrifice_mana(
        Some(mana("Ashnod's Altar")),
        Spell(&installed_card("Lightning Bolt"))
    ));
}
#[test]
fn sacrificesARealCreatureForAMuchBetterSpell() {
    let p = board(&["Ashnod's Altar", "Grizzly Bears"]);
    assert!(p.worth_sacrifice_mana(
        Some(mana("Ashnod's Altar")),
        Spell(&installed_card("Serra Angel"))
    ));
}
#[test]
fn fodderIsAlwaysWorthIt() {
    let mut p = board(&["Ashnod's Altar", "Grizzly Bears"]);
    p.battlefield[1].card.marked_for_sacrifice = true;
    assert!(p.worth_sacrifice_mana(
        Some(mana("Ashnod's Altar")),
        Spell(&installed_card("Lightning Bolt"))
    ));
}
#[test]
fn noSacrificeMeansNoObjection() {
    let p = board(&["Forest"]);
    let bolt = installed_card("Lightning Bolt");
    assert!(p.worth_sacrifice_mana(Some(mana("Forest")), Spell(&bolt)));
    assert!(p.worth_sacrifice_mana(None, Spell(&bolt)));
    assert!(p.worth_sacrifice_mana(None, Mana));
}
#[test]
fn manaForManaAbilitiesIsNotJudged() {
    let p = board(&["Ashnod's Altar", "Ashnod's Altar", "Grizzly Bears"]);
    assert!(p.worth_sacrifice_mana(p.battlefield[0].card.mana_production(), Mana));
}
#[test]
fn aKeyCardIsWorthTheSacrifice() {
    let p = board(&["Ashnod's Altar", "Serra Angel"]);
    let mut bolt = installed_card("Lightning Bolt");
    assert!(!p.worth_sacrifice_mana(Some(mana("Ashnod's Altar")), Spell(&bolt)));
    bolt.commander = Some(forge_native::game::CommanderId {
        owner: Two,
        index: 0,
    });
    assert!(p.payment_worth(Spell(&bolt)) >= i64::from(40 + 12 * bolt.printed_mana_value() + 150));
}
#[test]
fn sacrificeManaOnlyCountsWithExpendableFodder() {
    let mut p = board(&["Ashnod's Altar"]);
    let altar = mana("Ashnod's Altar");
    assert!(!p.has_expendable_fodder(altar));
    p.put_in_play(installed_card("Grizzly Bears"));
    assert!(!p.has_expendable_fodder(altar));
    p.battlefield[1].card.marked_for_sacrifice = true;
    assert!(p.has_expendable_fodder(altar));
}
#[test]
fn ordinaryManaIsAlwaysPlannedOn() {
    assert!(board(&["Forest"]).has_expendable_fodder(mana("Forest")));
}
#[test]
fn availableManaEstimateIgnoresAltarWithoutFodder() {
    let mut p = board(&["Forest", "Forest"]);
    let base = p.available_mana_estimate();
    p.put_in_play(installed_card("Ashnod's Altar"));
    p.put_in_play(installed_card("Serra Angel"));
    assert_eq!(p.available_mana_estimate(), base);
}
#[test]
fn availableManaEstimateCountsAltarWithFodder() {
    let mut p = board(&["Forest", "Forest"]);
    let base = p.available_mana_estimate();
    p.put_in_play(installed_card("Ashnod's Altar"));
    p.put_in_play(installed_card("Grizzly Bears"));
    p.battlefield[3].card.marked_for_sacrifice = true;
    assert_eq!(p.available_mana_estimate(), base + 2);
}

#[test]
fn towersSacrificeAbilityIsDetected() {
    let tower = installed_card("Phyrexian Tower");
    assert!(
        tower
            .mana_abilities()
            .any(|a| a.sacrifice == SacrificeCost::Creature)
    );
}

#[test]
fn aCreatureThatComesBackCostsAQuarter() {
    let finks = permanent_in_play("Kitchen Finks");
    let full = creature(&finks).unwrap() as f64;
    let value = sacrifice_value(&finks) as f64;
    assert!((full * 0.24..=full * 0.26).contains(&value));
}
#[test]
fn chooseFodderTakesWhatTheAiWouldMissLeast() {
    use forge_native::state_evaluator::choose_fodder;
    let p = board(&["Serra Angel", "Grizzly Bears", "Kitchen Finks"]);
    assert_eq!(
        choose_fodder(&p.battlefield).unwrap().id,
        p.battlefield[2].id
    );
    assert_eq!(
        choose_fodder(&p.battlefield[..2]).unwrap().id,
        p.battlefield[1].id
    );
    assert!(choose_fodder(&p.battlefield[..0]).is_none());
}
#[test]
fn payingForManaGivesUpACreatureThatComesBack() {
    let p = board(&[
        "Ashnod's Altar",
        "Serra Angel",
        "Grizzly Bears",
        "Kitchen Finks",
    ]);
    let paid = p
        .plan_spell_payment(&installed_card("Sol Ring"), "1".parse().unwrap(), 0)
        .unwrap();
    let sacrifices: Vec<_> = paid
        .iter()
        .filter(|a| a.sacrifices)
        .map(|a| p.battlefield[a.index].id)
        .collect();
    assert_eq!(sacrifices, [p.battlefield[3].id]);
}
