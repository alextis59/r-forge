use crate::{duel::parse_card, game::*};
use Seat::{One, Two};
const SHOCK: &str = include_str!("../../../fixtures/cards/shock.txt");
const MOUNTAIN: &str = include_str!("../../../fixtures/cards/mountain.txt");
const FOREST: &str = include_str!("../../../fixtures/cards/forest.txt");
const PLAINS: &str = include_str!("../../../fixtures/cards/plains.txt");

fn board() -> Game<'static> {
    let mut p = Player {
        controller: Controller::Human,
        ..Default::default()
    };
    p.put_in_play(parse_card(MOUNTAIN).unwrap());
    p.hand.push(parse_card(SHOCK).unwrap());
    p.library = [PLAINS, FOREST, MOUNTAIN, PLAINS, FOREST, MOUNTAIN]
        .map(|s| parse_card(s).unwrap())
        .into();
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g
}
#[test]
fn restores_a_pending_spell_and_lets_the_player_choose_a_different_target() {
    let mut g = board();
    let mut h = g.checkpoint_history();
    let id = g.player(One).hand[0].game_id.unwrap();
    let hand = h.capture(&g).unwrap();
    g.cast_main(0, Two).unwrap();
    let stack = h.capture(&g).unwrap();
    let _unchanged = h.capture(&g).unwrap();
    assert_eq!(0, stack.changed_fields());
    g.resolve_top().unwrap();
    let resolved = h.capture(&g).unwrap();
    assert_eq!(18, g.player(Two).life);
    assert!(h.restore(&mut g, &stack));
    assert_eq!(1, g.stack_size());
    assert_eq!(id, g.stack_cards().next().unwrap().game_id.unwrap());
    assert_eq!(20, g.player(Two).life);
    assert!(g.player(One).battlefield[0].tapped);
    g.resolve_top().unwrap();
    assert_eq!(18, g.player(Two).life);
    assert!(h.restore(&mut g, &hand));
    assert_eq!(0, g.stack_size());
    assert!(!g.player(One).battlefield[0].tapped);
    assert_eq!(Some(id), g.player(One).hand[0].game_id);
    assert_eq!(Controller::Human, g.player(One).controller);
    g.cast_main(0, One).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(18, g.player(One).life);
    assert!(!h.restore(&mut g, &resolved));
    assert_eq!(20, g.player(Two).life);
}
#[test]
fn tracks_identical_physical_cards_and_replays_hidden_zone_randomness() {
    let mut g = board();
    g.set_random_seed(41);
    let mut h = g.checkpoint_history();
    let start = h.capture(&g).unwrap();
    let ids = |g: &Game| {
        g.player(One)
            .library
            .iter()
            .map(|c| c.game_id.unwrap())
            .collect::<Vec<_>>()
    };
    let original = ids(&g);
    g.player_mut(One).library.swap(0, 3);
    let swapped = ids(&g);
    assert_ne!(original, swapped);
    let after = h.capture(&g).unwrap();
    assert_eq!(1, start.changed_fields());
    g.shuffle_library(One);
    let shuffled = ids(&g);
    assert!(h.restore(&mut g, &after));
    assert_eq!(swapped, ids(&g));
    g.shuffle_library(One);
    assert_eq!(shuffled, ids(&g));
    assert!(h.restore(&mut g, &start));
    assert_eq!(original, ids(&g));
    g.player_mut(One).library[0].zone_changes += 1;
    h.capture(&g).unwrap();
    assert_eq!(1, start.changed_fields());
    let changed = g.player(One).library[0].zone_changes;
    assert!(h.restore(&mut g, &start));
    assert_eq!(changed - 1, g.player(One).library[0].zone_changes);
}
#[test]
fn one_life_change_retains_the_same_history_with_a_large_or_small_library() {
    let cost = |size| {
        let p = Player {
            library: vec![parse_card(FOREST).unwrap(); size],
            ..Default::default()
        };
        let mut game = Game::new([p, Player::default()]);
        let mut h = game.checkpoint_history();
        let m = h.capture(&game).unwrap();
        game.player_mut(One).life -= 1;
        h.capture(&game).unwrap();
        assert_eq!(1, m.changed_fields());
        let bytes = m.retained_bytes();
        assert!(h.restore(&mut game, &m));
        assert_eq!(20, game.player(One).life);
        bytes
    };
    assert_eq!(cost(5), cost(500));
}
#[test]
fn rejects_alternate_boards_and_discarded_checkpoints_without_modifying_a_game() {
    let mut g = board();
    let mut other = g.clone();
    let mut a = g.checkpoint_history();
    let mut b = other.checkpoint_history();
    let m = a.capture(&g).unwrap();
    let foreign = b.capture(&other).unwrap();
    assert!(a.capture(&other).is_none());
    other.player_mut(One).life = 7;
    assert!(!a.restore(&mut other, &m));
    assert_eq!(7, other.player(One).life);
    g.player_mut(One).life = 11;
    assert!(!a.restore(&mut g, &foreign));
    assert_eq!(11, g.player(One).life);
    a.detach();
    assert!(!a.restore(&mut g, &m));
    let newer = a.capture(&g).unwrap();
    a.reset();
    assert!(!a.restore(&mut g, &newer));
    g.set_undo_enabled(false);
    assert!(a.capture(&g).is_none());
}

#[test]
fn reusable_rollback_survives_timeline_capture_detach_and_reset() {
    let mut g = board();
    let mut h = g.checkpoint_history();
    let m = g.mark_for_rollback().unwrap();
    assert!(m.capture_bytes() > 0);
    h.capture(&g).unwrap();
    g.cast_main(0, Two).unwrap();
    h.capture(&g).unwrap();
    h.detach();
    g.resolve_top().unwrap();
    h.reset();
    assert_eq!(18, g.player(Two).life);
    assert!(m.restore(&mut g));
    assert_eq!(20, g.player(Two).life);
    assert_eq!("Shock", g.player(One).hand[0].name);
    g.cast_main(0, One).unwrap();
    g.resolve_top().unwrap();
    g.set_undo_enabled(false);
    assert!(m.restore(&mut g));
    assert_eq!(20, g.player(One).life);
    assert!(g.mark_for_rollback().is_none());
    assert_eq!(1, g.undo_marks_taken());
}

#[test]
fn disabling_undo_or_rolling_back_an_action_invalidates_older_priority_marks() {
    let mut g = board();
    let mut h = g.checkpoint_history();
    let old = h.capture(&g).unwrap();
    g.set_undo_enabled(false);
    g.set_undo_enabled(true);
    assert!(!h.restore(&mut g, &old));
    let before = h.capture(&g).unwrap();
    let standalone = g.mark_for_rollback();
    g.set_life_total(One, 14);
    h.capture(&g).unwrap();
    assert!(g.rollback_to(standalone));
    g.set_life_total(One, 16);
    assert!(!h.restore(&mut g, &before));
    assert_eq!(16, g.player(One).life);
    let next = h.capture(&g).unwrap();
    g.set_life_total(One, 10);
    assert!(h.restore(&mut g, &next));
    assert_eq!(16, g.player(One).life);
}

fn twice(g: &mut Game, who: Seat) {
    g.checkpoint_priority_with_memory(who, None);
    g.checkpoint_priority_with_memory(who, None);
    assert!(g.can_undo_priority(who));
}
#[test]
fn restores_player_priority_only_for_the_owner_and_skips_the_repeated_prompt() {
    let mut g = board();
    g.checkpoint_priority(One);
    g.cast_main(0, Two).unwrap();
    g.checkpoint_priority(One);
    assert!(g.can_undo_priority(One));
    assert!(!g.undo_priority(Two));
    let stale = g.priority_undo_request(One).unwrap();
    let click = stale.clone();
    std::thread::spawn(move || click.request()).join().unwrap();
    assert!(g.consume_priority_undo(One));
    assert_eq!(0, g.stack_size());
    assert_eq!(1, g.player(One).hand.len());
    g.checkpoint_priority(One);
    assert_eq!(0, g.priority_undo_depth());
    g.cast_main(0, One).unwrap();
    g.checkpoint_priority(One);
    stale.request();
    assert!(!g.consume_priority_undo(One));
    g.checkpoint_priority(Two);
    assert_eq!(Some("Another player had priority"), g.undo_barrier_reason());
    assert_eq!(0, g.priority_undo_depth());
    assert!(!g.undo_priority(One));
}
#[test]
fn undo_modes_limit_depth_and_do_not_give_simulations_access_to_live_history() {
    let mut g = board();
    for _ in 0..105 {
        g.checkpoint_priority_with_memory(One, None);
    }
    assert_eq!(99, g.priority_undo_depth());
    let mut copy = g.simulation_copy(SimulationKind::Rollout, true);
    assert!(!copy.undo_priority(One));
    copy.draw_cards(One, 1);
    assert_eq!(99, g.priority_undo_depth());
    g.set_undo_mode(UndoMode::SingleStep);
    g.checkpoint_priority(One);
    g.set_life_total(One, 15);
    g.checkpoint_priority(One);
    g.set_life_total(One, 13);
    g.checkpoint_priority(One);
    assert_eq!(1, g.priority_undo_depth());
    assert!(g.undo_priority(One));
    assert_eq!(15, g.player(One).life);
    assert!(!g.undo_priority(One));
    g.set_undo_mode(UndoMode::Off);
    g.checkpoint_priority(One);
    assert_eq!(Some("Undo is off"), g.undo_barrier_reason());
    assert!(g.mark_for_rollback().is_none());
}
#[test]
fn committed_choices_forward_barriers_and_failed_choices_preserve_history_and_cards() {
    let mut g = board();
    twice(&mut g, One);
    let cards = g.player(One).hand.len();
    let failure = g.with_entry_choices(&[], |copy| {
        copy.draw_cards(One, 1);
        Err::<(), _>("declined")
    });
    assert_eq!(Err("declined"), failure);
    assert!(g.can_undo_priority(One));
    assert_eq!(cards, g.player(One).hand.len());
    let mark = g.mark_for_rollback().unwrap();
    g.with_entry_choices(&[], |copy| {
        copy.set_life_total(One, 16);
        Ok(())
    })
    .unwrap();
    assert!(g.can_undo_priority(One));
    g.checkpoint_priority(One);
    assert!(g.undo_priority(One));
    assert_eq!(20, g.player(One).life);
    g.checkpoint_priority(One);
    g.with_entry_choices(&[], |copy| {
        copy.draw_cards(One, 1);
        Ok(())
    })
    .unwrap();
    assert_eq!(Some("Card drawn"), g.undo_barrier_reason());
    assert!(!g.undo_priority(One));
    assert!(mark.restore(&mut g));
    assert_eq!(cards, g.player(One).hand.len());
    assert_eq!(Some("An action was taken back"), g.undo_barrier_reason());
}
#[test]
fn hidden_cards_and_opposing_actions_end_history_but_a_pass_preserves_it() {
    let mut g = board();
    twice(&mut g, One);
    g.mill(Two, 1);
    assert_eq!(Some("Cards milled"), g.undo_barrier_reason());
    assert!(!g.can_undo_priority(One));
    twice(&mut g, One);
    g.advance().unwrap();
    assert_eq!(Some("Phase Begin."), g.undo_barrier_reason());
    let mut rng = board();
    twice(&mut rng, One);
    rng.shuffle_library(One);
    rng.checkpoint_priority(One);
    assert_eq!(Some("randomness used (5 draws)"), rng.undo_barrier_reason());
    assert_eq!(0, rng.priority_undo_depth());
    let mut g = board();
    twice(&mut g, Two);
    g.cast_main(0, Two).unwrap();
    assert!(!g.can_undo_priority(Two));
    assert_eq!(Some("Opponent acted"), g.undo_barrier_reason());
}
#[test]
fn direct_opposing_activation_and_seeing_an_opponents_hand_clear_priority_history() {
    let catalog = crate::catalog::Catalog::installed().unwrap();
    let mut opponent = Player::default();
    opponent.hand.push(parse_card(SHOCK).unwrap());
    opponent.put_in_play(parse_card(catalog.get("Prodigal Pyromancer").unwrap()).unwrap());
    opponent.battlefield[0].summoning_sick = false;
    let mut g = Game::new([Player::default(), opponent]);
    g.phase = Phase::Main1;
    twice(&mut g, One);
    assert!(g.remember_revealed_in_hand(One, Two, 1).is_err());
    assert!(g.can_undo_priority(One));
    g.remember_revealed_in_hand(One, Two, 0).unwrap();
    assert!(!g.can_undo_priority(One));
    twice(&mut g, One);
    let source = g.player(Two).battlefield[0].id;
    g.activate_damage(Two, source, Target::Player(One)).unwrap();
    assert!(!g.undo_priority(One));
    assert_eq!(Some("Opponent acted"), g.undo_barrier_reason());
    assert_eq!(1, g.stack_size());
}
#[test]
fn human_scry_surveil_and_library_search_prevent_rewinding_what_was_seen() {
    for (rule, reason) in [
        (LibrarySelection::Scry(1), "Scry"),
        (LibrarySelection::Surveil(1), "Surveil"),
        (
            LibrarySelection::Dig {
                look: 1,
                take: 1,
                graveyard: false,
            },
            "Information revealed",
        ),
    ] {
        let mut g = board();
        twice(&mut g, One);
        g.select_library(One, rule, None).unwrap();
        assert_eq!(Some(reason), g.undo_barrier_reason());
        assert!(!g.undo_priority(One));
    }
}
#[test]
fn memory_pressure_skips_a_checkpoint_and_lets_the_next_action_be_undone() {
    let mut g = board();
    twice(&mut g, One);
    let low = Some(UndoMemory {
        maximum: 512 << 20,
        available: 0,
    });
    for _ in 0..4 {
        g.checkpoint_priority_with_memory(One, low);
        assert_eq!(Some("Low memory"), g.undo_barrier_reason());
    }
    assert!(g.mark_for_rollback_with_memory(low).is_none());
    g.checkpoint_priority_with_memory(One, None);
    assert!(!g.can_undo_priority(One));
    g.set_life_total(One, 11);
    g.checkpoint_priority_with_memory(One, None);
    assert!(g.undo_priority(One));
    assert_eq!(20, g.player(One).life);
}
