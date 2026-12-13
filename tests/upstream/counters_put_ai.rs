use super::*;
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::Attack,
};

#[test]
fn testPowerUp_savesAttackerFromLethalCombat_aiActivates() {
    let (mut ai, mut opponent) = (player(), player());
    ai.put_in_play(installed_card("Brave Brawler"));
    for _ in 0..5 {
        ai.put_in_play(installed_card("Plains"));
    }
    opponent.put_in_play(installed_card("Giant Spider"));
    let mut game = Game::new([ai, opponent]);
    game.phase = Phase::Combat;
    game.declare_attackers(&[0], |_| true).unwrap();
    game.declare_blocks_with_priority(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    let Some(PriorityPlay::BoardAbility(play)) =
        choose_priority_play(&mut game, One, AiPolicy::default())
    else {
        panic!("AI must power up its blocked attacker");
    };
    assert_eq!(play.source.id, game.player(One).battlefield[0].id);
    game.activate_board_ability(play).unwrap();
    game.resolve_top().unwrap();
    game.pass_blocker_priority().unwrap();
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((4, 3))
    );
    assert_eq!(game.player(Two).graveyard[0].name, "Giant Spider");
}
