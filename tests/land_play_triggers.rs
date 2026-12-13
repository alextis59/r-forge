use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat, Target, card_identity::PlayerZone,
        modal::ModeChoice,
    },
    mana::Color,
};
use std::sync::OnceLock;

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

fn fixture(host: &str, holder: Seat, on_board: bool) -> Game<'static> {
    let mut players = [Player::default(), Player::default()];
    for player in &mut players {
        player.library = vec![card("Island"); 4];
    }
    if on_board {
        players[holder as usize].put_in_play(card(host));
    }
    let mut game = Game::new(players);
    game.phase = Phase::Main1;
    game
}

fn checkpoint(game: &Game, case: &str, stage: &str, host: &str, holder: Seat) -> [usize; 6] {
    let player = game.player(holder);
    let body = player
        .battlefield
        .iter()
        .find(|body| body.card.name == host);
    let snapshot = [
        game.stack_size(),
        game.player(Seat::One).hand.len(),
        game.player(Seat::Two).hand.len(),
        usize::from(body.is_some()),
        player
            .graveyard
            .iter()
            .filter(|card| card.name == host)
            .count(),
        body.map_or(0, |body| usize::from(body.plus_one_counters)),
    ];
    let [stack, hand, other_hand, board, graveyard, counters] = snapshot;
    println!(
        "TRACE played-land|{case}|{stage}|{stack}|{hand}|{other_hand}|{board}|{graveyard}|{counters}"
    );
    snapshot
}

#[test]
fn playing_a_land_notifies_the_matching_battlefield_triggers() {
    use Seat::{One, Two};
    for (case, host, holder, play, stack, expected) in [
        (
            "city-self",
            "City of Traitors",
            One,
            true,
            0,
            [0, 0, 0, 1, 0, 0],
        ),
        (
            "city-another",
            "City of Traitors",
            One,
            true,
            1,
            [0, 0, 0, 0, 1, 0],
        ),
        (
            "city-opponent",
            "City of Traitors",
            Two,
            true,
            0,
            [0, 0, 0, 1, 0, 0],
        ),
        (
            "city-put",
            "City of Traitors",
            One,
            false,
            0,
            [0, 0, 0, 1, 0, 0],
        ),
        (
            "city-returned",
            "City of Traitors",
            One,
            true,
            1,
            [0, 0, 0, 1, 0, 0],
        ),
        (
            "horn-ours",
            "Horn of Greed",
            One,
            true,
            1,
            [0, 1, 0, 1, 0, 0],
        ),
        (
            "horn-theirs",
            "Horn of Greed",
            Two,
            true,
            1,
            [0, 1, 0, 1, 0, 0],
        ),
        (
            "horn-put",
            "Horn of Greed",
            One,
            false,
            0,
            [0, 0, 0, 1, 0, 0],
        ),
        (
            "horn-removed",
            "Horn of Greed",
            One,
            true,
            1,
            [0, 2, 0, 0, 0, 0],
        ),
        (
            "wurm-ours",
            "Dirtcowl Wurm",
            One,
            true,
            0,
            [0, 0, 0, 1, 0, 0],
        ),
        (
            "wurm-theirs",
            "Dirtcowl Wurm",
            Two,
            true,
            1,
            [0, 0, 0, 1, 0, 1],
        ),
        ("pangosaur", "Pangosaur", Two, true, 1, [0, 0, 1, 0, 0, 0]),
    ] {
        let self_play = case == "city-self";
        let mut game = fixture(host, holder, !self_play);
        game.add_card_to_zone(
            One,
            PlayerZone::Hand,
            card(if self_play { host } else { "Forest" }),
        );
        if play {
            game.play_land(0).unwrap();
        } else {
            game.put_from_hand_onto_battlefield(One, 0).unwrap();
        }
        assert_eq!(
            checkpoint(&game, case, "announced", host, holder),
            [stack, 0, 0, 1, 0, 0],
            "{case}"
        );
        if matches!(case, "city-returned" | "horn-removed") {
            let id = game
                .player(One)
                .battlefield
                .iter()
                .find(|body| body.card.name == host)
                .unwrap()
                .id;
            game.move_from_battlefield(One, id, Destination::Hand)
                .unwrap();
            if case == "city-returned" {
                game.put_from_hand_onto_battlefield(One, 0).unwrap();
            }
        }
        game.resolve_stack().unwrap();
        assert_eq!(
            checkpoint(&game, case, "resolved", host, holder),
            expected,
            "{case}"
        );
    }
}

#[test]
fn city_produces_two_colorless_mana_before_its_sacrifice_resolves() {
    let mut game = fixture("City of Traitors", Seat::One, true);
    game.add_card_to_zone(Seat::One, PlayerZone::Hand, card("Forest"));
    game.play_land(0).unwrap();
    assert_eq!(game.stack_size(), 1);
    let city = game.player(Seat::One).battlefield[0].id;
    game.activate_mana(Seat::One, city, Color::Colorless, None)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Seat::One).mana_pool.len(), 2);
    assert_eq!(game.player(Seat::One).graveyard[0].name, "City of Traitors");
}

fn land_permission_checkpoint(game: &Game, stage: &str, expected: (usize, i32, usize, bool, bool)) {
    let player = game.player(Seat::One);
    let snapshot = (
        game.stack_size(),
        player.life,
        player
            .battlefield
            .iter()
            .filter(|body| body.card.is_land())
            .count(),
        game.can_play_land(),
        player.remaining_land_plays() == u32::MAX,
    );
    let (stack, life, lands, legal, unlimited) = snapshot;
    println!("TRACE played-land|fastbond|{stage}|{stack}|{life}|{lands}|{legal}|{unlimited}");
    assert_eq!(snapshot, expected, "{stage}");
}

#[test]
fn fastbond_reacts_to_later_plays_and_keeps_pending_damage_when_removed() {
    use Seat::One;
    let mut game = fixture("Fastbond", One, true);
    for _ in 0..5 {
        game.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
    }
    land_permission_checkpoint(&game, "ready", (0, 20, 0, true, true));
    game.play_land(0).unwrap();
    land_permission_checkpoint(&game, "first", (0, 20, 1, true, true));
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    land_permission_checkpoint(&game, "put", (0, 20, 2, true, true));
    game.play_land(0).unwrap();
    land_permission_checkpoint(&game, "second", (1, 20, 3, false, true));
    game.resolve_top().unwrap();
    land_permission_checkpoint(&game, "second-resolved", (0, 19, 3, true, true));
    game.play_land(0).unwrap();
    let fastbond = game
        .player(One)
        .battlefield
        .iter()
        .find(|body| body.card.name == "Fastbond")
        .unwrap()
        .id;
    game.move_from_battlefield(One, fastbond, Destination::Hand)
        .unwrap();
    land_permission_checkpoint(&game, "removed", (1, 19, 4, false, false));
    game.resolve_top().unwrap();
    land_permission_checkpoint(&game, "third-resolved", (0, 18, 4, false, false));
    assert!(game.play_land(0).is_err());
}

#[test]
fn multiple_fastbonds_trigger_separately_and_deal_preventable_damage() {
    use Seat::One;
    let mut game = fixture("Fastbond", One, true);
    for name in ["Fastbond", "Plains"] {
        game.add_card_to_zone(One, PlayerZone::Hand, card(name));
        game.put_from_hand_onto_battlefield(One, 0).unwrap();
    }
    for _ in 0..2 {
        game.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
        game.play_land(0).unwrap();
    }
    assert_eq!(game.stack_size(), 2);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Healing Salve"));
    game.cast_modal(
        One,
        CastFrom::Hand(0),
        &[ModeChoice::targeted(1, Target::Player(One))],
    )
    .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).life, 20);
}

#[test]
fn the_ai_avoids_a_lethal_fastbond_trigger() {
    use Seat::One;
    let mut one = Player::default();
    one.life = 1;
    one.put_in_play(card("Fastbond"));
    let mut game = Game::new([one, Player::default()]);
    game.phase = Phase::Main1;
    for _ in 0..2 {
        game.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
    }
    assert!(matches!(
        choose_priority_play(&mut game, One, AiPolicy::default()),
        Some(PriorityPlay::Land(0))
    ));
    game.play_land(0).unwrap();
    assert!(game.can_play_land());
    assert!(!matches!(
        choose_priority_play(&mut game, One, AiPolicy::default()),
        Some(PriorityPlay::Land(_) | PriorityPlay::LandFace { .. })
    ));
}

#[test]
fn burgeoning_places_an_optional_land_during_the_opponents_turn() {
    use Seat::{One, Two};
    for (case, holder, play, expected_stack, place) in [
        ("accept", Two, true, 1, true),
        ("decline", Two, true, 1, false),
        ("removed", Two, true, 1, true),
        ("no-land", Two, true, 1, false),
        ("ours", One, true, 0, false),
        ("put", Two, false, 0, false),
    ] {
        let mut game = fixture("Burgeoning", holder, true);
        game.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
        game.add_card_to_zone(holder, PlayerZone::Hand, card("Grizzly Bears"));
        if case != "no-land" {
            game.add_card_to_zone(holder, PlayerZone::Hand, card("Tranquil Cove"));
        }
        if play {
            game.play_land(0).unwrap();
        } else {
            game.put_from_hand_onto_battlefield(One, 0).unwrap();
        }
        assert_eq!(game.stack_size(), expected_stack, "{case}");
        let snapshot = |game: &Game, stage| {
            let player = game.player(holder);
            let cove = player
                .battlefield
                .iter()
                .find(|body| body.card.name == "Tranquil Cove");
            println!(
                "TRACE played-land|burgeoning-{case}|{stage}|{}|{}|{}|{}|{}",
                game.stack_size(),
                player.life,
                player.hand.len(),
                cove.is_some(),
                cove.is_some_and(|land| land.tapped)
            );
        };
        snapshot(&game, "announced");
        if expected_stack > 0 {
            assert!(game.resolve_land_placement_trigger(Some(0)).is_err());
            assert_eq!(game.stack_size(), 1);
        }
        match case {
            "removed" => {
                let id = game.player(holder).battlefield[0].id;
                game.move_from_battlefield(holder, id, Destination::Hand)
                    .unwrap();
                game.resolve_land_placement_trigger(Some(1)).unwrap();
            }
            "decline" => game.resolve_land_placement_trigger(None).unwrap(),
            _ => {}
        }
        game.resolve_stack().unwrap();
        snapshot(&game, "resolved");
        let player = game.player(holder);
        assert_eq!(player.life, if place { 21 } else { 20 }, "{case}");
        assert_eq!(
            player
                .battlefield
                .iter()
                .any(|body| body.card.name == "Tranquil Cove" && body.tapped),
            place,
            "{case}"
        );
        if holder == Two {
            assert_eq!(player.remaining_land_plays(), 1);
        }
    }
}
