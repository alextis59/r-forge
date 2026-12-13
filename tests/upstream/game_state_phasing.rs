use super::installed_card;
use forge_native::{
    game::{
        Game, Outcome, Phase, Player, PlayerResult,
        Seat::{Three, Two},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    state_evaluator::{game_position, is_winning},
};

fn three_player_main2(teams: [Option<u8>; 3]) -> Game<'static> {
    let mut game = Game::before_table_play(vec![Player::default(); 3], Two, &teams).unwrap();
    game.phase = Phase::Main2;
    game.check_state_effects();
    game
}

#[test]
fn testAlliedResourcesImproveTeamScore() {
    let mut game = three_player_main2([Some(1), Some(0), Some(0)]);
    let score = game_position(&game, Two).strategic;
    game.add_card_to_zone(
        Three,
        PlayerZone::Battlefield,
        installed_card("Shivan Dragon"),
    );
    assert!(game_position(&game, Two).strategic > score);

    let score = game_position(&game, Two).strategic;
    game.set_life_total(Three, game.player(Three).life + 2);
    assert!(game_position(&game, Two).strategic > score);

    let score = game_position(&game, Two).strategic;
    game.add_card_to_zone(Three, PlayerZone::Hand, installed_card("Runeclaw Bear"));
    assert!(game_position(&game, Two).strategic > score);
}

#[test]
fn testLostPlayerGetsTerminalScoreInMultiplayerGame() {
    let mut game = three_player_main2([None; 3]);
    game.concede(Two);
    assert_eq!(game.outcome, Outcome::InProgress);
    assert_eq!(game.player_result(Two), Some(PlayerResult::Lost));
    let score = game_position(&game, Two).strategic;
    assert!(score > i64::from(i32::MIN));
    assert_eq!(score, i64::from(i32::MIN) + 1 + i64::from(game.turn) * 1000);
}

#[test]
fn testFinishedWinnerGetsTerminalScoreInMultiplayerGame() {
    let mut game = three_player_main2([None; 3]);
    game.finish_table_winner(Two).unwrap();
    assert_eq!(game.outcome, Outcome::InProgress);
    assert!(!game.playing_seats().any(|seat| seat == Two));
    assert!(is_winning(
        game_position(&game, Two).strategic.try_into().unwrap()
    ));
}

#[test]
fn testPhasingSeparatesStrategicAndAvailableValue() {
    let mut p = Player::default();
    p.put_in_play(installed_card("Mountain"));
    p.hand.push(installed_card("Shivan Dragon"));
    let mountain = PermanentRef {
        controller: Two,
        id: p.battlefield[0].id,
    };
    let mut g = Game::with_starting_player([Player::default(), p], Two);
    g.phase = Phase::Main2;
    let score = game_position(&g, Two);
    g.phase_out(mountain).unwrap();
    let phased = game_position(&g, Two);
    assert_eq!(phased.strategic, score.strategic);
    assert!(phased.available < score.available);
    g.set_normal_phase_return(mountain, false).unwrap();
    let contingent = game_position(&g, Two);
    assert!(contingent.strategic < score.strategic);
}
