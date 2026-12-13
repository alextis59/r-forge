use super::*;
use forge_native::{
    ai_timeout::with_deadline,
    deck_ai::AiMode,
    duel::{SpellSearchReason, search_main_cast},
    game::{Controller, SimulationKind},
};
use std::time::{Duration, Instant};

fn game(other: Controller, mode: AiMode) -> Game<'static> {
    let mut opponent = player();
    opponent.controller = other;
    opponent.ai_mode = mode;
    let mut g = Game::with_starting_player([opponent, player()], Two);
    g.phase = Phase::Main1;
    g
}

fn searching(g: &Game) -> usize {
    [One, Two]
        .into_iter()
        .map(|s| g.player(s))
        .filter(|p| p.controller == Controller::Ai && p.ai_mode != AiMode::Heuristic)
        .count()
}
#[test]
fn aPlainCopyGivesTheHumansStandInTheFullSimulation() {
    let copy =
        game(Controller::Human, AiMode::Heuristic).simulation_copy(SimulationKind::Standard, false);
    assert_eq!(searching(&copy), 1);
    assert_eq!(copy.player(One).ai_mode, AiMode::FullSimulation);
}
#[test]
fn aRolloutSimulatorPlaysEverySideByTheHeuristics() {
    let g = game(Controller::Human, AiMode::Heuristic);
    for stack in [false, true] {
        let copy = g.simulation_copy(SimulationKind::Rollout, stack);
        assert_eq!(searching(&copy), 0);
        assert_eq!(copy.player(One).controller, Controller::Ai);
    }
}
#[test]
fn anAiOpponentWithSimulationOnIsAlsoPlayedByTheHeuristics() {
    let g = game(Controller::Ai, AiMode::FullSimulation);
    assert_eq!(searching(&g), 1);
    assert_eq!(
        searching(&g.simulation_copy(SimulationKind::Rollout, false)),
        0
    );
}
#[test]
fn theRealGameIsLeftAlone() {
    let g = game(Controller::Ai, AiMode::FullSimulation);
    let _copy = g.simulation_copy(SimulationKind::Rollout, false);
    assert_eq!(searching(&g), 1);
}
#[test]
fn aRolloutsStackResolutionStopsAtTheDecisionsDeadline() {
    let mut copy =
        game(Controller::Human, AiMode::Heuristic).simulation_copy(SimulationKind::Rollout, false);
    let result = with_deadline(Instant::now() - Duration::from_nanos(1), false, || {
        copy.resolve_simulation_stack()
    });
    assert_eq!(result, Err("AI deadline expired"));
}
#[test]
fn stackResolutionIsNotCutShortWithoutADeadline() {
    let mut copy =
        game(Controller::Human, AiMode::Heuristic).simulation_copy(SimulationKind::Rollout, false);
    copy.resolve_simulation_stack().unwrap();
}
#[test]
fn aDecisionAgainstAHumanEndsInTimeAndIsNotGivenUp() {
    use forge_native::game::card_identity::PlayerZone::*;
    let mut g = game(Controller::Human, AiMode::Heuristic);
    for (s, zone, name, n) in [
        (Two, Library, "Grizzly Bears", 12),
        (One, Library, "Grizzly Bears", 12),
        (Two, Battlefield, "Forest", 5),
        (One, Battlefield, "Mountain", 4),
        (Two, Hand, "Grizzly Bears", 3),
        (Two, Hand, "Runeclaw Bear", 3),
        (One, Battlefield, "Grizzly Bears", 3),
        (Two, Hand, "Giant Growth", 1),
    ] {
        for _ in 0..n {
            g.add_card_to_zone(s, zone, installed_card(name));
        }
    }
    assert!(!g.actionable_hand(Two, Duration::from_secs(5)).is_empty());
    let config = forge_native::ai_profile::Profile::default()
        .search_config()
        .maximized();
    let start = Instant::now();
    let result = with_deadline(start + Duration::from_secs(5), false, || {
        search_main_cast(&g, &config, 42)
    })
    .unwrap();
    assert!(start.elapsed().as_secs() <= 10);
    assert!(result.samples > 0);
    assert_ne!(result.reason, SpellSearchReason::NoTime);
}
