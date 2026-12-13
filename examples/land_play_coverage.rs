//! Compare every non-activated land candidate in the original SpellAbilityPickerSimulationTest.
use forge_native::{
    catalog::Catalog,
    duel::{
        PositionScore, PriorityPlay, evaluate_simulation_candidate, parse_card,
        simulation_candidates,
    },
    game::{Game, Phase, Player, Seat::Two},
    state_evaluator::game_position,
};
use std::collections::BTreeMap;

struct Land<'a> {
    name: &'a str,
    before: PositionScore,
    scores: Vec<PositionScore>,
}

fn score(text: &str) -> Result<PositionScore, String> {
    let parse = |s: &str| {
        s.parse::<i64>()
            .map_err(|_| format!("invalid Java score {text}"))
    };
    let (value, available) = match text.split_once(" (available ") {
        Some((value, available)) => (
            value,
            available
                .strip_suffix(')')
                .ok_or_else(|| format!("invalid Java score {text}"))?,
        ),
        None => (text, text),
    };
    Ok(PositionScore {
        strategic: parse(value)?,
        available: parse(available)?,
    })
}

fn reference(log: &str) -> Result<Vec<Land<'_>>, String> {
    let mut lands = Vec::new();
    let mut current: Option<Land<'_>> = None;
    for line in log.lines() {
        if let Some(raw) = line.strip_prefix("Starting score: ") {
            if let Some(previous) = current.take() {
                lands.push(previous);
            }
            current = Some(Land {
                name: "",
                before: score(raw)?,
                scores: Vec::new(),
            });
        } else if let Some(record) = line.strip_prefix("sa: ") {
            let (host, raw) = record
                .rsplit_once(", value: ")
                .ok_or_else(|| format!("invalid Java candidate {record}"))?;
            let (name, id) = host
                .rsplit_once(" (")
                .ok_or_else(|| format!("missing physical card id {host}"))?;
            if id
                .strip_suffix(')')
                .is_none_or(|id| id.parse::<u64>().is_err())
            {
                return Err(format!("invalid physical card id {host}"));
            }
            let land = current
                .as_mut()
                .ok_or("Java candidate without a starting score")?;
            if !land.name.is_empty() && land.name != name {
                return Err(format!(
                    "unexpected Java candidate {name} for {}",
                    land.name
                ));
            }
            land.name = name;
            land.scores.push(score(raw)?);
        }
    }
    lands.extend(current);
    if lands.is_empty()
        || lands.iter().any(|l| {
            l.scores.is_empty() || l.scores.iter().any(|v| v.strategic <= l.before.strategic)
        })
    {
        return Err("missing or non-improving land play in Java reference".into());
    }
    Ok(lands)
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or("expected the original Java land-play log")?;
    let mut require_complete = false;
    let mut details = false;
    for arg in args {
        match arg.as_str() {
            "--require-complete" => require_complete = true,
            "--details" => details = true,
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    let log = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let lands = reference(&log)?;
    let total = lands.len();
    let candidates: usize = lands.iter().map(|l| l.scores.len()).sum();
    let db = Catalog::installed()?;
    let mut setup = Player::default();
    for name in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        let c = parse_card(db.get(name).ok_or("missing basic land")?)?;
        setup.put_in_play(c.clone());
        setup.library.push(c);
    }
    let mut rejected = BTreeMap::<String, usize>::new();
    let (mut compiled, mut validated, mut equal_scores) = (0, 0, 0);
    for mut land in lands {
        let script = db
            .get(land.name)
            .ok_or_else(|| format!("missing {}", land.name))?;
        let card = match parse_card(script) {
            Ok(c) => c,
            Err(e) => {
                if details {
                    println!("unsupported\t{}\t{e}", land.name);
                }
                *rejected.entry(e).or_default() += 1;
                continue;
            }
        };
        compiled += 1;
        let mut p = setup.clone();
        p.hand.push(card);
        // The Java fixture sets the active player without selecting a starting player.
        let mut game = Game::new([Player::default(), p]);
        game.active = Two;
        game.phase = Phase::Main1;
        let id = game.player(Two).hand[0]
            .game_id
            .ok_or("missing land identity")?;
        let before = game_position(&game, Two);
        let actions = simulation_candidates(&game, Two);
        // A physical land card may offer a different face or be cast as a spell.
        let scores: Option<Vec<_>> = actions
            .iter()
            .filter(|a| {
                a.card == id
                    && (a.action.land_play().is_some()
                        || matches!(
                            a.action,
                            PriorityPlay::CastMorph(_)
                                | PriorityPlay::Adventure { .. }
                                | PriorityPlay::Omen { .. }
                        ))
            })
            .map(|a| evaluate_simulation_candidate(&game, Two, a))
            .collect();
        let passes = scores.as_ref().is_some_and(|v| {
            v.len() == land.scores.len() && v.iter().all(|s| s.strategic > before.strategic)
        });
        validated += usize::from(passes);
        let mut scores = scores.unwrap_or_default();
        scores.sort_unstable_by_key(|s| (s.strategic, s.available));
        land.scores
            .sort_unstable_by_key(|s| (s.strategic, s.available));
        let exact = before == land.before && scores == land.scores;
        equal_scores += usize::from(exact);
        if !passes || details && !exact {
            println!(
                "{}\t{}\tJava {:?} -> {:?}\tRust {before:?} -> {:?}",
                if passes { "score" } else { "candidate" },
                land.name,
                land.before,
                land.scores,
                scores
            );
        }
    }
    println!(
        "{total} Java lands, {candidates} non-activated candidates; {compiled} lands compiled in Rust, {validated} meet the original score and candidate-count checks, {equal_scores} match the numerical scores."
    );
    let mut rejected: Vec<_> = rejected.into_iter().collect();
    rejected.sort_by_key(|(reason, n)| (std::cmp::Reverse(*n), reason.clone()));
    for (reason, count) in rejected.iter().take(10) {
        println!("{count:4}  {reason}");
    }
    if validated != compiled || equal_scores != compiled {
        return Err("supported land candidates differ from Java".into());
    }
    if require_complete && compiled != total {
        return Err("land-play port incomplete".into());
    }
    Ok(())
}
