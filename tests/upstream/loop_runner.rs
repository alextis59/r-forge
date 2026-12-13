use super::{installed_card, player};
use forge_native::{
    ai_timeout::Sessions,
    duel::{AiPolicy, PriorityPlay, play_ai_phase},
    game::{
        Game, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::Targets,
    },
};
fn loop_players() -> [Player<'static>; 2] {
    let (mut ai, mut opp) = (player(), player());
    for _ in 0..20 {
        ai.library.push(installed_card("Plains"));
        opp.library.push(installed_card("Plains"));
    }
    [opp, ai]
}
fn add_mana(ai: &mut Player<'static>) {
    for land in ["Plains", "Swamp", "Island", "Mountain", "Forest"] {
        for _ in 0..5 {
            ai.put_in_play(installed_card(land));
        }
    }
}
fn mikaeus_and_triskelion() -> Game<'static> {
    let [opp, mut ai] = loop_players();
    add_mana(&mut ai);
    ai.put_in_play(installed_card("Mikaeus, the Unhallowed"));
    // The Forge test fixture inserts cards directly into play and sets their counters.
    ai.put_in_play(installed_card("Triskelion"));
    ai.battlefield.last_mut().unwrap().plus_one_counters = 3;
    let mut g = Game::with_starting_player([opp, ai], Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g
}
#[test]
fn theTriskelionIsPingedAtTheOpponent() {
    let g = mikaeus_and_triskelion();
    let host = g.player(Two).battlefield.last().unwrap();
    assert!(host.keywords().undying);
    assert_eq!(
        g.undying_counter_damage(Two),
        Some((host.id, Target::Player(One)))
    );
}
#[test]
fn mikaeusAndTheTriskelionKillTheOpponentInATurn() {
    let mut g = mikaeus_and_triskelion();
    run_turn(&mut g);
    assert!(g.outcome == Outcome::Win(Two) || g.player(One).life <= 0);
}
fn run_turn(g: &mut Game) {
    g.check_state_effects();
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    let sessions = Sessions::default();
    for _ in 0..2000 {
        if g.outcome != Outcome::InProgress || g.active != Two || g.phase == Phase::End {
            break;
        }
        play_ai_phase(g, &sessions, &[policy; 2], 42).unwrap();
    }
}
fn heliod_and_ballista(counters: u16, active: Seat) -> Game<'static> {
    let [opp, mut ai] = loop_players();
    add_mana(&mut ai);
    ai.put_in_play(installed_card("Heliod, Sun-Crowned"));
    ai.put_in_play(installed_card("Walking Ballista"));
    ai.battlefield.last_mut().unwrap().plus_one_counters = counters;
    let mut g = Game::before_first_upkeep([opp, ai], active);
    g.phase = Phase::Main1;
    g
}
#[test]
fn heliodGivesTheBallistaLifelinkFirst() {
    let mut g = heliod_and_ballista(2, Two);
    let Some(PriorityPlay::BoardAbility(p)) = g.heliod_ballista_play(Two) else {
        panic!("expected Heliod to grant lifelink");
    };
    let board = &g.player(Two).battlefield;
    let host = board.iter().find(|b| b.id == p.source.id).unwrap();
    assert_eq!(host.card.name, "Heliod, Sun-Crowned");
    assert!(
        matches!(p.targets,Targets::One(r) if r.controller == Two && r.id==board.last().unwrap().id)
    );
    g.activate_board_ability(p).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(Two)
            .battlefield
            .last()
            .unwrap()
            .lifelink_instances(),
        1
    );
}
#[test]
fn aLoneCounterIsGrownBeforeTheLoopStarts() {
    let mut g = heliod_and_ballista(1, Two);
    let Some(PriorityPlay::BoardAbility(p)) = g.heliod_ballista_play(Two) else {
        panic!("expected Ballista to add a counter");
    };
    let ballista = g.player(Two).battlefield.last().unwrap();
    assert_eq!(p.source.id, ballista.id);
    assert_eq!(p.targets, Targets::All);
    g.activate_board_ability(p).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(Two).battlefield.last().unwrap().plus_one_counters,
        2
    );
}
#[test]
fn theLoopWaitsForTheCounters() {
    let g = heliod_and_ballista(0, Two);
    let body = g.player(Two).battlefield.last().unwrap();
    assert_eq!(
        (body.card.name, body.plus_one_counters),
        ("Walking Ballista", 0)
    );
    assert!(g.heliod_ballista_play(Two).is_none());
}
#[test]
fn aLoopOfAnotherTurnIsNotRun() {
    let g = heliod_and_ballista(2, One);
    assert!(g.heliod_ballista_play(Two).is_none());
}
#[test]
fn heliodAndTheBallistaKillTheOpponentInATurn() {
    let mut g = heliod_and_ballista(2, Two);
    run_turn(&mut g);
    assert!(g.outcome == Outcome::Win(Two) || g.player(One).life <= 0);
}
#[test]
fn aBallistaIsNotCastForAnXOfNothing() {
    let [opp, mut ai] = loop_players();
    ai.put_in_play(installed_card("Plains"));
    ai.put_in_play(installed_card("Heliod, Sun-Crowned"));
    ai.hand.push(installed_card("Walking Ballista"));
    let mut g = Game::with_starting_player([opp, ai], Two);
    g.phase = Phase::Main1;
    run_turn(&mut g);
    assert!(
        g.player(Two)
            .hand
            .iter()
            .any(|c| c.name == "Walking Ballista")
    );
}
fn freed_and_tender(outlet: bool) -> Game<'static> {
    let [opp, mut ai] = loop_players();
    add_mana(&mut ai);
    ai.put_in_play(installed_card("Bloom Tender"));
    ai.battlefield.last_mut().unwrap().summoning_sick = false;
    if outlet {
        ai.hand.push(installed_card("Walking Ballista"));
    }
    let mut g = Game::before_first_upkeep([opp, ai], Two);
    g.phase = Phase::Main1;
    g.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        installed_card("Freed from the Real"),
    );
    g
}
#[test]
fn theBloomTenderIsTappedForManaFirst() {
    let g = freed_and_tender(true);
    let Some(PriorityPlay::ManaLoop(forge_native::game::mana_loops::Play::Produce {
        source, ..
    })) = g.freed_tender_play(Two)
    else {
        panic!("expected the Tender's mana ability");
    };
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .unwrap()
            .card
            .name,
        "Bloom Tender"
    );
}
#[test]
fn withoutAnOutletTheManaLoopIsNotRun() {
    let g = freed_and_tender(false);
    assert!(g.freed_tender_play(Two).is_none());
}
#[test]
fn freedAndTheBloomTenderKillTheOpponentWithABallista() {
    let mut g = freed_and_tender(true);
    run_turn(&mut g);
    assert!(g.outcome == Outcome::Win(Two) || g.player(One).life <= 0);
}
fn islands_and_tide_pieces(n: usize, combo: bool) -> Game<'static> {
    let [opp, mut ai] = loop_players();
    for _ in 0..n {
        ai.put_in_play(installed_card("Island"));
    }
    ai.hand.push(installed_card("High Tide"));
    if combo {
        for name in ["Palinchron", "Stroke of Genius"] {
            ai.hand.push(installed_card(name));
        }
    }
    let mut g = Game::before_first_upkeep([opp, ai], Two);
    g.phase = Phase::Main1;
    g
}
#[test]
fn highTideIsCastOnceTheIslandsAreThere() {
    let g = islands_and_tide_pieces(8, true);
    let tide = forge_native::game::CastFrom::Hand(0);
    assert_eq!(
        g.high_tide_play(Two),
        Some(PriorityPlay::Cast(tide, Target::None))
    );
    assert!(!g.holds_high_tide_piece(Two, tide));
}
#[test]
fn highTideAndStrokeAreHeldWithoutTheIslands() {
    let g = islands_and_tide_pieces(3, true);
    assert!(g.high_tide_play(Two).is_none());
    for i in [0, 2] {
        assert!(g.holds_high_tide_piece(Two, forge_native::game::CastFrom::Hand(i)));
    }
}
#[test]
fn highTideAloneIsNotHeld() {
    let g = islands_and_tide_pieces(3, false);
    assert!(!g.holds_high_tide_piece(Two, forge_native::game::CastFrom::Hand(0)));
}
#[test]
fn highTideAndPalinchronDrawTheOpponentsLibrary() {
    let mut g = islands_and_tide_pieces(10, true);
    run_turn(&mut g);
    assert_eq!(g.player(One).library.len(), 0);
}
