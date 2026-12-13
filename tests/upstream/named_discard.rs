use super::{card_database, evaluation_card, installed_card, player};
use forge_native::{
    duel::{choose_main_cast, parse_card},
    game::{
        Card, CastFrom, Game, GameLogVerbosity, Phase,
        Seat::{One, Two},
        Target,
    },
};
fn fixture_card(name: &str) -> Card<'static> {
    parse_card(card_database().get(name).unwrap()).unwrap_or_else(|_| evaluation_card(name))
}
fn game(hand: &[&str], opposing_hand: &[&str], library: &[(&str, usize)]) -> Game<'static> {
    let mut p = player();
    let mut q = player();
    p.put_in_play(installed_card("Swamp"));
    p.hand.push(installed_card("Cabal Therapy"));
    p.hand.extend(hand.iter().map(|s| fixture_card(s)));
    q.hand = opposing_hand.iter().map(|s| fixture_card(s)).collect();
    for &(name, n) in library {
        q.library.extend(std::iter::repeat_n(fixture_card(name), n));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn name(g: &Game<'static>, target: forge_native::game::Seat) -> Option<&'static str> {
    g.named_discard_name(One, Some(&g.player(One).hand[0]), Target::Player(target))
}
#[test]
fn bridgeFromBelowInHandIsNamedAgainstItself() {
    let g = game(&["Bridge from Below", "Lightning Bolt"], &[], &[]);
    assert_eq!(name(&g, One), Some("Bridge from Below"));
    assert_eq!(
        g.named_discard_target(One, CastFrom::Hand(0)),
        Some(Target::Player(One))
    );
}
#[test]
fn aCardWithDiscardMeIsNamedAgainstItself() {
    let mut p = player();
    p.put_in_play(installed_card("Swamp"));
    p.hand.push(installed_card("Cabal Therapy"));
    let mut bolt = installed_card("Lightning Bolt");
    let script = format!("{}\nSVar:DiscardMe:5\n", bolt.script);
    bolt.script = &script;
    p.hand.extend([bolt, fixture_card("Brainstorm")]);
    let g = Game::new([p, player()]);
    assert_eq!(
        g.named_discard_name(One, Some(&g.player(One).hand[0]), Target::Player(One)),
        Some("Lightning Bolt")
    );
}
#[test]
fn anOrdinaryHandIsNotThrownAwayByItself() {
    let g = game(&["Lightning Bolt", "Brainstorm"], &[], &[]);
    assert_eq!(name(&g, One), None);
}
#[test]
fn aCardSeenRevealedInTheHandIsTheOneNamed() {
    let mut g = game(
        &[],
        &["Lightning Bolt", "Lightning Bolt", "Island"],
        &[("Counterspell", 4)],
    );
    g.remember_revealed_in_hand(One, Two, 0).unwrap();
    assert_eq!(name(&g, Two), Some("Lightning Bolt"));
    assert_eq!(
        g.named_discard_target(One, CastFrom::Hand(0)),
        Some(Target::Player(Two))
    );
    g.cast_main(0, Two).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).hand.len(), 1);
    assert_eq!(
        g.player(Two)
            .graveyard
            .iter()
            .filter(|c| c.name == "Lightning Bolt")
            .count(),
        2
    );
}
#[test]
fn withNothingSeenTheMostCommonNonlandCardOfTheirDeckIsNamed() {
    let g = game(
        &[],
        &["Brainstorm", "Island"],
        &[("Counterspell", 4), ("Brainstorm", 2), ("Island", 6)],
    );
    assert_eq!(name(&g, Two), Some("Counterspell"));
}
#[test]
fn anEmptyOrSingleCardHandIsNotWorthIt() {
    for hand in [
        &[][..],
        &["Brainstorm"][..],
        &["Brainstorm", "Lightning Bolt"][..],
    ] {
        let g = game(&[], hand, &[]);
        assert_eq!(
            g.named_discard_target(One, CastFrom::Hand(0)).is_some(),
            hand.len() >= 2
        );
    }
}
#[test]
fn theHeuristicsNowApproveCabalTherapyAgainstAHandOfSeveralCards() {
    let g = game(&[], &["Brainstorm", "Lightning Bolt", "Island"], &[]);
    assert_eq!(choose_main_cast(&g), Some(CastFrom::Hand(0)));
}
#[test]
fn theNameTheAiChoseIsInTheLogAtTheDefaultVerbosity() {
    let mut g = game(&["Bridge from Below", "Lightning Bolt"], &[], &[]);
    g.cast_main(0, One).unwrap();
    g.resolve_top().unwrap();
    assert!(
        g.game_log(GameLogVerbosity::default())
            .any(|e| e.message().contains("names Bridge from Below"))
    );
}
#[test]
fn cabalTherapyInHandDoesNotMakeTheAiAimItAtItself() {
    let g = game(&["Lightning Bolt"], &[], &[]);
    assert_eq!(g.self_discard_name(One, Some(&g.player(One).hand[0])), None);
    assert!(g.named_discard_target(One, CastFrom::Hand(0)).is_none());
}
#[test]
fn aBlindGuessNamesAnImportantNonlandCardOfTheOpponent() {
    let g = game(
        &[],
        &["Island", "Island"],
        &[("Island", 6), ("Thassa's Oracle", 1), ("Balustrade Spy", 2)],
    );
    assert!(matches!(
        name(&g, Two),
        Some("Thassa's Oracle" | "Balustrade Spy")
    ));
}
#[test]
fn theGuardRefusesTherapyAimedAtTheAiWithNothingToNameButNotAtTheOpponent() {
    let g = game(&["Lightning Bolt"], &[], &[]);
    assert_eq!(
        g.named_discard_problem(One, CastFrom::Hand(0), One.into()),
        Some("named-discard-self")
    );
    assert_eq!(
        g.named_discard_problem(One, CastFrom::Hand(0), Two.into()),
        None
    );
}
