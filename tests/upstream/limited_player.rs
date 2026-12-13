use forge_native::{
    limited_player::LimitedPlayer,
    recognizer::Section::{Main, Sideboard},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Paper(&'static str);
impl AsRef<str> for Paper {
    fn as_ref(&self) -> &str {
        self.0
    }
}
#[test]
fn exchangeChoicesIncludeMainAndSideboard() {
    let mut player = LimitedPlayer::default();
    let main = Paper("Main card");
    let side = Paper("Sideboard card");
    player.sections.insert(Main, vec![main, main]);
    player.sections.insert(Sideboard, vec![side]);
    for offer in [None, Some(&side)] {
        assert_eq!(
            player.choose_exchange_card(offer, |asked, cards| {
                assert_eq!(asked, offer);
                assert_eq!(cards.len(), 3);
                assert!(cards.contains(&&main) && cards.contains(&&side));
                cards.iter().position(|&&c| c == main)
            }),
            Some(main)
        );
    }
}
#[test]
fn cancellingBrokerDoesNotRequestOffersOrChangeDecks() {
    let mut players = [LimitedPlayer::default(), LimitedPlayer::default()];
    let (main, offer) = (Paper("Main card"), Paper("Offer"));
    players[0].sections.insert(Main, vec![main]);
    players[1].sections.insert(Sideboard, vec![offer]);
    players[0].brokers = 1;
    LimitedPlayer::activate_brokers(
        &mut players,
        0,
        |seat, c, _| {
            assert_eq!(seat, 0);
            assert!(c.is_none());
            None
        },
        |_, _| panic!("no revealed card"),
    )
    .unwrap();
    assert_eq!(players[0].brokers, 0);
    assert_eq!(players[0].sections[&Main], [main]);
    assert_eq!(players[1].sections[&Sideboard], [offer]);
}
#[test]
fn acceptedTradePreservesOtherCardsAndCreatesSideboards() {
    let (exchange, offer, retained) = (
        Paper("Exchange card"),
        Paper("Offer"),
        Paper("Retained card"),
    );
    for source in [Main, Sideboard] {
        for other in [Main, Sideboard] {
            let mut player = LimitedPlayer::default();
            let mut peer = LimitedPlayer::default();
            player.sections.entry(source).or_default().push(exchange);
            peer.sections.entry(other).or_default().push(offer);
            player
                .sections
                .entry(Main)
                .or_default()
                .extend([retained; 2]);
            peer.sections.entry(Main).or_default().push(retained);
            player.exchange(&exchange, &mut peer, &offer).unwrap();
            assert!(!player.sections.values().flatten().any(|c| *c == exchange));
            assert!(!peer.sections.values().flatten().any(|c| *c == offer));
            assert_eq!(player.sections[&Sideboard], [offer]);
            assert_eq!(peer.sections[&Sideboard], [exchange]);
            assert_eq!(player.sections[&Main], [retained, retained]);
            assert_eq!(peer.sections[&Main], [retained]);
            assert_eq!(player.sections.values().flatten().count(), 3);
            assert_eq!(peer.sections.values().flatten().count(), 2);
        }
    }
}
