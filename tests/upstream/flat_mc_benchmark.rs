use forge_native::{
    ai_profile::Profile,
    ai_timeout::{Sessions, with_deadline},
    deck::DeckList,
    duel::{AiPolicy, parse_card, play_ai_phase, prepare_deck_match_starting, read_deck_list_with},
    game::{Card, Outcome, Seat},
    monte_carlo::{Strength, statistics::StatisticsRecorder},
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn setting<T: std::str::FromStr>(name: &str, default: T) -> T {
    match std::env::var(name) {
        Ok(raw) => raw
            .parse()
            .unwrap_or_else(|_| panic!("invalid {name}: {raw}")),
        Err(std::env::VarError::NotPresent) => default,
        Err(error) => panic!("{name}: {error}"),
    }
}

fn arm(name: &str, profile: &Profile, fixed_budget: bool) -> AiPolicy {
    let strength = Strength {
        maximum: name == "MCmax",
        ..Default::default()
    };
    let mut policy = profile.policy(AiPolicy {
        strength,
        ..Default::default()
    });
    let mut search = profile.search_config();
    match name {
        "H" => {
            policy.spell_search = None;
            policy.attack_search = None;
            return policy;
        }
        "MCorig" => {
            search.pruning = false;
            search.category_hold = false;
            search.adaptive_playout = false;
            search.extra_rounds = 0;
            search.target_variants = 0;
        }
        "MCnoTV" => search.target_variants = 0,
        "MCnew" | "MCmax" => (),
        _ => panic!("unknown Flat Monte Carlo arm {name}"),
    }
    if fixed_budget {
        search.budget = Duration::from_secs(10);
        search.turn_budget = Duration::from_secs(60);
    }
    policy.strength = strength;
    policy.spell_search = Some(search);
    policy.attack_search =
        (policy.attack_search.is_some() || strength.searches_attacks()).then_some(search);
    policy
}

fn read_deck(file: &Path) -> DeckList<Card<'static>> {
    let text =
        std::fs::read_to_string(file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    let catalog = super::card_database();
    read_deck_list_with(&text, |name| {
        parse_card(
            catalog
                .get(name)
                .ok_or_else(|| format!("unknown card {name}"))?,
        )
        .map_err(|error| format!("{name}: {error}"))
    })
    .unwrap_or_else(|error| panic!("{}: {error}", file.display()))
}

fn play(
    decks: [DeckList<Card<'static>>; 2],
    policies: [AiPolicy; 2],
    seed: u64,
    timeout: Duration,
    recorder: &StatisticsRecorder,
) -> Result<(Outcome, u32, bool), &'static str> {
    let deadline = Instant::now() + timeout;
    let mut game = prepare_deck_match_starting(decks, seed, policies, Seat::One)?;
    game.record_searches_into(recorder);
    let sessions = Sessions::default();
    while game.outcome == Outcome::InProgress {
        if Instant::now() >= deadline {
            return Ok((Outcome::Draw, game.turn, true));
        }
        let result = with_deadline(deadline, false, || {
            play_ai_phase(&mut game, &sessions, &policies, seed)
        });
        if Instant::now() >= deadline {
            return Ok((Outcome::Draw, game.turn, true));
        }
        result?;
    }
    Ok((game.outcome, game.turn, false))
}

#[test]
fn benchmark() {
    let games = setting("FORGE_FLATMC_GAMES", 8u32);
    let timeout = Duration::from_secs(setting("FORGE_FLATMC_TIMEOUT", 150));
    let first_seed = setting("FORGE_FLATMC_SEED", 1000i64);
    let fixed_budget = setting("FORGE_FLATMC_BUDGET", String::new()) == "fixed";
    assert!(games > 0 && !timeout.is_zero());

    let arms = setting("FORGE_FLATMC_ARMS", "H,MCnew".to_owned());
    let names: Vec<_> = arms.split(',').map(str::trim).collect();
    let [a, b] = names.as_slice() else {
        panic!("expected two benchmark arms")
    };
    let profile = Profile::installed("Default").unwrap();
    let policies = [
        arm(a, &profile, fixed_budget),
        arm(b, &profile, fixed_budget),
    ];

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let decks = setting("FORGE_FLATMC_DECKS", String::new());
    let files: Vec<_> = if decks.is_empty() {
        vec![
            root.join("fixtures/decks/goblin_burn.dck"),
            root.join("fixtures/decks/graveyard_return.dck"),
        ]
    } else {
        decks.split(',').map(|file| file.trim().into()).collect()
    };
    assert!(
        files.len() >= 2 && files.len().is_multiple_of(2),
        "expected pairs of decks"
    );

    for pair in files.chunks_exact(2) {
        let decks = [read_deck(&pair[0]), read_deck(&pair[1])];
        let matchup = format!("{} vs {}", decks[0].name, decks[1].name);
        let recorder = StatisticsRecorder::default();
        let mut wins = [0; 2];
        let mut draws = 0;
        let mut timeouts = 0;
        let mut turns_total = 0u64;
        let started = Instant::now();
        for index in 0..games {
            let seat_swap = (index % 2) as usize;
            let deck_swap = (index / 2 % 2) as usize;
            let order = [seat_swap ^ deck_swap, 1 ^ seat_swap ^ deck_swap];
            let seed = first_seed.wrapping_add(i64::from(index)) as u64;
            let (outcome, turns, timed_out) = play(
                order.map(|idx| decks[idx].clone()),
                [policies[seat_swap], policies[1 ^ seat_swap]],
                seed,
                timeout,
                &recorder,
            )
            .unwrap_or_else(|error| panic!("{matchup} game {index}: {error}"));
            let winner = match outcome {
                Outcome::Win(seat) => {
                    let arm = seat as usize ^ seat_swap;
                    wins[arm] += 1;
                    names[arm]
                }
                Outcome::Draw => {
                    draws += 1;
                    "draw"
                }
                Outcome::InProgress => unreachable!("benchmark match ended without a result"),
            };
            timeouts += u32::from(timed_out);
            turns_total += u64::from(turns);
            println!("GAME {matchup} g{index} winner={winner} turns={turns}");
        }
        assert_eq!(wins.iter().sum::<u32>() + draws, games);
        println!(
            "MATCHUP {matchup} {a}={} {b}={} draws={draws} games={games} avgTurns={:.2} totalMs={} timeouts={timeouts}",
            wins[0],
            wins[1],
            turns_total as f64 / f64::from(games),
            started.elapsed().as_millis(),
        );
        println!("{}", recorder.snapshot().summary());
    }
}
