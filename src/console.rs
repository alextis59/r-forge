use forge_native::{ai_profile::Profile, catalog::Catalog, duel::parse_card, startup::Desktop};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
};

const SIM_USAGE: &str = "usage: forge-native sim -d DECK_A.dck DECK_B.dck [-D DIR] [-n GAMES] [-s SEED] [-a PROFILE_A [PROFILE_B]] [-mc on|max|off] [-q]";

pub(super) fn generate_deck(args: &[String]) -> Result<(), String> {
    use forge_native::{
        deck::{
            DeckList,
            generation::{Options, generate},
        },
        mana::Color,
        printing::PrintDb,
    };
    let [size, seed, colors @ ..] = args else {
        return Err("usage: forge-native --generate-deck SIZE SEED COLOR [COLOR ...]".into());
    };
    let size = size.parse().map_err(|_| "invalid deck size")?;
    let seed = seed.parse().map_err(|_| "invalid seed")?;
    let colors = colors
        .iter()
        .map(|name| {
            Ok(match name.to_ascii_lowercase().as_str() {
                "w" | "white" => Some(Color::White),
                "u" | "blue" => Some(Color::Blue),
                "b" | "black" => Some(Color::Black),
                "r" | "red" => Some(Color::Red),
                "g" | "green" => Some(Color::Green),
                "random" => None,
                _ => return Err(format!("unknown deck color {name}")),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let catalog = Catalog::installed()?;
    let prints = PrintDb::installed(&catalog)?;
    let deck = generate(&catalog, &prints, Options::new(&colors, size, seed), |_| {
        true
    })?;
    let deck = DeckList::new(
        deck.name,
        deck.main.into_iter().map(|card| card.request()).collect(),
    );
    print!("{}", deck.to_dck(String::as_str));
    Ok(())
}

pub(super) fn simulate(args: &[String]) -> Result<(), String> {
    println!("Simulation mode");
    let Some(first) = args.first() else {
        println!("{SIM_USAGE}");
        return Ok(());
    };
    if !first.starts_with('-') {
        return super::run_duel(args, [None, None]);
    }

    let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut current = None;
    for arg in args {
        if matches!(
            arg.as_str(),
            "-d" | "-D" | "-n" | "-s" | "-a" | "-mc" | "-q"
        ) {
            if groups.insert(arg, Vec::new()).is_some() {
                return Err(format!("duplicate simulation option {arg}"));
            }
            current = Some(arg.as_str());
        } else if arg.starts_with('-') && !(current == Some("-s") && arg.parse::<i64>().is_ok()) {
            return Err(format!("unknown simulation option {arg}\n{SIM_USAGE}"));
        } else {
            let option = current.ok_or(SIM_USAGE)?;
            groups
                .get_mut(option)
                .expect("the active option exists")
                .push(arg);
        }
    }

    let [a, b] = groups
        .remove("-d")
        .ok_or(SIM_USAGE)?
        .as_slice()
        .try_into()
        .map_err(|_| SIM_USAGE)?;
    let directory = single(&mut groups, "-D")?.map(Path::new);
    let games = single(&mut groups, "-n")?.unwrap_or("1");
    let seed = single(&mut groups, "-s")?
        .map(parse_seed)
        .transpose()?
        .unwrap_or(1);
    let mut duel_args = vec![
        deck_path(directory, a),
        deck_path(directory, b),
        games.into(),
        seed.to_string(),
    ];
    match groups.remove("-mc").as_deref() {
        None => (),
        Some([]) => duel_args.push("--search-spells".into()),
        Some([value]) => match value.to_ascii_lowercase().as_str() {
            "on" | "true" => duel_args.push("--search-spells".into()),
            "max" => duel_args.extend(["--search-spells".into(), "--search-attacks".into()]),
            "off" | "false" => (),
            _ => return Err(format!("unknown value for -mc: {value}")),
        },
        _ => return Err("expected at most one value for -mc".into()),
    }
    if groups.remove("-q").is_some_and(|values| !values.is_empty()) {
        return Err("-q takes no values".into());
    }
    let mut profiles = [None, None];
    if let Some(names) = groups.remove("-a") {
        if !(1..=2).contains(&names.len()) {
            return Err("expected one or two AI profiles for -a".into());
        }
        for (profile, name) in profiles.iter_mut().zip(names) {
            *profile = Some(Profile::installed(name)?);
        }
    }
    super::run_duel(&duel_args, profiles)
}

fn single<'a>(
    groups: &mut BTreeMap<&str, Vec<&'a str>>,
    option: &str,
) -> Result<Option<&'a str>, String> {
    match groups.remove(option).as_deref() {
        None => Ok(None),
        Some([value]) => Ok(Some(*value)),
        _ => Err(format!("expected one value for {option}")),
    }
}

fn parse_seed(value: &str) -> Result<u64, String> {
    value
        .parse()
        .or_else(|_| value.parse::<i64>().map(|seed| seed as u64))
        .map_err(|_| "invalid seed".into())
}

fn deck_path(directory: Option<&Path>, name: &str) -> String {
    let path = directory.unwrap_or(Path::new("")).join(name);
    if path.extension().is_none() && !path.is_file() {
        path.with_extension("dck").to_string_lossy().into_owned()
    } else {
        path.to_string_lossy().into_owned()
    }
}

pub(super) fn parse(args: &[String], desktop: &Desktop) -> Result<(), String> {
    if args.is_empty() {
        println!("usage: forge-native parse --all [--progress-window] | CARD_SCRIPT.txt ...");
        return Ok(());
    }
    let mut output = io::BufWriter::new(io::stdout().lock());
    if args == ["--all"] || args == ["--all", "--progress-window"] {
        let catalog = Catalog::installed()?;
        let total = catalog.script_count();
        let mut window =
            (args.len() > 1).then(|| desktop.progress_window(Some("Checking card scripts")));
        if let Some(progress) = &mut window {
            progress.set_range(
                0,
                i32::try_from(total).map_err(|_| "too many card scripts for progress tracking")?,
            );
            progress.reset();
            progress.set_text("Validating Forge card scripts");
            progress.show().map_err(|error| error.to_string())?;
        }
        let compiled = catalog
            .scripts()
            .filter(|script| {
                let passes = parse_card(script).is_ok();
                if let Some(progress) = &mut window {
                    progress.increment();
                }
                passes
            })
            .count();
        writeln!(
            output,
            "{compiled} of {total} card scripts compiled; {} rejected",
            total - compiled
        )
        .map_err(|error| error.to_string())?;
    } else {
        for path in args {
            let script = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
            let card = parse_card(&script).map_err(|error| format!("{path}: {error}"))?;
            writeln!(output, "{}", card.name).map_err(|error| error.to_string())?;
        }
    }
    output.flush().map_err(|error| error.to_string())
}
