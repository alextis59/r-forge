use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        cast_restriction::EntryChoice,
        depths::PermanentRef,
        vault::Action,
    },
};
use std::sync::OnceLock;

const WIDOW: &str = "Black Widow, Super Spy";
const CECIL: &str = "Cecil, Dark Knight";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], top_first: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = top_first.iter().rev().map(|name| card(name)).collect();
    for name in board {
        player.put_in_play(card(name));
        player.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    player
}

fn body(game: &Game, seat: Seat, index: usize) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game.player(seat).battlefield[index].id,
    }
}

fn attack(game: &mut Game, blockers: Vec<usize>) {
    game.phase = Phase::Combat;
    game.declare_attackers(&[0], |_| true).unwrap();
    game.declare_blocks(&[Attack {
        attacker: 0,
        blockers,
    }])
    .unwrap();
    game.advance_combat_damage().unwrap();
}

fn widow_game(two_board: &[&str]) -> Game<'static> {
    let mut game = Game::new([
        player(&[WIDOW, "Forest"], &["Forest"; 3]),
        player(
            two_board,
            &["Island", "Swamp", "Lightning Bolt", "Mountain"],
        ),
    ]);
    attack(&mut game, vec![]);
    assert_eq!(game.stack_size(), 1);
    game
}

fn exiled_bolt(game: &Game) -> CastFrom {
    CastFrom::GrantedExile {
        owner: Two,
        id: game
            .player(Two)
            .exile
            .iter()
            .find(|c| c.name == "Lightning Bolt")
            .unwrap()
            .exile_id
            .unwrap(),
    }
}

#[test]
fn widow_exiles_until_the_first_nonland_and_can_cast_it_using_another_color() {
    let mut game = widow_game(&[]);
    game.resolve_combat_exile_or_counter(|found| {
        assert_eq!(found.unwrap().name, "Lightning Bolt");
        false
    })
    .unwrap();
    let hit = game.player(Two);
    assert_eq!(
        hit.exile.iter().map(|c| c.name).collect::<Vec<_>>(),
        ["Island", "Swamp", "Lightning Bolt"]
    );
    assert_eq!(hit.library.last().unwrap().name, "Mountain");
    let source = exiled_bolt(&game);
    let forest = game.player(One).battlefield[1].id;
    game.cast_with_priority(One, source, Target::Player(Two), 0)
        .unwrap();
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .find(|b| b.id == forest)
            .unwrap()
            .tapped
    );
    game.resolve_stack().unwrap();
    assert_eq!(
        game.player(Two).graveyard.last().unwrap().name,
        "Lightning Bolt"
    );
    let life = game.player(Two).life;
    let exile = game.player(Two).exile.len();
    assert_eq!((life, exile), (15, 2));
    println!("TRACE damage-choices|widow-cast|{life}|{exile}");
}

#[test]
fn widows_counter_choice_creates_no_cast_permission_and_permission_otherwise_expires() {
    let mut game = widow_game(&[]);
    let mut expired = game.clone();
    game.resolve_combat_exile_or_counter(|_| true).unwrap();
    assert!(!game.can_pay_ai_spell(One, exiled_bolt(&game), Target::Player(Two), 0));
    let counters = game.player(One).battlefield[0].plus_one_counters;
    let exile = game.player(Two).exile.len();
    assert_eq!((counters, exile), (1, 3));
    println!("TRACE damage-choices|widow-counter|{counters}|{exile}");
    expired.resolve_combat_exile_or_counter(|_| false).unwrap();
    let source = exiled_bolt(&expired);
    assert!(expired.can_pay_ai_spell(One, source, Target::Player(Two), 0));
    expired.phase = Phase::End;
    expired.advance().unwrap();
    assert!(!expired.can_pay_ai_spell(One, source, Target::Player(Two), 0));
    assert_eq!(expired.player(Two).exile.len(), 3);
}

#[test]
fn widow_grants_permission_if_a_counter_was_prevented_or_its_source_left() {
    for (mode, board) in [("solemnity", &["Solemnity"][..]), ("departed", &[][..])] {
        let mut game = widow_game(board);
        if board.is_empty() {
            let widow = body(&game, One, 0).id;
            game.move_from_battlefield(One, widow, Destination::Hand)
                .unwrap();
        }
        game.resolve_combat_exile_or_counter(|_| true).unwrap();
        let source = exiled_bolt(&game);
        let allowed = game.can_pay_ai_spell(One, source, Target::Player(Two), 0);
        assert!(allowed);
        println!(
            "TRACE damage-choices|widow-{mode}|{allowed}|{}",
            game.player(Two).exile.len()
        );
    }
}

#[test]
fn widow_can_take_a_counter_without_a_nonland_and_ignores_planeswalker_damage() {
    let mut game = Game::new([
        player(&[WIDOW], &["Island"]),
        player(&[], &["Forest", "Island"]),
    ]);
    attack(&mut game, vec![]);
    game.resolve_combat_exile_or_counter(|found| {
        assert!(found.is_none());
        true
    })
    .unwrap();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 1);
    assert!(game.player(Two).library.is_empty());
    assert_eq!(game.player(Two).exile.len(), 2);

    let mut game = Game::new([
        player(&[WIDOW], &["Island"]),
        player(&["Jace Beleren"], &["Island"]),
    ]);
    game.phase = Phase::Combat;
    let walker = body(&game, Two, 0).id;
    game.declare_attacks_at(&[0], &[(0, walker)], |_| true)
        .unwrap();
    game.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![],
    }])
    .unwrap();
    game.advance_combat_damage().unwrap();
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(Two).battlefield[0].loyalty_counters, 1);
    assert!(game.player(Two).exile.is_empty());
}

#[test]
fn cecil_loses_life_from_combat_damage_to_a_creature_and_uses_starting_life() {
    for (mode, starting, before, transforms) in [
        ("threshold", 20, 12, true),
        ("above", 20, 13, false),
        ("commander", 40, 22, true),
    ] {
        let mut one = player(&[CECIL], &["Swamp"; 3]);
        one.starting_life = starting;
        one.life = before;
        let mut game = Game::new([one, player(&["Grizzly Bears"], &["Island"; 3])]);
        attack(&mut game, vec![0]);
        assert_eq!(game.stack_size(), 1);
        assert_eq!(game.player(One).life, before);
        game.resolve_top().unwrap();
        let host = &game.player(One).battlefield[0];
        let life = game.player(One).life;
        let tapped = host.tapped;
        assert_eq!(life, before - 2);
        assert_eq!(host.card.is_transformed(), transforms);
        assert_eq!(tapped, !transforms);
        println!("TRACE damage-choices|cecil-{mode}|{life}|{transforms}|{tapped}");
    }
}

#[test]
fn cecil_uses_one_trigger_for_all_damage_from_a_simultaneous_noncombat_event() {
    let mut one = player(&[CECIL], &["Mountain"; 3]);
    one.life = 16;
    one.hand.push(card("Chandra's Ignition"));
    let mut game = Game::new([
        one,
        player(&["Grizzly Bears", "Hill Giant"], &["Island"; 3]),
    ]);
    game.phase = Phase::Main1;
    let target = body(&game, One, 0).target();
    game.cast_without_paying(One, 0, target).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(One).life, 16);
    game.resolve_stack().unwrap();
    let life = game.player(One).life;
    let transformed = game.player(One).battlefield[0].card.is_transformed();
    assert_eq!((life, transformed), (10, true));
    println!("TRACE damage-choices|cecil-ignition|{life}|{transformed}");
}

#[test]
fn cecil_still_loses_life_if_it_dies_and_does_not_repeat_a_transform() {
    let mut one = player(&[CECIL], &["Swamp"; 3]);
    one.life = 12;
    let mut game = Game::new([one.clone(), player(&["Hill Giant"], &["Island"; 3])]);
    attack(&mut game, vec![0]);
    assert!(game.player(One).battlefield.is_empty());
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).life, 10);
    println!("TRACE damage-choices|cecil-died|10");

    let mut game = Game::new([one, player(&[], &["Island"; 3])]);
    attack(&mut game, vec![]);
    assert!(game.transform_permanent(body(&game, One, 0)));
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).life, 10);
    assert!(game.player(One).battlefield[0].card.is_transformed());
    assert!(!game.player(One).battlefield[0].tapped);
}

#[test]
fn preventing_all_combat_damage_stops_both_damage_triggers() {
    for source in [WIDOW, CECIL] {
        let defender = player(&["Maze of Ith"], &["Mountain", "Lightning Bolt"]);
        let mut game = Game::new([player(&[source], &["Swamp"; 3]), defender]);
        game.phase = Phase::Combat;
        let attacker = body(&game, One, 0);
        let maze = body(&game, Two, 0);
        game.declare_attackers(&[0], |_| true).unwrap();
        game.activate_vault_action(maze, Action::PreventAttackerDamage(attacker))
            .unwrap();
        game.resolve_stack().unwrap();
        game.declare_blocks(&[Attack {
            attacker: 0,
            blockers: vec![],
        }])
        .unwrap();
        game.advance_combat_damage().unwrap();
        assert_eq!(game.stack_size(), 0);
        assert!(game.player(Two).exile.is_empty());
        assert_eq!((game.player(One).life, game.player(Two).life), (20, 20));
    }
}

#[test]
fn two_cecil_triggers_lose_life_twice_but_only_transform_it_once() {
    let mut one = player(&[CECIL], &["Swamp"; 3]);
    one.life = 12;
    let mut game = Game::new([one, player(&[], &["Island"; 3])]);
    game.phase = Phase::Main1;
    game.with_entry_choices(&[(One, EntryChoice::CreatureType("Knight"))], |game| {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Roaming Throne"));
        Ok(())
    })
    .unwrap();
    attack(&mut game, vec![]);
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).life, 8);
    assert!(game.player(One).battlefield[0].card.is_transformed());
}

#[test]
fn paladin_protects_other_attackers_after_leaving_and_only_until_cleanup() {
    let mut game = Game::new([
        player(&[CECIL, "Grizzly Bears", "Hill Giant"], &["Forest"; 3]),
        player(&[], &["Island"; 3]),
    ]);
    assert!(game.transform_permanent(body(&game, One, 0)));
    game.phase = Phase::Combat;
    game.declare_attackers(&[0, 1], |_| true).unwrap();
    assert_eq!(game.stack_size(), 1);
    let mut present = game.clone();
    present.resolve_stack().unwrap();
    assert!(!present.player(One).battlefield[0].has_indestructible());

    let paladin = body(&game, One, 0).id;
    game.move_from_battlefield(One, paladin, Destination::Hand)
        .unwrap();
    game.resolve_stack().unwrap();
    let attacking = game.player(One).battlefield[0].has_indestructible();
    let staying = game.player(One).battlefield[1].has_indestructible();
    assert_eq!((attacking, staying), (true, false));
    println!("TRACE damage-choices|cecil-protect|{attacking}|{staying}");
    game.phase = Phase::End;
    game.advance().unwrap();
    assert!(!game.player(One).battlefield[0].has_indestructible());
}
