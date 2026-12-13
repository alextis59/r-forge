use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, LibraryChoice, Outcome, Phase, Player, Seat, Target,
        card_identity::PlayerZone,
    },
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

fn fixture() -> Game<'static> {
    let mut actor = Player::default();
    let mut opponent = Player::default();
    for land in ["Forest", "Island"].into_iter().cycle().take(6) {
        actor.put_in_play(card(land));
    }
    actor.library = ["Mountain", "Lightning Bolt", "Hill Giant", "Wastes"]
        .map(card)
        .into();
    opponent.library = vec![card("Island"); 4];
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    game
}

fn snapshot(game: &Game, case: &str, stage: &str, placed: &str) {
    let player = game.player(Seat::One);
    let added = player
        .battlefield
        .iter()
        .find(|body| body.card.name == placed);
    println!(
        "TRACE hand-placement|{case}|{stage}|{}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        player.hand.len(),
        player.library.len(),
        added.is_some(),
        added.is_some_and(|body| body.tapped),
        player.remaining_land_plays(),
        player.scry_this_turn
    );
}

#[test]
fn after_drawing_a_spell_can_place_an_eligible_hand_card_or_decline() {
    use Seat::One;
    for (case, name, placed, draws, tapped) in [
        ("spiral", "Growth Spiral", "Wastes", 1, false),
        ("decline", "Growth Spiral", "Wastes", 1, false),
        ("eureka", "Eureka Moment", "Wastes", 2, false),
        ("paradox", "Embrace the Paradox", "Wastes", 3, true),
        ("lessons", "Lessons from Life", "Wastes", 3, true),
        ("matter", "Mind into Matter", "Grizzly Bears", 2, true),
    ] {
        let mut game = fixture();
        game.add_card_to_zone(One, PlayerZone::Hand, card("Grizzly Bears"));
        game.add_card_to_zone(One, PlayerZone::Hand, card(name));
        let x = if case == "matter" { 2 } else { 0 };
        game.cast_from_x(CastFrom::Hand(1), Target::None, x)
            .unwrap();
        snapshot(&game, case, "announced", placed);
        assert!(game.resolve_hand_placement(&[], |_, _| Some(99)).is_err());
        assert_eq!(game.stack_size(), 1);
        assert_eq!(game.player(One).library.len(), 4);
        assert_eq!(game.player(One).hand.len(), 1);
        game.resolve_hand_placement(&[], |hand, eligible| {
            assert_eq!(hand.len(), draws + 1);
            assert!(
                eligible
                    .iter()
                    .all(|&index| hand[index].name != "Hill Giant")
            );
            if case == "decline" {
                None
            } else {
                Some(
                    eligible
                        .iter()
                        .copied()
                        .find(|&index| hand[index].name == placed)
                        .unwrap(),
                )
            }
        })
        .unwrap();
        snapshot(&game, case, "resolved", placed);
        let player = game.player(One);
        let permanent = player
            .battlefield
            .iter()
            .find(|body| body.card.name == placed);
        assert_eq!(
            permanent.map(|body| body.tapped),
            (case != "decline").then_some(tapped)
        );
        assert_eq!(player.remaining_land_plays(), 1);
        assert_eq!(player.library.len(), 4 - draws);
    }
}

#[test]
fn joint_exploration_scries_then_draws_and_checks_kicker_before_placement() {
    use Seat::One;
    for kicks in [0, 1] {
        let case = if kicks == 0 { "joint" } else { "joint-kicked" };
        let mut game = fixture();
        game.add_card_to_zone(One, PlayerZone::Hand, card("Joint Exploration"));
        game.cast_kicked(One, CastFrom::Hand(0), Target::None, kicks)
            .unwrap();
        snapshot(&game, case, "announced", "Wastes");
        let order = LibraryChoice {
            keep: vec![0],
            rest: vec![1],
        };
        game.resolve_hand_placement(&[order], |hand, eligible| {
            assert_eq!(kicks, 1);
            assert_eq!(eligible, [0]);
            assert_eq!(hand[0].name, "Wastes");
            Some(0)
        })
        .unwrap();
        snapshot(&game, case, "resolved", "Wastes");
        let player = game.player(One);
        assert_eq!(player.hand.len(), usize::from(kicks == 0));
        assert_eq!(player.scry_this_turn, 1);
        assert_eq!(player.library[0].name, "Hill Giant");
        assert_eq!(
            player
                .battlefield
                .iter()
                .any(|body| body.card.name == "Wastes"),
            kicks == 1
        );
    }
}

#[test]
fn gretchens_ability_can_be_used_without_tapping_and_outlives_its_source() {
    use Seat::One;
    let mut game = fixture();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Gretchen Titchwillow"));
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let source = game
        .player(One)
        .battlefield
        .iter()
        .find(|body| body.card.name == "Gretchen Titchwillow")
        .unwrap()
        .id;
    game.activate_draw(One, source).unwrap();
    snapshot(&game, "gretchen", "announced", "Wastes");
    game.move_from_battlefield(One, source, Destination::Hand)
        .unwrap();
    game.resolve_hand_placement(&[], |hand, options| {
        assert_eq!(options, [1]);
        assert_eq!(hand[1].name, "Wastes");
        Some(1)
    })
    .unwrap();
    snapshot(&game, "gretchen", "resolved", "Wastes");
    assert_eq!(game.player(One).hand[0].name, "Gretchen Titchwillow");
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|body| body.card.name == "Wastes" && !body.tapped)
    );
}

#[test]
fn explore_and_urban_evolution_grant_an_extra_land_play_for_the_turn() {
    use Seat::One;
    for (case, name, draws) in [("explore", "Explore", 1), ("urban", "Urban Evolution", 3)] {
        let mut game = fixture();
        for name in ["Forest", "Forest", "Forest", name] {
            game.add_card_to_zone(One, PlayerZone::Hand, card(name));
        }
        game.play_land(0).unwrap();
        assert_eq!(game.player(One).remaining_land_plays(), 0);
        game.cast_main(2, Target::None).unwrap();
        snapshot(&game, case, "announced", "Wastes");
        game.resolve_top().unwrap();
        snapshot(&game, case, "resolved", "Wastes");
        assert_eq!(game.player(One).library.len(), 4 - draws);
        assert_eq!(game.player(One).remaining_land_plays(), 1);
        game.play_land(0).unwrap();
        assert!(game.play_land(0).is_err());
        snapshot(&game, case, "used", "Wastes");
        for _ in 0..28 {
            if game.active != One {
                break;
            }
            game.advance().unwrap();
        }
        assert_ne!(game.active, One);
        assert!(game.player(One).command_zone.is_empty());
    }
}

#[test]
fn the_placed_lands_entry_trigger_waits_for_growth_spiral_to_finish() {
    use Seat::One;
    let mut actor = Player::default();
    actor.put_in_play(card("Forest"));
    actor.put_in_play(card("Island"));
    actor.library.push(card("Tranquil Cove"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    game.add_card_to_zone(One, PlayerZone::Hand, card("Growth Spiral"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Growth Spiral");
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(One).life, 20);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 21);
}

#[test]
fn an_immediate_victory_from_the_draw_ends_the_resolution() {
    use Seat::One;
    let mut actor = Player::default();
    for name in ["Forest", "Island", "Laboratory Maniac"] {
        actor.put_in_play(card(name));
    }
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    game.add_card_to_zone(One, PlayerZone::Hand, card("Growth Spiral"));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Wastes"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_hand_placement(&[], |_, _| panic!("the game already ended"))
        .unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
    assert_eq!(game.player(One).hand[0].name, "Wastes");
}

#[test]
fn a_targeted_spell_places_no_land_when_its_target_leaves_and_returns() {
    use Seat::{One, Two};
    for (name, host, label) in [
        ("Broken Bond", "Sol Ring", "bond"),
        ("Swell of Growth", "Grizzly Bears", "swell"),
    ] {
        for reenter in [false, true] {
            let case = format!("{label}-{}", if reenter { "returned" } else { "legal" });
            let mut game = fixture();
            game.add_card_to_zone(One, PlayerZone::Hand, card("Wastes"));
            game.add_card_to_zone(One, PlayerZone::Hand, card(name));
            game.add_card_to_zone(Two, PlayerZone::Battlefield, card(host));
            let id = game.player(Two).battlefield[0].id;
            game.cast_main(
                1,
                Target::Creature {
                    controller: Two,
                    id,
                },
            )
            .unwrap();
            snapshot(&game, &case, "announced", "Wastes");
            if reenter {
                game.move_from_battlefield(Two, id, Destination::Hand)
                    .unwrap();
                game.put_from_hand_onto_battlefield(Two, 0).unwrap();
            }
            game.resolve_hand_placement(&[], |_, eligible| {
                assert!(!reenter);
                assert_eq!(eligible, [0]);
                Some(0)
            })
            .unwrap();
            snapshot(&game, &case, "resolved", "Wastes");
            assert_eq!(game.player(One).hand.len(), usize::from(reenter));
            let target = game.player(Two).battlefield.first();
            if name == "Broken Bond" {
                assert_eq!(target.is_some(), reenter);
            } else {
                assert_eq!(
                    target.unwrap().power_toughness(),
                    Some(if reenter { (2, 2) } else { (4, 4) })
                );
            }
        }
    }
}
