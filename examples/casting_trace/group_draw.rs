use super::*;
use forge_native::game::{Phase, Seat, SpellMana};

fn trace(mode: &str, g: &Game, seat: Seat) {
    let p = g.player(seat);
    let q = g.player(seat.opponent());
    println!(
        "TRACE group-draw-{mode}|{}/{}/{}|{}/{}/{}",
        p.hand.len(),
        p.library.len(),
        p.graveyard.len(),
        q.hand.len(),
        q.library.len(),
        q.graveyard.len()
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing group draw card")?);
    for mode in [
        "zero",
        "one",
        "two",
        "three",
        "separate",
        "separate-one",
        "full-hand",
        "two-sphinxes",
        "opponent",
        "collector-one",
        "collector-many",
        "opposing-effects",
        "reverse-seats",
        "both-sides",
        "two-collectors",
        "draw-limit",
        "limit-split",
        "dredge",
        "warp",
        "outcome",
    ] {
        let seat = if mode == "reverse-seats" { Two } else { One };
        let mut p = Player::default();
        let mut q = Player::default();
        p.library = vec![card("Forest")?; 20];
        q.library = vec![card("Island")?; 20];
        let only_collector = matches!(
            mode,
            "collector-one" | "collector-many" | "two-collectors" | "limit-split" | "outcome"
        );
        if !only_collector && mode != "warp" {
            (if mode == "opponent" { &mut q } else { &mut p })
                .put_in_play(card("Quantum Riddler")?);
        }
        if mode == "two-sphinxes" {
            p.put_in_play(card("Quantum Riddler")?);
        }
        if only_collector || matches!(mode, "opposing-effects" | "reverse-seats" | "both-sides") {
            q.put_in_play(card("Alms Collector")?);
        }
        if mode == "both-sides" {
            q.put_in_play(card("Quantum Riddler")?);
        }
        if mode == "two-collectors" {
            q.put_in_play(card("Alms Collector")?);
        }
        if matches!(mode, "draw-limit" | "limit-split") {
            q.put_in_play(card("Narset, Parter of Veils")?);
        }
        if mode == "dredge" {
            p.graveyard.push(card("Greater Mossdog")?);
        }
        if mode == "full-hand" {
            p.hand.push(card("Forest")?);
        }
        if matches!(mode, "full-hand" | "separate-one") {
            p.hand.push(card("Forest")?);
        }
        if mode == "warp" {
            for _ in 0..2 {
                p.put_in_play(card("Island")?);
            }
            p.hand.push(card("Quantum Riddler")?);
        }
        if mode == "outcome" {
            for _ in 0..4 {
                p.put_in_play(card("Island")?);
            }
            for _ in 0..2 {
                p.put_in_play(card("Grizzly Bears")?);
            }
            p.hand.push(card("Paradoxical Outcome")?);
        }
        let mut g = Game::with_starting_player(if seat == One { [p, q] } else { [q, p] }, seat);
        g.phase = Phase::Main1;
        match mode {
            "warp" => {
                g.cast_from_with_mana(seat, CastFrom::Hand(0), Target::None, 0, SpellMana::Warp)?;
                g.resolve_stack()?;
            }
            "outcome" => {
                let targets: Vec<_> = g
                    .player(seat)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.name == "Grizzly Bears")
                    .map(|b| b.id)
                    .collect();
                g.cast_returning_permanents(seat, CastFrom::Hand(0), &targets)?;
                g.resolve_stack()?;
            }
            "separate" | "separate-one" => {
                g.draw_cards(seat, 1);
                trace(&format!("{mode}-first"), &g, seat);
                g.draw_cards(seat, 1);
            }
            _ => {
                let count = match mode {
                    "zero" => 0,
                    "one" | "collector-one" | "dredge" => 1,
                    "three" | "collector-many" | "draw-limit" | "limit-split" => 3,
                    _ => 2,
                };
                if mode == "limit-split" {
                    g.draw_cards(seat, 1);
                }
                g.draw_cards(seat, count);
            }
        }
        trace(mode, &g, seat);
    }
    for has_hit in [true, false] {
        use forge_native::game::loyalty::{Play, Targets};
        let mut p = Player::default();
        p.put_in_play(card("Narset, Parter of Veils")?);
        for name in [
            "Lightning Bolt",
            "Island",
            "Grizzly Bears",
            "Forest",
            if has_hit { "Ponder" } else { "Island" },
        ] {
            p.library.push(card(name)?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.activate_loyalty(
            One,
            Play {
                source: g.player(One).battlefield[0].id,
                ability: 0,
                x: 0,
                targets: Targets::None,
            },
        )?;
        g.resolve_stack()?;
        let p = g.player(One);
        let mut remaining: Vec<_> = p.library.iter().rev().skip(1).map(|c| c.name).collect();
        remaining.sort_unstable();
        println!(
            "TRACE group-narset-{has_hit}|{}|{}|{}|{}",
            p.battlefield[0].loyalty_counters,
            p.hand.iter().map(|c| c.name).collect::<Vec<_>>().join(","),
            p.library.last().unwrap().name,
            remaining.join(",")
        );
    }
    Ok(())
}
