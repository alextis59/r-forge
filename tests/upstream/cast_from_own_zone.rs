use super::{installed_card, player};
use forge_native::game::{
    CastFrom, Game, Phase,
    Seat::{One, Two},
    Target,
};

#[test]
fn onlyTheOwnerMayCastAForetoldCard() {
    let mut owner = player();
    for _ in 0..8 {
        owner.put_in_play(installed_card("Island"));
    }
    owner.hand.push(installed_card("Saw It Coming"));
    owner.library = vec![installed_card("Island"); 5];
    let mut other = player();
    other.put_in_play(installed_card("Mountain"));
    other.hand.push(installed_card("Lightning Bolt"));
    other.library = vec![installed_card("Mountain"); 5];
    let mut g = Game::with_starting_player([other, owner], Two);
    g.phase = Phase::Main1;
    let physical = g.player(Two).hand[0].game_id;
    g.defer_card(Two, 0).unwrap();
    assert!(g.player(Two).exile[0].face_down);
    assert_eq!(g.deferred_sources(Two).count(), 0);
    let turn = g.turn;
    while g.turn < turn + 2 {
        g.advance().unwrap();
    }
    let find = |seat| {
        g.deferred_sources(seat).find(|from| {
            from.card(g.player(seat))
                .is_some_and(|c| c.game_id == physical)
        })
    };
    let cast = find(Two).expect("the owner may cast the foretold card");
    assert!(find(One).is_none());
    g.cast_with_priority(One, CastFrom::Hand(0), Two.into(), 0)
        .unwrap();
    let bolt = g.top_spell_id().unwrap();
    assert!(
        g.cast_with_priority(One, cast, Target::Spell(bolt), 0)
            .is_err()
    );
    g.cast_with_priority(Two, cast, Target::Spell(bolt), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .any(|c| c.game_id == physical)
    );
}

#[test]
fn onlyTheOwnerMayFlashback() {
    let mut other = player();
    let mut owner = player();
    owner.graveyard.push(installed_card("Geistflame"));
    for _ in 0..8 {
        other.put_in_play(installed_card("Mountain"));
    }
    other.hand.push(installed_card("Shaman's Trance"));
    let mut g = Game::with_starting_player([other, owner], One);
    g.phase = Phase::Main1;
    let spell = &g.player(Two).graveyard[0];
    let id = spell.graveyard_id.unwrap();
    let physical = spell.game_id;
    assert!(g.graveyard_casts_for(Two, Two, id).next().is_some());
    assert!(g.graveyard_casts_for(One, Two, id).next().is_none());
    assert_eq!(g.spell_from_play_effect(Two, id).unwrap().game_id, physical);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let from = g
        .graveyard_casts_for(One, Two, id)
        .next()
        .expect("Shaman's Trance grants access to the other's flashback");
    g.cast_with_priority(One, from, Two.into(), 0).unwrap();
    assert!(g.player(Two).graveyard.is_empty());
    assert_eq!(g.stack_cards_of(One).next().unwrap().game_id, physical);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 19);
    assert_eq!(g.player(Two).exile[0].game_id, physical);
    assert!(g.player(One).exile.is_empty());
}
