use super::*;
#[test]
fn aTokenMakerSpendsSpareManaAtTheEnd() {
    let (mut game, queen) = ant_queen_board(2, &[]);
    game.phase = Phase::Main2;
    forge_native::duel::main_phase_with_limit(&mut game, Default::default(), usize::MAX).unwrap();
    let board = &game.player(Two).battlefield;
    assert!(
        board
            .iter()
            .any(|p| p.id == queen && p.card.name == "Ant Queen")
    );
    assert_eq!(
        board
            .iter()
            .filter(|p| p.card.is_token && p.card.has_type("Insect"))
            .count(),
        1
    );
    assert_eq!(
        board
            .iter()
            .filter(|p| p.tapped && p.card.has_type("Forest"))
            .count(),
        2
    );
}

fn trick_after_block(attacker: &str, blocker: &str) -> Option<forge_native::duel::PriorityPlay> {
    use forge_native::{duel::choose_priority_play, game::Attack};
    let mut p = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    let mut q = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    p.put_in_play(installed_card(attacker));
    p.put_in_play(installed_card("Forest"));
    p.hand.push(installed_card("Giant Growth"));
    q.put_in_play(installed_card(blocker));
    p.battlefield[0].summoning_sick = false;
    q.battlefield[0].summoning_sick = false;
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    choose_priority_play(
        &mut g,
        Two,
        super::FlatMonteCarloSpecialScenarioTest::rollout_policy(),
    )
}

#[test]
fn aTrickWinsABlockedFight() {
    assert!(matches!(
        trick_after_block("Grizzly Bears", "Hill Giant"),
        Some(forge_native::duel::PriorityPlay::Cast(
            forge_native::game::CastFrom::Hand(0),
            _
        ))
    ));
}

#[test]
fn aTrickIsKeptWhenTheAttackerWinsAnyway() {
    assert_eq!(trick_after_block("Craw Wurm", "Grizzly Bears"), None);
}

#[test]
fn aPingerKillsAWeakCreature() {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    use forge_native::game::Target;
    let mut p = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    let mut q = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    p.put_in_play(installed_card("Prodigal Sorcerer"));
    q.put_in_play(installed_card("Llanowar Elves"));
    let source = p.battlefield[0].id;
    let target = Target::Creature {
        controller: One,
        id: q.battlefield[0].id,
    };
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Main1;
    let choice = choose_priority_play(
        &mut g,
        Two,
        super::FlatMonteCarloSpecialScenarioTest::rollout_policy(),
    );
    assert_eq!(choice, Some(PriorityPlay::TapDamage { source, target }));
    g.activate_damage(Two, source, target).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Llanowar Elves");
}

#[test]
fn scavengeOntoACreature() {
    use forge_native::{
        duel::{PriorityPlay, choose_priority_play},
        game::{card_identity::PlayerZone, depths::PermanentRef},
    };
    let mut p = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    p.put_in_play(installed_card("Grizzly Bears"));
    let target = PermanentRef {
        controller: Two,
        id: p.battlefield[0].id,
    };
    let mut g = Game::with_starting_player(
        [
            super::FlatMonteCarloSpecialScenarioTest::scenario_player(),
            p,
        ],
        Two,
    );
    g.add_card_to_zone(Two, PlayerZone::Graveyard, installed_card("Slitherhead"));
    g.phase = Phase::Main1;
    let source = g.player(Two).graveyard[0].graveyard_id.unwrap();
    assert_eq!(
        choose_priority_play(
            &mut g,
            Two,
            super::FlatMonteCarloSpecialScenarioTest::rollout_policy()
        ),
        Some(PriorityPlay::Scavenge { source, target })
    );
}
fn dragon_scenario(blocker: Option<&str>) -> Game<'static> {
    let mut p = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    let mut q = super::FlatMonteCarloSpecialScenarioTest::scenario_player();
    for _ in 0..4 {
        p.put_in_play(installed_card("Mountain"));
    }
    p.put_in_play(installed_card("Shivan Dragon"));
    if let Some(card) = blocker {
        q.put_in_play(installed_card(card));
    }
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Main1;
    g
}

#[test]
fn firebreathingIsNotUsedInTheMainPhase() {
    let mut g = dragon_scenario(None);
    let policy = super::FlatMonteCarloSpecialScenarioTest::rollout_policy();
    assert!(!matches!(
        forge_native::duel::choose_priority_play(&mut g, Two, policy),
        Some(forge_native::duel::PriorityPlay::PumpSelf(_))
    ));
    forge_native::duel::main_phase_with_limit(&mut g, policy, usize::MAX).unwrap();
    assert_eq!(g.player(Two).battlefield[4].power_toughness(), Some((5, 5)));
}

#[test]
fn firebreathingAfterTheBlock() {
    use forge_native::game::Attack;
    let mut g = dragon_scenario(Some("Pegasus Courser"));
    g.phase = Phase::Combat;
    g.begin_attacks(&[4], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 4,
        blockers: vec![0],
    }])
    .unwrap();
    assert!(
        g.combat_self_pump_sources(
            Two,
            &[forge_native::game::Engagement {
                attacker: g.player(Two).battlefield[4].id,
                blockers: vec![g.player(One).battlefield[0].id]
            }]
        )
        .next()
        .is_some()
    );
    assert_eq!(
        forge_native::duel::choose_priority_play(
            &mut g,
            Two,
            super::FlatMonteCarloSpecialScenarioTest::rollout_policy()
        ),
        None
    );
}

fn picked_from_graveyard(lands: &[&str], source: &str, hand: &[&str]) -> bool {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    let (mut g, id) =
        super::FlatMonteCarloActivatedAbilityTest::graveyard_board(lands, source, hand, true);
    let policy = super::FlatMonteCarloSpecialScenarioTest::rollout_policy();
    choose_priority_play(&mut g, Two, policy) == Some(PriorityPlay::GraveyardAbility(id))
}
#[test]
fn unearthWhenTheManaIsSpareAndTheWayIsClear() {
    assert!(picked_from_graveyard(
        &["Swamp"; 2],
        "Dregscape Zombie",
        &[]
    ));
}
#[test]
fn unearthWaitsWhenACreatureIsToBeCast() {
    assert!(!picked_from_graveyard(
        &["Swamp"; 3],
        "Dregscape Zombie",
        &["Vampire Nighthawk"]
    ));
}
#[test]
fn embalmWithNothingElseToDo() {
    assert!(picked_from_graveyard(&["Plains"], "Sacred Cat", &[]));
}
#[test]
fn eternalizeWithFiveLands() {
    assert!(picked_from_graveyard(
        &["Plains"; 5],
        "Adorned Pouncer",
        &[]
    ));
}
