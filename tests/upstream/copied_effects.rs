use super::installed_card;
use forge_native::game::{
    Game, Phase, Player, Seat::Two, SimulationKind, card_identity::PlayerZone,
};

fn goyf_game(bears_in_play: bool) -> Game<'static> {
    let mut p = Player::default();
    p.graveyard.push(installed_card("Grizzly Bears"));
    if bears_in_play {
        p.put_in_play(installed_card("Grizzly Bears"));
    }
    p.put_in_play(installed_card("Barrowgoyf"));
    let mut g = Game::new([Player::default(), p]);
    g.active = Two;
    g.phase = Phase::Main1;
    g
}

#[test]
fn aStaticEffectWhoseSourceIsNoLongerInAZoneDoesNotBreakTheCopy() {
    let mut g = goyf_game(true);
    let id = g.player(Two).battlefield[1].card.game_id.unwrap();
    let removed = g.detach_scenario_permanent(Two, id).unwrap();
    assert!(g.card_by_id(id).is_none());
    assert!(g.remember_characteristic_effect(&removed.card));
    assert_eq!(g.characteristic_effect_sources(), &[id]);
    let copy = g.simulation_copy(SimulationKind::Standard, true);
    assert_eq!(copy.card_ids_in_zones(&[PlayerZone::Battlefield]).len(), 1);
    assert_eq!(copy.card_ids_in_zones(&[PlayerZone::Graveyard]).len(), 1);
    assert!(copy.characteristic_effect_sources().is_empty());
}

#[test]
fn anEffectOfAnOldCopyOfACardIsUndoneOnTheCardInTheCopy() {
    let mut g = goyf_game(false);
    let live = &g.player(Two).battlefield[0].card;
    let old = live.clone();
    assert!(!std::ptr::eq(live, &old));
    assert_eq!(old.game_id, live.game_id);
    assert!(g.remember_characteristic_effect(&old));
    let copy = g.simulation_copy(SimulationKind::Standard, true);
    assert_eq!(copy.card_ids_in_zones(&[PlayerZone::Battlefield]).len(), 1);
    assert_eq!(
        copy.characteristic_effect_sources(),
        &[old.game_id.unwrap()]
    );
    assert_eq!(
        copy.player(Two).battlefield[0].power_toughness(),
        Some((1, 2))
    );
}

#[test]
fn aBarrowgoyfThatIsStillInPlayIsCopiedWithItsPower() {
    let mut g = goyf_game(false);
    g.check_state_effects();
    let original = &g.player(Two).battlefield[0];
    assert_eq!(original.power_toughness(), Some((1, 2)));
    let copy = g.simulation_copy(SimulationKind::Standard, true);
    let goyf = copy
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Barrowgoyf")
        .unwrap();
    assert_eq!(goyf.power_toughness(), original.power_toughness());
}

#[test]
fn aSourceThatIsStillInPlayHasItsEffectAppliedOnceInTheCopy() {
    let mut p = Player::default();
    p.put_in_play(installed_card("Grizzly Bears"));
    p.put_in_play(installed_card("Glorious Anthem"));
    let game = Game::new([Player::default(), p]);
    let copy = game.simulation_copy(SimulationKind::Standard, true);
    let orig = &game.player(Two).battlefield[0];
    let bear = copy
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears")
        .unwrap();
    assert_eq!(orig.power_toughness(), Some((3, 3)));
    assert_eq!(bear.power_toughness(), orig.power_toughness());
}
