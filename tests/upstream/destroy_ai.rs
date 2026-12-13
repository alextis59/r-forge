use super::*;
use forge_native::game::depths::PermanentRef;

fn dust_bowl_target(land: &str, bears: usize) -> Option<String> {
    let (mut ai, mut opponent) = (player(), player());
    ai.put_in_play(installed_card("Dust Bowl"));
    for _ in 0..5 {
        ai.put_in_play(installed_card("Forest"));
        opponent.put_in_play(installed_card("Forest"));
    }
    ai.hand.push(installed_card("Forest"));
    for _ in 0..bears {
        opponent.put_in_play(installed_card("Grizzly Bears"));
    }
    opponent.put_in_play(installed_card(land));
    let mut game = Game::with_starting_player([opponent, ai], Two);
    game.phase = Phase::Main1;
    game.check_state_effects();
    let source = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    let target = game.land_removal_target(source, Default::default())?;
    Some(
        game.player(target.controller)
            .battlefield
            .iter()
            .find(|b| b.id == target.id)?
            .card
            .name
            .into(),
    )
}
#[test]
fn testDustBowlCanAnswerHighPriorityLand() {
    assert_eq!(
        dust_bowl_target("Gaea's Cradle", 3).as_deref(),
        Some("Gaea's Cradle")
    );
}
#[test]
fn testDustBowlDoesNotSpendExtraLandOnLowPriorityLand() {
    assert_eq!(dust_bowl_target("Tranquil Cove", 0), None);
}
