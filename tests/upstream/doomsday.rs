use super::{card_database, evaluation_card, player};
use forge_native::{
    ai_lists::AiLists,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Card, Game, Outcome, Phase, Player,
        Seat::One,
        doomsday::{PileCard, PilePlay, draws_through_pile, fallback_pick},
    },
};

pub(super) fn card(name: &str) -> Card<'static> {
    parse_card(card_database().get(name).unwrap()).unwrap_or_else(|_| evaluation_card(name))
}
pub(super) fn base() -> Player<'static> {
    let mut p = player();
    for (n, name) in [
        (2, "Flooded Strand"),
        (3, "Misty Rainforest"),
        (2, "Scalding Tarn"),
        (4, "Underground Sea"),
        (2, "Polluted Delta"),
        (4, "Street Wraith"),
        (2, "Thassa's Oracle"),
        (1, "Ancestral Recall"),
        (1, "Black Lotus"),
        (1, "Brainstorm"),
        (4, "Dark Ritual"),
        (2, "Daze"),
        (1, "Demonic Consultation"),
        (1, "Demonic Tutor"),
        (4, "Doomsday"),
        (3, "Flusterstorm"),
        (4, "Force of Will"),
        (1, "Gitaxian Probe"),
        (1, "Gush"),
        (1, "Mental Misstep"),
        (1, "Mox Jet"),
        (1, "Mox Sapphire"),
        (1, "Mystical Tutor"),
        (4, "Ponder"),
        (1, "Preordain"),
        (1, "Time Walk"),
        (1, "Vampiric Tutor"),
        (1, "Dig Through Time"),
        (1, "Dress Down"),
        (2, "Force of Negation"),
        (1, "Undercity Sewers"),
        (1, "Necropotence"),
    ] {
        p.library.extend(std::iter::repeat_n(card(name), n));
    }
    // Forge's library index zero is the top. The native library pops from the end.
    p.library.reverse();
    p
}
pub(super) fn setup(lands: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = base();
    for name in lands {
        p.put_in_play(card(name));
    }
    p.hand.extend(hand.iter().map(|s| card(s)));
    p
}
pub(super) const BOARD: [&str; 4] = [
    "Underground Sea",
    "Underground Sea",
    "Island",
    "Lotus Petal",
];
pub(super) fn reported(full: bool) -> Player<'static> {
    let mut p = setup(&BOARD, &["Doomsday", "Misdirection"]);
    if full {
        p.hand.extend([card("Dark Ritual"), card("Street Wraith")]);
    }
    p
}
pub(super) fn game(p: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    g
}
pub(super) fn verdict(g: &Game, name: &str, cycling: bool) -> Option<&'static str> {
    let c = g.player(One).hand.iter().find(|c| c.name == name).unwrap();
    if cycling {
        assert!(c.cycling.is_some());
    }
    g.doomsday_cast_problem(One, c, cycling)
}
fn run_main(g: &mut Game) {
    let config = forge_native::monte_carlo::Config::default();
    let policy = AiPolicy {
        attack_search: Some(config),
        spell_search: Some(config),
        decision_time: std::time::Duration::from_secs(10),
        ..AiPolicy::default()
    };
    let sessions = forge_native::ai_timeout::Sessions::default();
    while g.active == One && g.phase != Phase::End && g.outcome == Outcome::InProgress {
        play_ai_phase(g, &sessions, &[policy; 2], 42).unwrap();
    }
}
fn short(mut p: Player<'static>, n: usize) -> Player<'static> {
    p.library.truncate(n);
    p
}
fn cards(names: &[&str]) -> Vec<Card<'static>> {
    names.iter().map(|s| card(s)).collect()
}
fn fixed(top: &[&str]) -> Player<'static> {
    let mut p = setup(&["Underground Sea", "Underground Sea", "Island"], &[]);
    p.library = top.iter().rev().map(|s| card(s)).collect();
    p
}

#[test]
fn theDoomsdayListIsReadAsADoomsdayDeck() {
    assert!(game(base()).has_doomsday_plan(One));
}
#[test]
fn doomsdayIsNotCastWithoutTheOracleInHand() {
    let g = game(setup(&["Swamp"; 3], &["Doomsday"]));
    assert_eq!(verdict(&g, "Doomsday", false), Some("doomsday-not-ready"));
}
#[test]
fn doomsdayIsCastWithTheOracleInHand() {
    let g = game(setup(&["Swamp"; 3], &["Thassa's Oracle", "Doomsday"]));
    assert_eq!(verdict(&g, "Doomsday", false), None);
}
#[test]
fn doomsdayIsNotCastWithTooLittleLife() {
    let mut p = setup(&[], &["Thassa's Oracle", "Doomsday"]);
    p.life = 3;
    assert_eq!(
        verdict(&game(p), "Doomsday", false),
        Some("doomsday-not-ready")
    );
}
#[test]
fn thePileIsTheCardsThatDrawTheMost() {
    let mut p = setup(&[], &["Thassa's Oracle"]);
    let mut options = cards(&[
        "Island",
        "Dark Ritual",
        "Gitaxian Probe",
        "Ancestral Recall",
        "Gush",
        "Brainstorm",
    ]);
    p.library.extend(options.iter().cloned());
    for want in ["Ancestral Recall", "Gush", "Gitaxian Probe", "Dark Ritual"] {
        let i = fallback_pick(&p, &options).unwrap();
        assert_eq!(options.remove(i).name, want);
    }
}
#[test]
fn theOracleGoesIntoThePileWhenNoneIsInHand() {
    let mut p = base();
    let options = cards(&["Island", "Gitaxian Probe", "Thassa's Oracle"]);
    p.library.extend(options.iter().cloned());
    assert_eq!(
        options[fallback_pick(&p, &options).unwrap()].name,
        "Thassa's Oracle"
    );
}
#[test]
fn aCutLibraryWithTheOracleInHandIsAlmostTheGame() {
    let mut p = setup(&[], &["Thassa's Oracle"]);
    assert_eq!(game(p.clone()).doomsday_progress(One), 0);
    p.library.truncate(5);
    assert!(game(p.clone()).doomsday_progress(One) >= 200);
    p.hand.clear();
    assert!(game(p).doomsday_progress(One) < 0);
}
#[test]
fn theAiCastsDoomsdayWithTheOracleInHand() {
    let mut g = game(setup(
        &["Swamp", "Swamp", "Swamp", "Island", "Island"],
        &["Thassa's Oracle", "Doomsday"],
    ));
    run_main(&mut g);
    assert!(g.player(One).hand.iter().all(|c| c.name != "Doomsday"));
}
#[test]
fn theAiCastsTheOracleWithTheLibraryCut() {
    let mut g = game(short(setup(&["Island", "Island"], &["Thassa's Oracle"]), 2));
    run_main(&mut g);
    assert!(
        g.outcome == Outcome::Win(One)
            || g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Thassa's Oracle")
    );
}
#[test]
fn theAiKeepsAUsefulPileWhenDoomsdayResolves() {
    let mut g = game(setup(
        &["Swamp", "Swamp", "Swamp", "Island", "Island"],
        &["Thassa's Oracle", "Doomsday"],
    ));
    run_main(&mut g);
    let p = g.player(One);
    assert_eq!(
        p.graveyard.iter().filter(|c| c.name == "Doomsday").count(),
        1
    );
    assert_eq!(p.library.len(), 5);
    assert!(
        p.library
            .iter()
            .filter(|c| ["DOOMSDAY_DRAW", "DOOMSDAY_MANA"]
                .iter()
                .any(|k| AiLists::bundled().has(k, Some(c.name))))
            .count()
            >= 3
    );
}
#[test]
fn doomsdayIsCastWithTheOracleInTheLibraryWhenAPileDrawsThroughToIt() {
    let g = game(reported(true));
    assert!(g.doomsday_ready(One));
    assert_eq!(verdict(&g, "Doomsday", false), None);
}
#[test]
fn doomsdayIsNotCastWhenNoPileReachesTheOracle() {
    let g = game(reported(false));
    assert!(!g.doomsday_ready(One));
    assert_eq!(verdict(&g, "Doomsday", false), Some("doomsday-not-ready"));
}
#[test]
fn doomsdayIsNotCastWithoutTheBlueForTheOracle() {
    let g = game(setup(
        &["Swamp", "Swamp", "Swamp", "Lotus Petal"],
        &["Doomsday", "Street Wraith"],
    ));
    assert!(!g.doomsday_ready(One));
}
#[test]
fn doomsdayIsNotCastWithTheLifeOnlyForTheCut() {
    let mut p = reported(true);
    p.life = 4;
    assert!(!game(p).doomsday_ready(One));
}
#[test]
fn thePileIsOrderedSoThatItDrawsThroughToTheOracle() {
    let mut p = setup(
        &["Underground Sea", "Underground Sea", "Island"],
        &["Street Wraith"],
    );
    let options = cards(&[
        "Thassa's Oracle",
        "Black Lotus",
        "Dark Ritual",
        "Ancestral Recall",
        "Flusterstorm",
    ]);
    p.library.extend(options.iter().cloned());
    let order = game(p).order_doomsday_options(One, &options);
    assert_eq!(order.len(), 5);
    assert_eq!(options[order[0]].name, "Ancestral Recall");
    assert!(!matches!(
        options[order[4]].name,
        "Thassa's Oracle" | "Black Lotus"
    ));
}
#[test]
fn theFivePicksIncludeTheCardsOfTheWinningPile() {
    let g = game(reported(true));
    let p = g.player(One);
    let keep = g.doomsday_winning_pile(One).unwrap();
    assert_eq!(keep.len(), 5);
    let names = keep
        .into_iter()
        .map(|id| match id {
            PileCard::Library(depth) => p.library[p.library.len() - 1 - depth].name,
            PileCard::Graveyard(_) => unreachable!(),
        })
        .collect::<Vec<_>>();
    for name in ["Ancestral Recall", "Black Lotus", "Thassa's Oracle"] {
        assert!(names.contains(&name), "{names:?}");
    }
}
#[test]
fn aPileWithTheOracleInItIsProgressForTheEvaluator() {
    let mut p = fixed(&[
        "Flusterstorm",
        "Thassa's Oracle",
        "Black Lotus",
        "Ancestral Recall",
        "Dark Ritual",
    ]);
    p.hand.push(card("Street Wraith"));
    assert!(game(p).doomsday_progress(One) > 0);
}
#[test]
fn theAiCastsDoomsdayAndWinsTheSameTurnWithTheOracleInTheLibrary() {
    let mut g = game(reported(true));
    run_main(&mut g);
    assert!(g.player(One).hand.iter().all(|c| c.name != "Doomsday"));
    assert!(
        g.outcome == Outcome::Win(One)
            || g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Thassa's Oracle")
    );
}
#[test]
fn theWraithCyclesWhenTheLibraryIsTheCutPile() {
    let mut p = setup(&[], &["Street Wraith"]);
    p.life = 10;
    // The reference caches the deck plan before removing cards from the library.
    p.exile = p.library.split_off(5);
    let g = game(p);
    assert!(g.player(One).hand[0].cycling.is_some());
    assert_eq!(g.cycling_problem(One, 0), None);
}
#[test]
fn aLibraryOfFiveWithoutAnyWinnerStillMustNotBeDrawnDown() {
    assert!(!draws_through_pile(&short(base(), 5), 1));
}
#[test]
fn drawingThroughThePileRaisesTheEvaluatorTerm() {
    let mut g = game(fixed(&[
        "Dark Ritual",
        "Black Lotus",
        "Thassa's Oracle",
        "Mental Misstep",
        "Ancestral Recall",
    ]));
    let before = g.doomsday_progress(One);
    g.draw_with_dredge(One, None).unwrap();
    assert!(g.doomsday_progress(One) > before);
}
#[test]
fn theNextPlayOfAWinningPileIsTheWraithCycling() {
    let mut p = fixed(&[
        "Ancestral Recall",
        "Mental Misstep",
        "Thassa's Oracle",
        "Black Lotus",
        "Dark Ritual",
    ]);
    p.life = 10;
    p.hand.push(card("Street Wraith"));
    assert_eq!(
        game(p).next_doomsday_play(One, [0]),
        Some(PilePlay::Cycle(0))
    );
}
#[test]
fn noPlayIsMadeWhenThePileHasNoWinner() {
    let mut p = fixed(&[
        "Ancestral Recall",
        "Mental Misstep",
        "Dark Ritual",
        "Black Lotus",
        "Flusterstorm",
    ]);
    p.life = 10;
    p.hand.push(card("Street Wraith"));
    assert_eq!(game(p).next_doomsday_play(One, [0]), None);
}

#[test]
fn theDrawHeuristicsAllowTheDrawThroughOfTheCutPile() {
    let mut p = short(setup(&[], &["Thassa's Oracle", "Street Wraith"]), 5);
    p.life = 10;
    let g = game(p);
    assert!(g.player(One).hand[1].cycling.is_some());
    assert!(g.willing_to_cycle(One, 1));
}
