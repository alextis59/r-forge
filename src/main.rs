mod console;
mod network_batch;
mod replay_info;
mod table_batch;

use forge_native::{
    ai_profile::Profile,
    duel::{AiPolicy, parse_card, play_deck_lists, read_deck_list_with},
    game::{Outcome, Seat},
    startup::{ConsoleMode, Startup},
};
use std::{collections::HashMap, fs};
fn is_dck(text: &str) -> bool {
    text.lines().any(|line| {
        matches!(
            line.trim().to_ascii_lowercase().as_str(),
            "[metadata]" | "[main]"
        )
    })
}
fn deck_name(path: &str) -> &str {
    std::path::Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
}
fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let startup = Startup::from_args(&args)?;
    match startup.mode {
        Some(ConsoleMode::Sim) => return console::simulate(&args[1..]),
        Some(ConsoleMode::Parse) => return console::parse(&args[1..], &startup.desktop),
        Some(ConsoleMode::Server) => {
            println!("Dedicated server mode.\nNot implemented.");
            return Ok(());
        }
        None => {}
    }
    if args.first().is_some_and(|s| s == "--network-batch") {
        return network_batch::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "--table-batch") {
        return table_batch::run(&args[1..]);
    }
    if args.as_slice() == ["--network-batch-worker"] {
        return network_batch::run_worker();
    }
    if args.first().is_some_and(|s| s == "--analyze-net-log") {
        let report = forge_native::netplay::log_analysis::run(&args[1..])?;
        println!("Report written to {}", report.display());
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--replay-info") {
        return replay_info::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "--generate-deck") {
        return console::generate_deck(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "--sideboard") {
        let [_, own, first, others @ ..] = args.as_slice() else {
            return Err(
                "usage: forge-native --sideboard DECK.dck OPPONENT.dck [OPPONENT.dck ...]".into(),
            );
        };
        let cards = forge_native::catalog::Catalog::installed()?;
        let prints = forge_native::printing::PrintDb::installed(&cards)?;
        let reader = forge_native::recognizer::Recognizer::new(&prints, &cards);
        let read = |path: &String| {
            reader.match_cards(
                &fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
                deck_name(path),
            )
        };
        let own = read(own)?;
        let opponents = std::iter::once(first)
            .chain(others)
            .map(read)
            .collect::<Result<Vec<_>, _>>()?;
        let lists: Vec<_> = opponents
            .iter()
            .map(|deck| (deck.name.as_str(), deck.main.as_slice()))
            .collect();
        let advice = forge_native::sideboard::advise(
            &cards,
            &own.main,
            &own.sideboard,
            &lists,
            forge_native::sideboard::max_swaps_for(own.main.len()),
        )?;
        for line in advice.report {
            println!("{line}");
        }
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--lookup-print") {
        let (_, requests) = args.split_first().unwrap();
        if requests.is_empty() {
            return Err("usage: forge-native --lookup-print REQUEST ...".into());
        }
        let cards = forge_native::catalog::Catalog::installed()?;
        let index = forge_native::printing::PrintDb::installed(&cards)?;
        let mut db = forge_native::printing::lazy::LazyPrintDb::new(&index);
        for request in requests {
            let card = db
                .get_card(request)
                .ok_or_else(|| format!("unknown printing {request}"))?;
            println!("{}", card.request());
        }
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--ability-text") {
        let [_, locale, name] = args.as_slice() else {
            return Err("usage: forge-native --ability-text LOCALE CARD".into());
        };
        let db = forge_native::catalog::Catalog::installed()?;
        let script = db.get(name).ok_or_else(|| format!("unknown card {name}"))?;
        let mut translations = forge_native::translation::CardTranslations::installed(locale)?;
        let face = script
            .split("\nALTERNATE")
            .find(|face| {
                face.lines().any(|l| {
                    l.strip_prefix("Name:")
                        .is_some_and(|s| s.eq_ignore_ascii_case(name))
                })
            })
            .unwrap_or(script);
        let printings = forge_native::printing::PrintDb::installed(&db)?;
        for ability in translations.activated_texts(face, &printings)? {
            println!("{ability}");
        }
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--deck-hints") {
        use forge_native::{
            catalog::{Catalog, forge_home},
            deck_hints::{HintCard, HintIndex},
            token::TokenDb,
        };
        let [_, field, name, candidates @ ..] = args.as_slice() else {
            return Err("usage: forge-native --deck-hints hints|needs CARD CANDIDATE ...".into());
        };
        let cards = Catalog::installed()?;
        let read = |n: &str| {
            cards
                .get(n)
                .map(HintCard::read)
                .ok_or_else(|| format!("unknown card {n}"))
        };
        let source = read(name)?;
        let hints = match field.as_str() {
            "hints" => source.hints,
            "needs" => source.needs,
            _ => return Err("expected hints or needs".into()),
        };
        let pool = candidates
            .iter()
            .map(|s| read(s))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(hints) = hints {
            let types = fs::read_to_string(forge_home().join("res/lists/TypeLists.txt"))
                .map_err(|e| e.to_string())?;
            let index = HintIndex::new(&types, Some(TokenDb::shared()?));
            for (kind, hits) in hints.filter_by_type(&pool, &index) {
                for i in hits {
                    println!("{kind:?}\t{}", pool[i].name());
                }
            }
        }
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--image-url") {
        let [
            _,
            directory,
            set,
            collector,
            language,
            side,
            size,
            rest @ ..,
        ] = args.as_slice()
        else {
            return Err(
                "usage: forge-native --image-url CACHE_DIR SET COLLECTOR LANG FACE SIZE [--sync]"
                    .into(),
            );
        };
        let service = forge_native::printing::set_sync::SetSync::new(directory, language);
        match rest {
            [] => {}
            [flag] if flag == "--sync" => {
                service.sync_set(set).map_err(|e| e.to_string())?;
            }
            _ => return Err("expected --sync or no additional image options".into()),
        }
        let url = service
            .cache
            .cached_url(Some(set), Some(collector), language, side, size)
            .ok_or("image unavailable in the local set cache")?;
        println!("{url}");
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--ai-deck-check") {
        use forge_native::deck_ai::AiMode;
        let (path, mode) = match &args[1..] {
            [path] => (path, AiMode::Heuristic),
            [path, flag] if flag == "--flat-mc" => (path, AiMode::FlatMonteCarlo),
            _ => return Err("usage: forge-native --ai-deck-check FILE [--flat-mc]".into()),
        };
        let cards = forge_native::catalog::Catalog::installed()?;
        let prints = forge_native::printing::PrintDb::installed(&cards)?;
        let recognizer = forge_native::recognizer::Recognizer::new(&prints, &cards);
        let deck = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        for (section, requests) in
            recognizer.ai_deck_complaints(&deck, mode, mode == AiMode::FlatMonteCarlo)?
        {
            println!("[{section:?}]");
            for request in requests {
                println!("{request}");
            }
        }
        return Ok(());
    }
    if args
        .first()
        .is_some_and(|s| matches!(s.as_str(), "--import-deck" | "--fix-mana-base"))
    {
        let [_, path] = args.as_slice() else {
            return Err(format!("usage: forge-native {} FILE", args[0]));
        };
        let cards = forge_native::catalog::Catalog::installed()?;
        let prints = forge_native::printing::PrintDb::installed(&cards)?;
        let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let recognizer = forge_native::recognizer::Recognizer::new(&prints, &cards);
        let name = deck_name(path);
        let output = if args[0] == "--fix-mana-base" {
            recognizer.repair_mana_base(&text, name)?
        } else {
            recognizer.import(&text, name)?
        };
        print!("{output}");
        return Ok(());
    }
    run_duel(&args, [None, None])
}

fn run_duel(args: &[String], player_profiles: [Option<Profile>; 2]) -> Result<(), String> {
    if args.len() < 4 {
        return Err(
            "usage: forge-native DECK_A.dck DECK_B.dck GAMES SEED [--forge-preferences=PATH] [--profile=NAME] [--search-spells | --full-simulation] [--search-attacks | --search-attacks-lite] [additional-card.txt ...]".into(),
        );
    }
    let games = args[2].parse::<u32>().map_err(|_| "invalid game count")?;
    if games == 0 {
        return Err("game count must be positive".into());
    }
    let seed = args[3].parse::<u64>().map_err(|_| "invalid seed")?;
    let mut scripts: Vec<String> = Vec::new();
    let mut match_preferences = None;
    let mut search_spells = false;
    let mut policy = AiPolicy::default();
    let mut profile = None;
    for path in &args[4..] {
        if let Some(file) = path.strip_prefix("--forge-preferences=") {
            let contents = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            match_preferences = Some(forge_native::ai_profile::MatchPreferences::parse(&contents));
            continue;
        }
        if let Some(name) = path.strip_prefix("--profile=") {
            profile = Some(forge_native::ai_profile::Profile::installed(name)?);
            continue;
        }
        if path == "--full-simulation" {
            policy.full_simulation = true;
            continue;
        }
        if path == "--search-spells" {
            search_spells = true;
            continue;
        }
        if path == "--search-attacks" {
            policy.strength.maximum = true;
            continue;
        }
        if path == "--search-attacks-lite" {
            policy.strength.lite = true;
            continue;
        }
        scripts.push(fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?);
    }
    policy.spell_search = if search_spells {
        Some(Default::default())
    } else {
        match_preferences.and_then(|prefs| prefs.policy().spell_search)
    };
    let policies = player_profiles.each_ref().map(|individual| {
        individual
            .as_ref()
            .or(profile.as_ref())
            .map_or(policy, |profile| profile.policy(policy))
    });
    macro_rules! cards {($($name:literal),+) => {[$(include_str!(concat!("../fixtures/cards/",$name,".txt"))),+]};}
    let mut catalog = HashMap::new();
    for script in cards!(
        "engulfing_slagwurm",
        "craw_wurm",
        "boggart_brute",
        "taunting_elf",
        "propaganda",
        "juggernaut",
        "isamaru_hound_of_konda",
        "yargle_glutton_of_urborg",
        "wall_of_stone",
        "fencing_ace",
        "darksteel_myr",
        "youthful_knight",
        "llanowar_elves",
        "air_elemental",
        "hill_giant",
        "shock",
        "forest",
        "swamp",
        "ankle_biter",
        "lightning_bolt",
        "lightning_helix",
        "tidings",
        "serra_angel",
        "abyssal_persecutor",
        "final_fortune",
        "near_death_experience",
        "plains",
        "mountain",
        "island",
        "grizzly_bears",
        "runeclaw_bear",
        "centaur_courser",
        "savannah_lions",
        "elite_vanguard",
        "silvercoat_lion",
        "ajanis_sunstriker"
    )
    .into_iter()
    .chain(scripts.iter().map(String::as_str))
    {
        let card = parse_card(script)?;
        let name = card.name;
        if catalog.insert(name, card).is_some() {
            return Err(format!("duplicate card {name}"));
        }
    }
    let mut files = [
        fs::read_to_string(&args[0]).map_err(|e| format!("{}: {e}", args[0]))?,
        fs::read_to_string(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?,
    ];
    // Fixture-only duels work without a Forge installation. Inspect the original
    // entries before opening the catalog, preserving deck order for seeded games.
    let import_text = files.iter().any(|s| !is_dck(s));
    let mut missing = std::collections::BTreeSet::new();
    for file in files.iter().filter(|s| is_dck(s)) {
        forge_native::deck::DeckList::parse_entries(file, |raw| {
            if !catalog.contains_key(raw) {
                missing.insert(raw.to_owned());
            }
            Ok(())
        })?;
    }
    let archive = (import_text || !missing.is_empty())
        .then(forge_native::catalog::Catalog::installed)
        .transpose()?;
    let mut prints = None;
    if let Some(cards) = archive.as_ref() {
        let db = forge_native::printing::PrintDb::installed(cards)?;
        for (file, path) in files.iter_mut().zip(&args[..2]) {
            if !is_dck(file) {
                *file = forge_native::recognizer::Recognizer::new(&db, cards)
                    .import(file, deck_name(path))?;
            }
        }
        prints = Some(db);
    }
    let mut deck = |i: usize| {
        read_deck_list_with(&files[i], |raw| {
            let paper = prints.as_ref().and_then(|db| db.request(raw));
            if paper.is_none() && (raw.contains('|') || raw.ends_with('+')) {
                return Err(format!("unknown printing {raw}"));
            }
            let name = paper.map_or(raw, |p| p.print.name.as_str());
            let mut card = if let Some(card) = catalog.get(name) {
                card.clone()
            } else {
                let script = archive
                    .as_ref()
                    .and_then(|db| db.get(name))
                    .ok_or_else(|| format!("unknown card: {raw}"))?;
                let card = parse_card(script).map_err(|e| format!("{name}: {e}"))?;
                catalog.insert(card.name, card.clone());
                card
            };
            if let Some(p) = paper {
                card.edition = &p.edition.code;
                card.collector = &p.print.collector;
                card.set_attraction_variant(&p.print.variant)?;
            }
            Ok(card)
        })
        .map_err(|e| format!("{}: {e}", args[i]))
    };
    let decks = [deck(0)?, deck(1)?];
    let mut wins = [0u32; 2];
    let mut draws = 0;
    let mut turns = 0u64;
    for i in 0..games {
        let first = (i % 2) as usize;
        let (outcome, n) = play_deck_lists(
            [decks[first].clone(), decks[1 - first].clone()],
            seed.wrapping_add(u64::from(i)),
            [policies[first], policies[1 - first]],
        )?;
        match outcome {
            Outcome::Win(Seat::One) => wins[first] += 1,
            Outcome::Win(Seat::Two) => wins[1 - first] += 1,
            Outcome::Win(_) => return Err("a duel ended with a winner outside its seats".into()),
            Outcome::Draw => draws += 1,
            Outcome::InProgress => return Err("unfinished game".into()),
        }
        turns += u64::from(n);
    }
    println!(
        "games={games} wins_a={} wins_b={} draws={draws} total_turns={turns} seed={seed}",
        wins[0], wins[1]
    );
    Ok(())
}
