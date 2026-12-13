use super::{installed_card, player};
use forge_native::game::{Game, Seat::One};

fn problem(life: i32, library: usize, giants: usize) -> Option<&'static str> {
    let mut ai = player();
    ai.library = vec![installed_card("Island"); library];
    ai.put_in_play(installed_card("Griselbrand"));
    let host = ai.battlefield[0].id;
    assert!(ai.battlefield[0].card.draw_ability.is_some());
    ai.life = life;
    let mut opponent = player();
    for _ in 0..giants {
        opponent.put_in_play(installed_card("Hill Giant"));
    }
    Game::new([ai, opponent]).draw_activation_problem(One, host)
}
#[test]
fn aDrawThatLeavesTheAiAlmostDeadIsRefused() {
    assert_eq!(problem(10, 20, 0), Some("life-draw-reckless"));
}
#[test]
fn aDrawWithLifeAndLibraryToSpareIsLeftToTheRollouts() {
    assert_eq!(problem(20, 20, 0), None);
}
#[test]
fn aDrawThatWouldEmptyTheLibraryIsRefused() {
    assert_eq!(problem(20, 5, 0), Some("life-draw-reckless"));
}
#[test]
fn aDrawIsRefusedWhenTheOpponentsCreaturesCanFinishWhatIsLeft() {
    assert_eq!(problem(20, 20, 5), Some("life-draw-reckless"));
}
