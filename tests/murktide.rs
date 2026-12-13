use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, InPlay, Phase, Player, Seat, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const ONE: Seat = Seat::One;
const TWO: Seat = Seat::Two;
const REGENT: &str = "Murktide Regent";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    let db = DB.get_or_init(|| Catalog::installed().unwrap());
    parse_card(db.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture() -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    game
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, names: &[&str]) {
    for &name in names {
        game.add_card_to_zone(seat, zone, card(name));
    }
}

fn regents<'g>(game: &'g Game<'static>) -> impl Iterator<Item = &'g InPlay<'static>> {
    game.player(ONE)
        .battlefield
        .iter()
        .filter(|b| b.card.name == REGENT)
}

fn regent_ref(game: &Game<'static>) -> PermanentRef {
    PermanentRef {
        controller: ONE,
        id: regents(game).next().unwrap().id,
    }
}

fn announce_regent(game: &mut Game<'static>) {
    add(game, ONE, PlayerZone::Battlefield, &["Island", "Island"]);
    add(
        game,
        ONE,
        PlayerZone::Graveyard,
        &["Shock", "Ponder", "Grizzly Bears", "Opt", "Island"],
    );
    let index = game.player(ONE).hand.len();
    add(game, ONE, PlayerZone::Hand, &[REGENT]);
    game.cast_with_priority(ONE, CastFrom::Hand(index), Target::None, 0)
        .unwrap();
}

#[test]
fn murktide_counts_only_its_own_delve_exiles_and_old_regents_see_the_new_cast() {
    let mut game = fixture();
    add(&mut game, ONE, PlayerZone::Battlefield, &[REGENT]);
    add(&mut game, ONE, PlayerZone::Exile, &["Lightning Bolt"]);
    announce_regent(&mut game);
    assert_eq!(game.stack_size(), 4);
    assert_eq!(regents(&game).next().unwrap().plus_one_counters, 0);
    println!(
        "TRACE murktide|delve-stack|{}|{}",
        game.stack_size(),
        game.player(ONE).exile.len()
    );
    for expected in 1..=3 {
        game.resolve_top().unwrap();
        assert_eq!(regents(&game).next().unwrap().plus_one_counters, expected);
    }
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    let counts: Vec<_> = regents(&game).map(|body| body.plus_one_counters).collect();
    assert_eq!(counts, [3, 3]);
    println!("TRACE murktide|delve-resolved|{}|{}", counts[0], counts[1]);

    let mut game = fixture();
    add(
        &mut game,
        ONE,
        PlayerZone::Battlefield,
        &["Doubling Season"],
    );
    announce_regent(&mut game);
    game.resolve_top().unwrap();
    let counters = regents(&game).next().unwrap().plus_one_counters;
    assert_eq!(counters, 6);
    println!("TRACE murktide|entry-replacement|{counters}");
}

#[test]
fn murktide_triggers_per_own_instant_or_sorcery_in_a_batch() {
    let mut game = fixture();
    add(
        &mut game,
        ONE,
        PlayerZone::Battlefield,
        &[REGENT, "Tormod's Crypt"],
    );
    add(
        &mut game,
        ONE,
        PlayerZone::Graveyard,
        &["Shock", "Ponder", "Grizzly Bears", "Island"],
    );
    add(&mut game, TWO, PlayerZone::Graveyard, &["Lightning Bolt"]);
    game.exile_from_graveyard(TWO, 0).unwrap();
    assert_eq!(game.stack_size(), 0);
    let crypt = PermanentRef {
        controller: ONE,
        id: game.player(ONE).battlefield[1].id,
    };
    game.activate_board_ability(Play {
        source: crypt,
        ability: 0,
        targets: Targets::Player(ONE),
    })
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    assert_eq!(game.player(ONE).exile.len(), 5);
    println!(
        "TRACE murktide|crypt-stack|{}|{}",
        game.stack_size(),
        game.player(ONE).exile.len()
    );
    game.resolve_stack().unwrap();
    assert_eq!(regents(&game).next().unwrap().plus_one_counters, 2);

    add(
        &mut game,
        ONE,
        PlayerZone::Graveyard,
        &["Brainstorm", "Preordain"],
    );
    game.move_from_graveyard(ONE, 0, Destination::Hand).unwrap();
    game.move_from_graveyard(ONE, 0, Destination::Library(0))
        .unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    let counters = regents(&game).next().unwrap().plus_one_counters;
    assert_eq!(counters, 4);
    println!("TRACE murktide|other-zones|{}", counters);
}

#[test]
fn murktide_sees_flashback_and_printed_graveyard_casts_before_they_resolve() {
    let mut game = fixture();
    add(
        &mut game,
        ONE,
        PlayerZone::Battlefield,
        &[REGENT, "Island", "Island", "Island", "Island"],
    );
    add(
        &mut game,
        ONE,
        PlayerZone::Library,
        &["Forest", "Island", "Mountain", "Plains"],
    );
    add(
        &mut game,
        ONE,
        PlayerZone::Graveyard,
        &["Think Twice", "Opt"],
    );
    game.cast_with_priority(ONE, CastFrom::ManaFlashback(0), Target::None, 0)
        .unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_top().unwrap();
    assert_eq!(regents(&game).next().unwrap().plus_one_counters, 1);
    assert_eq!(game.player(ONE).hand.len(), 0);
    println!(
        "TRACE murktide|flashback-trigger|{}|{}",
        game.stack_size(),
        game.player(ONE).hand.len()
    );
    game.resolve_top().unwrap();
    assert_eq!(game.player(ONE).hand.len(), 1);
    assert_eq!(game.player(ONE).exile[0].name, "Think Twice");

    add(&mut game, ONE, PlayerZone::Hand, &["Yawgmoth's Will"]);
    game.cast_without_paying(ONE, 1, Target::None).unwrap();
    game.resolve_top().unwrap();
    let id = game
        .player(ONE)
        .graveyard
        .iter()
        .find(|c| c.name == "Opt")
        .unwrap()
        .graveyard_id
        .unwrap();
    game.cast_with_priority(ONE, CastFrom::Graveyard(id), Target::None, 0)
        .unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_top().unwrap();
    assert_eq!(regents(&game).next().unwrap().plus_one_counters, 2);
    assert_eq!(game.player(ONE).hand.len(), 1);
    println!(
        "TRACE murktide|printed-trigger|{}|{}",
        game.stack_size(),
        game.player(ONE).hand.len()
    );
}

#[test]
fn murktide_copy_and_blink_leave_the_old_exile_links_and_triggers_behind() {
    let mut game = fixture();
    announce_regent(&mut game);
    game.resolve_top().unwrap();
    let original = regent_ref(&game);
    add(&mut game, ONE, PlayerZone::Hand, &["Clone"]);
    game.cast_without_paying(ONE, 0, Target::None).unwrap();
    game.resolve_clone(Some(original)).unwrap();
    let counts: Vec<_> = regents(&game).map(|body| body.plus_one_counters).collect();
    assert_eq!(counts, [3, 0]);
    println!("TRACE murktide|clone|{}|{}", counts[0], counts[1]);

    add(&mut game, ONE, PlayerZone::Graveyard, &["Brainstorm"]);
    game.exile_from_graveyard(ONE, 0).unwrap();
    assert_eq!(game.stack_size(), 2);
    add(&mut game, ONE, PlayerZone::Battlefield, &["Plains"]);
    add(&mut game, ONE, PlayerZone::Hand, &["Cloudshift"]);
    game.cast_target_clauses(ONE, CastFrom::Hand(0), &[&[original.target()]])
        .unwrap();
    game.resolve_stack().unwrap();
    let counts: Vec<_> = regents(&game).map(|body| body.plus_one_counters).collect();
    assert_eq!(counts, [1, 0]);
    println!("TRACE murktide|blink|{}|{}", counts[0], counts[1]);
}
