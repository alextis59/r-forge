use super::{installed_card, player};
use forge_native::{
    duel::choose_main_cast,
    game::{CastFrom, Game, Outcome, Phase, Seat::One, Target},
};
fn setup(library: usize, creatures: usize, oracle: bool) -> (Game<'static>, Vec<CastFrom>) {
    let mut p = player();
    p.library = vec![installed_card("Island"); library];
    for _ in 0..creatures {
        p.put_in_play(installed_card("Narcomoeba"));
    }
    if oracle {
        p.graveyard.push(installed_card("Thassa's Oracle"));
    }
    for _ in 0..4 {
        p.put_in_play(installed_card("Swamp"));
    }
    let index = p.graveyard.len();
    p.graveyard.push(installed_card("Dread Return"));
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    let board = &g.player(One).battlefield;
    let sacrifices = [board[0].id, board[1].id, board[2].id];
    (g, vec![CastFrom::FlashbackThree { index, sacrifices }])
}
#[test]
fn theFlashbackIsPaidWithThreeCreaturesForTheOracle() {
    let (mut g, candidates) = setup(0, 3, true);
    let (source, target) = g.dread_return_win(One, candidates).unwrap();
    let oracle = g
        .player(One)
        .graveyard
        .iter()
        .find(|c| c.name == "Thassa's Oracle")
        .unwrap();
    assert_eq!(
        target,
        Target::Graveyard {
            owner: One,
            first: oracle.graveyard_id.unwrap(),
            second: None
        }
    );
    assert_eq!(choose_main_cast(&g), Some(source));
    g.cast_from(source, target).unwrap();
    assert_eq!(g.player(One).battlefield.len(), 4);
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .filter(|c| c.name == "Narcomoeba")
            .count(),
        3
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Dread Return");
    assert_eq!(g.outcome, Outcome::InProgress);
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
}
#[test]
fn withTwoCreaturesThereIsNothingToPayWith() {
    let (g, cs) = setup(0, 2, true);
    assert!(g.dread_return_win(One, cs).is_none());
    assert_eq!(choose_main_cast(&g), None);
}
#[test]
fn notWhileTheLibraryIsFull() {
    let (g, cs) = setup(10, 3, true);
    assert!(g.dread_return_win(One, cs).is_none());
}
#[test]
fn notWithoutTheOracleInTheGraveyard() {
    let (g, cs) = setup(0, 3, false);
    assert!(g.dread_return_win(One, cs).is_none());
}
