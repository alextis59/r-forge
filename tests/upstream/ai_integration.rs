use super::{installed_card, player};
use forge_native::{
    ai_timeout::Sessions,
    duel::{AiPolicy, play_ai_phase},
    game::{
        Game, Outcome, Phase,
        Seat::{One, Two},
    },
};

fn position(
    attackers: &[&str],
    hand: &[&str],
    blockers: &[&str],
    libraries: bool,
    life: i32,
) -> Game<'static> {
    let mut active = player();
    for name in attackers {
        active.put_in_play(installed_card(name));
    }
    active.hand = hand.iter().map(|s| installed_card(s)).collect();
    let mut defending = player();
    defending.life = life;
    for name in blockers {
        defending.put_in_play(installed_card(name));
    }
    if libraries {
        active.library = vec![installed_card("Stone Golem"); 60];
        defending.library = vec![installed_card("Island"); 60];
    }
    let mut g = Game::with_starting_player([defending, active], Two);
    g.phase = Phase::Main1;
    g
}
fn until(g: &mut Game, stop: impl Fn(&Game) -> bool) {
    let sessions = Sessions::default();
    while g.outcome == Outcome::InProgress && !stop(g) {
        play_ai_phase(g, &sessions, &[AiPolicy::default(); 2], 42).unwrap();
    }
}
#[test]
fn testSwingForLethal() {
    let mut g = position(
        &["Nest Robber", "Nest Robber"],
        &[],
        &["Runeclaw Bear"],
        false,
        2,
    );
    until(&mut g, |g| g.phase == Phase::End);
    assert_eq!(g.outcome, Outcome::Win(Two));
}
#[test]
fn testSuspendAI() {
    let mut g = position(&["Mountain"], &["Rift Bolt"], &[], true, 20);
    let turn = g.turn;
    until(&mut g, |g| g.turn == turn + 3);
    assert_eq!(g.player(One).life, 17);
}
#[test]
fn testAttackTriggers() {
    let mut g = position(&["Hellrider", "Raging Goblin"], &[], &[], true, 20);
    until(&mut g, |g| g.active != Two);
    assert_eq!(g.player(One).life, 14);
}
#[test]
fn testDoesNotCastRepopulateWhenNoCreaturesInOpponentGraveyard() {
    use forge_native::mana::Color;
    let mut p = player();
    p.hand.push(installed_card("Repopulate"));
    p.mana_pool = vec![1 << Color::Colorless as u8, 1 << Color::Green as u8];
    let mut opponent = player();
    opponent.graveyard.push(installed_card("Swamp"));
    let mut g = Game::with_starting_player([opponent, p], Two);
    g.phase = Phase::Main1;
    let card = g.player(Two).hand[0].game_id;
    assert_eq!(g.player(Two).mana_pool.len(), 2);
    assert!(
        !g.player(One)
            .graveyard
            .iter()
            .any(|c| c.has_type("Creature"))
    );
    until(&mut g, |g| g.phase == Phase::End);
    assert!(g.player(Two).hand.iter().any(|c| c.game_id == card));
}

#[test]
fn testCrushContrabandChoosesBothModes() {
    let mut g = position(
        &[],
        &["Crush Contraband"],
        &["Sol Ring", "Honor of the Pure"],
        false,
        20,
    );
    g.phase = Phase::Main2;
    let choices = g
        .choose_hand_modes(Two, 0)
        .expect("AI should choose to play Crush Contraband");
    assert_eq!(choices.len(), 2);
}

fn chosen_modes(spell: &str, lands: &[&str]) -> usize {
    let g = position(
        lands,
        &[spell],
        &["Sol Ring", "Honor of the Pure"],
        false,
        20,
    );
    g.choose_hand_modes(Two, 0)
        .expect("AI should choose to play the modal spell")
        .len()
}
#[test]
fn testEscalateDoesNotChooseUnaffordableExtraMode() {
    assert_eq!(
        chosen_modes("Collective Resistance", &["Forest", "Wastes"]),
        1
    );
}
#[test]
fn testEscalateChoosesAffordableExtraMode() {
    assert_eq!(chosen_modes("Collective Resistance", &["Forest"; 3]), 2);
}
#[test]
fn testSpreeDoesNotChooseUnaffordableExtraMode() {
    assert_eq!(chosen_modes("Requisition Raid", &["Plains", "Wastes"]), 1);
}
#[test]
fn testSpreeChoosesAffordableExtraMode() {
    assert_eq!(
        chosen_modes("Requisition Raid", &["Plains", "Wastes", "Wastes"]),
        2
    );
}

#[test]
fn testEntwineChoosesCostWhenAllModesAreUseful() {
    let mut p = player();
    for _ in 0..6 {
        p.put_in_play(installed_card("Forest"));
    }
    p.library = vec![installed_card("Plains"), installed_card("Forest")];
    p.hand.push(installed_card("Journey of Discovery"));
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main1;
    let choices = g
        .choose_hand_modes(Two, 0)
        .expect("AI should play Journey of Discovery");
    assert_eq!(choices.iter().map(|c| c.index).collect::<Vec<_>>(), [0, 1]);
}
