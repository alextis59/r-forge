use super::{Game, installed_card, player};
use forge_native::game::{Seat::One, hand_search::TutorAbility};

fn setup(library: &[(&str, usize)], hand: &[&str]) -> Game<'static> {
    let mut p = player();
    for &(n, count) in library {
        p.library.extend(vec![installed_card(n); count]);
    }
    p.hand.extend(hand.iter().map(|name| installed_card(name)));
    Game::new([p, player()])
}
fn tutor(g: &Game<'static>, index: usize) -> TutorAbility<'static> {
    TutorAbility::spell(&g.player(One).hand[index]).unwrap()
}
#[test]
fn tutorsAreRecognisedAndOtherSpellsAreNot() {
    let g = setup(
        &[],
        &[
            "Vampiric Tutor",
            "Demonic Tutor",
            "Intuition",
            "Rampant Growth",
            "Giant Growth",
        ],
    );
    let recognized: Vec<_> = g
        .player(One)
        .hand
        .iter()
        .map(|c| TutorAbility::spell(c).is_some_and(TutorAbility::is_library_tutor))
        .collect();
    assert_eq!(recognized, [true, true, true, false, false]);
}
#[test]
fn aTutorHasAPlanTargetWhenTheDeckIsMissingAComboPiece() {
    let g = setup(
        &[
            ("Basking Rootwalla", 2),
            ("Arrogant Wurm", 1),
            ("Wild Mongrel", 2),
            ("Aquamoeba", 1),
            ("Grizzly Bears", 8),
        ],
        &["Vampiric Tutor", "Demonic Tutor"],
    );
    let hand = &g.player(One).hand;
    let vampiric = tutor(&g, 0);
    assert!(g.tutor_has_plan_target(One, &hand[0], vampiric));
    let top = g.tutor_bonus(One, &hand[0], vampiric, 100);
    assert_eq!(top, 90);
    assert!(g.tutor_bonus(One, &hand[1], tutor(&g, 1), 100) > top);
}
#[test]
fn aDeckWithoutAPlanOnlyGetsTheSmallBonusForUnusedMana() {
    let g = setup(
        &[("Grizzly Bears", 8), ("Giant Growth", 8)],
        &["Vampiric Tutor"],
    );
    let host = &g.player(One).hand[0];
    let vampiric = tutor(&g, 0);
    assert!(!g.tutor_has_plan_target(One, host, vampiric));
    assert!(g.tutor_has_use(One, 0, vampiric));
    assert_eq!(g.tutor_bonus(One, host, vampiric, 100), 20);
}
#[test]
fn anEmptyLibraryGivesNoBonus() {
    let g = setup(&[], &["Vampiric Tutor"]);
    let vampiric = tutor(&g, 0);
    assert!(!g.tutor_has_use(One, 0, vampiric));
    assert_eq!(g.tutor_bonus(One, &g.player(One).hand[0], vampiric, 100), 0);
}
