use super::{installed_card, madness_fixture::*};
use forge_native::game::{
    Phase,
    Seat::{One, Two},
    Target,
    card_identity::PlayerZone,
    madness::Outlet,
};
#[test]
fn deckWithMadnessCardsAndOutletsIsRecognised() {
    assert!(board(&[], None, &[]).madness_plan(Two).is_some());
}
#[test]
fn twoMadnessCardsAreNotAMadnessDeck() {
    assert!(
        scenario(
            &[
                ("Basking Rootwalla", 2),
                ("Wild Mongrel", 3),
                ("Grizzly Bears", 10)
            ],
            &[],
            &[]
        )
        .madness_plan(Two)
        .is_none()
    );
}
#[test]
fn twoOutletsAreNotAMadnessDeck() {
    assert!(
        scenario(
            &[
                ("Basking Rootwalla", 3),
                ("Wild Mongrel", 2),
                ("Grizzly Bears", 10)
            ],
            &[],
            &[]
        )
        .madness_plan(Two)
        .is_none()
    );
}
#[test]
fn madnessCostIsReadFromTheCard() {
    let g = scenario(
        &[],
        &[],
        &["Basking Rootwalla", "Arrogant Wurm", "Grizzly Bears"],
    );
    let costs = g
        .player(Two)
        .hand
        .iter()
        .map(|c| c.madness_cost.map(|m| m.remaining()))
        .collect::<Vec<_>>();
    assert_eq!(costs, [Some(0), Some(3), None]);
}
#[test]
fn windowStaysClosedWithSomethingOnTheStack() {
    let mut g = ready();
    end_step(&mut g);
    let outlet = mongrel(&g);
    assert!(g.madness_window(Two, outlet));
    g.add_card_to_zone(One, PlayerZone::Hand, installed_card("Lightning Bolt"));
    g.cast_without_paying(One, 0, Target::Player(Two)).unwrap();
    assert!(!g.madness_window(Two, outlet));
}
#[test]
fn freeMadnessCardIsCastableWithAFreeOutletAndNoLands() {
    let g = board(&[], Some("Wild Mongrel"), &["Basking Rootwalla"]);
    assert_eq!(g.madness_options(Two, mongrel(&g)), vec![0]);
}
#[test]
fn madnessCostNeedsEnoughMana() {
    let mut g = board(&["Forest"; 2], Some("Wild Mongrel"), &["Arrogant Wurm"]);
    let outlet = mongrel(&g);
    assert!(g.madness_options(Two, outlet).is_empty());
    g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Forest"));
    assert_eq!(g.madness_options(Two, outlet), vec![0]);
}
#[test]
fn madnessCostNeedsTheRightColour() {
    let g = board(&["Island"; 3], Some("Wild Mongrel"), &["Arrogant Wurm"]);
    assert!(g.madness_options(Two, mongrel(&g)).is_empty());
}
#[test]
fn outletManaCostIsCountedOnTopOfTheMadnessCost() {
    let mut g = board(
        &["Island", "Forest", "Forest"],
        None,
        &["Careful Study", "Arrogant Wurm"],
    );
    assert!(g.madness_options(Two, Outlet::Hand(0)).is_empty());
    g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Forest"));
    assert_eq!(g.madness_options(Two, Outlet::Hand(0)), vec![1]);
}
#[test]
fn theOutletIsNeverItsOwnMadnessTarget() {
    let g = board(&["Island"; 2], None, &["Careful Study"]);
    assert!(g.madness_options(Two, Outlet::Hand(0)).is_empty());
}
#[test]
fn madnessDiscardPicksACastableCardAndSkipsTheOthers() {
    let g = board(&["Forest"], None, &["Basking Rootwalla", "Arrogant Wurm"]);
    assert_eq!(g.preferred_madness_discards(Two, 1), Some(vec![0]));
}
#[test]
fn madnessDiscardPicksTheBestCastableCard() {
    let g = board(
        &["Forest"; 3],
        None,
        &["Basking Rootwalla", "Arrogant Wurm"],
    );
    assert_eq!(g.preferred_madness_discards(Two, 1), Some(vec![1]));
}
#[test]
fn madnessDiscardHasNoOpinionWhenNothingCanBeCast() {
    let g = board(&["Forest"], None, &["Arrogant Wurm", "Grizzly Bears"]);
    assert_eq!(g.preferred_madness_discards(Two, 1), None);
}
#[test]
fn madnessDiscardIgnoresCardsWithoutMadness() {
    let g = board(&[], None, &["Grizzly Bears"]);
    assert_eq!(g.preferred_madness_discards(Two, 1), None);
}
#[test]
fn outletIsNoFuelPlayOutsideTheWindow() {
    let mut g = ready();
    let outlet = mongrel(&g);
    for phase in [Phase::Main1, Phase::Main2] {
        g.phase = phase;
        assert!(g.sure_madness_play(Two, [outlet]).is_none());
    }
    end_step(&mut g);
    assert!(g.sure_madness_play(Two, [outlet]).is_some());
}
#[test]
fn outletIsNoFuelPlayWhenTheMadnessCardCannotBePaidFor() {
    let mut g = board(&["Forest"], Some("Wild Mongrel"), &["Arrogant Wurm"]);
    end_step(&mut g);
    assert!(g.sure_madness_play(Two, [mongrel(&g)]).is_none());
}
#[test]
fn sureMadnessPlayAtTheEndStep() {
    let mut g = ready();
    end_step(&mut g);
    assert_eq!(
        g.sure_madness_play(Two, [mongrel(&g)]),
        Some((mongrel(&g), 0))
    );
}
#[test]
fn sureMadnessPlayIsNullWithoutAMadnessCardInHand() {
    let mut g = board(&["Forest"; 3], Some("Wild Mongrel"), &["Grizzly Bears"]);
    end_step(&mut g);
    assert!(g.sure_madness_play(Two, [mongrel(&g)]).is_none());
}
#[test]
fn forcedDiscardThrowsAwayTheCastableMadnessCard() {
    let g = board(&[], None, &["Basking Rootwalla", "Grizzly Bears"]);
    assert_eq!(g.preferred_madness_discards(Two, 1), Some(vec![0]));
}
#[test]
fn endToEndMadnessCardIsCastNotLost() {
    let mut g = ready();
    end_step(&mut g);
    let copy = g.after_one_play(activate_mongrel).unwrap();
    resolved_creature(&copy, "Basking Rootwalla");
    assert_eq!(g.player(Two).hand[0].name, "Basking Rootwalla");
}

#[test]
fn instantSpeedOutletIsNeverUsedOnTheAisOwnTurn() {
    let mut g = ready();
    let outlet = mongrel(&g);
    for timing in PHASES {
        at(&mut g, timing, Two);
        assert!(!g.madness_window(Two, outlet), "{timing:?}");
    }
}
#[test]
fn instantSpeedOutletOpensOnlyAtTheOpponentsEndStep() {
    let mut g = ready();
    let outlet = mongrel(&g);
    for timing in PHASES {
        at(&mut g, timing, One);
        assert_eq!(
            g.madness_window(Two, outlet),
            timing.0 == Phase::End,
            "{timing:?}"
        );
    }
}
#[test]
fn sorcerySpeedOutletOpensOnlyInTheAisOwnSecondMain() {
    let mut g = board(
        &["Island"; 4],
        None,
        &["Careful Study", "Basking Rootwalla"],
    );
    for timing in PHASES {
        for seat in [Two, One] {
            at(&mut g, timing, seat);
            assert_eq!(
                g.madness_window(Two, Outlet::Hand(0)),
                seat == Two && timing.0 == Phase::Main2,
                "{timing:?} {seat:?}"
            );
        }
    }
}
#[test]
fn fuelPlaysAreOnlyBroughtForwardInTheAisSecondMain() {
    let mut g = ready();
    for (timing, seat) in [(PHASES[2], Two), (PHASES[4], Two), (PHASES[8], One)] {
        at(&mut g, timing, seat);
        assert!(!g.madness_fuel_first(Two));
    }
    at(&mut g, PHASES[7], Two);
    assert!(g.madness_fuel_first(Two));
}
#[test]
fn sureMadnessPlayIsNullEverywhereElse() {
    let mut g = ready();
    let outlet = mongrel(&g);
    for timing in PHASES {
        for seat in [Two, One] {
            if seat == One && timing.0 == Phase::End {
                continue;
            }
            at(&mut g, timing, seat);
            assert_eq!(
                g.sure_madness_play(Two, [outlet]),
                None,
                "{timing:?} {seat:?}"
            );
        }
    }
}
#[test]
fn discardCostForAMadnessCardIsRefusedOutsideTheWindow() {
    let mut g = ready();
    let outlet = mongrel(&g);
    for (timing, seat) in [(PHASES[2], Two), (PHASES[5], One)] {
        at(&mut g, timing, seat);
        assert!(!g.accepts_outlet_discard_cost(Two, outlet));
    }
}
#[test]
fn discardCostForAMadnessCardIsAcceptedInsideTheWindow() {
    let mut g = ready();
    end_step(&mut g);
    assert!(g.accepts_outlet_discard_cost(Two, mongrel(&g)));
}
#[test]
fn discardCostWithoutAMadnessDeckIsUnchanged() {
    let mut g = scenario(
        PLAIN,
        &["Forest", "Forest", "Forest", "Wild Mongrel"],
        &["Grizzly Bears"],
    );
    end_step(&mut g);
    assert!(!g.accepts_outlet_discard_cost(Two, mongrel(&g)));
}

use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::{CastFrom, Game},
};
fn choose(g: &mut Game, mc: bool) -> Option<PriorityPlay> {
    choose_priority_play(
        g,
        Two,
        AiPolicy {
            spell_search: mc.then(Default::default),
            ..AiPolicy::default()
        },
    )
}

#[test]
fn integrationAiNeverThrowsACardAwayDuringItsOwnTurn() {
    for mc in [false, true] {
        let mut g = ready();
        for timing in [PHASES[2], PHASES[4], PHASES[5], PHASES[7]] {
            at(&mut g, timing, Two);
            assert!(
                !matches!(choose(&mut g, mc), Some(PriorityPlay::DiscardPump { .. })),
                "{timing:?} {mc}"
            );
        }
    }
}
#[test]
fn integrationAiNeverThrowsACardAwayDuringTheOpponentsTurnBeforeTheEndStep() {
    let mut g = ready();
    for timing in PHASES[..8].iter().copied() {
        at(&mut g, timing, One);
        assert!(
            !matches!(choose(&mut g, true), Some(PriorityPlay::DiscardPump { .. })),
            "{timing:?}"
        );
    }
}
#[test]
fn integrationAiUsesTheOutletAtTheOpponentsEndStep() {
    let mut g = ready();
    end_step(&mut g);
    let Outlet::Permanent(source) = mongrel(&g) else {
        unreachable!()
    };
    assert_eq!(
        choose(&mut g, true),
        Some(PriorityPlay::DiscardPump { source, discard: 0 })
    );
}
#[test]
fn integrationAiDoesNotDiscardAnUncastableMadnessCardAtTheEndStep() {
    let mut g = board(&["Forest"], Some("Wild Mongrel"), &["Arrogant Wurm"]);
    end_step(&mut g);
    assert!(!matches!(
        choose(&mut g, true),
        Some(PriorityPlay::DiscardPump { .. })
    ));
}

fn tutor(g: &mut Game<'static>, names: &[&str], count: usize) -> Option<Vec<usize>> {
    let cards: Vec<_> = names
        .iter()
        .map(|n| g.add_card_to_zone(Two, PlayerZone::Library, installed_card(n)))
        .collect();
    g.madness_tutor_picks(
        Two,
        cards.iter().map(|&id| g.card_by_id(id).unwrap()),
        count,
    )
}
#[test]
fn tutorFetchesAnOutletWhenAMadnessCardWaitsInHand() {
    let mut g = board(&[], None, &["Basking Rootwalla"]);
    assert_eq!(
        tutor(&mut g, &["Grizzly Bears", "Wild Mongrel"], 1),
        Some(vec![1])
    );
}
#[test]
fn tutorFetchesAMadnessCardWhenAnOutletIsOut() {
    let mut g = board(&[], Some("Wild Mongrel"), &[]);
    assert_eq!(
        tutor(&mut g, &["Grizzly Bears", "Basking Rootwalla"], 1),
        Some(vec![1])
    );
}
#[test]
fn impulseDigSelectsTheMissingComboPieceOverAGenericCreature() {
    // Keep the original deck and its two additional candidates. The top four
    // present the same choice to Impulse through normal spell resolution.
    let mut g = scenario(
        &[
            ("Grizzly Bears", 3),
            ("Basking Rootwalla", 3),
            ("Arrogant Wurm", 1),
            ("Wild Mongrel", 2),
            ("Aquamoeba", 1),
            ("Grizzly Bears", 6),
        ],
        &["Wild Mongrel", "Island", "Island"],
        &["Impulse"],
    );
    let id = g.player(Two).library.iter().rev().nth(3).unwrap().game_id;
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).hand.len(), 1);
    assert_eq!(g.player(Two).hand[0].name, "Basking Rootwalla");
    assert_eq!(g.player(Two).hand[0].game_id, id);
}
#[test]
fn intuitionAsksForThreeDifferentUsefulCards() {
    let mut g = board(&[], None, &[]);
    let picks = tutor(
        &mut g,
        &[
            "Basking Rootwalla",
            "Basking Rootwalla",
            "Arrogant Wurm",
            "Wild Mongrel",
            "Grizzly Bears",
        ],
        3,
    )
    .unwrap();
    assert_eq!(picks.len(), 3);
    assert!(!picks.contains(&4));
    assert!(!(picks.contains(&0) && picks.contains(&1)));
}
#[test]
fn tutorHasNoOpinionWithoutAMadnessOrAtogDeck() {
    let mut g = scenario(PLAIN, &[], &[]);
    assert_eq!(tutor(&mut g, &["Grizzly Bears"], 1), None);
}

#[test]
fn madnessCardIsNeverProtectedFromDiscard() {
    let g = board(&[], None, &["Basking Rootwalla"]);
    assert_eq!(g.unprotected_hand_for_discard(Two), vec![0]);
}

#[test]
fn testAiRunsLikeARealFlatMcPlayer() {
    use forge_native::deck_ai::AiMode;
    let mut g = ready();
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..AiPolicy::default()
    };
    assert_ne!(policy.spell_mode(), AiMode::FullSimulation);
    assert_eq!(policy.spell_mode(), AiMode::FlatMonteCarlo);
    end_step(&mut g);
    assert!(matches!(
        choose_priority_play(&mut g, Two, policy),
        Some(PriorityPlay::DiscardPump { .. })
    ));
}
