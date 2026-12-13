use super::*;
use forge_native::game::{card_identity::PlayerZone, perpetual::Replacement};
use std::collections::HashMap;

#[test]
fn testPerpetualEntersTappedReplacementEffect() {
    let mut game = Game::new([player(), player()]);
    game.phase = Phase::Main1;
    let id = game.add_card_to_zone(One, PlayerZone::Hand, installed_card("Runeclaw Bear"));
    let vars = HashMap::from([("ETBTapped", "DB$ Tap | ETB$ True | Defined$ ReplacedCard")]);
    let rule = Replacement::parse("Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ ETBTapped | ReplacementResult$ Updated | Description$ This permanent enters tapped.", &vars).unwrap();
    game.grant_hand_replacement(One, id, rule).unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let bear = &game.player(One).battlefield[0];
    assert_eq!(bear.card.game_id, Some(id));
    assert!(bear.tapped);
}
