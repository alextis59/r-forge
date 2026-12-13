use super::installed_card;
use forge_native::game::{
    Game, Phase, Player, Seat::Two, card_identity::PlayerZone, player_effect::PlayerEffect,
};

#[test]
fn bifurIsStoriedAndCarriesItsTriggers() {
    let mut p = Player::default();
    p.put_in_play(installed_card("Bifur, Melodic Rider"));
    let mut g = Game::with_starting_player([Player::default(), p], Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    assert!(g.player(Two).battlefield[0].keywords().storied);
    assert!(!g.player(Two).has_effect(PlayerEffect::EnduringStory));
    for _ in 0..2 {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Sol Ring"));
    }
    g.check_state_effects();
    assert!(g.player(Two).has_effect(PlayerEffect::EnduringStory));
}

#[test]
fn thorinGrantsWardOnlyWithAnEnduringStory() {
    let mut p = Player::default();
    p.put_in_play(installed_card("Thorin Oakenshield"));
    p.put_in_play(installed_card("Grizzly Bears"));
    let mut g = Game::new([Player::default(), p]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    assert!(!g.player(Two).has_effect(PlayerEffect::EnduringStory));
    assert_eq!(g.player(Two).battlefield[1].ward_costs().count(), 0);
    for _ in 0..2 {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Sol Ring"));
    }
    g.check_state_effects();
    assert!(g.player(Two).has_effect(PlayerEffect::EnduringStory));
    assert_eq!(g.player(Two).battlefield[1].ward_costs().count(), 1);
    assert_eq!(g.player(Two).battlefield[0].ward_costs().count(), 1);
}

#[test]
fn wardIsLostIfTheStaticConditionWereUnmet() {
    let mut p = Player::default();
    p.put_in_play(installed_card("Grizzly Bears"));
    for _ in 0..3 {
        p.put_in_play(installed_card("Sol Ring"));
    }
    let mut g = Game::new([Player::default(), p]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    assert!(!g.player(Two).has_effect(PlayerEffect::EnduringStory));
    assert_eq!(g.player(Two).battlefield[0].ward_costs().count(), 0);
}
