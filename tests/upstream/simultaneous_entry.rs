use super::{One, card_database};
use forge_native::{
    duel::parse_card,
    game::{Game, GraveyardReturn, InPlay, Phase, Player},
};

fn return_together(first: &str, second: &str) -> InPlay<'static> {
    let card = |name| parse_card(card_database().get(name).unwrap()).unwrap();
    let mut p = Player::default();
    p.put_in_play(card("Forest"));
    p.graveyard.extend([card(first), card(second)]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let effect = GraveyardReturn::from_script("DB$ ChangeZoneAll | ChangeType$ Permanent.YouOwn | Origin$ Graveyard | Destination$ Battlefield").unwrap();
    g.return_from_graveyards(One, effect);
    g.player(One).battlefield.last().unwrap().clone()
}

#[test]
fn checkLandDoesNotSeeAnIslandEnteringWithIt() {
    assert!(return_together("Island", "Glacial Fortress").tapped);
}

#[test]
fn darkDepthsKeepsItsCountersWhenSolemnityEntersWithIt() {
    assert_eq!(return_together("Solemnity", "Dark Depths").ice_counters, 10);
}

#[test]
fn darkDepthsKeepsItsCountersWhenBloodMoonEntersWithIt() {
    assert_eq!(
        return_together("Blood Moon", "Dark Depths").ice_counters,
        10
    );
}

#[test]
fn cloneCannotCopyAForestAnimatedByLifeAndLimbEnteringWithIt() {
    assert_eq!(return_together("Life and Limb", "Clone").card.name, "Clone");
}
