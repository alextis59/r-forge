use super::*;
use forge_native::game::{Phase, card_identity::PlayerZone};

fn trace(mode: &str, step: &str, game: &Game) {
    let board = &game.player(One).battlefield;
    let counters = board
        .iter()
        .find(|b| b.card.name == "Woodland Champion")
        .unwrap()
        .plus_one_counters;
    let mut armies: Vec<_> = board
        .iter()
        .filter(|b| b.card.has_type("Army"))
        .map(|b| {
            let kw = b.keywords();
            format!(
                "{}/{}/{}/{}/{}/{}/{}/{}/{}",
                b.card.name,
                b.plus_one_counters,
                b.card.has_type("Zombie"),
                b.card.has_type("Orc"),
                kw.flying,
                b.has_deathtouch(),
                kw.hexproof,
                kw.menace,
                b.card.is_token
            )
        })
        .collect();
    armies.sort();
    let effects = game
        .player(One)
        .command_zone
        .iter()
        .filter(|c| c.name == "Amass Effect")
        .count();
    println!(
        "TRACE amass-{mode}-{step}|{}|{}|{}|{counters}|{}|{effects}",
        game.stack_size(),
        game.player(One).life,
        board.iter().filter(|b| b.card.has_type("Creature")).count(),
        armies.join(",")
    );
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or_else(|| format!("unknown {n}"))?);
    for mode in [
        "skylord",
        "doubled",
        "procession",
        "solemnity",
        "pan",
        "hushed",
        "direct-hushed",
        "repeat",
        "mixed",
        "changeling",
        "keywords",
        "orc-first",
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Woodland Champion")?);
        for n in ["Island"; 8].into_iter().chain(["Swamp"; 8]) {
            p.put_in_play(card(n)?);
        }
        for _ in 0..3 {
            p.library.push(card("Forest")?);
        }
        let modifier = match mode {
            "doubled" => Some("Doubling Season"),
            "procession" => Some("Anointed Procession"),
            "solemnity" => Some("Solemnity"),
            "pan" => Some("Panharmonicon"),
            "hushed" | "direct-hushed" => Some("Hushbringer"),
            "changeling" => Some("Changeling Outcast"),
            _ => None,
        };
        if let Some(n) = modifier {
            p.put_in_play(card(n)?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.check_state_effects();
        let spells: &[&str] = match mode {
            "direct-hushed" => &["Relentless Advance"],
            "repeat" => &["Eternal Skylord", "Relentless Advance"],
            "mixed" => &["Eternal Skylord", "Mordor Muster"],
            "keywords" => &[
                "Gleaming Overseer",
                "Vizier of the Scorpion",
                "Eternal Skylord",
            ],
            "orc-first" => &["Mordor Muster", "Eternal Skylord"],
            _ => &["Eternal Skylord"],
        };
        for (i, &spell) in spells.iter().enumerate() {
            let at = g.player(One).hand.len();
            g.add_card_to_zone(One, PlayerZone::Hand, card(spell)?);
            g.cast_main(at, Target::None)?;
            let mut action = 0;
            while g.stack_size() > 0 {
                g.resolve_top()?;
                trace(mode, &format!("{i}-{action}"), &g);
                action += 1;
            }
        }
    }
    Ok(())
}
