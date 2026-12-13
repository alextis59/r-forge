use super::*;
#[test]
fn test_103_3_players_start_at_20_life() {
    let mut game = Game::new([player(), player()]);
    assert_eq!(game.player(One).life, 20);
    assert_eq!(game.player(Two).life, 20);
    game.concede(One);
    won(&game, Two, 1);
}
#[test]
fn test_103_7a_first_player_skips_draw_step_of_first_turn() {
    let (mut p, mut q) = (player(), player());
    let plains = Card::plain("Plains");
    p.library.push(plains.clone());
    q.library.push(Card::plain("Forest"));
    let mut game = Game::new([p, q]);
    at(&mut game, 2, Phase::End);
    assert_eq!(
        game.player(One).library.as_slice(),
        std::slice::from_ref(&plains)
    );
    at(&mut game, 3, Phase::Main1);
    assert_eq!(game.player(One).hand, [plains]);
    game.concede(One);
    won(&game, Two, 3);
}
