use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player,
        Seat::{self, One, Two},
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
fn find(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let b = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: seat,
        id: b.id,
    }
}
#[test]
fn phasing_just_the_aura_releases_the_creature_and_retains_its_attachment() {
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..5 {
        p.put_in_play(card("Island"));
    }
    p.hand.push(card("Mind Control"));
    q.put_in_play(card("Grizzly Bears"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let bear = find(&g, Two, "Grizzly Bears");
    g.cast_main(0, bear.target()).unwrap();
    g.resolve_top().unwrap();
    let aura = find(&g, One, "Mind Control");
    let taken = find(&g, One, "Grizzly Bears");
    let id = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.id == taken.id)
        .unwrap()
        .card
        .game_id;
    g.phase_out(aura).unwrap();
    find(&g, Two, "Grizzly Bears");
    g.phase_in(aura).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.game_id == id)
            .unwrap()
            .card
            .name,
        "Grizzly Bears"
    );
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.id == aura.id)
            .unwrap()
            .enchanted,
        Some(find(&g, One, "Grizzly Bears"))
    );
}
#[test]
fn expired_control_restores_reanimations_controller_on_the_same_visit() {
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..3 {
        p.put_in_play(card("Mountain"));
    }
    q.put_in_play(card("Swamp"));
    q.hand.push(card("Reanimate"));
    p.graveyard.push(card("Grizzly Bears"));
    p.hand.push(card("Act of Treason"));
    let mut g = Game::with_starting_player([p, q], Two);
    g.phase = Phase::Main2;
    let first = g.player(One).graveyard[0].graveyard_id.unwrap();
    g.cast_main(
        0,
        Target::Graveyard {
            owner: One,
            first,
            second: None,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    let bear = find(&g, Two, "Grizzly Bears");
    g.active = One;
    g.phase = Phase::Main1;
    g.cast_main(0, bear.target()).unwrap();
    g.resolve_top().unwrap();
    let attack = find(&g, One, "Grizzly Bears");
    g.advance().unwrap();
    let index = g
        .player(One)
        .battlefield
        .iter()
        .position(|b| b.id == attack.id)
        .unwrap();
    let ids = g.declare_attackers(&[index], |_| true).unwrap();
    assert_eq!(ids, vec![attack.id]);
    g.phase = Phase::End;
    g.advance().unwrap();
    let returned = find(&g, Two, "Grizzly Bears");
    g.move_from_battlefield(Two, returned.id, Destination::Hand)
        .unwrap();
    assert!(g.player(One).hand.iter().any(|c| c.name == "Grizzly Bears"));
}
#[test]
fn path_offers_its_target_controller_a_separate_search_and_card_choice() {
    let mut p = Player::default();
    let mut q = Player::default();
    p.put_in_play(card("Plains"));
    p.hand.push(card("Path to Exile"));
    q.put_in_play(card("Grizzly Bears"));
    q.library = [
        "Forest",
        "Lightning Bolt",
        "Island",
        "Swamp",
        "Mountain",
        "Plains",
        "Tundra",
    ]
    .map(card)
    .to_vec();
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g.cast_main(0, find(&g, Two, "Grizzly Bears").target())
        .unwrap();
    let names = |g: &Game| {
        g.player(Two)
            .library
            .iter()
            .map(|c| c.name.to_owned())
            .collect::<Vec<_>>()
    };
    let original = names(&g);
    for invalid in [0, 5, 7] {
        assert!(g.resolve_basic_land_search(Some(invalid)).is_err());
        assert_eq!(g.stack_size(), 1);
        assert_eq!(names(&g), original);
    }
    let mut decline = g.clone();
    decline.decline_basic_land_search().unwrap();
    assert_eq!(names(&decline), original);
    assert_eq!(decline.player(Two).exile[0].name, "Grizzly Bears");
    assert!(decline.player(Two).battlefield.is_empty());
    let mut failed = g.clone();
    failed.set_random_seed(42);
    failed.resolve_basic_land_search(None).unwrap();
    assert_ne!(names(&failed), original);
    assert!(failed.player(Two).battlefield.is_empty());
    g.resolve_basic_land_search(Some(2)).unwrap();
    let land = &g.player(Two).battlefield[0];
    assert_eq!(land.card.name, "Mountain");
    assert!(land.tapped);
}
