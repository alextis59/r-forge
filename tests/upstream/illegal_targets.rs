use super::card_database;
use forge_native::{
    duel::{choose_main_cast, parse_card},
    game::{
        Card, CastFrom, Game, MAX_ILLEGAL_ADDITIONS_PER_TURN, Player,
        Seat::{One, Two},
        Target,
    },
};
fn printed(name: &str) -> Card<'static> {
    parse_card(card_database().get(name).unwrap()).unwrap()
}
fn setup(hand: &[&str], board: &[&str], graveyard: &[&str], command: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    let mut q = Player::default();
    p.hand = hand.iter().map(|name| printed(name)).collect();
    for name in board {
        p.put_in_play(printed(name));
    }
    p.graveyard = graveyard.iter().map(|name| printed(name)).collect();
    p.command_zone = command.iter().map(|name| printed(name)).collect();
    q.library = vec![printed("Island"); 7];
    let mut g = Game::new([p, q]);
    g.advance().unwrap();
    g
}
fn exactly_once(g: &Game, name: &str, zone: &[Card]) {
    let stack = g.stack_cards().filter(|c| c.name == name).count();
    let total = [One, Two]
        .iter()
        .map(|&s| {
            let p = g.player(s);
            [&p.hand, &p.graveyard, &p.command_zone, &p.exile, &p.library]
                .iter()
                .flat_map(|z| z.iter())
                .filter(|c| c.name == name)
                .count()
                + p.battlefield.iter().filter(|b| b.card.name == name).count()
        })
        .sum::<usize>()
        + stack;
    assert_eq!(total, 1);
    assert_eq!(zone.iter().filter(|c| c.name == name).count(), 1);
}
fn bolt() -> Game<'static> {
    setup(&["Lightning Bolt"], &["Mountain"], &[], &[])
}
const HAND: CastFrom = CastFrom::Hand(0);

#[test]
fn spellWithoutLegalTargetGoesBackToHand() {
    let mut g = bolt();
    assert!(g.cast_from(HAND, Target::None).is_err());
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.stack_cards().count(), 0);
    exactly_once(&g, "Lightning Bolt", &g.player(One).hand);
}
#[test]
fn theManaIsGivenBack() {
    let mut g = bolt();
    assert!(g.cast_from(HAND, Target::None).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
}
#[test]
fn humanPathAlsoReturnsTheSpell() {
    let mut g = setup(&["Lightning Bolt"], &[], &[], &[]);
    assert!(g.cast_without_paying(One, 0, Target::None).is_err());
    assert_eq!(g.stack_size(), 0);
    exactly_once(&g, "Lightning Bolt", &g.player(One).hand);
    // Another legal cast can immediately use and resolve on the stack.
    g.cast_without_paying(One, 0, Two).unwrap();
    g.resolve_top().unwrap();
}
#[test]
fn cabalTherapyIsNotLostFromHand() {
    let mut g = setup(&["Cabal Therapy"], &["Swamp"], &[], &[]);
    assert!(g.cast_from(HAND, Target::None).is_err());
    assert_eq!(g.stack_size(), 0);
    exactly_once(&g, "Cabal Therapy", &g.player(One).hand);
}
#[test]
fn cabalTherapyFlashbackGoesBackToTheGraveyard() {
    let mut g = setup(&[], &["Runeclaw Bear"], &["Cabal Therapy"], &[]);
    assert!(g.player(One).graveyard[0].flashback_sacrifice);
    let from = CastFrom::Flashback {
        index: 0,
        sacrifice: g.player(One).battlefield[0].id,
    };
    assert!(g.cast_from(from, Target::None).is_err());
    assert_eq!(g.stack_size(), 0);
    exactly_once(&g, "Cabal Therapy", &g.player(One).graveyard);
}
#[test]
fn aCommanderGoesBackToTheCommandZone() {
    let mut g = setup(&[], &[], &[], &["Lightning Bolt"]);
    assert!(g.cast_from(CastFrom::Command(0), Target::None).is_err());
    assert_eq!(g.stack_size(), 0);
    exactly_once(&g, "Lightning Bolt", &g.player(One).command_zone);
}
#[test]
fn anAbilityThatCannotBeAddedDoesNotTakeItsSourceAway() {
    let mut g = setup(&[], &["Prodigal Pyromancer"], &[], &[]);
    let b = &g.player(One).battlefield[0];
    let id = b.id;
    assert!(b.card.tap_damage.is_some() && !b.summoning_sick);
    assert!(g.activate_damage(One, id, Target::None).is_err());
    assert_eq!(g.stack_size(), 0);
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Prodigal Pyromancer")
            .count(),
        1
    );
}
#[test]
fn theAiChecksTheTargetsBeforePayingAndDoesNotTryAgain() {
    let mut g = bolt();
    assert!(g.try_ai_cast(HAND, |_| Target::None).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    exactly_once(&g, "Lightning Bolt", &g.player(One).hand);
    assert!(g.ai_failed_to_cast(HAND));
    assert_eq!(choose_main_cast(&g), None);
}
#[test]
fn aCastAbandonedAfterTheSpellLeftTheHandGoesBack() {
    let mut g = bolt();
    assert!(g.try_ai_cast(HAND, |_| Target::None).is_err());
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.stack_cards().count(), 0);
    exactly_once(&g, "Lightning Bolt", &g.player(One).hand);
}
#[test]
fn aLegalTargetedCastStillWorksWithTheSafetyNet() {
    let mut g = bolt();
    g.try_ai_cast(HAND, |_| Two.into()).unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(
        g.stack_cards()
            .filter(|c| c.name == "Lightning Bolt")
            .count(),
        1
    );
}
#[test]
fn aRollbackSnapshotPutsTheGameBack() {
    let mut g = bolt();
    let mark = g.mark_for_rollback();
    assert!(mark.is_some());
    g.cast_from(HAND, Two).unwrap();
    g.resolve_top().unwrap();
    exactly_once(&g, "Lightning Bolt", &g.player(One).graveyard);
    assert!(g.player(One).battlefield[0].tapped);
    assert!(g.rollback_to(mark));
    assert!(!g.player(One).battlefield[0].tapped);
    exactly_once(&g, "Lightning Bolt", &g.player(One).hand);
    assert_eq!(g.player(Two).life, 20);
}
#[test]
fn noSnapshotIsTakenWhenUndoIsOff() {
    let mut g = bolt();
    g.set_undo_enabled(false);
    assert!(g.mark_for_rollback().is_none());
    assert!(!g.rollback_to(None));
}
#[test]
fn theFailureCountStartsOverEachTurn() {
    let mut g = setup(&["Lightning Bolt"], &[], &[], &[]);
    for _ in 0..MAX_ILLEGAL_ADDITIONS_PER_TURN {
        assert!(g.cast_from(HAND, Target::None).is_err());
    }
    assert!(g.repeatedly_failed_to_add(HAND));
    while g.turn < 3 {
        g.advance().unwrap();
    }
    assert!(!g.repeatedly_failed_to_add(HAND));
}
