use super::installed_card;
use forge_native::{
    duel::main_phase_with_limit,
    game::{
        Game, Phase, Player,
        Seat::{One, Two},
    },
};

fn position(creatures: usize) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    p.put_in_play(installed_card("Champion of the Weird"));
    for _ in 0..creatures {
        q.put_in_play(installed_card("Blooming Stinger"));
    }
    let mut game = Game::before_first_upkeep([q, p], Two);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

#[test]
fn testBlightAiTargetsOpponentWithCreatures() {
    let mut g = position(3);
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Champion of the Weird")
            .count(),
        1
    );
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Blooming Stinger")
            .count(),
        3
    );
    main_phase_with_limit(&mut g, Default::default(), usize::MAX).unwrap();
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .filter(|c| c.name == "Blooming Stinger")
            .count(),
        3
    );
    assert_eq!(
        g.player(Two)
            .graveyard
            .iter()
            .filter(|c| c.name == "Champion of the Weird")
            .count(),
        1
    );
}

#[test]
fn testBlightAiDoesNotActivateWithoutOpponentCreatures() {
    let mut g = position(0);
    let initial = g.player(Two).life;
    main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
    assert_eq!(g.player(Two).battlefield[0].minus_one_counters, 0);
    assert_eq!(g.player(Two).life, initial);
}
