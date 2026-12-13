use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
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
fn board() -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    for _ in 0..5 {
        p.put_in_play(card("Swamp"));
    }
    p.hand.push(card("Deadly Cover-Up"));
    p.graveyard
        .extend(["Island", "Hill Giant", "Grizzly Bears"].map(card));
    p.put_in_play(card("Grizzly Bears"));
    q.put_in_play(card("Hill Giant"));
    q.put_in_play(card("Darksteel Myr"));
    q.hand
        .extend(["Hill Giant", "Hill Giant", "Forest"].map(card));
    q.library
        .extend(["Island", "Hill Giant", "Swamp", "Island", "Swamp"].map(card));
    let mut game = Game::with_starting_player([p, q], One);
    game.phase = Phase::Main1;
    game
}
fn ids(g: &Game) -> Vec<u64> {
    g.player(One)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect()
}
fn names(cards: &[Card]) -> Vec<String> {
    cards.iter().map(|c| c.name.to_owned()).collect()
}
#[test]
fn an_unpaid_cover_up_destroys_creatures_and_leaves_hidden_zones_alone() {
    let mut g = board();
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    let previous = g
        .player(Two)
        .library
        .iter()
        .map(|c| c.game_id)
        .collect::<Vec<_>>();
    g.resolve_extracting(|_| panic!("no evidence paid"), |_, _| panic!("no search"))
        .unwrap();
    assert_eq!(names(&g.player(Two).graveyard), ["Hill Giant"]);
    assert_eq!(g.player(Two).hand.len(), 3);
    assert_eq!(
        g.player(Two)
            .library
            .iter()
            .map(|c| c.game_id)
            .collect::<Vec<_>>(),
        previous
    );
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Darksteel Myr")
    );
}
#[test]
fn evidence_must_be_available_and_can_be_paid_before_the_wipe() {
    let mut g = board();
    let y = ids(&g);
    for invalid in [vec![y[1], y[1]], vec![y[0], y[2]], vec![u64::MAX]] {
        assert!(
            g.cast_collecting_evidence(One, CastFrom::Hand(0), Target::None, &invalid)
                .is_err()
        );
        assert_eq!(g.player(One).exile.len(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.cast_collecting_evidence(One, CastFrom::Hand(0), Target::None, &y[1..])
        .unwrap();
    assert_eq!(names(&g.player(One).exile), ["Hill Giant", "Grizzly Bears"]);
    assert_eq!(g.player(Two).graveyard.len(), 0);
    let lands = g.player(Two).hand[2].game_id.unwrap();
    for duplicate in [false, true] {
        assert!(
            g.resolve_extracting(
                |yard| yard.first().unwrap().game_id,
                |_, p| if duplicate {
                    vec![p.hand[0].game_id.unwrap(); 2]
                } else {
                    vec![lands]
                }
            )
            .is_err()
        );
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(Two).graveyard.is_empty());
    }
    let drawn_before = g
        .player(Two)
        .hand
        .iter()
        .map(|c| c.game_id)
        .collect::<Vec<_>>();
    g.resolve_extracting(
        |yard| {
            yard.iter()
                .find(|c| c.name == "Hill Giant")
                .unwrap()
                .game_id
        },
        |_, p| vec![p.hand[1].game_id.unwrap(), p.library[1].game_id.unwrap()],
    )
    .unwrap();
    assert_eq!(
        names(&g.player(Two).exile),
        ["Hill Giant", "Hill Giant", "Hill Giant"]
    );
    assert_eq!(g.player(Two).hand.len(), 3);
    assert_eq!(g.player(Two).library.len(), 3);
    assert!(
        g.player(Two)
            .hand
            .iter()
            .any(|c| c.game_id == drawn_before[0])
    );
    assert!(
        !g.player(Two)
            .hand
            .iter()
            .any(|c| c.game_id == drawn_before[1])
    );
}
#[test]
fn paying_evidence_is_irreversible_when_the_spell_is_countered() {
    let mut g = board();
    let y = ids(&g);
    g.cast_collecting_evidence(One, CastFrom::Hand(0), Target::None, &y)
        .unwrap();
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Counterspell"));
    let target = Target::Spell(g.top_spell_id().unwrap());
    g.cast_without_paying(Two, 3, target).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).exile.len(), 3);
    assert!(g.player(Two).exile.is_empty());
    assert_eq!(g.player(Two).battlefield.len(), 2);
}
