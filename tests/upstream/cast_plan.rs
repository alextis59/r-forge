use super::*;

#[test]
fn testKeepColorsOpen() {
    let mut ai = player();
    for name in ["Forest", "Forest", "Swamp", "Swamp"] {
        ai.put_in_play(installed_card(name));
    }
    ai.hand = vec![installed_card("Bear Cub"); 2];
    let mut game = Game::new([player(), ai]);
    game.phase = Phase::Main2;
    game.active = Two;
    let plan = forge_native::duel::plan_main_casts(&game, usize::MAX).unwrap();
    assert!(
        plan[0]
            .source
            .card(game.player(Two))
            .unwrap()
            .has_type("Creature")
    );
    assert_eq!(plan.len(), 2);
    assert!(plan.iter().all(|d| d.name == "Bear Cub"));
    assert!(game.player(Two).battlefield.iter().all(|b| !b.tapped));
}

fn simulate(board: &[&str], hand: &str, treasures: usize, sick: bool) -> Game<'static> {
    let mut ai = player();
    let mut token_db = Game::new([player(), player()]);
    for &name in board {
        ai.put_in_play(installed_card(name));
        ai.battlefield.last_mut().unwrap().summoning_sick = sick;
    }
    for _ in 0..treasures {
        ai.put_in_play(
            token_db
                .token_prototype("c_a_treasure_sac", "", Two)
                .unwrap(),
        );
    }
    ai.hand.push(installed_card(hand));
    let mut original = Game::new([player(), ai]);
    original.active = Two;
    original.phase = Phase::Main1;
    let mut sim = original.clone();
    sim.try_ai_cast(forge_native::game::CastFrom::Hand(0), |_| {
        forge_native::game::Target::None
    })
    .unwrap();
    sim.resolve_stack().unwrap();
    assert!(forge_native::duel::position_value(&sim, Two) > 0);
    assert_eq!(original.player(Two).hand[0].name, hand);
    sim
}
#[test]
fn dontPayWithAshnodsAltar() {
    let game = simulate(
        &["Llanowar Elves", "Ashnod's Altar"],
        "Mind Stone",
        1,
        false,
    );
    for name in ["Mind Stone", "Llanowar Elves"] {
        assert!(
            game.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == name)
        );
    }
}
#[test]
fn payWithTreasuresOverPhyrexianAltar() {
    let mut board = vec!["Squire"; 6];
    board.push("Phyrexian Altar");
    let game = simulate(&board, "Shivan Dragon", 6, true);
    let b = &game.player(Two).battlefield;
    assert!(b.iter().any(|b| b.card.name == "Shivan Dragon"));
    assert!(b.iter().any(|b| b.card.name == "Squire"));
    assert!(!b.iter().any(|b| b.card.is_token));
}
#[test]
fn payWithCreaturesOverSacrificeLands() {
    let game = simulate(
        &["Llanowar Elves", "Seafloor Debris", "Plains", "Fervor"],
        "Grizzly Bears",
        0,
        true,
    );
    let b = &game.player(Two).battlefield;
    assert!(b.iter().any(|b| b.card.name == "Grizzly Bears"));
    assert!(b.iter().any(|b| b.card.name == "Seafloor Debris"));
    assert!(
        b.iter()
            .find(|b| b.card.name == "Llanowar Elves")
            .unwrap()
            .tapped
    );
}
#[test]
fn useRequiredMultiManaSourceFirst() {
    let game = simulate(&["Sol Ring", "Chromatic Orrery"], "Steel Golem", 0, false);
    assert!(!game.player(Two).battlefield[0].tapped);
    assert!(game.player(Two).battlefield[1].tapped);
}
