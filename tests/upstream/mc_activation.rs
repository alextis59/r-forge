use super::*;
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::depths::PermanentRef,
};

const ORAN: &str = "Oran-Rief, the Vastwood";

fn board(host: &str, mine: &[&str], theirs: &[(&str, bool)]) -> (Game<'static>, PermanentRef) {
    let (mut p, mut q) = (player(), player());
    for name in std::iter::once(&host).chain(mine) {
        p.put_in_play(installed_card(name));
    }
    for &(name, tapped) in theirs {
        q.put_in_play(installed_card(name));
        q.battlefield.last_mut().unwrap().tapped = tapped;
    }
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Main2;
    let r = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    assert!(!g.player(Two).battlefield[0].card.board_abilities.is_empty());
    (g, r)
}

fn problem(host: &str, mine: &[&str], theirs: &[(&str, bool)]) -> Option<&'static str> {
    let (g, r) = board(host, mine, theirs);
    g.board_activation_problem(Two, r, 0)
}

#[test]
fn noCreaturesAtAll() {
    assert_eq!(problem(ORAN, &[], &[]), Some("nothing-to-affect"));
}

#[test]
fn aNonGreenCreatureThatEnteredThisTurn() {
    let (mut p, q) = (player(), player());
    p.put_in_play(installed_card(ORAN));
    p.put_in_play(installed_card("Hill Giant"));
    p.battlefield[1].summoning_sick = true;
    let r = PermanentRef {
        controller: Two,
        id: p.battlefield[0].id,
    };
    let g = Game::with_starting_player([q, p], Two);
    assert_eq!(
        g.board_activation_problem(Two, r, 0),
        Some("nothing-to-affect")
    );
}

#[test]
fn aGreenCreatureOfTheOpponentIsNotAHelp() {
    assert_eq!(
        problem(ORAN, &[], &[("Grizzly Bears", false)]),
        Some("nothing-to-affect")
    );
}

#[test]
fn aGreenCreatureThatJustEnteredIsPlayed() {
    assert_eq!(problem(ORAN, &["Grizzly Bears"], &[]), None);
}

#[test]
fn flatMcDoesNotTapOranRiefForNothing() {
    let mut p = player();
    let mut q = player();
    p.library = vec![installed_card("Runeclaw Bear"); 20];
    q.library = p.library.clone();
    p.put_in_play(installed_card(ORAN));
    p.put_in_play(installed_card("Hill Giant"));
    let source = PermanentRef {
        controller: Two,
        id: p.battlefield[0].id,
    };
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Main2;
    g.check_state_effects();
    let chosen = choose_priority_play(
        &mut g,
        Two,
        AiPolicy {
            spell_search: Some(Default::default()),
            ..Default::default()
        },
    );
    assert!(!matches!(chosen,Some(PriorityPlay::BoardAbility(p)) if p.source == source));
    assert!(!g.player(Two).battlefield[0].tapped);
}

#[test]
fn ashenFirebeastWithNothingToHurtIsIdle() {
    assert_eq!(
        problem("Ashen Firebeast", &[], &[]),
        Some("nothing-to-affect")
    );
}

#[test]
fn ashenFirebeastIgnoresAFlyer() {
    assert_eq!(
        problem("Ashen Firebeast", &[], &[("Wind Drake", false)]),
        Some("nothing-to-affect")
    );
}

#[test]
fn ashenFirebeastWithAnOpposingGroundCreatureIsPlayed() {
    assert_eq!(
        problem("Ashen Firebeast", &[], &[("Grizzly Bears", false)]),
        None
    );
}

#[test]
fn aBoostForOwnCreaturesIsPlayedWhenThereIsOne() {
    assert_eq!(problem("Akroan Phalanx", &[], &[]), None);
}

#[test]
fn aBoostIgnoresTheOpponentsCreatures() {
    assert_eq!(problem("Akroan Phalanx", &[], &[]), None);
    assert_eq!(
        problem("Akroan Phalanx", &[], &[("Hill Giant", false)]),
        None
    );
}

#[test]
fn aCurseNeedsAnOpposingCreature() {
    assert_eq!(
        problem("Carnifex Demon", &[], &[]),
        Some("nothing-to-affect")
    );
    assert_eq!(
        problem("Carnifex Demon", &["Grizzly Bears"], &[]),
        Some("nothing-to-affect")
    );
    assert_eq!(
        problem(
            "Carnifex Demon",
            &["Grizzly Bears"],
            &[("Hill Giant", false)]
        ),
        None
    );
}

#[test]
fn myrGalvanizerNeedsAnotherTappedMyr() {
    let host = "Myr Galvanizer";
    assert_eq!(problem(host, &[], &[]), Some("nothing-to-affect"));
    assert_eq!(problem(host, &[host], &[]), Some("nothing-to-affect"));
    let mut p = player();
    for _ in 0..2 {
        p.put_in_play(installed_card(host));
    }
    p.battlefield[1].tapped = true;
    let r = PermanentRef {
        controller: Two,
        id: p.battlefield[0].id,
    };
    let g = Game::with_starting_player([player(), p], Two);
    assert_eq!(g.board_activation_problem(Two, r, 0), None);
}

#[test]
fn royalAssassinWithNoTappedCreatureHasNoTarget() {
    assert_eq!(
        problem("Royal Assassin", &[], &[("Hill Giant", false)]),
        Some("no-valid-targets")
    );
}

#[test]
fn royalAssassinWithATappedCreatureIsPlayed() {
    assert_eq!(
        problem("Royal Assassin", &[], &[("Hill Giant", true)]),
        None
    );
}

#[test]
fn anAbilityThatNeedsTwoTargetsNeedsTwoCandidates() {
    let (mut g, r) = board("Argothian Elder", &["Forest"], &[]);
    assert_eq!(
        g.board_activation_problem(Two, r, 0),
        Some("no-valid-targets")
    );
    g.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        installed_card("Forest"),
    );
    assert_eq!(g.board_activation_problem(Two, r, 0), None);
}

use forge_native::game::{
    activation_guard::{Kind, Reference},
    card_identity::PlayerZone,
};

fn host_ref(g: &Game, kind: Kind) -> Reference {
    Reference {
        card: g.player(Two).battlefield[0].card.game_id.unwrap(),
        kind,
    }
}

#[test]
fn theComboGuardRefusesTheIdleAbility() {
    let (g, _) = board(ORAN, &[], &[]);
    assert_eq!(
        g.combo_activation_problem(Two, host_ref(&g, Kind::Board(0))),
        Some("nothing-to-affect")
    );
}

#[test]
fn royalAssassinIsRefusedByTheComboGuardToo() {
    let (g, _) = board("Royal Assassin", &[], &[]);
    assert_eq!(
        g.combo_activation_problem(Two, host_ref(&g, Kind::Board(0))),
        Some("no-valid-targets")
    );
}

#[test]
fn aTargetedAbilityWithNoTargetIsIdle() {
    let mut g = Game::new([player(), player()]);
    for (name, kind) in [
        ("Prodigal Sorcerer", Kind::TapDamage),
        ("Master Decoy", Kind::Board(0)),
    ] {
        let card = g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card(name));
        let r = Some(Reference { card, kind });
        assert!(g.is_guarded_activation(r));
        assert_eq!(g.activation_problem(Some(Two), r), None);
    }
}

#[test]
fn spellsAndManaAbilitiesAreNotJudged() {
    let mut g = Game::new([player(), player()]);
    let card = g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Forest"));
    assert!(!g.is_guarded_activation(Some(Reference {
        card,
        kind: Kind::Mana
    })));
}

#[test]
fn aSpellInHandIsNotJudged() {
    let mut g = Game::new([player(), player()]);
    let card = g.add_card_to_zone(Two, PlayerZone::Hand, installed_card("Lightning Bolt"));
    let r = Some(Reference {
        card,
        kind: Kind::Spell,
    });
    assert!(!g.is_guarded_activation(r));
    assert_eq!(g.activation_problem(Some(Two), r), None);
}

#[test]
fn anAbilityInHandIsNotJudged() {
    let mut g = Game::new([player(), player()]);
    let card = g.add_card_to_zone(Two, PlayerZone::Hand, installed_card("Ashen Firebeast"));
    let count = g.card_by_id(card).unwrap().board_abilities.len();
    assert!(count > 0);
    for ability in 0..count {
        assert!(!g.is_guarded_activation(Some(Reference {
            card,
            kind: Kind::Board(ability)
        })));
    }
}

#[test]
fn aNullAiOrAbilityIsHarmless() {
    let g = Game::new([player(), player()]);
    assert_eq!(g.activation_problem(None, None), None);
    assert_eq!(g.activation_problem(Some(Two), None), None);
    assert!(!g.is_guarded_activation(None));
}

#[test]
fn aCostThatNeedsAnotherCreatureIsRefusedWithoutOne() {
    let mut g = Game::new([player(), player()]);
    let card = g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Blood Host"));
    let outlet = Some(Reference {
        card,
        kind: Kind::SacrificeCounters,
    });
    assert_eq!(
        g.activation_problem(Some(Two), outlet),
        Some("cost-unpayable")
    );
    g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Grizzly Bears"),
    );
    assert_eq!(
        g.activation_problem(Some(Two), outlet),
        Some("valuable-sacrifice")
    );
    let victim = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    g.set_sacrifice_preference(victim, true).unwrap();
    assert_eq!(g.activation_problem(Some(Two), outlet), None);
}

#[test]
fn thundercloudElementalNeedsAnUntappedSmallOpposingCreature() {
    let host = "Thundercloud Elemental";
    assert_eq!(
        problem(host, &[], &[("Hill Giant", false)]),
        Some("nothing-to-affect")
    );
    assert_eq!(
        problem(host, &[], &[("Hill Giant", false), ("Grizzly Bears", true)]),
        Some("nothing-to-affect")
    );
    assert_eq!(
        problem(
            host,
            &[],
            &[("Hill Giant", false), ("Grizzly Bears", false)]
        ),
        None
    );
}

fn planeswalker(
    name: &str,
    loyalty: u16,
    cost: forge_native::game::loyalty::Cost,
) -> (Game<'static>, Reference) {
    let mut p = player();
    p.put_in_play(installed_card(name));
    p.battlefield[0].loyalty_counters = loyalty;
    let g = Game::with_starting_player([player(), p], Two);
    let b = &g.player(Two).battlefield[0];
    let i = b
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.cost == cost)
        .unwrap();
    let r = host_ref(&g, Kind::Loyalty(i));
    (g, r)
}

#[test]
fn aPlusAbilityIsWorthItsLoyaltyEvenWithNothingToTarget() {
    let (g, r) = planeswalker(
        "Ajani, Caller of the Pride",
        4,
        forge_native::game::loyalty::Cost::Add(1),
    );
    assert_eq!(g.activation_problem(Some(Two), Some(r)), None);
}

#[test]
fn aMinusAbilityWithNothingToDoIsIdle() {
    let (mut g, r) = planeswalker(
        "Ajani Goldmane",
        4,
        forge_native::game::loyalty::Cost::Remove(1),
    );
    assert_eq!(
        g.activation_problem(Some(Two), Some(r)),
        Some("nothing-to-affect")
    );
    g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Grizzly Bears"),
    );
    assert_eq!(g.activation_problem(Some(Two), Some(r)), None);
}

#[test]
fn aPlusAbilityWithNoEffectAtAllStillGainsLife() {
    let (g, r) = planeswalker(
        "Ajani Goldmane",
        4,
        forge_native::game::loyalty::Cost::Add(1),
    );
    assert_eq!(g.activation_problem(Some(Two), Some(r)), None);
}

#[test]
fn aSacrificeWithNothingToSacrificeAndNothingToReturnIsIdle() {
    let (mut g, minus) = planeswalker(
        "Daretti, Scrap Savant",
        3,
        forge_native::game::loyalty::Cost::Remove(2),
    );
    assert_eq!(
        g.activation_problem(Some(Two), Some(minus)),
        Some("nothing-to-affect")
    );
    g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Sol Ring"));
    assert_eq!(g.activation_problem(Some(Two), Some(minus)), None);
}

#[test]
fn anUpToAbilityWithNoCreatureAndAnEffectOnWhatItTargetedIsIdle() {
    let (mut g, minus) = planeswalker(
        "Ajani, Sleeper Agent",
        4,
        forge_native::game::loyalty::Cost::Remove(3),
    );
    assert_eq!(
        g.activation_problem(Some(Two), Some(minus)),
        Some("no-valid-targets")
    );
    g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Grizzly Bears"),
    );
    assert_eq!(g.activation_problem(Some(Two), Some(minus)), None);
}
