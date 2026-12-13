use super::{card_database, evaluation_card, installed_card, player};
use forge_native::{
    duel::{choose_main_cast, parse_card},
    game::{
        CastFrom, Game, LibraryOutPlan, Phase, Player,
        Seat::{One, Two},
    },
};
pub(super) fn deck() -> Player<'static> {
    let mut p = player();
    for (name, n) in [
        ("Balustrade Spy", 4),
        ("Undercity Informer", 1),
        ("Thassa's Oracle", 1),
        ("Narcomoeba", 4),
        ("Dread Return", 4),
        ("Bridge from Below", 4),
        ("Cabal Therapy", 4),
        ("Lotus Petal", 4),
        ("Dark Ritual", 4),
        ("Elvish Spirit Guide", 4),
        ("Simian Spirit Guide", 4),
        ("Poxwalkers", 4),
        ("Tireless Tracker", 1),
        ("Street Wraith", 3),
        ("Lion's Eye Diamond", 4),
    ] {
        let c = parse_card(card_database().get(name).unwrap())
            .unwrap_or_else(|_| evaluation_card(name));
        p.library.extend(std::iter::repeat_n(c, n));
    }
    p
}
fn exile(p: &mut Player<'static>, name: &str) {
    p.exile.extend(p.library.extract_if(.., |c| c.name == name));
}
pub(super) fn informer_target(mut p: Player<'static>) -> forge_native::game::Seat {
    p.put_in_play(installed_card("Undercity Informer"));
    let g = Game::new([p, player()]);
    let host = &g.player(One).battlefield.last().unwrap().card;
    assert!(host.sacrifice_to_mill.is_some());
    g.mill_outlet_target(One, host)
}
#[test]
fn withTheOracleInHandTheMillAimsAtItself() {
    let mut p = deck();
    p.hand.push(installed_card("Thassa's Oracle"));
    assert_eq!(informer_target(p), One);
}
#[test]
fn withTheOracleInTheLibraryAndTheFlashbackLineItAimsAtItself() {
    assert_eq!(informer_target(deck()), One);
}
#[test]
fn withoutTheOracleTheMillAimsAtTheOpponent() {
    let mut p = deck();
    exile(&mut p, "Thassa's Oracle");
    assert_eq!(informer_target(p), Two);
}
#[test]
fn withoutDreadReturnTheLibraryOracleIsNotAWin() {
    let mut p = deck();
    exile(&mut p, "Dread Return");
    assert_eq!(informer_target(p), Two);
}
#[test]
fn withoutCreaturesToPayTheFlashbackTheMillAimsAtTheOpponent() {
    let mut p = deck();
    exile(&mut p, "Narcomoeba");
    assert_eq!(informer_target(p), Two);
}
fn spy_game(p: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    g
}
fn without_oracle() -> Player<'static> {
    let mut p = deck();
    exile(&mut p, "Thassa's Oracle");
    p.hand.push(installed_card("Balustrade Spy"));
    p
}
fn lands(p: &mut Player<'static>, n: usize, name: &str) {
    for _ in 0..n {
        p.put_in_play(installed_card(name));
    }
}
fn guard(g: &Game, aim: Option<forge_native::game::Seat>) -> Option<&'static str> {
    g.mill_outlet_problem(One, &g.player(One).hand[0], true, aim)
}
#[test]
fn theGuardRefusesASelfMillWithoutAWinnerAndAllowsOneWithIt() {
    let mut p = without_oracle();
    let g = spy_game(p.clone());
    for aim in [One, Two] {
        assert_eq!(guard(&g, Some(aim)), Some("self-mill-no-winner"));
    }
    lands(&mut p, 4, "Swamp");
    lands(&mut p, 2, "Island");
    p.hand.push(installed_card("Thassa's Oracle"));
    assert_eq!(guard(&spy_game(p), Some(One)), None);
}
#[test]
fn theCastOfTheSpyIsRefusedWithoutAWinner() {
    let mut p = without_oracle();
    assert_eq!(
        guard(&spy_game(p.clone()), None),
        Some("self-mill-no-winner")
    );
    lands(&mut p, 4, "Swamp");
    lands(&mut p, 2, "Island");
    p.hand.push(installed_card("Thassa's Oracle"));
    assert_eq!(guard(&spy_game(p), None), None);
}
#[test]
fn theSpyBeingCastCountsAmongTheCreaturesTheFlashbackSacrifices() {
    let mut p = deck();
    exile(&mut p, "Narcomoeba");
    lands(&mut p, 2, "Grizzly Bears");
    p.hand.push(installed_card("Balustrade Spy"));
    let g = spy_game(p);
    assert!(!g.library_out_plan(One).safe_to_mill(g.player(One), 0));
    assert!(g.library_out_plan(One).safe_to_mill(g.player(One), 1));
    assert_eq!(guard(&g, None), None);
}
#[test]
fn theSpyIsRefusedWhenTheOracleCannotBeCastAfterIt() {
    let mut p = without_oracle();
    p.hand.push(installed_card("Thassa's Oracle"));
    lands(&mut p, 6, "Swamp");
    let g = spy_game(p.clone());
    assert_eq!(guard(&g, None), Some("self-mill-no-winner"));
    assert_eq!(choose_main_cast(&g), None);
    lands(&mut p, 2, "Island");
    let mut g = spy_game(p);
    assert_eq!(guard(&g, None), None);
    assert_eq!(choose_main_cast(&g), None);
    g.phase = Phase::Main2;
    assert_eq!(choose_main_cast(&g), Some(CastFrom::Hand(0)));
}
#[test]
fn aDeckThatIsNotLibraryOutHasNothingToSayAboutIt() {
    let mut p = player();
    p.library = vec![installed_card("Island"); 24];
    assert!(LibraryOutPlan::detect(&p.library).safe_to_mill(&p, 0));
}
