use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, LibraryChoice, Phase, Player,
        Seat::{One, Two},
        depths::PermanentRef,
        loyalty::{Play, Targets},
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
fn board(ability: usize) -> Game<'static> {
    let mut p = Player::default();
    p.put_in_play(card("Saheeli Rai"));
    p.put_in_play(card("Grizzly Bears"));
    p.battlefield[0].loyalty_counters = 7;
    p.library = ["Forest", "Sol Ring", "Sol Ring", "Ornithopter", "Island"]
        .map(card)
        .into();
    let walker = p.battlefield[0].id;
    let subject = p.battlefield[1].id;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    g.activate_loyalty(
        One,
        Play {
            source: walker,
            ability,
            x: 0,
            targets: if ability == 1 {
                Targets::Permanent(PermanentRef {
                    controller: One,
                    id: subject,
                })
            } else {
                Targets::None
            },
        },
    )
    .unwrap();
    g
}
#[test]
fn scry_can_put_the_top_card_on_the_bottom_before_damage() {
    let mut g = board(0);
    g.resolve_top_with_library_choices(&[LibraryChoice {
        keep: Vec::new(),
        rest: vec![0],
    }])
    .unwrap();
    assert_eq!(g.player(One).library.first().unwrap().name, "Island");
    assert_eq!(g.player(Two).life, 19);
}
#[test]
fn artifact_search_validates_distinct_printed_names_and_allows_choosing_none() {
    let mut g = board(2);
    for choices in [&[2, 3][..], &[0], &[15], &[1, 2, 3, 4]] {
        assert!(g.resolve_loyalty_artifact_search(choices).is_err());
        assert_eq!(g.stack_size(), 1);
        assert_eq!(g.player(One).library.len(), 5);
    }
    let mut declined = g.clone();
    declined.resolve_loyalty_artifact_search(&[]).unwrap();
    assert_eq!(declined.player(One).library.len(), 5);
    g.resolve_loyalty_artifact_search(&[2, 1]).unwrap();
    assert_eq!(g.player(One).library.len(), 3);
    let recent: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .skip(1)
        .map(|b| b.card.name)
        .collect();
    assert_eq!(recent, ["Sol Ring", "Ornithopter"]);
}
#[test]
fn token_copy_inherits_the_artifact_type_while_haste_is_a_separate_effect() {
    let mut g = board(1);
    g.resolve_top().unwrap();
    let copy = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.is_token)
        .unwrap();
    assert!(copy.card.has_type("Artifact") && copy.has_haste());
    assert!(!copy.card.keywords.haste);
    assert_eq!(copy.power_toughness(), Some((2, 2)));
    assert!(!g.player(One).battlefield[1].card.has_type("Artifact"));
    let template = PermanentRef {
        controller: One,
        id: copy.id,
    };
    use forge_native::game::{CastFrom, Target, card_identity::PlayerZone};
    for _ in 0..4 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    }
    g.add_card_to_zone(One, PlayerZone::Hand, card("Clone"));
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_clone(Some(template)).unwrap();
    let clone = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.is_cloned())
        .unwrap();
    assert!(clone.card.has_type("Artifact") && !clone.has_haste());
    assert_eq!(clone.card.name, "Grizzly Bears");
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| !b.card.is_token));
    assert!(g.player(One).graveyard.is_empty());
}
