use super::*;
fn bastion(bear: bool, walker: bool, poison: u16) -> Game<'static> {
    let mut ai = player();
    let mut opponent = player();
    ai.put_in_play(installed_card("Karn's Bastion"));
    for _ in 0..4 {
        ai.put_in_play(installed_card("Wastes"));
    }
    if walker {
        ai.put_in_play(installed_card("Karn, Scion of Urza"));
        ai.battlefield.last_mut().unwrap().loyalty_counters = 5;
    }
    if bear {
        ai.put_in_play(installed_card("Runeclaw Bear"));
        ai.battlefield.last_mut().unwrap().plus_one_counters = 1;
    }
    opponent.poison = poison;
    let mut game = Game::new([opponent, ai]);
    game.active = Two;
    game.phase = Phase::Main2;
    assert_eq!(
        game.player(Two).battlefield[0]
            .card
            .proliferate_cost
            .unwrap()
            .remaining(),
        4
    );
    game
}

#[test]
fn testProliferate_noCounters_aiDoesNotActivate() {
    let game = bastion(false, false, 0);
    assert!(!game.wants_to_proliferate(Two, game.player(Two).battlefield[0].id));
}
#[test]
fn testProliferate_valueBelowCost_aiDoesNotActivate() {
    let game = bastion(true, false, 0);
    assert!(!game.wants_to_proliferate(Two, game.player(Two).battlefield[0].id));
}
#[test]
fn testProliferate_lethalPoison_aiActivates() {
    let game = bastion(false, false, 9);
    assert!(game.wants_to_proliferate(Two, game.player(Two).battlefield[0].id));
}

#[test]
fn testProliferate_valueMeetsCost_aiActivates() {
    let game = bastion(true, true, 0);
    assert!(game.wants_to_proliferate(Two, game.player(Two).battlefield[0].id));
}
