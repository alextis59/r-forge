use forge_native::{
    duel::{parse_card, play, read_deck},
    game::*,
};
use std::collections::HashMap;
const HELIX: &str = include_str!("../fixtures/cards/lightning_helix.txt");
const BEAR: &str = include_str!("../fixtures/cards/grizzly_bears.txt");
const MOUNTAIN: &str = include_str!("../fixtures/cards/mountain.txt");
const PLAINS: &str = include_str!("../fixtures/cards/plains.txt");
const BITER: &str = include_str!("../fixtures/cards/ankle_biter.txt");
use Seat::{One, Two};

#[test]
fn two_troves_require_one_available_attacker_even_when_attacking_is_a_bad_trade() {
    use forge_native::{
        catalog::Catalog,
        duel::{choose_attackers, search_attacks},
        monte_carlo::Config,
    };
    let db = Catalog::installed().unwrap();
    let card = |n: &str| parse_card(db.get(n).unwrap()).unwrap();
    let mut attacker = Player::default();
    for _ in 0..2 {
        attacker.put_in_play(card("Grizzly Bears"));
    }
    let mut defender = Player::default();
    for name in [
        "Trove of Temptation",
        "Trove of Temptation",
        "Craw Wurm",
        "Craw Wurm",
    ] {
        defender.put_in_play(card(name));
    }
    for b in &mut attacker.battlefield {
        b.summoning_sick = false;
    }
    let mut g = Game::new([attacker.clone(), defender.clone()]);
    g.phase = Phase::Combat;
    let choice = choose_attackers(&g, One);
    assert_eq!(choice.len(), 1);
    g.clone().declare_attackers(&choice, |_| true).unwrap();
    let rollout = search_attacks(&g, &Config::default(), 42).unwrap();
    assert!(!rollout.attackers.is_empty());
    g.clone()
        .declare_attackers(&rollout.attackers, |_| true)
        .unwrap();
    attacker.battlefield[0].tapped = true;
    attacker.battlefield[1].summoning_sick = true;
    let mut g = Game::new([attacker, defender]);
    g.phase = Phase::Combat;
    assert!(choose_attackers(&g, One).is_empty());
    g.declare_attackers(&[], |_| true).unwrap();
}

#[test]
fn defensive_removal_checks_blockers_and_target_survival_and_runs_during_a_normal_combat() {
    use forge_native::{
        ai_timeout::Sessions,
        duel::{AiPolicy, choose_priority_play, play_ai_phase},
    };
    let db = forge_native::catalog::Catalog::installed().unwrap();
    let card = |n: &str| parse_card(db.get(n).unwrap()).unwrap();
    for (attacker, blocker, spell, life, expected) in [
        ("Hill Giant", None, "Doom Blade", 3, true),
        ("Hill Giant", None, "Doom Blade", 4, false),
        ("Hill Giant", Some("Grizzly Bears"), "Doom Blade", 3, false),
        (
            "Air Elemental",
            Some("Grizzly Bears"),
            "Doom Blade",
            3,
            true,
        ),
        ("Hill Giant", None, "Shock", 3, false),
    ] {
        let (mut a, mut d) = (Player::default(), Player::default());
        a.put_in_play(card(attacker));
        a.battlefield[0].summoning_sick = false;
        d.life = life;
        if let Some(name) = blocker {
            d.put_in_play(card(name));
        }
        let land = if spell == "Shock" {
            "Mountain"
        } else {
            "Swamp"
        };
        d.put_in_play(card(land));
        d.put_in_play(card(land));
        d.hand.push(card(spell));
        let mut game = Game::new([a, d]);
        game.phase = Phase::Combat;
        let mut declared = game.clone();
        declared.declare_attackers(&[0], |_| true).unwrap();
        assert_eq!(
            choose_priority_play(&mut declared, Two, AiPolicy::default()).is_some(),
            expected,
            "{attacker}/{blocker:?}/{spell}/{life}"
        );
        if expected && blocker.is_none() {
            play_ai_phase(
                &mut game,
                &Sessions::default(),
                &[AiPolicy::default(); 2],
                42,
            )
            .unwrap();
            assert_eq!(game.outcome, Outcome::InProgress);
            assert_eq!(game.player(Two).life, life);
            assert_eq!(game.player(One).graveyard[0].name, attacker);
            assert_eq!(game.player(Two).graveyard[0].name, spell);
        }
    }
}

#[test]
fn chained_spells_recheck_target_identity_and_fizzle_without_gaining_life() {
    let mut a = Player::default();
    let mut b = Player::default();
    a.hand
        .extend(std::iter::repeat_n(parse_card(HELIX).unwrap(), 2));
    b.put_in_play(parse_card(BEAR).unwrap());
    b.put_in_play(parse_card(BEAR).unwrap());
    let target = Target::Creature {
        controller: Two,
        id: b.battlefield[0].id,
    };
    let mut game = Game::new([a, b]);
    game.cast_without_paying(One, 0, target).unwrap();
    game.cast_without_paying(One, 0, target).unwrap();
    game.resolve_top().unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).battlefield.len(), 1);
    assert_eq!(game.player(Two).graveyard.len(), 1);
    assert_eq!(game.player(One).graveyard.len(), 2);
    assert_eq!(game.player(One).life, 23);
}
#[test]
fn illegal_target_leaves_the_card_and_payment_available() {
    let mut a = Player::default();
    a.hand.push(parse_card(HELIX).unwrap());
    for script in [PLAINS, MOUNTAIN] {
        a.put_in_play(parse_card(script).unwrap());
    }
    let mut g = Game::new([a, Player::default()]);
    g.advance().unwrap();
    assert!(
        g.cast_main(
            0,
            Target::Creature {
                controller: Two,
                id: 99
            }
        )
        .is_err()
    );
    assert!(g.player(One).battlefield.iter().all(|p| !p.tapped));
    assert_eq!(g.player(One).hand.len(), 1);
    g.cast_main(0, Two).unwrap();
    assert!(g.player(One).battlefield.iter().all(|p| p.tapped));
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 17);
}
#[test]
fn combat_rejects_illegal_declarations_before_applying_any_damage() {
    let mut a = Player::default();
    let mut b = Player::default();
    a.put_in_play(parse_card(include_str!("../fixtures/cards/abyssal_persecutor.txt")).unwrap());
    b.put_in_play(parse_card(BITER).unwrap());
    let mut g = Game::new([a, b]);
    g.advance().unwrap();
    g.advance().unwrap();
    assert!(g.combat(&[(0, None), (0, None)]).is_err());
    assert!(g.combat(&[(0, Some(0))]).is_err());
    assert_eq!(g.player(Two).life, 20);
    assert!(!g.player(One).battlefield[0].tapped);
    g.combat(&[(0, None)]).unwrap();
    assert_eq!(g.player(Two).life, 14);
}
#[test]
fn deck_metadata_and_unknown_scripts() {
    let card = parse_card(BEAR).unwrap();
    let catalog = HashMap::from([(card.name, card)]);
    assert_eq!(
        read_deck("[main]\n7 Grizzly Bears+|10E|[268]", &catalog)
            .unwrap()
            .len(),
        7
    );
    assert!(read_deck("[main]\n7 Missing", &catalog).is_err());
    assert_eq!(
        parse_card(&format!("{BEAR}\nK:Modular:3"))
            .unwrap()
            .modular_instances(),
        1
    );
    assert!(parse_card(&format!("{BEAR}\nK:Modular:invalid")).is_err());
    assert!(parse_card(&format!("{BEAR}\nK:Recover:1 G")).is_err());
    assert!(parse_card(&HELIX.replace("NumDmg$ 3", "NumDmg$ 3 | Exile$ True")).is_err());
    assert!(
        parse_card(&HELIX.replace("LifeAmount$ 3", "LifeAmount$ 3 | SubAbility$ DBGainLife"))
            .is_err()
    );
}
#[test]
fn seeded_duels_are_repeatable_and_close_with_an_outcome() {
    let deck = |land, creature| {
        let mut cards = vec![parse_card(land).unwrap(); 17];
        cards.extend(vec![parse_card(creature).unwrap(); 23]);
        cards
    };
    let decks = [
        deck(PLAINS, include_str!("../fixtures/cards/savannah_lions.txt")),
        deck(include_str!("../fixtures/cards/forest.txt"), BEAR),
    ];
    for seed in 0..100 {
        let (outcome, turns) = play(decks.clone(), seed).unwrap();
        assert_ne!(outcome, Outcome::InProgress);
        assert!(turns <= 70);
        assert_eq!(play(decks.clone(), seed).unwrap(), (outcome, turns));
    }
}

#[test]
fn cleanup_discards_only_the_ending_players_excess_hand() {
    let mut first = Player::default();
    let mut second = Player::default();
    first.hand = vec![parse_card(BEAR).unwrap(); 9];
    second.hand = vec![parse_card(PLAINS).unwrap(); 8];
    let mut game = Game::new([first, second]);
    while game.turn == 1 {
        game.advance().unwrap();
    }
    assert_eq!(game.player(One).hand.len(), 7);
    assert_eq!(game.player(One).graveyard.len(), 2);
    assert_eq!(game.player(Two).hand.len(), 8);
    assert!(game.player(Two).graveyard.is_empty());
}

const KNIGHT: &str = include_str!("../fixtures/cards/youthful_knight.txt");
const ACE: &str = include_str!("../fixtures/cards/fencing_ace.txt");
const SLAG: &str = include_str!("../fixtures/cards/engulfing_slagwurm.txt");
const MYR: &str = include_str!("../fixtures/cards/darksteel_myr.txt");
fn combat_with<'a>(attackers: &[&'a str], blockers: &[&'a str]) -> Game<'a> {
    let mut a = Player::default();
    let mut b = Player::default();
    for s in attackers {
        a.put_in_play(parse_card(s).unwrap());
    }
    for s in blockers {
        b.put_in_play(parse_card(s).unwrap());
    }
    let mut game = Game::new([a, b]);
    game.advance().unwrap();
    game.advance().unwrap();
    game
}
#[test]
fn first_strike_removes_dead_before_regular_damage_and_double_strike_counts_both_steps() {
    let mut g = combat_with(&[KNIGHT, ACE], &[BEAR]);
    g.combat(&[(0, Some(0)), (1, None)]).unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert!(g.player(Two).battlefield.is_empty());
    let mut g = combat_with(&[ACE], &[BITER]);
    g.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(One).battlefield.len(), 1);
}
#[test]
fn engulfing_triggers_resolve_for_each_creature_before_damage() {
    let mut g = combat_with(&[SLAG, BEAR], &[BEAR, BEAR]);
    g.combat_groups(&[
        Attack {
            attacker: 0,
            blockers: vec![0, 1],
        },
        Attack {
            attacker: 1,
            blockers: vec![],
        },
    ])
    .unwrap();
    assert_eq!(g.player(One).life, 24);
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(Two).graveyard.len(), 2);
    let mut g = combat_with(&[BEAR], &[SLAG]);
    g.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(g.player(Two).life, 22);
    assert_eq!(g.player(One).graveyard.len(), 1);
}
#[test]
fn trample_and_deathtouch_assign_lethal_across_blockers() {
    let script = format!(
        "{}\nK:Trample\nK:Deathtouch",
        include_str!("../fixtures/cards/craw_wurm.txt")
    );
    let mut g = combat_with(&[&script], &[MYR, BEAR]);
    g.combat_groups(&[Attack {
        attacker: 0,
        blockers: vec![0, 1],
    }])
    .unwrap();
    assert_eq!(g.player(Two).life, 16);
    assert_eq!(g.player(Two).battlefield.len(), 1);
    assert_eq!(g.player(Two).battlefield[0].card.name, "Darksteel Myr");
}
#[test]
fn menace_rejects_an_illegal_group_before_tapping_or_firing_triggers() {
    let script = format!("{SLAG}\nK:Menace");
    let mut g = combat_with(&[&script], &[BEAR, BEAR]);
    assert!(g.combat(&[(0, Some(0))]).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    assert_eq!(g.player(One).life, 20);
    g.combat_groups(&[Attack {
        attacker: 0,
        blockers: vec![0, 1],
    }])
    .unwrap();
}
#[test]
fn a_mana_creature_can_pay_after_untapping_on_its_controllers_next_turn() {
    let forest = parse_card(include_str!("../fixtures/cards/forest.txt")).unwrap();
    let mut a = Player::default();
    let mut b = Player::default();
    a.library.push(forest.clone());
    b.library.push(forest.clone());
    a.put_in_play(forest);
    a.hand
        .push(parse_card(include_str!("../fixtures/cards/llanowar_elves.txt")).unwrap());
    a.hand.push(parse_card(BEAR).unwrap());
    let mut g = Game::new([a, b]);
    g.advance().unwrap();
    g.cast_main(0, Two).unwrap();
    g.resolve_top().unwrap();
    assert!(g.cast_main(0, Two).is_err());
    while g.turn != 3 || g.phase != Phase::Main1 {
        g.advance().unwrap();
    }
    g.cast_main(0, Two).unwrap();
    assert!(g.player(One).battlefield.iter().all(|p| p.tapped));
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 3);
}
#[test]
fn winning_with_a_main_phase_spell_completes_the_duel() {
    let land = parse_card(MOUNTAIN).unwrap();
    let shock = parse_card(include_str!("../fixtures/cards/shock.txt")).unwrap();
    let mut deck = vec![land; 15];
    deck.extend(vec![shock; 25]);
    let opponents = vec![parse_card(PLAINS).unwrap(); 40];
    let (outcome, turns) = play([deck, opponents], 99).unwrap();
    assert_eq!(outcome, Outcome::Win(One));
    assert!(turns < 50);
}
#[test]
fn lure_can_reassign_a_flyer_to_make_a_legal_double_block() {
    use forge_native::duel::complete_required_blocks;
    let elf = include_str!("../fixtures/cards/taunting_elf.txt");
    let flying = format!("{elf}\nK:Flying");
    let menace = format!("{elf}\nK:Menace");
    let angel = include_str!("../fixtures/cards/serra_angel.txt");
    let mut g = combat_with(&[&flying, &menace], &[angel, angel, BEAR]);
    let mut groups = [
        Attack {
            attacker: 0,
            blockers: vec![0, 1],
        },
        Attack {
            attacker: 1,
            blockers: vec![],
        },
    ];
    assert!(g.combat_groups(&groups).is_err());
    complete_required_blocks(&g, One, &mut groups).unwrap();
    assert_eq!(groups.iter().map(|g| g.blockers.len()).sum::<usize>(), 3);
    assert_ne!(groups[1].blockers.len(), 1);
    g.combat_groups(&groups).unwrap();
}
#[test]
fn tax_is_paid_once_per_attacker_only_after_the_whole_declaration_is_legal() {
    const JUG: &str = include_str!("../fixtures/cards/juggernaut.txt");
    const TAX: &str = include_str!("../fixtures/cards/propaganda.txt");
    const WALL: &str = include_str!("../fixtures/cards/wall_of_stone.txt");
    let mut g = combat_with(&[JUG, PLAINS, PLAINS], &[TAX, WALL]);
    assert!(g.combat(&[(0, Some(1))]).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.combat(&[(0, None)]).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert_eq!(g.player(Two).life, 15);
}
#[test]
fn a_winning_spell_precedes_a_more_expensive_permanent_without_tapping_real_sources() {
    let mut a = Player::default();
    let mut b = Player::default();
    b.life = 3;
    a.hand
        .push(parse_card(include_str!("../fixtures/cards/hill_giant.txt")).unwrap());
    a.hand
        .push(parse_card(include_str!("../fixtures/cards/lightning_bolt.txt")).unwrap());
    for _ in 0..4 {
        a.put_in_play(parse_card(MOUNTAIN).unwrap());
    }
    let mut g = Game::new([a, b]);
    g.advance().unwrap();
    assert_eq!(forge_native::duel::choose_main_spell(&g), Some(1));
    assert_eq!(g.player(Two).life, 3);
    assert_eq!(g.player(One).hand.len(), 2);
    assert!(g.player(One).battlefield.iter().all(|p| !p.tapped));
}
#[test]
fn paired_rollouts_keep_the_original_hands_libraries_and_combat_intact() {
    use forge_native::{duel::search_attacks, monte_carlo::Config};
    let mut a = Player::default();
    let mut b = Player::default();
    a.put_in_play(parse_card(BEAR).unwrap());
    b.hand.push(parse_card(HELIX).unwrap());
    a.library = vec![parse_card(PLAINS).unwrap(); 10];
    b.library = vec![parse_card(MOUNTAIN).unwrap(); 10];
    let mut game = Game::new([a, b]);
    game.advance().unwrap();
    game.advance().unwrap();
    let mut copy = game.sample_hidden_for(One, 12);
    let copy_mark = copy.mark_for_rollback();
    assert!(!game.rollback_to(copy_mark));
    let mut plain_copy = game.clone();
    let live_mark = game.mark_for_rollback();
    assert!(!plain_copy.rollback_to(live_mark));
    let older = game.mark_for_rollback();
    let recent = game.mark_for_rollback();
    assert!(game.rollback_to(recent));
    assert!(game.rollback_to(older));
    let result = search_attacks(&game, &Config::default().maximized(), 33).unwrap();
    assert!(result.samples >= 4);
    assert_eq!(
        result,
        search_attacks(&game, &Config::default().maximized(), 33).unwrap()
    );
    assert_eq!(game.player(Two).hand, [parse_card(HELIX).unwrap()]);
    assert_eq!(
        game.player(Two).library,
        vec![parse_card(MOUNTAIN).unwrap(); 10]
    );
    assert!(!game.player(One).battlefield[0].tapped);
    assert_eq!(game.phase, Phase::Combat);
}

#[test]
fn color_protection_prevents_damage_blocks_targets_and_colored_equipment() {
    let db = forge_native::catalog::Catalog::installed().unwrap();
    let c = |name| parse_card(db.get(name).unwrap()).unwrap();
    let mut p = Player::default();
    p.put_in_play(c("Black Knight"));
    let colored_equipment = db
        .get("Bonesplitter")
        .unwrap()
        .replace("ManaCost:1", "ManaCost:W");
    p.put_in_play(parse_card(&colored_equipment).unwrap());
    p.put_in_play(c("Plains"));
    let mut q = Player::default();
    q.put_in_play(c("Siege Mastodon"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let knight = g.player(One).battlefield[0].id;
    let equipment = g.player(One).battlefield[1].id;
    assert!(g.equip(equipment, knight).is_err());
    let mut target = Target::None;
    let body = Target::Creature {
        controller: One,
        id: knight,
    };
    assert!(!g.aim_spell(Two, &c("Lightning Helix"), &mut target, body));
    assert!(g.aim_spell(Two, &c("Lightning Bolt"), &mut target, body));
    g.phase = Phase::Combat;
    assert!(g.combat(&[(0, Some(0))]).is_err()); // a white Mastodon cannot block the Knight
    g.active = Two;
    g.combat(&[(0, Some(0))]).unwrap(); // the Knight can block the white Mastodon
    assert_eq!(g.player(One).battlefield[0].marked_damage(), 0);
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 2);
}
#[test]
fn protection_applies_to_untargeted_damage_and_wrath_still_destroys_protected_creatures() {
    let db = forge_native::catalog::Catalog::installed().unwrap();
    let c = |name| parse_card(db.get(name).unwrap()).unwrap();
    let mut ai = Player::default();
    for n in ["Crypt Rats", "Swamp", "Darksteel Myr", "Kitchen Finks"] {
        ai.put_in_play(c(n));
    }
    ai.hand.push(c("Wrath of God"));
    let mut foe = Player::default();
    foe.put_in_play(c("White Knight"));
    foe.put_in_play(c("Black Knight"));
    let mut g = Game::new([ai, foe]);
    g.phase = Phase::Main1;
    g.activate_black_sweep(One, g.player(One).battlefield[0].id, 1)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 0);
    assert_eq!(g.player(Two).battlefield[1].marked_damage(), 1);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(Two).battlefield.is_empty());
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Darksteel Myr")
    );
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Kitchen Finks" && b.power_toughness() == Some((2, 1)))
    );
}
#[test]
fn rollout_budget_is_shared_within_a_turn_and_isolated_by_player_and_game_copy() {
    use forge_native::monte_carlo::{Config, DecisionOutcome, Strength};
    use std::time::Duration;
    let mut g = Game::new([Player::default(), Player::default()]);
    let cfg = Config {
        budget: Duration::from_millis(80),
        turn_budget: Duration::from_millis(100),
        ..Default::default()
    };
    let budget = |g: &Game, s| {
        g.player(s)
            .monte_carlo
            .config(g.turn, cfg, Strength::default())
            .map(|c| c.budget)
    };
    g.record_search(One, DecisionOutcome::Completed, Duration::from_millis(70));
    assert_eq!(budget(&g, One), Some(Duration::from_millis(30)));
    assert_eq!(budget(&g, Two), Some(cfg.budget));
    let mut copy = g.clone();
    copy.record_search(One, DecisionOutcome::Completed, Duration::from_millis(40));
    assert_eq!(budget(&copy, One), None);
    assert_eq!(budget(&g, One), Some(Duration::from_millis(30)));
    copy.turn += 1;
    assert_eq!(budget(&copy, One), Some(cfg.budget));
}

#[test]
fn profile_values_drive_search_and_fall_back_to_the_released_defaults() {
    use forge_native::{
        ai_profile::{Profile, defaults},
        duel::AiPolicy,
    };
    let p = Profile::parse("FLAT_MC_ENABLED=TrUe\nFLAT_MC_ATTACK=true\nFLAT_MC_MAX_CANDIDATES=99\nFLAT_MC_ROLLOUTS_PER_CANDIDATE=oops\nFLAT_MC_DECISION_BUDGET_MS=\nFLAT_MC_TARGET_VARIANTS=-1\n").unwrap();
    let ai = p.policy(AiPolicy::default());
    let cfg = ai.spell_search.unwrap();
    assert!(ai.attack_search.is_some());
    assert_eq!(cfg.max_candidates, 8);
    assert_eq!(
        cfg.rollouts_per_candidate,
        defaults()["FLAT_MC_ROLLOUTS_PER_CANDIDATE"]
            .parse::<usize>()
            .unwrap()
    );
    assert_eq!(
        cfg.budget.as_millis(),
        defaults()["FLAT_MC_DECISION_BUDGET_MS"]
            .parse::<u128>()
            .unwrap()
    );
    assert_eq!(cfg.target_variants, 0);
    assert!(Profile::parse("UNKNOWN_PROPERTY=23").is_err());
    assert!(Profile::installed("../Default").is_err());
    assert!(Profile::installed("no-such-profile").is_err());
    let disabled = Profile::parse("FLAT_MC_ENABLED=false").unwrap().policy(ai);
    assert!(disabled.spell_search.is_none() && disabled.attack_search.is_none());
    assert!(
        Profile::installed("Hard")
            .unwrap()
            .policy(AiPolicy::default())
            .spell_search
            .is_some()
    );
}

#[test]
fn storm_counts_both_players_preserves_the_trigger_and_gives_copies_independent_targets() {
    let db = forge_native::catalog::Catalog::installed().unwrap();
    let c = |name| parse_card(db.get(name).unwrap()).unwrap();
    let mut ai = Player::default();
    ai.hand = vec![c("Dark Ritual"), c("Grapeshot")];
    ai.put_in_play(c("Swamp"));
    ai.put_in_play(c("Mountain"));
    let mut foe = Player::default();
    foe.hand = vec![c("Shock"), c("Counterspell"), c("Counterspell")];
    let mut g = Game::new([ai, foe]);
    g.advance().unwrap();
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).mana_pool, [4; 3]);
    g.cast_without_paying(Two, 0, One).unwrap();
    g.resolve_top().unwrap();
    g.cast_from(CastFrom::Hand(0), Two).unwrap();
    let original = g.top_spell_id().unwrap();
    assert_eq!((g.storm_count(), g.stack_size()), (3, 2));
    // Counter the original while its cast trigger is still waiting. Copies retain its characteristics.
    g.cast_without_paying(Two, 0, Target::Spell(original))
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.resolve_storm_targets(&[Two.into()]).is_err());
    assert!(
        g.resolve_storm_targets(&[Two.into(), Target::None])
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_storm_targets(&[One.into(), Two.into()]).unwrap();
    let copy = g.top_spell_id().unwrap();
    assert_ne!(copy, original);
    g.cast_without_paying(Two, 0, Target::Spell(copy)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        (g.storm_count(), g.player(One).life, g.player(Two).life),
        (5, 17, 20)
    );
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .filter(|c| c.name == "Grapeshot")
            .count(),
        1
    );
    while g.turn == 1 {
        g.advance().unwrap();
    }
    assert_eq!(g.storm_count(), 0);
}

#[test]
fn mana_spells_check_threshold_at_resolution_and_storm_token_copies_do_not_cast_again() {
    let db = forge_native::catalog::Catalog::installed().unwrap();
    let c = |name| parse_card(db.get(name).unwrap()).unwrap();
    for (graveyard, amount) in [(6, 3), (7, 5)] {
        let mut p = Player::default();
        p.graveyard = vec![c("Mountain"); graveyard];
        p.hand = vec![c("Cabal Ritual"), c("Empty the Warrens")];
        let mut g = Game::new([p, Player::default()]);
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).mana_pool, vec![4; amount]);
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.storm_count(), 2);
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|p| p.card.is_token)
                .count(),
            4
        );
        assert_eq!(g.player(One).graveyard.len(), graveyard + 2);
    }
}

#[test]
fn ritual_ai_spends_a_card_to_cast_a_followup_in_the_appropriate_main_phase() {
    use forge_native::duel::{AiPolicy, main_phase_with_limit};
    let db = forge_native::catalog::Catalog::installed().unwrap();
    let c = |n| parse_card(db.get(n).unwrap()).unwrap();
    for payoff in [false, true] {
        let mut p = Player::default();
        p.put_in_play(c("Swamp"));
        p.put_in_play(c("Swamp"));
        p.hand.push(c("Dark Ritual"));
        if payoff {
            p.hand.push(c("Hill Giant"));
        } // A red creature cannot use this two-Swamp hand.
        let mut game = Game::new([p, Player::default()]);
        game.phase = Phase::Main2;
        main_phase_with_limit(&mut game, AiPolicy::default(), 2).unwrap();
        assert!(
            game.player(One)
                .hand
                .iter()
                .any(|c| c.name == "Dark Ritual")
        );
    }
    let mut p = Player::default();
    p.put_in_play(c("Swamp"));
    p.hand = vec![c("Dark Ritual"), c("Scathe Zombies")];
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    main_phase_with_limit(&mut game, AiPolicy::default(), 2).unwrap();
    assert_eq!(game.player(One).hand.len(), 2);
    game.phase = Phase::Main2;
    main_phase_with_limit(&mut game, AiPolicy::default(), 2).unwrap();
    assert!(game.player(One).hand.is_empty());
    assert_eq!(
        game.player(One).battlefield.last().unwrap().card.name,
        "Scathe Zombies"
    );
}
