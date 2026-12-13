use super::{Game, One, Phase, Player, Two, installed_card};
use forge_native::game::InPlay;

fn upkeep(board: &[&str]) -> (Game<'static>, u64) {
    let mut ai = Player::default();
    let mut opponent = Player::default();
    for &name in board {
        opponent.put_in_play(installed_card(name));
    }
    ai.put_in_play(installed_card("Cryptoplasm"));
    let id = ai.battlefield.last().unwrap().id;
    for _ in 0..5 {
        ai.put_in_play(installed_card("Island"));
    }
    for p in [&mut ai, &mut opponent] {
        p.library = vec![installed_card("Runeclaw Bear"); 20];
    }
    let mut game = Game::new([opponent, ai]);
    game.phase = Phase::End;
    while game.phase != Phase::Main1 {
        game.advance().unwrap();
        game.resolve_stack().unwrap();
    }
    assert_eq!(game.active, Two);
    (game, id)
}
fn creature<'g>(game: &'g Game<'static>, id: u64) -> &'g InPlay<'static> {
    game.player(Two)
        .battlefield
        .iter()
        .find(|b| b.id == id)
        .unwrap()
}
#[test]
fn doesNotCopyABodyThatOnlyExistsOnTheirBoard() {
    let mut enemy = vec!["Nightmare"];
    enemy.extend(["Swamp"; 8]);
    let (game, id) = upkeep(&enemy);
    assert_eq!(creature(&game, id).card.name, "Cryptoplasm");
    assert!([One, Two].iter().all(|&s| {
        game.player(s)
            .graveyard
            .iter()
            .all(|c| c.name != "Nightmare")
    }));
}
#[test]
fn takesTheNextBestWhenTheTopPickIsATrap() {
    let mut enemy = vec!["Nightmare"];
    enemy.extend(["Swamp"; 8]);
    enemy.push("Serra Angel");
    let (game, id) = upkeep(&enemy);
    let b = creature(&game, id);
    assert_eq!(b.card.name, "Serra Angel");
    assert_eq!(b.power_toughness().unwrap().0, 4);
}
#[test]
fn ordinaryBoardStillCopiesTheBest() {
    let (game, id) = upkeep(&["Serra Angel", "Grizzly Bears"]);
    assert_eq!(creature(&game, id).card.name, "Serra Angel");
}
