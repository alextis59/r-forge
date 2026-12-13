use super::*;
use forge_native::game::Seat;
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::{CombatStep, depths::PermanentRef},
};

fn timed_board(
    host: &str,
    lands: usize,
    attackers: &[&str],
    sick: bool,
    tapped: bool,
    active: Seat,
    library: bool,
) -> (Game<'static>, PermanentRef) {
    let mut p = player();
    let mut q = player();
    if library {
        p.library = vec![installed_card("Runeclaw Bear"); 20];
        q.library = p.library.clone();
    }
    for _ in 0..lands {
        p.put_in_play(installed_card("Island"));
    }
    p.put_in_play(installed_card(host));
    let host = p.battlefield.last_mut().unwrap();
    host.summoning_sick = sick;
    host.tapped = tapped;
    let source = PermanentRef {
        controller: Two,
        id: host.id,
    };
    for name in attackers {
        q.put_in_play(installed_card(name));
        q.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    (Game::with_starting_player([q, p], active), source)
}
fn vault(active: Seat) -> (Game<'static>, PermanentRef) {
    timed_board("Mutavault", 0, &[], false, false, active, false)
}
fn attack(g: &mut Game) {
    g.phase = Phase::Combat;
    let attackers = (0..g.player(g.active).battlefield.len()).collect::<Vec<_>>();
    g.begin_attacks(&attackers, |_| true).unwrap();
}
fn wasted(g: &Game, source: PermanentRef) -> bool {
    match g.animation_problem(Two, source) {
        Some("manland-wasted") => true,
        None => false,
        reason => panic!("unexpected timing verdict {reason:?}"),
    }
}

#[test]
fn theOpponentsPermanentsAreNotTheGuardsBusiness() {
    let (mut g, source) = timed_board("Mutavault", 0, &[], true, false, One, false);
    g.phase = Phase::Main2;
    assert_eq!(g.animation_problem(One, source), None);
}
#[test]
fn manlandIsAnimatedBeforeAttackersAreDeclared() {
    let (mut g, source) = vault(Two);
    for phase in [Phase::Main1, Phase::Combat] {
        g.phase = phase;
        g.combat_step = CombatStep::Begin;
        assert!(!wasted(&g, source));
    }
}
#[test]
fn manlandIsNotAnimatedAfterTheAttackIsOver() {
    let (mut g, source) = vault(Two);
    g.phase = Phase::Combat;
    for step in [
        CombatStep::DeclareAttackers,
        CombatStep::DeclareBlockers,
        CombatStep::Damage,
    ] {
        g.combat_step = step;
        assert!(wasted(&g, source));
    }
    for phase in [Phase::CombatEnd, Phase::Main2, Phase::End] {
        g.phase = phase;
        assert!(wasted(&g, source));
    }
}
#[test]
fn manlandIsNotAnimatedInTheUpkeepOrDrawStep() {
    let (mut g, source) = vault(Two);
    for phase in [Phase::Upkeep, Phase::Draw] {
        g.phase = phase;
        assert!(wasted(&g, source));
    }
}
#[test]
fn manlandThatCannotAttackIsNotAnimated() {
    for (sick, tapped) in [(true, false), (false, true)] {
        let (mut g, source) = timed_board("Mutavault", 0, &[], sick, tapped, Two, false);
        g.phase = Phase::Main1;
        assert!(wasted(&g, source));
    }
}
#[test]
fn manlandThatIsAlreadyACreatureIsNotAnimatedAgain() {
    let (mut g, source) = vault(Two);
    g.phase = Phase::Main1;
    g.activate_animation(source).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(Two).battlefield[0].card.has_type("Creature"));
    assert!(wasted(&g, source));
}
#[test]
fn manlandWithExtrasIsTreatedTheSame() {
    let (mut g, source) = timed_board("Stirring Wildwood", 0, &[], false, false, Two, false);
    g.phase = Phase::Main1;
    assert!(!wasted(&g, source));
    g.phase = Phase::Main2;
    assert!(wasted(&g, source));
}
#[test]
fn manlandBlocksAGroundAttacker() {
    for tapped in [false, true] {
        let (mut g, source) = timed_board(
            "Mutavault",
            0,
            &["Grizzly Bears"],
            false,
            tapped,
            One,
            false,
        );
        attack(&mut g);
        assert_eq!(wasted(&g, source), tapped);
    }
}
#[test]
fn manlandCannotBlockAFlyer() {
    let (mut g, source) = timed_board("Mutavault", 0, &["Air Elemental"], false, false, One, false);
    attack(&mut g);
    assert!(wasted(&g, source));
}
#[test]
fn manlandBlocksWhenOneOfSeveralAttackersCanBeBlocked() {
    let (mut g, source) = timed_board(
        "Mutavault",
        0,
        &["Air Elemental", "Grizzly Bears"],
        false,
        false,
        One,
        false,
    );
    attack(&mut g);
    assert!(!wasted(&g, source));
}
#[test]
fn manlandIsNotAnimatedOnTheOpponentsTurnOutsideTheAttack() {
    let (mut g, source) = timed_board("Mutavault", 0, &["Grizzly Bears"], false, false, One, false);
    for phase in [
        Phase::Upkeep,
        Phase::Draw,
        Phase::Main1,
        Phase::Combat,
        Phase::Main2,
        Phase::End,
    ] {
        g.phase = phase;
        assert!(wasted(&g, source));
    }
}
#[test]
fn manlandIsNotAnimatedAfterBlockersAreDeclared() {
    let (mut g, source) = timed_board("Mutavault", 0, &["Grizzly Bears"], false, false, One, false);
    attack(&mut g);
    g.combat_step = CombatStep::DeclareBlockers;
    assert!(wasted(&g, source));
}
#[test]
fn manlandAtDeclareAttackersWithoutACombatIsNotAnimated() {
    let (mut g, source) = vault(One);
    g.phase = Phase::Combat;
    g.combat_step = CombatStep::DeclareAttackers;
    assert!(wasted(&g, source));
}
fn next_play(g: &mut Game, source: PermanentRef) -> bool {
    let policy = AiPolicy {
        full_simulation: true,
        decision_time: std::time::Duration::from_secs(10),
        ..Default::default()
    };
    matches!(choose_priority_play(g,Two,policy),Some(PriorityPlay::Animate(s)) if s==source)
}
#[test]
fn flatMcDoesNotAnimateAManlandAfterCombat() {
    let (mut g, source) = timed_board("Mutavault", 3, &["Hill Giant"], false, false, Two, true);
    g.phase = Phase::Main2;
    assert!(!next_play(&mut g, source));
}
#[test]
fn flatMcDoesNotAnimateAManlandThatCannotAttack() {
    let (mut g, source) = timed_board("Mutavault", 3, &[], true, false, Two, true);
    g.phase = Phase::Main1;
    assert!(!next_play(&mut g, source));
}
#[test]
fn flatMcDoesNotAnimateAManlandAtTheOpponentsEndStep() {
    let (mut g, source) = timed_board("Mutavault", 3, &["Hill Giant"], false, false, One, true);
    g.phase = Phase::End;
    assert!(!next_play(&mut g, source));
}
#[test]
fn flatMcDoesNotAnimateAManlandToBlockAFlyer() {
    let (mut g, source) = timed_board("Mutavault", 3, &["Air Elemental"], false, false, One, true);
    attack(&mut g);
    assert!(!next_play(&mut g, source));
}

use forge_native::game::tap_creatures::{Activation, Kind};
const COPTER: &str = "Smuggler's Copter";
const MOUNT: &str = "Bridled Bighorn";
const SHIP: &str = "Wurmwall Sweeper";

#[test]
fn onlyTheTimedAbilitiesAreRecognised() {
    use forge_native::game::animation::TimedKind;
    for (name, prefix, kind) in [
        ("Mutavault", "A:AB$ Animate", TimedKind::Animation),
        (COPTER, "K:Crew:", TimedKind::Tap(Kind::Crew)),
        (MOUNT, "K:Saddle:", TimedKind::Tap(Kind::Saddle)),
        (SHIP, "K:Station:", TimedKind::Tap(Kind::Station)),
    ] {
        let c = installed_card(name);
        assert_eq!(
            c.timed_kind(c.script.lines().find(|s| s.starts_with(prefix)).unwrap()),
            Some(kind)
        );
    }
    for (name, prefix) in [
        ("Shivan Dragon", "A:"),
        ("Mutavault", "A:AB$ Mana"),
        ("Lightning Bolt", "A:"),
    ] {
        let c = installed_card(name);
        let rules: Vec<_> = c.script.lines().filter(|s| s.starts_with(prefix)).collect();
        assert!(!rules.is_empty());
        for raw in rules {
            assert_eq!(c.timed_kind(raw), None);
        }
    }
}
struct Board<'a> {
    host: &'a str,
    own: &'a [&'a str],
    opposing: &'a [&'a str],
    sick: bool,
    tapped: bool,
    saddled: bool,
    charge: u16,
    tap_positive_power_helpers: bool,
    ai_game: bool,
}
impl<'a> Board<'a> {
    fn new(host: &'a str, own: &'a [&'a str]) -> Self {
        Self {
            host,
            own,
            opposing: &[],
            sick: false,
            tapped: false,
            saddled: false,
            charge: 0,
            tap_positive_power_helpers: false,
            ai_game: false,
        }
    }
    fn game(&self, active: Seat) -> (Game<'static>, PermanentRef) {
        let mut p = player();
        let mut q = player();
        if self.ai_game {
            p.library = vec![installed_card("Runeclaw Bear"); 20];
            q.library = p.library.clone();
            for _ in 0..3 {
                p.put_in_play(installed_card("Island"));
            }
        }
        p.put_in_play(installed_card(self.host));
        let b = p.battlefield.last_mut().unwrap();
        b.summoning_sick = self.sick;
        b.tapped = self.tapped;
        b.saddled = self.saddled;
        b.charge_counters = self.charge;
        let source = PermanentRef {
            controller: Two,
            id: b.id,
        };
        for name in self.own {
            p.put_in_play(installed_card(name));
            let helper = p.battlefield.last_mut().unwrap();
            helper.tapped = self.tap_positive_power_helpers
                && helper.power_toughness().is_some_and(|(power, _)| power > 0);
        }
        for name in self.opposing {
            q.put_in_play(installed_card(name));
        }
        (Game::with_starting_player([q, p], active), source)
    }
}
fn no_play(board: Board, active: Seat, phase: Phase) {
    let (mut g, source) = board.game(active);
    g.phase = phase;
    let policy = AiPolicy {
        full_simulation: true,
        decision_time: std::time::Duration::from_secs(10),
        ..Default::default()
    };
    assert!(
        !matches!(choose_priority_play(&mut g,Two,policy),Some(PriorityPlay::TapCreatures(a)) if a.source==source)
    );
}
#[test]
fn vehicleIsCrewedBeforeTheAttack() {
    let (mut g, s) = Board::new(COPTER, &["Grizzly Bears"]).game(Two);
    for phase in [Phase::Main1, Phase::Combat] {
        g.phase = phase;
        assert_eq!(g.tap_creatures_problem(Two, s), None);
    }
}
#[test]
fn vehicleIsNotCrewedAfterTheAttackOrTooEarly() {
    let (mut g, s) = Board::new(COPTER, &["Grizzly Bears"]).game(Two);
    for phase in [
        Phase::Upkeep,
        Phase::Draw,
        Phase::Combat,
        Phase::CombatEnd,
        Phase::Main2,
        Phase::End,
    ] {
        g.phase = phase;
        g.combat_step = CombatStep::DeclareAttackers;
        assert_eq!(g.tap_creatures_problem(Two, s), Some("crew-wasted"));
    }
}
#[test]
fn vehicleThatCannotAttackIsNotCrewed() {
    for (sick, tapped) in [(true, false), (false, true)] {
        let (mut g, s) = Board {
            sick,
            tapped,
            ..Board::new(COPTER, &["Grizzly Bears"])
        }
        .game(Two);
        g.phase = Phase::Main1;
        assert_eq!(g.tap_creatures_problem(Two, s), Some("crew-wasted"));
    }
}
#[test]
fn vehicleThatIsAlreadyCrewedIsNotCrewedAgain() {
    let (mut g, s) = Board::new(COPTER, &["Grizzly Bears"]).game(Two);
    g.phase = Phase::Main1;
    g.activate_tapping_creatures(&Activation {
        source: s,
        creatures: vec![g.player(Two).battlefield[1].id],
    })
    .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(Two).battlefield[0].card.has_type("Creature"));
    assert_eq!(g.tap_creatures_problem(Two, s), Some("crew-wasted"));
}
#[test]
fn vehicleBlocksOnlyWhenTheOpponentAttacksAndItCanBlock() {
    for tapped in [false, true] {
        let (mut g, s) = Board {
            tapped,
            opposing: &["Air Elemental"],
            ..Board::new(COPTER, &["Grizzly Bears"])
        }
        .game(One);
        attack(&mut g);
        assert_eq!(
            g.tap_creatures_problem(Two, s),
            tapped.then_some("crew-wasted")
        );
    }
}
#[test]
fn vehicleIsNotCrewedOnTheOpponentsTurnWithoutAnAttack() {
    let (mut g, s) = Board {
        opposing: &["Grizzly Bears"],
        ..Board::new(COPTER, &["Grizzly Bears"])
    }
    .game(One);
    for phase in [
        Phase::Upkeep,
        Phase::Draw,
        Phase::Main1,
        Phase::Combat,
        Phase::Main2,
        Phase::End,
    ] {
        g.phase = phase;
        assert_eq!(g.tap_creatures_problem(Two, s), Some("crew-wasted"));
    }
}
#[test]
fn vehicleIsNotCrewedAfterBlockersAreDeclared() {
    let (mut g, s) = Board {
        opposing: &["Grizzly Bears"],
        ..Board::new(COPTER, &["Grizzly Bears"])
    }
    .game(One);
    attack(&mut g);
    g.combat_step = CombatStep::DeclareBlockers;
    assert_eq!(g.tap_creatures_problem(Two, s), Some("crew-wasted"));
}
#[test]
fn mountIsSaddledBeforeTheAttack() {
    let (mut g, s) = Board::new(MOUNT, &["Grizzly Bears"]).game(Two);
    g.phase = Phase::Main1;
    assert_eq!(g.tap_creatures_problem(Two, s), None);
}
#[test]
fn mountIsNotSaddledAtTheWrongTimeOrWithoutAReason() {
    let mut board = Board::new(MOUNT, &["Grizzly Bears"]);
    let (mut g, s) = board.game(Two);
    for (phase, step) in [
        (Phase::Combat, CombatStep::Begin),
        (Phase::Combat, CombatStep::DeclareAttackers),
        (Phase::Main2, CombatStep::Damage),
        (Phase::End, CombatStep::Damage),
    ] {
        g.phase = phase;
        g.combat_step = step;
        assert_eq!(g.tap_creatures_problem(Two, s), Some("saddle-wasted"));
    }
    let (mut g, s) = board.game(One);
    g.phase = Phase::Main1;
    assert_eq!(g.tap_creatures_problem(Two, s), Some("saddle-wasted"));
    for (sick, tapped, saddled) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        board.sick = sick;
        board.tapped = tapped;
        board.saddled = saddled;
        let (mut g, s) = board.game(Two);
        g.phase = Phase::Main1;
        assert_eq!(g.tap_creatures_problem(Two, s), Some("saddle-wasted"));
    }
}
#[test]
fn stationIsUsedAfterCombatWithACreatureToTap() {
    let (mut g, s) = Board::new(SHIP, &["Grizzly Bears"]).game(Two);
    g.phase = Phase::Main2;
    assert_eq!(g.tap_creatures_problem(Two, s), None);
}
#[test]
fn stationBeforeCombatOnlyWhenItReachesTheThreshold() {
    for helpers in [vec!["Grizzly Bears"], vec!["Grizzly Bears", "Craw Wurm"]] {
        let (mut g, s) = Board::new(SHIP, &helpers).game(Two);
        g.phase = Phase::Main1;
        assert_eq!(g.tap_creatures_problem(Two, s), Some("station-wasted"));
    }
}
#[test]
fn stationBeforeCombatWhenEveryCreatureReachesTheThreshold() {
    let (mut g, s) = Board::new(SHIP, &["Craw Wurm"]).game(Two);
    g.phase = Phase::Main1;
    assert_eq!(g.tap_creatures_problem(Two, s), None);
}
#[test]
fn stationNeedsACreatureWithPowerToTap() {
    for (helpers, tapped, allowed) in [
        (vec![], false, false),
        (vec!["Wall of Omens"], false, false),
        (vec!["Wall of Omens", "Grizzly Bears"], true, false),
        (vec!["Wall of Omens", "Grizzly Bears"], false, true),
    ] {
        let (mut g, s) = Board {
            tap_positive_power_helpers: tapped,
            ..Board::new(SHIP, &helpers)
        }
        .game(Two);
        g.phase = Phase::Main2;
        assert_eq!(
            g.tap_creatures_problem(Two, s),
            (!allowed).then_some("station-wasted")
        );
    }
}
#[test]
fn stationIsNotUsedOnceTheCardHasAllItsCounters() {
    let (mut g, s) = Board {
        charge: 4,
        ..Board::new(SHIP, &["Grizzly Bears"])
    }
    .game(Two);
    g.phase = Phase::Main2;
    assert_eq!(g.tap_creatures_problem(Two, s), Some("station-wasted"));
}
#[test]
fn stationIsASorceryOfTheAisOwnMainPhase() {
    let board = Board::new(SHIP, &["Grizzly Bears"]);
    let (mut g, s) = board.game(Two);
    for (phase, step) in [
        (Phase::Upkeep, CombatStep::Begin),
        (Phase::Combat, CombatStep::Begin),
        (Phase::Combat, CombatStep::DeclareAttackers),
        (Phase::CombatEnd, CombatStep::Damage),
        (Phase::End, CombatStep::Damage),
    ] {
        g.phase = phase;
        g.combat_step = step;
        assert_eq!(g.tap_creatures_problem(Two, s), Some("station-wasted"));
    }
    let (mut g, s) = board.game(One);
    g.phase = Phase::Main2;
    assert_eq!(g.tap_creatures_problem(Two, s), Some("station-wasted"));
}
#[test]
fn flatMcDoesNotCrewAfterCombat() {
    no_play(
        Board {
            ai_game: true,
            opposing: &["Hill Giant"],
            ..Board::new(COPTER, &["Grizzly Bears"])
        },
        Two,
        Phase::Main2,
    );
}
#[test]
fn flatMcDoesNotCrewAtTheOpponentsEndStep() {
    no_play(
        Board {
            ai_game: true,
            ..Board::new(COPTER, &["Grizzly Bears"])
        },
        One,
        Phase::End,
    );
}
#[test]
fn flatMcDoesNotCrewAVehicleThatCameThisTurn() {
    no_play(
        Board {
            ai_game: true,
            sick: true,
            ..Board::new(COPTER, &["Grizzly Bears"])
        },
        Two,
        Phase::Main1,
    );
}
#[test]
fn flatMcDoesNotStationAFullSpacecraft() {
    no_play(
        Board {
            ai_game: true,
            charge: 4,
            ..Board::new(SHIP, &["Grizzly Bears"])
        },
        Two,
        Phase::Main2,
    );
}
#[test]
fn flatMcDoesNotStationBeforeCombatForNothing() {
    no_play(
        Board {
            ai_game: true,
            ..Board::new(SHIP, &["Grizzly Bears"])
        },
        Two,
        Phase::Main1,
    );
}
