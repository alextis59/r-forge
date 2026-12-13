use super::*;
use forge_native::game::{CastFrom, Phase, Seat, card_identity::PlayerZone};

fn state(mode: &str, step: &str, g: &Game) {
    let names = |cards: &[Card]| {
        let mut names = cards.iter().map(|c| c.name).collect::<Vec<_>>();
        names.sort();
        names.join(",")
    };
    println!(
        "TRACE champion-entry-{mode}-{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        g.player(Two).life,
        g.player(One).library.len(),
        names(&g.player(One).hand),
        names(&g.player(Two).graveyard)
    );
}

pub(super) fn run<'a>(db: &'a Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    let cast = |g: &mut Game<'a>, seat: Seat, name: &str, target: Target| -> Result<(), String> {
        let i = g.player(seat).hand.len();
        g.add_card_to_zone(seat, PlayerZone::Hand, card(name)?);
        g.cast_with_priority(seat, CastFrom::Hand(i), target, 0)?;
        Ok(())
    };
    for mode in [
        "ordinary",
        "growth",
        "last-known",
        "stifle",
        "unrelated",
        "opponent",
        "perfect",
        "perfect-counter",
        "perfect-enemy",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for (name, count) in [("Mountain", 4), ("Forest", 4), ("Island", 5)] {
            for _ in 0..count {
                p.put_in_play(card(name)?);
            }
        }
        for _ in 0..6 {
            q.put_in_play(card("Island")?);
        }
        p.library = vec![card("Plains")?; 6];
        let perfect = mode.starts_with("perfect");
        p.hand.push(card(if perfect {
            "Llanowar Elves"
        } else {
            "Fire Elemental"
        })?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        cast(
            &mut g,
            One,
            if perfect {
                "Champions of the Perfect"
            } else {
                "Champion of the Path"
            },
            Target::None,
        )?;
        g.resolve_stack()?;
        let entrant = if matches!(mode, "opponent" | "perfect-enemy") {
            Two
        } else {
            One
        };
        g.active = entrant;
        cast(
            &mut g,
            entrant,
            if mode == "unrelated" {
                "Grizzly Bears"
            } else {
                "Air Elemental"
            },
            Target::None,
        )?;
        state(mode, "cast", &g);
        if mode == "perfect-counter" {
            let spell = Target::Spell(g.top_spell_id().ok_or("missing creature spell")?);
            cast(&mut g, Two, "Counterspell", spell)?;
        }
        g.resolve_top()?;
        state(mode, "first", &g);
        if mode == "stifle" {
            let trigger = g
                .stack_targets()
                .next_back()
                .ok_or("missing Elemental trigger")?
                .1;
            cast(&mut g, Two, "Stifle", trigger)?;
        } else if matches!(mode, "growth" | "last-known") {
            let id = g
                .player(entrant)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Air Elemental")
                .ok_or("missing Air Elemental")?
                .id;
            let target = Target::Creature {
                controller: entrant,
                id,
            };
            cast(&mut g, One, "Giant Growth", target)?;
            g.resolve_top()?;
            if mode == "last-known" {
                cast(&mut g, Two, "Unsummon", target)?;
            }
        }
        g.resolve_stack()?;
        state(mode, "done", &g);
    }
    Ok(())
}
