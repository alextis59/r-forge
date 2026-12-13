use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, Destination, Game, LibraryChoice, Phase, Player, Seat, Target,
        card_identity::PlayerZone, initiative::Room,
    },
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
    .unwrap()
}

fn fixture() -> Game<'static> {
    let mut game = Game::new(std::array::from_fn(|_| {
        let mut player = Player::default();
        player.library = vec![card("Forest"); 12];
        player
    }));
    game.phase = Phase::Main1;
    game
}

fn cast(game: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let hand = game.player(seat).hand.len();
    game.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    game.cast_without_paying(seat, hand, target).unwrap();
    game.resolve_top().unwrap();
}

fn venture(game: &mut Game<'static>, seat: Seat, room: Room, target: Option<Target>) {
    cast(game, seat, "Aarakocra Sneak", Target::None);
    game.resolve_top().unwrap();
    assert_eq!(game.initiative(), Some(seat));
    game.resolve_undercity_exit(room, target).unwrap();
    assert_eq!(game.undercity_room(seat), Some(room));
}

fn tap_first_two(game: &mut Game<'static>) {
    for i in 0..2 {
        let id = game.player(One).battlefield[i].id;
        cast(
            game,
            Two,
            "Twiddle",
            Target::Creature {
                controller: One,
                id,
            },
        );
        assert!(game.player(One).battlefield[i].tapped);
    }
}

fn room(game: &Game, seat: Seat) -> &'static str {
    game.undercity_room(seat).map_or("none", Room::name)
}

fn advance_to(game: &mut Game, seat: Seat, phase: Phase) {
    loop {
        if game.active == seat && game.phase == phase {
            return;
        }
        game.resolve_stack().unwrap();
        game.advance().unwrap();
    }
}

#[test]
fn trace_forge_trap_archive_throne_and_countered_throne() {
    let game = &mut fixture();
    venture(game, One, Room::SecretEntrance, None);
    assert_eq!(game.stack_size(), 1);
    assert_eq!(
        game.resolve_basic_lands_to_hand(&[12]),
        Err("invalid basic land selection")
    );
    game.resolve_basic_lands_to_hand(&[0]).unwrap();
    assert_eq!(game.player(One).hand[0].name, "Forest");
    let initiative = game.player(One).command_zone[0].game_id;
    let source = game.player(One).battlefield[0].id;
    println!(
        "TRACE initiative|entry|{}|{}",
        room(game, One),
        game.player(One).hand.len()
    );

    cast(game, One, "Aarakocra Sneak", Target::None);
    game.resolve_top().unwrap();
    assert_eq!(
        game.resolve_undercity_exit(
            Room::Forge,
            Some(Target::Creature {
                controller: Seat::Three,
                id: source,
            })
        ),
        Err("illegal room ability target"),
    );
    game.resolve_undercity_exit(
        Room::Forge,
        Some(Target::Creature {
            controller: One,
            id: source,
        }),
    )
    .unwrap();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 0);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 2);
    assert_eq!(game.player(One).command_zone[0].game_id, initiative);
    println!(
        "TRACE initiative|forge|{}|{}",
        room(game, One),
        game.player(One).battlefield[0].plus_one_counters
    );

    venture(game, One, Room::Trap, Some(Target::Player(Two)));
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 15);
    println!(
        "TRACE initiative|trap|{}|{}",
        room(game, One),
        game.player(Two).life
    );

    venture(game, One, Room::Archives, None);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand.len(), 2);
    println!(
        "TRACE initiative|archive|{}|{}",
        room(game, One),
        game.player(One).hand.len()
    );

    game.add_scenario_battlefield_card(One, card("Grizzly Bears"));
    let bear = game.player(One).battlefield.last().unwrap().id;
    game.move_from_battlefield(One, bear, Destination::Library(0))
        .unwrap();
    venture(game, One, Room::Throne, None);
    assert_eq!(game.player(One).dungeons_completed(), 0);
    let mut stifled = game.clone();
    let ability = stifled.abilities_on_stack().next_back().unwrap().id;
    cast(&mut stifled, Two, "Stifle", Target::Ability(ability));
    assert_eq!(stifled.undercity_room(One), None);
    assert_eq!(stifled.player(One).dungeons_completed(), 1);
    assert_eq!(
        stifled.player(One).library.last().unwrap().name,
        "Grizzly Bears"
    );

    game.resolve_throne_creature(0).unwrap();
    let body = game.player(One).battlefield.last().unwrap();
    assert_eq!(body.card.name, "Grizzly Bears");
    assert_eq!(body.plus_one_counters, 3);
    assert!(body.has_hexproof());
    assert_eq!(game.player(One).dungeons_completed(), 1);
    assert_eq!(game.undercity_room(One), None);
    println!(
        "TRACE initiative|throne|{}|{}|{}|{}|{}",
        room(game, One),
        body.card.name,
        body.plus_one_counters,
        body.has_hexproof(),
        game.player(One).dungeons_completed()
    );

    advance_to(game, Two, Phase::Upkeep);
    assert!(game.player(One).battlefield.last().unwrap().has_hexproof());
    advance_to(game, One, Phase::Upkeep);
    assert!(!game.player(One).battlefield.last().unwrap().has_hexproof());
    assert_eq!(game.undercity_room(One), None);
    game.resolve_top().unwrap();
    assert_eq!(game.undercity_room(One), Some(Room::SecretEntrance));
    println!(
        "TRACE initiative|next-upkeep|{}|{}|{}",
        room(game, One),
        game.player(One).battlefield.last().unwrap().has_hexproof(),
        game.player(One).dungeons_completed()
    );
}

#[test]
fn trace_lost_well_stash_catacombs_and_arena() {
    let mut game = fixture();
    venture(&mut game, One, Room::SecretEntrance, None);
    game.resolve_top().unwrap();
    venture(&mut game, One, Room::LostWell, None);
    let scry = game.player(One).scry_this_turn;
    game.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![1],
        rest: vec![0],
    }])
    .unwrap();
    assert_eq!(game.player(One).scry_this_turn - scry, 1);
    println!(
        "TRACE initiative|well|{}|{}",
        room(&game, One),
        game.player(One).scry_this_turn - scry
    );

    let mut arena = game.clone();
    let id = arena.player(One).battlefield[0].id;
    venture(
        &mut arena,
        One,
        Room::Arena,
        Some(Target::Creature {
            controller: One,
            id,
        }),
    );
    arena.resolve_top().unwrap();
    assert!(arena.player(One).battlefield[0].is_goaded_by(One));
    advance_to(&mut arena, Two, Phase::Upkeep);
    assert!(arena.player(One).battlefield[0].is_goaded_by(One));
    advance_to(&mut arena, One, Phase::Upkeep);
    assert!(!arena.player(One).battlefield[0].is_goaded_by(One));
    println!(
        "TRACE initiative|arena|{}|{}",
        room(&arena, One),
        arena.player(One).battlefield[0].is_goaded_by(One)
    );

    venture(&mut game, One, Room::Stash, None);
    game.resolve_top().unwrap();
    let treasure = game.player(One).battlefield.last().unwrap();
    assert!(treasure.card.has_type("Treasure"));
    assert!(treasure.card.is_token);
    println!(
        "TRACE initiative|stash|{}|{}",
        room(&game, One),
        treasure.card.name
    );
    venture(&mut game, One, Room::Catacombs, None);
    game.resolve_top().unwrap();
    let skeleton = game.player(One).battlefield.last().unwrap();
    assert!(skeleton.card.has_type("Skeleton"));
    assert!(skeleton.card.is_token);
    assert_eq!(skeleton.power_toughness(), Some((4, 1)));
    assert!(skeleton.card.keywords.menace);
    println!(
        "TRACE initiative|catacombs|{}|{}|{}",
        room(&game, One),
        skeleton.card.name,
        skeleton.card.keywords.menace
    );
}

#[test]
fn trace_combat_transfer_and_independent_dungeons() {
    let mut game = fixture();
    venture(&mut game, One, Room::SecretEntrance, None);
    game.resolve_top().unwrap();
    for _ in 0..2 {
        game.add_scenario_battlefield_card(Two, card("Grizzly Bears"));
    }
    advance_to(&mut game, Two, Phase::Combat);
    game.declare_attackers(&[0, 1], |_| true).unwrap();
    game.declare_blocks_with_priority(&[
        Attack {
            attacker: 0,
            blockers: vec![],
        },
        Attack {
            attacker: 1,
            blockers: vec![],
        },
    ])
    .unwrap();
    game.advance_combat_damage().unwrap();
    assert_eq!(game.stack_size(), 1);
    assert_eq!(
        game.abilities_on_stack().next_back().unwrap().controller,
        One
    );
    assert_eq!(game.initiative(), Some(One));
    println!(
        "TRACE initiative|damage|{}|{}",
        game.stack_size(),
        game.player(One).life
    );
    game.resolve_top().unwrap();
    assert_eq!(game.initiative(), Some(Two));
    assert_eq!(game.undercity_room(Two), None);
    assert_eq!(game.undercity_room(One), Some(Room::SecretEntrance));
    game.resolve_top().unwrap();
    println!(
        "TRACE initiative|transfer|{}|{}",
        room(&game, One),
        room(&game, Two)
    );
    assert_eq!(game.undercity_room(Two), Some(Room::SecretEntrance));
    assert_eq!(game.stack_size(), 1);
}

#[test]
fn white_plume_untaps_one_then_all_on_opposing_upkeep() {
    let game = &mut fixture();
    cast(game, One, "White Plume Adventurer", Target::None);
    game.resolve_stack().unwrap();
    assert_eq!(game.undercity_room(One), Some(Room::SecretEntrance));
    game.add_scenario_battlefield_card(One, card("Grizzly Bears"));
    let other = game.player(One).battlefield[1].id;
    tap_first_two(game);
    advance_to(game, Two, Phase::Upkeep);
    game.resolve_dungeon_untap(other).unwrap();
    assert!(game.player(One).battlefield[0].tapped);
    assert!(!game.player(One).battlefield[1].tapped);
    println!(
        "TRACE initiative|white-plume-before|{}|{}",
        game.player(One).battlefield[0].tapped,
        game.player(One).battlefield[1].tapped
    );

    for (room, target) in [
        (Room::LostWell, None),
        (Room::Stash, None),
        (Room::Catacombs, None),
        (Room::Throne, None),
    ] {
        venture(game, One, room, target);
        game.resolve_top().unwrap();
    }
    assert_eq!(game.player(One).dungeons_completed(), 1);
    advance_to(game, One, Phase::Main1);
    tap_first_two(game);
    advance_to(game, Two, Phase::Upkeep);
    game.resolve_top().unwrap();
    assert!(!game.player(One).battlefield[0].tapped);
    assert!(!game.player(One).battlefield[1].tapped);
    println!(
        "TRACE initiative|white-plume-after|{}|{}",
        game.player(One).battlefield[0].tapped,
        game.player(One).battlefield[1].tapped
    );
}

#[test]
fn trace_end_step_checks_initiative_when_triggering_and_resolving() {
    let game = &mut fixture();
    cast(game, One, "Feywild Caretaker", Target::None);
    game.resolve_stack().unwrap();
    cast(game, One, "Passageway Seer", Target::None);
    game.resolve_stack().unwrap();
    advance_to(game, One, Phase::End);
    assert_eq!(game.stack_size(), 2);
    let mut transferred = game.clone();
    cast(&mut transferred, Two, "Aarakocra Sneak", Target::None);
    transferred.resolve_stack().unwrap();
    advance_to(&mut transferred, One, Phase::End);
    assert_eq!(transferred.stack_size(), 0);

    game.resolve_stack().unwrap();
    fn result(game: &Game) -> (usize, u16) {
        let board = &game.player(One).battlefield;
        (
            board
                .iter()
                .filter(|b| b.card.has_type("Faerie") && b.card.has_type("Dragon"))
                .count(),
            board
                .iter()
                .find(|b| b.card.name == "Passageway Seer")
                .unwrap()
                .plus_one_counters,
        )
    }
    let (dragons, counters) = result(game);
    assert_eq!((dragons, counters), (1, 1));
    println!("TRACE initiative|end-step|{dragons}|{counters}");
    let (dragons, counters) = result(&transferred);
    assert_eq!((dragons, counters), (0, 0));
    println!("TRACE initiative|end-step-transferred|{dragons}|{counters}");
}

#[test]
fn the_active_player_takes_initiative_when_the_holder_leaves() {
    let mut game = Game::before_table_play(vec![Player::default(); 3], One, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    venture(&mut game, Two, Room::SecretEntrance, None);
    game.resolve_top().unwrap();
    game.concede(Two);
    assert_eq!(game.initiative(), Some(One));
    assert_eq!(game.undercity_room(Two), None);
    assert_eq!(game.undercity_room(One), None);
    game.resolve_top().unwrap();
    assert_eq!(game.undercity_room(One), Some(Room::SecretEntrance));
}

#[test]
fn ward_can_counter_a_room_ability_without_reversing_progress() {
    let game = &mut fixture();
    game.add_scenario_battlefield_card(Two, card("Waterfall Aerialist"));
    let target = Target::Creature {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    venture(game, One, Room::SecretEntrance, None);
    game.resolve_top().unwrap();
    venture(game, One, Room::Forge, Some(target));
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).battlefield[0].plus_one_counters, 0);
    assert_eq!(game.undercity_room(One), Some(Room::Forge));
}
