use super::*;
use forge_native::game::{
    Phase,
    depths::PermanentRef,
    loyalty::{Play, Targets},
};
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown {n}"))?);
    for mode in [
        "scry",
        "copy",
        "copy-rock",
        "lost",
        "stifle",
        "stifle-exile",
        "search",
        "stifle-search",
    ] {
        let search = mode.ends_with("search");
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Saheeli Rai")?);
        p.battlefield[0].loyalty_counters = if search { 7 } else { 3 };
        let walker = p.battlefield[0].id;
        p.put_in_play(card(if mode == "copy-rock" {
            "Sol Ring"
        } else {
            "Grizzly Bears"
        })?);
        let subject = PermanentRef {
            controller: One,
            id: p.battlefield[1].id,
        };
        q.put_in_play(card("Island")?);
        if matches!(mode, "stifle" | "stifle-search" | "stifle-exile") {
            q.hand.push(card("Stifle")?);
        }
        if search {
            for n in ["Forest", "Sol Ring", "Sol Ring", "Ornithopter"] {
                p.library.push(card(n)?);
            }
        } else {
            p.library.push(card("Forest")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let ability = if search {
            2
        } else if mode == "scry" {
            0
        } else {
            1
        };
        g.activate_loyalty(
            One,
            Play {
                source: walker,
                ability,
                x: 0,
                targets: if ability == 1 {
                    Targets::Permanent(subject)
                } else {
                    Targets::None
                },
            },
        )?;
        let trace = |g: &Game, step: &str| {
            let cards = |cs: &[Card]| {
                let mut rows: Vec<_> = cs.iter().map(|c| c.name).collect();
                rows.sort();
                rows.join(",")
            };
            let mut board: Vec<_> = g
                .player(One)
                .battlefield
                .iter()
                .map(|b| {
                    format!(
                        "{}:{}:{}:{}:{}",
                        b.card.name,
                        b.loyalty_counters,
                        b.card.is_token,
                        b.card.has_type("Artifact"),
                        b.has_haste()
                    )
                })
                .collect();
            board.sort();
            println!(
                "TRACE saheeli-{mode}-{step}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                g.player(Two).life,
                board.join(","),
                cards(&g.player(One).library),
                cards(&g.player(One).graveyard),
                cards(&g.player(One).hand)
            );
        };
        let stifle = |g: &mut Game| -> Result<(), String> {
            let top = g
                .abilities_on_stack()
                .last()
                .ok_or("missing loyalty or end step ability")?
                .id;
            Ok(g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)?)
        };
        trace(&g, "paid");
        if mode == "lost" {
            g.move_from_battlefield(One, subject.id, forge_native::game::Destination::Hand)?;
        }
        if matches!(mode, "stifle" | "stifle-search") {
            stifle(&mut g)?;
        }
        g.resolve_stack()?;
        trace(&g, "resolved");
        if matches!(mode, "copy" | "copy-rock" | "stifle-exile") {
            g.advance()?;
            trace(&g, "end");
            if mode == "stifle-exile" {
                stifle(&mut g)?;
            }
            g.resolve_stack()?;
            trace(&g, "done");
        }
    }
    Ok(())
}
