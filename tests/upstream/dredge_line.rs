use super::{evaluation_card, installed_card, player};
use forge_native::game::{
    Player,
    dredge::{DredgePlan, is_hand_discard_mana},
};

fn deal() -> (Player<'static>, DredgePlan) {
    let mut p = player();
    let deck = forge_native::deck::DeckList::parse(
        include_str!("../../fixtures/decks/led_dredge.dck"),
        |name| Ok(installed_card(name)),
    )
    .unwrap();
    assert_eq!(deck.main.len(), 60);
    p.library.extend(deck.main);
    let plan = DredgePlan::detect(p.library.iter().map(|c| (c.name, c.types, c.script)));
    (p, plan)
}
#[test]
fn ledDredgeIsReadAsADredgeDeck() {
    assert!(deal().1.active());
}
#[test]
fn theDiamondIsAManaAbilityThatDiscardsTheHandAndPetalIsNot() {
    for (name, expected) in [("Lion's Eye Diamond", true), ("Lotus Petal", false)] {
        let c = evaluation_card(name);
        assert_eq!(
            c.script
                .lines()
                .filter(|l| l.starts_with("A:"))
                .any(is_hand_discard_mana),
            expected
        );
    }
}
#[test]
fn theWholeSetupIsWorthMoreThanPartOfIt() {
    let (mut p, plan) = deal();
    assert!(plan.active());
    p.hand.push(evaluation_card("Golgari Grave-Troll"));
    let dredger_only = plan.graveyard_value(&p);
    p.hand.push(evaluation_card("Breakthrough"));
    let with_refill = plan.graveyard_value(&p);
    p.put_in_play(evaluation_card("Lion's Eye Diamond"));
    let complete = plan.graveyard_value(&p);
    assert!(complete > with_refill && with_refill > dredger_only);
}
#[test]
fn theDiamondInPlayIsWorthMoreThanTheOneInHand() {
    let (mut p, plan) = deal();
    p.hand
        .extend(["Golgari Grave-Troll", "Breakthrough", "Lion's Eye Diamond"].map(evaluation_card));
    let in_hand = plan.graveyard_value(&p);
    let diamond = p.hand.pop().unwrap();
    p.put_in_play(diamond);
    assert!(plan.graveyard_value(&p) > in_hand);
}

use forge_native::game::{Game, Seat::One, Target};

fn line_game(in_hand: &[&str], diamond: bool) -> Game<'static> {
    let (mut p, _) = deal();
    p.hand
        .extend(in_hand.iter().map(|name| installed_card(name)));
    if diamond {
        p.put_in_play(installed_card("Lion's Eye Diamond"));
    }
    p.put_in_play(installed_card("Island"));
    let mut g = Game::new([p, player()]);
    g.advance().unwrap();
    g
}
fn line_response(g: &Game) -> Option<u64> {
    let (.., plan) = deal();
    plan.response(g, One)
}
#[test]
fn theDiamondIsNotCrackedWithNothingOnTheStack() {
    let g = line_game(&["Golgari Grave-Troll", "Breakthrough"], true);
    assert_eq!(line_response(&g), None);
}
#[test]
fn theDiamondIsCrackedWithBreakthroughOnTheStack() {
    let mut g = line_game(&["Golgari Grave-Troll", "Narcomoeba", "Breakthrough"], true);
    let id = g.player(One).battlefield[0].id;
    g.cast_main(2, Target::None).unwrap();
    assert_eq!(line_response(&g), Some(id));
}
#[test]
fn theDiamondIsNotCrackedWithoutADredgerOrWithoutAnythingToDump() {
    let mut g = line_game(&["Island", "Breakthrough"], true);
    g.cast_main(1, Target::None).unwrap();
    assert_eq!(line_response(&g), None);
}
#[test]
fn breakthroughIsHeldBackUntilTheLineIsComplete() {
    let (mut p, plan) = deal();
    let breakthrough = installed_card("Breakthrough");
    p.hand.push(breakthrough.clone());
    assert!(plan.must_wait(&p, &breakthrough));
    p.hand.push(installed_card("Golgari Grave-Troll"));
    assert!(plan.must_wait(&p, &breakthrough));
    p.put_in_play(installed_card("Lion's Eye Diamond"));
    assert!(!plan.must_wait(&p, &breakthrough));
}
#[test]
fn theGuardRefusesBreakthroughUntilTheLineIsComplete() {
    for (hand, diamond, expected) in [
        (&["Breakthrough"][..], false, Some("dredge-line-incomplete")),
        (
            &["Breakthrough", "Golgari Grave-Troll"][..],
            false,
            Some("dredge-line-incomplete"),
        ),
        (&["Breakthrough", "Golgari Grave-Troll"][..], true, None),
    ] {
        let g = line_game(hand, diamond);
        assert_eq!(g.dredge_cast_problem(One, &g.player(One).hand[0]), expected);
    }
}
