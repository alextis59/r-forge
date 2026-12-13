//! Forge's refusal decisions for matching charge counters and spells cast for zero mana.
use super::{installed_card, player};
use forge_native::game::{
    CastFrom, Game, Seat,
    Seat::{One, Two},
};

fn board(permanent: Option<(&str, Seat, u16)>) -> Game<'static> {
    let mut players = [player(), player()];
    players[Two as usize].hand.extend(
        ["Black Lotus", "Mox Emerald", "Mox Pearl", "Sol Ring"]
            .into_iter()
            .map(installed_card),
    );
    if let Some((name, seat, charge)) = permanent {
        let p = &mut players[seat as usize];
        p.put_in_play(installed_card(name));
        p.battlefield.last_mut().unwrap().charge_counters = charge;
    }
    Game::new(players)
}
fn problem(game: &Game, name: &str) -> Option<&'static str> {
    let hand = &game.player(Two).hand;
    let i = hand.iter().position(|c| c.name == name).unwrap();
    game.counter_wall_problem(&hand[i], CastFrom::Hand(i))
}
#[test]
fn aSpellThatCostsNothingIsRefusedWithAVoidMirrorInPlay() {
    let game = board(Some(("Void Mirror", Two, 0)));
    assert_eq!(
        problem(&game, "Black Lotus"),
        Some("void-mirror-counters-free-spell")
    );
    assert_eq!(
        problem(&game, "Mox Emerald"),
        Some("void-mirror-counters-free-spell")
    );
}
#[test]
fn aSpellWithACostIsLeftToTheRolloutsAndWithoutTheMirrorNothingIsRefused() {
    assert_eq!(
        problem(&board(Some(("Void Mirror", Two, 0))), "Sol Ring"),
        None
    );
    assert_eq!(problem(&board(None), "Black Lotus"), None);
}
#[test]
fn aChaliceWithNoCountersRefusesTheFreeSpells() {
    let game = board(Some(("Chalice of the Void", Two, 0)));
    assert_eq!(problem(&game, "Mox Pearl"), Some("chalice-counters-spell"));
    assert_eq!(problem(&game, "Sol Ring"), None);
}
#[test]
fn aChaliceAtOneRefusesTheSpellsWithManaValueOneOnly() {
    let game = board(Some(("Chalice of the Void", Two, 1)));
    assert_eq!(problem(&game, "Sol Ring"), Some("chalice-counters-spell"));
    assert_eq!(problem(&game, "Mox Pearl"), None);
}
#[test]
fn anOpponentsChaliceCountersTheAisSpellsToo() {
    assert_eq!(
        problem(&board(Some(("Chalice of the Void", One, 0))), "Black Lotus"),
        Some("chalice-counters-spell")
    );
}
