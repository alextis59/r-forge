use forge_native::{
    catalog::Catalog,
    deck::DeckList,
    duel::{AiPolicy, parse_card, read_deck_list_with},
    game::{Card, Outcome, Seat, table_match},
    netplay::harness::{
        Harness, MatchResult, Observer,
        schedule::{Format, Game, Schedule},
    },
};
use serde::{Deserialize, Serialize};
use std::{
    cell::OnceCell,
    env, fs,
    io::{self, Read, Write},
    num::NonZeroUsize,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const USAGE: &str = "usage: forge-native --network-batch DECK_A DECK_B [DECK_C [DECK_D]] [--commander-decks DECK_A DECK_B [DECK_C [DECK_D]]] [--sequential | --jobs=N] [--2p-games=N] [--3p-games=N] [--4p-games=N] [--commander-percent=N] [--seed=N] [--timeout-ms=N]";

struct Options {
    schedule: Schedule,
    constructed: Vec<PathBuf>,
    commander: Option<Vec<PathBuf>>,
    parallelism: Option<NonZeroUsize>,
    timeout: Duration,
}

impl Options {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut flags = args.iter().peekable();
        let mut options = Self {
            schedule: Schedule::default(),
            constructed: deck_arguments(&mut flags).ok_or(USAGE)?,
            commander: None,
            parallelism: NonZeroUsize::new(10),
            timeout: Harness::default().timeout,
        };
        while let Some(flag) = flags.next() {
            match flag.as_str() {
                "--sequential" => options.parallelism = None,
                "--commander-decks" => {
                    options.commander = Some(
                        deck_arguments(&mut flags)
                            .ok_or("--commander-decks needs two to four paths")?,
                    );
                }
                _ => {
                    let (key, value) = flag
                        .split_once('=')
                        .ok_or_else(|| format!("unknown batch option {flag}"))?;
                    let invalid = || format!("invalid value for {key}");
                    match key {
                        "--jobs" => {
                            options.parallelism = Some(value.parse().map_err(|_| invalid())?)
                        }
                        "--2p-games" => {
                            options.schedule.games[0] = value.parse().map_err(|_| invalid())?
                        }
                        "--3p-games" => {
                            options.schedule.games[1] = value.parse().map_err(|_| invalid())?
                        }
                        "--4p-games" => {
                            options.schedule.games[2] = value.parse().map_err(|_| invalid())?
                        }
                        "--commander-percent" => {
                            options.schedule.commander_percent =
                                value.parse().map_err(|_| invalid())?
                        }
                        "--seed" => options.schedule.seed = value.parse().map_err(|_| invalid())?,
                        "--timeout-ms" => {
                            options.timeout =
                                Duration::from_millis(value.parse().map_err(|_| invalid())?)
                        }
                        _ => return Err(format!("unknown batch option {key}")),
                    }
                }
            }
        }
        Ok(options)
    }

    fn deck_paths(&self, format: Format) -> Option<&[PathBuf]> {
        match format {
            Format::Constructed => Some(&self.constructed),
            Format::Commander => self.commander.as_deref(),
        }
    }
}

fn deck_arguments<'a>(
    args: &mut std::iter::Peekable<impl Iterator<Item = &'a String>>,
) -> Option<Vec<PathBuf>> {
    let paths: Vec<_> = std::iter::from_fn(|| args.next_if(|arg| !arg.starts_with("--")))
        .take(4)
        .map(PathBuf::from)
        .collect();
    (paths.len() >= 2).then_some(paths)
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum GameRun {
    Completed {
        worker_pid: u32,
        result: MatchResult,
    },
    Failed {
        message: String,
    },
    TimedOut {
        message: String,
    },
}

impl GameRun {
    fn error(error: io::Error) -> Self {
        let message = error.to_string();
        if error.kind() == io::ErrorKind::TimedOut {
            Self::TimedOut { message }
        } else {
            Self::Failed { message }
        }
    }

    fn missing_commander_decks() -> Self {
        Self::Failed {
            message: "supply two Commander decks with --commander-decks".into(),
        }
    }
}

#[derive(Serialize)]
struct Entry {
    #[serde(flatten)]
    game: Game,
    #[serde(flatten)]
    run: GameRun,
}

#[derive(Serialize)]
struct BatchReport {
    mode: &'static str,
    completed: usize,
    entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct WorkerRequest {
    paths: Vec<PathBuf>,
    format: Format,
    players: u8,
    seed: u64,
    timeout: Duration,
}

pub fn run(args: &[String]) -> Result<(), String> {
    let options = Options::parse(args)?;
    let games = options.schedule.plan()?;
    let (mode, entries) = match options.parallelism {
        Some(jobs) => ("parallel", run_parallel(&options, &games, jobs)?),
        None => ("sequential", run_sequential(&options, &games)),
    };
    let completed = entries
        .iter()
        .filter(|entry| matches!(entry.run, GameRun::Completed { .. }))
        .count();
    write_json(&BatchReport {
        mode,
        completed,
        entries,
    })
}

pub fn run_worker() -> Result<(), String> {
    let work: WorkerRequest =
        serde_json::from_reader(io::stdin().lock()).map_err(|err| err.to_string())?;
    let result = match Catalog::installed().and_then(|catalog| {
        let decks = read_decks(&catalog, &work.paths, work.format)?;
        Ok(play(&decks, work.players, work.seed, work.timeout))
    }) {
        Ok(result) => result,
        Err(message) => GameRun::Failed { message },
    };
    write_json(&result)
}

fn write_json<T: Serialize>(value: &T) -> Result<(), String> {
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, value).map_err(|err| err.to_string())?;
    output.write_all(b"\n").map_err(|err| err.to_string())
}

fn read_decks<'a>(
    catalog: &'a Catalog,
    paths: &[PathBuf],
    format: Format,
) -> Result<Vec<DeckList<Card<'a>>>, String> {
    paths
        .iter()
        .map(|path| {
            let deck = read_named_deck(catalog, path)?;
            let commander = !deck.commanders.is_empty();
            if commander != (format == Format::Commander) {
                return Err(format!(
                    "{}: deck does not match the scheduled {format:?} format",
                    path.display()
                ));
            }
            Ok(deck)
        })
        .collect()
}

pub(crate) fn read_named_deck<'a>(
    catalog: &'a Catalog,
    path: &Path,
) -> Result<DeckList<Card<'a>>, String> {
    let load = || {
        let contents = fs::read_to_string(path).map_err(|err| err.to_string())?;
        let mut deck = read_deck_list_with(&contents, |name| {
            parse_card(
                catalog
                    .get(name)
                    .ok_or_else(|| format!("unknown card {name}"))?,
            )
        })?;
        if deck.name.is_empty() {
            deck.name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        }
        Ok(deck)
    };
    load().map_err(|err: String| format!("{}: {err}", path.display()))
}

fn play(decks: &[DeckList<Card<'_>>], players: u8, seed: u64, timeout: Duration) -> GameRun {
    let harness = Harness {
        observer: Observer::Tcp,
        timeout,
        ..Default::default()
    };
    let result = match (players, decks) {
        (2, [a, b, ..]) => harness.run([a.clone(), b.clone()], [AiPolicy::default(); 2], seed),
        (3 | 4, [_, _, ..]) => harness.run_table(
            decks
                .iter()
                .cycle()
                .take(usize::from(players))
                .cloned()
                .collect(),
            Seat::ALL[(seed % u64::from(players)) as usize],
            seed,
            table_match::Mode::FreeForAll,
        ),
        _ => {
            return GameRun::Failed {
                message: "invalid match roster".into(),
            };
        }
    };
    match result {
        Ok(result) if result.verified_deltas != 0 && result.outcome != Outcome::InProgress => {
            GameRun::Completed {
                worker_pid: std::process::id(),
                result,
            }
        }
        Ok(_) => GameRun::Failed {
            message: "the observer received no verified game deltas".into(),
        },
        Err(error) => GameRun::error(error),
    }
}

fn run_sequential(options: &Options, games: &[Game]) -> Vec<Entry> {
    let mut cached = [None, None];
    let catalog = OnceCell::new();
    games
        .iter()
        .copied()
        .map(|game| {
            let run = if let Some(paths) = options.deck_paths(game.format) {
                let stored = catalog.get_or_init(Catalog::installed);
                let index = usize::from(game.format == Format::Commander);
                let decks = cached[index].get_or_insert_with(|| {
                    read_decks(stored.as_ref().map_err(Clone::clone)?, paths, game.format)
                });
                match decks.as_ref() {
                    Ok(decks) => play(decks, game.players, game.seed, options.timeout),
                    Err(message) => GameRun::Failed {
                        message: message.clone(),
                    },
                }
            } else {
                GameRun::missing_commander_decks()
            };
            Entry { game, run }
        })
        .collect()
}

fn run_parallel(
    options: &Options,
    games: &[Game],
    jobs: NonZeroUsize,
) -> Result<Vec<Entry>, String> {
    let program = env::current_exe().map_err(|err| err.to_string())?;
    let mut entries = Vec::with_capacity(games.len());
    for batch in games.chunks(jobs.get()) {
        thread::scope(|scope| {
            let pending = batch
                .iter()
                .copied()
                .map(|game| {
                    let program = &program;
                    scope.spawn(move || {
                        let run = if let Some(paths) = options.deck_paths(game.format) {
                            let work = WorkerRequest {
                                paths: paths.to_vec(),
                                format: game.format,
                                players: game.players,
                                seed: game.seed,
                                timeout: options.timeout,
                            };
                            run_child(program, &work).unwrap_or_else(GameRun::error)
                        } else {
                            GameRun::missing_commander_decks()
                        };
                        Entry { game, run }
                    })
                })
                .collect::<Vec<_>>();
            for (game, job) in batch.iter().copied().zip(pending) {
                entries.push(job.join().unwrap_or_else(|_| Entry {
                    game,
                    run: GameRun::Failed {
                        message: "batch monitor panicked".into(),
                    },
                }));
            }
        });
    }
    Ok(entries)
}

fn run_child(program: &Path, work: &WorkerRequest) -> io::Result<GameRun> {
    let started = Instant::now();
    let request = serde_json::to_vec(work)?;
    let mut child = Command::new(program)
        .arg("--network-batch-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child.stdout.take().expect("piped worker output");
    let sent = child
        .stdin
        .take()
        .expect("piped worker input")
        .write_all(&request);
    if let Err(error) = sent {
        stop_child(&mut child);
        return Err(error);
    }
    let output = thread::scope(|scope| {
        let response = scope.spawn(|| {
            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes)?;
            Ok::<_, io::Error>(bytes)
        });
        let status = wait_child(&mut child, started, work.timeout);
        if status.is_err() {
            stop_child(&mut child);
        }
        let bytes = response
            .join()
            .map_err(|_| io::Error::other("batch output reader panicked"))?;
        let exit = status?;
        if !exit.success() {
            return Err(io::Error::other(format!("match worker exited with {exit}")));
        }
        bytes
    })?;
    serde_json::from_slice(&output).map_err(io::Error::from)
}

fn wait_child(child: &mut Child, started: Instant, timeout: Duration) -> io::Result<ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "match worker exceeded its timeout",
            ));
        }
        thread::sleep(remaining.min(Duration::from_millis(5)));
    }
}

fn stop_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}
