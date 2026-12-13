use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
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
fn cast(name: &str) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    for _ in 0..8 {
        p.put_in_play(card("Island"));
    }
    q.put_in_play(card("Forest"));
    q.battlefield[0].tapped = true;
    p.hand.push(card(name));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g
}
fn tapped(g: &Game, s: Seat) -> Vec<PermanentRef> {
    g.player(s)
        .battlefield
        .iter()
        .filter(|b| b.tapped)
        .map(|b| PermanentRef {
            controller: s,
            id: b.id,
        })
        .collect()
}
#[test]
fn untap_triggers_use_the_printed_limit_and_allow_declining_or_choosing_an_opposing_land() {
    for (name, n) in [
        ("Peregrine Drake", 5),
        ("Great Whale", 7),
        ("Palinchron", 7),
    ] {
        let board = cast(name);
        assert_eq!(board.stack_size(), 1);
        let own = tapped(&board, One);
        let enemy = tapped(&board, Two)[0];
        assert_eq!(own.len(), n);
        let mut g = board.clone();
        let mut excessive = own.clone();
        excessive.push(enemy);
        for choices in [&excessive[..], &[own[0], own[0]]] {
            assert!(g.resolve_untap_lands(choices).is_err());
            assert_eq!(g.stack_size(), 1);
            assert_eq!(tapped(&g, One), own);
        }
        g.resolve_untap_lands(&[enemy, own[0]]).unwrap();
        assert!(tapped(&g, Two).is_empty());
        assert_eq!(tapped(&g, One).len(), n - 1);
        let mut g = board.clone();
        g.resolve_untap_lands(&[]).unwrap();
        assert_eq!(tapped(&g, One).len(), n);
        let mut g = board;
        g.resolve_top().unwrap();
        assert!(tapped(&g, One).is_empty());
        assert_eq!(tapped(&g, Two), vec![enemy]);
    }
}
#[test]
fn palinchron_returns_to_its_owners_hand_after_paying_four_mana() {
    let mut g = cast("Palinchron");
    g.resolve_top().unwrap();
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    let play = Play {
        source,
        ability: 0,
        targets: Targets::All,
    };
    g.activate_board_ability(play).unwrap();
    assert_eq!(tapped(&g, One).len(), 4);
    g.activate_board_ability(play).unwrap();
    assert_eq!(tapped(&g, One).len(), 8);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Palinchron");
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
}
