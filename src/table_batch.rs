use forge_native::{
    catalog::Catalog,
    game::{
        Outcome, PlayerResult, Seat,
        table_match::{self, Mode},
    },
};
use serde::Serialize;
use std::{
    io::{self, Write},
    path::Path,
};

const USAGE: &str = "usage: forge-native --table-batch DECK_A DECK_B DECK_C [DECK_D] [--two-headed-giant] [--games=N] [--seed=N]";

#[derive(Serialize)]
struct MatchResult {
    seed: u64,
    first: Seat,
    outcome: Outcome,
    turns: u32,
    players: Vec<PlayerResult>,
}

#[derive(Serialize)]
struct Report {
    mode: &'static str,
    decks: Vec<String>,
    wins: Vec<usize>,
    draws: usize,
    total_turns: u64,
    games: Vec<MatchResult>,
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut paths = Vec::new();
    let mut games = 1u32;
    let mut seed = 1u64;
    let mut giant = false;
    for arg in args {
        if let Some(value) = arg.strip_prefix("--games=") {
            games = value.parse().map_err(|_| "invalid game count")?;
        } else if let Some(value) = arg.strip_prefix("--seed=") {
            seed = value.parse().map_err(|_| "invalid seed")?;
        } else if arg == "--two-headed-giant" {
            giant = true;
        } else if arg.starts_with("--") {
            return Err(format!("unknown table batch option {arg}"));
        } else {
            paths.push(Path::new(arg));
        }
    }
    if !(3..=4).contains(&paths.len()) || (giant && paths.len() != 4) || games == 0 {
        return Err(USAGE.into());
    }
    let mode = if giant {
        Mode::TwoHeadedGiant([0, 0, 1, 1])
    } else {
        Mode::FreeForAll
    };
    let catalog = Catalog::installed()?;
    let decks = paths
        .into_iter()
        .map(|path| super::network_batch::read_named_deck(&catalog, path))
        .collect::<Result<Vec<_>, _>>()?;
    let mut report = Report {
        mode: if giant {
            "two_headed_giant"
        } else {
            "free_for_all"
        },
        decks: decks.iter().map(|deck| deck.name.clone()).collect(),
        wins: vec![0; decks.len()],
        draws: 0,
        total_turns: 0,
        games: Vec::new(),
    };
    for index in 0..games {
        let seed = seed.wrapping_add(u64::from(index));
        let first = if giant {
            [Seat::One, Seat::Three][index as usize % 2]
        } else {
            Seat::ALL[index as usize % decks.len()]
        };
        let game = table_match::play(decks.clone(), first, seed, mode)
            .map_err(|problem| format!("game {} at seed {seed}: {problem}", index + 1))?;
        let players: Vec<_> = game
            .seats()
            .iter()
            .map(|&seat| game.player_result(seat).expect("seated player"))
            .collect();
        for (wins, result) in report.wins.iter_mut().zip(&players) {
            *wins += usize::from(*result == PlayerResult::Won);
        }
        report.draws += usize::from(game.outcome == Outcome::Draw);
        report.total_turns += u64::from(game.turn);
        report.games.push(MatchResult {
            seed,
            first,
            outcome: game.outcome,
            turns: game.turn,
            players,
        });
    }
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, &report).map_err(|err| err.to_string())?;
    output.write_all(b"\n").map_err(|err| err.to_string())
}
