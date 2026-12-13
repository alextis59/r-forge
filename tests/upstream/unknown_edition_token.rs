use super::*;
use forge_native::{
    printing::PortablePrinting,
    token::{TokenArt, TokenDb},
};

#[test]
fn aCardFromAMissingEditionStillMakesItsToken() {
    let mut printing = PortablePrinting::from(
        print_database()
            .request("Najeela, the Blade-Blossom")
            .unwrap(),
    );
    assert!(TokenDb::shared().unwrap().edition("ZZQ").is_none());
    printing.edition = "ZZQ".into();
    let mut owner = Player::default();
    owner.put_in_play(printing.compile(card_database()).unwrap());
    let mut game = Game::new([Player::default(), owner]);
    let host = &game.player(Two).battlefield[0].card;
    assert_eq!(host.edition, "ZZQ");
    let script = host.typed_attack_tokens.unwrap().effect.script;
    assert_eq!(script, "w_1_1_warrior");
    let prototype = game.token_prototype(script, host.edition, Two).unwrap();
    assert!(prototype.has_type("Warrior"));
}

#[test]
fn theTokenDatabaseAnswersForAMissingEdition() {
    let db = TokenDb::shared().unwrap();
    assert!(db.edition("ZZQ").is_none());
    let paper = db
        .get("w_1_1_warrior", "ZZQ", None, &TokenArt::default(), |_| 0)
        .unwrap();
    assert!(
        forge_native::deck::Printed::read(paper.rules)
            .unwrap()
            .types
            .split_whitespace()
            .any(|ty| ty == "Warrior")
    );
}

#[test]
fn aPrintingKeepsItsEditionCodeWhenTheEditionIsMissingHere() {
    const NAME: &str = "Najeela, the Blade-Blossom";
    assert!(TokenDb::shared().unwrap().edition("ZZQ").is_none());
    let mut sent = PortablePrinting::from(print_database().request(NAME).unwrap());
    sent.edition = "ZZQ".into();
    let received: PortablePrinting =
        serde_json::from_slice(&serde_json::to_vec(&sent).unwrap()).unwrap();
    assert_eq!(received.name, NAME);
    let local = received.rules(card_database()).unwrap();
    assert_eq!(local.name, NAME);
    assert!(!local.oracle.is_empty());
    assert_eq!(local.oracle, sent.rules(card_database()).unwrap().oracle);
    assert_eq!(received.edition, "ZZQ");
}
