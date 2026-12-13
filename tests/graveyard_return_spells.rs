use forge_native::{
    catalog::Catalog,
    duel::{choose_main_cast, parse_card, simulation_candidates},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        modal::ModeChoice,
    },
};
use std::sync::OnceLock;

const LOAM: &str = "Life from the Loam";
const LANDS: [&str; 4] = ["Forest", "Forest", "Wasteland", "Thespian's Stage"];

fn script(name: &str) -> &'static str {
    static DB: OnceLock<Catalog> = OnceLock::new();
    DB.get_or_init(|| Catalog::installed().unwrap())
        .get(name)
        .unwrap()
}

fn card(name: &str) -> Card<'static> {
    parse_card(script(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(one: &[&str], two: &[&str]) -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    for (seat, lands) in [(One, one), (Two, two)] {
        for &land in lands {
            game.add_card_to_zone(seat, PlayerZone::Battlefield, card(land));
        }
    }
    game
}

fn grave(game: &mut Game<'static>, owner: Seat, name: &str) -> Target {
    game.add_card_to_zone(owner, PlayerZone::Graveyard, card(name));
    let first = game
        .player(owner)
        .graveyard
        .last()
        .unwrap()
        .graveyard_id
        .unwrap();
    Target::Graveyard {
        owner,
        first,
        second: None,
    }
}

fn hand<'g>(game: &'g Game, seat: Seat) -> Vec<&'g str> {
    let mut names: Vec<_> = game
        .player(seat)
        .hand
        .iter()
        .map(|card| card.name)
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn loam_announces_zero_to_three_distinct_land_visits() {
    for count in 0..=3 {
        let mut game = fixture(&["Forest", "Forest"], &[]);
        let targets = LANDS.map(|name| grave(&mut game, One, name));
        let creature = grave(&mut game, One, "Grizzly Bears");
        let other_land = grave(&mut game, Two, "Forest");
        game.add_card_to_zone(One, PlayerZone::Hand, card(LOAM));
        let source = CastFrom::Hand(0);
        for invalid in [
            &targets[..],
            &[targets[0], targets[0]],
            &[creature],
            &[other_land],
        ] {
            assert!(game.cast_target_clauses(One, source, &[invalid]).is_err());
            assert_eq!(game.stack_size(), 0);
            assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
            assert_eq!(hand(&game, One), [LOAM]);
        }
        game.cast_target_clauses(One, source, &[&targets[..count]])
            .unwrap();
        game.resolve_stack().unwrap();
        let mut expected = LANDS[..count].to_vec();
        expected.sort_unstable();
        assert_eq!(hand(&game, One), expected);
        assert!(
            game.player(One)
                .hand
                .iter()
                .all(|c| c.seen_in_hand_by == Some((Two, game.turn)))
        );
        assert_eq!(game.player(One).graveyard.len(), 6 - count);
        assert_eq!(game.player(Two).graveyard.len(), 1);
        println!(
            "TRACE graveyard-return|loam-{count}|{}|{}",
            expected.join(","),
            game.player(One).graveyard.len()
        );
    }
}

#[test]
fn loam_uses_a_graveyard_visit_even_when_the_same_land_returns() {
    let mut game = fixture(&["Forest", "Forest"], &[]);
    let wasteland = grave(&mut game, One, "Wasteland");
    let forest = grave(&mut game, One, "Forest");
    let original = game.player(One).graveyard[0].clone();
    game.add_card_to_zone(One, PlayerZone::Hand, card(LOAM));
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&[wasteland, forest]])
        .unwrap();
    game.move_from_graveyard(One, 0, Destination::Library(0))
        .unwrap();
    game.mill(One, 1);
    let returned = &game.player(One).graveyard[1];
    assert_eq!(original.game_id, returned.game_id);
    assert_ne!(original.graveyard_id, returned.graveyard_id);
    game.resolve_stack().unwrap();
    assert_eq!(hand(&game, One), ["Forest"]);
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|card| card.name == "Wasteland")
    );
    println!("TRACE graveyard-return|revisited|Forest|true");
}

#[test]
fn loam_can_dredge_and_recover_lands_from_the_newly_milled_cards() {
    for size in [8, 9] {
        let mut game = fixture(&["Forest", "Forest"], &[]);
        grave(&mut game, One, LOAM);
        let library = ["Wasteland", "Forest", "Grizzly Bears"]
            .into_iter()
            .chain(std::iter::repeat_n("Island", size - 3));
        for name in library {
            game.add_card_to_zone(One, PlayerZone::Library, card(name));
        }
        game.draw_cards(One, 1);
        let after_draw = hand(&game, One).join(",");
        let remaining = game.player(One).library.len();
        if size == 9 {
            assert_eq!((after_draw.as_str(), remaining), (LOAM, 6));
            let choices = game.choose_hand_modes(One, 0).unwrap();
            assert_eq!(choices[0].targets.len(), 2);
            assert!(simulation_candidates(&game, One).iter().any(|plan| {
                matches!(&plan.action, forge_native::duel::PriorityPlay::TargetClauses(_, choices) if choices[0].targets.len() == 2)
            }));
            assert_eq!(choose_main_cast(&game), Some(CastFrom::Hand(0)));
            game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
                .unwrap();
            game.resolve_stack().unwrap();
            assert_eq!(hand(&game, One), ["Forest", "Wasteland"]);
        } else {
            assert_eq!((after_draw.as_str(), remaining), ("Wasteland", 7));
        }
        println!(
            "TRACE graveyard-return|dredge-{size}|{after_draw}|{remaining}|{}",
            hand(&game, One).join(",")
        );
    }
    let mut game = fixture(&["Forest", "Forest"], &[]);
    game.add_card_to_zone(One, PlayerZone::Hand, card(LOAM));
    assert_eq!(choose_main_cast(&game), None);
}

#[test]
fn optional_urborg_uprising_targets_and_its_follow_up_draw_resolve_together() {
    for (name, count, removed, expected) in [
        ("empty", 0, 0, vec!["Island"]),
        ("partial", 2, 1, vec!["Hill Giant", "Island"]),
        ("gone", 2, 2, vec![]),
    ] {
        let mut game = fixture(&["Swamp"; 5], &[]);
        let targets = [
            grave(&mut game, One, "Grizzly Bears"),
            grave(&mut game, One, "Hill Giant"),
        ];
        game.add_card_to_zone(One, PlayerZone::Library, card("Island"));
        game.add_card_to_zone(One, PlayerZone::Hand, card("Urborg Uprising"));
        game.cast_target_clauses(One, CastFrom::Hand(0), &[&targets[..count]])
            .unwrap();
        for _ in 0..removed {
            game.exile_from_graveyard(One, 0).unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(hand(&game, One), expected);
        println!(
            "TRACE graveyard-return|uprising-{name}|{}",
            expected.join(",")
        );
    }
}

#[test]
fn modal_recovery_respects_a_required_count_and_a_creature_subtype() {
    let mut game = fixture(&["Swamp"], &[]);
    let bear = grave(&mut game, One, "Grizzly Bears");
    let zombie = grave(&mut game, One, "Walking Corpse");
    let another = grave(&mut game, One, "Scathe Zombies");
    game.add_card_to_zone(One, PlayerZone::Hand, card("Ghoulcaller's Chant"));
    let source = CastFrom::Hand(0);
    let two = |first, second| ModeChoice {
        index: 1,
        targets: vec![(first, 1), (second, 1)],
    };
    for invalid in [
        ModeChoice::targeted(1, zombie),
        two(zombie, zombie),
        two(zombie, bear),
    ] {
        assert!(game.cast_modal(One, source, &[invalid]).is_err());
    }
    game.cast_modal(One, source, &[two(zombie, another)])
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(hand(&game, One), ["Scathe Zombies", "Walking Corpse"]);
    assert_eq!(game.player(One).graveyard.len(), 2);
    println!("TRACE graveyard-return|chant|Scathe Zombies,Walking Corpse");
}

#[test]
fn a_copy_can_announce_distinct_land_visits_from_its_own_graveyard() {
    let mut game = fixture(&["Forest", "Forest"], &["Island", "Island"]);
    let first = [
        grave(&mut game, One, "Forest"),
        grave(&mut game, One, "Wasteland"),
    ];
    let second = [
        grave(&mut game, Two, "Island"),
        grave(&mut game, Two, "Swamp"),
    ];
    game.add_card_to_zone(One, PlayerZone::Hand, card(LOAM));
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Twincast"));
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&first])
        .unwrap();
    let loam = Target::Spell(game.top_spell_id().unwrap());
    game.cast_with_priority(Two, CastFrom::Hand(0), loam, 0)
        .unwrap();
    assert!(game.resolve_copy_spell_targets(&second[..1]).is_err());
    assert!(game.resolve_copy_spell_targets(&[second[0]; 2]).is_err());
    game.resolve_copy_spell_targets(&second).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(hand(&game, One), ["Forest", "Wasteland"]);
    assert_eq!(hand(&game, Two), ["Island", "Swamp"]);
}

#[test]
fn casting_from_the_graveyard_cannot_target_the_announcing_card() {
    let script = script(LOAM)
        .replace("Land.YouCtrl", "Card.YouOwn")
        .replace("K:Dredge:3", "K:Flashback:1 G");
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    for _ in 0..2 {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Forest"));
    }
    game.add_card_to_zone(One, PlayerZone::Graveyard, parse_card(&script).unwrap());
    let source_id = game.player(One).graveyard[0].graveyard_id.unwrap();
    let own_spell = Target::Graveyard {
        owner: One,
        first: source_id,
        second: None,
    };
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Grizzly Bears"));
    let other = Target::Graveyard {
        owner: One,
        first: game.player(One).graveyard[1].graveyard_id.unwrap(),
        second: None,
    };
    let source = game
        .graveyard_casts_for(One, One, source_id)
        .next()
        .unwrap();
    assert!(
        game.cast_target_clauses(One, source, &[&[own_spell]])
            .is_err()
    );
    assert_eq!(game.player(One).graveyard.len(), 2);
    game.cast_target_clauses(One, source, &[&[other]]).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(hand(&game, One), ["Grizzly Bears"]);
    assert_eq!(game.player(One).exile[0].name, LOAM);
}
