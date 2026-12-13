use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, GameLogEntry, GameLogVerbosity, Phase, Player,
        Seat::{One, Two},
        Target,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CARDS: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CARDS
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}

fn cast(spell: &str, mut p: Player<'static>, q: Player<'static>) -> Game<'static> {
    for _ in 0..3 {
        p.put_in_play(card("Forest"));
    }
    let i = p.hand.len();
    p.hand.push(card(spell));
    let mut g = Game::before_first_upkeep([p, q], One);
    g.phase = Phase::Main1;
    g.cast_from(CastFrom::Hand(i), Target::None).unwrap();
    g
}

#[test]
fn remembered_cards_are_offered_by_visit_in_mill_order_including_replaced_moves() {
    for exile in [false, true] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let land = card("Island");
        p.library = vec![
            land.clone(),
            card("Universal Automaton"),
            card("Lightning Bolt"),
            land.clone(),
            land.clone(),
        ];
        p.graveyard.push(land.clone());
        p.exile.push(land);
        if exile {
            q.put_in_play(card("Leyline of the Void"));
        }
        let mut g = cast("Cache Grab", p, q);
        let id = g.player(One).library[3].game_id;
        assert!(
            g.resolve_milled_permanent_with(|choices| {
                assert_eq!(
                    choices.iter().map(|c| c.name).collect::<Vec<_>>(),
                    ["Island", "Island", "Universal Automaton"]
                );
                assert_eq!(choices[1].game_id, id);
                Some(3)
            })
            .is_err()
        );
        assert_eq!(
            (
                g.stack_size(),
                g.player(One).library.len(),
                g.player(One).graveyard.len(),
                g.player(One).exile.len()
            ),
            (1, 5, 1, 1)
        );
        g.resolve_milled_permanent_with(|_| Some(1)).unwrap();
        let p = g.player(One);
        assert_eq!(p.hand[0].game_id, id);
        assert_eq!(p.hand[0].seen_in_hand_by, Some((Two, g.turn)));
        assert_eq!(p.library.len(), 1);
        assert!(p.battlefield.iter().all(|b| !b.card.has_type("Food")));
        assert_eq!(
            if exile {
                p.exile.len()
            } else {
                p.graveyard.len()
            },
            5
        );
    }
}

#[test]
fn declining_the_return_only_makes_food_when_a_squirrel_is_controlled() {
    for own in [false, true] {
        let (mut p, mut q) = (Player::default(), Player::default());
        if own {
            p.put_in_play(card("Universal Automaton"));
        } else {
            q.put_in_play(card("Universal Automaton"));
        }
        p.library.push(card("Universal Automaton"));
        let mut g = cast("Cache Grab", p, q);
        g.resolve_milled_permanent_with(|_| None).unwrap();
        let p = g.player(One);
        assert!(p.hand.is_empty());
        assert_eq!(
            p.battlefield
                .iter()
                .filter(|b| b.card.is_token && b.card.has_type("Food"))
                .count(),
            usize::from(own)
        );
    }
}

#[test]
fn paid_search_can_be_declined_or_fail_to_find_and_invalid_choices_are_atomic() {
    let mut p = Player::default();
    p.hand.push(card("Plains"));
    p.library = ["Island", "Grizzly Bears", "Forest", "Mountain", "Swamp"]
        .map(card)
        .to_vec();
    let mut g = cast("Formidable Speaker", p, Player::default());
    g.resolve_top().unwrap();
    let library = |g: &Game| {
        g.player(One)
            .library
            .iter()
            .map(|c| c.game_id)
            .collect::<Vec<_>>()
    };
    let original = library(&g);
    for (discard, depth) in [
        (None, Some(3)),
        (Some(1), None),
        (Some(0), Some(0)),
        (Some(0), Some(5)),
    ] {
        assert!(g.resolve_discard_to_search(discard, depth).is_err());
        assert_eq!(
            (
                g.stack_size(),
                g.player(One).hand.len(),
                g.player(One).graveyard.len()
            ),
            (1, 1, 0)
        );
        assert_eq!(library(&g), original);
    }
    let mut decline = g.clone();
    decline.resolve_discard_to_search(None, None).unwrap();
    assert_eq!(library(&decline), original);
    assert_eq!(decline.player(One).hand[0].name, "Plains");
    let mut fail = g.clone();
    let mut shuffled = g.clone();
    shuffled.shuffle_library(One);
    fail.resolve_discard_to_search(Some(0), None).unwrap();
    assert_eq!(library(&fail), library(&shuffled));
    assert_ne!(library(&fail), original);
    assert!(fail.player(One).hand.is_empty());
    assert_eq!(fail.player(One).graveyard[0].name, "Plains");
    g.resolve_discard_to_search(Some(0), Some(3)).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Grizzly Bears");
    assert_eq!(g.player(One).hand[0].seen_in_hand_by, Some((Two, g.turn)));
    assert!(
        g.game_log(GameLogVerbosity::Medium).any(
            |e| matches!(e, GameLogEntry::Revealed {player:One,name} if name=="Grizzly Bears")
        )
    );
}
