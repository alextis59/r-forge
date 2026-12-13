//! Read Forge network logs without running the game or loading the card catalog.
use regex::{Captures, Regex};
use std::{
    collections::BTreeSet,
    fmt::Write,
    fs::{self, File},
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    sync::LazyLock,
};

struct Patterns {
    packet: Regex,
    encoded: Regex,
    saturation: Regex,
    winner: Regex,
    result: Regex,
    turn: Regex,
    players: Regex,
    deck: Regex,
    mismatch: Regex,
    mismatch_detail: Regex,
    completed: Regex,
    errors: Regex,
    warning: Regex,
    timeout: Regex,
    noise: Regex,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let pattern = |value| Regex::new(value).expect("fixed log pattern");
    Patterns {
        packet: pattern(
            r"\[DeltaSync\] Packet #\d+: Delta=(\d+) bytes, FullState=(\d+) bytes, Savings=-?\d+%(?:, StateOnlyDelta=(\d+) bytes, StateOnlyFull=(\d+) bytes)?",
        ),
        encoded: pattern(r"Encoded (\d+) bytes \(compressed\)"),
        saturation: pattern(
            r"recovered after (\d+)\.(\d+)s outbound buffer saturation \((\d+) server sends\)",
        ),
        winner: pattern(
            r"(?i)\[GAME EVENT\] Game outcome: winner = (.+)|(.+) has won the game|winner=([^,\s]+)",
        ),
        result: pattern(r"RESULT:(SUCCESS|FAILURE):(\d+):(\d+):(\d+)"),
        turn: pattern(r"Turn (\d+)"),
        players: pattern(r"(?i)Players:\s*([2-4])\b|player count\D*([2-4])\b|\b([2-4])-player"),
        deck: pattern(
            r"(?i)deck=(.+?),\s*ready=|deck\s+pre-loaded:\s*(.+)\)\s*$|(?:deck(?:\s+loaded)?:|with deck:|Sending deck:|Client deck loaded:)\s*(.+?)(?:\s*\(|$)",
        ),
        mismatch: pattern(r"(?i)checksum mismatch|desync"),
        mismatch_detail: pattern(
            r"CHECKSUM MISMATCH!\s+Server=(-?\d+),\s+Client=(-?\d+)\s+at\s+seq=(\d+)",
        ),
        completed: pattern(r"Game completed|game finished|Game COMPLETED|isGameOver.*true"),
        errors: pattern(r"(?i)\[ERROR\]|\bERROR\b:|exception"),
        warning: pattern(r"(?i)\[WARN\]|WARN:|WARNING:|Unknown protocol method|Non-serializable"),
        timeout: pattern(r"(?i)timeout|timed out|time limit exceeded"),
        noise: pattern(
            r"(?i)sun\.misc\.Unsafe|io\.netty|illegal reflective access|illegal access operations|please consider reporting|netty.*reflective|Epoll\.isAvailable",
        ),
    }
});

#[derive(Default)]
struct Metrics {
    finished: bool,
    turns: u64,
    winner: Option<String>,
    players: Option<u64>,
    commander: bool,
    send_errors: u64,
    sampled_checksums: u64,
    mismatch: bool,
    mismatch_details: Vec<ChecksumFault>,
    delta_frames: u64,
    delta_bytes: u64,
    full_bytes: u64,
    state_delta: u64,
    state_full: u64,
    encoded_frames: u64,
    encoded_bytes: u64,
    saturation_count: u64,
    saturation_ms: u64,
    saturation_sends: u64,
    decks: BTreeSet<String>,
    errors: Vec<String>,
    warnings: Vec<String>,
    timed_out: bool,
}

struct ChecksumFault {
    line: usize,
    sequence: u64,
    server: i32,
    client: i32,
    server_breakdown: Option<String>,
    client_breakdown: Option<String>,
}

fn capture_number(captures: &Captures<'_>, index: usize) -> Option<u64> {
    captures.get(index)?.as_str().parse().ok()
}

fn value(captures: &Captures<'_>, mut positions: impl Iterator<Item = usize>) -> String {
    positions
        .find_map(|index| captures.get(index))
        .expect("at least one matched group")
        .as_str()
        .trim()
        .to_owned()
}

fn read_log(path: &Path) -> io::Result<Metrics> {
    let patterns = &*PATTERNS;
    let mut metrics = Metrics {
        commander: path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().contains("-cmdr")),
        ..Default::default()
    };
    let mut reader = BufReader::new(File::open(path)?);
    let mut buffer = Vec::new();
    let mut numbered_turn = 0;
    let mut batch_turns = 0;
    let mut line_number = 0usize;
    let mut last_server_breakdown = None::<(usize, String)>;
    while reader.read_until(b'\n', &mut buffer)? > 0 {
        line_number += 1;
        let line = String::from_utf8_lossy(&buffer);
        let line = line.trim_end();
        batch_turns += line.matches("GameEventTurnBegan").count() as u64;
        if let Some(packet) = patterns.packet.captures(line) {
            if let (Some(delta), Some(full)) =
                (capture_number(&packet, 1), capture_number(&packet, 2))
            {
                metrics.delta_frames += 1;
                metrics.delta_bytes = metrics.delta_bytes.saturating_add(delta);
                metrics.full_bytes = metrics.full_bytes.saturating_add(full);
                metrics.state_delta = metrics
                    .state_delta
                    .saturating_add(capture_number(&packet, 3).unwrap_or(delta));
                metrics.state_full = metrics
                    .state_full
                    .saturating_add(capture_number(&packet, 4).unwrap_or(full));
            }
        } else if let Some(bytes) = patterns
            .encoded
            .captures(line)
            .and_then(|capture| capture_number(&capture, 1))
        {
            metrics.encoded_frames += 1;
            metrics.encoded_bytes = metrics.encoded_bytes.saturating_add(bytes);
        } else if let Some(saturation) = patterns.saturation.captures(line) {
            if let (Some(seconds), Some(tenths), Some(sends)) = (
                capture_number(&saturation, 1),
                capture_number(&saturation, 2),
                capture_number(&saturation, 3),
            ) {
                metrics.saturation_count += 1;
                metrics.saturation_ms = metrics.saturation_ms.saturating_add(
                    seconds
                        .saturating_mul(1000)
                        .saturating_add(tenths.saturating_mul(100)),
                );
                metrics.saturation_sends = metrics.saturation_sends.saturating_add(sends);
            }
        } else if let Some(result) = patterns.result.captures(line) {
            metrics.finished = &result[1] == "SUCCESS";
            metrics.players = capture_number(&result, 2);
            metrics.turns = capture_number(&result, 3).unwrap_or_default();
            metrics.send_errors = capture_number(&result, 4).unwrap_or_default();
        } else if let Some(winner) = patterns.winner.captures(line) {
            metrics.winner = Some(value(&winner, 1..=3));
            metrics.finished = true;
        } else if patterns.completed.is_match(line) {
            metrics.finished = true;
        } else if line.contains("[DeltaSync] Sampled checksum for seq=") {
            metrics.sampled_checksums += 1;
        } else if patterns.mismatch.is_match(line) {
            metrics.mismatch = true;
            if let Some(fields) = patterns.mismatch_detail.captures(line)
                && let (Some(sequence), Ok(server), Ok(client)) = (
                    capture_number(&fields, 3),
                    fields[1].parse(),
                    fields[2].parse(),
                )
            {
                let server_breakdown = last_server_breakdown
                    .as_ref()
                    .filter(|(number, _)| line_number - number <= 40)
                    .map(|(_, data)| data.clone());
                metrics.mismatch_details.push(ChecksumFault {
                    line: line_number,
                    sequence,
                    server,
                    client,
                    server_breakdown,
                    client_breakdown: None,
                });
            }
        } else if let Some((_, data)) = line.split_once("Server breakdown:") {
            let data = data.trim();
            if let Some(fault) = metrics.mismatch_details.last_mut()
                && line_number - fault.line < 30
                && fault.server_breakdown.is_none()
            {
                fault.server_breakdown = Some(data.to_owned());
            }
            last_server_breakdown = Some((line_number, data.to_owned()));
        } else if let Some((_, data)) = line.split_once("Client breakdown:") {
            if let Some(fault) = metrics.mismatch_details.last_mut()
                && line_number - fault.line < 30
            {
                fault.client_breakdown = Some(data.trim().to_owned());
            }
        } else {
            if let Some(turn) = patterns
                .turn
                .captures(line)
                .and_then(|turn| capture_number(&turn, 1))
            {
                numbered_turn = numbered_turn.max(turn);
            }
            if let Some(players) = patterns.players.captures(line) {
                metrics.players = (1..=3).find_map(|index| capture_number(&players, index));
            } else if line.contains("Applied Commander variant") {
                metrics.commander = true;
            } else if let Some(deck) = patterns.deck.captures(line) {
                metrics.decks.insert(value(&deck, 1..=3));
            } else if !patterns.noise.is_match(line) {
                if patterns.errors.is_match(line) && !line.contains("[DeltaSync]") {
                    metrics.timed_out |= patterns.timeout.is_match(line);
                    metrics.errors.push(line.chars().take(400).collect());
                } else if patterns.warning.is_match(line) {
                    metrics.warnings.push(line.chars().take(400).collect());
                }
            }
        }
        buffer.clear();
    }
    if numbered_turn > 0 {
        metrics.turns = numbered_turn;
    } else if batch_turns > 0 {
        metrics.turns = batch_turns;
    }
    Ok(metrics)
}

fn collect_directory(path: &Path, recursive: bool, files: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries = fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_unstable_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_file()
            && path.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("log") || ext.eq_ignore_ascii_case("txt")
            })
        {
            files.push(path);
        } else if kind.is_dir() && recursive {
            collect_directory(&path, true, files)?;
        }
    }
    Ok(())
}

fn savings(delta: u64, full: u64) -> f64 {
    if full == 0 {
        0.0
    } else {
        100.0 * (1.0 - delta as f64 / full as f64)
    }
}

fn cell(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`")
        .replace('<', "&lt;")
}

fn render(logs: &[(PathBuf, Metrics)]) -> String {
    let mut report = String::from("## Network Log Analysis Results\n\n");
    let count = |filter: fn(&Metrics) -> bool| logs.iter().filter(|(_, row)| filter(row)).count();
    let total = |field: fn(&Metrics) -> u64| {
        logs.iter()
            .map(|(_, row)| field(row))
            .fold(0u64, u64::saturating_add)
    };
    let completed = count(|row| row.finished);
    let failed = count(|row| !row.finished && !row.timed_out && !row.errors.is_empty());
    let decks: BTreeSet<_> = logs.iter().flat_map(|(_, row)| &row.decks).collect();
    writeln!(report, "### Game Completion\n\n| Total | Completed | Incomplete | Failed |\n|---|---|---|---|\n| {} | {completed} | {} | {failed} |\n", logs.len(), logs.len() - completed - failed).unwrap();
    if !decks.is_empty() {
        writeln!(report, "**Unique Decks Used:** {}\n", decks.len()).unwrap();
    }
    writeln!(report, "### Data Integrity\n\n| Checksum Mismatches (games) | Total Mismatches | Errors (games) | Warnings (games) |\n|---|---|---|---|\n| {} | {} | {} | {} |\n", count(|row| row.mismatch), total(|row| row.mismatch_details.len() as u64), count(|row| !row.errors.is_empty()), count(|row| !row.warnings.is_empty())).unwrap();
    writeln!(report, "### Network Performance\n\n| Metric | Value |\n|---|---|\n| Total Turns | {} |\n| Large Messages (>20KB) | {} |\n| Large Message Traffic (bytes) | {} |\n| Saturation Episodes | {} |\n| Total Saturation Duration (ms) | {} |\n| Server Sends During Saturation | {} |\n| Total Send Errors | {} |\n", total(|row| row.turns), total(|row| row.encoded_frames), total(|row| row.encoded_bytes), total(|row| row.saturation_count), total(|row| row.saturation_ms), total(|row| row.saturation_sends), total(|row| row.send_errors)).unwrap();
    let delta = total(|row| row.delta_bytes);
    let full = total(|row| row.full_bytes);
    let state_delta = total(|row| row.state_delta);
    let state_full = total(|row| row.state_full);
    if full > 0 {
        writeln!(report, "### Delta Sync Bandwidth\n\n| Metric | Total bytes |\n|---|---|\n| Delta | {delta} |\n| Delta state only | {state_delta} |\n| FullState | {full} |\n| FullState state only | {state_full} |\n\n**Savings (overall):** {:.1}%\n\n**Savings (state only):** {:.1}%\n\nDelta packets: {}\n\nSampled checksums: {}\n", savings(delta, full), savings(state_delta, state_full), total(|row| row.delta_frames), total(|row| row.sampled_checksums)).unwrap();
    }
    report.push_str("### Games\n\n| File | Players | Format | Status | Turns | Winner |\n|---|---|---|---|---|---|\n");
    for (path, row) in logs {
        let format = if row.commander {
            "Commander"
        } else {
            "Constructed"
        };
        let status = if row.finished {
            "Completed"
        } else if row.timed_out {
            "Timeout"
        } else if row.errors.is_empty() {
            "Incomplete"
        } else {
            "Failed"
        };
        let players = row
            .players
            .map(|players| players.to_string())
            .unwrap_or_default();
        writeln!(
            report,
            "| {} | {players} | {format} | {status} | {} | {} |",
            cell(&path.display().to_string()),
            row.turns,
            cell(row.winner.as_deref().unwrap_or(""))
        )
        .unwrap();
    }
    for (path, row) in logs.iter().filter(|(_, row)| {
        !row.errors.is_empty() || !row.warnings.is_empty() || !row.mismatch_details.is_empty()
    }) {
        writeln!(report, "\n#### {}\n", cell(&path.display().to_string())).unwrap();
        for error in row.errors.iter().chain(&row.warnings) {
            writeln!(report, "- {}", cell(error)).unwrap();
        }
        for fault in &row.mismatch_details {
            writeln!(
                report,
                "- Checksum mismatch at sequence {} (server {}, client {})",
                fault.sequence, fault.server, fault.client
            )
            .unwrap();
            if let Some(server) = &fault.server_breakdown {
                writeln!(report, "  - Server breakdown {}", cell(server)).unwrap();
            }
            if let Some(client) = &fault.client_breakdown {
                writeln!(report, "  - Client breakdown {}", cell(client)).unwrap();
            }
        }
    }
    report
}

pub fn run(args: &[String]) -> Result<PathBuf, String> {
    let mut recursive = false;
    let mut output = None;
    let mut paths = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-r" => recursive = true,
            "-o" => output = Some(PathBuf::from(args.next().ok_or("-o needs an output path")?)),
            path => paths.push(Path::new(path)),
        }
    }
    let mut files = Vec::new();
    for path in paths {
        match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() => files.push(path.to_owned()),
            Ok(metadata) if metadata.is_dir() => collect_directory(path, recursive, &mut files)
                .map_err(|error| format!("{}: {error}", path.display()))?,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                eprintln!("Skipping missing path {}", path.display())
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    let first = files
        .first()
        .ok_or("usage: forge-native --analyze-net-log [-r] [-o REPORT] LOG_OR_DIRECTORY ...")?;
    let output = output.unwrap_or_else(|| first.with_file_name("network-log-analysis.md"));
    let destination = output.canonicalize().ok();
    let logs = files
        .into_iter()
        .map(|path| {
            if destination.is_some() && path.canonicalize().ok() == destination {
                return Err(format!("report would overwrite {}", path.display()));
            }
            let metrics =
                read_log(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            Ok((path, metrics))
        })
        .collect::<Result<Vec<_>, String>>()?;
    fs::write(&output, render(&logs)).map_err(|error| format!("{}: {error}", output.display()))?;
    Ok(output)
}
