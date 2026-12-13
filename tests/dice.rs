use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, LibraryChoice, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(board: &[&str]) -> Game<'static> {
    let mut player = Player::default();
    player.library = (0..10).map(|_| card("Island")).collect();
    for name in board {
        player.put_in_play(card(name));
    }
    Game::new([player, Player::default()])
}

fn cast(game: &mut Game<'static>, card: Card<'static>) {
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card);
    game.cast_without_paying(One, index, Target::None).unwrap();
    game.resolve_top().unwrap();
}

fn dice_spell(rule: &'static str) -> Card<'static> {
    parse_card(rule).unwrap()
}

fn tokens(game: &Game, kind: &str) -> usize {
    game.player(One)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token && body.card.has_type(kind))
        .count()
}

fn activate_roll(game: &mut Game<'_>, source: PermanentRef) {
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
}

fn treasure_tokens(game: &mut Game<'static>, n: u16) -> Vec<u64> {
    let fixture = dice_spell(
        "Name:Treasure Fixture\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ c_a_treasure_sac\n",
    );
    for _ in 0..n {
        cast(game, fixture.clone());
    }
    game.player(One)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token && body.card.has_type("Treasure"))
        .map(|body| body.id)
        .collect()
}

#[test]
fn d20_branches_resolve_before_once_per_action_triggers() {
    for (seed, face, scry, draws) in [(1, 6, 0, 2), (0, 16, 1, 2), (17, 20, 1, 3)] {
        let mut game = game(&["Feywild Trickster"]);
        game.phase = Phase::Main1;
        game.set_random_seed(seed);
        cast(&mut game, card("Contact Other Plane"));
        let player = game.player(One);
        assert_eq!(player.dice_results, [face]);
        assert_eq!(player.scry_this_turn, scry);
        assert_eq!(player.hand.len(), draws);
        assert_eq!(game.stack_size(), 1);
        assert_eq!(tokens(&game, "Dragon"), 0);
        game.resolve_stack().unwrap();
        assert_eq!(tokens(&game, "Dragon"), 1);
        println!("TRACE dice|contact-{face}|{scry}|{draws}|1");
    }
}

#[test]
fn a_multi_die_roll_counts_distinct_results_and_queues_each_kind_of_trigger() {
    let mut game = game(&[
        "Resolute Veggiesaur",
        "Chittering Doom",
        "Feywild Trickster",
    ]);
    game.phase = Phase::Main1;
    game.set_random_seed(15);
    cast(&mut game, card("Circuits Act"));
    assert_eq!(game.player(One).dice_results, [5, 6, 6]);
    assert_eq!(tokens(&game, "Clown"), 2);
    assert_eq!(game.stack_size(), 5);
    game.resolve_stack().unwrap();
    assert_eq!(tokens(&game, "Squirrel"), 3);
    assert_eq!(tokens(&game, "Dragon"), 1);
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 1);
    println!("TRACE dice|several|2|3|1|1");
}

#[test]
fn a_paid_board_activation_uses_all_replacements_and_ignores_low_results() {
    let mut game = game(&[
        "Steel Squirrel",
        "Atomwheel Acrobats",
        "Resolute Veggiesaur",
        "Pixie Guide",
        "Wyll, Blade of Frontiers",
        "Island",
        "Island",
        "Island",
        "Island",
        "Island",
        "Island",
    ]);
    game.phase = Phase::Main1;
    game.set_random_seed(1);
    let id = game.player(One).battlefield[0].id;
    game.activate_board_ability(Play {
        source: PermanentRef {
            controller: One,
            id,
        },
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    assert!(
        game.player(One).battlefield[5..]
            .iter()
            .all(|body| body.tapped)
    );
    assert!(game.player(One).dice_results.is_empty());
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).dice_results, [6]);
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    let board = &game.player(One).battlefield;
    assert_eq!(board[0].power_toughness(), Some((7, 7)));
    assert_eq!(board[1].plus_one_counters, 0);
    assert_eq!(board[2].plus_one_counters, 0);
    assert_eq!(board[4].plus_one_counters, 1);
    println!("TRACE dice|advantage|6|7|0|1");
}

#[test]
fn third_die_ignores_discarded_results_and_resets_each_turn() {
    let mut game = game(&["Pixie Guide", "Resolute Veggiesaur"]);
    let single = dice_spell("Name:Test Roll\nManaCost:0\nTypes:Instant\nA:SP$ RollDice\n");
    game.phase = Phase::Main1;
    game.set_random_seed(1);
    for kept in 1..=3 {
        cast(&mut game, single.clone());
        assert_eq!(game.player(One).dice_results.len(), kept);
        assert_eq!(game.stack_size(), usize::from(kept == 3));
        game.resolve_stack().unwrap();
    }
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 1);
    game.phase = Phase::End;
    game.advance().unwrap();
    assert!(game.player(One).dice_results.is_empty());
    println!("DIVERGENCE dice|third-kept|1");
}

#[test]
fn only_a_natural_twenty_returns_the_same_graveyard_visit() {
    let mut game = game(&["Grizzly Bears"]);
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Critical Hit"));
    game.phase = Phase::Main1;
    game.set_random_seed(4);
    let modified = dice_spell(
        "Name:Modified Roll\nManaCost:0\nTypes:Instant\nA:SP$ RollDice | Sides$ 20 | Modifier$ 1\n",
    );
    cast(&mut game, modified);
    assert_eq!(game.player(One).dice_results, [20]);
    assert_eq!(game.stack_size(), 0);
    game.set_random_seed(17);
    let natural =
        dice_spell("Name:Natural Roll\nManaCost:0\nTypes:Instant\nA:SP$ RollDice | Sides$ 20\n");
    cast(&mut game, natural);
    assert_eq!(game.stack_size(), 1);
    let mut gone = game.clone();
    gone.move_from_graveyard(One, 0, Destination::Exile)
        .unwrap();
    gone.resolve_stack().unwrap();
    assert!(gone.player(One).hand.is_empty());
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Critical Hit");
    println!("TRACE dice|natural-twenty|0|1");
    let target = Target::Creature {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    game.cast_without_paying(One, 0, target).unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).battlefield[0].keywords().double_strike);
}

#[test]
fn paid_x_dice_feed_both_odd_and_even_follow_ups() {
    let mut game = game(&["Island", "Island", "Island"]);
    game.phase = Phase::Main1;
    game.set_random_seed(1);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Clown Car"));
    game.cast_from_x(CastFrom::Hand(0), Target::None, 3)
        .unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).dice_results.is_empty());
    game.resolve_top().unwrap();
    let player = game.player(One);
    assert_eq!(player.dice_results, [1, 2, 6]);
    assert_eq!(player.battlefield[3].plus_one_counters, 2);
    assert_eq!(tokens(&game, "Clown"), 1);
    println!("TRACE dice|car|1|2");
}

#[test]
fn the_upkeep_d4_scries_and_the_highest_natural_face_triggers_a_draw() {
    let mut game = game(&["Netherese Puzzle-Ward"]);
    game.set_random_seed(0);
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).dice_results, [4]);
    assert_eq!(game.player(One).scry_this_turn, 1);
    assert!(game.player(One).hand.is_empty());
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand.len(), 1);
    println!("TRACE dice|ward|4|1|1");
}

#[test]
fn dee_kay_uses_the_result_of_a_non_attraction_die() {
    let mut game = game(&["Dee Kay, Finder of the Lost", "Sol Ring"]);
    game.phase = Phase::Main1;
    let roll =
        dice_spell("Name:Test Roll\nManaCost:0\nTypes:Instant\nA:SP$ RollDice | Sides$ 20\n");

    let life = game.player(One).life;
    let opposing_life = game.player(Two).life;
    game.set_random_seed(15);
    cast(&mut game, roll.clone());
    assert_eq!(game.player(One).dice_results, [2]);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, life + 1);
    assert_eq!(game.player(Two).life, opposing_life - 1);
    println!(
        "TRACE dice|dee-kay-drain|{}|{}",
        game.player(One).life - life,
        opposing_life - game.player(Two).life
    );

    let target = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[1].id,
    };
    for (index, accept) in [false, true].into_iter().enumerate() {
        game.set_random_seed(12);
        cast(&mut game, roll.clone());
        assert_eq!(game.player(One).dice_results.last(), Some(&4));
        game.choose_triggered_tap_targets(&[target]).unwrap();
        if accept {
            game.resolve_top_tap_or_untap(true).unwrap();
        } else {
            game.resolve_optional_permanent_trigger(false).unwrap();
        }
        assert_eq!(game.player(One).battlefield[1].tapped, accept);
        println!(
            "TRACE dice|dee-kay-tap-{index}|{}",
            game.player(One).battlefield[1].tapped
        );
    }
    game.set_random_seed(12);
    cast(&mut game, roll.clone());
    game.choose_triggered_tap_targets(&[target]).unwrap();
    game.resolve_top_tap_or_untap(false).unwrap();
    assert!(!game.player(One).battlefield[1].tapped);
    println!(
        "TRACE dice|dee-kay-tap-2|{}",
        game.player(One).battlefield[1].tapped
    );

    let mut targets = Vec::new();
    for (owner, name) in [
        (One, "Grizzly Bears"),
        (One, "Llanowar Elves"),
        (Two, "Giant Spider"),
    ] {
        game.add_card_to_zone(owner, PlayerZone::Graveyard, card(name));
        targets.push(GraveyardCard {
            owner,
            id: game
                .player(owner)
                .graveyard
                .last()
                .unwrap()
                .graveyard_id
                .unwrap(),
        });
    }
    game.set_random_seed(1);
    cast(&mut game, roll);
    assert_eq!(game.player(One).dice_results.last(), Some(&6));
    let announced = game.triggered_graveyard_targets().unwrap();
    assert_eq!(announced.len(), 1);
    assert_eq!(announced[0].owner, One);
    assert!(game.choose_entry_graveyard_targets(&targets[2..]).is_err());
    game.choose_entry_graveyard_targets(&targets[1..2]).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Llanowar Elves");
    println!(
        "TRACE dice|dee-kay-return|{}",
        game.player(One).hand[0].name
    );
}

#[test]
fn brazen_dwarf_deals_damage_once_to_each_opponent_after_leaving_play() {
    let mut game = game(&["Brazen Dwarf"]);
    game.phase = Phase::Main1;
    game.set_random_seed(15);
    let life = game.player(Two).life;
    cast(&mut game, card("Circuits Act"));
    assert_eq!(game.player(One).dice_results.len(), 3);
    let triggers = game.stack_size();
    assert_eq!(triggers, 1);
    let dwarf = game.player(One).battlefield[0].id;
    game.move_from_battlefield(One, dwarf, Destination::Graveyard)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, life - 1);
    println!(
        "TRACE dice|dwarf|{triggers}|{}",
        life - game.player(Two).life
    );
}

#[test]
fn lifetime_pass_holder_can_return_tapped_only_after_a_visit_roll_of_six() {
    let name = "\"Lifetime\" Pass Holder";
    let mut booth = card("Information Booth");
    booth.set_attraction_variant("A").unwrap();
    let mut player = Player::default();
    player.library.extend([card("Island"), card("Forest")]);
    player.attraction_deck.push(booth);
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;

    cast(&mut game, card(name));
    let entered = &game.player(One).battlefield[0];
    let entered_tapped = entered.tapped;
    assert!(entered_tapped);
    game.move_from_battlefield(One, entered.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    let opened = game.player(One).battlefield.len();
    assert_eq!(opened, 1);
    assert_eq!(
        game.player(One).battlefield[0].card.name,
        "Information Booth"
    );

    game.set_random_seed(1);
    cast(
        &mut game,
        dice_spell("Name:Test Roll\nManaCost:0\nTypes:Instant\nA:SP$ RollDice\n"),
    );
    assert_eq!(game.player(One).dice_results, [6]);
    let ordinary_triggers = game.stack_size();
    assert_eq!(ordinary_triggers, 0);

    game.phase = Phase::Draw;
    game.set_random_seed(1);
    game.advance().unwrap();
    assert_eq!(game.player(One).dice_results, [6, 6]);
    let visit_triggers = game.stack_size();
    assert_eq!(visit_triggers, 2);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Forest");

    let mut declined = game.clone();
    declined.resolve_optional_permanent_trigger(false).unwrap();
    assert_eq!(declined.player(One).graveyard[0].name, name);
    assert_eq!(declined.player(One).battlefield.len(), 1);

    let mut stale = game.clone();
    let identity = stale.player(One).graveyard[0].game_id;
    stale
        .move_from_graveyard(One, 0, Destination::Hand)
        .unwrap();
    stale.cast_without_paying(One, 1, Target::None).unwrap();
    stale.resolve_top().unwrap();
    let body = &stale.player(One).battlefield[1];
    assert_eq!(body.card.game_id, identity);
    stale
        .move_from_battlefield(One, body.id, Destination::Graveyard)
        .unwrap();
    stale.resolve_stack().unwrap();
    assert_eq!(stale.player(One).battlefield.len(), 1);
    assert!(
        stale
            .player(One)
            .graveyard
            .iter()
            .any(|card| card.game_id == identity)
    );

    game.resolve_optional_permanent_trigger(true).unwrap();
    assert_eq!(game.player(One).battlefield[1].card.name, name);
    assert!(game.player(One).battlefield[1].tapped);
    println!(
        "TRACE dice|lifetime-pass|{entered_tapped}|{opened}|{ordinary_triggers}|{visit_triggers}"
    );
    println!(
        "DIVERGENCE dice|lifetime-decline|{}",
        declined.player(One).battlefield.len() > 1
    );
}

#[test]
fn paid_d20_table_drains_opponents_and_creates_treasure_on_a_twenty() {
    for (seed, face, gain, treasure) in [(1, 6, 0, 0), (0, 16, 2, 0), (17, 20, 2, 2)] {
        let mut game = game(&[
            "Herald of Hadar",
            "Swamp",
            "Swamp",
            "Swamp",
            "Swamp",
            "Swamp",
            "Swamp",
        ]);
        game.phase = Phase::Main1;
        game.set_random_seed(seed);
        let source = PermanentRef {
            controller: One,
            id: game.player(One).battlefield[0].id,
        };
        activate_roll(&mut game, source);
        assert!(game.player(One).dice_results.is_empty());
        assert!(
            game.player(One).battlefield[1..]
                .iter()
                .all(|body| body.tapped)
        );
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).dice_results, [face]);
        assert_eq!(game.player(One).life, 20 + gain);
        assert_eq!(game.player(Two).life, 18);
        assert_eq!(tokens(&game, "Treasure"), treasure);
        println!("TRACE dice|herald-{face}|{gain}|2|{treasure}");
    }
}

#[test]
fn sacrificed_source_still_gains_life_after_the_die_roll() {
    let mut player = Player::default();
    player.put_in_play(card("Vegetation Abomination"));
    player.battlefield[0].summoning_sick = false;
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    game.set_random_seed(1);
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    activate_roll(&mut game, source);
    assert!(game.player(One).battlefield.is_empty());
    assert_eq!(game.player(One).graveyard[0].name, "Vegetation Abomination");
    assert_eq!(game.player(One).life, 20);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).dice_results, [6]);
    assert_eq!(game.player(One).life, 26);
    println!("TRACE dice|vegetation|1|6");
}

#[test]
fn ground_pounder_pumps_before_its_trample_trigger_resolves() {
    let mut game = game(&["Ground Pounder", "Forest", "Forest", "Forest", "Forest"]);
    game.phase = Phase::Main1;
    game.set_random_seed(1);
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    activate_roll(&mut game, source);
    game.resolve_top().unwrap();
    let body = &game.player(One).battlefield[0];
    assert_eq!(body.power_toughness(), Some((8, 8)));
    assert!(!body.keywords().trample);
    let waiting = game.stack_size();
    assert_eq!(waiting, 1);
    game.resolve_top().unwrap();
    assert!(game.player(One).battlefield[0].keywords().trample);
    println!("TRACE dice|ground-pounder|8|{waiting}|true");
}

#[test]
fn a_granted_dice_activation_uses_its_new_source_after_the_grant_ends() {
    let mut game = game(&[
        "Agatha's Soul Cauldron",
        "Grizzly Bears",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
    ]);
    game.phase = Phase::Main1;
    game.set_random_seed(1);
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Ground Pounder"));
    let cauldron = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    let bear = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[1].id,
    };
    let donor = GraveyardCard {
        owner: One,
        id: game.player(One).graveyard[0].graveyard_id.unwrap(),
    };
    game.activate_cauldron_exile(cauldron, donor).unwrap();
    game.resolve_cauldron_exile(Some(bear.id)).unwrap();
    game.resolve_stack().unwrap();
    activate_roll(&mut game, bear);
    game.move_from_battlefield(One, cauldron.id, Destination::Hand)
        .unwrap();
    game.resolve_stack().unwrap();
    let bear = &game.player(One).battlefield[0];
    assert_eq!(bear.power_toughness(), Some((9, 9)));
    assert!(!bear.keywords().trample);
}

#[test]
fn arcane_investigator_asks_for_a_library_choice_only_after_a_high_roll() {
    for (seed, face) in [(1, 6), (0, 16)] {
        let mut player = Player::default();
        player.put_in_play(card("Arcane Investigator"));
        for _ in 0..6 {
            player.put_in_play(card("Island"));
        }
        player.library.extend([
            card("Swamp"),
            card("Forest"),
            card("Mountain"),
            card("Plains"),
        ]);
        let mut game = Game::new([player, Player::default()]);
        game.phase = Phase::Main1;
        game.set_random_seed(seed);
        let source = PermanentRef {
            controller: One,
            id: game.player(One).battlefield[0].id,
        };
        activate_roll(&mut game, source);

        let invalid = LibraryChoice {
            keep: vec![3],
            rest: vec![0, 1],
        };
        assert!(game.resolve_top_with_library_choices(&[invalid]).is_err());
        assert!(game.player(One).dice_results.is_empty());
        assert_eq!(game.stack_size(), 1);

        game.resolve_top_choosing_dice_library(|seat, cards, _| {
            assert!(face >= 10);
            assert_eq!(seat, One);
            assert_eq!(
                cards.iter().map(|card| card.name).collect::<Vec<_>>(),
                ["Plains", "Mountain", "Forest"]
            );
            LibraryChoice {
                keep: vec![1],
                rest: vec![2, 0],
            }
        })
        .unwrap();
        let player = game.player(One);
        assert_eq!(player.dice_results, [face]);
        assert_eq!(
            player.hand[0].name,
            if face < 10 { "Plains" } else { "Mountain" }
        );
        let library = player
            .library
            .iter()
            .rev()
            .map(|card| card.name)
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(
            library,
            if face < 10 {
                "Mountain,Forest,Swamp"
            } else {
                "Swamp,Forest,Plains"
            }
        );
        println!(
            "TRACE dice|investigator-{face}|{}|{library}",
            player.hand[0].name
        );
    }
}

#[test]
fn luck_bobblehead_counts_on_resolution_and_requires_exactly_seven_sixes() {
    let mut one = Player::default();
    one.put_in_play(card("Luck Bobblehead"));
    for _ in 0..7 {
        one.put_in_play(card("Charisma Bobblehead"));
    }
    one.put_in_play(card("Island"));
    let mut two = Player::default();
    two.put_in_play(card("Charisma Bobblehead"));
    let mut game = Game::new([one, two]);
    game.phase = Phase::Main1;
    game.set_random_seed(4_355_627);
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    activate_roll(&mut game, source);
    assert!(game.player(One).dice_results.is_empty());

    for count in [7, 8] {
        let mut game = game.clone();
        if count == 7 {
            game.move_from_battlefield(One, source.id, Destination::Graveyard)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).dice_results, vec![6; count]);
        assert_eq!(tokens(&game, "Treasure"), count);
        assert!(
            game.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Treasure"))
                .all(|b| b.tapped)
        );
        let won = game.outcome == Outcome::Win(One);
        assert_eq!(won, count == 7);
        println!("TRACE dice|luck-{count}|{count}|{count}|{won}");
    }

    let mut mixed = game.clone();
    mixed.set_random_seed(417_386);
    mixed.resolve_stack().unwrap();
    assert_eq!(mixed.player(One).dice_results, [5, 6, 6, 6, 6, 6, 6, 6]);
    assert_eq!(tokens(&mixed, "Treasure"), 7);
    assert_eq!(mixed.outcome, Outcome::Win(One));
    println!("TRACE dice|luck-8-odd|8|7|true");

    game.move_from_battlefield(One, source.id, Destination::Graveyard)
        .unwrap();
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Platinum Angel"));
    game.resolve_stack().unwrap();
    assert_eq!(tokens(&game, "Treasure"), 7);
    assert_eq!(game.outcome, Outcome::InProgress);
}

#[test]
fn mr_house_counts_both_direct_and_previously_floated_treasure_mana() {
    let name = "Mr. House, President and CEO";
    for mode in [
        "direct",
        "floating",
        "spare",
        "petal",
        "filter",
        "planned-filter",
    ] {
        let mut player = Player::default();
        player.put_in_play(card(name));
        player.battlefield[0].summoning_sick = false;
        for name in match mode {
            "direct" | "floating" => &["Island", "Island"][..],
            "petal" => &["Island", "Island", "Island", "Lotus Petal"][..],
            "filter" => &["Darkwater Catacombs"][..],
            "planned-filter" => &["Darkwater Catacombs", "Island", "Island"][..],
            _ => &[],
        } {
            player.put_in_play(card(name));
        }
        let mut game = Game::new([player, Player::default()]);
        game.phase = Phase::Main1;
        let count = match mode {
            "spare" => 5,
            "petal" => 0,
            "filter" | "planned-filter" => 1,
            _ => 2,
        };
        let treasures = treasure_tokens(&mut game, count);
        if matches!(mode, "floating" | "spare" | "filter" | "planned-filter") {
            for id in treasures {
                game.activate_mana(One, id, Color::Blue, None).unwrap();
            }
        }
        if mode == "filter" {
            let filter = game.player(One).battlefield[1].id;
            game.activate_mana_filter(One, filter, 0, &[Color::Blue, Color::Black])
                .unwrap();
            for _ in 0..2 {
                game.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
            }
        }
        game.set_random_seed(15);
        let source = PermanentRef {
            controller: One,
            id: game.player(One).battlefield[0].id,
        };
        activate_roll(&mut game, source);
        assert!(game.player(One).dice_results.is_empty());
        assert_eq!(tokens(&game, "Treasure"), 0);
        let spare = usize::from(mode == "spare");
        assert_eq!(game.player(One).mana_pool.len(), spare);
        game.resolve_top().unwrap();
        let (rolls, robots, treasure) = match mode {
            "petal" | "filter" | "planned-filter" => (1, 1, 1),
            "spare" => (5, 5, 3),
            _ => (3, 3, 2),
        };
        assert_eq!(game.player(One).dice_results.len(), rolls);
        assert_eq!(game.stack_size(), robots);
        game.resolve_stack().unwrap();
        assert_eq!(tokens(&game, "Robot"), robots);
        assert_eq!(tokens(&game, "Treasure"), treasure);
        if mode != "planned-filter" {
            println!("TRACE dice|house-{mode}|{rolls}|{robots}|{treasure}|{spare}");
        }
    }
}

#[test]
fn floating_treasure_mana_expires_while_birgis_mana_stays() {
    let mut player = Player::default();
    player.put_in_play(card("Mr. House, President and CEO"));
    player.battlefield[0].summoning_sick = false;
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;

    let treasure = treasure_tokens(&mut game, 1)[0];
    game.activate_mana(One, treasure, Color::Blue, None)
        .unwrap();
    game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        card("Birgi, God of Storytelling"),
    );
    let index = game.player(One).hand.len();
    game.add_card_to_zone(
        One,
        PlayerZone::Hand,
        dice_spell("Name:Test Life\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\n"),
    );
    game.cast_without_paying(One, index, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 2);

    game.advance().unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 1);
    for _ in 0..3 {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    }
    game.set_random_seed(15);
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    activate_roll(&mut game, source);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).dice_results, [6]);
}
