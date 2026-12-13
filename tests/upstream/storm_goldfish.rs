use forge_native::{
    ai_timeout::{Sessions, with_deadline},
    deck::DeckList,
    duel::{AiPolicy, parse_card, play_ai_phase, prepare_deck_match_starting, read_deck_list_with},
    game::{
        GameEvent, Outcome,
        Seat::{One, Two},
    },
};
use std::time::{Duration, Instant};

fn setting<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[test]
fn goldfish() {
    let games = setting("FORGE_STORM_GAMES", 6u32);
    let max_turns = setting("FORGE_STORM_TURNS", 5usize);
    let first_seed = setting("FORGE_STORM_SEED", 4000i64);
    let timeout = Duration::from_secs(setting("FORGE_STORM_TIMEOUT", 120));
    let monte_carlo = setting("FORGE_STORM_MC", true);
    assert!(games > 0 && max_turns > 0 && !timeout.is_zero());

    let catalog = super::card_database();
    let storm = read_deck_list_with(
        include_str!("../../fixtures/decks/beseech_storm.dck"),
        |name| {
            parse_card(
                catalog
                    .get(name)
                    .ok_or_else(|| format!("unknown card {name}"))?,
            )
        },
    )
    .expect("all original Storm cards must compile");
    assert_eq!((storm.main.len(), storm.sideboard.len()), (60, 15));
    let plains = DeckList::new("Plains", vec![super::installed_card("Plains"); 60]);
    let policies = [
        AiPolicy {
            spell_search: monte_carlo.then(Default::default),
            ..Default::default()
        },
        AiPolicy::default(),
    ];
    let mut won_by_turn = vec![0u32; max_turns];
    let mut win_turns = 0usize;
    for index in 0..games {
        let seed = first_seed.wrapping_add(i64::from(index));
        let first = if seed % 2 == 0 { One } else { Two };
        let started = Instant::now();
        let deadline = started + timeout;
        let mut game = prepare_deck_match_starting(
            [storm.clone(), plains.clone()],
            seed as u64,
            policies,
            first,
        )
        .unwrap();
        game.observe_events(true);
        let sessions = Sessions::default();
        let mut own_turns = 0;
        let mut previous_turn = None;
        let mut trace = String::new();
        while game.outcome == Outcome::InProgress && Instant::now() < deadline {
            if game.active == One && previous_turn != Some(game.turn) {
                previous_turn = Some(game.turn);
                own_turns += 1;
                if own_turns > max_turns {
                    break;
                }
                trace.push_str(&format!(" | T{own_turns}:"));
            }
            let result = with_deadline(deadline, false, || {
                play_ai_phase(&mut game, &sessions, &policies, seed as u64)
            });
            if Instant::now() >= deadline {
                break;
            }
            result.unwrap_or_else(|error| {
                panic!(
                    "Storm game {index}, seed {seed}, turn {}: {error}",
                    game.turn
                )
            });
            for event in game.take_events() {
                let (prefix, id) = match event {
                    GameEvent::LandPlayed { player: One, card } => ("land ", card),
                    GameEvent::SpellCast { player: One, card } => ("", card),
                    _ => continue,
                };
                if let Some(card) = game.card_by_id(id) {
                    trace.push_str(&format!(" {prefix}{};", card.name));
                }
            }
        }
        let timed_out = Instant::now() >= deadline;
        let victory = !timed_out
            && game.outcome == Outcome::Win(One)
            && game.player(Two).life <= 0
            && (1..=max_turns).contains(&own_turns);
        let outcome = if victory {
            won_by_turn[own_turns - 1] += 1;
            win_turns += own_turns;
            format!("WON on own turn {own_turns}")
        } else if timed_out {
            "no win (timeout)".into()
        } else {
            "no win".into()
        };
        println!(
            "STORM-GAME g{index} seed={seed} {outcome} ms={}{trace}",
            started.elapsed().as_millis()
        );
    }
    let wins = won_by_turn.iter().sum::<u32>();
    assert!(wins <= games);
    let mut cumulative = 0;
    let by_turn: String = won_by_turn
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            cumulative += n;
            format!(" byTurn{}={cumulative}", i + 1)
        })
        .collect();
    let average = if wins == 0 {
        "-".into()
    } else {
        format!("{:.2}", win_turns as f64 / f64::from(wins))
    };
    println!(
        "STORM-SUMMARY games={games} mc={monte_carlo} wins={wins}{by_turn} avgWinTurn={average}"
    );
}
