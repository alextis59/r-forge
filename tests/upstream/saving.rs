use super::{installed_card, player};
use forge_native::game::{
    CastFrom, Game, Phase,
    Seat::{One, Two},
    Target,
};

fn setup(creatures: &[&str]) -> (Game<'static>, Vec<u64>) {
    let mut me = player();
    let mut opponent = player();
    me.library = vec![installed_card("Swamp"); 20];
    opponent.library = vec![installed_card("Mountain"); 20];
    me.put_in_play(installed_card("Swamp"));
    let ids = creatures
        .iter()
        .map(|name| {
            me.put_in_play(installed_card(name));
            let body = me.battlefield.last_mut().unwrap();
            body.summoning_sick = false;
            body.id
        })
        .collect();
    opponent.put_in_play(installed_card("Mountain"));
    opponent.hand.push(installed_card("Lightning Bolt"));
    let mut game = Game::new([me, opponent]);
    game.active = Two;
    game.phase = Phase::Main1;
    (game, ids)
}
fn bolt_at(game: &mut Game, target: u64) -> Target {
    let target = Target::Creature {
        controller: One,
        id: target,
    };
    game.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    target
}

#[test]
fn regenerationIsForTheCreatureTheBoltIsAimedAt() {
    let (mut g, ids) = setup(&["Drudge Skeletons"]);
    bolt_at(&mut g, ids[0]);
    assert!(g.is_saving_play(One, ids[0]));
}
#[test]
fn regenerationIsNotForAnotherCreature() {
    let (mut g, ids) = setup(&["Drudge Skeletons", "Grizzly Bears"]);
    bolt_at(&mut g, ids[1]);
    assert!(!g.is_saving_play(One, ids[0]));
}
#[test]
fn nothingIsSavedWithAnEmptyStack() {
    let (g, ids) = setup(&["Drudge Skeletons"]);
    assert!(!g.is_saving_play(One, ids[0]));
}
#[test]
fn protectionIsAimedAtTheThreatenedCreature() {
    let (mut g, ids) = setup(&["Mother of Runes", "Grizzly Bears", "Hill Giant"]);
    let victim = bolt_at(&mut g, ids[1]);
    assert!(g.is_saving_play(One, ids[0]));
    assert_eq!(g.saving_target(One, ids[0]), Some(victim));
    g.resolve_with_responses().unwrap();
    let board = &g.player(One).battlefield;
    assert!(board.iter().any(|b| b.id == ids[0] && b.tapped));
    assert!(
        board
            .iter()
            .any(|b| b.id == ids[1] && b.marked_damage() == 0)
    );
}
#[test]
fn theSkeletonsRegenerateInResponseToTheBolt() {
    let (mut g, ids) = setup(&["Drudge Skeletons"]);
    bolt_at(&mut g, ids[0]);
    assert_eq!(g.regeneration_response(One), Some(ids[0]));
    g.resolve_with_responses().unwrap();
    let b = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.id == ids[0])
        .unwrap();
    assert!(b.tapped);
    assert_eq!(b.marked_damage(), 0);
}
#[test]
fn theSkeletonsDoNotRegenerateForAnotherCreature() {
    let (mut g, ids) = setup(&["Drudge Skeletons", "Grizzly Bears"]);
    bolt_at(&mut g, ids[1]);
    assert_eq!(g.regeneration_response(One), None);
    g.resolve_with_responses().unwrap();
    assert!(!g.player(One).battlefield[0].tapped);
    assert_eq!(g.player(One).graveyard[0].name, "Grizzly Bears");
}
