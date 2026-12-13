use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, Destination, Game, LibraryChoice, Phase, Player,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static FORGE: OnceLock<Catalog> = OnceLock::new();
    let catalog = FORGE.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str], graveyard: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = vec![card("Island"); 4];
    player.hand = hand.iter().map(|name| card(name)).collect();
    player.graveyard = graveyard.iter().map(|name| card(name)).collect();
    for name in board {
        player.put_in_play(card(name));
        player.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    player
}

#[test]
fn frog_draws_once_after_hitting_a_player_or_a_planeswalker() {
    for (mode, board) in [
        ("player", &[][..]),
        ("walker", &["Jace Beleren"][..]),
        ("blocked", &["Hill Giant"][..]),
    ] {
        let mut game = Game::new([
            player(&["Psychic Frog"], &["Swamp"], &[]),
            player(board, &[], &[]),
        ]);
        let frog = game.player(One).battlefield[0].id;
        game.phase = Phase::Combat;
        game.activate_board_ability_discarding(
            Play {
                source: PermanentRef {
                    controller: One,
                    id: frog,
                },
                ability: 0,
                targets: Targets::All,
            },
            0,
        )
        .unwrap();
        assert!(game.player(One).hand.is_empty());
        game.resolve_stack().unwrap();
        assert_eq!(
            game.player(One).battlefield[0].power_toughness(),
            Some((2, 3))
        );
        let defenders = if mode == "walker" {
            vec![(0, game.player(Two).battlefield[0].id)]
        } else {
            vec![]
        };
        game.declare_attacks_at(&[0], &defenders, |_| true).unwrap();
        game.declare_blocks(&[Attack {
            attacker: 0,
            blockers: if mode == "blocked" { vec![0] } else { vec![] },
        }])
        .unwrap();
        game.advance_combat_damage().unwrap();
        assert_eq!(game.stack_size(), usize::from(mode != "blocked"));
        if mode == "walker" {
            assert_eq!(game.player(Two).battlefield[0].loyalty_counters, 1);
            game.move_from_battlefield(One, frog, Destination::Exile)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let hand = game.player(One).hand.len();
        let life = game.player(Two).life;
        assert_eq!(
            (hand, life),
            match mode {
                "player" => (1, 18),
                "walker" => (1, 20),
                _ => (0, 20),
            }
        );
        println!("TRACE frog-flow|frog-{mode}|{hand}|{life}");
    }
}

#[test]
fn frog_exiles_three_cards_before_gaining_flying_until_cleanup() {
    let mut game = Game::new([
        player(&["Psychic Frog"], &[], &["Swamp", "Forest", "Plains"]),
        player(&[], &[], &[]),
    ]);
    game.phase = Phase::Main1;
    let frog = game.player(One).battlefield[0].id;
    let fuel: Vec<_> = game
        .player(One)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    assert!(
        game.activate_graveyard_pump(One, frog, &[fuel[0]; 3])
            .is_err()
    );
    assert_eq!(game.player(One).graveyard.len(), 3);
    game.activate_graveyard_pump(One, frog, &fuel).unwrap();
    assert!(game.player(One).graveyard.is_empty());
    assert_eq!(game.player(One).exile.len(), 3);
    assert!(!game.player(One).battlefield[0].keywords().flying);
    game.resolve_top().unwrap();
    assert!(game.player(One).battlefield[0].keywords().flying);
    println!(
        "TRACE frog-flow|frog-flight|{}|{}",
        game.player(One).exile.len(),
        game.player(One).battlefield[0].keywords().flying
    );
    game.phase = Phase::End;
    game.advance().unwrap();
    assert!(!game.player(One).battlefield[0].keywords().flying);
}

#[test]
fn flow_state_checks_graveyard_types_and_keeps_the_unchosen_cards_in_bottom_order() {
    for (mode, graveyard, keep, rest, expected) in [
        ("empty", &[][..], &[1][..], &[2, 0][..], &["Plains"][..]),
        (
            "instants",
            &["Brainstorm", "Opt"][..],
            &[1][..],
            &[2, 0][..],
            &["Plains"][..],
        ),
        (
            "both",
            &["Brainstorm", "Ponder"][..],
            &[1, 0][..],
            &[2][..],
            &["Forest", "Plains"][..],
        ),
    ] {
        let mut one = player(&["Island", "Island"], &["Flow State"], graveyard);
        one.library = ["Island", "Swamp", "Plains", "Forest"].map(card).to_vec();
        let mut game = Game::new([one, player(&[], &[], &[])]);
        game.phase = Phase::Main1;
        game.cast_from(CastFrom::Hand(0), Target::None).unwrap();
        let bad = LibraryChoice {
            keep: rest.to_vec(),
            rest: keep.to_vec(),
        };
        assert!(game.resolve_top_with_library_choices(&[bad]).is_err());
        game.resolve_top_with_library_choices(&[LibraryChoice {
            keep: keep.to_vec(),
            rest: rest.to_vec(),
        }])
        .unwrap();
        let hand: Vec<_> = game.player(One).hand.iter().map(|c| c.name).collect();
        assert_eq!(hand, expected);
        let library: Vec<_> = game
            .player(One)
            .library
            .iter()
            .rev()
            .map(|c| c.name)
            .collect();
        assert_eq!(
            library,
            if keep.len() == 1 {
                vec!["Island", "Swamp", "Forest"]
            } else {
                vec!["Island", "Swamp"]
            }
        );
        println!(
            "TRACE frog-flow|flow-{mode}|{}|{}",
            hand.len(),
            library.len()
        );
    }
}

#[test]
fn flow_state_checks_the_graveyard_again_after_a_response() {
    let mut game = Game::new([
        player(
            &["Island", "Island"],
            &["Flow State"],
            &["Brainstorm", "Ponder"],
        ),
        player(&["Tormod's Crypt"], &[], &[]),
    ]);
    game.phase = Phase::Main1;
    game.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    game.activate_board_ability(Play {
        source: PermanentRef {
            controller: Two,
            id: game.player(Two).battlefield[0].id,
        },
        ability: 0,
        targets: Targets::Player(One),
    })
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).exile.len(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).hand.len(), 1);
}
