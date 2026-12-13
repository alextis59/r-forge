use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        Seat::{One, Three, Two},
        SpellMana, Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const BOWMASTERS: &str = "Orcish Bowmasters";
const REBALANCED: &str = "A-Orcish Bowmasters";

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

fn player(board: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = vec![card("Forest"); 10];
    for &name in board {
        player.put_in_play(card(name));
    }
    player
}

fn fixture(own: &[&str], other: &[&str]) -> Game<'static> {
    let mut game = Game::new([player(own), player(other)]);
    game.phase = Phase::Main1;
    game
}

fn permanent(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    let body = game
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: seat,
        id: body.id,
    }
}

fn army(game: &Game) -> Option<(u64, u16, u32)> {
    let army = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.has_type("Army"))?;
    assert!(army.card.has_type("Orc"));
    Some((army.id, army.plus_one_counters, army.marked_damage()))
}

fn draw(game: &mut Game, seat: Seat, count: u16) {
    game.draw_cards(seat, count);
    game.check_state_effects();
}

fn enter(game: &mut Game<'static>, name: &str) {
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    game.put_from_hand_onto_battlefield(One, index).unwrap();
}

#[test]
fn bowmasters_can_flash_in_and_amass_on_its_entry() {
    let mut game = fixture(&["Swamp", "Swamp"], &[]);
    game.phase = Phase::Upkeep;
    game.active = Two;
    game.add_card_to_zone(One, PlayerZone::Hand, card(BOWMASTERS));
    game.cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::Printed)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    game.choose_triggered_damage_target(Target::Player(Two))
        .unwrap();
    game.resolve_top().unwrap();
    let (_, counters, _) = army(&game).unwrap();
    let life = game.player(Two).life;
    assert_eq!((life, counters), (19, 1));
    println!("TRACE draw-triggers|entry|{life}|{counters}");
}

#[test]
fn bowmasters_skips_only_the_opponents_first_draw_in_their_draw_step() {
    let mut game = fixture(&[BOWMASTERS], &[]);
    game.phase = Phase::Draw;
    game.active = Two;
    draw(&mut game, Two, 1);
    let first = game.stack_size();
    draw(&mut game, Two, 2);
    let additional = game.stack_size();
    game.resolve_stack().unwrap();
    let life = game.player(Two).life;
    let (_, counters, _) = army(&game).unwrap();
    assert_eq!((first, additional, life, counters), (0, 2, 18, 2));
    println!("TRACE draw-triggers|draw-step|{first}|{additional}|{life}|{counters}");

    let mut off_turn = fixture(&[BOWMASTERS], &[]);
    off_turn.phase = Phase::Draw;
    draw(&mut off_turn, Two, 1);
    assert_eq!(off_turn.stack_size(), 1);
    off_turn.resolve_stack().unwrap();
    let life = off_turn.player(Two).life;
    assert_eq!(life, 19);
    println!("TRACE draw-triggers|off-turn-draw|{life}");
}

#[test]
fn bowmasters_amasses_after_damage_before_state_based_actions() {
    let mut game = fixture(&[], &[]);
    enter(&mut game, BOWMASTERS);
    game.resolve_stack().unwrap();
    let (id, _, _) = army(&game).unwrap();
    draw(&mut game, Two, 1);
    game.choose_triggered_damage_target(Target::Creature {
        controller: One,
        id,
    })
    .unwrap();
    game.resolve_amass(0).unwrap();
    let (after_id, counters, marked) = army(&game).unwrap();
    assert_eq!((after_id, counters, marked), (id, 2, 1));
    println!(
        "TRACE draw-triggers|army|{}|{counters}|{marked}",
        id == after_id
    );
}

#[test]
fn the_target_must_remain_legal_but_bowmasters_can_leave_before_resolution() {
    let mut game = fixture(&[BOWMASTERS], &["Grizzly Bears"]);
    draw(&mut game, Two, 1);
    let bears = permanent(&game, Two, "Grizzly Bears");
    game.choose_triggered_damage_target(bears.target()).unwrap();
    game.move_from_battlefield(Two, bears.id, Destination::Hand)
        .unwrap();
    game.resolve_top().unwrap();
    let illegal_army = army(&game).is_some();
    assert!(!illegal_army);

    draw(&mut game, Two, 1);
    game.choose_triggered_damage_target(Target::Player(Two))
        .unwrap();
    let source = permanent(&game, One, BOWMASTERS);
    game.move_from_battlefield(One, source.id, Destination::Graveyard)
        .unwrap();
    game.resolve_top().unwrap();
    let (_, counters, _) = army(&game).unwrap();
    let life = game.player(Two).life;
    assert_eq!((life, counters), (19, 1));
    println!("TRACE draw-triggers|source-target|{illegal_army}|{life}|{counters}");
}

#[test]
fn rebalanced_bowmasters_has_the_draw_trigger_and_skips_dredge_replacements() {
    let mut game = fixture(&[], &[]);
    enter(&mut game, REBALANCED);
    let entry = game.stack_size();
    assert_eq!(entry, 0);
    game.add_card_to_zone(Two, PlayerZone::Graveyard, card("Stinkweed Imp"));
    let id = game.player(Two).graveyard[0].graveyard_id;
    game.draw_with_dredge(Two, id).unwrap();
    game.check_state_effects();
    assert_eq!(game.player(Two).hand[0].name, "Stinkweed Imp");
    let dredge = game.stack_size();
    assert_eq!(dredge, 0);
    game.draw_with_dredge(Two, None).unwrap();
    game.check_state_effects();
    let ordinary = game.stack_size();
    assert_eq!(ordinary, 1);
    game.resolve_top().unwrap();
    let (_, counters, _) = army(&game).unwrap();
    println!("TRACE draw-triggers|rebalanced|{entry}|{dredge}|{ordinary}|{counters}");
}

#[test]
fn sheoldred_and_the_second_draw_trigger_share_the_draw_event() {
    let sheoldred = "Sheoldred, the Apocalypse";
    let cavalry = "Atlantean Cavalry";
    let mut game = fixture(&[sheoldred, cavalry], &[]);
    draw(&mut game, One, 3);
    assert_eq!(game.stack_size(), 4);
    game.resolve_stack().unwrap();
    draw(&mut game, Two, 1);
    game.resolve_stack().unwrap();
    let gained = game.player(One).life;
    let lost = game.player(Two).life;
    let counters = game.player(One).battlefield[1].plus_one_counters;
    assert_eq!((gained, lost, counters), (26, 18, 1));
    println!("TRACE draw-triggers|draw-events|{gained}|{lost}|{counters}");
}

#[test]
fn a_teammates_draw_does_not_trigger_bowmasters() {
    let mut game = Game::before_table_play(
        vec![player(&[BOWMASTERS]), player(&[]), player(&[])],
        One,
        &[Some(0), Some(1), Some(0)],
    )
    .unwrap();
    game.phase = Phase::Main1;
    draw(&mut game, Three, 1);
    assert_eq!(game.stack_size(), 0);
    draw(&mut game, Two, 1);
    assert_eq!(game.stack_size(), 1);
    game.choose_triggered_damage_target(Target::Player(Two))
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 19);
}
