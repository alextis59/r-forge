use super::{Game, One, Outcome, Phase, Two, card_database, player};
use forge_native::{
    ai_timeout::Sessions,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::card_identity::{CardId, PlayerZone},
};

fn position(source: &str, victim: &str, life: i32) -> (Game<'static>, CardId) {
    let card = |name| parse_card(card_database().get(name).unwrap()).unwrap();
    let mut opponent = player();
    opponent.life = life;
    let mut game = Game::before_first_upkeep([opponent, player()], Two);
    game.phase = Phase::Main1;
    // Forge's PlayerZoneBattlefield.add marks the newly added creatures summoning sick.
    game.add_card_to_zone(Two, PlayerZone::Hand, card(source));
    game.put_from_hand_onto_battlefield(Two, 0).unwrap();
    let victim = game.add_card_to_zone(One, PlayerZone::Hand, card(victim));
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    if source == "Fandaniel, Telophoroi Ascian" {
        game.add_card_to_zone(Two, PlayerZone::Graveyard, card("The Crystal's Chosen"));
    }
    for seat in [One, Two] {
        for _ in 0..10 {
            game.add_card_to_zone(seat, PlayerZone::Library, card("Plains"));
        }
    }
    game.check_state_effects();
    (game, victim)
}
fn play_next_turn(game: &mut Game) {
    let active = game.active;
    let sessions = Sessions::default();
    while game.active == active && game.outcome == Outcome::InProgress {
        play_ai_phase(game, &sessions, &[AiPolicy::default(); 2], 42).unwrap();
    }
}

#[test]
fn testAiSacrificesCreatureToAvoidLethalLifeLoss() {
    let (mut game, steiner) = position("Fandaniel, Telophoroi Ascian", "Adelbert Steiner", 1);
    play_next_turn(&mut game);
    assert_eq!(game.outcome, Outcome::InProgress);
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|c| c.game_id == Some(steiner))
    );
    assert_eq!(game.player(One).life, 1);
}

#[test]
fn testAiDoesNotSacrificeWhenLifeLossIsNotLethal() {
    let (mut game, steiner) = position("Fandaniel, Telophoroi Ascian", "Adelbert Steiner", 10);
    play_next_turn(&mut game);
    assert_eq!(game.outcome, Outcome::InProgress);
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.game_id == Some(steiner))
    );
    assert_eq!(game.player(One).life, 8);
}

#[test]
fn testAiSacrificesToPillarTombsToAvoidLethalLifeLoss() {
    let (mut game, bear) = position("Pillar Tombs of Aku", "Runeclaw Bear", 4);
    play_next_turn(&mut game);
    play_next_turn(&mut game);
    assert_eq!(game.outcome, Outcome::InProgress);
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|c| c.game_id == Some(bear))
    );
    assert_eq!(game.player(One).life, 4);
}
