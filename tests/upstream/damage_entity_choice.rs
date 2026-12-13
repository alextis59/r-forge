use super::{installed_card, player};
use forge_native::game::{
    Game, Phase, Seat,
    Seat::{One, Three, Two},
    Target,
    card_identity::PlayerZone,
    depths::PermanentRef,
};

fn add_to_battlefield(game: &mut Game, seat: Seat, name: &str) -> PermanentRef {
    let identity = game.add_card_to_zone(seat, PlayerZone::Battlefield, installed_card(name));
    let body = game
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.game_id == Some(identity))
        .unwrap();
    PermanentRef {
        controller: seat,
        id: body.id,
    }
}

fn duel() -> Game<'static> {
    let mut game = Game::before_first_upkeep([player(), player()], Two);
    game.phase = Phase::Main1;
    game
}

#[test]
fn testChooseSingleEntityPrefersOpponentPlayer() {
    let mut game = duel();
    let mystic = add_to_battlefield(&mut game, Two, "Elvish Mystic");
    let mountain = add_to_battlefield(&mut game, Two, "Mountain");
    assert_eq!(
        game.choose_damage_entity(
            Two,
            mountain,
            5,
            true,
            &[Target::Player(One), mystic.target()],
            false
        ),
        Some(Target::Player(One))
    );
}

#[test]
fn testChooseSingleEntityPrefersKillableOpponentCreature() {
    let mut game = duel();
    let bears = add_to_battlefield(&mut game, One, "Grizzly Bears");
    let courser = add_to_battlefield(&mut game, One, "Centaur Courser");
    let mountain = add_to_battlefield(&mut game, Two, "Mountain");
    assert_eq!(
        game.choose_damage_entity(
            Two,
            mountain,
            2,
            true,
            &[courser.target(), bears.target()],
            false
        ),
        Some(bears.target())
    );
}

#[test]
fn testChooseSingleEntityMandatoryTargetsOwnWorst() {
    let mut game = duel();
    let mystic = add_to_battlefield(&mut game, Two, "Elvish Mystic");
    let angel = add_to_battlefield(&mut game, Two, "Serra Angel");
    let mountain = add_to_battlefield(&mut game, Two, "Mountain");
    let choices = [mystic.target(), angel.target()];
    assert_eq!(
        game.choose_damage_entity(Two, mountain, 2, true, &choices, false),
        Some(mystic.target())
    );
    assert_eq!(
        game.choose_damage_entity(Two, mountain, 2, true, &choices, true),
        None
    );
}

#[test]
fn testChooseSingleEntityMandatoryPrefersTeammateOverOwn() {
    let mut game =
        Game::before_table_play(vec![player(); 3], Two, &[Some(1), Some(0), Some(0)]).unwrap();
    game.phase = Phase::Main1;
    let angel = add_to_battlefield(&mut game, Two, "Serra Angel");
    let mystic = add_to_battlefield(&mut game, Three, "Elvish Mystic");
    let mountain = add_to_battlefield(&mut game, Two, "Mountain");
    let choices = [angel.target(), mystic.target()];
    assert_eq!(
        game.choose_damage_entity(Two, mountain, 2, true, &choices, false),
        Some(mystic.target())
    );
}
