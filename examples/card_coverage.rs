use forge_native::{catalog::Catalog, duel::parse_card};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
    process::ExitCode,
};

/// Count each printed script once per operation even when multiple faces or abilities use it.
fn operations(script: &str) -> BTreeSet<(&str, &str)> {
    let mut keys = BTreeSet::new();
    for line in script.lines().map(str::trim) {
        let Some((field, value)) = line.split_once(':') else {
            continue;
        };
        if field == "K" {
            keys.insert(("keyword", value.split(':').next().unwrap_or(value).trim()));
            continue;
        }
        let clause = if field == "SVar" {
            let Some((_, body)) = value.split_once(':') else {
                continue;
            };
            body
        } else {
            value
        };
        let Some((key, value)) = clause.split('|').next().and_then(|f| f.split_once('$')) else {
            continue;
        };
        let kind = match (field, key.trim()) {
            ("A" | "SVar", "AB" | "SP" | "DB") => "ability",
            ("T", "Mode") => "trigger",
            ("R", "Event") => "replacement",
            ("S", "Mode") => "static",
            _ => continue,
        };
        keys.insert((kind, value.trim()));
    }
    keys
}

fn main() -> Result<ExitCode, String> {
    let mut rules = false;
    let mut stickers = false;
    let mut require_complete = false;
    for flag in std::env::args().skip(1) {
        match flag.as_str() {
            "--rules" => rules = true,
            "--stickers" => stickers = true,
            "--require-complete" => require_complete = true,
            _ => return Err(format!("unknown card coverage option: {flag}")),
        }
    }
    let catalog = Catalog::installed()?;
    let mut accepted = 0;
    let mut reasons = BTreeMap::new();
    let mut features: BTreeMap<_, (usize, usize)> = BTreeMap::new();
    for script in catalog.scripts() {
        let compiled = match parse_card(script) {
            Ok(_) => {
                accepted += 1;
                true
            }
            Err(error) => {
                *reasons.entry(error).or_insert(0) += 1;
                false
            }
        };
        if rules {
            for key in operations(script) {
                let (seen, complete_scripts) = features.entry(key).or_default();
                *seen += 1;
                *complete_scripts += usize::from(compiled);
            }
        }
    }
    let total = catalog.script_count();
    if rules {
        let mut out = io::BufWriter::new(io::stdout().lock());
        writeln!(out, "category\toperation\tscripts\tcompiled\trejected")
            .map_err(|e| e.to_string())?;
        for ((kind, key), (seen, pass)) in features {
            writeln!(out, "{kind}\t{key}\t{seen}\t{pass}\t{}", seen - pass)
                .map_err(|e| e.to_string())?;
        }
        out.flush().map_err(|e| e.to_string())?;
    } else {
        println!(
            "{accepted} of {total} card scripts compiled; {} rejected",
            total - accepted
        );
        let mut reasons: Vec<_> = reasons.into_iter().collect();
        reasons.sort_by(|(a, n), (b, m)| m.cmp(n).then(a.cmp(b)));
        for (reason, n) in reasons.iter().take(20) {
            println!("{n:5}  {reason}");
        }
    }
    if stickers {
        let mut sheets = catalog.sticker_sheets().collect::<Result<Vec<_>, _>>()?;
        sheets.sort_by_key(|s| s.name);
        let mut abilities = 0;
        let mut supported = 0;
        let mut playable = 0;
        let mut out = io::BufWriter::new(io::stdout().lock());
        writeln!(out, "sheet\tslot\tability\texecutable").map_err(|e| e.to_string())?;
        for sheet in &sheets {
            playable += usize::from(sheet.stickers.iter().all(|s| s.supported()));
            for sticker in sheet
                .stickers
                .iter()
                .filter(|s| s.kind == forge_native::sticker::Kind::Ability)
            {
                let ready = sticker.supported();
                abilities += 1;
                supported += usize::from(ready);
                writeln!(
                    out,
                    "{}\t{}\t{}\t{ready}",
                    sheet.name,
                    sticker.slot,
                    sticker.description()
                )
                .map_err(|e| e.to_string())?;
            }
        }
        writeln!(out,"{supported} of {abilities} ability stickers executable; {playable} of {} sheets playable",sheets.len()).map_err(|e|e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
    }
    Ok(if require_complete && accepted != total {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
