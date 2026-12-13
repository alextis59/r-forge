use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, Destination, Game, Phase, Player, Seat, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

use Seat::{Four, One, Three, Two};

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
    for name in board {
        player.put_in_play(card(name));
        player.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    player.library = vec![card("Forest"); 8];
    player
}

fn game(own: &[&str], other: &[&str]) -> Game<'static> {
    let mut game = Game::before_first_upkeep([player(own), player(other)], One);
    game.phase = Phase::Main1;
    game
}

fn queue(game: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let index = game.player(seat).hand.len();
    game.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    game.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap_or_else(|error| panic!("{name} cast by {seat:?}: {error}"));
}

fn cast(game: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    queue(game, seat, name, target);
    game.resolve_stack().unwrap();
}

fn body<'g, 'a>(game: &'g Game<'a>, seat: Seat, name: &str) -> &'g forge_native::game::InPlay<'a> {
    game.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
}

const INDORAPTOR: &str = "Indoraptor, the Perfect Hybrid";

fn creature(game: &Game, controller: Seat, name: &str) -> Target {
    Target::Creature {
        controller,
        id: body(game, controller, name).id,
    }
}

#[test]
fn retaliation_can_target_players_battles_and_warded_creatures_after_lethal_damage() {
    let reckoner = "Boros Reckoner";
    let invasion = "Invasion of Zendikar";
    let warded = "Waterfall Aerialist";
    for (mode, expected_triggers, expected_life, expected_defense) in [
        ("opponent", 1, 17, 0),
        ("battle", 1, 20, 1),
        ("ward", 2, 20, 0),
    ] {
        let owned = if mode == "battle" {
            vec![reckoner, invasion]
        } else {
            vec![reckoner]
        };
        let mut opposing = vec!["Mountain"];
        if mode == "ward" {
            opposing.push(warded);
        }
        let mut board = game(&owned, &opposing);
        let source = creature(&board, One, reckoner);
        let target = match mode {
            "battle" => creature(&board, One, invasion),
            "ward" => creature(&board, Two, warded),
            _ => Target::Player(Two),
        };
        let burn = if mode == "battle" {
            "Shock"
        } else {
            "Lightning Bolt"
        };
        queue(&mut board, Two, burn, source);
        board.resolve_top().unwrap();
        board.choose_triggered_damage_target(target).unwrap();
        let triggers = board.stack_size();
        board.resolve_stack().unwrap();
        let life = board.player(Two).life;
        let defense = if mode == "battle" {
            body(&board, One, invasion).defense_counters
        } else {
            0
        };
        let warded_alive = mode == "ward"
            && board
                .player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == warded);
        let source_alive = board
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == reckoner);
        assert_eq!(
            (triggers, life, defense, warded_alive, source_alive),
            (
                expected_triggers,
                expected_life,
                expected_defense,
                mode == "ward",
                mode == "battle"
            )
        );
        println!(
            "TRACE bloodthirst|retaliation|{mode}|{triggers}|{life}|{defense}|{warded_alive}|{source_alive}"
        );
    }
}

#[test]
fn needletooth_retaliation_checks_for_a_legal_opposing_creature_at_announcement_and_resolution() {
    let raptor = "Needletooth Raptor";
    let bear = "Grizzly Bears";
    for (mode, expected_triggers, expected_hand) in [
        ("no-target", 0, false),
        ("damage", 1, false),
        ("bounce", 1, true),
    ] {
        let opposing = if mode == "no-target" {
            vec!["Mountain"]
        } else {
            vec!["Mountain", "Island", bear]
        };
        let mut board = game(&[raptor], &opposing);
        let source = creature(&board, One, raptor);
        queue(&mut board, Two, "Shock", source);
        board.resolve_top().unwrap();
        let triggers = board.stack_size();
        assert_eq!(triggers, expected_triggers, "{mode}");
        if triggers != 0 {
            assert!(
                board
                    .choose_triggered_damage_target(Target::Player(Two))
                    .is_err()
            );
            let target = creature(&board, Two, bear);
            board.choose_triggered_damage_target(target).unwrap();
            if mode == "bounce" {
                cast(&mut board, Two, "Unsummon", target);
            }
        }
        board.resolve_stack().unwrap();
        let hand = board.player(Two).hand.iter().any(|c| c.name == bear);
        let graveyard = board.player(Two).graveyard.iter().any(|c| c.name == bear);
        assert_eq!(
            (hand, graveyard),
            (expected_hand, mode == "damage"),
            "{mode}"
        );
        println!("TRACE bloodthirst|needletooth|{mode}|{triggers}|{hand}|{graveyard}");
    }
}

#[test]
fn nemesis_stops_life_gain_only_for_a_player_that_received_damage() {
    let nemesis = "Screaming Nemesis";
    for (mode, expected_life) in [
        ("player", 18),
        ("prevented", 23),
        ("creature", 23),
        ("redirected", 23),
        ("frozen-life", 20),
    ] {
        let owned = if mode == "prevented" {
            vec![nemesis, "Samite Healer", "Samite Healer"]
        } else {
            vec![nemesis]
        };
        let mut opposing = vec!["Mountain", "Plains", "Plains", "Grizzly Bears"];
        if mode == "redirected" {
            opposing.push("Palisade Giant");
        }
        if mode == "frozen-life" {
            opposing.push("Platinum Emperion");
        }
        let mut board = game(&owned, &opposing);
        if mode == "prevented" {
            for index in 1..=2 {
                let healer = board.player(One).battlefield[index].id;
                board
                    .activate_prevention(One, healer, Target::Player(Two))
                    .unwrap();
                board.resolve_top().unwrap();
            }
        }
        let source = creature(&board, One, nemesis);
        queue(&mut board, Two, "Shock", source);
        board.resolve_top().unwrap();
        assert!(board.choose_triggered_damage_target(source).is_err());
        let target = if mode == "creature" {
            creature(&board, Two, "Grizzly Bears")
        } else {
            Target::Player(Two)
        };
        board.choose_triggered_damage_target(target).unwrap();
        board.resolve_stack().unwrap();
        let life_after_hit = board.player(Two).life;
        let redirected_damage = if mode == "redirected" {
            body(&board, Two, "Palisade Giant").marked_damage()
        } else {
            0
        };
        assert_eq!(redirected_damage, if mode == "redirected" { 2 } else { 0 });
        if mode == "frozen-life" {
            let id = body(&board, Two, "Platinum Emperion").id;
            board
                .move_from_battlefield(Two, id, Destination::Graveyard)
                .unwrap();
        }
        let id = body(&board, One, nemesis).id;
        board
            .move_from_battlefield(One, id, Destination::Graveyard)
            .unwrap();
        board.phase = Phase::End;
        board.advance().unwrap();
        board.phase = Phase::Main1;
        cast(&mut board, Two, "Revitalize", Target::None);
        let life = board.player(Two).life;
        assert_eq!(life, expected_life, "{mode}");
        let effects = board
            .player(One)
            .command_zone
            .iter()
            .filter(|effect| effect.game_name().starts_with(nemesis))
            .count();
        assert_eq!(effects, 1);
        println!(
            "TRACE bloodthirst|nemesis|{mode}|{life_after_hit}|{life}|{redirected_damage}|{effects}"
        );
    }
}

#[test]
fn damage_received_can_draw_place_counters_and_create_tokens() {
    let names = ["Snapping Sailback", "Ripjaw Raptor", "Bellowing Aegisaur"];
    let mut board = game(&names, &["Mountain"; 4]);
    for (name, times) in [(names[0], 2), (names[1], 1), (names[2], 1)] {
        for _ in 0..times {
            let target = creature(&board, One, name);
            cast(&mut board, Two, "Shock", target);
        }
        if name == names[0] {
            assert_eq!(body(&board, One, name).plus_one_counters, 2);
        }
    }
    let hand = board.player(One).hand.len();
    let [sailback, raptor, aegisaur] = names.map(|name| body(&board, One, name).plus_one_counters);
    assert_eq!((hand, sailback, raptor, aegisaur), (1, 3, 1, 0));
    println!("TRACE bloodthirst|enrage-effects|2|{hand}|{sailback}|{raptor}|{aegisaur}");

    let mut board = game(&["Hornet Nest"], &["Mountain"]);
    let nest = creature(&board, One, "Hornet Nest");
    cast(&mut board, Two, "Lightning Bolt", nest);
    let tokens = board
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .count();
    let nest_alive = board
        .player(One)
        .battlefield
        .iter()
        .any(|b| b.card.name == "Hornet Nest");
    assert_eq!((tokens, nest_alive), (3, false));
    println!("TRACE bloodthirst|enrage-tokens|{tokens}|{nest_alive}");
}

#[test]
fn an_optional_damage_trigger_can_be_declined_after_lethal_damage() {
    for create in [false, true] {
        let mut board = game(&["Saber Ants"], &["Mountain"]);
        let ants = creature(&board, One, "Saber Ants");
        queue(&mut board, Two, "Lightning Bolt", ants);
        board.resolve_top().unwrap();
        board.resolve_optional_damage_trigger(create).unwrap();
        let tokens = board
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count();
        assert_eq!(tokens, if create { 3 } else { 0 });
    }
}

#[test]
fn indoraptor_enrages_after_damage_and_allows_the_opponent_to_sacrifice() {
    for (mode, expected_life, expected_triggers) in [
        ("lethal", 17, 1),
        ("pay", 2, 1),
        ("decline", 17, 1),
        ("grown", 10, 1),
        ("prevented", 20, 0),
        ("tokens-only", 17, 1),
    ] {
        let owned = match mode {
            "grown" => vec!["Mountain", "Mountain", "Swamp", "Forest", "Forest"],
            "prevented" => vec![INDORAPTOR, "Samite Healer", "Samite Healer"],
            _ => vec![INDORAPTOR],
        };
        let mut opposing = vec!["Mountain"];
        let fodder = match mode {
            "pay" => Some("Llanowar Elves"),
            "decline" => Some("Grizzly Bears"),
            _ => None,
        };
        opposing.extend(fodder);
        if mode == "tokens-only" {
            opposing.extend(["Plains", "Plains", "Mountain"]);
        }
        let mut game = game(&owned, &opposing);
        if mode == "pay" {
            game.set_life_total(Two, 2);
        }
        if mode == "tokens-only" {
            cast(&mut game, Two, "Raise the Alarm", Target::None);
        }
        let before = if mode == "grown" {
            cast(&mut game, One, "Shock", Target::Player(Two));
            cast(&mut game, One, INDORAPTOR, Target::None);
            2
        } else {
            0
        };
        assert_eq!(body(&game, One, INDORAPTOR).plus_one_counters, before);
        let target = creature(&game, One, INDORAPTOR);
        if mode == "prevented" {
            for index in 1..=2 {
                let healer = game.player(One).battlefield[index].id;
                game.activate_prevention(One, healer, target).unwrap();
                game.resolve_top().unwrap();
            }
        }
        let burn = if matches!(mode, "grown" | "prevented") {
            "Shock"
        } else {
            "Lightning Bolt"
        };
        queue(&mut game, Two, burn, target);
        game.resolve_top().unwrap();
        let triggers = game.stack_size();
        assert_eq!(triggers, expected_triggers, "{mode}");
        if mode == "grown" {
            cast(&mut game, One, "Giant Growth", target);
        } else {
            game.resolve_stack().unwrap();
        }
        let life = game.player(Two).life;
        let source_alive = game
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == INDORAPTOR);
        let other_permanent_alive = fodder.is_some_and(|name| {
            game.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == name)
        });
        let tokens = game
            .player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count();
        assert_eq!(tokens, if mode == "tokens-only" { 2 } else { 0 });
        assert_eq!(life, expected_life, "{mode}");
        assert_eq!(
            source_alive,
            matches!(mode, "grown" | "prevented"),
            "{mode}"
        );
        assert_eq!(other_permanent_alive, mode == "decline", "{mode}");
        println!(
            "TRACE bloodthirst|indoraptor|{mode}|{before}|{triggers}|{life}|{source_alive}|{other_permanent_alive}|{tokens}"
        );
    }
}

#[test]
fn multiple_combat_sources_trigger_enrage_once() {
    let mut game = game(&[INDORAPTOR], &["Llanowar Elves", "Silvercoat Lion"]);
    game.advance().unwrap();
    game.declare_attackers(&[0], |_| true).unwrap();
    game.declare_blocks_with_priority(&[Attack {
        attacker: 0,
        blockers: vec![0, 1],
    }])
    .unwrap();
    game.advance_combat_damage().unwrap();
    let triggers = game.stack_size();
    game.resolve_damage_sacrifice_with(|_, _| None).unwrap();
    let life = game.player(Two).life;
    let still_alive = game
        .player(One)
        .battlefield
        .iter()
        .any(|body| body.card.name == INDORAPTOR);
    assert_eq!((triggers, life, still_alive), (1, 17, false));
    println!("TRACE bloodthirst|indoraptor-combat|{triggers}|{life}|{still_alive}");
}

#[test]
fn enrage_chooses_one_opponent_and_checks_sacrifice_eligibility_at_resolution() {
    let mut sampled = [false; 2];
    for seed in 0..12 {
        let mut fake_token = card("Grizzly Bears");
        fake_token.is_token = true;
        let mut opponent = player(&["Grizzly Bears", "Mountain"]);
        opponent.put_in_play(fake_token);
        let mut game = Game::before_table_play(
            vec![
                player(&[INDORAPTOR, "Mountain"]),
                player(&[]),
                opponent.clone(),
                opponent,
            ],
            One,
            &[Some(0), Some(0), Some(1), Some(2)],
        )
        .unwrap();
        game.phase = Phase::Main1;
        game.set_random_seed(seed);
        let target = creature(&game, One, INDORAPTOR);
        queue(&mut game, One, "Lightning Bolt", target);
        game.resolve_top().unwrap();
        let token = game.player(Three).battlefield[2].id;
        let expected = game.player(Three).battlefield[0].id;
        assert!(
            game.resolve_damage_sacrifice_with(|_, _| Some(token))
                .is_err()
        );
        assert_eq!(game.stack_size(), 1);
        let mut chosen = None;
        game.resolve_damage_sacrifice_with(|seat, candidates| {
            assert!(matches!(seat, Three | Four));
            assert_eq!(candidates, [expected]);
            chosen = Some(seat);
            Some(expected)
        })
        .unwrap();
        let chosen = chosen.unwrap();
        sampled[if chosen == Three { 0 } else { 1 }] = true;
        assert_eq!(game.player(chosen).life, 20);
        assert!(
            game.player(chosen)
                .graveyard
                .iter()
                .any(|c| c.name == "Grizzly Bears")
        );
        assert!(
            game.player(chosen)
                .battlefield
                .iter()
                .any(|b| b.card.is_token)
        );
    }
    assert_eq!(sampled, [true; 2]);
}

#[test]
fn fixed_bloodthirst_distinguishes_damage_from_loss_of_life() {
    for (mode, count) in [("none", 0), ("damage", 2), ("life-loss", 0)] {
        let mut game = game(&["Mountain", "Mountain", "Mountain", "Swamp", "Swamp"], &[]);
        match mode {
            "damage" => cast(&mut game, One, "Shock", Target::Player(Two)),
            "life-loss" => cast(&mut game, One, "Sign in Blood", Target::Player(Two)),
            _ => {}
        }
        cast(&mut game, One, "Stormblood Berserker", Target::None);
        let counters = body(&game, One, "Stormblood Berserker").plus_one_counters;
        assert_eq!(counters, count);
        println!(
            "TRACE bloodthirst|fixed|{mode}|{counters}|{}",
            game.player(Two).life
        );
    }
}

#[test]
fn bloodthirst_x_sums_damage_after_prevention_including_infect() {
    let name = "Petrified Wood-Kin";
    for (mode, expected) in [
        ("two-hits", 5),
        ("prevented-one", 2),
        ("prevented-all", 0),
        ("infect", 1),
        ("self", 0),
        ("previous-turn", 0),
        ("scales", 4),
        ("solemnity", 0),
    ] {
        let mut owned = vec!["Mountain", "Mountain", "Swamp", "Plague Stinger", "Swamp"];
        owned.extend(["Forest"; 7]);
        if mode == "scales" {
            owned.push("Hardened Scales");
        }
        let mut other = vec!["Samite Healer", "Samite Healer", "Plains"];
        if mode == "solemnity" {
            other.push("Solemnity");
        }
        let mut game = game(&owned, &other);
        match mode {
            "infect" => {
                game.phase = Phase::Combat;
                game.combat(&[(3, None)]).unwrap();
                game.phase = Phase::Main2;
            }
            "self" => cast(&mut game, One, "Lightning Bolt", Target::Player(One)),
            _ => {
                if mode.starts_with("prevented") {
                    for index in 0..if mode == "prevented-all" { 2 } else { 1 } {
                        let healer = game.player(Two).battlefield[index].id;
                        game.activate_prevention(Two, healer, Target::Player(Two))
                            .unwrap();
                        game.resolve_stack().unwrap();
                    }
                }
                let burn = if mode == "prevented-all" {
                    "Shock"
                } else {
                    "Lightning Bolt"
                };
                cast(&mut game, One, burn, Target::Player(Two));
                if mode == "two-hits" {
                    cast(&mut game, One, "Shock", Target::Player(Two));
                    cast(&mut game, One, "Sign in Blood", Target::Player(Two));
                }
                if mode == "previous-turn" {
                    for seat in [Two, One] {
                        game.phase = Phase::End;
                        game.advance().unwrap();
                        assert_eq!(game.active, seat);
                    }
                    game.phase = Phase::Main1;
                }
            }
        }
        cast(&mut game, One, name, Target::None);
        let counters = body(&game, One, name).plus_one_counters;
        assert_eq!(counters, expected, "{mode}");
        println!(
            "TRACE bloodthirst|variable|{mode}|{counters}|{}|{}|{}",
            game.player(One).life,
            game.player(Two).life,
            game.player(Two).poison
        );
    }
}

#[test]
fn bloodlord_grants_an_additional_instance_to_the_cast_spell() {
    let lord = "Bloodlord of Vaasgoth";
    let vampire = "Vampire Outcasts";
    let mut lands = vec![lord, "Mountain"];
    lands.extend(["Swamp"; 8]);
    let mut game = game(&lands, &[]);
    cast(&mut game, One, "Shock", Target::Player(Two));
    cast(&mut game, One, vampire, Target::None);
    let entered = body(&game, One, vampire);
    let first = entered.plus_one_counters;
    let vampire_id = entered.id;
    assert_eq!(first, 5);
    let lord_id = body(&game, One, lord).id;
    game.move_from_battlefield(One, lord_id, Destination::Graveyard)
        .unwrap();
    game.move_from_battlefield(One, vampire_id, Destination::Hand)
        .unwrap();
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let again = body(&game, One, vampire).plus_one_counters;
    assert_eq!(again, 2);
    println!("TRACE bloodthirst|bloodlord|{first}|{again}");
}

#[test]
fn petrified_wood_kin_cannot_be_targeted_by_an_instant() {
    let name = "Petrified Wood-Kin";
    let mut game = game(&["Forest"; 7], &["Mountain"]);
    cast(&mut game, One, name, Target::None);
    let target = PermanentRef {
        controller: One,
        id: body(&game, One, name).id,
    };
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Lightning Bolt"));
    let legal = game
        .cast_with_priority(Two, CastFrom::Hand(0), target.target(), 0)
        .is_ok();
    assert!(!legal);
    println!("TRACE bloodthirst|instant-protection|{legal}");
}

#[test]
fn bloodthirst_counters_contribute_to_gristlebacks_sacrifice() {
    let mut game = game(&["Mountain", "Forest", "Forest", "Forest"], &[]);
    cast(&mut game, One, "Shock", Target::Player(Two));
    cast(&mut game, One, "Gristleback", Target::None);
    let gristleback = body(&game, One, "Gristleback");
    let counters = gristleback.plus_one_counters;
    let source = PermanentRef {
        controller: One,
        id: gristleback.id,
    };
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.resolve_stack().unwrap();
    let life = game.player(One).life;
    assert_eq!((counters, life), (1, 23));
    println!("TRACE bloodthirst|gristleback|{counters}|{life}");
}

#[test]
fn bloodthirst_counts_opponents_on_a_shared_turn_and_excludes_allies() {
    let name = "Petrified Wood-Kin";
    let players = [
        player(&["Forest"; 7]),
        player(&[]),
        player(&[]),
        player(&["Mountain", "Mountain"]),
    ];
    let mut game = Game::before_two_headed_giant(players, One, [0, 0, 1, 1]).unwrap();
    game.phase = Phase::Main1;
    cast(&mut game, Four, "Lightning Bolt", Target::Player(Two));
    cast(&mut game, Four, "Shock", Target::Player(Three));
    cast(&mut game, One, name, Target::None);
    let counters = body(&game, One, name).plus_one_counters;
    assert_eq!(counters, 2);
    println!("TRACE bloodthirst|teams|{counters}");
}

#[test]
fn skarrgan_firebird_can_return_after_opponent_damage_while_off_turn() {
    let name = "Skarrgan Firebird";
    for mode in ["no-damage", "life-loss", "damage", "exiled"] {
        let mut game = game(&["Mountain", "Swamp", "Swamp"], &["Mountain"; 3]);
        game.add_card_to_zone(Two, PlayerZone::Graveyard, card(name));
        let id = game.player(Two).graveyard[0].graveyard_id.unwrap();
        match mode {
            "damage" | "exiled" => cast(&mut game, One, "Lightning Bolt", Target::Player(One)),
            "life-loss" => cast(&mut game, One, "Sign in Blood", Target::Player(One)),
            _ => {}
        }
        assert_eq!(game.active, One);
        let available = game.activate_graveyard_ability(Two, id).is_ok();
        assert_eq!(available, matches!(mode, "damage" | "exiled"));
        assert!(game.player(Two).hand.is_empty());
        if mode == "exiled" {
            game.exile_from_graveyard(Two, 0).unwrap();
        }
        game.resolve_stack().unwrap();
        let in_hand = game.player(Two).hand.iter().any(|c| c.name == name);
        let in_exile = game.player(Two).exile.iter().any(|c| c.name == name);
        assert_eq!((in_hand, in_exile), (mode == "damage", mode == "exiled"));
        println!("TRACE bloodthirst|firebird|{mode}|{available}|{in_hand}|{in_exile}");
    }
}

fn can_declare_single_block(game: &Game, index: usize) -> bool {
    game.clone()
        .declare_blocks_with_priority(&[Attack {
            attacker: 0,
            blockers: vec![index],
        }])
        .is_ok()
}

#[test]
fn skulk_like_restriction_reads_current_power_and_allows_equal_power() {
    for (name, small, equal, large, pump) in [
        (
            "Skarrgan Pit-Skulk",
            "Ornithopter",
            "Llanowar Elves",
            "Grizzly Bears",
            true,
        ),
        (
            "Battering Wurm",
            "Hill Giant",
            "Rumbling Baloth",
            "Craw Wurm",
            false,
        ),
    ] {
        let mut game = game(&[name, "Forest"], &[small, equal, large]);
        game.advance().unwrap();
        let predicted = forge_native::duel::choose_block_groups(&game, One, &[0]).unwrap();
        assert!(predicted.iter().all(|attack| !attack.blockers.contains(&0)));
        game.declare_attackers(&[0], |_| true).unwrap();
        let [smaller, same, bigger] = [0, 1, 2].map(|index| can_declare_single_block(&game, index));
        assert_eq!([smaller, same, bigger], [false, true, true]);
        println!("TRACE bloodthirst|power-blockers|{name}|{smaller}|{same}|{bigger}");
        if pump {
            let attacker = PermanentRef {
                controller: One,
                id: body(&game, One, name).id,
            };
            cast(&mut game, One, "Giant Growth", attacker.target());
            let [smaller, same, bigger] =
                [0, 1, 2].map(|index| can_declare_single_block(&game, index));
            assert_eq!([smaller, same, bigger], [false, false, false]);
            println!("TRACE bloodthirst|power-blockers-pumped|{smaller}|{same}|{bigger}");
        }
    }
}

#[test]
fn burning_tree_bloodscale_applies_requirements_and_prohibitions_to_the_same_blocker() {
    let mut game = game(
        &[
            "Burning-Tree Bloodscale",
            "Mountain",
            "Forest",
            "Plains",
            "Plains",
            "Plains",
            "Plains",
        ],
        &["Grizzly Bears"],
    );
    game.advance().unwrap();
    game.declare_attackers(&[0], |_| true).unwrap();
    let source = PermanentRef {
        controller: One,
        id: body(&game, One, "Burning-Tree Bloodscale").id,
    };
    let blocker = PermanentRef {
        controller: Two,
        id: body(&game, Two, "Grizzly Bears").id,
    };
    game.activate_board_ability(Play {
        source,
        ability: 1,
        targets: Targets::One(blocker),
    })
    .unwrap();
    game.resolve_stack().unwrap();
    let no_blocks = [Attack {
        attacker: 0,
        blockers: vec![],
    }];
    let required = game
        .clone()
        .declare_blocks_with_priority(&no_blocks)
        .is_err();
    let legal_when_required = can_declare_single_block(&game, 0);
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::One(blocker),
    })
    .unwrap();
    game.resolve_stack().unwrap();
    let legal_afterward = can_declare_single_block(&game, 0);
    let may_decline = game.declare_blocks_with_priority(&no_blocks).is_ok();
    assert_eq!(
        [required, legal_when_required, legal_afterward, may_decline],
        [true, true, false, true]
    );
    println!(
        "TRACE bloodthirst|bloodscale|{required}|{legal_when_required}|{legal_afterward}|{may_decline}"
    );
}

#[test]
fn rabble_rouser_uses_its_power_on_resolution_or_its_last_known_power() {
    for (mode, expected) in [("present", 6), ("departed", 6), ("negative", 2)] {
        let name = "Rabble-Rouser";
        let mut game = game(
            &[
                "Grizzly Bears",
                name,
                "Silvercoat Lion",
                "Mountain",
                "Forest",
            ],
            &[],
        );
        game.advance().unwrap();
        game.declare_attackers(&[0], |_| true).unwrap();
        let source = PermanentRef {
            controller: One,
            id: body(&game, One, name).id,
        };
        if mode == "departed" {
            cast(&mut game, One, "Giant Growth", source.target());
        }
        game.activate_board_ability(Play {
            source,
            ability: 0,
            targets: Targets::All,
        })
        .unwrap();
        if mode == "departed" {
            game.move_from_battlefield(One, source.id, Destination::Hand)
                .unwrap();
        } else {
            let spell = if mode == "negative" {
                "Shrink"
            } else {
                "Giant Growth"
            };
            cast(&mut game, One, spell, source.target());
        }
        game.resolve_stack().unwrap();
        let attacker = body(&game, One, "Grizzly Bears")
            .power_toughness()
            .unwrap()
            .0;
        let nonattacker = body(&game, One, "Silvercoat Lion")
            .power_toughness()
            .unwrap()
            .0;
        assert_eq!((attacker, nonattacker), (expected, 2));
        println!("TRACE bloodthirst|rabble-rouser|{mode}|{attacker}|{nonattacker}");
    }
}
