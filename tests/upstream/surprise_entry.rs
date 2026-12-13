use super::{installed_card, player};
use forge_native::game::{
    EntryWindow, Game, Phase,
    Seat::{One, Two},
};

fn board(
    sources: &[&str],
    hand: &[&str],
    attacker: Option<&str>,
    own: bool,
    phase: Phase,
) -> Game<'static> {
    let mut ai = player();
    let mut opp = player();
    for name in sources {
        ai.put_in_play(installed_card(name));
    }
    for name in hand {
        ai.hand.push(installed_card(name));
    }
    if let Some(name) = attacker {
        opp.put_in_play(installed_card(name));
    }
    let mut g = Game::with_starting_player([opp, ai], if own { Two } else { One });
    g.phase = phase;
    g
}
fn offered(g: &Game, source: usize, attacks: &[usize]) -> bool {
    g.entry_offered(Two, g.player(Two).battlefield[source].id, attacks)
}
#[test]
fn theAbilitiesThatPutACreatureOntoTheBattlefieldAreRecognized() {
    let g = board(
        &[
            "Quicksilver Amulet",
            "Elvish Piper",
            "Sneak Attack",
            "Prodigal Sorcerer",
        ],
        &[],
        None,
        true,
        Phase::Main1,
    );
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .map(|b| b.card.hand_entry.is_some())
            .collect::<Vec<_>>(),
        [true, true, true, false]
    );
}
#[test]
fn sneakAttackGivesHaste() {
    let g = board(
        &["Sneak Attack", "Quicksilver Amulet"],
        &["Grizzly Bears"],
        None,
        true,
        Phase::Main1,
    );
    let p = g.player(Two);
    assert!(
        p.battlefield[0]
            .card
            .hand_entry
            .unwrap()
            .haste_on_entry(&p.hand[0])
    );
    assert!(
        !p.battlefield[1]
            .card
            .hand_entry
            .unwrap()
            .haste_on_entry(&p.hand[0])
    );
}
#[test]
fn theEndStepOfTheOpponentIsAlwaysAMoment() {
    let g = board(
        &["Quicksilver Amulet"],
        &["Grizzly Bears"],
        None,
        false,
        Phase::End,
    );
    assert_eq!(g.entry_window(Two, &[]), EntryWindow::OpponentEndStep);
    assert!(offered(&g, 0, &[]));
}
#[test]
fn nothingIsOfferedWithoutACreatureInHand() {
    let g = board(
        &["Quicksilver Amulet"],
        &["Lightning Bolt"],
        None,
        false,
        Phase::End,
    );
    assert!(!offered(&g, 0, &[]));
}
#[test]
fn inTheMainPhaseAnAmuletWaitsForTheOpponentsTurn() {
    let g = board(
        &["Quicksilver Amulet"],
        &["Grizzly Bears"],
        None,
        true,
        Phase::Main2,
    );
    assert!(!offered(&g, 0, &[]));
}
#[test]
fn beforeOwnCombatOnlyForACreatureThatAttacksAtOnce() {
    let g = board(
        &["Quicksilver Amulet", "Sneak Attack"],
        &["Grizzly Bears"],
        None,
        true,
        Phase::Main1,
    );
    assert!(!offered(&g, 0, &[]));
    assert!(offered(&g, 1, &[]));
}
#[test]
fn afterTheAttackersAreDeclaredACreatureThatCanBlockIsAMoment() {
    let g = board(
        &["Elvish Piper"],
        &["Grizzly Bears"],
        Some("Hill Giant"),
        false,
        Phase::Combat,
    );
    assert_eq!(
        g.entry_window(Two, &[0]),
        EntryWindow::OpponentAttacks { all_flying: false }
    );
    assert!(offered(&g, 0, &[0]));
}
#[test]
fn aCreatureThatCannotBlockAFlyerIsNotAMoment() {
    for (hand, can_block) in [
        (vec!["Grizzly Bears"], false),
        (vec!["Grizzly Bears", "Pegasus Courser"], true),
    ] {
        let g = board(
            &["Elvish Piper"],
            &hand,
            Some("Serra Angel"),
            false,
            Phase::Combat,
        );
        assert_eq!(offered(&g, 0, &[0]), can_block);
    }
}
#[test]
fn noAttackNoMoment() {
    let g = board(&[], &["Grizzly Bears"], None, false, Phase::Combat);
    assert_eq!(g.entry_window(Two, &[]), EntryWindow::None);
}
