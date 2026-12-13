use super::card_database;
use forge_native::duel::parse_card;
use forge_native::game::{
    CastFrom, Game, Phase, Player,
    Seat::{One, Two},
    Target,
};

const SPELL: CastFrom = CastFrom::Hand(0);
fn fixture() -> Game<'static> {
    let card = |name| parse_card(card_database().get(name).unwrap()).unwrap();
    let mut ai = Player::default();
    let mut opponent = Player::default();
    ai.hand.push(card("Lightning Bolt"));
    ai.put_in_play(card("Mountain"));
    ai.library = vec![card("Island"); 20];
    opponent.library = ai.library.clone();
    let mut g = Game::new([ai, opponent]);
    while g.phase != Phase::Main2 {
        g.advance().unwrap();
    }
    g
}
fn returned(g: &Game, count: u8) {
    let p = g.player(One);
    assert_eq!(
        p.hand.iter().filter(|c| c.name == "Lightning Bolt").count(),
        1
    );
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.stack_cards().count(), 0);
    assert!(!p.battlefield[0].tapped);
    assert_eq!(p.hand[0].illegal_additions(g.turn), count);
    assert!(g.ai_failed_to_cast(SPELL));
}

#[test]
fn aiRollbackSnapshotIsOff() {
    let mut g = fixture();
    assert!(g.try_ai_cast(SPELL, |_| Target::None).is_err());
    assert_eq!(g.undo_marks_taken(), 0);
    let mut g = fixture();
    g.try_ai_cast(SPELL, |_| Two.into()).unwrap();
    assert_eq!(g.undo_marks_taken(), 0);
    assert!(g.mark_for_rollback().is_some());
    assert_eq!(g.undo_marks_taken(), 1);
}
#[test]
fn normalCastStillWorks() {
    let mut g = fixture();
    g.try_ai_cast(SPELL, |_| Two.into()).unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(g.player(One).hand.is_empty());
    assert!(g.player(One).battlefield[0].tapped);
    let card = g.stack_cards().next().unwrap();
    assert_eq!(card.illegal_additions(g.turn), 0);
    assert!(!card.failed_ai_cast(g.turn));
}
#[test]
fn noTargetsMeansNothingIsPaidAndTheAiRemembers() {
    let mut g = fixture();
    assert!(g.try_ai_cast(SPELL, |_| Target::None).is_err());
    returned(&g, 0);
    assert!(
        g.try_ai_cast(SPELL, |_| panic!("failed cast reconsidered"))
            .is_err()
    );
    returned(&g, 0);
}
#[test]
fn deferredTargetChoiceThatFindsNothingReturnsTheSpell() {
    let mut g = fixture();
    assert!(g.try_ai_cast(SPELL, |_| Target::None).is_err());
    returned(&g, 0);
}
#[test]
fn targetsThatTurnIllegalWhilePayingGiveEverythingBack() {
    let mut g = fixture();
    let mut taps = 0;
    assert!(
        g.try_ai_cast_observing_payment(
            SPELL,
            |_| Two.into(),
            |land, target| {
                assert!(land.tapped && land.card.name == "Mountain");
                taps += 1;
                *target = Target::None;
            }
        )
        .is_err()
    );
    assert!(taps > 0);
    returned(&g, 1);
}
