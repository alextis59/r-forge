use super::*;
use forge_native::{
    ai_timeout::Sessions,
    duel::{AiPolicy, SpellSearchReason, main_cast_candidates, play_ai_phase, search_main_plays},
    monte_carlo::Config,
};
use std::time::{Duration, Instant};

fn deal(seed: u64, land: &str, list: &[(&str, usize)]) -> Player<'static> {
    let mut names: Vec<_> = list
        .iter()
        .flat_map(|&(n, count)| std::iter::repeat_n(n, count))
        .collect();
    let mut random = super::java_random::JavaRandom::new(seed);
    for end in (1..names.len()).rev() {
        let i = random.next(end as i32 + 1) as usize;
        names.swap(i, end);
    }
    let mut p = player();
    for _ in 0..2 {
        p.put_in_play(installed_card(land));
    }
    p.hand = names[..7].iter().map(|n| installed_card(n)).collect();
    p.library = names[7..].iter().rev().map(|n| installed_card(n)).collect();
    p
}

fn game(players: [Player<'static>; 2]) -> Game<'static> {
    let mut g = Game::with_starting_player(players, Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g
}

fn policies() -> [AiPolicy; 2] {
    [AiPolicy {
        spell_search: Some(Config::default()),
        ..Default::default()
    }; 2]
}

fn play_turns(g: &mut Game, limit: usize) -> usize {
    let sessions = Sessions::default();
    let mut turns = 0;
    while turns < limit && g.outcome == Outcome::InProgress {
        let active = g.active;
        while g.active == active && g.outcome == Outcome::InProgress {
            play_ai_phase(g, &sessions, &policies(), 42).unwrap();
        }
        turns += 1;
    }
    turns
}

fn matchup(players: [Player<'static>; 2]) {
    let mut g = game(players);
    let recorder = g.observe_searches();
    let errors = |g: &Game| [One, Two].map(|s| g.player(s).monte_carlo.errors());
    let before = errors(&g);
    let rollouts = |g: &Game| {
        [One, Two]
            .into_iter()
            .map(|s| g.player(s).monte_carlo.total_rollouts())
            .sum::<u64>()
    };
    let prior = rollouts(&g);
    assert!(play_turns(&mut g, 10) >= 1);
    let stats = recorder.snapshot();
    assert_eq!(errors(&g), before);
    assert_eq!(stats.failures, 0);
    assert!(rollouts(&g) > prior);
    assert!(stats.decisions > 0 && stats.decisions_with_rollouts > 0);
    assert_eq!(stats.rollouts, rollouts(&g) - prior);
}

#[test]
fn testRampAgainstAggro() {
    matchup([
        deal(
            51,
            "Forest",
            &[
                ("Forest", 15),
                ("Llanowar Elves", 4),
                ("Elvish Mystic", 4),
                ("Giant Spider", 5),
                ("Grizzly Bears", 4),
                ("Giant Growth", 4),
                ("Mind Stone", 4),
            ],
        ),
        deal(
            52,
            "Mountain",
            &[
                ("Mountain", 16),
                ("Goblin Guide", 4),
                ("Raging Goblin", 5),
                ("Hill Giant", 5),
                ("Shock", 5),
                ("Lightning Bolt", 5),
            ],
        ),
    ]);
}
#[test]
fn testWhiteTokensAgainstWhiteSweepers() {
    matchup([
        deal(
            61,
            "Plains",
            &[
                ("Plains", 16),
                ("Savannah Lions", 8),
                ("Raise the Alarm", 8),
                ("Healing Salve", 4),
                ("Pacifism", 4),
            ],
        ),
        deal(
            62,
            "Plains",
            &[
                ("Plains", 17),
                ("Wrath of God", 4),
                ("Serra Angel", 5),
                ("Pacifism", 5),
                ("Savannah Lions", 5),
                ("Healing Salve", 4),
            ],
        ),
    ]);
}
#[test]
fn testGreenMidrangeAgainstBurn() {
    matchup([
        deal(
            21,
            "Forest",
            &[
                ("Forest", 15),
                ("Grizzly Bears", 5),
                ("Giant Spider", 5),
                ("Llanowar Elves", 4),
                ("Giant Growth", 5),
                ("Ambush Viper", 4),
            ],
        ),
        deal(
            22,
            "Mountain",
            &[
                ("Mountain", 14),
                ("Lightning Bolt", 6),
                ("Shock", 6),
                ("Lava Spike", 4),
                ("Raging Goblin", 4),
                ("Goblin Guide", 4),
            ],
        ),
    ]);
}
#[test]
fn testBurnDeckGivesItsBurnToTheFaceWhenItWins() {
    let mut p = player();
    for _ in 0..3 {
        p.put_in_play(installed_card("Mountain"));
    }
    let names = std::iter::repeat_n("Mountain", 16).chain([
        "Lightning Bolt",
        "Lightning Bolt",
        "Shock",
        "Shock",
        "Goblin Guide",
        "Hill Giant",
    ]);
    p.library = names.map(installed_card).collect();
    p.library.reverse();
    p.hand = ["Lightning Bolt", "Shock"].map(installed_card).into();
    let mut q = player();
    q.life = 3;
    q.library = vec![installed_card("Island"); 12];
    let mut g = game([q, p]);
    let sessions = Sessions::default();
    while g.outcome == Outcome::InProgress && g.phase != Phase::End {
        play_ai_phase(&mut g, &sessions, &policies(), 42).unwrap();
    }
    assert_eq!(g.outcome, Outcome::Win(Two));
}

#[test]
fn testLethalBurnIsFoundAmongManyOtherPlays() {
    let mut p = player();
    for _ in 0..2 {
        p.put_in_play(installed_card("Mountain"));
    }
    p.hand = ["Lightning Bolt", "Raging Goblin", "Shock"]
        .map(installed_card)
        .into();
    p.library = vec![installed_card("Mountain"); 12];
    let mut q = player();
    q.life = 3;
    q.library.clone_from(&p.library);
    let g = game([q, p]);
    let cfg = Config::default();
    let mut plays = main_cast_candidates(&g, &cfg);
    assert!(plays.len() >= 2);
    let bolt = plays
        .iter()
        .position(|(source, _)| source.card_in(&g, Two).unwrap().name == "Lightning Bolt")
        .unwrap();
    plays.swap(0, bolt);
    let result = search_main_plays(&g, &plays, &cfg, 42).unwrap();
    assert_eq!(result.reason, SpellSearchReason::Wins);
    assert_eq!(result.action, Some(plays[0]));
    assert_eq!(result.samples, 1);
}

#[test]
fn testOriginalAndRefinedSamplingBothDecideValidlyWithinTheirBounds() {
    let mut p = player();
    for n in [
        "Island", "Island", "Island", "Island", "Mountain", "Mountain",
    ] {
        p.put_in_play(installed_card(n));
    }
    p.hand = [
        "Counterspell",
        "Divination",
        "Air Elemental",
        "Shock",
        "Runeclaw Bear",
    ]
    .map(installed_card)
    .into();
    let mut q = player();
    for _ in 0..2 {
        q.put_in_play(installed_card("Runeclaw Bear"));
    }
    for _ in 0..12 {
        p.library.extend(["Mountain", "Island"].map(installed_card));
        q.library
            .extend(["Runeclaw Bear", "Mountain"].map(installed_card));
    }
    q.hand.push(installed_card("Shock"));
    let g = game([q, p]);
    let before = format!("{:?}", [g.player(One), g.player(Two)]);
    let errors = g.player(Two).monte_carlo.errors();
    let refined = Config::default();
    let original = Config {
        pruning: false,
        extra_rounds: 0,
        category_hold: false,
        adaptive_playout: false,
        ..refined
    };
    let plays = main_cast_candidates(&g, &refined);
    assert!(!plays.is_empty());
    for cfg in [original, refined] {
        let start = Instant::now();
        let r = search_main_plays(&g, &plays, &cfg, 42).unwrap();
        assert!(r.samples > 0);
        if let Some((source, target)) = r.action {
            // Java checks the chosen SpellAbility identity. Forge may retarget that same ability.
            assert!(plays.iter().any(|(candidate, _)| *candidate == source));
            if let Some(chosen_target) = r.override_target {
                assert_eq!(target, chosen_target);
                assert!(g.can_pay_ai_spell(Two, source, target, g.ai_x_for(Two, source, target)));
            } else {
                assert!(plays.contains(&(source, target)));
            }
        }
        assert!(r.pruned < r.candidates_evaluated.max(1));
        if !cfg.pruning {
            assert_eq!(r.pruned, 0);
        }
        assert!(
            r.samples <= r.candidates_evaluated * (cfg.rollouts_per_candidate + cfg.extra_rounds)
        );
        if cfg.pruning {
            assert!(start.elapsed() < cfg.budget * 6 + Duration::from_secs(3));
        }
    }
    assert_eq!(g.player(Two).monte_carlo.errors(), errors);
    assert_eq!(format!("{:?}", [g.player(One), g.player(Two)]), before);
    assert_eq!(g.outcome, Outcome::InProgress);
}

fn aggro_control(seed: u64) -> [Player<'static>; 2] {
    [
        deal(
            seed,
            "Mountain",
            &[
                ("Mountain", 14),
                ("Goblin Guide", 4),
                ("Raging Goblin", 4),
                ("Lightning Bolt", 4),
                ("Shock", 4),
                ("Hill Giant", 4),
                ("Lava Spike", 4),
            ],
        ),
        deal(
            seed + 1,
            "Island",
            &[
                ("Island", 15),
                ("Counterspell", 4),
                ("Mana Leak", 4),
                ("Remand", 3),
                ("Divination", 4),
                ("Air Elemental", 4),
                ("Mulldrifter", 4),
            ],
        ),
    ]
}

#[test]
fn testRedAggroAgainstBlueControl() {
    matchup(aggro_control(11));
}

#[test]
fn testStatisticsDescribeARealGame() {
    let mut g = game(aggro_control(61));
    let recorder = g.observe_searches();
    play_turns(&mut g, 6);
    let s = recorder.snapshot();
    assert!(s.decisions > 0 && s.rollouts > 0);
    assert!(s.percentile(50.) <= s.percentile(95.));
    assert!(
        s.summary()
            .starts_with(&format!("FLATMC-STATS decisions={} ", s.decisions))
    );
}

#[test]
fn testBlueTempoAgainstBlackRemoval() {
    matchup([
        deal(
            41,
            "Island",
            &[
                ("Island", 15),
                ("Brineborn Cutthroat", 5),
                ("Vendilion Clique", 3),
                ("Remand", 4),
                ("Memory Lapse", 4),
                ("Merfolk of the Pearl Trident", 5),
                ("Opt", 4),
            ],
        ),
        deal(
            42,
            "Swamp",
            &[
                ("Swamp", 15),
                ("Terror", 5),
                ("Doom Blade", 5),
                ("Disfigure", 5),
                ("Vampire Nighthawk", 5),
                ("Gravedigger", 5),
            ],
        ),
    ]);
}
