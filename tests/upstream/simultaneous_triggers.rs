use super::{installed_card, player};
use forge_native::game::{Game, GraveyardReturn, Phase, Seat::One, Target, depths::PermanentRef};

#[test]
fn landEnteringAlongsideYavimayaIsAForest() {
    let mut p = player();
    p.put_in_play(installed_card("Roiling Canopy"));
    for _ in 0..5 {
        p.put_in_play(installed_card("Forest"));
    }
    p.put_in_play(installed_card("Grizzly Bears"));
    p.graveyard
        .extend(["Wastes", "Yavimaya, Cradle of Growth"].map(installed_card));
    p.hand.push(installed_card("Splendid Reclamation"));
    let mut game = Game::with_starting_player([p, player()], One);
    game.phase = Phase::Main1;
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    for b in game.player(One).battlefield.iter().rev().take(2) {
        assert!(b.tapped && b.card.has_type("Forest"));
    }
    game.resolve_stack().unwrap();
    let bear = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears")
        .unwrap();
    assert_eq!(bear.power_toughness(), Some((8, 8)));
}

#[test]
fn kodamaSeesMoxDiamondThatEntersWithItButMovesFirst() {
    let mut p = player();
    p.hand.push(installed_card("Island"));
    p.graveyard
        .extend(["Mox Diamond", "Kodama of the East Tree"].map(installed_card));
    p.put_in_play(installed_card("Forest"));
    let mut game = Game::with_starting_player([p, player()], One);
    game.phase = Phase::Main1;
    let effect = GraveyardReturn::from_script(
        "DB$ ChangeZoneAll | ChangeType$ Permanent.YouOwn | Origin$ Graveyard | Destination$ Battlefield",
    )
    .unwrap();
    game.return_from_graveyards(One, effect);
    game.check_state_effects();
    assert_eq!(game.stack_size(), 1);
    let kodama = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Kodama of the East Tree")
        .unwrap();
    assert_eq!(
        game.top_entry_trigger_source(),
        Some(PermanentRef {
            controller: One,
            id: kodama.id
        })
    );
    assert_eq!(game.player(One).graveyard[0].name, "Island");
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Mox Diamond")
    );
}
