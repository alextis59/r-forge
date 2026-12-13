use super::installed_card;
use forge_native::game::{
    Destination, Game, Player,
    Seat::{One, Two},
    player_effect::PlayerEffect,
};

fn artifacts(n: usize) -> Game<'static> {
    let mut player = Player::default();
    for i in 0..n {
        let mut ring = installed_card("Sol Ring");
        ring.keywords.storied = i == 0;
        player.put_in_play(ring);
    }
    Game::new([Player::default(), player])
}

#[test]
fn notStoriedBelowThree() {
    assert!(
        !artifacts(2)
            .player(Two)
            .has_effect(PlayerEffect::EnduringStory)
    );
}

#[test]
fn storiedAtThreeArtifacts() {
    assert!(
        artifacts(3)
            .player(Two)
            .has_effect(PlayerEffect::EnduringStory)
    );
}

#[test]
fn countsArtifactsLegendariesAndSagasTogether() {
    let mut game = artifacts(2);
    game.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        installed_card("History of Benalia"),
    );
    game.phase = forge_native::game::Phase::Main1;
    game.check_state_effects();
    assert!(game.player(Two).has_effect(PlayerEffect::EnduringStory));
}

#[test]
fn enduringOnceGained() {
    let mut game = artifacts(3);
    assert!(game.player(Two).has_effect(PlayerEffect::EnduringStory));
    for index in [2, 1] {
        let id = game.player(Two).battlefield[index].id;
        game.move_from_battlefield(Two, id, Destination::Graveyard)
            .unwrap();
    }
    assert!(game.player(Two).has_effect(PlayerEffect::EnduringStory));
    assert!(game.player(Two).battlefield[0].card.keywords.storied);
}

#[test]
fn opponentDoesNotGetIt() {
    let game = artifacts(3);
    assert!(game.player(Two).has_effect(PlayerEffect::EnduringStory));
    assert!(!game.player(One).has_effect(PlayerEffect::EnduringStory));
}

#[test]
fn legendaryNonArtifactsCount() {
    let mut p = Player::default();
    let mut ring = installed_card("Sol Ring");
    ring.keywords.storied = true;
    p.put_in_play(ring);
    p.put_in_play(installed_card("Grand Arbiter Augustin IV"));
    p.put_in_play(installed_card("Thalia, Guardian of Thraben"));
    let g = Game::new([Player::default(), p]);
    assert!(g.player(Two).has_effect(PlayerEffect::EnduringStory));
}

#[test]
fn legendaryArtifactsCountOnlyOnce() {
    let mut p = Player::default();
    let mut sword = installed_card("Sword of Kaldra");
    sword.keywords.storied = true;
    p.put_in_play(sword);
    p.put_in_play(installed_card("Helm of Kaldra"));
    let mut game = Game::new([Player::default(), p]);
    game.phase = forge_native::game::Phase::Main1;
    game.check_state_effects();
    assert!(!game.player(Two).has_effect(PlayerEffect::EnduringStory));
    game.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        installed_card("Sol Ring"),
    );
    game.check_state_effects();
    assert!(game.player(Two).has_effect(PlayerEffect::EnduringStory));
}
