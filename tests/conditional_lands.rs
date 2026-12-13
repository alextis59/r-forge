use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Attack, Card, Game, Phase, Player,
        Seat::{One, Three, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        cast_restriction::EntryChoice,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const CROSSROADS: &str = "Captivating Crossroads";

fn cards(group: &str) -> impl Iterator<Item = &'static str> + '_ {
    include_str!("../fixtures/conditional-lands.tsv")
        .lines()
        .filter_map(move |line| {
            let (condition, name) = line.split_once('\t').unwrap();
            (condition == group).then_some(name)
        })
}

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

fn play(game: &mut Game<'static>, name: &str) -> (bool, bool) {
    let active = game.active;
    let index = game.player(active).hand.len();
    let id = game.add_card_to_zone(active, PlayerZone::Hand, card(name));
    game.play_land(index).unwrap();
    let land = game
        .player(active)
        .battlefield
        .iter()
        .find(|land| land.card.game_id == Some(id))
        .unwrap();
    (land.tapped, land.card.chosen_mana_colors != 0)
}

fn check(game: &mut Game<'static>, name: &str, position: &str, tapped: bool) {
    let result = play(game, name);
    println!(
        "TRACE conditional-land|{name}|{position}|{}|{}",
        result.0, result.1
    );
    assert_eq!(result, (tapped, name == CROSSROADS), "{name} {position}");
}

fn table(teams: [Option<u8>; 3], life: [i32; 3]) -> Game<'static> {
    let mut players = vec![Player::default(); 3];
    for (player, life) in players.iter_mut().zip(life) {
        player.life = life;
    }
    let mut game = Game::before_table_play(players, One, &teams).unwrap();
    game.phase = Phase::Main1;
    game
}

#[test]
fn opponent_count_uses_live_opposing_seats() {
    for name in cards("opponents") {
        let mut duel = Game::new([Player::default(), Player::default()]);
        duel.phase = Phase::Main1;
        check(&mut duel, name, "duel", true);
        check(&mut table([None; 3], [20; 3]), name, "two opponents", false);
    }

    check(
        &mut table([Some(0), Some(1), Some(0)], [20; 3]),
        "Luxury Suite",
        "one opponent and an ally",
        true,
    );
    let mut game = table([None; 3], [20; 3]);
    game.concede(Three);
    check(&mut game, "Luxury Suite", "one opponent conceded", true);
}

#[test]
fn lowest_life_includes_allies_and_excludes_players_who_left() {
    for name in cards("life") {
        check(
            &mut table([None; 3], [20, 20, 13]),
            name,
            "lowest life 13",
            false,
        );
        check(
            &mut table([None; 3], [20, 20, 14]),
            name,
            "lowest life 14",
            true,
        );
    }

    check(
        &mut table([Some(0), Some(1), Some(0)], [20, 20, 13]),
        "Abandoned Campground",
        "ally at 13",
        false,
    );
    let mut game = table([None; 3], [20, 20, 13]);
    game.concede(Three);
    check(
        &mut game,
        "Abandoned Campground",
        "low player conceded",
        true,
    );
    check(
        &mut table([None; 3], [13, 20, 20]),
        "Abandoned Campground",
        "controller at 13",
        false,
    );
}

fn duel_through_turns() -> Game<'static> {
    let mut players = [Player::default(), Player::default()];
    for player in &mut players {
        player.library = vec![card("Island"); 10];
    }
    let mut game = Game::new(players);
    game.phase = Phase::Main1;
    game
}

fn advance_to_main(game: &mut Game<'_>, turn: u32) {
    while (game.turn, game.phase) != (turn, Phase::Main1) {
        assert!(game.turn <= turn);
        game.advance().unwrap();
    }
}

#[test]
fn crossroads_checks_the_starters_own_turns_and_chooses_a_color_each_time() {
    let mut game = duel_through_turns();
    for own_turn in 1..=4 {
        advance_to_main(&mut game, 2 * own_turn - 1);
        assert_eq!(game.active, One);
        check(
            &mut game.clone(),
            CROSSROADS,
            &format!("starter turn {own_turn}"),
            own_turn < 3,
        );
    }
    let mut game = duel_through_turns();
    advance_to_main(&mut game, 2);
    assert_eq!(game.active, Two);
    check(&mut game, CROSSROADS, "non-starter turn 1", false);
}

#[test]
fn crossroads_uses_extra_turns_and_rolls_back_turn_counts() {
    let mut game = duel_through_turns();
    let mut history = game.checkpoint_history();
    let before = history.capture(&game).expect("record the starting turn");
    for turn in 1..=2 {
        let index = game.player(One).hand.len();
        game.add_card_to_zone(One, PlayerZone::Hand, card("Time Walk"));
        game.cast_without_paying(One, index, Target::None).unwrap();
        game.resolve_stack().unwrap();
        advance_to_main(&mut game, turn + 1);
        assert_eq!(game.active, One);
    }
    assert_eq!(play(&mut game, CROSSROADS), (false, true));
    assert!(history.restore(&mut game, &before));
    assert_eq!(play(&mut game, CROSSROADS), (true, true));
}

fn land_board(lands: &str) -> Player<'static> {
    let mut player = Player::default();
    for name in lands.split(',').filter(|name| !name.is_empty()) {
        let tapped = name.strip_prefix("tapped ");
        player.put_in_play(card(tapped.unwrap_or(name)));
        player.battlefield.last_mut().unwrap().tapped = tapped.is_some();
    }
    player
}

#[test]
fn a_land_sacrifices_eligible_permanents_before_it_can_enter() {
    for row in cards("sacrifice") {
        let [name, eligible, blocked, amount]: [&str; 4] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        for (setup, paid) in [(eligible, true), (blocked, false)] {
            let mut receiver = land_board(setup);
            receiver.put_in_play(card("Lotus Cobra"));
            receiver.hand.push(card(name));
            let mut g = Game::new([receiver, Player::default()]);
            g.phase = Phase::Main1;
            g.play_land(0).unwrap();
            let player = g.player(One);
            let entered = player.battlefield.iter().any(|b| b.card.name == name);
            let graveyard = player.graveyard.iter().any(|c| c.name == name);
            let sacrifices = player.graveyard.iter().filter(|c| c.name != name).count();
            let can_play = g.can_play_land();
            let landfall = g.stack_size();
            assert_eq!(entered, paid, "{name}");
            assert_eq!(graveyard, !paid, "{name}");
            assert_eq!(sacrifices, if paid { amount.parse().unwrap() } else { 0 });
            assert!(!can_play);
            assert_eq!(landfall, usize::from(paid));
            println!(
                "TRACE conditional-land|sacrifice|{name}|{setup}|{entered}|{graveyard}|{sacrifices}|{can_play}|{landfall}"
            );
        }
    }
}

#[test]
fn entry_sacrifice_choices_validate_before_committing_and_work_for_effects() {
    let mut g = Game::new([
        land_board("Plains,tapped Island,Swamp,Forest"),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    let id = g.add_card_to_zone(One, PlayerZone::Hand, card("Lotus Vale"));
    let ids: Vec<_> = g.player(One).battlefield.iter().map(|b| b.id).collect();
    for bad in [[ids[0], ids[0]], [ids[0], ids[1]]] {
        assert!(
            g.with_entry_choices(&[(One, EntryChoice::Sacrifice(&bad))], |g| g.play_land(0))
                .is_err()
        );
        assert_eq!(g.player(One).hand[0].game_id, Some(id));
        assert_eq!(g.player(One).battlefield.len(), 4);
        assert!(g.player(One).graveyard.is_empty());
        assert!(g.can_play_land());
    }
    let selected = [ids[2], ids[3]];
    g.add_card_to_zone(One, PlayerZone::Hand, card("Scorched Ruins"));
    g.add_card_to_zone(One, PlayerZone::Library, card("Plains"));
    g.add_card_to_zone(One, PlayerZone::Hand, card("Growth Spiral"));
    g.cast_without_paying(One, 2, Target::None).unwrap();
    g.with_entry_choices(&[(One, EntryChoice::Sacrifice(&selected))], |g| {
        g.resolve_hand_placement(&[], |_, eligible| {
            assert!(eligible.contains(&1));
            Some(1)
        })
    })
    .unwrap();
    let player = g.player(One);
    assert_eq!(
        player
            .graveyard
            .iter()
            .filter(|c| c.is_land())
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Swamp", "Forest"]
    );
    assert_eq!(
        player.battlefield.last().unwrap().card.name,
        "Scorched Ruins"
    );
    assert!(g.can_play_land());
}

#[test]
fn blood_moon_removes_the_sacrifice_and_sheltered_valley_only_removes_own_namesakes() {
    let mut g = Game::new([land_board(""), land_board("Blood Moon")]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g.add_card_to_zone(One, PlayerZone::Hand, card("Lotus Vale"));
    g.play_land(0).unwrap();
    let land = &g.player(One).battlefield[0];
    let mountain = land.card.has_type("Mountain");
    let graveyard = g.player(One).graveyard.len();
    assert!(mountain);
    assert_eq!(graveyard, 0);
    println!("TRACE conditional-land|moon-sacrifice|{mountain}|{graveyard}");

    let mut g = Game::before_first_upkeep(
        [
            land_board("Sheltered Valley,Sheltered Valley"),
            land_board("Sheltered Valley"),
        ],
        One,
    );
    g.phase = Phase::Main1;
    let id = g.add_card_to_zone(One, PlayerZone::Hand, card("Sheltered Valley"));
    g.play_land(0).unwrap();
    let player = g.player(One);
    let own = player.battlefield.len();
    let removed = player.graveyard.len();
    let opposing = g.player(Two).battlefield.len();
    assert_eq!((own, removed, opposing), (1, 2, 1));
    assert_eq!(player.battlefield[0].card.game_id, Some(id));
    println!("TRACE conditional-land|sheltered-valley|{own}|{removed}|{opposing}");
}

#[test]
fn a_failed_land_play_from_the_graveyard_keeps_the_same_graveyard_visit() {
    let mut game = Game::new([land_board("Crucible of Worlds"), Player::default()]);
    game.phase = Phase::Main1;
    let id = game.add_card_to_zone(One, PlayerZone::Graveyard, card("Lotus Vale"));
    let visit = game.player(One).graveyard[0].graveyard_id.unwrap();
    game.play_graveyard_land(visit).unwrap();
    let card = &game.player(One).graveyard[0];
    assert_eq!(card.game_id, Some(id));
    assert_eq!(card.graveyard_id, Some(visit));
    assert_eq!(game.player(One).battlefield.len(), 1);
    assert!(!game.can_play_land());
}

#[test]
fn a_later_land_cannot_consume_an_invalid_choice_for_an_earlier_land() {
    let mut game = Game::new([land_board("Plains,Mountain,Exploration"), Player::default()]);
    game.phase = Phase::Main1;
    game.add_card_to_zone(One, PlayerZone::Hand, card("Kjeldoran Outpost"));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Balduvian Trading Post"));
    let mountain = game.player(One).battlefield[1].id;
    let result = game.with_entry_choices(&[(One, EntryChoice::Sacrifice(&[mountain]))], |g| {
        g.play_land(0)?;
        g.play_land(0)
    });
    assert_eq!(result, Err("unused entry choice"));
    assert_eq!(game.player(One).hand.len(), 2);
    assert_eq!(game.player(One).remaining_land_plays(), 2);
    assert!(game.player(One).graveyard.is_empty());
}

#[test]
fn sheltered_valley_checks_the_land_limit_again_as_the_upkeep_ability_resolves() {
    for (setup, add_land, gain) in [
        ("Sheltered Valley,Plains,Island", false, true),
        ("Sheltered Valley,Plains,Island", true, false),
        ("Sheltered Valley,Plains,Island,Forest", false, false),
    ] {
        let mut game = Game::new([land_board(setup), Player::default()]);
        let pending = game.stack_size();
        assert_eq!(pending, usize::from(!setup.ends_with("Forest")));
        if add_land {
            game.add_card_to_zone(One, PlayerZone::Battlefield, card("Forest"));
        }
        game.resolve_stack().unwrap();
        let life = game.player(One).life;
        assert_eq!(life, 20 + i32::from(gain));
        println!("TRACE conditional-land|sheltered-upkeep|{setup}|{add_land}|{pending}|{life}");
    }
}

#[test]
fn trading_post_can_damage_an_attacker_through_the_defenders_ai() {
    let mut game = Game::new([
        land_board("Raging Goblin,Grizzly Bears"),
        land_board("Balduvian Trading Post,Forest"),
    ]);
    game.phase = Phase::Combat;
    let post = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    let attacker = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    let other = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[1].id,
    };
    let activation = |victim: PermanentRef| Play {
        source: post,
        ability: 0,
        targets: Targets::One(victim),
    };
    assert!(game.activate_board_ability(activation(attacker)).is_err());
    game.declare_attackers(&[0], |_| false).unwrap();
    game.declare_blocks_with_priority(&[Attack {
        attacker: 0,
        blockers: Vec::new(),
    }])
    .unwrap();
    let other_legal = game
        .clone()
        .activate_board_ability(activation(other))
        .is_ok();
    assert!(!other_legal);
    let choice = choose_priority_play(&mut game, Two, AiPolicy::default());
    assert_eq!(
        choice,
        Some(PriorityPlay::BoardAbility(activation(attacker)))
    );
    game.play_priority_action(Two, choice.unwrap()).unwrap();
    let mut withdrawn = game.clone();
    withdrawn.remove_combatant(attacker);
    withdrawn.resolve_top().unwrap();
    assert!(withdrawn.player(One).graveyard.is_empty());
    game.resolve_top().unwrap();
    let died = game
        .player(One)
        .graveyard
        .iter()
        .any(|c| c.name == "Raging Goblin");
    let post_tapped = game.player(Two).battlefield[0].tapped;
    assert!(died && post_tapped && game.player(Two).battlefield[1].tapped);
    println!("TRACE conditional-land|trading-post-damage|{other_legal}|{died}|{post_tapped}");
}
