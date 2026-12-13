use super::installed_card;
use forge_native::game::{
    Game, Phase, Player,
    Seat::{One, Three, Two},
    Target,
    card_identity::PlayerZone,
    cast_restriction::EntryChoice,
};

#[test]
fn additionalTriggersAreDeterminedBeforePermanentsAreGivenAway() {
    let mut game = Game::before_table_play(
        vec![Player::default(); 3],
        Two,
        &[Some(0), Some(1), Some(2)],
    )
    .unwrap();
    game.phase = Phase::Main1;
    game.with_entry_choices(&[(Two, EntryChoice::CreatureType("Rabbit"))], |game| {
        game.add_card_to_zone(
            Two,
            PlayerZone::Battlefield,
            installed_card("Roaming Throne"),
        );
        Ok(())
    })
    .unwrap();
    for _ in 0..6 {
        game.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Plains"));
    }
    game.add_card_to_zone(
        Two,
        PlayerZone::Hand,
        installed_card("Dack Fayden, Helping Hand"),
    );
    for name in ["Preston, the Vanisher", "Runeclaw Bear"]
        .into_iter()
        .chain(std::iter::repeat_n("Plains", 10))
    {
        game.add_card_to_zone(Two, PlayerZone::Library, installed_card(name));
    }
    game.check_state_effects();

    game.cast_main(0, Target::None).unwrap();
    while game.phase != Phase::End {
        game.resolve_stack().unwrap();
        game.advance().unwrap();
    }
    let permanents: Vec<_> = [One, Two, Three]
        .into_iter()
        .flat_map(|seat| {
            game.player(seat)
                .battlefield
                .iter()
                .map(move |body| (seat, body))
        })
        .collect();
    let preston = permanents
        .iter()
        .find(|(_, b)| b.card.name == "Preston, the Vanisher" && !b.card.is_token)
        .unwrap();
    let bear = permanents
        .iter()
        .find(|(_, b)| b.card.name == "Runeclaw Bear" && !b.card.is_token)
        .unwrap();
    assert_ne!(preston.0, Two);
    assert_ne!(bear.0, Two);
    assert_ne!(preston.0, bear.0);
    let bear_tokens: Vec<_> = permanents
        .iter()
        .filter(|(_, b)| b.card.name == "Runeclaw Bear" && b.card.is_token)
        .collect();
    assert_eq!(bear_tokens.len(), 2);
    for (controller, token) in bear_tokens {
        assert_eq!(*controller, Two);
        assert_eq!(token.power_toughness(), Some((0, 1)));
        assert_eq!(token.card.colors, 1);
        assert!(token.card.has_type("Illusion"));
        assert!(!token.card.has_type("Bear"));
    }
}
