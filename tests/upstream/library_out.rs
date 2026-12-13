use super::{
    FlatMonteCarloOopsSpyTest::{deck, informer_target},
    installed_card, player,
};
use forge_native::game::{
    LibraryOutPlan,
    Seat::{One, Two},
};
#[test]
fn oopsIsReadAsALibraryOutDeck() {
    let p = deck();
    assert!(LibraryOutPlan::detect(&p.library).active());
}
#[test]
fn aSmallLibraryIsPenalisedWhenTheWinnerCannotComeBack() {
    let mut p = deck();
    let plan = LibraryOutPlan::detect(&p.library);
    p.library.truncate(4);
    assert!(plan.score(&p) < 0);
}
#[test]
fn theOracleInTheGraveyardWithDreadReturnInHandIsNotPenalised() {
    let mut p = deck();
    let plan = LibraryOutPlan::detect(&p.library);
    p.library.truncate(4);
    let without = plan.score(&p);
    p.graveyard.push(installed_card("Thassa's Oracle"));
    p.hand.push(installed_card("Dread Return"));
    assert!(plan.score(&p) > without);
}
#[test]
fn theOracleInHandRewardsAnEmptierLibrary() {
    let mut p = deck();
    let plan = LibraryOutPlan::detect(&p.library);
    p.hand.push(installed_card("Thassa's Oracle"));
    p.library.truncate(20);
    let full = plan.score(&p);
    p.library.truncate(8);
    assert!(plan.score(&p) > full);
}
#[test]
fn undercityInformerAimsAtItsOwnerInALibraryOutDeck() {
    assert_eq!(informer_target(deck()), One);
}
#[test]
fn undercityInformerStillAimsAtTheOpponentInAnOrdinaryDeck() {
    let mut p = player();
    p.library = vec![installed_card("Island"); 24];
    assert_eq!(informer_target(p), Two);
}
