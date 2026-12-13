use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, InPlay, Phase, Player, Seat,
        Seat::{One, Two},
        SpellMana, Target,
        depths::PermanentRef,
        rule_counters::Kind,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}

fn player(lands: usize, board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in std::iter::repeat_n("Mountain", lands).chain(board.iter().copied()) {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p.library = vec![card("Mountain"); 6];
    p
}

fn game(players: [Player<'static>; 2]) -> Game<'static> {
    let mut g = Game::new(players);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g
}

fn permanent(g: &Game, controller: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller,
        id: g
            .player(controller)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}

fn body<'g>(g: &'g Game<'static>, target: PermanentRef) -> Option<&'g InPlay<'static>> {
    g.player(target.controller)
        .battlefield
        .iter()
        .find(|b| b.id == target.id)
}

fn trace(g: &Game, step: &str) {
    let p = g.player(One);
    let q = g.player(Two);
    let bear = q
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears");
    let giant = q
        .battlefield
        .iter()
        .find(|b| b.card.name == "Bonecrusher Giant");
    println!(
        "TRACE target-trigger|{step}|{}|{}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.life,
        q.life,
        p.exile.len(),
        p.battlefield
            .iter()
            .any(|b| b.card.name == "Bonecrusher Giant"),
        bear.is_some(),
        bear.map_or(0, |b| b.shield_counters),
        giant.map_or(0, |b| b.marked_damage()),
    );
}

#[test]
fn stomp_uses_and_extends_unpreventable_damage_and_grants_the_creature_cast() {
    let mut g = game([
        player(7, &[], &["Bonecrusher Giant", "Shock", "Shock"]),
        player(0, &["Grizzly Bears", "Hill Giant", "Runeclaw Bear"], &[]),
    ]);
    let bear = permanent(&g, Two, "Grizzly Bears");
    let giant = permanent(&g, Two, "Hill Giant");
    let runeclaw = permanent(&g, Two, "Runeclaw Bear");
    for target in [bear, giant, runeclaw] {
        g.put_rule_counters(target, Kind::Shield, 1).unwrap();
    }
    g.cast_adventure(One, CastFrom::Hand(0), bear.target(), 0, SpellMana::Printed)
        .unwrap();
    trace(&g, "stomp-stack");
    g.resolve_top().unwrap();
    assert!(body(&g, bear).is_none());
    assert_eq!(g.player(One).exile[0].name, "Bonecrusher Giant");
    trace(&g, "stomp-exile");
    let recast = g.granted_exile_sources(One).next().unwrap();
    g.cast_from(recast, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).exile.is_empty());
    trace(&g, "stomp-recast");
    g.cast_from(CastFrom::Hand(0), giant.target()).unwrap();
    g.resolve_top().unwrap();
    let giant = body(&g, giant).unwrap();
    assert_eq!((giant.marked_damage(), giant.shield_counters), (2, 0));
    g.phase = Phase::End;
    g.advance().unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), runeclaw.target(), 0)
        .unwrap();
    g.resolve_top().unwrap();
    let runeclaw = body(&g, runeclaw).unwrap();
    assert_eq!((runeclaw.marked_damage(), runeclaw.shield_counters), (0, 0));
}

#[test]
fn a_stomp_with_no_legal_target_does_not_make_later_damage_unpreventable() {
    let mut g = game([
        player(3, &[], &["Bonecrusher Giant", "Shock"]),
        player(0, &["Grizzly Bears", "Runeclaw Bear"], &[]),
    ]);
    let lost = permanent(&g, Two, "Grizzly Bears");
    let protected = permanent(&g, Two, "Runeclaw Bear");
    g.put_rule_counters(protected, Kind::Shield, 1).unwrap();
    g.cast_adventure(One, CastFrom::Hand(0), lost.target(), 0, SpellMana::Printed)
        .unwrap();
    g.move_from_battlefield(Two, lost.id, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Bonecrusher Giant");
    assert!(g.player(One).exile.is_empty());
    g.cast_from(CastFrom::Hand(0), protected.target()).unwrap();
    g.resolve_top().unwrap();
    let bear = body(&g, protected).unwrap();
    assert_eq!((bear.marked_damage(), bear.shield_counters), (0, 0));
}

#[test]
fn the_giant_reacts_to_either_players_spells_and_keeps_its_trigger_if_it_leaves() {
    let mut p = player(2, &["Prodigal Sorcerer"], &["Shock"]);
    p.battlefield.last_mut().unwrap().summoning_sick = false;
    let mut g = game([p, player(1, &["Bonecrusher Giant"], &["Shock"])]);
    let giant = permanent(&g, Two, "Bonecrusher Giant");
    let pinger = permanent(&g, One, "Prodigal Sorcerer");
    g.activate_damage(One, pinger.id, giant.target()).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    trace(&g, "giant-ability");
    g.cast_with_priority(Two, CastFrom::Hand(0), giant.target(), 0)
        .unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 18);
    trace(&g, "giant-own-spell");
    g.cast_from(CastFrom::Hand(0), giant.target()).unwrap();
    assert_eq!(g.stack_size(), 3);
    trace(&g, "giant-opposing-stack");
    g.move_from_battlefield(Two, giant.id, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 18);
    trace(&g, "giant-left");
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Bonecrusher Giant");
}

#[test]
fn the_illusion_can_sacrifice_itself_in_response_to_a_targeting_ability() {
    let mut p = player(0, &["Prodigal Sorcerer"], &[]);
    p.battlefield[0].summoning_sick = false;
    let mut g = game([p, player(0, &["Phantasmal Bear"], &[])]);
    let bear = permanent(&g, Two, "Phantasmal Bear");
    let pinger = permanent(&g, One, "Prodigal Sorcerer");
    g.activate_damage(One, pinger.id, bear.target()).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    assert!(body(&g, bear).is_none());
    assert_eq!(g.player(Two).graveyard[0].name, "Phantasmal Bear");
    g.resolve_top().unwrap();
}

#[test]
fn skullcrack_stops_both_players_from_gaining_life_until_cleanup() {
    let mut p = player(
        4,
        &["Plains", "Plains"],
        &["Skullcrack", "Lightning Helix", "Lightning Helix"],
    );
    let q = player(1, &["Plains"], &["Lightning Helix"]);
    p.life = 19;
    let mut g = game([p, q]);
    g.cast_from(CastFrom::Hand(0), Target::Player(Two)).unwrap();
    g.resolve_top().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
        .unwrap();
    g.resolve_top().unwrap();
    g.cast_from(CastFrom::Hand(0), Target::Player(Two)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (16, 14));
    g.phase = Phase::End;
    g.advance().unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (19, 11));
}

#[test]
fn the_drake_draws_when_targeted_by_its_controllers_spell() {
    let mut g = game([
        player(1, &["Stormchaser Drake"], &["Shock"]),
        player(1, &[], &["Shock"]),
    ]);
    let drake = permanent(&g, One, "Stormchaser Drake");
    g.cast_with_priority(Two, CastFrom::Hand(0), drake.target(), 0)
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.cast_from(CastFrom::Hand(0), drake.target()).unwrap();
    assert_eq!(g.stack_size(), 3);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
    assert_eq!(g.player(Two).hand.len(), 0);
    g.resolve_stack().unwrap();
}
