use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, Game, Phase, Player, Seat, Target, card_identity::PlayerZone,
        depths::PermanentRef,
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

fn fixture(own: &[&str], foe: &[&str], top_first: &[&str]) -> Game<'static> {
    let player = |board: &[&str], library: &[&str]| {
        let mut player = Player::default();
        player.library = library.iter().rev().map(|name| card(name)).collect();
        for &name in board {
            player.put_in_play(card(name));
        }
        player
    };
    let mut game = Game::new([player(own, top_first), player(foe, &["Mountain"; 8])]);
    game.phase = Phase::Main1;
    game
}

fn cast(game: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let hand = game.player(seat).hand.len();
    game.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    game.cast_without_paying(seat, hand, target).unwrap();
    game.resolve_top().unwrap();
}

fn body(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}

#[test]
fn trace_explore_land_nonland_and_empty_library() {
    for (label, library, bury, counters) in [
        ("land", Some("Forest"), false, 0),
        ("keep", Some("Grizzly Bears"), false, 1),
        ("bury", Some("Grizzly Bears"), true, 1),
        ("empty", None, false, 1),
    ] {
        let mut game = fixture(&[], &[], &library.into_iter().collect::<Vec<_>>());
        cast(&mut game, One, "Cenote Scout", Target::None);
        assert_eq!(game.stack_size(), 1);
        game.resolve_top_choosing_explore(|_, _| bury).unwrap();
        let player = game.player(One);
        assert_eq!(player.hand.len(), usize::from(label == "land"));
        assert_eq!(player.battlefield[0].plus_one_counters, counters);
        assert_eq!(player.explored_this_turn, 1);
        assert_eq!(player.library.len(), usize::from(label == "keep"));
        assert_eq!(
            player.public_library_top().map(|c| c.name),
            (label == "keep").then_some("Grizzly Bears")
        );
        assert_eq!(player.graveyard.len(), usize::from(bury));
        println!(
            "TRACE explore|{label}|{}|{}|{}|{}|{}",
            player.hand.len(),
            player.battlefield[0].plus_one_counters,
            player.library.len(),
            player.graveyard.len(),
            player.explored_this_turn,
        );
    }
}

#[test]
fn trace_repeated_exploration_and_exploration_rewards() {
    let mut game = fixture(
        &["Wildgrowth Walker", "Shadowed Caravel"],
        &[],
        &["Grizzly Bears", "Forest"],
    );
    cast(&mut game, One, "Jadelight Ranger", Target::None);
    game.resolve_top_choosing_explore(|_, _| true).unwrap();
    let player = game.player(One);
    assert_eq!(player.explored_this_turn, 2);
    assert_eq!(player.battlefield[2].plus_one_counters, 1);
    assert_eq!(player.hand[0].name, "Forest");
    assert_eq!(player.graveyard[0].name, "Grizzly Bears");
    assert_eq!(game.stack_size(), 4);
    game.resolve_stack().unwrap();
    let player = game.player(One);
    assert_eq!(player.life, 26);
    assert_eq!(player.battlefield[0].plus_one_counters, 2);
    assert_eq!(player.battlefield[1].plus_one_counters, 2);
    println!(
        "TRACE explore|twice|{}|{}|{}|{}|{}",
        player.explored_this_turn,
        player.battlefield[2].plus_one_counters,
        player.life,
        player.battlefield[0].plus_one_counters,
        player.battlefield[1].plus_one_counters,
    );
}

#[test]
fn path_of_discovery_explores_after_the_creature_leaves() {
    let mut game = fixture(
        &["Path of Discovery", "Wildgrowth Walker"],
        &[],
        &["Forest"],
    );
    cast(&mut game, One, "Grizzly Bears", Target::None);
    let bears = body(&game, One, "Grizzly Bears");
    cast(&mut game, Two, "Unsummon", bears.target());
    game.resolve_top_choosing_explore(|_, _| panic!("the revealed card is a land"))
        .unwrap();
    game.resolve_stack().unwrap();
    let player = game.player(One);
    assert_eq!(player.explored_this_turn, 1);
    assert_eq!(
        player.hand.iter().map(|c| c.name).collect::<Vec<_>>(),
        ["Grizzly Bears", "Forest"]
    );
    assert_eq!(player.life, 23);
    assert_eq!(player.battlefield[1].plus_one_counters, 1);
}

#[test]
fn exploration_rewards_can_check_the_revealed_card_and_offer_land_placement() {
    let mut game = fixture(
        &["Nicanzil, Current Conductor"],
        &[],
        &["Forest", "Grizzly Bears"],
    );
    cast(&mut game, One, "Cenote Scout", Target::None);
    game.resolve_top().unwrap();
    let mut declined = game.clone();
    declined.resolve_explore_land(None).unwrap();
    assert_eq!(declined.player(One).hand[0].name, "Forest");
    game.resolve_explore_land(Some(0)).unwrap();
    let land = game.player(One).battlefield.last().unwrap();
    assert_eq!((land.card.name, land.tapped), ("Forest", true));
    assert_eq!(game.player(One).remaining_land_plays(), 1);
    cast(&mut game, One, "Cenote Scout", Target::None);
    game.resolve_top_choosing_explore(|_, _| false).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 1);
}

#[test]
fn a_paid_x_explorer_uses_the_mana_paid_for_its_spell() {
    for x in [0, 2] {
        let mut game = fixture(&["Forest"; 3], &[], &["Grizzly Bears"]);
        game.add_card_to_zone(One, PlayerZone::Hand, card("Jadelight Spelunker"));
        game.cast_from_x(CastFrom::Hand(0), Target::None, x)
            .unwrap();
        game.resolve_top().unwrap();
        game.resolve_top_choosing_explore(|_, _| false).unwrap();
        let player = game.player(One);
        assert_eq!(player.explored_this_turn, u32::from(x));
        assert_eq!(player.battlefield.last().unwrap().plus_one_counters, x);
        assert_eq!(player.library.len(), 1);
    }
}

#[test]
fn trace_dungeoneer_protects_the_chosen_party_attacker() {
    let mut game = fixture(
        &[
            "Mountain",
            "Forest",
            "Seasoned Dungeoneer",
            "Prodigal Pyromancer",
            "Grizzly Bears",
        ],
        &["Prodigal Pyromancer", "Hill Giant"],
        &["Grizzly Bears", "Forest", "Forest"],
    );
    // The effect can trigger when its source stays back, and it targets only a party member.
    game.advance().unwrap();
    game.declare_attackers(&[3, 4], |_| true).unwrap();
    assert_eq!(game.stack_size(), 1);
    assert!(
        game.choose_triggered_explorer(body(&game, One, "Grizzly Bears"))
            .is_err()
    );
    let wizard = body(&game, One, "Prodigal Pyromancer");
    game.choose_triggered_explorer(wizard).unwrap();
    game.resolve_top_choosing_explore(|_, _| false).unwrap();
    let opponent = body(&game, Two, "Prodigal Pyromancer");
    assert!(
        game.activate_damage(Two, opponent.id, wizard.target())
            .is_err()
    );
    assert_eq!(game.player(One).battlefield[3].plus_one_counters, 1);

    let enemy = body(&game, Two, "Hill Giant");
    game.add_card_to_zone(One, PlayerZone::Hand, card("Pit Fight"));
    game.cast_target_clauses(
        One,
        CastFrom::Hand(0),
        &[&[wizard.target()], &[enemy.target()]],
    )
    .unwrap();
    game.resolve_stack().unwrap();
    let wizard_body = &game.player(One).battlefield[3];
    assert_eq!(wizard_body.marked_damage(), 0);
    let giant_damage = game.player(Two).battlefield[1].marked_damage();
    assert_eq!(giant_damage, 2);
    let blocked = [
        Attack {
            attacker: 3,
            blockers: vec![1],
        },
        Attack {
            attacker: 4,
            blockers: vec![],
        },
    ];
    assert!(game.declare_blocks_with_priority(&blocked).is_err());
    println!(
        "TRACE explore|dungeoneer|{}|{}|{}|{}",
        game.player(One).battlefield[3].plus_one_counters,
        game.player(One).explored_this_turn,
        game.player(One).battlefield[3].marked_damage(),
        giant_damage,
    );
    while game.active == One {
        game.resolve_stack().unwrap();
        game.advance().unwrap();
    }
    game.activate_damage(Two, opponent.id, wizard.target())
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[3].marked_damage(), 1);
}

#[test]
fn dungeoneer_entry_takes_the_initiative() {
    let mut game = fixture(&[], &[], &["Forest"; 4]);
    cast(&mut game, One, "Seasoned Dungeoneer", Target::None);
    game.resolve_stack().unwrap();
    assert_eq!(game.initiative(), Some(One));
    assert_eq!(
        game.undercity_room(One),
        Some(forge_native::game::initiative::Room::SecretEntrance)
    );
}

#[test]
fn map_sacrifices_for_a_targeted_explore() {
    use forge_native::game::board_ability::{Play, Targets};
    let mut game = fixture(&["Forest", "Grizzly Bears"], &[], &["Forest"]);
    let map = game
        .token_prototype("c_a_map_sac_explore", "LCI", One)
        .unwrap();
    game.add_scenario_battlefield_card(One, map);
    game.activate_board_ability(Play {
        source: body(&game, One, "Map Token"),
        ability: 0,
        targets: Targets::One(body(&game, One, "Grizzly Bears")),
    })
    .unwrap();
    assert_eq!(game.player(One).battlefield.len(), 2);
    assert!(game.player(One).hand.is_empty());
    game.resolve_top_choosing_explore(|_, _| false).unwrap();
    assert_eq!(game.player(One).hand[0].name, "Forest");
    assert_eq!(game.player(One).explored_this_turn, 1);
}

#[test]
fn trace_topography_trackers_replace_each_explore_independently() {
    for (trackers, times) in [(1, 2), (2, 4)] {
        let board = vec!["Topography Tracker"; trackers];
        let mut game = fixture(&board, &[], &["Grizzly Bears"]);
        cast(&mut game, One, "Cenote Scout", Target::None);
        game.resolve_top_choosing_explore(|_, _| false).unwrap();
        let player = game.player(One);
        let counters = player.battlefield.last().unwrap().plus_one_counters;
        assert_eq!(u32::from(counters), times);
        assert_eq!(player.explored_this_turn, times);
        println!(
            "TRACE explore|trackers-{trackers}|{}|{counters}",
            player.explored_this_turn
        );
    }

    let mut game = fixture(&[], &[], &["Forest"]);
    cast(&mut game, One, "Topography Tracker", Target::None);
    game.resolve_top().unwrap();
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.is_token && b.card.has_type("Map"))
    );
}

#[test]
fn trace_chosen_explore_replacement_order_changes_how_often_you_scry() {
    let scry = parse_card(
        "Name:Exploration Scry\nManaCost:G\nTypes:Enchantment\n\
         R:Event$ Explore | ActiveZones$ Battlefield | ValidExplorer$ Creature.YouCtrl | ReplaceWith$ DBScry\n\
         SVar:DBScry:DB$ Scry | SubAbility$ DBExplore\n\
         SVar:DBExplore:DB$ Explore | Defined$ ReplacedCard\n",
    ).unwrap();
    for (first, scries) in [("Topography Tracker", 2), ("Exploration Scry", 1)] {
        let mut game = fixture(&["Topography Tracker"], &[], &["Forest"; 3]);
        game.add_scenario_battlefield_card(One, scry.clone());
        game.order_explore_replacements(One, &[body(&game, One, first)])
            .unwrap();
        cast(&mut game, One, "Cenote Scout", Target::None);
        game.resolve_top_choosing_explore(|_, _| false).unwrap();
        let player = game.player(One);
        assert_eq!(player.hand.len(), 2);
        assert_eq!(player.explored_this_turn, 2);
        assert_eq!(player.scry_this_turn, scries);
        println!(
            "TRACE explore|scries-{scries}|{}|{}|{}",
            player.hand.len(),
            player.explored_this_turn,
            player.scry_this_turn
        );
    }
}
