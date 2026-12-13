use super::installed_card;
use forge_native::{
    duel::choose_main_cast,
    game::{CastFrom, Game, Phase, Player, Seat::Two, Target},
    state_evaluator::game_position,
};

fn scenario(lands: &[&str], creatures: &[&str], hand: &[&str], tapped: bool) -> Game<'static> {
    let mut p = Player::default();
    for name in lands {
        p.put_in_play(installed_card(name));
    }
    for name in creatures {
        p.put_in_play(installed_card(name));
        p.battlefield.last_mut().unwrap().tapped = tapped;
    }
    p.hand.extend(hand.iter().map(|n| installed_card(n)));
    let mut g = Game::with_starting_player([Player::default(), p], Two);
    g.phase = Phase::Main2;
    g
}

#[test]
fn testEvaluationStopsAfterProposedPlay() {
    let mut g = scenario(
        &["Island", "Forest", "Forest"],
        &[],
        &["Reach Through Mists", "Runeclaw Bear"],
        false,
    );
    for _ in 0..6 {
        g.add_card_to_zone(
            Two,
            forge_native::game::card_identity::PlayerZone::Library,
            installed_card("Runeclaw Bear"),
        );
    }
    let original = game_position(&g, Two);
    let after = g
        .score_one_play(Two, |c| c.cast_from(CastFrom::Hand(0), Target::None))
        .unwrap();
    assert_eq!(original.strategic, after.strategic);
    assert_eq!(g.player(Two).hand.len(), 2);
}

#[test]
fn testAllowsWideBoardPhasingRescue() {
    let g = scenario(
        &["Plains"; 4],
        &["Shivan Dragon", "Serra Angel", "Runeclaw Bear"],
        &["Clever Concealment"],
        true,
    );
    let p = g.player(Two);
    let targets = p
        .battlefield
        .iter()
        .filter(|b| b.card.has_type("Creature"))
        .map(|b| b.id)
        .collect::<Vec<_>>();
    let play = |copy: &mut Game<'static>| {
        copy.cast_targeting_controlled_permanents(Two, CastFrom::Hand(0), &targets)
    };
    let after = g.score_one_play(Two, play).unwrap();
    assert!(after.available < after.strategic);
    assert!(g.one_play_acceptable(Two, p.hand[0].game_id, false, play));
}

#[test]
fn testRejectsOublietteOnOwnCreature() {
    let g = scenario(&["Swamp"; 3], &["Shivan Dragon"], &["Oubliette"], false);
    let play = |copy: &mut Game<'static>| copy.cast_from(CastFrom::Hand(0), Target::None);
    assert!(g.score_one_play(Two, play).unwrap().strategic < game_position(&g, Two).strategic);
    assert!(!g.one_play_acceptable(Two, g.player(Two).hand[0].game_id, false, play));
    assert_eq!(choose_main_cast(&g), None);
}

#[test]
fn testNormalAiAllowsExpectedCardCost() {
    let g = scenario(&["Swamp"], &[], &["Dark Ritual", "Dark Confidant"], false);
    assert_eq!(choose_main_cast(&g), Some(CastFrom::Hand(0)));
    assert!(
        g.one_play_acceptable(Two, g.player(Two).hand[0].game_id, false, |copy| copy
            .cast_from(CastFrom::Hand(0), Target::None))
    );
}

#[test]
fn testAiAvoidsLethalLandPlay() {
    let mut ai = Player::default();
    ai.life = 2;
    ai.hand.push(installed_card("Forest"));
    let mut foe = Player::default();
    foe.put_in_play(installed_card("Zo-Zu the Punisher"));
    let mut g = Game::with_starting_player([foe, ai], Two);
    g.phase = Phase::Main2;
    assert!(
        !g.one_play_acceptable(Two, g.player(Two).hand[0].game_id, false, |copy| copy
            .play_land(0))
    );
    forge_native::duel::main_phase_with_limit(&mut g, Default::default(), 12).unwrap();
    assert_eq!(g.player(Two).life, 2);
    assert_eq!(g.player(Two).hand[0].name, "Forest");
    assert!(g.player(Two).battlefield.is_empty());
}

fn evaluate_murder_into_pact(own: &str, victim: &str) -> bool {
    use forge_native::game::{Seat::One, card_identity::PlayerZone};
    let mut g = scenario(&["Swamp"; 3], &[own], &["Murder"], false);
    g.add_card_to_zone(One, PlayerZone::Battlefield, installed_card("Grave Pact"));
    g.add_card_to_zone(One, PlayerZone::Battlefield, installed_card(victim));
    let target = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    let play = |copy: &mut Game<'static>| copy.cast_from(CastFrom::Hand(0), target);
    let mut resolved = g.clone();
    play(&mut resolved).unwrap();
    resolved.resolve_stack().unwrap();
    assert_eq!(resolved.player(Two).battlefield.len(), 3);
    assert_eq!(resolved.player(One).battlefield.len(), 1);
    g.one_play_acceptable(Two, g.player(Two).hand[0].game_id, false, play)
}

#[test]
fn testScoreRejectsBadRemovalIntoGravePact() {
    assert!(!evaluate_murder_into_pact(
        "Blightsteel Colossus",
        "Serra Angel"
    ));
}

#[test]
fn testScoreAllowsGoodRemovalIntoGravePact() {
    assert!(evaluate_murder_into_pact("Runeclaw Bear", "Shivan Dragon"));
}

use forge_native::game::{FreeCastDecision, Seat::One, card_identity::PlayerZone};

fn wheel_scenario(zone: PlayerZone, tremors: bool, life: i32, opposing_life: i32) -> Game<'static> {
    let mut ai = Player::default();
    ai.life = life;
    for _ in 0..6 {
        ai.put_in_play(installed_card("Mountain"));
    }
    ai.hand.push(installed_card("Wheel of Fortune"));
    ai.library = vec![installed_card("Runeclaw Bear"); 20];
    let mut opponent = Player::default();
    opponent.library = ai.library.clone();
    opponent.life = opposing_life;
    let mut g = Game::with_starting_player([opponent, ai], Two);
    g.add_card_to_zone(One, zone, installed_card("Xyris, the Writhing Storm"));
    if tremors {
        g.add_card_to_zone(
            One,
            PlayerZone::Battlefield,
            installed_card("Impact Tremors"),
        );
    }
    g.phase = Phase::Main2;
    g
}

fn wheel_acceptable(g: &Game<'static>) -> bool {
    g.one_play_acceptable(Two, g.player(Two).hand[0].game_id, false, |copy| {
        copy.cast_from(CastFrom::Hand(0), Target::None)
    })
}

#[test]
fn testWheelIntoXyrisImpactTremorsReportsLethal() {
    let g = wheel_scenario(PlayerZone::Battlefield, true, 6, 20);
    assert!(!wheel_acceptable(&g));
    let mut copy = g.clone();
    copy.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    copy.resolve_stack().unwrap();
    assert_eq!(copy.outcome, forge_native::game::Outcome::Win(One));
}

#[test]
fn testAiAvoidsWheelGivingXyrisSevenSnakes() {
    let g = wheel_scenario(PlayerZone::Battlefield, false, 20, 20);
    assert_eq!(choose_main_cast(&g), None);
}

#[test]
fn testAiAllowsWheelIntoCommandZoneXyris() {
    let g = wheel_scenario(PlayerZone::Command, false, 20, 20);
    assert_eq!(choose_main_cast(&g), Some(CastFrom::Hand(0)));
}

#[test]
fn testAiDeclinesOptionalFreeWheelIntoXyris() {
    let g = wheel_scenario(PlayerZone::Battlefield, false, 20, 20);
    assert_eq!(
        g.free_cast_decision(Two, CastFrom::Hand(0), Target::None, false, true),
        FreeCastDecision::RejectedBySimulation
    );
    assert_eq!(
        g.free_cast_decision(Two, CastFrom::Hand(0), Target::None, true, true),
        FreeCastDecision::WillPlay
    );
}

#[test]
fn testOnePlaySafetyOnlyChecksResolvingStack() {
    let mut g = wheel_scenario(PlayerZone::Battlefield, false, 20, 20);
    g.add_card_to_zone(One, PlayerZone::Hand, installed_card("Runeclaw Bear"));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    let check = |resolving| {
        g.one_play_acceptable(Two, g.player(Two).hand[0].game_id, resolving, |copy| {
            copy.cast_without_paying(Two, 0, Target::None)
        })
    };
    assert!(check(false));
    assert!(!check(true));
    assert_eq!(g.stack_size(), 1);
}

#[test]
fn testOnePlaySafetyRewardsWheelWhenXyrisTokensAreLethalToOpponent() {
    let mut g = wheel_scenario(PlayerZone::Battlefield, false, 20, 6);
    g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Suture Priest"),
    );
    assert!(wheel_acceptable(&g));
    let mut copy = g.clone();
    copy.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    copy.resolve_stack().unwrap();
    assert_eq!(copy.outcome, forge_native::game::Outcome::Win(Two));
}

#[test]
fn testNormalAiTriesAnotherCandidateAfterUnsafeWheel() {
    let mut g = wheel_scenario(PlayerZone::Battlefield, false, 20, 20);
    for _ in 0..2 {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Forest"));
    }
    g.add_card_to_zone(Two, PlayerZone::Hand, installed_card("Runeclaw Bear"));
    assert_eq!(choose_main_cast(&g), Some(CastFrom::Hand(1)));
}
