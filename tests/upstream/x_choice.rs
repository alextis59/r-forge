use super::*;
use forge_native::{duel::parse_card, x_choice::XChoice};
pub(super) fn x(g: &Game, name: &str, max: u16) -> u16 {
    XChoice::for_ability(card_database().get(name).unwrap(), false).adjust(g, One, max)
}
pub(super) fn board(ai: i32, opp: i32) -> Game<'static> {
    let mut p = player();
    let mut q = player();
    p.life = ai;
    q.life = opp;
    Game::new([p, q])
}
pub(super) fn chalice(cards: &[&str]) -> Game<'static> {
    let mut p = player();
    p.hand = cards.iter().map(|n| evaluation_card(n)).collect();
    p.hand.push(evaluation_card("Chalice of the Void"));
    Game::new([p, player()])
}
#[test]
fn chaliceAvoidsTheCostOfItsOwnHand() {
    let g = chalice(&["Runeclaw Bear"; 3]);
    assert_eq!(x(&g, "Chalice of the Void", 5), 1);
    assert_eq!(x(&g, "Chalice of the Void", 0), 0);
}
#[test]
fn chaliceTakesTwoWhenTheHandIsFullOfOneDrops() {
    let g = chalice(&["Gitaxian Probe", "Lightning Bolt"].repeat(6));
    let v = x(&g, "Chalice of the Void", 4);
    assert!(v != 1 && v <= 2);
}
#[test]
fn fireballStopsAtLethal() {
    let g = board(20, 7);
    assert_eq!(x(&g, "Fireball", 12), 7);
    assert_eq!(x(&g, "Fireball", 4), 4);
}
#[test]
fn fireballCountsTheCreaturesItMayHaveToKill() {
    let mut opp = player();
    opp.life = 5;
    opp.put_in_play(parse_card(BEARS).unwrap());
    assert_eq!(x(&Game::new([player(), opp]), "Fireball", 12), 5);
}
#[test]
fn xDamageChoosesOneRelevantTargetInsteadOfAddingTheWholeBoard() {
    let mut opp = player();
    opp.life = 5;
    opp.put_in_play(parse_card(BEARS).unwrap());
    opp.put_in_play(parse_card(card_database().get("Hill Giant").unwrap()).unwrap());
    let mut p = player();
    p.put_in_play(parse_card(card_database().get("Prodigal Pyromancer").unwrap()).unwrap());
    let mut g = Game::new([p, opp]);
    g.activate_damage(
        One,
        0,
        forge_native::game::Target::Creature {
            controller: Two,
            id: 1,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).battlefield[1].marked_damage(), 1);
    for name in ["Banefire", "Fireball"] {
        assert_eq!(x(&g, name, 12), 5);
    }
}
#[test]
fn xDamageCanStillChooseTheLargestSingleCreatureTarget() {
    let mut opp = player();
    opp.life = 3;
    let mut giant = parse_card(card_database().get("Hill Giant").unwrap()).unwrap();
    let Permanent::Creature { toughness, .. } = &mut giant.permanent else {
        panic!()
    };
    *toughness = 8;
    opp.put_in_play(giant);
    assert_eq!(x(&Game::new([player(), opp]), "Banefire", 12), 8);
}
#[test]
fn banefireAndBlazeStopAtLethal() {
    for name in ["Banefire", "Blaze"] {
        assert_eq!(x(&board(20, 6), name, 10), 6);
    }
    assert_eq!(x(&board(20, 30), "Banefire", 10), 10);
}
#[test]
fn earthquakeAndHurricaneNeverKillTheAi() {
    for name in ["Earthquake", "Hurricane"] {
        assert_eq!(x(&board(4, 20), name, 9), 3);
    }
}
#[test]
fn earthquakeIsNotPaidBeyondTheOpponentsLife() {
    assert_eq!(x(&board(20, 5), "Earthquake", 9), 5);
}
#[test]
fn cryptRatsAbilityNeverKillsTheAi() {
    let mut p = player();
    p.life = 3;
    let rats = parse_card(card_database().get("Crypt Rats").unwrap()).unwrap();
    assert!(rats.black_x_sweep);
    let policy = XChoice::for_ability(rats.script, true);
    p.put_in_play(rats);
    assert_eq!(policy.adjust(&Game::new([p, player()]), One, 8), 2);
}
#[test]
fn mindTwistTakesTheHandAndNoMore() {
    let mut q = player();
    let already = q.hand.len() as u16;
    q.hand = vec![parse_card(BEARS).unwrap(); 2];
    let g = Game::new([player(), q]);
    assert_eq!(x(&g, "Mind Twist", already + 9), already + 2);
    assert_eq!(x(&g, "Mind Twist", 1), 1);
}
#[test]
fn walkingBallistaHangarbackAndKrasisKeepTheMostMana() {
    let g = board(20, 20);
    for (n, max) in [
        ("Walking Ballista", 4),
        ("Hangarback Walker", 3),
        ("Hydroid Krasis", 5),
    ] {
        assert_eq!(x(&g, n, max), max);
    }
}
