//! Equivalent boards, spells and assertions to Forge's FlatMonteCarloPactGuardTest.
use super::{card_database, installed_card, player};
use forge_native::{
    deck::Printed,
    duel::parse_card,
    game::{Card, Game, Phase, Seat::Two},
};

fn read_face(name: &str) -> Card<'static> {
    let rules = card_database().get(name).unwrap();
    let face = rules
        .split("\nALTERNATE")
        .find(|f| f.lines().any(|l| l.strip_prefix("Name:") == Some(name)))
        .unwrap();
    parse_card(face).unwrap_or_else(|_| {
        let info = Printed::read(face.trim_start()).unwrap();
        Card {
            types: info.types,
            script: info.script,
            colors: info.front_colors().unwrap(),
            ..Card::plain(info.name)
        }
    })
}
fn board(
    spell: &str,
    permanents: &[&str],
    hand: &[&str],
    library: &[&str],
    phase: Phase,
) -> Game<'static> {
    let mut ai = player();
    for name in permanents {
        ai.put_in_play(read_face(name));
    }
    ai.hand.extend(hand.iter().map(|s| read_face(s)));
    ai.library.extend(library.iter().map(|s| read_face(s)));
    ai.hand.push(installed_card(spell));
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = phase;
    g
}
fn problem(g: &Game, plan: bool) -> Option<&'static str> {
    g.pact_problem(Two, g.player(Two).hand.last().unwrap(), plan)
}
fn main2(spell: &str, board_cards: &[&str]) -> Option<&'static str> {
    problem(&board(spell, board_cards, &[], &[], Phase::Main2), false)
}
const NEGATION: &str = "Pact of Negation";
const BLACK: &str = "Slaughter Pact";
const GREEN: &str = "Summoner's Pact";
#[test]
fn thePactCostIsReadFromTheScript() {
    for (s, c) in [
        (NEGATION, Some("3 U U")),
        (BLACK, Some("2 B")),
        ("Lightning Bolt", None),
    ] {
        let g = board(s, &[], &[], &[], Phase::Main2);
        assert_eq!(g.player(Two).hand[0].pact_cost().map(|p| p.printed()), c);
    }
}
#[test]
fn aPactIsRefusedWithTooFewLands() {
    assert_eq!(main2(NEGATION, &["Island"; 3]), Some("pact-unpayable"));
}
#[test]
fn aPactIsRefusedWithoutTheColor() {
    assert_eq!(main2(NEGATION, &["Mountain"; 6]), Some("pact-unpayable"));
}
#[test]
fn aPactIsAllowedWhenTheCostCanBePaid() {
    assert_eq!(
        main2(NEGATION, &["Island", "Island", "Island", "Swamp", "Swamp"]),
        None
    );
}
#[test]
fn oneShotManaDoesNotPayForThePact() {
    assert_eq!(
        main2(
            NEGATION,
            &[
                "Island",
                "Island",
                "Island",
                "Lotus Petal",
                "Lion's Eye Diamond"
            ]
        ),
        Some("pact-unpayable")
    );
}
#[test]
fn aBlackPactIsRefusedWithOnlyIslands() {
    assert_eq!(main2(BLACK, &["Island"; 5]), Some("pact-unpayable"));
}
#[test]
fn aPactIsAllowedWhenTheLandDropIsStillToCome() {
    assert_eq!(
        problem(
            &board(BLACK, &["Swamp"; 2], &["Swamp"], &[], Phase::Main1),
            false
        ),
        None
    );
}
#[test]
fn summonersPactWithAChromeMoxAndOneLandIsRefused() {
    let g = board(
        GREEN,
        &["Chrome Mox", "Valakut Stoneforge"],
        &[],
        &[
            "Tendrils of Agony",
            "Infernal Tutor",
            "Dark Ritual",
            "Cabal Ritual",
            "Elvish Spirit Guide",
        ],
        Phase::Main1,
    );
    for plan in [true, false] {
        assert_eq!(problem(&g, plan), Some("pact-unpayable"));
    }
}
#[test]
fn summonersPactWithTwoGemstoneMinesAndABlackLandIsRefused() {
    assert_eq!(
        problem(
            &board(
                GREEN,
                &["Gemstone Mine", "Gemstone Mine", "Vault of Whispers"],
                &[],
                &[],
                Phase::Main1
            ),
            false
        ),
        Some("pact-unpayable")
    );
}
