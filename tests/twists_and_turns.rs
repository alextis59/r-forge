use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, LibraryChoice, Phase, Player, Seat, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

use Seat::{One, Three, Two};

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

fn fixture(board: &[&str], top_first: &[&str]) -> Game<'static> {
    let mut player = Player::default();
    player.library = top_first.iter().rev().map(|name| card(name)).collect();
    for &name in board {
        player.put_in_play(card(name));
    }
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    game
}

fn permanent(game: &Game, name: &str) -> PermanentRef {
    PermanentRef {
        controller: One,
        id: game
            .player(One)
            .battlefield
            .iter()
            .find(|body| body.card.name == name)
            .unwrap()
            .id,
    }
}

fn queue_spell(game: &mut Game<'static>, name: &str) {
    let hand = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    game.cast_without_paying(One, hand, Target::None).unwrap();
}

fn enter_land(game: &mut Game<'static>, controller: Seat) {
    let index = game.player(controller).hand.len();
    game.add_card_to_zone(controller, PlayerZone::Hand, card("Forest"));
    game.put_from_hand_onto_battlefield(controller, index)
        .unwrap();
}

fn activate_maze(game: &mut Game<'static>, source: PermanentRef) {
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
}

#[test]
fn trace_twists_checks_seven_lands_when_triggering_and_resolving() {
    let mut game = fixture(
        &[
            "Grizzly Bears",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
        ],
        &["Forest"; 6],
    );
    queue_spell(&mut game, "Twists and Turns");
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    game.choose_triggered_explorer(permanent(&game, "Grizzly Bears"))
        .unwrap();
    game.resolve_top().unwrap();
    let player = game.player(One);
    assert_eq!(
        (
            player.explored_this_turn,
            player.scry_this_turn,
            player.hand.len()
        ),
        (1, 1, 1)
    );
    println!(
        "TRACE twists|enter|{}|{}|{}",
        player.explored_this_turn,
        player.scry_this_turn,
        player.hand.len()
    );

    let twists = permanent(&game, "Twists and Turns");
    let host = game.player(One).battlefield.last().unwrap();
    let physical = host.card.game_id;
    let visit = host.card.zone_changes;
    enter_land(&mut game, Two);
    enter_land(&mut game, One);
    assert_eq!(game.stack_size(), 0);
    println!("TRACE twists|six-lands|{}", game.stack_size());

    enter_land(&mut game, One);
    assert_eq!(game.stack_size(), 1);
    let mut removed = game.clone();
    let forest = permanent(&removed, "Forest");
    removed
        .move_from_battlefield(One, forest.id, Destination::Graveyard)
        .unwrap();
    removed.resolve_top().unwrap();
    assert_eq!(permanent(&removed, "Twists and Turns"), twists);
    println!(
        "TRACE twists|lost-seventh|{}",
        removed
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == twists.id)
            .unwrap()
            .card
            .name
    );

    enter_land(&mut game, One);
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(permanent(&game, "Mycoid Maze"), twists);
    let host = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.id == twists.id)
        .unwrap();
    assert!(host.card.is_transformed() && host.card.is_land());
    assert_eq!(
        (host.card.game_id, host.card.zone_changes),
        (physical, visit)
    );
    game.activate_mana(One, twists.id, Color::Green, None)
        .unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 1);
    println!(
        "TRACE twists|two-triggers|{}|{}|{}",
        host_name(&game, twists),
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land())
            .count(),
        game.player(One).mana_pool.len()
    );
}

fn host_name<'a>(game: &Game<'a>, host: PermanentRef) -> &'a str {
    game.player(host.controller)
        .battlefield
        .iter()
        .find(|b| b.id == host.id)
        .unwrap()
        .card
        .name
}

#[test]
fn trace_mycoid_maze_reveals_one_creature_and_randomizes_only_the_remainder() {
    let mut game = fixture(
        &["Twists and Turns", "Forest", "Forest", "Forest", "Forest"],
        &[
            "Forest",
            "Hill Giant",
            "Lightning Bolt",
            "Mountain",
            "Island",
        ],
    );
    let maze = permanent(&game, "Twists and Turns");
    assert!(game.transform_permanent(maze));
    activate_maze(&mut game, maze);
    assert!(game.player(One).battlefield[0].tapped);
    let illegal = LibraryChoice {
        keep: vec![0],
        rest: vec![1, 2, 3],
    };
    assert_eq!(
        game.resolve_top_with_library_choices(&[illegal]),
        Err("illegal card selected from the library"),
    );
    assert_eq!(game.stack_size(), 1);
    assert!(game.player(One).hand.is_empty());

    let mut declined = game.clone();
    let mut other_order = game.clone();
    declined
        .resolve_top_with_library_choices(&[LibraryChoice {
            keep: vec![],
            rest: vec![0, 1, 2, 3],
        }])
        .unwrap();
    other_order
        .resolve_top_with_library_choices(&[LibraryChoice {
            keep: vec![],
            rest: vec![3, 1, 0, 2],
        }])
        .unwrap();
    let names = |game: &Game<'static>| {
        game.player(One)
            .library
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&declined), names(&other_order));
    assert!(declined.player(One).hand.is_empty());
    assert_eq!(declined.player(One).library.last().unwrap().name, "Island");
    println!(
        "TRACE twists|decline|{}|{}|{}",
        declined.player(One).hand.len(),
        declined.player(One).library.len(),
        declined.player(One).library.last().unwrap().name
    );

    game.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![1],
        rest: vec![0, 2, 3],
    }])
    .unwrap();
    let p = game.player(One);
    assert_eq!(p.hand[0].name, "Hill Giant");
    assert!(p.hand[0].revealed_in_hand);
    assert_eq!(p.library.last().unwrap().name, "Island");
    let mut bottom: Vec<_> = p.library[..3].iter().map(|card| card.name).collect();
    bottom.sort_unstable();
    assert_eq!(bottom, ["Forest", "Lightning Bolt", "Mountain"]);
    println!(
        "TRACE twists|keep|{}|{}|{}|{}",
        p.hand[0].name,
        p.library.len(),
        p.library.last().unwrap().name,
        bottom.join(",")
    );
}

#[test]
fn trace_optional_filtered_spell_can_take_multiple_cards() {
    let mut game = fixture(
        &[],
        &[
            "Lightning Bolt",
            "Forest",
            "Grizzly Bears",
            "Unsummon",
            "Island",
        ],
    );
    queue_spell(&mut game, "Uncovered Clues");
    game.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![0, 3],
        rest: vec![1, 2],
    }])
    .unwrap();
    let p = game.player(One);
    let mut chosen: Vec<_> = p.hand.iter().map(|c| c.name).collect();
    chosen.sort_unstable();
    assert_eq!(chosen, ["Lightning Bolt", "Unsummon"]);
    assert!(p.hand.iter().all(|c| c.revealed_in_hand));
    assert_eq!(p.library.last().unwrap().name, "Island");
    println!(
        "TRACE twists|uncovered-clues|{}|{}",
        chosen.join(","),
        p.library.last().unwrap().name
    );
}

#[test]
fn filtered_dig_from_a_nontransforming_permanent_runs_through_board_abilities() {
    let mut game = fixture(
        &[
            "Brightwood Tracker",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
        ],
        &["Plains", "Grizzly Bears", "Forest", "Island"],
    );
    let tracker = permanent(&game, "Brightwood Tracker");
    game.activate_board_ability(Play {
        source: tracker,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Grizzly Bears");
    assert!(game.player(One).battlefield.iter().all(|b| b.tapped));
}

#[test]
fn trace_collected_company_enters_creatures_together_and_respects_the_cage() {
    let mut game = fixture(
        &[],
        &[
            "Mountain",
            "Soul Warden",
            "Hill Giant",
            "Mountain",
            "Soul Warden",
            "Forest",
            "Island",
        ],
    );
    queue_spell(&mut game, "Collected Company");
    let mut caged = game.clone();
    caged.add_scenario_battlefield_card(Two, card("Grafdigger's Cage"));
    let invalid = LibraryChoice {
        keep: vec![2],
        rest: vec![0, 1, 3, 4, 5],
    };
    assert_eq!(
        game.resolve_top_with_library_choices(&[invalid]),
        Err("illegal card selected from the library"),
    );
    let wardens = LibraryChoice {
        keep: vec![1, 4],
        rest: vec![0, 2, 3, 5],
    };
    caged
        .resolve_top_with_library_choices(std::slice::from_ref(&wardens))
        .unwrap();
    let p = caged.player(One);
    assert!(p.battlefield.is_empty());
    assert_eq!(p.library.last().unwrap().name, "Soul Warden");
    assert_eq!(p.library.len(), 7);
    println!(
        "TRACE twists|cage|{}|{}|{}",
        p.battlefield.len(),
        p.library.len(),
        p.library.last().unwrap().name
    );

    game.resolve_top_with_library_choices(&[wardens]).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    let p = game.player(One);
    assert_eq!(
        p.battlefield
            .iter()
            .filter(|b| b.card.name == "Soul Warden")
            .count(),
        2
    );
    assert_eq!(p.life, 22);
    assert_eq!(p.library.last().unwrap().name, "Island");
    println!(
        "TRACE twists|company|{}|{}|{}",
        p.battlefield.len(),
        p.life,
        p.library.last().unwrap().name
    );
}

#[test]
fn filtered_dig_can_put_lands_onto_the_battlefield_tapped() {
    let mut game = fixture(&[], &["Mountain", "Lightning Bolt", "Forest", "Island"]);
    queue_spell(&mut game, "Cartographer's Survey");
    game.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![0, 2],
        rest: vec![1, 3],
    }])
    .unwrap();
    let p = game.player(One);
    assert_eq!(p.battlefield.len(), 2);
    assert!(
        p.battlefield
            .iter()
            .all(|body| body.tapped && body.card.is_land())
    );
    assert_eq!(p.remaining_land_plays(), 1);
}

#[test]
fn a_third_seat_can_reveal_a_library_selection_to_the_table() {
    let mut chooser = Player::default();
    chooser.hand.push(card("Uncovered Clues"));
    chooser.library = vec![card("Island"), card("Lightning Bolt")];
    let mut game = Game::before_table_play(
        vec![Player::default(), Player::default(), chooser],
        Three,
        &[None; 3],
    )
    .unwrap();
    game.phase = Phase::Main1;
    game.cast_without_paying(Three, 0, Target::None).unwrap();
    game.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![0],
        rest: vec![1],
    }])
    .unwrap();
    let selected = &game.player(Three).hand[0];
    assert_eq!(selected.name, "Lightning Bolt");
    assert!(selected.revealed_in_hand);
}

#[test]
fn trace_scavenging_ooze_only_grows_when_its_target_was_a_creature() {
    use forge_native::game::{cauldron::GraveyardCard, graveyard_exiler::Play};
    let mut game = fixture(&["Forest", "Forest"], &[]);
    queue_spell(&mut game, "Scavenging Ooze");
    game.resolve_top().unwrap();
    let ooze = permanent(&game, "Scavenging Ooze");
    for (name, creature) in [("Grizzly Bears", true), ("Lightning Bolt", false)] {
        game.add_card_to_zone(Two, PlayerZone::Graveyard, card(name));
        let target = game
            .player(Two)
            .graveyard
            .last()
            .unwrap()
            .graveyard_id
            .unwrap();
        game.activate_graveyard_exile(
            One,
            Play {
                source: ooze.id,
                ability: 0,
                target: GraveyardCard {
                    owner: Two,
                    id: target,
                },
            },
        )
        .unwrap();
        if creature {
            let mut departed = game.clone();
            departed
                .move_from_battlefield(One, ooze.id, Destination::Hand)
                .unwrap();
            departed.resolve_stack().unwrap();
            assert_eq!(departed.player(One).life, 21);
            assert_eq!(departed.player(Two).exile[0].name, "Grizzly Bears");
        }
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).battlefield[2].plus_one_counters, 1);
        assert_eq!(game.player(One).life, 21);
        assert!(!game.player(One).battlefield[2].tapped);
    }
    let player = game.player(One);
    assert_eq!(game.player(Two).exile.len(), 2);
    println!(
        "TRACE twists|ooze|{}|{}|{}",
        player.battlefield[2].plus_one_counters,
        player.life,
        game.player(Two).exile.len()
    );
}
