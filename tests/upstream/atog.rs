use super::installed_card;
use forge_native::game::{
    Game, Phase, Player, Seat::Two, card_identity::PlayerZone, madness::Outlet,
};

fn deck(atogs: usize, mongrels: usize, spells: usize) -> Game<'static> {
    let mut ai = Player::default();
    for (name, count) in [
        ("Psychatog", atogs),
        ("Wild Mongrel", mongrels),
        ("Giant Growth", spells),
    ] {
        ai.library
            .extend(std::iter::repeat_n(installed_card(name), count));
    }
    let mut game = Game::with_starting_player([Player::default(), ai], Two);
    game.phase = Phase::Main1;
    game.turn = 5;
    game
}
fn standard() -> Game<'static> {
    deck(2, 1, 10)
}
fn put(g: &mut Game<'static>, name: &str, count: usize, zone: PlayerZone) {
    for _ in 0..count {
        g.add_card_to_zone(Two, zone, installed_card(name));
    }
}
#[test]
fn atogDeckIsRecognised() {
    let g = standard();
    assert_eq!(g.player(Two).deck_plan.engines.atog.strength, 58);
}
#[test]
fn twoAtogsAreNotAnAtogDeck() {
    assert_eq!(
        deck(2, 0, 12).player(Two).deck_plan.engines.atog.strength,
        0
    );
}
#[test]
fn tooFewInstantsAndSorceriesAreNoAtogDeck() {
    assert_eq!(deck(3, 0, 9).player(Two).deck_plan.engines.atog.strength, 0);
}
#[test]
fn anAtogDeckIsNotAMadnessDeck() {
    assert!(standard().madness_plan(Two).is_none());
}
#[test]
fn aFullGraveyardIsWorthMoreTheCloserTheAtogIs() {
    let mut g = standard();
    put(&mut g, "Giant Growth", 6, PlayerZone::Graveyard);
    assert_eq!(g.combo_progress(Two), 12);
    put(&mut g, "Psychatog", 1, PlayerZone::Hand);
    assert_eq!(g.combo_progress(Two), 36);
    put(&mut g, "Psychatog", 1, PlayerZone::Battlefield);
    assert_eq!(g.combo_progress(Two), 66);
}
#[test]
fn anEmptyGraveyardIsWorthNothing() {
    let mut g = standard();
    put(&mut g, "Psychatog", 1, PlayerZone::Battlefield);
    assert_eq!(g.combo_progress(Two), 0);
}
#[test]
fn graveyardValueStopsGrowingAtTwelveCards() {
    let mut g = standard();
    put(&mut g, "Psychatog", 1, PlayerZone::Battlefield);
    put(&mut g, "Giant Growth", 12, PlayerZone::Graveyard);
    assert_eq!(g.combo_progress(Two), 120);
    put(&mut g, "Giant Growth", 8, PlayerZone::Graveyard);
    assert_eq!(g.combo_progress(Two), 120);
}
#[test]
fn cardsInHandAreFuelWhileTheAtogIsOut() {
    let mut g = standard();
    put(&mut g, "Psychatog", 1, PlayerZone::Battlefield);
    put(&mut g, "Giant Growth", 2, PlayerZone::Graveyard);
    assert_eq!(g.combo_progress(Two), 20);
    put(&mut g, "Giant Growth", 3, PlayerZone::Hand);
    assert_eq!(g.combo_progress(Two), 38);
}
#[test]
fn theAtogsDiscardAbilityIsNoFuelPlay() {
    let mut g = standard();
    put(&mut g, "Psychatog", 1, PlayerZone::Battlefield);
    put(&mut g, "Giant Growth", 1, PlayerZone::Hand);
    let body = &g.player(Two).battlefield[0];
    assert!(body.card.discard_pump.is_some());
    assert!(
        g.outlet_fuel_discards(Two, Outlet::Permanent(body.id))
            .is_empty()
    );
}
#[test]
fn atogFuelIsNotProtectedFromDiscard() {
    let mut g = standard();
    put(&mut g, "Giant Growth", 1, PlayerZone::Hand);
    assert_eq!(g.unprotected_hand_for_discard(Two), [0]);
    put(&mut g, "Psychatog", 1, PlayerZone::Hand);
    assert_eq!(g.unprotected_hand_for_discard(Two), [0, 1]);
}
