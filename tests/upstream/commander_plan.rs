use super::*;
use forge_native::{
    commander_plan::{CommanderPlan, Strategy},
    deck::Printed,
    duel::parse_card,
    opening_hand::Archetype,
};
const SRAM: &str = include_str!("../../fixtures/cards/sram_senior_edificer.txt");
const KRENKO: &str = include_str!("../../fixtures/cards/krenko_mob_boss.txt");
const ORACLE: &str = include_str!("../../fixtures/cards/thassas_oracle.txt");
const CONSULT: &str = include_str!("../../fixtures/cards/demonic_consultation.txt");
const BEAR: &str = include_str!("../../fixtures/cards/runeclaw_bear.txt");
const EQUIPMENT: [&str; 4] = [
    include_str!("../../fixtures/cards/bonesplitter.txt"),
    include_str!("../../fixtures/cards/short_sword.txt"),
    include_str!("../../fixtures/cards/leonin_scimitar.txt"),
    include_str!("../../fixtures/cards/sword_of_fire_and_ice.txt"),
];
fn scan(cmd: &[&str], cards: &[&str]) -> CommanderPlan {
    CommanderPlan::scan(
        &cmd.iter()
            .map(|s| Printed::read(s).unwrap())
            .collect::<Vec<_>>(),
        cards.iter().map(|s| Printed::read(s).unwrap()),
    )
}
fn game() -> Game<'static> {
    let mut p = player();
    for _ in 0..4 {
        p.put_in_play(parse_card(include_str!("../../fixtures/cards/mountain.txt")).unwrap());
    }
    let cmd = parse_card(KRENKO).unwrap();
    let mut g = Game::commander_game([p, player()], [vec![cmd.clone()], vec![cmd]]).unwrap();
    at(&mut g, 1, Phase::Main1);
    g
}
#[test]
fn aGameWithoutCommandersHasNoCommanderPlan() {
    let p = scan(&[], &[EQUIPMENT[0]; 4]);
    assert!(!p.active());
    let g = Game::new([player(), player()]);
    assert_eq!(p.term(&g, One), 0);
    assert!(g.player(One).commander_plan.is_none());
}
#[test]
fn equipmentUnderASramCommanderIsVoltron() {
    let p = scan(&[SRAM], &EQUIPMENT);
    assert!(p.active());
    assert!(p.commanders.iter().any(|c| c == "Sram, Senior Edificer"));
    assert!(p.strategies.contains(&Strategy::Voltron));
    assert!(p.strategies.len() <= 2);
}
#[test]
fn aVoltronCommanderMakesAnOtherwiseMidrangeDeckAggro() {
    let p = scan(&[SRAM], &EQUIPMENT);
    assert!(p.active());
    assert_eq!(p.archetype(Archetype::Midrange), Archetype::Aggro);
    assert!(p.describe(Archetype::Midrange).contains("CMD"));
}
#[test]
fn aKnownComboIsFoundOnlyWithAllItsPieces() {
    assert!(scan(&[KRENKO], &[ORACLE]).combos.is_empty());
    let p = scan(&[KRENKO], &[ORACLE, CONSULT]);
    assert!(!p.combos.is_empty());
    assert!(p.piece_names().contains("Thassa's Oracle"));
    assert!(p.piece_names().contains("Demonic Consultation"));
}
#[test]
fn theCommanderAndComboPiecesAreKeyCards() {
    let p = scan(&[KRENKO], &[ORACLE, CONSULT, BEAR]);
    assert!(p.key_card("Thassa's Oracle"));
    assert!(p.key_card("Krenko, Mob Boss"));
    assert!(!p.key_card("Runeclaw Bear"));
}
#[test]
fn aComboPieceInHandIsNotDiscardedWhileItsPartnerIsThere() {
    let plan = scan(&[KRENKO], &[ORACLE, CONSULT, BEAR]);
    let mut p = player();
    for s in [ORACLE, CONSULT, BEAR] {
        p.hand.push(Card::plain(Printed::read(s).unwrap().name));
    }
    assert_eq!(plan.unprotected_hand(&p), [2]);
}
#[test]
fn theCommanderOnTheTableAndItsDamageAreWorthPoints() {
    let mut g = game();
    let id = g.player(One).command_zone[0].commander.unwrap();
    let plan = g.player(One).commander_plan.clone().unwrap();
    let before = plan.term(&g, One);
    g.cast_from(
        forge_native::game::CastFrom::Command(0),
        forge_native::game::Target::None,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let board = plan.term(&g, One);
    assert!(board > before);
    g.record_commander_damage(Two, id, 10).unwrap();
    assert!(plan.term(&g, One) > board);
}
#[test]
fn commanderDamageTakenIsAClock() {
    let mut g = game();
    let id = g.player(Two).command_zone[0].commander.unwrap();
    let plan = g.player(One).commander_plan.clone().unwrap();
    let before = plan.term(&g, One);
    g.record_commander_damage(One, id, 16).unwrap();
    assert!(plan.term(&g, One) < before);
}
#[test]
fn theTermIsBounded() {
    let mut g = game();
    let id = g.player(Two).command_zone[0].commander.unwrap();
    g.record_commander_damage(One, id, 100).unwrap();
    assert!(g.player(One).commander_plan.as_ref().unwrap().term(&g, One) >= -300);
}
