use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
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
fn game(lands: usize, hand: &[&str], opposing: &[&str]) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    for _ in 0..lands {
        p.put_in_play(card("Mountain"));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    for &name in opposing {
        q.put_in_play(card(name));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g
}
fn target(g: &Game, index: usize) -> Target {
    Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[index].id,
    }
}

#[test]
fn discard_payment_is_optional_and_an_invalid_selection_can_be_retried() {
    let mut g = game(
        1,
        &["Shock", "Mountain", "Grizzly Bears"],
        &["Spectral Snatcher"],
    );
    g.cast_from(CastFrom::Hand(0), target(&g, 0)).unwrap();
    let mut decline = g.clone();
    decline.resolve_ward(None).unwrap();
    assert_eq!(decline.stack_size(), 0);
    assert_eq!(decline.player(One).hand.len(), 2);
    for pick in [&[2][..], &[0, 0], &[]] {
        assert!(g.resolve_ward(Some(pick)).is_err());
        assert_eq!(g.stack_size(), 2);
        assert!(g.player(One).graveyard.is_empty());
    }
    g.resolve_ward(Some(&[1])).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Grizzly Bears");
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 2);
}

#[test]
fn each_ward_instance_must_be_paid_and_a_countered_spell_cannot_charge_twice() {
    let mut g = game(
        4,
        &["Shock"],
        &[
            "Thorin Oakenshield",
            "Sol Ring",
            "Sol Ring",
            "Waterfall Aerialist",
        ],
    );
    assert_eq!(g.player(Two).battlefield[3].ward_costs().count(), 2);
    g.cast_from(CastFrom::Hand(0), target(&g, 3)).unwrap();
    assert_eq!(g.stack_size(), 3);
    let mut pay = g.clone();
    pay.resolve_ward(Some(&[])).unwrap();
    pay.resolve_ward(Some(&[])).unwrap();
    pay.resolve_top().unwrap();
    assert_eq!(
        pay.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        4
    );
    assert!(
        pay.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Waterfall Aerialist")
    );
    g.resolve_ward(None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        1
    );
    assert_eq!(g.player(Two).battlefield[3].marked_damage(), 0);
}

#[test]
fn revising_an_entry_target_rebuilds_ward_only_during_announcement() {
    let mut g = game(
        6,
        &["Flametongue Kavu"],
        &["Waterfall Aerialist", "Grizzly Bears"],
    );
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    let protected = target(&g, 0);
    let unprotected = target(&g, 1);
    g.choose_entry_damage_target(protected).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.choose_entry_damage_target(unprotected).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.choose_entry_damage_target(protected).unwrap();
    g.resolve_ward(Some(&[])).unwrap();
    assert!(g.choose_entry_damage_target(unprotected).is_err());
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield.len(), 1);
    assert_eq!(g.player(Two).battlefield[0].card.name, "Grizzly Bears");
}
