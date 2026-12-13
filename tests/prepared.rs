use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DATA.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn player(land: &str, count: usize) -> Player<'static> {
    let mut p = Player::default();
    for _ in 0..count {
        p.put_in_play(card(land));
    }
    p.library = vec![card("Island"); 12];
    p
}

#[test]
fn copies_have_separate_permissions_and_casting_one_leaves_the_other_prepared() {
    let mut p = player("Mountain", 6);
    p.hand = vec![card("Blazing Firesinger"); 2];
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let permissions = g.granted_exile_sources(One).collect::<Vec<_>>();
    assert_eq!(permissions.len(), 2);
    assert_ne!(permissions[0], permissions[1]);
    let first_body = &g.player(One).battlefield[6];
    let first = first_body.card.game_id.unwrap();
    let prepared = permissions[0].card_in(&g, One).unwrap().game_id.unwrap();
    assert!(!g.card_is_valid(prepared, "Spell", One, first));
    assert!(g.card_is_valid(prepared, "!Any", One, first));
    assert!(
        g.player(One)
            .command_zone
            .iter()
            .any(|c| c.game_name() == format!("Blazing Firesinger ({first})'s Prepared Spell"))
    );
    let mut history = g.checkpoint_history();
    let mark = history.capture(&g).unwrap();
    g.cast_from(permissions[0], Target::None).unwrap();
    assert!(g.player(One).battlefield[6].prepared.is_none());
    assert!(g.player(One).battlefield[7].prepared.is_some());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).mana_pool.len(), 5);
    assert!(permissions[0].card_in(&g, One).is_none());
    assert!(permissions[1].card_in(&g, One).is_some());
    assert!(history.restore(&mut g, &mark));
    assert_eq!(
        g.granted_exile_sources(One).collect::<Vec<_>>(),
        permissions
    );
    assert!(g.player(One).mana_pool.is_empty());
    let id = g.player(One).battlefield[6].id;
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    assert!(permissions[0].card_in(&g, One).is_none());
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let host = g.player(One).battlefield.last().unwrap();
    assert_eq!(host.card.game_id, Some(first));
    assert!(host.prepared.is_some());
    assert!(permissions[0].card_in(&g, One).is_none());
    assert_eq!(g.granted_exile_sources(One).count(), 2);
}

#[test]
fn regrowth_needs_a_legal_graveyard_visit_and_sorcery_timing() {
    let mut p = player("Forest", 8);
    p.graveyard.push(card("Lightning Bolt"));
    p.hand.push(card("Emeritus of Abundance"));
    let mut q = Player::default();
    q.graveyard.push(card("Shock"));
    let mut g = Game::new([p, q]);
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let spell = g.granted_exile_sources(One).next().unwrap();
    let target = |g: &Game, seat| Target::Graveyard {
        owner: seat,
        first: g.player(seat).graveyard[0].graveyard_id.unwrap(),
        second: None,
    };
    assert!(g.cast_from(spell, target(&g, One)).is_err());
    g.phase = Phase::Main1;
    assert!(g.cast_from(spell, target(&g, Two)).is_err());
    assert!(g.cast_from(spell, Target::None).is_err());
    let mut other = g.clone();
    other.cast_from(spell, target(&other, One)).unwrap();
    other.resolve_top().unwrap();
    assert_eq!(other.player(One).hand[0].name, "Lightning Bolt");
    assert!(other.player(One).graveyard.is_empty());
    assert!(other.player(One).exile.is_empty());
    g.cast_from(spell, target(&g, One)).unwrap();
    g.exile_from_graveyard(One, 0).unwrap();
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Lightning Bolt"));
    g.resolve_top().unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).graveyard.len(), 1);
    assert!(g.player(One).battlefield.last().unwrap().prepared.is_none());
}

#[test]
fn aviator_can_prepare_again_after_casting_and_cannot_accumulate_unused_spells() {
    let mut p = player("Island", 3);
    p.put_in_play(card("Encouraging Aviator"));
    p.put_in_play(card("Grizzly Bears"));
    let mut g = Game::new([p, player("Island", 1)]);
    let id = g.player(One).battlefield[4].id;
    g.phase = Phase::Combat;
    g.declare_attackers(&[3], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    let from = g.granted_exile_sources(One).next().unwrap();
    let mut unspent = g.clone();
    g.cast_from(
        from,
        Target::Creature {
            controller: One,
            id,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield[4].keywords().flying);
    for game in [&mut g, &mut unspent] {
        game.phase = Phase::End;
        game.advance().unwrap();
        game.phase = Phase::End;
        game.advance().unwrap();
        assert_eq!(game.active, One);
        assert!(!game.player(One).battlefield[4].keywords().flying);
        game.phase = Phase::Main1;
        game.advance().unwrap();
        game.declare_attackers(&[3], |_| true).unwrap();
        game.resolve_stack().unwrap();
        assert_eq!(game.granted_exile_sources(One).count(), 1);
    }
    assert!(from.card_in(&unspent, One).is_some());
    assert!(from.card_in(&g, One).is_none());
}
