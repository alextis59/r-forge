use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, choose_priority_play, parse_card},
    game::{Card, Destination, Game, Outcome, Phase, Player, Seat, Target},
};
use std::sync::OnceLock;

use Seat::{One, Two};
const VALAKUT: &str = "Valakut, the Molten Pinnacle";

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

fn fixture(spell: &str, library: &[&str], life: i32) -> Game<'static> {
    let mut actor = Player::default();
    actor.hand.push(card(spell));
    for _ in 0..7 {
        actor.put_in_play(card("Forest"));
    }
    actor.library = library.iter().rev().map(|name| card(name)).collect();
    let mut defender = Player::default();
    defender.life = life;
    let mut game = Game::new([actor, defender]);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn order_triggers(game: &mut Game) {
    if let Some(order) = game.pending_trigger_order() {
        let indices: Vec<_> = (0..order.entries.len()).collect();
        game.order_priority_triggers(order.chooser, &indices)
            .unwrap();
    }
}

fn valakut_library(mountains: usize) -> Vec<&'static str> {
    std::iter::once(VALAKUT)
        .chain(std::iter::repeat_n("Mountain", mountains))
        .chain(["Grizzly Bears", "Forest"])
        .collect()
}

#[test]
fn scapeshift_and_valakut_trace() {
    for label in [
        "five",
        "six",
        "leave-mountain",
        "leave-source",
        "decline",
        "zero",
    ] {
        let mountains = if label == "five" { 5 } else { 6 };
        let mut game = fixture("Scapeshift", &valakut_library(mountains), 20);
        let ids: Vec<_> = game.player(One).battlefield.iter().map(|b| b.id).collect();
        let depths: Vec<_> = (0..=mountains).collect();
        game.cast_main(0, Target::None).unwrap();
        let (sacrifices, search) = if label == "zero" {
            (&[][..], &[][..])
        } else {
            (ids.as_slice(), depths.as_slice())
        };
        game.resolve_land_exchange(sacrifices, search).unwrap();
        order_triggers(&mut game);
        let actor = game.player(One);
        let tapped = actor.battlefield.iter().filter(|b| b.tapped).count();
        let yard = actor.graveyard.iter().filter(|c| c.is_land()).count();
        let triggers = game.stack_size();
        println!("TRACE scapeshift|{label}|search|{tapped}|{yard}|{triggers}");
        assert_eq!(
            triggers,
            if matches!(label, "five" | "zero") {
                0
            } else {
                6
            }
        );
        assert_eq!(yard, sacrifices.len());
        assert_eq!(tapped, if label == "zero" { 4 } else { search.len() });
        assert_eq!(actor.remaining_land_plays(), 1);
        if matches!(label, "leave-mountain" | "leave-source") {
            let name = if label == "leave-mountain" {
                "Mountain"
            } else {
                VALAKUT
            };
            let id = actor
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .unwrap()
                .id;
            game.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
        }
        while game.stack_size() > 0 {
            if label == "decline" {
                game.resolve_optional_permanent_trigger(false).unwrap();
            } else {
                game.resolve_top().unwrap();
            }
        }
        let life = game.player(Two).life;
        println!("TRACE scapeshift|{label}|life|{life}");
        assert_eq!(
            life,
            match label {
                "six" | "leave-source" => 2,
                "leave-mountain" => 17,
                _ => 20,
            }
        );
    }
}

#[test]
fn invalid_search_keeps_the_spell_and_sacrifices_in_place() {
    let mut game = fixture("Scapeshift", &valakut_library(6), 20);
    game.cast_main(0, Target::None).unwrap();
    let ids: Vec<_> = game.player(One).battlefield.iter().map(|b| b.id).collect();
    for (sacrifices, depths) in [
        (&ids[..1], &[0, 1][..]),
        (&ids[..2], &[0, 0][..]),
        (&ids[..1], &[7][..]),
        (&[ids[0], ids[0]][..], &[0][..]),
    ] {
        assert!(game.resolve_land_exchange(sacrifices, depths).is_err());
        assert!(game.player(One).graveyard.is_empty());
        assert_eq!(game.player(One).battlefield.len(), 7);
        assert_eq!(game.player(One).library.len(), 9);
        assert_eq!(game.stack_size(), 1);
    }
    game.resolve_land_exchange(&ids[..1], &[0]).unwrap();
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == VALAKUT && b.tapped)
    );
    assert_eq!(game.stack_size(), 0);
}

#[test]
fn heuristic_finds_the_lethal_scapeshift_in_a_library() {
    for life in [18, 19] {
        let mut game = fixture("Scapeshift", &valakut_library(6), life);
        let play = choose_priority_play(&mut game, One, AiPolicy::default());
        if life == 19 {
            assert!(play.is_none());
            continue;
        }
        game.play_priority_action(One, play.expect("lethal Scapeshift"))
            .unwrap();
        game.resolve_top().unwrap();
        order_triggers(&mut game);
        assert_eq!(game.stack_size(), 6);
        game.resolve_stack().unwrap();
        assert_eq!(game.outcome, Outcome::Win(One));
    }
}

#[test]
fn fixed_sacrifices_and_power_threshold_share_the_land_search() {
    for (spell, sacrifices, limit, large_creature) in [
        ("Roiling Regrowth", 1, 2, false),
        ("Cycle of Renewal", 1, 2, false),
        ("Planar Engineering", 2, 4, false),
        ("Entish Restoration", 1, 2, false),
        ("Entish Restoration", 1, 3, true),
    ] {
        let mut game = fixture(spell, &valakut_library(6), 20);
        if large_creature {
            game.add_card_to_zone(
                One,
                forge_native::game::card_identity::PlayerZone::Battlefield,
                card("Colossal Dreadmaw"),
            );
            game.check_state_effects();
        }
        game.cast_main(0, Target::None).unwrap();
        let ids: Vec<_> = game
            .player(One)
            .battlefield
            .iter()
            .take(sacrifices)
            .map(|b| b.id)
            .collect();
        assert!(game.resolve_land_exchange(&ids, &[0]).is_err());
        assert!(
            game.resolve_land_exchange(&ids, &(1..=limit + 1).collect::<Vec<_>>())
                .is_err()
        );
        game.resolve_land_exchange(&ids, &(1..=limit).collect::<Vec<_>>())
            .unwrap();
        assert_eq!(
            game.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Mountain") && b.tapped)
                .count(),
            limit
        );
    }
}
