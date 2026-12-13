use super::*;
use std::collections::HashMap;

fn pay(
    cost: &str,
    expected: usize,
    board: &[(&'static str, usize)],
    hand: &[&str],
) -> HashMap<&'static str, usize> {
    let mut p = player();
    for &(name, copies) in board {
        for _ in 0..copies {
            p.put_in_play(installed_card(name));
        }
    }
    p.hand.extend(hand.iter().map(|name| evaluation_card(name)));
    p.hand.push(installed_card("Grizzly Bears"));
    let mut game = Game::new([player(), p]);
    game.active = Two;
    game.phase = Phase::Main2;
    let p = game.player(Two);
    let paid = p
        .plan_spell_payment(p.hand.last().unwrap(), cost.parse().unwrap(), 0)
        .unwrap();
    assert_eq!(paid.len(), expected);
    let mut left: HashMap<_, _> = board.iter().copied().collect();
    for part in paid {
        *left.get_mut(p.battlefield[part.index].card.name).unwrap() -= 1;
    }
    left
}

#[test]
fn genericPartKeepsBothColoursAvailable() {
    let left = pay("3 B", 4, &[("Swamp", 4), ("Island", 2)], &[]);
    assert!(left["Swamp"] >= 1 && left["Island"] >= 1);
}
#[test]
fn genericPartPrefersTheOtherColour() {
    let left = pay("1 B", 2, &[("Swamp", 2), ("Island", 4)], &[]);
    assert!(left["Swamp"] >= 1 && left["Island"] >= 1);
}
#[test]
fn hybridShardLeavesBothColoursAvailable() {
    let left = pay("U/B", 1, &[("Swamp", 1), ("Island", 2)], &[]);
    assert!(left["Swamp"] >= 1 && left["Island"] >= 1);
}
#[test]
fn coloredShardDoesNotDrainItsColour() {
    let left = pay("3 W", 4, &[("Plains", 2), ("Island", 4)], &[]);
    assert!(left["Plains"] >= 1 && left["Island"] >= 1);
}
#[test]
fn threeColoursAreAllKept() {
    let left = pay(
        "2 R",
        3,
        &[("Mountain", 2), ("Forest", 2), ("Plains", 2)],
        &[],
    );
    assert!(left["Mountain"] >= 1 && left["Forest"] >= 1 && left["Plains"] >= 1);
}
#[test]
fn multiColourSourcesKeepWhatTheHandNeeds() {
    let left = pay(
        "2 G G",
        4,
        &[
            ("Plains", 2),
            ("Forest", 1),
            ("Formidable Commons", 2),
            ("Greenhouse Propagator", 1),
        ],
        &["Vigorbloom Charm"],
    );
    assert!(left["Plains"] >= 1);
    assert!(left["Forest"] + left["Formidable Commons"] + left["Greenhouse Propagator"] >= 1);
}
#[test]
fn unavoidableDrainStillPaysWithSameNumberOfLands() {
    let left = pay("2 B", 3, &[("Swamp", 2), ("Island", 2)], &[]);
    assert_eq!(left["Swamp"] + left["Island"], 1);
}

fn sacrifice_board(tokens: usize, permanents: &[&str]) -> Player<'static> {
    let mut ai = player();
    let mut game = Game::new([player(), player()]);
    for name in permanents {
        ai.put_in_play(installed_card(name));
    }
    for _ in 0..tokens {
        let zombie = game.token_prototype("b_2_2_zombie", "", Two).unwrap();
        ai.put_in_play(zombie);
    }
    ai
}
fn can_pay(ai: &mut Player<'static>, name: &str) -> bool {
    ai.hand.push(installed_card(name));
    ai.predicts_payment(ai.hand.last().unwrap())
}
#[test]
fn sacrificeSourceIsUsedOncePerFodder() {
    let mut game = sacrifice_board(3, &["Phyrexian Altar"]);
    assert!(can_pay(&mut game, "Centaur Courser"));
    assert!(!can_pay(&mut game, "Hill Giant"));
}
#[test]
fn sacrificeSourceNeedsFodderForEachUse() {
    assert!(!can_pay(
        &mut sacrifice_board(2, &["Phyrexian Altar"]),
        "Centaur Courser"
    ));
}
#[test]
fn sacrificeSourceMakingTwoManaIsUsedOncePerFodder() {
    let mut game = sacrifice_board(2, &["Ashnod's Altar"]);
    assert!(can_pay(&mut game, "Juggernaut"));
    assert!(!can_pay(&mut game, "Gilded Lotus"));
}
#[test]
fn selfSacrificeSourceIsNotAlsoFodder() {
    let mut game = sacrifice_board(2, &["Phyrexian Altar", "Blood Pet"]);
    assert!(can_pay(&mut game, "Centaur Courser"));
    assert!(!can_pay(&mut game, "Hill Giant"));
}
#[test]
fn humanScannedByAiCountsSacrificeMana() {
    use forge_native::game::Controller;
    let mut human = sacrifice_board(2, &["Phyrexian Altar", "Blood Pet"]);
    human.controller = Controller::Human;
    assert!(!can_pay(&mut human, "Hill Giant"));
    human.hand.push(installed_card("Centaur Courser"));
    let mut game = Game::new([player(), human]);
    game.active = Two;
    game.phase = Phase::Main2;
    assert_eq!(
        game.actionable_hand(Two, std::time::Duration::from_secs(5)),
        [1]
    );
    assert_eq!(game.player(Two).controller, Controller::Human);
}
