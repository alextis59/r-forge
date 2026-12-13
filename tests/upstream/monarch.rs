use super::installed_card;
use forge_native::{
    duel::{AiPolicy, main_phase_with_limit},
    game::{
        Game, Phase, Player,
        Seat::{self, One, Two},
    },
};

fn scenario(previous: Option<Seat>) -> Game<'static> {
    let mut ai = Player::default();
    for name in [
        "Throne of the High City",
        "Swamp",
        "Swamp",
        "Swamp",
        "Swamp",
    ] {
        ai.put_in_play(installed_card(name));
    }
    let mut g = Game::with_starting_player([Player::default(), ai], Two);
    if let Some(seat) = previous {
        g.become_monarch(seat);
    }
    assert_eq!(g.monarch(), previous);
    g.phase = Phase::Main1;
    main_phase_with_limit(&mut g, AiPolicy::default(), 600).unwrap();
    g
}

#[test]
fn doesNotCrownItselfTwice() {
    let g = scenario(Some(Two));
    assert_eq!(g.monarch(), Some(Two));
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Throne of the High City")
            .count(),
        1
    );
}

#[test]
fn takesTheCrownFromAnOpponent() {
    assert_eq!(scenario(Some(One)).monarch(), Some(Two));
}

#[test]
fn claimsAnUnclaimedCrown() {
    assert_eq!(scenario(None).monarch(), Some(Two));
}
