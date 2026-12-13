use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};
use std::sync::OnceLock;

const ICHORID: &str = "Ichorid";
const AMALGAM: &str = "Prized Amalgam";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, name: &str) {
    game.add_card_to_zone(seat, zone, card(name));
}

fn fixture() -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    for seat in [One, Two] {
        for _ in 0..10 {
            add(&mut game, seat, PlayerZone::Library, "Island");
        }
    }
    game
}

fn trigger_first_players_upkeep(game: &mut Game) {
    for active in [Two, One] {
        game.phase = Phase::End;
        game.advance().unwrap();
        assert_eq!((game.active, game.phase), (active, Phase::Upkeep));
    }
}

fn end_step(game: &mut Game) {
    game.phase = Phase::Main2;
    game.advance().unwrap();
    game.resolve_stack().unwrap();
}

fn visit(game: &Game, seat: Seat, name: &str) -> u64 {
    game.player(seat)
        .graveyard
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .graveyard_id
        .unwrap()
}

fn has(game: &Game, seat: Seat, name: &str) -> bool {
    game.player(seat)
        .battlefield
        .iter()
        .any(|b| b.card.name == name)
}

fn is_tapped(game: &Game, seat: Seat, name: &str) -> bool {
    game.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .is_some_and(|b| b.tapped)
}

fn cast(game: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let index = game.player(seat).hand.len();
    add(game, seat, PlayerZone::Hand, name);
    game.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap();
}

fn reanimate(game: &mut Game<'static>, seat: Seat, owner: Seat, name: &str) {
    add(game, seat, PlayerZone::Battlefield, "Swamp");
    cast(
        game,
        seat,
        "Reanimate",
        Target::Graveyard {
            owner,
            first: visit(game, owner, name),
            second: None,
        },
    );
    game.resolve_stack().unwrap();
}

#[test]
fn ichorid_exiles_a_black_creature_at_upkeep_then_dies_at_either_end_step() {
    for own_turn in [false, true] {
        let mut game = fixture();
        for name in [ICHORID, "Stinkweed Imp", "Grizzly Bears", "Dark Ritual"] {
            add(&mut game, One, PlayerZone::Graveyard, name);
        }
        trigger_first_players_upkeep(&mut game);
        for invalid in [ICHORID, "Grizzly Bears", "Dark Ritual"] {
            assert!(
                game.resolve_upkeep_graveyard_return(Some(visit(&game, One, invalid)))
                    .is_err()
            );
        }
        game.resolve_upkeep_graveyard_return(Some(visit(&game, One, "Stinkweed Imp")))
            .unwrap();
        assert!(has(&game, One, ICHORID));
        assert!(!is_tapped(&game, One, ICHORID));
        assert!(
            game.player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == ICHORID)
                .unwrap()
                .has_haste()
        );
        game.active = if own_turn { One } else { Two };
        end_step(&mut game);
        assert!(!has(&game, One, ICHORID));
        assert!(game.player(One).graveyard.iter().any(|c| c.name == ICHORID));
        assert_eq!(game.player(One).exile[0].name, "Stinkweed Imp");
        println!("TRACE graveyard-recurrence|ichorid-{own_turn}|true|true");
    }
}

#[test]
fn ichorids_cost_is_optional_and_a_different_copy_can_pay_it() {
    let mut game = fixture();
    add(&mut game, One, PlayerZone::Graveyard, ICHORID);
    add(&mut game, One, PlayerZone::Graveyard, ICHORID);
    trigger_first_players_upkeep(&mut game);
    let first = game.player(One).graveyard[0].graveyard_id.unwrap();
    let second = game.player(One).graveyard[1].graveyard_id.unwrap();
    if game.resolve_upkeep_graveyard_return(Some(first)).is_err() {
        game.resolve_upkeep_graveyard_return(Some(second)).unwrap();
    }
    assert_eq!(game.player(One).exile.len(), 1);
    assert_eq!(game.player(One).exile[0].name, ICHORID);
    game.resolve_stack().unwrap();
    assert!(has(&game, One, ICHORID));

    let mut game = fixture();
    add(&mut game, One, PlayerZone::Graveyard, ICHORID);
    add(&mut game, One, PlayerZone::Graveyard, "Stinkweed Imp");
    trigger_first_players_upkeep(&mut game);
    game.resolve_upkeep_graveyard_return(None).unwrap();
    assert!(!has(&game, One, ICHORID));
    assert!(game.player(One).exile.is_empty());
    println!("TRACE graveyard-recurrence|ichorid-declined|false|0");
}

#[test]
fn ichorid_can_pay_before_an_entry_restriction_stops_the_return() {
    let mut game = fixture();
    add(&mut game, Two, PlayerZone::Battlefield, "Grafdigger's Cage");
    add(&mut game, One, PlayerZone::Graveyard, ICHORID);
    add(&mut game, One, PlayerZone::Graveyard, "Stinkweed Imp");
    trigger_first_players_upkeep(&mut game);
    game.resolve_upkeep_graveyard_return(Some(visit(&game, One, "Stinkweed Imp")))
        .unwrap();
    assert!(!has(&game, One, ICHORID));
    assert_eq!(game.player(One).exile[0].name, "Stinkweed Imp");
    assert!(game.player(One).graveyard.iter().any(|c| c.name == ICHORID));
}

#[test]
fn amalgam_returns_tapped_after_ichorid_and_can_follow_an_opponents_reanimation() {
    let mut game = fixture();
    for name in [ICHORID, "Walking Corpse", AMALGAM] {
        add(&mut game, One, PlayerZone::Graveyard, name);
    }
    trigger_first_players_upkeep(&mut game);
    game.resolve_stack().unwrap();
    assert!(has(&game, One, ICHORID));
    assert!(!has(&game, One, AMALGAM));
    end_step(&mut game);
    assert!(is_tapped(&game, One, AMALGAM));
    assert!(!has(&game, One, ICHORID));
    println!("TRACE graveyard-recurrence|dredge-pair|true|false");

    let mut game = fixture();
    add(&mut game, Two, PlayerZone::Graveyard, AMALGAM);
    add(&mut game, Two, PlayerZone::Graveyard, "Grizzly Bears");
    reanimate(&mut game, One, Two, "Grizzly Bears");
    assert!(has(&game, One, "Grizzly Bears"));
    end_step(&mut game);
    assert!(is_tapped(&game, Two, AMALGAM));
    assert!(!has(&game, One, AMALGAM));
    println!("TRACE graveyard-recurrence|opponents-reanimation|true");
}

#[test]
fn amalgam_triggers_on_the_resolution_of_a_creature_cast_from_the_graveyard() {
    let mut game = fixture();
    for name in ["Swamp", "Diregraf Ghoul"] {
        add(&mut game, One, PlayerZone::Battlefield, name);
    }
    add(&mut game, One, PlayerZone::Graveyard, "Gravecrawler");
    add(&mut game, One, PlayerZone::Graveyard, AMALGAM);
    let source = game
        .graveyard_casts_for(One, One, visit(&game, One, "Gravecrawler"))
        .next()
        .unwrap();
    game.cast_from(source, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert!(has(&game, One, "Gravecrawler"));
    assert!(!has(&game, One, AMALGAM));
    end_step(&mut game);
    assert!(is_tapped(&game, One, AMALGAM));
    println!("TRACE graveyard-recurrence|graveyard-cast|true");
}

#[test]
fn amalgam_cannot_follow_its_old_graveyard_visit_or_a_hand_cast() {
    let mut game = fixture();
    add(&mut game, One, PlayerZone::Graveyard, AMALGAM);
    add(&mut game, One, PlayerZone::Graveyard, "Grizzly Bears");
    reanimate(&mut game, One, One, "Grizzly Bears");
    let old = visit(&game, One, AMALGAM);
    game.move_from_graveyard(One, 0, Destination::Library(0))
        .unwrap();
    game.mill(One, 1);
    assert_ne!(visit(&game, One, AMALGAM), old);
    end_step(&mut game);
    assert!(!has(&game, One, AMALGAM));
    println!("TRACE graveyard-recurrence|amalgam-new-visit|false");

    let mut game = fixture();
    add(&mut game, One, PlayerZone::Graveyard, AMALGAM);
    add(&mut game, One, PlayerZone::Battlefield, "Swamp");
    cast(&mut game, One, "Gravecrawler", Target::None);
    game.resolve_stack().unwrap();
    end_step(&mut game);
    assert!(!has(&game, One, AMALGAM));
    println!("TRACE graveyard-recurrence|hand-cast|false");
}

#[test]
fn a_return_after_the_end_step_begins_uses_the_following_end_step() {
    let mut game = fixture();
    add(&mut game, One, PlayerZone::Graveyard, AMALGAM);
    add(&mut game, One, PlayerZone::Graveyard, "Narcomoeba");
    game.move_from_graveyard(One, 1, Destination::Library(0))
        .unwrap();
    game.phase = Phase::End;
    game.mill(One, 1);
    game.resolve_stack().unwrap();
    assert!(has(&game, One, "Narcomoeba"));
    assert!(!has(&game, One, AMALGAM));
    game.advance().unwrap();
    end_step(&mut game);
    assert!(is_tapped(&game, One, AMALGAM));
    println!("TRACE graveyard-recurrence|after-end-started|true");
}
