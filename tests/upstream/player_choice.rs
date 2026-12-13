use super::{installed_card, player};
use forge_native::game::{
    Game, Phase, PlayerChoice,
    Seat::{One, Three, Two},
    card_identity::PlayerZone,
};

#[test]
fn testCurseChoiceUsesPreferredOpponentFromAllPlayers() {
    let mut game =
        Game::before_table_play(vec![player(); 3], Two, &[Some(0), Some(1), Some(2)]).unwrap();
    game.phase = Phase::Main1;
    game.set_life_total(One, 20);
    game.set_life_total(Three, 25);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Mountain"));
    assert_eq!(
        game.choose_player(Two, &[One, Two, Three], PlayerChoice::Curse),
        Some(Three)
    );

    game.add_card_to_zone(Two, PlayerZone::Hand, installed_card("Akroan Horse"));
    game.put_from_hand_onto_battlefield(Two, 0).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Three).battlefield[0].card.name, "Akroan Horse");
    while game.active != Three || game.phase != Phase::Upkeep {
        game.advance().unwrap();
    }
    game.resolve_stack().unwrap();
    for seat in [One, Two] {
        assert!(
            game.player(seat)
                .battlefield
                .iter()
                .any(|body| body.card.is_token && body.card.has_type("Soldier"))
        );
    }
    assert_eq!(game.player(Three).battlefield.len(), 1);
}
