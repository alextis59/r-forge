use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
        mana_loops,
    },
    mana::Color,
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

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p.library = vec![card("Island"); 4];
    p
}

fn game(a: Player<'static>, b: Player<'static>) -> Game<'static> {
    let mut g = Game::new([a, b]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g
}

fn pool(g: &Game, seat: Seat) -> usize {
    g.player(seat).mana_pool.len()
}

fn make_sliver(g: &mut Game) {
    let queen = g.player(One).battlefield[0].id;
    g.activate_tokens(One, queen).unwrap();
    g.resolve_top().unwrap();
}

#[test]
fn mana_echoes_counts_creatures_at_resolution_and_uses_the_entrants_last_known_types() {
    for (label, expected) in [
        ("normal", 2),
        ("source-left", 2),
        ("token-left", 1),
        ("decline", 0),
    ] {
        let mut g = game(
            player(&["Sliver Queen", "Mana Echoes", "Plains", "Plains"], &[]),
            player(&[], &[]),
        );
        make_sliver(&mut g);
        assert_eq!((pool(&g, One), g.stack_size()), (0, 1));
        println!("TRACE entry-mana|queued-{label}|0|1");
        if label == "source-left" {
            let id = g.player(One).battlefield[1].id;
            g.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
        }
        if label == "token-left" {
            let token = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.is_token)
                .unwrap()
                .id;
            g.move_from_battlefield(One, token, Destination::Graveyard)
                .unwrap();
        }
        if label == "decline" {
            g.resolve_optional_permanent_trigger(false).unwrap();
        } else {
            g.resolve_top().unwrap();
        }
        assert_eq!((pool(&g, One), g.stack_size()), (expected, 0));
        assert!(
            g.player(One)
                .mana_pool
                .iter()
                .all(|&mana| mana == 1 << Color::Colorless as u8)
        );
        println!("TRACE entry-mana|resolved-{label}|{expected}|0");
    }
}

#[test]
fn simultaneous_opposing_tokens_trigger_echoes_individually_and_include_changelings() {
    let mut g = game(
        player(
            &[
                "Mana Echoes",
                "Elite Vanguard",
                "Universal Automaton",
                "Panharmonicon",
            ],
            &[],
        ),
        player(&[], &["Raise the Alarm"]),
    );
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        2
    );
    assert_eq!(g.stack_size(), 4);
    for n in 1..=4 {
        g.resolve_top().unwrap();
        assert_eq!(pool(&g, One), n * 2);
        assert_eq!(pool(&g, Two), 0);
    }
}

#[test]
fn triggered_mana_supports_fixed_colors_explicit_choices_and_spending_restrictions() {
    for (name, expected) in [
        ("Burning-Tree Emissary", vec![8, 16]),
        ("Priest of Gix", vec![4, 4, 4]),
        ("Iridescent Tiger", vec![1, 2, 4, 8, 16]),
    ] {
        let mut g = game(player(&[], &[name]), player(&[], &[]));
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!((pool(&g, One), g.stack_size()), (0, 1));
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).mana_pool, expected);
        let counts: Vec<_> = (0..6)
            .map(|color| {
                expected
                    .iter()
                    .filter(|&&m| m == 1 << color)
                    .count()
                    .to_string()
            })
            .collect();
        println!("TRACE entry-mana|fixed-{name}|{}", counts.join(","));
    }

    let mut g = game(
        player(&["Dal R'El, Augment Orphan"], &["Plains"]),
        player(&[], &[]),
    );
    g.play_land(0).unwrap();
    assert!(g.resolve_entry_mana(&[Color::Blue]).is_err());
    assert_eq!((pool(&g, One), g.stack_size()), (0, 1));
    g.resolve_choosing_color(Color::Green).unwrap();
    assert_eq!(g.player(One).mana_pool, [16]);

    let restricted_mana = parse_card(concat!(
        "Name:Restricted mana fixture\nManaCost:2\nTypes:Creature Human\nPT:2/2\n",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ AddMana\n",
        "SVar:AddMana:DB$ Mana | Produced$ C | Amount$ 3 | RestrictValid$ Spell.Creature\n",
    )).unwrap();
    let mut p = player(&[], &["Mind Stone", "Darksteel Myr"]);
    p.hand.insert(0, restricted_mana);
    let mut g = game(p, player(&[], &[]));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(pool(&g, One), 0);
    assert_eq!(g.player(One).restricted_mana_pool.len(), 3);
    assert!(g.cast_main(0, Target::None).is_err());
    g.cast_main(1, Target::None).unwrap();
    assert!(g.player(One).restricted_mana_pool.is_empty());
    g.resolve_top().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Darksteel Myr")
    );
}

#[test]
fn dal_rel_can_sacrifice_a_land_to_draw() {
    let mut g = game(
        player(
            &["Dal R'El, Augment Orphan", "Plains", "Plains", "Plains"],
            &[],
        ),
        player(&[], &[]),
    );
    let dal = g.player(One).battlefield[0].id;
    let land = g.player(One).battlefield[1].id;
    let draw = Play {
        source: PermanentRef {
            controller: One,
            id: dal,
        },
        ability: 0,
        targets: Targets::All,
    };

    assert!(g.activate_board_ability_sacrificing(draw, &[dal]).is_err());
    assert_eq!(g.stack_size(), 0);
    assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));

    g.activate_board_ability_sacrificing(draw, &[land]).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Plains");
    assert!(g.player(One).hand.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Island");
}

#[test]
fn carnival_of_souls_loses_life_and_adds_mana_for_each_entrant() {
    let mut g = game(
        player(&["Carnival of Souls"], &[]),
        player(&["Bloodletter of Aclazotz"], &["Raise the Alarm"]),
    );
    g.active = Two;
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        (g.player(One).life, pool(&g, One), g.stack_size()),
        (20, 0, 2)
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 16);
    assert_eq!(g.player(One).mana_pool, [4, 4]);
}

#[test]
fn ai_uses_sliver_queen_to_build_enough_attackers_with_mana_echoes() {
    let mut foe = player(&["Grizzly Bears"], &[]);
    foe.life = 4;
    let mut g = game(
        player(&["Sliver Queen", "Mana Echoes", "Plains", "Plains"], &[]),
        foe,
    );
    let is_loop = |play| {
        matches!(
            play,
            PriorityPlay::ManaLoop(mana_loops::Play::CreateSliver { .. })
        )
    };
    for _ in 0..5 {
        let choice = choose_priority_play(&mut g, One, AiPolicy::default()).unwrap();
        assert!(is_loop(choice.clone()));
        g.play_priority_action(One, choice).unwrap();
        g.resolve_stack().unwrap();
    }
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        5
    );
    assert_eq!(pool(&g, One), 12);
    assert!(!choose_priority_play(&mut g, One, AiPolicy::default()).is_some_and(is_loop));
}

#[test]
#[ignore = "timed comparison with Java"]
fn echoes_benchmark() {
    use std::time::Instant;

    for batch in 0..9 {
        let mut g = game(
            player(&["Sliver Queen", "Mana Echoes", "Plains", "Plains"], &[]),
            player(&[], &[]),
        );
        let start = Instant::now();
        for _ in 0..100 {
            make_sliver(&mut g);
            g.resolve_top().unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|body| body.card.is_token)
                .count(),
            100
        );
        assert_eq!((pool(&g, One), g.stack_size()), (4952, 0));
        assert!(
            g.player(One)
                .mana_pool
                .iter()
                .all(|&mana| mana == 1 << Color::Colorless as u8)
        );
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
