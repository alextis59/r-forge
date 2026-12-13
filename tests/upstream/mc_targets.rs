use super::*;
use forge_native::duel::{
    AiPolicy, SpellSearchReason, choose_attackers, choose_block_groups, main_phase_with_limit,
    search_main_plays,
};
use forge_native::game::{CastFrom::Hand, Target};
use forge_native::monte_carlo::Config;

fn game(lands: &[&str], mine: &[&str], theirs: &[&str], hand: &[&str]) -> Game<'static> {
    let mut ai = player();
    let mut opp = player();
    for name in lands.iter().chain(mine) {
        ai.put_in_play(installed_card(name));
    }
    for name in theirs {
        opp.put_in_play(installed_card(name));
    }
    ai.hand = hand.iter().map(|name| installed_card(name)).collect();
    ai.library = vec![installed_card("Mountain"); 12];
    opp.library = ai.library.clone();
    let mut g = Game::new([opp, ai]);
    g.active = Two;
    g.phase = Phase::Main1;
    g
}
fn body(g: &Game, seat: Seat, i: usize) -> Target {
    Target::Creature {
        controller: seat,
        id: g.player(seat).battlefield[i].id,
    }
}
#[test]
fn testAlternativesStayOnTheSideTheHeuristicsAimedAt() {
    let g = game(
        &["Mountain"; 2],
        &["Hill Giant"],
        &["Grizzly Bears", "Raging Goblin"],
        &["Lightning Bolt"],
    );
    let mut aim = Target::None;
    let bolt = &g.player(Two).hand[0];
    let bears = body(&g, One, 0);
    assert!(g.aim_spell(Two, bolt, &mut aim, bears));
    let others = g.alternative_spell_targets(Two, bolt, aim, 4);
    assert!(!others.contains(&body(&g, Two, 2)));
    assert!(!others.contains(&Two.into()));
    assert!(!others.contains(&bears));
    assert!(others.contains(&One.into()));
    assert_eq!(others.first(), Some(&One.into()));
    assert_eq!(aim, bears);
    assert!(others.contains(&body(&g, One, 1)));
    assert!(g.alternative_spell_targets(Two, bolt, aim, 1).len() <= 1);
}
#[test]
fn testAlternativesForABeneficialSpellAreOwnPermanents() {
    let g = game(
        &["Forest"; 2],
        &["Hill Giant", "Grizzly Bears"],
        &["Grizzly Bears"],
        &["Giant Growth"],
    );
    let growth = &g.player(Two).hand[0];
    let mut aim = Target::None;
    assert!(g.aim_spell(Two, growth, &mut aim, body(&g, Two, 2)));
    let others = g.alternative_spell_targets(Two, growth, aim, 4);
    assert!(others.contains(&body(&g, Two, 3)));
    assert!(!others.contains(&body(&g, One, 0)));
    assert!(!others.contains(&One.into()));
}
#[test]
fn testNothingIsOfferedForPlaysWithoutASingleTarget() {
    let g = game(
        &["Plains"; 4],
        &[],
        &["Grizzly Bears"],
        &["Hill Giant", "Wrath of God", "Lightning Bolt"],
    );
    let ai = g.player(Two);
    let mut aim = Target::None;
    for c in &ai.hand {
        assert!(g.alternative_spell_targets(Two, c, aim, 4).is_empty());
    }
    assert!(!g.aim_spell(Two, &ai.hand[1], &mut aim, One.into()));
}
fn burn_game() -> Game<'static> {
    let mut ai = player();
    let mut opp = player();
    opp.life = 3;
    for _ in 0..2 {
        ai.put_in_play(installed_card("Mountain"));
    }
    ai.hand.push(installed_card("Lightning Bolt"));
    opp.put_in_play(installed_card("Grizzly Bears"));
    ai.library = vec![installed_card("Mountain"); 12];
    opp.library = ai.library.clone();
    let mut g = Game::new([opp, ai]);
    g.active = Two;
    g.phase = Phase::Main1;
    g
}
#[test]
fn testRolloutsFindTheLethalFaceBurnAmongTheTargets() {
    let g = burn_game();
    let cfg = Config {
        consider_holding: false,
        target_variants: 2,
        ..Default::default()
    };
    let r = search_main_plays(&g, &[(Hand(0), body(&g, One, 0))], &cfg, 42).unwrap();
    assert_eq!(r.action, Some((Hand(0), One.into())));
    assert_eq!(r.override_target, Some(One.into()));
    assert_eq!(r.reason, SpellSearchReason::Wins);
}
#[test]
fn testVariantsCanBeSwitchedOff() {
    let g = burn_game();
    let aim = body(&g, One, 0);
    let cfg = Config {
        consider_holding: false,
        target_variants: 0,
        ..Default::default()
    };
    let r = search_main_plays(&g, &[(Hand(0), aim)], &cfg, 42).unwrap();
    assert_eq!(r.reason, SpellSearchReason::SingleCandidate);
    assert_eq!(r.override_target, None);
    assert_eq!(r.target_variants, 0);
    assert_eq!(r.action, Some((Hand(0), aim)));
}
#[test]
fn testRolloutsNeverLeaveTheRealGameAimedAtAnotherTarget() {
    let g = game(
        &["Mountain"; 2],
        &[],
        &["Grizzly Bears", "Raging Goblin"],
        &["Lightning Bolt", "Shock"],
    );
    let before = format!("{g:?}");
    let aim = body(&g, One, 0);
    let approved = [(Hand(0), aim), (Hand(1), aim)];
    let cfg = Config {
        target_variants: 3,
        ..Default::default()
    };
    let choice = search_main_plays(&g, &approved, &cfg, 42).unwrap();
    assert!(choice.target_variants > 0);
    assert_eq!(format!("{g:?}"), before);
    assert_eq!(approved, [(Hand(0), aim), (Hand(1), aim)]);
}
#[test]
fn testBurnMirrorPlaysWithoutErrorsWithTargetVariants() {
    let side = || {
        let mut p = player();
        for n in ["Mountain", "Mountain", "Mountain", "Hill Giant"] {
            p.put_in_play(installed_card(n));
        }
        for i in 0..10 {
            for n in [
                "Mountain",
                "Lightning Bolt",
                "Shock",
                "Raging Goblin",
                "Hill Giant",
            ] {
                if i < 2 {
                    p.hand.push(installed_card(n));
                } else {
                    p.library.push(installed_card(n));
                }
            }
        }
        p
    };
    let mut g = Game::new([side(), side()]);
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    while g.turn <= 12 && g.outcome == Outcome::InProgress {
        match g.phase {
            Phase::Main1 | Phase::Main2 => {
                main_phase_with_limit(&mut g, policy, usize::MAX).unwrap();
                if g.outcome == Outcome::InProgress {
                    g.advance().unwrap();
                }
            }
            Phase::Combat => {
                let attacks = choose_attackers(&g, g.active);
                let blocks = choose_block_groups(&g, g.active, &attacks).unwrap();
                g.combat_groups(&blocks).unwrap();
            }
            _ => g.advance().unwrap(),
        }
    }
    assert!(
        [One, Two]
            .iter()
            .all(|&s| g.player(s).monte_carlo.errors() == 0)
    );
    assert!(
        [One, Two]
            .iter()
            .any(|&s| g.player(s).monte_carlo.target_variant_candidates() > 0)
    );
}

#[test]
fn testIllegalTargetsAreRefusedAndLeaveTheOldTargetAlone() {
    let g = game(
        &["Mountain"; 2],
        &[],
        &["Grizzly Bears", "Black Knight", "Sylvan Caryatid"],
        &["Lightning Bolt"],
    );
    let bolt = &g.player(Two).hand[0];
    let mut aim = Target::None;
    let bears = body(&g, One, 0);
    let knight = body(&g, One, 1);
    let hexproof = body(&g, One, 2);
    assert!(g.aim_spell(Two, bolt, &mut aim, bears));
    assert!(!g.aim_spell(Two, bolt, &mut aim, hexproof));
    assert_eq!(aim, bears);
    assert!(g.aim_spell(Two, bolt, &mut aim, knight));
    assert_eq!(aim, knight);
    assert!(!g.aim_spell(
        Two,
        bolt,
        &mut aim,
        Target::HandCard {
            controller: Two,
            index: 0
        }
    ));
    assert_eq!(aim, knight);
    assert!(
        !g.alternative_spell_targets(Two, bolt, aim, 4)
            .contains(&hexproof)
    );
}
