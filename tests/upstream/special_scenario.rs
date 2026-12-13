use super::*;
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::{Attack, CastFrom, Target, deferral::Deferral},
};

pub(super) fn rollout_policy() -> AiPolicy {
    AiPolicy {
        spell_search: Some(Default::default()),
        attack_search: Some(Default::default()),
        decision_time: std::time::Duration::from_secs(10),
        ..Default::default()
    }
}

pub(super) fn scenario_player() -> Player<'static> {
    let mut p = player();
    p.library = vec![installed_card("Runeclaw Bear"); 20];
    p
}

fn scenario(
    own: &[&str],
    hand: &[&str],
    their: &[&str],
    extra_library: &[&str],
    phase: Phase,
) -> Game<'static> {
    let mut p = scenario_player();
    let mut q = scenario_player();
    for name in own {
        p.put_in_play(installed_card(name));
    }
    for name in their {
        q.put_in_play(installed_card(name));
    }
    for b in p.battlefield.iter_mut().chain(&mut q.battlefield) {
        b.summoning_sick = false;
    }
    p.hand.extend(hand.iter().map(|c| installed_card(c)));
    for name in extra_library {
        p.library.insert(0, installed_card(name));
    }
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = phase;
    g
}

fn pick(g: &mut Game) -> Option<PriorityPlay> {
    choose_priority_play(g, Two, rollout_policy())
}

fn appeal_scenario(fighters: usize) {
    let blockers = vec!["Grizzly Bears"; fighters];
    let mut g = scenario(
        &[
            "Grizzly Bears",
            "Grizzly Bears",
            "Plains",
            "Plains",
            "Plains",
            "Plains",
        ],
        &["Appeal to Eirdu"],
        &blockers,
        &[],
        Phase::Combat,
    );
    let attackers: Vec<_> = (0..fighters).collect();
    g.begin_attacks(&attackers, |_| true).unwrap();
    let blocks: Vec<_> = attackers
        .iter()
        .map(|&i| Attack {
            attacker: i,
            blockers: vec![i],
        })
        .collect();
    g.declare_blocks(&blocks).unwrap();
    let Some(PriorityPlay::TargetClauses(CastFrom::Hand(0), groups)) = pick(&mut g) else {
        panic!("expected Appeal to Eirdu");
    };
    let recipients: Vec<_> = groups[0].targets.iter().map(|&(t, _)| t).collect();
    assert_eq!(recipients.len(), fighters);
    for b in &g.player(Two).battlefield[..fighters] {
        assert!(recipients.contains(&Target::Creature {
            controller: Two,
            id: b.id
        }));
    }
    g.cast_target_clauses(Two, CastFrom::Hand(0), &[&recipients])
        .unwrap();
    g.resolve_top().unwrap();
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.player(One).graveyard.len(), fighters);
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Grizzly Bears")
            .count(),
        2
    );
}
#[test]
fn aTrickForTwoCreaturesIsPlayedWhenBothFightsAreEven() {
    appeal_scenario(2);
}
#[test]
fn aTrickForTwoCreaturesWithOneInTheFightIsAimedAtThatOne() {
    appeal_scenario(1);
}

#[test]
fn anEquipDoesNotTakeTheManaOfACreatureInHand() {
    let mut g = scenario(
        &["Plains", "Plains", "Short Sword", "Savannah Lions"],
        &["Silvercoat Lion"],
        &[],
        &[],
        Phase::Main1,
    );
    assert!(!matches!(pick(&mut g), Some(PriorityPlay::Equip { .. })));
}

#[test]
fn theUpkeepIsForTheForecastAbilityAndNothingElse() {
    let mut p = scenario_player();
    let mut q = scenario_player();
    for name in ["Mountain", "Mountain", "Savannah Lions", "Savannah Lions"] {
        p.put_in_play(installed_card(name));
    }
    for lion in &mut p.battlefield[2..] {
        lion.summoning_sick = true;
    }
    q.put_in_play(installed_card("Hill Giant"));
    q.battlefield[0].summoning_sick = false;
    p.hand = vec![
        installed_card("Sky Hussar"),
        installed_card("Lightning Bolt"),
    ];
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Upkeep;
    assert!(matches!(pick(&mut g),Some(PriorityPlay::Forecast{index:0,tapped}) if tapped.len()==2));
}
#[test]
fn aForecastDoesNotTapTheCreaturesThatAttack() {
    let mut g = scenario(
        &["Savannah Lions", "Savannah Lions"],
        &["Sky Hussar"],
        &[],
        &[],
        Phase::Upkeep,
    );
    assert_eq!(pick(&mut g), None);
}
#[test]
fn aCardThatCannotBeCastIsForetold() {
    let mut g = scenario(
        &["Island"; 2],
        &["Behold the Multiverse"],
        &[],
        &[],
        Phase::Main2,
    );
    assert_eq!(pick(&mut g), Some(PriorityPlay::Defer(0)));
    assert!(matches!(
        g.player(Two).hand[0].deferral.as_deref(),
        Some(Deferral::Foretell(_))
    ));
}
#[test]
fn aCardThatCannotBeCastIsSuspended() {
    let mut g = scenario(
        &["Mountain"],
        &["Rift Bolt"],
        &["Hill Giant"],
        &[],
        Phase::Main2,
    );
    assert_eq!(pick(&mut g), Some(PriorityPlay::Suspend(0)));
    assert!(g.player(Two).hand[0].suspend.is_some());
}
#[test]
fn aForetellDoesNotTakeTheManaOfACreatureThatIsCast() {
    let mut g = scenario(
        &["Island"; 2],
        &["Behold the Multiverse", "Merfolk Looter"],
        &[],
        &[],
        Phase::Main2,
    );
    assert!(!matches!(pick(&mut g), Some(PriorityPlay::Defer(_))));
}
#[test]
fn transmuteIsNotUsedWithoutAPlanTarget() {
    let mut g = scenario(
        &["Swamp"; 3],
        &["Dimir Infiltrator"],
        &[],
        &["Grizzly Bears"; 5],
        Phase::Main1,
    );
    assert!(!matches!(
        pick(&mut g),
        Some(PriorityPlay::HandSearch { .. })
    ));
}
#[test]
fn aHandWithoutALandCyclesForOne() {
    let mut g = scenario(
        &["Swamp"; 2],
        &["Absorb Vis"],
        &[],
        &["Swamp"; 5],
        Phase::Main1,
    );
    assert_eq!(
        pick(&mut g),
        Some(PriorityPlay::HandSearch {
            index: 0,
            ability: 0
        })
    );
}
#[test]
fn aHandWithALandDoesNotCycle() {
    let mut g = scenario(
        &["Swamp"; 2],
        &["Swamp", "Absorb Vis"],
        &[],
        &["Swamp"; 5],
        Phase::Main1,
    );
    assert!(!matches!(
        pick(&mut g),
        Some(PriorityPlay::HandSearch { .. } | PriorityPlay::Cast(CastFrom::Hand(1), _))
    ));
}
#[test]
fn anXAbilityKillsTheCreatureTheManaPaysFor() {
    let mut g = scenario(
        &[
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Cinder Elemental",
        ],
        &[],
        &["Hill Giant"],
        &[],
        Phase::Main1,
    );
    let source = g.player(Two).battlefield[4].id;
    let target = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    assert_eq!(
        pick(&mut g),
        Some(PriorityPlay::DamageX {
            source,
            x: 3,
            target
        })
    );
}
#[test]
fn anXAbilityWaitsWhenTheManaIsForASpell() {
    let mut g = scenario(
        &[
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Cinder Elemental",
        ],
        &["Hill Giant"],
        &["Hill Giant"],
        &[],
        Phase::Main1,
    );
    assert!(!matches!(pick(&mut g), Some(PriorityPlay::DamageX { .. })));
}
#[test]
fn aCopyOfABounceSpellIsAimedAtAnotherCreature() {
    let mut g = scenario(
        &[],
        &["Unsummon"],
        &["Hill Giant", "Grizzly Bears"],
        &[],
        Phase::Main1,
    );
    let giant = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let bear = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    g.cast_without_paying(Two, 0, giant).unwrap();
    assert_eq!(
        g.alternative_copy_target(Two, g.top_spell_id().unwrap(), giant),
        Some(bear)
    );
}

#[test]
fn aMorphIsTurnedUpAfterTheBlockNotBefore() {
    let mut p = scenario_player();
    let mut q = scenario_player();
    for _ in 0..4 {
        p.put_in_play(installed_card("Plains"));
    }
    p.put_in_play(installed_card("Exalted Angel").face_down_morph().unwrap());
    p.battlefield[4].summoning_sick = false;
    let mut g = Game::with_starting_player([q.clone(), p.clone()], Two);
    g.phase = Phase::Main1;
    assert!(!matches!(
        pick(&mut g),
        Some(PriorityPlay::TurnFaceUp { .. })
    ));
    q.put_in_play(installed_card("Hill Giant"));
    q.battlefield[0].summoning_sick = false;
    let mut g = Game::with_starting_player([q, p], Two);
    let source = g.player(Two).battlefield[4].id;
    g.phase = Phase::Combat;
    g.begin_attacks(&[4], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 4,
        blockers: vec![0],
    }])
    .unwrap();
    assert_eq!(
        pick(&mut g),
        Some(PriorityPlay::TurnFaceUp {
            source,
            payment: forge_native::game::morph::Payment::Mana(0)
        })
    );
    g.turn_face_up(Two, source, None).unwrap();
    assert_eq!(g.stack_size(), 0);
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.player(Two).life, 24);
    assert_eq!(g.player(One).graveyard[0].name, "Hill Giant");
}

#[test]
fn anOutletDoesNotEatTheOnlyGoodCreature() {
    let mut g = scenario(
        &["Goblin Bombardment", "Serra Angel"],
        &[],
        &["Hill Giant"],
        &[],
        Phase::Main1,
    );
    assert!(!matches!(
        pick(&mut g),
        Some(PriorityPlay::SacrificeForDamage { .. })
    ));
}
