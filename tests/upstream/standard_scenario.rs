use super::{Game, One, Player, Two, installed_card};
use forge_native::game::Outcome;
#[path = "../scenarios/airbend.rs"]
mod fixture;

#[test]
fn aangAirbendsAppaWhileDocAurlockMakesTheRecastFree() {
    let mut g = fixture::airbend_game(super::card_database(), true, false).unwrap();
    fixture::first_main_to_end(&mut g).unwrap();
    let board = &g.player(Two).battlefield;
    let tokens = board.iter().filter(|b| b.card.is_token).count();
    assert!(
        (3..=20).contains(&tokens),
        "expected a bounded airbend loop, got {tokens} tokens"
    );
    assert_eq!(
        board
            .iter()
            .filter(|b| matches!(
                b.card.name,
                "Aang, Swift Savior" | "Aang and La, Ocean's Fury"
            ))
            .count(),
        1
    );
    assert_eq!(
        board
            .iter()
            .filter(|b| b.card.name == "Appa, Steadfast Guardian")
            .count(),
        1
    );
}

#[test]
fn aangDoesNotAirbendItsOwnAppaWithoutDocAurlock() {
    let mut g = fixture::airbend_game(super::card_database(), false, false).unwrap();
    fixture::first_main_to_end(&mut g).unwrap();
    let p = g.player(Two);
    assert_eq!(
        p.battlefield
            .iter()
            .filter(|b| b.card.name == "Appa, Steadfast Guardian")
            .count(),
        1
    );
    assert!(!p.exile.iter().any(|c| c.name == "Appa, Steadfast Guardian"));
    assert!(p.hand.iter().any(|c| c.name == "Aang, Swift Savior"));
}

#[test]
fn theAirbendLoopWithBontusMonumentDrainsTheOpponentOut() {
    let mut g = fixture::airbend_game(super::card_database(), true, true).unwrap();
    fixture::first_main_to_end(&mut g).unwrap();
    assert!(
        g.outcome == Outcome::Win(Two) || g.player(One).life <= 0,
        "opponent life {}",
        g.player(One).life
    );
}

#[test]
fn springleafDrumIsOfferedToFlatMcAndCastWithSpareMana() {
    let mut g = fixture::drum_game(super::card_database()).unwrap();
    assert!(
        g.player(Two)
            .flat_mc_only_play(&g.player(Two).hand[0], true)
    );
    fixture::first_main_to_end(&mut g).unwrap();
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Springleaf Drum")
            .count(),
        1
    );
}

#[test]
fn springleafDrumIsNotAFlatMcPlayWhenFlatMcIsOff() {
    let mut ai = Player::default();
    ai.hand.push(installed_card("Springleaf Drum"));
    let g = Game::with_starting_player([Player::default(), ai], Two);
    assert!(
        !g.player(Two)
            .flat_mc_only_play(&g.player(Two).hand[0], false)
    );
}

#[test]
fn omniscienceIsNotTreatedAsAFlatMcOnlyPlay() {
    let mut ai = Player::default();
    ai.hand.push(installed_card("Omniscience"));
    let g = Game::with_starting_player([Player::default(), ai], Two);
    assert!(
        !g.player(Two)
            .flat_mc_only_play(&g.player(Two).hand[0], true)
    );
}

#[test]
fn devastatingOnslaughtCopiesMarangRiverRegentAndBouncesTheBoard() {
    let mut ai = Player::default();
    let mut opp = Player::default();
    ai.library = [
        "Forest",
        "Island",
        "Llanowar Elves",
        "Devastating Onslaught",
        "Marang River Regent",
        "Quantum Riddler",
        "Temur Battlecrier",
    ]
    .into_iter()
    .cycle()
    .take(20)
    .map(installed_card)
    .collect::<Vec<_>>()
    .into_iter()
    .rev()
    .collect();
    opp.library = vec![installed_card("Mountain"); 20];
    for _ in 0..5 {
        ai.put_in_play(installed_card("Island"));
    }
    ai.put_in_play(installed_card("Mountain"));
    ai.put_in_play(installed_card("Marang River Regent"));
    ai.battlefield.last_mut().unwrap().summoning_sick = true;
    for _ in 0..3 {
        opp.put_in_play(installed_card("Grizzly Bears"));
        opp.battlefield.last_mut().unwrap().summoning_sick = true;
    }
    ai.hand.push(installed_card("Devastating Onslaught"));
    let mut g = Game::before_first_upkeep([opp, ai], Two);
    fixture::first_main_to_end(&mut g).unwrap();
    assert_eq!(
        g.player(Two)
            .graveyard
            .iter()
            .filter(|c| c.name == "Devastating Onslaught")
            .count(),
        1
    );
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Marang River Regent")
            .count()
            >= 2
    );
}

#[test]
fn spiderManCopiesBringerFromTheGraveyardAndWipesTheBoard() {
    let (mut ai, mut opp) = (Player::default(), Player::default());
    ai.library = [
        "Forest",
        "Island",
        "Cache Grab",
        "Formidable Speaker",
        "Seasoned Cryomancer",
    ]
    .into_iter()
    .cycle()
    .take(20)
    .map(installed_card)
    .collect::<Vec<_>>()
    .into_iter()
    .rev()
    .collect();
    opp.library = vec![installed_card("Plains"); 20];
    for land in ["Swamp", "Swamp", "Island", "Island"] {
        ai.put_in_play(installed_card(land));
    }
    for _ in 0..2 {
        opp.put_in_play(installed_card("Grizzly Bears"));
        opp.battlefield.last_mut().unwrap().summoning_sick = true;
    }
    ai.graveyard
        .push(installed_card("Bringer of the Last Gift"));
    ai.hand.push(installed_card("Superior Spider-Man"));
    let mut g = Game::before_first_upkeep([opp, ai], Two);
    fixture::first_main_to_end(&mut g).unwrap();
    let count = |name| {
        [One, Two]
            .iter()
            .flat_map(|&seat| &g.player(seat).battlefield)
            .filter(|b| b.card.name == name)
            .count()
    };
    assert_eq!(count("Superior Spider-Man"), 1);
    assert_eq!(count("Grizzly Bears"), 0);
}

fn excruciator_game(spider: bool, reef: bool) -> Game<'static> {
    use forge_native::{
        deck::DeckList,
        deck_plan::{DeckPlan, Setting},
    };

    let (mut ai, mut opp) = (Player::default(), Player::default());
    let deck = DeckList::parse(
        include_str!("../../fixtures/decks/dimir_excruciator.dck"),
        |name| Ok(installed_card(name)),
    )
    .unwrap();
    ai.library = deck.main.into_iter().rev().collect();
    opp.library = vec![installed_card("Plains"); 20];
    if spider {
        for land in [
            if reef { "Restless Reef" } else { "Island" },
            "Swamp",
            "Swamp",
            "Island",
        ] {
            ai.put_in_play(installed_card(land));
        }
        ai.graveyard.push(installed_card("Doomsday Excruciator"));
        ai.hand.push(installed_card("Superior Spider-Man"));
    } else {
        for _ in 0..6 {
            ai.put_in_play(installed_card("Swamp"));
        }
        ai.hand.push(installed_card("Doomsday Excruciator"));
    }
    ai.deck_plan = DeckPlan::read(
        ai.library
            .iter()
            .chain(&ai.hand)
            .chain(&ai.graveyard)
            .chain(ai.battlefield.iter().map(|b| &b.card)),
        Setting::Auto,
    );
    Game::before_first_upkeep([opp, ai], Two)
}

#[test]
fn spiderManCopiesTheExcruciatorWhenARestlessReefIsThereToFinish() {
    let mut g = excruciator_game(true, true);
    fixture::first_main_to_end(&mut g).unwrap();
    assert_eq!(
        [One, Two]
            .into_iter()
            .flat_map(|s| &g.player(s).battlefield)
            .filter(|b| b.card.name == "Superior Spider-Man")
            .count(),
        1
    );
    assert!(g.player(Two).library.len() <= 6 && g.player(One).library.len() <= 6);
}

#[test]
fn theAiDoesNotCutTheLibrariesWithoutAFinisher() {
    let mut g = excruciator_game(true, false);
    fixture::first_main_to_end(&mut g).unwrap();
    assert!(g.player(Two).library.len() > 6 && g.player(One).library.len() > 6);
}

#[test]
fn theAiDoesNotHardCastTheExcruciatorWithoutAFinisher() {
    let mut g = excruciator_game(false, false);
    fixture::first_main_to_end(&mut g).unwrap();
    assert_eq!(
        [One, Two]
            .into_iter()
            .flat_map(|s| &g.player(s).battlefield)
            .filter(|b| b.card.name == "Doomsday Excruciator")
            .count(),
        0
    );
    assert!(g.player(Two).library.len() > 6);
}
