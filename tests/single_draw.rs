use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Outcome, Phase, Player, Seat,
        Seat::{One, Three, Two},
        Target, board_ability,
        card_identity::PlayerZone,
        depths::PermanentRef,
        loyalty::{Play, Targets},
    },
};
use std::sync::OnceLock;

const ARCHIVE: &str = "Alhammarret's Archive";
const PHIAL: &str = "Phial of Galadriel";
const THOUGHT: &str = "Thought Reflection";
const CHAINS: &str = "Chains of Mephistopheles";
const REED: &str = "Reed Richards, Smartest Man";
const CONUNDRUM: &str = "Living Conundrum";
const JACE: &str = "Jace, Wielder of Mysteries";
const ORMOS: &str = "Ormos, Archive Keeper";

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

fn fixture(own: &[&str], other: &[&str], library: usize) -> Game<'static> {
    fixture_with_loyalty(own, other, library, None)
}

fn fixture_with_loyalty(
    own: &[&str],
    other: &[&str],
    library: usize,
    loyalty: Option<u16>,
) -> Game<'static> {
    let mut players = [own, other].map(|board| {
        let mut player = Player::default();
        for &permanent in board {
            player.put_in_play(card(permanent));
        }
        player.library = vec![card("Island"); library];
        player
    });
    if let Some(loyalty) = loyalty {
        players[0].battlefield[0].loyalty_counters = loyalty;
    }
    let mut game = Game::before_first_upkeep(players, One);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn source(game: &Game, seat: Seat, index: usize) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game.player(seat).battlefield[index].id,
    }
}

fn checkpoint(game: &Game, label: &str, stage: &str) {
    let summary = |seat| {
        let player = game.player(seat);
        let treasure = player
            .battlefield
            .iter()
            .filter(|body| body.card.is_token && body.card.has_type("Treasure"))
            .count();
        format!(
            "{}/{}/{}/{}/{treasure}",
            player.life,
            player.hand.len(),
            player.library.len(),
            player.graveyard.len()
        )
    };
    let result = match game.outcome {
        Outcome::InProgress => "playing",
        Outcome::Win(One) => "one",
        Outcome::Win(Two) => "two",
        _ => "other",
    };
    println!(
        "TRACE single-draw|{label}|{stage}|{}|{}|{result}",
        summary(One),
        summary(Two)
    );
}

fn activate_jace(game: &mut Game, ability: usize, targets: Targets) {
    let source = source(game, One, 0).id;
    game.activate_loyalty(
        One,
        Play {
            source,
            ability,
            targets,
            x: 0,
        },
    )
    .unwrap();
}

fn jace_checkpoint(game: &Game, stage: &str) {
    let loyalty = game
        .player(One)
        .battlefield
        .iter()
        .find(|body| body.card.name == JACE)
        .map_or(0, |body| body.loyalty_counters);
    checkpoint(
        game,
        "jace",
        &format!("{stage}/{loyalty}/{}", game.stack_size()),
    );
}

fn ormos_play(game: &Game) -> board_ability::Play {
    board_ability::Play {
        source: source(game, One, 0),
        ability: 0,
        targets: board_ability::Targets::All,
    }
}

fn ormos_checkpoint(game: &Game, stage: &str) {
    let counters = game
        .player(One)
        .battlefield
        .iter()
        .find(|body| body.card.name == ORMOS)
        .map_or(0, |body| body.plus_one_counters);
    checkpoint(
        game,
        "ormos",
        &format!("{stage}/{counters}/{}", game.stack_size()),
    );
}

#[test]
fn ormos_discards_three_different_names_and_changes_only_empty_draws() {
    let mut game = fixture(&[ORMOS, "Island", "Island", "Island"], &[], 2);
    for name in ["Island", "Island", "Forest"] {
        game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    }
    let play = ormos_play(&game);
    assert!(game.activate_board_ability(play).is_err());
    ormos_checkpoint(&game, "too-few-names");

    game.add_card_to_zone(One, PlayerZone::Hand, card("Shock"));
    for bad in [
        &[0, 1, 2][..],
        &[0, 0, 2],
        &[0, 2, 4],
        &[0, 2],
        &[0, 1, 2, 3],
    ] {
        assert!(
            game.activate_board_ability_discarding_cards(play, bad)
                .is_err()
        );
    }
    assert_eq!(game.player(One).hand.len(), 4);
    assert!(game.player(One).graveyard.is_empty());
    assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
    game.activate_board_ability_discarding_cards(play, &[1, 2, 3])
        .unwrap();
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(One).hand[0].name, "Island");
    assert_eq!(
        game.player(One)
            .graveyard
            .iter()
            .map(|card| card.name)
            .collect::<Vec<_>>(),
        ["Island", "Forest", "Shock"]
    );
    ormos_checkpoint(&game, "paid");
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand.len(), 3);
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 15);
    assert_eq!(game.outcome, Outcome::InProgress);
    ormos_checkpoint(&game, "resolved");
}

#[test]
fn ormos_replaces_each_draw_even_if_counter_placement_is_modified_or_prevented() {
    for (other, stage, counters) in [(&[][..], "empty", 10), (&["Solemnity"][..], "prevented", 0)] {
        let mut game = fixture(&[ORMOS], other, 0);
        game.draw_cards(One, 2);
        assert_eq!(game.player(One).battlefield[0].plus_one_counters, counters);
        assert_eq!(game.outcome, Outcome::InProgress);
        assert!(game.player(One).hand.is_empty());
        ormos_checkpoint(&game, stage);
        if other.is_empty() {
            game.draw_cards(Two, 1);
            game.check_state_effects();
            assert_eq!(game.outcome, Outcome::Win(One));
            ormos_checkpoint(&game, "other-loses");
        }
    }
    let mut doubled = fixture(&[ORMOS, "Doubling Season"], &[], 0);
    doubled.draw_cards(One, 2);
    let counters = doubled.player(One).battlefield[0].plus_one_counters;
    assert_eq!(counters, 20);
    println!("DIVERGENCE single-draw|ormos-doubling|{counters}");

    let mut activated = fixture(
        &[ORMOS, "Doubling Season", "Island", "Island", "Island"],
        &[],
        2,
    );
    for name in ["Island", "Forest", "Shock"] {
        activated.add_card_to_zone(One, PlayerZone::Hand, card(name));
    }
    let play = ormos_play(&activated);
    activated.activate_board_ability(play).unwrap();
    activated.resolve_top().unwrap();
    assert_eq!(activated.player(One).battlefield[0].plus_one_counters, 30);
    ormos_checkpoint(&activated, "doubled-activation");
}

#[test]
fn ormos_must_still_be_on_the_battlefield_to_replace_the_activated_draws() {
    let mut game = fixture(&[ORMOS, "Island", "Island", "Island"], &[], 2);
    for name in ["Island", "Forest", "Shock"] {
        game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    }
    let play = ormos_play(&game);
    game.activate_board_ability(play).unwrap();
    game.move_from_battlefield(One, play.source.id, Destination::Graveyard)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand.len(), 2);
    assert_eq!(game.outcome, Outcome::Win(Two));
    ormos_checkpoint(&game, "source-gone");
}

#[test]
fn ormos_chooses_discard_costs_that_leave_a_mana_source_in_hand() {
    let mut game = fixture(&[ORMOS, "Island", "Island"], &[], 2);
    for name in ["Forest", "Simian Spirit Guide", "Island", "Shock"] {
        game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    }
    let play = ormos_play(&game);
    assert!(
        game.activate_board_ability_discarding_cards(play, &[1, 2, 3])
            .is_err()
    );
    assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
    assert!(game.player(One).exile.is_empty());
    game.activate_board_ability(play).unwrap();
    assert!(game.player(One).hand.is_empty());
    assert!(game.player(One).mana_pool.is_empty());
    assert_eq!(game.player(One).graveyard.len(), 3);
    assert_eq!(game.player(One).exile[0].name, "Simian Spirit Guide");
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 15);
}

#[test]
fn wielders_plus_one_mills_first_then_draws_for_its_controller() {
    let mut opponent = fixture(&[JACE], &[], 3);
    activate_jace(&mut opponent, 0, Targets::Player(Two));
    assert_eq!(opponent.player(One).battlefield[0].loyalty_counters, 5);
    assert_eq!(opponent.player(Two).graveyard.len(), 0);
    jace_checkpoint(&opponent, "opponent-paid");
    opponent.resolve_top().unwrap();
    assert_eq!(opponent.player(Two).graveyard.len(), 2);
    assert_eq!(opponent.player(One).hand.len(), 1);
    jace_checkpoint(&opponent, "opponent-resolved");

    let mut exactly = fixture(&[JACE], &[], 3);
    activate_jace(&mut exactly, 0, Targets::Player(One));
    exactly.resolve_top().unwrap();
    assert_eq!(exactly.player(One).hand.len(), 1);
    assert_eq!(exactly.outcome, Outcome::InProgress);
    jace_checkpoint(&exactly, "self-drew-last");
    exactly.draw_cards(One, 1);
    assert_eq!(exactly.outcome, Outcome::Win(One));
    jace_checkpoint(&exactly, "next-draw-wins");

    let mut short = fixture(&[JACE], &[], 2);
    assert_eq!(
        short.loyalty_target(One, source(&short, One, 0).id, 0),
        Some(Targets::Player(One))
    );
    activate_jace(&mut short, 0, Targets::Player(One));
    short.resolve_top().unwrap();
    assert!(short.player(One).hand.is_empty());
    assert_eq!(short.outcome, Outcome::Win(One));
    jace_checkpoint(&short, "self-milled-out");
}

#[test]
fn wielders_plus_one_cannot_draw_if_the_only_target_becomes_illegal() {
    let mut game = fixture(&[JACE], &["Plains", "Plains", "Plains"], 3);
    activate_jace(&mut game, 0, Targets::Player(Two));
    cast(&mut game, Two, "Teferi's Protection", Target::None);
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert!(game.player(One).hand.is_empty());
    assert!(game.player(Two).graveyard.is_empty());
    jace_checkpoint(&game, "protected-target");
}

#[test]
fn wielders_ultimate_checks_for_a_win_even_when_paying_the_cost_removed_jace() {
    for (count, stage) in [(0, "zero"), (6, "six"), (7, "seven"), (8, "eight")] {
        let mut game = fixture_with_loyalty(&[JACE], &[], count, Some(8));
        activate_jace(&mut game, 1, Targets::None);
        assert!(game.player(One).battlefield.is_empty());
        assert_eq!(game.player(One).graveyard[0].name, JACE);
        if count == 6 {
            assert_eq!(game.outcome, Outcome::InProgress);
            jace_checkpoint(&game, "ultimate-paid");
        }
        game.resolve_top().unwrap();
        assert_eq!(game.player(One).hand.len(), count.min(7));
        assert_eq!(
            game.outcome,
            if count <= 7 {
                Outcome::Win(One)
            } else {
                Outcome::InProgress
            }
        );
        jace_checkpoint(&game, stage);
    }
}

#[test]
fn wielders_empty_draw_win_follows_turn_order_for_shared_draws() {
    for (active, stage) in [(One, "one-draws-first"), (Two, "two-draws-first")] {
        let mut game = fixture(&[JACE, "Island", "Island"], &[JACE], 0);
        game.active = active;
        cast(&mut game, One, "Vision Skeins", Target::None);
        assert_eq!(game.outcome, Outcome::Win(active));
        assert!(game.player(One).hand.is_empty());
        assert!(game.player(Two).hand.is_empty());
        jace_checkpoint(&game, stage);
    }
}

#[test]
fn shared_draws_reach_the_third_player_in_turn_order() {
    let mut players = vec![Player::default(); 3];
    players[0].put_in_play(card("Island"));
    players[0].put_in_play(card("Island"));
    players[0].library = vec![card("Island"); 3];
    players[1].library = vec![card("Island"); 3];
    players[2].put_in_play(card(JACE));
    let mut game = Game::before_table_play(players, Two, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    cast(&mut game, One, "Vision Skeins", Target::None);
    let [one, two, three] = [One, Two, Three].map(|seat| game.player(seat).hand.len());
    assert_eq!([one, two, three], [0, 2, 0]);
    assert_eq!(game.outcome, Outcome::Win(Three));
    println!(
        "TRACE single-draw|jace-table|{one},{two},{three}|{}",
        Three as usize
    );
}

#[test]
fn wielders_alternate_win_respects_win_prevention_and_draw_limits() {
    for (loyalty, outcome, stage) in [
        (8, Outcome::Win(Two), "win-blocked-source-gone"),
        (9, Outcome::InProgress, "win-blocked-source-remains"),
    ] {
        let mut game = fixture_with_loyalty(&[JACE], &["Platinum Angel"], 1, Some(loyalty));
        activate_jace(&mut game, 1, Targets::None);
        game.resolve_top().unwrap();
        assert_eq!(game.player(One).hand.len(), 1);
        assert_eq!(game.outcome, outcome);
        jace_checkpoint(&game, stage);
    }

    let mut limited = fixture_with_loyalty(&[JACE], &["Narset, Parter of Veils"], 2, Some(8));
    activate_jace(&mut limited, 1, Targets::None);
    limited.resolve_top().unwrap();
    assert_eq!(limited.player(One).hand.len(), 1);
    assert_eq!(limited.player(One).library.len(), 1);
    assert_eq!(limited.outcome, Outcome::InProgress);
    jace_checkpoint(&limited, "draw-limited");
}

fn conundrum_checkpoint(game: &Game, seat: Seat, stage: &str) {
    let player = game.player(seat);
    let host = player
        .battlefield
        .iter()
        .find(|body| body.card.name == CONUNDRUM)
        .unwrap();
    let (power, toughness) = host.power_toughness().unwrap();
    let result = match game.outcome {
        Outcome::InProgress => "playing",
        Outcome::Win(One) => "one",
        Outcome::Win(Two) => "two",
        _ => "other",
    };
    println!(
        "TRACE single-draw|conundrum|{stage}|{}|{power}/{toughness}|{}/{}/{}|{}|{}/{}|{}|{result}",
        seat as usize,
        host.keywords().flying,
        host.has_vigilance(),
        host.has_hexproof(),
        host.plus_one_counters,
        player.hand.len(),
        player.library.len(),
        game.stack_size()
    );
}

fn cast(game: &mut Game<'static>, caster: Seat, name: &str, target: Target) {
    let hand = game.player(caster).hand.len();
    game.add_card_to_zone(caster, PlayerZone::Hand, card(name));
    game.cast_with_priority(caster, CastFrom::Hand(hand), target, 0)
        .unwrap();
    game.resolve_top().unwrap();
}

#[test]
fn conundrum_enters_with_its_empty_library_stats_for_entry_triggers() {
    let mut game = fixture(
        &[
            "Elemental Bond",
            "Island",
            "Island",
            "Island",
            "Island",
            "Island",
        ],
        &[],
        0,
    );
    cast(&mut game, One, CONUNDRUM, Target::None);
    assert_eq!(game.stack_size(), 1);
    conundrum_checkpoint(&game, One, "entered-empty");
    game.resolve_top().unwrap();
    assert_eq!(game.outcome, Outcome::InProgress);
    conundrum_checkpoint(&game, One, "entry-trigger-resolved");
}

#[test]
fn conundrum_recalculates_its_base_and_prevents_only_empty_library_draws() {
    let mut game = fixture(&[CONUNDRUM, "Forest"], &["Underworld Dreams"], 1);
    let id = source(&game, One, 0);
    conundrum_checkpoint(&game, One, "printed");
    cast(&mut game, One, "Battlegrowth", id.target());
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((3, 6))
    );
    game.draw_cards(One, 2);
    game.check_state_effects();
    let host = &game.player(One).battlefield[0];
    assert_eq!(host.power_toughness(), Some((11, 11)));
    assert!(host.keywords().flying && host.has_vigilance() && host.has_hexproof());
    assert_eq!(game.stack_size(), 1);
    conundrum_checkpoint(&game, One, "last-card");

    game.add_card_to_zone(One, PlayerZone::Library, card("Island"));
    game.check_state_effects();
    let host = &game.player(One).battlefield[0];
    assert_eq!(host.power_toughness(), Some((3, 6)));
    assert!(!host.keywords().flying && !host.has_vigilance() && host.has_hexproof());
    conundrum_checkpoint(&game, One, "refilled");
    game.mill(One, 1);
    game.check_state_effects();
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((11, 11))
    );
    conundrum_checkpoint(&game, One, "milled");
}

#[test]
fn conundrum_loses_both_empty_library_abilities_while_its_text_is_removed() {
    let mut game = fixture(&[CONUNDRUM], &[], 0);
    let blank = game.add_scenario_battlefield_card(Two, card("Dress Down"));
    game.check_state_effects();
    let host = &game.player(One).battlefield[0];
    assert_eq!(host.power_toughness(), Some((2, 5)));
    assert!(!host.keywords().flying && !host.has_vigilance() && !host.has_hexproof());
    conundrum_checkpoint(&game, One, "dress-down");

    game.detach_scenario_permanent(Two, blank).unwrap();
    game.check_state_effects();
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((10, 10))
    );
    conundrum_checkpoint(&game, One, "restored");

    game.add_scenario_battlefield_card(Two, card("Humility"));
    game.check_state_effects();
    game.draw_cards(One, 1);
    game.check_state_effects();
    assert_eq!(game.outcome, Outcome::Win(Two));
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((1, 1))
    );
    conundrum_checkpoint(&game, One, "unprotected-draw");
}

#[test]
fn conundrum_checks_its_new_controllers_library_after_an_ability_removal_ends() {
    let mut game = fixture(
        &[CONUNDRUM, "Humility"],
        &["Island", "Island", "Island", "Island"],
        1,
    );
    game.mill(One, 1);
    game.active = Two;
    let host = source(&game, One, 0);
    cast(&mut game, Two, "Control Magic", host.target());
    assert_eq!(
        game.player(Two)
            .battlefield
            .iter()
            .find(|body| body.card.name == CONUNDRUM)
            .unwrap()
            .power_toughness(),
        Some((1, 1))
    );
    conundrum_checkpoint(&game, Two, "new-controller");

    let humility = source(&game, One, 0);
    assert_eq!(game.player(One).battlefield[0].card.name, "Humility");
    game.move_from_battlefield(One, humility.id, Destination::Graveyard)
        .unwrap();
    game.check_state_effects();
    conundrum_checkpoint(&game, Two, "new-library");
    game.draw_cards(Two, 2);
    game.check_state_effects();
    let host = game
        .player(Two)
        .battlefield
        .iter()
        .find(|body| body.card.name == CONUNDRUM)
        .unwrap();
    assert_eq!(game.outcome, Outcome::InProgress);
    assert_eq!(host.power_toughness(), Some((10, 10)));
    conundrum_checkpoint(&game, Two, "new-library-empty");
}

#[test]
fn archive_exempts_only_the_first_card_in_the_controllers_draw_step() {
    let mut game = fixture(&[ARCHIVE], &[], 20);
    game.phase = Phase::Draw;
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 1);
    checkpoint(&game, "archive", "first");
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 3);
    checkpoint(&game, "archive", "extra");
    game.phase = Phase::Main1;
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 5);
    checkpoint(&game, "archive", "main");
    game.set_life_total(One, 22);
    assert_eq!(game.player(One).life, 24);
    checkpoint(&game, "archive", "life");
}

#[test]
fn phial_rechecks_an_empty_hand_and_preserves_the_draw_step_exception() {
    let mut game = fixture(&[PHIAL, ARCHIVE], &[], 20);
    game.phase = Phase::Draw;
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 3);
    checkpoint(&game, "phial", "empty");
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 5);
    checkpoint(&game, "phial", "nonempty");
    let mut plain = fixture(&[PHIAL], &[], 20);
    for (life, stage, expected) in [(5, "low-life", 9), (6, "above-threshold", 8)] {
        plain.set_life_total(One, life);
        plain.set_life_total(One, life + 2);
        assert_eq!(plain.player(One).life, expected);
        checkpoint(&plain, "phial", stage);
    }
}

#[test]
fn reeds_replacement_follows_the_pinned_draw_step_count_and_resets_each_turn() {
    let mut game = fixture(&[REED], &[], 20);
    assert!(game.player(One).battlefield[0].card.unlimited_hand);
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 4);
    checkpoint(&game, "reed", "main");
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 5);
    while game.active == One {
        game.advance().unwrap();
    }
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).hand.len(), 9);
    checkpoint(&game, "reed", "next-turn");

    let mut draw_step = fixture(&[REED], &[], 20);
    draw_step.phase = Phase::Draw;
    for (stage, hand) in [("first", 1), ("second", 2), ("third", 6)] {
        draw_step.draw_cards(One, 1);
        assert_eq!(draw_step.player(One).hand.len(), hand);
        checkpoint(&draw_step, "reed", stage);
    }
}

#[test]
fn nested_draws_apply_each_doubler_once_and_check_draw_limits() {
    let mut game = fixture(&[THOUGHT, THOUGHT], &[], 20);
    game.draw_cards(One, 2);
    assert_eq!(game.player(One).hand.len(), 8);
    checkpoint(&game, "thought", "two-copies");
    let mut group = fixture(&[THOUGHT], &["Alms Collector"], 20);
    group.draw_cards(One, 1);
    assert_eq!(
        (group.player(One).hand.len(), group.player(Two).hand.len()),
        (1, 1)
    );
    checkpoint(&group, "thought", "collector");
    let mut limited = fixture(&[THOUGHT], &["Spirit of the Labyrinth"], 20);
    limited.draw_cards(One, 1);
    limited.draw_cards(One, 1);
    assert_eq!(limited.player(One).hand.len(), 1);
    checkpoint(&limited, "thought", "limit");
}

#[test]
fn scrivener_draws_before_losing_life_and_checks_each_card_in_the_batch() {
    let mut game = fixture(&["Blood Scrivener"], &[], 20);
    game.draw_cards(One, 2);
    assert_eq!(
        (game.player(One).hand.len(), game.player(One).life),
        (3, 19)
    );
    checkpoint(&game, "scrivener", "settled");
}

#[test]
fn notion_thief_and_hullbreacher_respect_the_first_draw_step_card() {
    for (name, label) in [("Notion Thief", "thief"), ("Hullbreacher", "hullbreacher")] {
        let mut game = fixture(&[], &[name], 20);
        game.phase = Phase::Draw;
        game.draw_cards(One, 2);
        assert_eq!(game.player(One).hand.len(), 1);
        assert_eq!(game.player(Two).hand.len(), usize::from(label == "thief"));
        assert_eq!(
            game.player(Two).battlefield.len(),
            if label == "thief" { 1 } else { 2 }
        );
        checkpoint(&game, label, "draw-step");
    }
    for (label, first, draws) in [("default", false, 2), ("thief-first", true, 1)] {
        let mut game = fixture(&[THOUGHT], &["Notion Thief"], 20);
        if first {
            game.draw_cards_with_replacement_order(One, 1, [&[source(&game, Two, 0)], &[]]);
        } else {
            game.draw_cards(One, 1);
        }
        assert!(game.player(One).hand.is_empty());
        assert_eq!(game.player(Two).hand.len(), draws);
        checkpoint(&game, "thief-order", label);
    }
}

#[test]
fn chains_mills_or_discards_and_draws_without_repeating_the_same_replacement() {
    for (label, other, hand) in [
        ("empty", &[CHAINS][..], false),
        ("discard", &[CHAINS][..], true),
        ("second-chains", &[CHAINS, "Magus of the Chains"][..], true),
    ] {
        let mut game = fixture(&[], other, 20);
        if hand {
            game.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
        }
        game.draw_cards(One, 1);
        assert_eq!(game.player(One).hand.len(), usize::from(label == "discard"));
        assert_eq!(
            game.player(One).graveyard.len(),
            if label == "second-chains" { 2 } else { 1 }
        );
        checkpoint(&game, "chains", label);
    }
}

#[test]
fn chosen_dredge_and_a_draw_doubler_can_replace_different_draws() {
    for (label, draw_first) in [("dredge-first", false), ("double-first", true)] {
        let mut game = fixture(&[THOUGHT], &[], 20);
        game.add_card_to_zone(One, PlayerZone::Graveyard, card("Greater Mossdog"));
        if draw_first {
            game.draw_cards_with_replacement_order(One, 1, [&[source(&game, One, 0)], &[]]);
            assert_eq!(game.player(One).hand.len(), 2);
            assert_eq!(game.player(One).library.len(), 16);
        } else {
            game.draw_with_dredge(One, game.player(One).graveyard[0].graveyard_id)
                .unwrap();
            assert_eq!(game.player(One).hand.len(), 1);
            assert_eq!(game.player(One).library.len(), 17);
        }
        assert!(
            game.player(One)
                .hand
                .iter()
                .any(|card| card.name == "Greater Mossdog")
        );
        checkpoint(&game, "dredge", label);
    }
}

#[test]
fn empty_library_checks_include_winning_and_skipping_the_draw() {
    let mut game = fixture(&[THOUGHT, "Laboratory Maniac"], &[], 1);
    game.draw_cards(One, 1);
    assert_eq!(game.outcome, Outcome::Win(One));
    assert_eq!(game.player(One).hand.len(), 1);
    checkpoint(&game, "empty-library", "wins-inside-replacement");
    let mut familiar = fixture(&["Obstinate Familiar"], &[], 1);
    familiar.draw_cards(One, 1);
    familiar.draw_cards(One, 1);
    familiar.check_state_effects();
    assert_eq!(familiar.outcome, Outcome::InProgress);
    assert_eq!(familiar.player(One).hand.len(), 1);
    checkpoint(&familiar, "empty-library", "optional");
}
