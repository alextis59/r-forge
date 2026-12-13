use super::*;
use forge_native::game::Seat::Two;

fn board(islands: usize, hand: &[&str]) -> Game<'static> {
    let mut p = player();
    for _ in 0..islands {
        p.put_in_play(installed_card("Island"));
    }
    p.hand.extend(hand.iter().map(|name| installed_card(name)));
    Game::with_starting_player([player(), p], Two)
}

#[test]
fn theDeferralsSaveWhatTheLaterCastWillNotPay() {
    let game = board(
        0,
        &["Behold the Multiverse", "Rift Bolt", "Slickshot Show-Off"],
    );
    let hand = &game.player(Two).hand;
    assert!(matches!(
        hand[0].deferral.as_deref(),
        Some(forge_native::game::deferral::Deferral::Foretell(_))
    ));
    assert_eq!(hand[0].deferral_saving(), 2);
    assert_eq!(hand[2].deferral_saving(), 2);
    assert_eq!(hand[1].deferral_saving(), 3);
}
#[test]
fn aDeferralIsOfferedInTheSecondMainWithManaToSpare() {
    let mut game = board(4, &["Behold the Multiverse"]);
    game.phase = Phase::Main1;
    assert!(!game.discovers_deferral(Two, 0));
    game.phase = Phase::Main2;
    assert!(game.discovers_deferral(Two, 0));
}
#[test]
fn aDeferralWaitsForACardThatTheManaIsWantedFor() {
    let mut game = board(2, &["Behold the Multiverse", "Merfolk Looter"]);
    game.phase = Phase::Main2;
    assert!(!game.discovers_deferral(Two, 0));
}

use forge_native::game::hand_search::TutorAbility;
fn search_board(lands: &[&str], hand: &[&str], library: &[&str]) -> Game<'static> {
    let mut p = player();
    for name in lands {
        p.put_in_play(installed_card(name));
    }
    p.hand.extend(hand.iter().map(|name| installed_card(name)));
    p.library
        .extend(library.iter().map(|name| installed_card(name)));
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    game
}

#[test]
fn transmuteIsALibraryTutorThatFindsTheSameManaValue() {
    let g = search_board(
        &[],
        &["Dimir Infiltrator"],
        &["Grizzly Bears", "Hill Giant"],
    );
    let p = g.player(Two);
    let c = &p.hand[0];
    let tutor = TutorAbility::Hand(c.hand_searches[0]);
    assert!(tutor.is_hand_ability());
    assert!(tutor.is_library_tutor());
    let pool: Vec<_> = tutor.pool(c, &p.library).map(|c| c.game_id).collect();
    assert!(pool.contains(&p.library[0].game_id));
    assert!(!pool.contains(&p.library[1].game_id));
}
#[test]
fn transmuteIsNotWorthACardAndManaWithoutAPlanTarget() {
    let g = search_board(&["Island"; 3], &["Dimir Infiltrator"], &["Grizzly Bears"]);
    let ability = g.player(Two).hand[0].hand_searches[0];
    assert!(!g.tutor_has_use(Two, 0, TutorAbility::Hand(ability)));
}
#[test]
fn aSpellTutorWithAnythingToFindIsStillWorthIt() {
    let g = search_board(&[], &["Demonic Tutor"], &["Hill Giant"]);
    let ability = TutorAbility::spell(&g.player(Two).hand[0]).unwrap();
    assert!(!ability.is_hand_ability());
    assert!(g.tutor_has_use(Two, 0, ability));
}
#[test]
fn landcyclingIsOfferedToAHandWithoutALand() {
    let g = search_board(&["Swamp"; 2], &["Absorb Vis"], &["Swamp"]);
    let ability = g.player(Two).hand[0].hand_searches[0];
    assert!(ability.filter.lands_only());
    let tutor = TutorAbility::Hand(ability);
    assert!(!tutor.is_library_tutor() || tutor.is_hand_ability());
    assert!(g.tutor_has_use(Two, 0, tutor));
}
#[test]
fn landcyclingWaitsWhenALandIsInHand() {
    let g = search_board(&["Swamp"; 2], &["Absorb Vis", "Swamp"], &["Swamp"]);
    assert!(!g.tutor_has_use(
        Two,
        0,
        TutorAbility::Hand(g.player(Two).hand[0].hand_searches[0])
    ));
}

fn aimed_creature_spell(
    name: &str,
    with_bears: bool,
) -> (Game<'static>, u64, forge_native::game::Target) {
    use forge_native::game::{Seat::One, Target};
    let mut p = player();
    p.hand.push(installed_card(name));
    let mut q = player();
    q.put_in_play(installed_card("Hill Giant"));
    if with_bears {
        q.put_in_play(installed_card("Grizzly Bears"));
    }
    let mut g = Game::with_starting_player([q, p], Two);
    let target = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.cast_without_paying(Two, 0, target).unwrap();
    let spell = g.top_spell_id().unwrap();
    (g, spell, target)
}

#[test]
fn aCopyOfABounceSpellLeavesTheTargetOfTheOriginal() {
    use forge_native::game::{Seat::One, Target};
    let (g, spell, giant) = aimed_creature_spell("Unsummon", true);
    assert_eq!(
        g.alternative_copy_target(Two, spell, giant),
        Some(Target::Creature {
            controller: One,
            id: g.player(One).battlefield[1].id
        })
    );
}
#[test]
fn aCopyKeepsTheTargetWhenThereIsNoOther() {
    let (g, spell, giant) = aimed_creature_spell("Unsummon", false);
    assert_eq!(g.alternative_copy_target(Two, spell, giant), None);
}
#[test]
fn aCopyOfBurnStaysOnTheTargetBecauseDamageAdds() {
    let (g, spell, giant) = aimed_creature_spell("Shock", true);
    assert!(
        !g.stack_cards()
            .next()
            .unwrap()
            .repeated_effect_wastes_target()
    );
    assert_eq!(g.alternative_copy_target(Two, spell, giant), None);
}
#[test]
fn aCopyOfACounterspellGoesForAnotherSpell() {
    use forge_native::game::{Seat::One, Target};
    let mut ai = player();
    ai.hand.push(installed_card("Consign to Memory"));
    let mut opp = player();
    opp.hand
        .extend(["Sol Ring", "Mind Stone"].map(installed_card));
    let mut g = Game::with_starting_player([opp, ai], Two);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    let ring = Target::Spell(g.top_spell_id().unwrap());
    g.cast_without_paying(One, 0, Target::None).unwrap();
    let stone = Target::Spell(g.top_spell_id().unwrap());
    g.cast_without_paying(Two, 0, ring).unwrap();
    assert_eq!(
        g.alternative_copy_target(Two, g.top_spell_id().unwrap(), ring),
        Some(stone)
    );
}

fn forecast_board(lions: usize, sick: bool) -> Game<'static> {
    let mut p = player();
    p.hand.push(installed_card("Sky Hussar"));
    for _ in 0..lions {
        p.put_in_play(installed_card("Savannah Lions"));
        p.battlefield.last_mut().unwrap().summoning_sick = sick;
    }
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Upkeep;
    g
}
#[test]
fn aForecastAbilityIsRecognizedInTheHandInTheUpkeep() {
    let mut g = forecast_board(0, false);
    assert!(g.player(Two).hand[0].forecast.is_some());
    assert!(g.before_own_main(Two));
    g.phase = Phase::Main1;
    assert!(!g.before_own_main(Two));
}
#[test]
fn aForecastThatTapsCreaturesThatWouldAttackIsKept() {
    assert!(
        forecast_board(2, false)
            .preferred_forecast_cost(Two, 0)
            .is_none()
    );
}
#[test]
fn aForecastThatTapsCreaturesThatCannotAttackIsUsed() {
    assert!(
        forecast_board(2, true)
            .preferred_forecast_cost(Two, 0)
            .is_some()
    );
}
#[test]
fn aForecastNeedsTheCreaturesItTaps() {
    assert!(
        forecast_board(0, false)
            .preferred_forecast_cost(Two, 0)
            .is_none()
    );
}

#[test]
fn reinforceIsATrickForAfterTheBlocks() {
    let mut g = board(0, &["Bannerhide Krushok"]);
    let card = &g.player(Two).hand[0];
    let rule = card.reinforce.as_deref().unwrap();
    assert_eq!(rule.counters, Some(2));
    let source = forge_native::game::zone_counter::Source::Reinforce(0);
    g.phase = Phase::Main1;
    assert!(!g.discovers_zone_counters(Two, source));
    g.phase = Phase::Combat;
    g.combat_step = forge_native::game::CombatStep::DeclareBlockers;
    assert!(g.discovers_zone_counters(Two, source));
}

#[test]
fn aTrickForTwoIsAimedAtTwoFightsAndAtOneForOne() {
    use forge_native::game::{CombatStep, Engagement, Target};
    let mut p = player();
    let mut q = player();
    p.hand.push(installed_card("Appeal to Eirdu"));
    for _ in 0..2 {
        p.put_in_play(installed_card("Grizzly Bears"));
    }
    q.put_in_play(installed_card("Grizzly Bears"));
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Combat;
    g.combat_step = CombatStep::DeclareBlockers;
    let id = |i: usize| g.player(Two).battlefield[i].id;
    let fights = [
        Engagement {
            attacker: id(0),
            blockers: vec![g.player(Seat::One).battlefield[0].id],
        },
        Engagement {
            attacker: id(1),
            blockers: Vec::new(),
        },
    ];
    let targets = |fights: &[Engagement]| {
        g.combat_pump_targets(Two, &g.player(Two).hand[0], fights)
            .unwrap()
    };
    let bear = |i| Target::Creature {
        controller: Two,
        id: id(i),
    };
    assert_eq!(targets(&fights), [bear(0), bear(1)]);
    assert_eq!(targets(&fights[..1]), [bear(0)]);
}

fn exalted_angel(sick: bool) -> (Game<'static>, u64) {
    let mut p = player();
    p.put_in_play(installed_card("Exalted Angel").face_down_morph().unwrap());
    p.battlefield[0].summoning_sick = sick;
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main1;
    let id = g.player(Two).battlefield[0].id;
    (g, id)
}
#[test]
fn aMorphWaitsForTheBlocksWhileItCouldStillAttack() {
    let (mut g, id) = exalted_angel(false);
    assert!(g.turn_up_rule(Two, id).is_some());
    assert!(g.waits_to_turn_face_up(Two, id));
    g.phase = Phase::Main2;
    assert!(!g.waits_to_turn_face_up(Two, id));
}
#[test]
fn aMorphThatCannotAttackIsTurnedUpAsBefore() {
    let (g, id) = exalted_angel(true);
    assert!(!g.waits_to_turn_face_up(Two, id));
}
