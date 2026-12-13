use super::*;
use forge_native::game::{Attack, CastFrom, SimulationKind, Target, depths::PermanentRef};
use forge_native::{
    duel::{next_combat_danger, predict_next_combats_remaining_life},
    game::card_identity::PlayerZone,
};

fn bear_game() -> (Game<'static>, PermanentRef) {
    let mut ai = player();
    ai.put_in_play(installed_card("Grizzly Bears"));
    let bear = PermanentRef {
        controller: Two,
        id: ai.battlefield[0].id,
    };
    (Game::new([player(), ai]), bear)
}

#[test]
fn copyRemembersWhatLeftTheBattlefieldThisTurn() {
    let (mut game, bear) = bear_game();
    game.destroy_permanent(bear, true).unwrap();
    assert_eq!(game.left_battlefield_this_turn().len(), 1);
    let copy = game.simulation_copy(SimulationKind::Standard, false);
    let history: Vec<_> = copy
        .left_battlefield_this_turn()
        .map(|(seat, b)| (seat, b.id, b.card.name))
        .collect();
    assert_eq!(history, [(Two, bear.id, "Grizzly Bears")]);
    assert!(copy.revolt(Two));
}

#[test]
fn copyOfAnEmptyTurnHasNoHistory() {
    let (game, _) = bear_game();
    let copy = game.simulation_copy(SimulationKind::Standard, false);
    assert_eq!(copy.left_battlefield_this_turn().len(), 0);
}

fn copy_transformed_fable(token: bool) {
    let mut game = Game::new([player(), player()]);
    let fable = installed_card("Fable of the Mirror-Breaker");
    let original = game.add_card_to_zone(Two, PlayerZone::Battlefield, fable.clone());
    let physical = if token {
        let mut token_card = fable;
        token_card.is_token = true;
        game.add_card_to_zone(Two, PlayerZone::Battlefield, token_card)
    } else {
        original
    };
    let id = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(physical))
        .unwrap()
        .id;
    let source = PermanentRef {
        controller: Two,
        id,
    };
    use forge_native::game::CardFace;
    assert!(game.set_card_face(source, CardFace::Back));
    assert_eq!(
        game.card_by_id(physical).unwrap().name,
        "Reflection of Kiki-Jiki"
    );
    let mut copy = game.simulation_copy(SimulationKind::Standard, false);
    let copied = copy
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(physical))
        .unwrap();
    assert_eq!(copied.card.is_token, token);
    assert_eq!(copied.card.name, "Reflection of Kiki-Jiki");
    assert_eq!(
        copied.card.other_face().unwrap().name,
        "Fable of the Mirror-Breaker"
    );
    assert!(
        copy.copy_last_state_battlefield()
            .iter()
            .any(|(_, b)| b.card.game_id == Some(physical)
                && b.card.displayed_face() == CardFace::Back)
    );
    assert!(copy.set_card_face(source, CardFace::Front));
    assert_eq!(
        copy.card_by_id(physical).unwrap().name,
        "Fable of the Mirror-Breaker"
    );
    assert_eq!(
        game.card_by_id(physical).unwrap().displayed_face(),
        CardFace::Back
    );
}

#[test]
fn copyKeepsATransformedCardAndItsOtherFace() {
    copy_transformed_fable(false);
}

#[test]
fn copyKeepsTheOtherFaceOfATransformedToken() {
    copy_transformed_fable(true);
}

#[test]
fn copyDuringCombatSurvivesAPlaneswalkerThatLeft() {
    let mut opponent = player();
    opponent.put_in_play(installed_card("Grizzly Bears"));
    opponent.battlefield[0].summoning_sick = false;
    let mut ai = player();
    ai.put_in_play(installed_card("Jace Beleren"));
    let walker = PermanentRef {
        controller: Two,
        id: ai.battlefield[0].id,
    };
    let mut game = Game::new([opponent, ai]);
    game.phase = Phase::Combat;
    game.declare_attacks_at(&[0], &[(0, walker.id)], |_| false)
        .unwrap();
    game.destroy_permanent(walker, true).unwrap();
    let mut copy = game.simulation_copy(SimulationKind::Standard, false);
    assert_eq!(
        copy.combat_step,
        forge_native::game::CombatStep::DeclareAttackers
    );
    copy.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![],
    }])
    .unwrap();
    assert_eq!(copy.player(Two).life, 20);
    assert_eq!(copy.player(Two).graveyard[0].name, "Jace Beleren");
}

#[test]
fn copyOfTheStackKeepsTheOrderAndPointsACounterspellAtItsSpell() {
    let mut opponent = player();
    let mut ai = player();
    for _ in 0..5 {
        opponent.put_in_play(installed_card("Plains"));
    }
    for _ in 0..3 {
        ai.put_in_play(installed_card("Island"));
    }
    opponent.hand.push(installed_card("Serra Angel"));
    ai.hand.push(installed_card("Counterspell"));
    let mut game = Game::new([opponent, ai]);
    game.phase = Phase::Main1;
    game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    let angel = game.top_spell_id().unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(angel), 0)
        .unwrap();
    assert_eq!(game.stack_size(), 2);
    let mut copy = game.simulation_copy(SimulationKind::Standard, true);
    assert_eq!(copy.stack_size(), 2);
    let (top, target) = copy.spell_on_stack(copy.top_spell_id().unwrap()).unwrap();
    assert_eq!(top.name, "Counterspell");
    let Target::Spell(id) = target else {
        panic!("expected a targeted spell")
    };
    assert_eq!(copy.spell_on_stack(id).unwrap().0.name, "Serra Angel");
    copy.resolve_stack().unwrap();
    assert_eq!(copy.player(One).graveyard[0].name, "Serra Angel");
    assert_eq!(game.stack_size(), 2);
}

#[test]
fn dangerCheckAgreesWithTheTwoPredictionsItReplaces() {
    let mut game = Game::with_starting_player([player(), player()], Two);
    game.phase = Phase::Main1;
    let check = |game: &Game| {
        let danger = |serious| {
            predict_next_combats_remaining_life(game, Two, serious, false, 0, &[]) == i32::MIN
        };
        let old = if danger(true) {
            2
        } else {
            u8::from(danger(false))
        };
        assert_eq!(next_combat_danger(game, Two), old);
    };
    check(&game);
    for _ in 0..2 {
        game.add_card_to_zone(
            One,
            PlayerZone::Battlefield,
            installed_card("Grizzly Bears"),
        );
    }
    check(&game);
    for life in [20, 12, 8, 5, 4, 3, 2, 1] {
        game.set_life_total(Two, life);
        check(&game);
    }
    for _ in 0..2 {
        game.add_card_to_zone(One, PlayerZone::Battlefield, installed_card("Serra Angel"));
    }
    game.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Grizzly Bears"),
    );
    for life in [20, 14, 10, 7, 5, 3] {
        game.set_life_total(Two, life);
        check(&game);
    }
    for _ in 0..3 {
        game.add_card_to_zone(
            One,
            PlayerZone::Battlefield,
            installed_card("Air Elemental"),
        );
    }
    for life in [20, 9, 6] {
        game.set_life_total(Two, life);
        check(&game);
    }
}
