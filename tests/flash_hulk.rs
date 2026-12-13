use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{Card, Destination, Game, Phase, Player, Seat, Target},
};
use std::sync::OnceLock;

use Seat::{One, Two};

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn flash_player(forests: usize) -> Player<'static> {
    let mut actor = Player::default();
    actor.hand = vec![card("Flash"), card("Protean Hulk")];
    actor.put_in_play(card("Island"));
    for _ in 0..forests {
        actor.put_in_play(card("Forest"));
    }
    actor
}

fn fixture(mut actor: Player<'static>, cage: bool, library: &[&str]) -> Game<'static> {
    actor.library = library.iter().rev().map(|name| card(name)).collect();
    let mut defender = Player::default();
    if cage {
        defender.put_in_play(card("Grafdigger's Cage"));
    }
    let mut game = Game::new([actor, defender]);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

#[test]
fn flash_offers_to_keep_a_creature_and_hulk_searches_with_a_shared_budget() {
    let library = [
        "Grizzly Bears",
        "Hill Giant",
        "Ornithopter",
        "Colossal Dreadmaw",
        "Forest",
    ];
    for label in ["decline", "pay", "sacrifice", "empty", "cage"] {
        let kept = label == "pay";
        let declined = label == "decline";
        let hulk_died = !kept && !declined;
        let mut game = fixture(
            flash_player(if kept { 6 } else { 1 }),
            label == "cage",
            &library,
        );
        game.cast_main(0, Target::None).unwrap();
        if label == "sacrifice" {
            assert!(
                game.resolve_hand_placement_with_payment(Some(0), true)
                    .is_err()
            );
            assert_eq!(game.stack_size(), 1);
            assert_eq!(game.player(One).hand[0].name, "Protean Hulk");
            assert!(game.player(One).graveyard.is_empty());
        }
        game.resolve_hand_placement_with_payment((!declined).then_some(0), kept)
            .unwrap();
        let actor = game.player(One);
        let hand = actor.hand.iter().any(|c| c.name == "Protean Hulk");
        let board = actor
            .battlefield
            .iter()
            .any(|b| b.card.name == "Protean Hulk");
        let graveyard = actor.graveyard.iter().any(|c| c.name == "Protean Hulk");
        let tapped = actor.battlefield.iter().filter(|b| b.tapped).count();
        assert_eq!((hand, board, graveyard), (declined, kept, hulk_died));
        assert_eq!(game.stack_size(), usize::from(hulk_died));
        assert_eq!(tapped, if kept { 7 } else { 2 });
        println!(
            "TRACE flash-hulk|flash-{label}|{hand}|{board}|{graveyard}|{}|{tapped}",
            game.stack_size()
        );
        if hulk_died {
            if label == "sacrifice" {
                for invalid in [&[0, 0][..], &[0, 3], &[4], &[5]] {
                    assert!(game.resolve_library_permanents(invalid).is_err());
                    assert_eq!(game.player(One).library.len(), library.len());
                    assert_eq!(game.stack_size(), 1);
                }
                println!("TRACE flash-hulk|budget-filters-large-creature");
            }
            let picks: &[usize] = if label == "empty" { &[] } else { &[0, 1, 2] };
            let shuffled = (label != "sacrifice").then(|| {
                let mut expected = game.clone();
                expected.shuffle_library(One);
                expected
                    .player(One)
                    .library
                    .iter()
                    .map(|c| c.name)
                    .collect::<Vec<_>>()
            });
            game.resolve_library_permanents(picks).unwrap();
            let actor = game.player(One);
            let mut found: Vec<_> = actor
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .map(|b| b.card.name)
                .collect();
            found.sort_unstable();
            let removed = library.len() - actor.library.len();
            if label == "sacrifice" {
                assert_eq!(found, ["Grizzly Bears", "Hill Giant", "Ornithopter"]);
                assert_eq!(removed, 3);
            } else {
                assert!(found.is_empty());
                assert_eq!(removed, 0);
                assert!(actor.library.iter().map(|c| c.name).eq(shuffled.unwrap()));
            }
            assert_eq!(game.stack_size(), 0);
            println!(
                "TRACE flash-hulk|search-{label}|{}|{removed}|{}",
                found.join(","),
                game.stack_size()
            );
        }
    }
}

#[test]
fn the_trigger_uses_the_last_controller_and_selected_creatures_enter_together() {
    let mut owner = Player::default();
    owner.put_in_play(card("Protean Hulk"));
    let mut thief = Player::default();
    thief.library = vec![card("Runeclaw Bear"), card("Grizzly Bears")];
    thief.hand.push(card("Act of Treason"));
    for name in ["Mana Echoes", "Mountain", "Mountain", "Mountain"] {
        thief.put_in_play(card(name));
    }
    let mut game = Game::with_starting_player([owner, thief], Two);
    game.phase = Phase::Main1;
    let id = game.player(One).battlefield[0].id;
    game.cast_main(
        0,
        Target::Creature {
            controller: One,
            id,
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    let id = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Protean Hulk")
        .unwrap()
        .id;
    game.move_from_battlefield(Two, id, Destination::Graveyard)
        .unwrap();
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Protean Hulk")
    );
    game.resolve_library_permanents(&[0, 1]).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).mana_pool.len(), 4);
    assert!(game.player(Two).library.is_empty());
}

#[test]
fn ai_can_spend_two_mana_on_flash_and_find_creatures_with_hulk() {
    let mut game = fixture(flash_player(1), false, &["Grizzly Bears", "Hill Giant"]);
    let play = choose_priority_play(&mut game, One, AiPolicy::default());
    assert!(matches!(play, Some(PriorityPlay::Cast(..))));
    game.play_priority_action(One, play.unwrap()).unwrap();
    game.resolve_stack().unwrap();
    let actor = game.player(One);
    assert!(actor.hand.is_empty());
    assert!(actor.library.is_empty());
    assert!(
        actor
            .battlefield
            .iter()
            .any(|b| b.card.name == "Hill Giant")
    );
}

#[test]
fn flash_keeps_its_colored_cost_and_the_ai_holds_it_without_a_creature() {
    let mut actor = flash_player(1);
    for _ in 0..5 {
        actor.put_in_play(card("Plains"));
    }
    let mut game = fixture(actor, false, &[]);
    game.cast_main(0, Target::None).unwrap();
    assert!(
        game.resolve_hand_placement_with_payment(Some(0), true)
            .is_err()
    );
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| !b.tapped)
            .count(),
        5
    );
    game.resolve_hand_placement_with_payment(Some(0), false)
        .unwrap();
    assert_eq!(game.stack_size(), 1);

    let mut actor = flash_player(1);
    actor.hand.pop();
    let mut game = fixture(actor, false, &[]);
    assert!(choose_priority_play(&mut game, One, AiPolicy::default()).is_none());
    game.cast_main(0, Target::None).unwrap();
    assert!(
        game.resolve_hand_placement_with_payment(Some(0), false)
            .is_err()
    );
    game.resolve_hand_placement_with_payment(None, false)
        .unwrap();
}
