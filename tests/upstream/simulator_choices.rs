use super::*;
use forge_native::game::modal::ModeChoice;
use forge_native::game::{CastFrom, Target, card_identity::PlayerZone::Battlefield};

fn charm_game(
    spell: &str,
    lands: &[&str],
    creatures: &[&str],
    opponents: &[&str],
    library: usize,
) -> Game<'static> {
    let mut ai = player();
    for &name in lands.iter().chain(creatures) {
        ai.put_in_play(installed_card(name));
    }
    ai.hand.push(installed_card(spell));
    ai.library = vec![installed_card("Forest"); library];
    let mut enemy = player();
    for &name in opponents {
        enemy.put_in_play(installed_card(name));
    }
    let mut g = Game::with_starting_player([enemy, ai], Two);
    g.phase = Phase::Main2;
    g
}
fn mode(g: &Game, prefix: &str) -> usize {
    g.player(Two).hand[0]
        .modal
        .as_ref()
        .unwrap()
        .modes
        .iter()
        .position(|m| m.description.starts_with(prefix))
        .unwrap()
}

#[test]
fn testPreservesChosenMode() {
    let g = charm_game(
        "Abzan Charm",
        &["Plains", "Swamp", "Forest"],
        &[],
        &["Shivan Dragon"],
        2,
    );
    let draw = ModeChoice::untargeted(mode(&g, "You draw"));
    let copy = g
        .simulate_play(true, |sim| sim.cast_modal(Two, CastFrom::Hand(0), &[draw]))
        .unwrap();
    assert_eq!(copy.player(Two).hand.len(), 2);
    assert_eq!(copy.player(One).battlefield[0].card.name, "Shivan Dragon");
    assert_eq!(copy.player(Two).life, 18);
}

#[test]
fn testPreservesMultipleChosenModes() {
    let g = charm_game(
        "Cryptic Command",
        &["Island"; 4],
        &[],
        &["Runeclaw Bear"; 3],
        1,
    );
    let modes = ["Tap all", "Draw a card"].map(|prefix| ModeChoice::untargeted(mode(&g, prefix)));
    let copy = g
        .simulate_play(true, |sim| sim.cast_modal(Two, CastFrom::Hand(0), &modes))
        .unwrap();
    assert_eq!(copy.player(Two).hand.len(), 1);
    assert!(copy.player(One).battlefield.iter().all(|b| b.tapped));
}

#[test]
fn testPreservesDividedModalAllocations() {
    let g = charm_game(
        "Abzan Charm",
        &["Plains", "Swamp", "Forest"],
        &["Runeclaw Bear", "Raging Goblin"],
        &[],
        0,
    );
    let choice = ModeChoice {
        index: mode(&g, "Distribute"),
        targets: g.player(Two).battlefield[3..]
            .iter()
            .map(|b| {
                (
                    Target::Creature {
                        controller: Two,
                        id: b.id,
                    },
                    1,
                )
            })
            .collect(),
    };
    let copy = g
        .simulate_play(true, |sim| {
            sim.cast_modal(Two, CastFrom::Hand(0), &[choice])
        })
        .unwrap();
    for b in &copy.player(Two).battlefield[3..] {
        assert_eq!(b.plus_one_counters, 1);
    }
}

#[test]
fn testPreservesKickerChoice() {
    let mut ai = player();
    for _ in 0..6 {
        ai.put_in_play(installed_card("Forest"));
    }
    ai.hand.push(installed_card("Citanul Woodreaders"));
    ai.library = vec![installed_card("Forest"); 2];
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main2;
    let kicked = g
        .simulate_play(true, |copy| {
            copy.cast_kicked(Two, CastFrom::Hand(0), Target::None, 1)
        })
        .unwrap();
    assert_eq!(kicked.player(Two).hand.len(), 2);
}

#[test]
fn testPreservesMultikickerCount() {
    let mut ai = player();
    for _ in 0..6 {
        ai.put_in_play(installed_card("Forest"));
    }
    ai.hand.push(installed_card("Wolfbriar Elemental"));
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main2;
    let source = CastFrom::Hand(0);
    let kicks = g.payable_kicks(Two, source, Target::None, 0);
    assert_eq!(kicks, 2);
    g.add_card_to_zone(Two, Battlefield, installed_card("Forest"));
    let copy = g
        .simulate_play(true, |sim| {
            sim.cast_kicked(Two, source, Target::None, kicks)
        })
        .unwrap();
    assert_eq!(
        copy.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count(),
        3
    );
}

#[test]
fn testPreservesAnnouncedX() {
    let mut ai = player();
    for _ in 0..5 {
        ai.put_in_play(installed_card("Forest"));
    }
    ai.hand.push(installed_card("Hurricane"));
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main2;
    let announced = 4;
    let copy = g
        .simulate_play(true, |g| {
            g.cast_from_x(CastFrom::Hand(0), Target::None, announced)
        })
        .unwrap();
    assert_eq!(copy.player(One).life, 16);
    assert_eq!(copy.player(Two).life, 16);
}

#[test]
fn testPreservesTargetsAfterAddingKeywordCosts() {
    let mut ai = player();
    for _ in 0..6 {
        ai.put_in_play(installed_card("Mountain"));
    }
    ai.hand.push(installed_card("Pyromatics"));
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main2;
    let source = CastFrom::Hand(0);
    let target = Target::Player(One);
    let repeats = g.ai_replicates(Two, source, target, u16::MAX);
    assert_eq!(repeats, 2);
    for _ in 0..2 {
        g.add_card_to_zone(Two, Battlefield, installed_card("Mountain"));
    }
    let copy = g
        .simulate_play(true, |g| g.cast_replicated(Two, source, target, 0, repeats))
        .unwrap();
    assert_eq!(copy.player(One).life, 17);
}
