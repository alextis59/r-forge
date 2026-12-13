use super::*;

fn board(ours: &[&str], theirs: &[&str], spell: &str) -> Game<'static> {
    let mut ai = player();
    let mut opponent = player();
    for &name in ours {
        ai.put_in_play(installed_card(name));
    }
    for &name in theirs {
        opponent.put_in_play(installed_card(name));
    }
    // This upstream suite pays the printed spell cost without selecting a target or resolving it.
    let mut card = evaluation_card(spell);
    card.cost = card
        .script
        .lines()
        .find_map(|line| line.strip_prefix("ManaCost:"))
        .unwrap()
        .parse()
        .unwrap();
    ai.hand.push(card);
    let mut g = Game::new([opponent, ai]);
    g.active = Two;
    g.phase = Phase::Main1;
    g
}

fn pay(g: &mut Game) {
    let ai = g.player(Two);
    assert!(ai.predicts_payment(&ai.hand[0]));
    g.pay_spell_cost(Two, 0).unwrap();
}

#[test]
fn signetIsUsedWhenLandsAloneFallShort() {
    let mut g = board(
        &["Plains", "Plains", "Azorius Signet"],
        &[],
        "Standing Troops",
    );
    pay(&mut g);
    assert!(g.player(Two).battlefield[2].tapped);
}
#[test]
fn signetCostDoesNotTakeTheOnlySourceOfANeededColor() {
    let mut g = board(
        &["Swamp", "Plains", "Plains", "Azorius Signet"],
        &[],
        "Zur the Enchanter",
    );
    pay(&mut g);
    assert!(g.player(Two).battlefield.iter().all(|c| c.tapped));
}
#[test]
fn filterLandPaysForBothColors() {
    let mut g = board(&["Plains", "Skycloud Expanse"], &[], "Azorius First-Wing");
    pay(&mut g);
    assert!(g.player(Two).battlefield[1].tapped);
}
#[test]
fn hybridFilterLandTurnsOneColorIntoTwoOfAnother() {
    let mut g = board(&["Plains", "Mystic Gate"], &[], "Counterspell");
    pay(&mut g);
    assert!(g.player(Two).battlefield[1].tapped);
}
#[test]
fn filterLandIsUsedBeforeTheLandThatPaysForIt() {
    pay(&mut board(&["Plains", "Mystic Gate"], &[], "Silver Knight"));
}
#[test]
fn hybridFilterLandCannotPayForItself() {
    let mut g = board(&["Mystic Gate"], &[], "Counterspell");
    let ai = g.player(Two);
    assert!(!ai.predicts_payment(&ai.hand[0]));
    // Production choices exist only inside a payment search. Probing cannot commit one.
    assert!(g.pay_spell_cost(Two, 0).is_err());
    assert!(!g.player(Two).battlefield[0].tapped);
    assert!(g.player(Two).mana_pool.is_empty());
}
#[test]
fn reflectingSourcePaysForTheSignet() {
    pay(&mut board(
        &["Exotic Orchard", "Azorius Signet"],
        &["Plains", "Island"],
        "Azorius First-Wing",
    ));
}
#[test]
fn manaEstimateCountsAChoiceOfColorsOnce() {
    let mut ai = player();
    for name in [
        "Plains",
        "Azorius Guildgate",
        "Mystic Gate",
        "Azorius Signet",
        "Crystal Quarry",
    ] {
        ai.put_in_play(installed_card(name));
    }
    ai.hand.push(installed_card("River of Tears"));
    let mut g = Game::new([player(), ai]);
    g.active = Two;
    g.phase = Phase::Main1;
    g.play_land(0).unwrap();
    assert_eq!(g.player(Two).available_mana_estimate(), 6);
}
#[test]
fn firstLandForAOneDropIsNotAFilterLand() {
    let mut ai = player();
    for name in ["Mystic Gate", "Plains", "Savannah Lions"] {
        ai.hand.push(installed_card(name));
    }
    let mut g = Game::new([player(), ai]);
    g.active = Two;
    g.phase = Phase::Main1;
    forge_native::duel::main_phase_with_limit(&mut g, Default::default(), 0).unwrap();
    assert_eq!(g.player(Two).battlefield[0].card.name, "Plains");
}
