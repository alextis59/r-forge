use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, GameLogEntry, GameLogVerbosity, LibraryChoice, Phase, Player,
        Seat::{One, Two},
        depths::PermanentRef,
        loyalty::{Play, Targets},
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
fn player(board: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in board {
        p.put_in_play(card(name));
    }
    p.library = vec![card("Island"); 10];
    p
}

#[test]
fn the_affected_player_can_choose_either_order_and_each_source_applies_only_once() {
    let initial = Game::new([player(&["Quantum Riddler"]), player(&["Alms Collector"])]);
    let riddler = PermanentRef {
        controller: One,
        id: initial.player(One).battlefield[0].id,
    };
    let collector = PermanentRef {
        controller: Two,
        id: initial.player(Two).battlefield[0].id,
    };
    for (first, hand) in [(riddler, 1), (collector, 2)] {
        let mut game = initial.clone();
        game.draw_cards_with_replacement_order(One, 2, [&[first], &[]]);
        assert_eq!(game.player(One).hand.len(), hand);
        assert_eq!(game.player(Two).hand.len(), 1);
    }
    let mut game = initial;
    game.move_from_battlefield(One, riddler.id, Destination::Graveyard)
        .unwrap();
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 1);
    assert!(game.player(Two).hand.is_empty());
}

#[test]
fn explicit_dredge_replaces_one_of_the_extra_draws_and_preserves_a_rejected_choice() {
    let mut p = player(&["Quantum Riddler"]);
    p.graveyard.push(card("Greater Mossdog"));
    let initial = Game::new([p, player(&[])]);
    let id = initial.player(One).graveyard[0].graveyard_id.unwrap();
    let mut g = initial.clone();
    assert!(g.draw_with_dredge(One, Some(id + 1)).is_err());
    assert_eq!(g.player(One).library.len(), 10);
    assert!(g.player(One).hand.is_empty());
    g.draw_with_dredge(One, Some(id)).unwrap();
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Greater Mossdog", "Island"]
    );
    assert_eq!(g.player(One).library.len(), 6);

    let mut g = initial;
    g.draw_with_dredge(One, None).unwrap();
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Island", "Greater Mossdog"]
    );
    assert_eq!(g.player(One).library.len(), 6);
}

#[test]
fn narset_reveals_only_an_eligible_pick_and_randomizes_the_rest_independently_of_the_supplied_order()
 {
    let mut p = player(&["Narset, Parter of Veils"]);
    p.library = [
        "Lightning Bolt",
        "Island",
        "Grizzly Bears",
        "Forest",
        "Ponder",
    ]
    .iter()
    .map(|n| card(n))
    .collect();
    let mut game = Game::new([p, player(&[])]);
    game.phase = Phase::Main1;
    let host = game.player(One).battlefield[0].id;
    game.activate_loyalty(
        One,
        Play {
            source: host,
            ability: 0,
            x: 0,
            targets: Targets::None,
        },
    )
    .unwrap();
    assert_eq!(game.player(One).battlefield[0].loyalty_counters, 3);
    let resolve = |game: &mut Game, keep: &[usize], rest: &[usize]| {
        game.resolve_top_with_library_choices(&[LibraryChoice {
            keep: keep.to_vec(),
            rest: rest.to_vec(),
        }])
    };
    for keep in [1, 2, 4] {
        assert!(resolve(&mut game, &[keep], &[0, 2, 3]).is_err());
        assert_eq!(game.stack_size(), 1);
    }
    let mut permutations = std::collections::BTreeSet::new();
    for seed in 1..13 {
        let mut chosen = game.clone();
        chosen.set_random_seed(seed);
        let mut reversed = chosen.clone();
        resolve(&mut chosen, &[0], &[1, 2, 3]).unwrap();
        resolve(&mut reversed, &[0], &[3, 2, 1]).unwrap();
        let names = |g: &Game<'static>| {
            g.player(One)
                .library
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>()
        };
        let library = names(&chosen);
        assert_eq!(library, names(&reversed));
        assert_eq!(library.last(), Some(&"Lightning Bolt"));
        permutations.insert(library);
        assert_eq!(chosen.player(One).hand[0].name, "Ponder");
        assert_eq!(
            chosen.player(One).hand[0].seen_in_hand_by,
            Some((Two, chosen.turn))
        );
        assert!(
            chosen.game_log(GameLogVerbosity::High).any(
                |line| matches!(line,GameLogEntry::Revealed {player:One,name} if name=="Ponder")
            )
        );
    }
    assert!(permutations.len() > 1);
    resolve(&mut game, &[], &[0, 1, 2, 3]).unwrap();
    assert!(game.player(One).hand.is_empty());
    assert_eq!(
        game.player(One).library.last().unwrap().name,
        "Lightning Bolt"
    );
}
