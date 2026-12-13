use super::*;
use forge_native::game::{Engagement, Target};

fn outlet(marked: bool) -> Game<'static> {
    let mut p = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    p.put_in_play(installed_card("Goblin Bombardment"));
    let mut angel = installed_card("Serra Angel");
    angel.marked_for_sacrifice = marked;
    p.put_in_play(angel);
    p.battlefield[1].summoning_sick = false;
    let mut g = Game::with_starting_player(
        [
            super::FlatMonteCarloSpecialScenarioTest::scenario_player(),
            p,
        ],
        Two,
    );
    g.phase = Phase::Main1;
    g
}
#[test]
fn anOutletDoesNotEatAGoodCreature() {
    let g = outlet(false);
    assert_eq!(
        g.sacrifice_damage_problem(Two, g.player(Two).battlefield[0].id),
        Some("valuable-sacrifice")
    );
}
#[test]
fn anOutletIsOfferedWithFodder() {
    let g = outlet(true);
    assert_eq!(
        g.sacrifice_damage_problem(Two, g.player(Two).battlefield[0].id),
        None
    );
}
#[test]
fn aTrickForTwoCreaturesIsAimedAtTheTwoInTheFight() {
    let mut p = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    let mut q = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    for name in ["Grizzly Bears", "Hill Giant", "Runeclaw Bear"] {
        p.put_in_play(installed_card(name));
    }
    for _ in 0..2 {
        q.put_in_play(installed_card("Wall of Stone"));
    }
    for b in p.battlefield.iter_mut().chain(&mut q.battlefield) {
        b.summoning_sick = false;
    }
    p.hand.push(installed_card("Appeal to Eirdu"));
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Combat;
    g.combat_step = forge_native::game::CombatStep::DeclareBlockers;
    let own = &g.player(Two).battlefield;
    let fights = (0..2)
        .map(|i| Engagement {
            attacker: own[i].id,
            blockers: vec![g.player(One).battlefield[i].id],
        })
        .collect::<Vec<_>>();
    let targets = g
        .combat_pump_targets(Two, &g.player(Two).hand[0], &fights)
        .unwrap();
    assert_eq!(targets.len(), 2);
    for (i, body) in own.iter().enumerate() {
        assert_eq!(
            targets.contains(&Target::Creature {
                controller: Two,
                id: body.id
            }),
            i < 2
        );
    }
}
