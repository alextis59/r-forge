use super::*;
use forge_native::{combo_catalog::Catalog, game::Destination};
fn game(cards: &[&str]) -> Game<'static> {
    let mut opp = player();
    for n in cards {
        opp.put_in_play(evaluation_card(n));
    }
    Game::new([player(), opp])
}
#[test]
fn keyCardsAndPiecesHaveTheirWeightAndOtherCardsNone() {
    let cat = Catalog::bundled();
    for (n, w) in [
        ("Time Vault", 60),
        ("Dark Ritual", 20),
        ("Grizzly Bears", 0),
    ] {
        assert_eq!(cat.weight(&evaluation_card(n)), w);
    }
}
#[test]
fn aKeyCardOnTheBattlefieldIsAThreatAndLeavingItRemovesTheThreat() {
    let cat = Catalog::bundled();
    assert_eq!(cat.threat(&game(&[]), One), 0);
    let mut g = game(&["Time Vault"]);
    assert_eq!(cat.threat(&g, One), 60);
    assert_eq!(cat.anti_combo_term(&g, One), -60);
    g.move_from_battlefield(Two, 0, Destination::Graveyard)
        .unwrap();
    assert_eq!(cat.threat(&g, One), 24);
    g.exile_from_graveyard(Two, 0).unwrap();
    assert_eq!(cat.threat(&g, One), 0);
}
#[test]
fn twoKeysAreMoreThanTheSumAndTheThreatIsCapped() {
    let cat = Catalog::bundled();
    let mut names = vec!["Time Vault", "Doomsday"];
    assert_eq!(cat.threat(&game(&names), One), 180);
    names.extend(["Oath of Druids"; 6]);
    assert_eq!(cat.threat(&game(&names), One), 300);
}
#[test]
fn whatIsInTheHandOrTheLibraryOfTheOpponentIsNotSeen() {
    let mut opp = player();
    opp.hand.push(evaluation_card("Time Vault"));
    opp.library.push(evaluation_card("Doomsday"));
    assert_eq!(
        Catalog::bundled().threat(&Game::new([player(), opp]), One),
        0
    );
}
#[test]
fn theAisOwnKeyCardsAreNotATarget() {
    let (mut ai, mut opp) = (player(), player());
    for p in [&mut ai, &mut opp] {
        p.put_in_play(evaluation_card("Time Vault"));
    }
    let g = Game::new([ai, opp]);
    let cat = Catalog::bundled();
    assert_eq!(
        cat.target_rank(&g, One, One, &g.player(One).battlefield[0].card),
        0
    );
    assert!(cat.target_rank(&g, One, Two, &g.player(Two).battlefield[0].card) > 5000);
    assert_eq!(cat.threat(&g, One), 60);
}
#[test]
fn theMostDangerousCardComesFirst() {
    let g = game(&["Dark Ritual", "Oath of Druids"]);
    assert_eq!(
        Catalog::bundled().threats(&g, One)[0].name,
        "Oath of Druids"
    );
}
#[test]
fn anAiOwnedDonateMePermanentGivenToAnOpponentIsNotAnOpponentThreat() {
    let mut opp = player();
    let mut c = evaluation_card("Illusions of Grandeur");
    c.owner = Some(One);
    opp.put_in_play(c);
    let g = Game::new([player(), opp]);
    let cat = Catalog::bundled();
    let gift = &g.player(Two).battlefield[0].card;
    assert_eq!(gift.owner, Some(One));
    assert!(gift.gifted_to(One, Two));
    assert_eq!(cat.threat(&g, One), 0);
    assert!(cat.target_rank(&g, One, Two, gift) > 10000);
    assert_eq!(cat.visible_threat(&g, One), 0);
}
#[test]
fn anOpponentOwnedIllusionsIsStillAThreat() {
    assert_eq!(
        Catalog::bundled().threat(&game(&["Illusions of Grandeur"]), One),
        60
    );
}
