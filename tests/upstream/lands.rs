use forge_native::duel::parse_card;
use forge_native::game::Player;
use forge_native::land_planner::*;
const W: u8 = 1;
const U: u8 = 2;
const B: u8 = 4;
const R: u8 = 8;
const G: u8 = 16;
const C: u8 = 32;
#[test]
fn canPayOneColouredPip() {
    assert!(can_pay(&[R], 0, &[R]));
    assert!(!can_pay(&[R], 0, &[G]));
    assert!(!can_pay(&[R], 0, &[]));
}
#[test]
fn colourlessSourceCannotPayAColouredPip() {
    assert!(!can_pay(&[R], 0, &[C]));
    assert!(can_pay(&[], 1, &[C]));
}
#[test]
fn aDualLandPaysOnlyOneOfItsColoursAtATime() {
    for mask in [R, G] {
        assert!(can_pay(&[mask], 0, &[R | G]));
    }
    assert!(!can_pay(&[R, G], 0, &[R | G]));
}
#[test]
fn twoDualLandsCanPayTwoColours() {
    assert!(can_pay(&[R, G], 0, &[R | G, R | G]));
}
#[test]
fn matchingFindsTheAssignmentThatWorks() {
    assert!(can_pay(&[R, G], 0, &[R | G, G]));
    assert!(can_pay(&[R, G], 0, &[G, R | G]));
    assert!(!can_pay(&[G, G], 0, &[R | G, R]));
}
#[test]
fn hybridPipIsPaidByEitherColour() {
    assert!(can_pay(&[G | W], 0, &[W]));
    assert!(can_pay(&[G | W], 0, &[G]));
    assert!(!can_pay(&[G | W], 0, &[B]));
}
#[test]
fn genericManaUsesWhatTheColouredPartsLeaveOver() {
    assert!(can_pay(&[R], 2, &[R, G, U]));
    assert!(!can_pay(&[R], 3, &[R, G, U]));
    assert!(!can_pay(&[R], 1, &[R]));
}
#[test]
fn severalSpellsMustShareTheSources() {
    assert!(!can_pay(&[R, R], 0, &[R, G]));
    assert!(can_pay(&[R, R], 0, &[R, R]));
}
fn src(colors: u8, from: u8) -> Source {
    Source { colors, from }
}
fn red(weight: f64, generic: usize) -> Wanted {
    Wanted {
        pips: vec![R],
        generic,
        weight,
    }
}
const NONE: [f64; 5] = [0.; 5];
const RED: [f64; 5] = [0., 0., 0., 1., 0.];
fn eq(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} vs {b}");
}
#[test]
fn spellIsWorthItsWeightTimesTheDecayOfTheTurnItIsCastOn() {
    for (color, t, value) in [
        (R, 0, 100.),
        (R, 1, 70.),
        (R, 2, 50.),
        (R, 3, 0.),
        (G, 0, 0.),
    ] {
        eq(score(&[src(color, t)], &[red(100., 0)], NONE), value);
    }
}
#[test]
fn aLandThatEntersTappedCostsTheTurn() {
    let spell = [red(100., 0)];
    assert!(score(&[src(R, 0)], &spell, NONE) - score(&[src(R, 1)], &spell, NONE) >= MIN_MARGIN);
}
#[test]
fn twoSpellsOnOneSourceAreCastOnDifferentTurns() {
    let spells = [red(100., 0), red(80., 0)];
    eq(score(&[src(R, 0)], &spells, NONE), 156.);
    eq(score(&[src(R, 0); 2], &spells, NONE), 180.);
}
#[test]
fn genericCostsAreIncluded() {
    let spell = [red(100., 2)];
    eq(
        score(&[src(R, 0), src(C, 0), src(C, 0)], &spell, NONE),
        100.,
    );
    eq(score(&[src(R, 0), src(C, 0)], &spell, NONE), 0.);
    eq(score(&[src(R, 0), src(C, 0), src(C, 1)], &spell, NONE), 70.);
}
#[test]
fn libraryColourBonusFavoursFirstSourceOfADemandedColour() {
    for (n, v) in [(1, 18.), (2, 30.), (3, 30.)] {
        eq(score(&vec![src(R, 0); n], &[], RED), v);
    }
    eq(score(&[src(G, 0)], &[], RED), 0.);
}
#[test]
fn aDualLandCountsForBothColours() {
    let d = [0., 0., 0., 1., 1.];
    let dual = score(&[src(R | G, 0)], &[], d);
    eq(dual, 36.);
    assert!(dual > score(&[src(R, 0)], &[], d));
}
#[test]
fn libraryBonusOfAFirstSourceIsLargeEnoughToBreakATie() {
    assert!(score(&[src(R, 0)], &[], RED) - score(&[src(G, 0)], &[], RED) >= MIN_MARGIN);
}
#[test]
fn basicLandIsOneSourceOfItsColour() {
    let mut p = Player::default();
    p.put_in_play(parse_card(include_str!("../../fixtures/cards/forest.txt")).unwrap());
    assert_eq!(battlefield_sources(&p), [src(G, 0)]);
}
#[test]
fn tappedLandCountsFromNextTurn() {
    let mut p = Player::default();
    p.put_in_play(parse_card(include_str!("../../fixtures/cards/forest.txt")).unwrap());
    p.battlefield[0].tapped = true;
    assert_eq!(battlefield_sources(&p)[0].from, 1);
}
#[test]
fn permanentsWithoutManaAbilitiesAreNoSources() {
    let mut p = Player::default();
    p.put_in_play(parse_card(super::BEARS).unwrap());
    assert!(battlefield_sources(&p).is_empty());
}
#[test]
fn libraryDemandOfAnEmptyLibraryIsZero() {
    assert_eq!(library_demand(&[]), NONE);
}
#[test]
fn playsTheUntappedLandWhenTheSpellCanBeCastNow() {
    let bears = Wanted {
        pips: vec![G],
        generic: 1,
        weight: 100.,
    };
    assert_eq!(
        choose(&[src(G, 0)], &[src(W | U, 1), src(G, 0)], &[bears], NONE),
        Some(1)
    );
}
#[test]
fn playsTheLandThatMakesTheColourTheHandNeeds() {
    for (options, want) in [([src(R, 0), src(G, 0)], 0), ([src(G, 0), src(R, 0)], 1)] {
        assert_eq!(
            choose(&[src(U, 0)], &options, &[red(100., 0)], NONE),
            Some(want)
        );
    }
}
#[test]
fn libraryColoursDoNotDecideTheOrderWhenBothLandsGetPlayedAnyway() {
    assert_eq!(choose(&[], &[src(R, 0), src(G, 0)], &[], RED), None);
}
#[test]
fn saysNothingWhenTheLandsAreTooCloseToCall() {
    assert_eq!(choose(&[], &[src(R, 0), src(G, 0)], &[], NONE), None);
}
#[test]
fn saysNothingForTwoCopiesOfTheSameLand() {
    assert_eq!(
        choose(
            &[],
            &[src(G, 0); 2],
            &[Wanted {
                pips: vec![G],
                generic: 1,
                weight: 100.
            }],
            NONE
        ),
        None
    );
}
#[test]
fn saysNothingForFewerThanTwoLands() {
    for options in [&[src(G, 0)][..], &[]] {
        assert_eq!(choose(&[], options, &[], NONE), None);
    }
}
const ANGEL: &str = include_str!("../../fixtures/cards/serra_angel.txt");
const BOLT: &str = include_str!("../../fixtures/cards/lightning_bolt.txt");
const MOUNTAIN: &str = include_str!("../../fixtures/cards/mountain.txt");

#[test]
fn dualLandIsOneSourceThatMayBeEitherColour() {
    let card = forge_native::mana_sources::Source::parse(include_str!(
        "../../fixtures/cards/tranquil_cove.txt"
    ))
    .unwrap();
    assert_eq!(card.free_units(false), [src(W | U, 0)]);
}
#[test]
fn bounceLandIsTwoSourcesAtOnce() {
    let card = forge_native::mana_sources::Source::parse(include_str!(
        "../../fixtures/cards/azorius_chancery.txt"
    ))
    .unwrap();
    let s = card.free_units(false);
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].colors | s[1].colors, W | U);
    assert_ne!(s[0].colors, s[1].colors);
}
#[test]
fn summoningSickManaCreatureCountsFromNextTurn() {
    let card = forge_native::mana_sources::Source::parse(include_str!(
        "../../fixtures/cards/llanowar_elves.txt"
    ))
    .unwrap();
    let s = card.free_units(true);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].from, 1);
}
#[test]
fn spellsAreSortedBestFirstAndCoverTheHand() {
    let s = wanted_from_scripts([BOLT, ANGEL, MOUNTAIN]).unwrap();
    assert_eq!(s.len(), 2);
    assert!(s[0].weight > s[1].weight);
}
#[test]
fn costShardsBecomeMasksAndGenericMana() {
    let s = wanted_from_scripts([ANGEL]).unwrap();
    assert_eq!(s[0].generic, 3);
    assert_eq!(s[0].pips, [W, W]);
}
#[test]
fn phyrexianAndXShardsAreNotPlannedAsColouredMana() {
    let probe =
        wanted_from_scripts([include_str!("../../fixtures/cards/gitaxian_probe.txt")]).unwrap();
    assert!(probe[0].pips.is_empty());
    let fireball =
        wanted_from_scripts([include_str!("../../fixtures/cards/fireball.txt")]).unwrap();
    assert_eq!(fireball[0].pips, [R]);
}
#[test]
fn twoGenericHybridIsPlannedAsTheExpensiveWay() {
    let s = wanted_from_scripts([include_str!("../../fixtures/cards/spectral_procession.txt")])
        .unwrap();
    assert_eq!(s[0].generic, 6);
    assert!(s[0].pips.is_empty());
}
#[test]
fn colourHybridPipAcceptsEitherColour() {
    let s = wanted_from_scripts([include_str!("../../fixtures/cards/kitchen_finks.txt")]).unwrap();
    assert_eq!(s[0].pips, [G | W, G | W]);
}
#[test]
fn libraryDemandCountsColoursOfTheSpellsLeftInTheLibrary() {
    let cards = [
        BOLT,
        BOLT,
        super::BEARS,
        super::BEARS,
        MOUNTAIN,
        MOUNTAIN,
        MOUNTAIN,
        MOUNTAIN,
        MOUNTAIN,
    ]
    .map(|c| parse_card(c).unwrap());
    assert_eq!(library_demand(&cards), [0., 0., 0., 1., 1.]);
}
#[test]
fn libraryDemandScalesDown() {
    let cards = [BOLT, super::BEARS, super::BEARS, super::BEARS].map(|c| parse_card(c).unwrap());
    eq(library_demand(&cards)[3], 0.5);
}
#[test]
fn aBrokenPredicateNeverBreaksTheTurn() {
    let mut p = Player::default();
    p.hand.extend(
        [
            include_str!("../../fixtures/cards/forest.txt"),
            MOUNTAIN,
            BOLT,
        ]
        .map(|s| parse_card(s).unwrap()),
    );
    assert_eq!(choose_playable(&p, &[0, 1], |_| panic!("boom")), None);
}
#[test]
fn landPlannerIsOnByDefault() {
    assert!(forge_native::duel::AiPolicy::default().land_planner);
}
