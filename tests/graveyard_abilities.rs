use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn setup(
    name: &str,
    board: &[&str],
    hand: &[&str],
    opposing_hand: &[&str],
) -> (Game<'static>, u64) {
    let mut p = Player::default();
    p.graveyard.push(card(name));
    for n in board {
        p.put_in_play(card(n));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    let mut q = Player::default();
    q.put_in_play(card("Island"));
    q.hand = opposing_hand.iter().map(|name| card(name)).collect();
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    (g, id)
}

#[test]
fn embalm_and_eternalize_tokens_have_copiable_zombie_color_and_cost_exceptions() {
    for (name, color, size) in [("Sacred Cat", 1, 1), ("Adorned Pouncer", 4, 4)] {
        let mut lands = vec!["Plains"; 5];
        lands.extend(["Island"; 4]);
        let (mut g, id) = setup(name, &lands, &["Clone"], &[]);
        g.activate_graveyard_ability(One, id).unwrap();
        assert_eq!(g.player(One).exile[0].name, name);
        g.resolve_top().unwrap();
        let token = g.player(One).battlefield.last().unwrap();
        assert!(token.card.is_token);
        let token_id = token.id;
        g.cast_main(0, Target::None).unwrap();
        g.resolve_clone(Some(PermanentRef {
            controller: One,
            id: token_id,
        }))
        .unwrap();
        let copies = &g.player(One).battlefield[lands.len()..];
        assert_eq!(copies.len(), 2);
        assert!(!copies[1].card.is_token);
        for b in copies {
            assert!(b.card.has_type("Cat") && b.card.has_type("Zombie"));
            assert_eq!(b.card.colors, color);
            assert_eq!(b.card.printed_mana_value(), 0);
            assert_eq!(b.power_toughness(), Some((size, size)));
        }
    }
}

#[test]
fn a_countered_delayed_unearth_trigger_preserves_haste_and_the_exit_replacement() {
    let (mut g, id) = setup("Dregscape Zombie", &["Swamp"], &[], &["Stifle"]);
    g.activate_graveyard_ability(One, id).unwrap();
    g.resolve_top().unwrap();
    let body = g.player(One).battlefield.last().unwrap().id;
    g.phase = Phase::Main2;
    g.advance().unwrap();
    let (_, target) = g.stack_targets().next_back().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield.last().unwrap().has_haste());
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 0);
    g.move_from_battlefield(One, body, Destination::Hand)
        .unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).exile[0].name, "Dregscape Zombie");
}

#[test]
fn graveyard_activations_require_an_empty_stack_in_their_controllers_main_phase() {
    let (mut g, id) = setup("Sacred Cat", &["Plains"], &[], &[]);
    for phase in [Phase::Combat, Phase::End, Phase::Upkeep] {
        g.phase = phase;
        assert!(g.activate_graveyard_ability(One, id).is_err());
    }
    g.phase = Phase::Main1;
    assert!(g.activate_graveyard_ability(Two, id).is_err());
    assert!(g.player(One).exile.is_empty());
    assert!(!g.player(One).battlefield[0].tapped);
    g.activate_graveyard_ability(One, id).unwrap();
    assert!(g.player(One).graveyard.is_empty());
    assert!(g.activate_graveyard_ability(One, id).is_err());
}

#[test]
fn removing_an_unearth_source_from_the_graveyard_denies_the_return() {
    let (mut g, id) = setup("Dregscape Zombie", &["Swamp"], &[], &[]);
    g.activate_graveyard_ability(One, id).unwrap();
    g.exile_from_graveyard(One, 0).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 1);
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn disrupting_scepter_obeys_turn_restrictions_and_preserves_state_on_an_invalid_discard() {
    let mut p = Player::default();
    p.put_in_play(card("Disrupting Scepter"));
    for _ in 0..3 {
        p.put_in_play(card("Plains"));
    }
    let mut q = Player::default();
    q.hand = vec![card("Forest"), card("Grizzly Bears")];
    let source = p.battlefield[0].id;
    let mut theirs = Game::with_starting_player([p.clone(), q.clone()], Two);
    assert!(theirs.activate_player_ability(One, source, Two).is_err());
    assert!(theirs.player(One).battlefield.iter().all(|b| !b.tapped));
    let mut g = Game::new([p, q]);
    g.phase = Phase::End;
    g.activate_player_ability(One, source, Two).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert!(g.resolve_top_choosing_discards(|_, _| vec![2]).is_err());
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(Two).hand.len(), 2);
    g.resolve_top_choosing_discards(|hand, count| {
        assert_eq!((hand.len(), count), (2, 1));
        vec![1]
    })
    .unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
    assert_eq!(g.player(Two).hand[0].name, "Forest");
}
