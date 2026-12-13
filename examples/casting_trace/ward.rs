use super::*;
use forge_native::game::{CastFrom, Phase, Seat};

fn state(mode: &str, step: &str, g: &Game, owner: Seat, name: &str) {
    let p = g.player(One);
    let list = |zone: &[Card]| {
        let mut names = zone.iter().map(|c| c.name).collect::<Vec<_>>();
        names.sort();
        names.join(",")
    };
    println!(
        "TRACE ward-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.life,
        p.battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        g.player(owner)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .map_or(-1, |b| i64::from(b.marked_damage())),
        list(&p.graveyard),
        list(&p.hand)
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "pay",
        "short",
        "stifled",
        "bounce",
        "own",
        "area",
        "uncounterable",
        "life",
        "low-life",
        "discard",
        "spare-land",
        "no-hand",
        "activated",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let name = match mode {
            "life" | "low-life" => "Owlin Shieldmage",
            "discard" | "spare-land" | "no-hand" => "Spectral Snatcher",
            _ => "Waterfall Aerialist",
        };
        let owner = if mode == "own" { One } else { Two };
        if mode == "low-life" {
            p.life = 6;
        }
        if owner == One {
            p.put_in_play(card(name)?);
        } else {
            q.put_in_play(card(name)?);
        }
        let mountains = match mode {
            "short" | "stifled" | "bounce" => 1,
            "uncounterable" => 8,
            "spare-land" => 7,
            _ => 3,
        };
        for _ in 0..mountains {
            p.put_in_play(card("Mountain")?);
        }
        if mode == "stifled" {
            p.put_in_play(card("Island")?);
        }
        if mode == "bounce" {
            q.put_in_play(card("Island")?);
            q.hand.push(card("Unsummon")?);
        }
        if mode == "activated" {
            p.put_in_play(card("Prodigal Pyromancer")?);
        } else {
            p.hand.push(card(match mode {
                "area" => "Pyroclasm",
                "uncounterable" => "Banefire",
                _ => "Shock",
            })?);
        }
        if matches!(mode, "discard" | "spare-land") {
            p.hand.push(card("Plains")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let target = Target::Creature {
            controller: owner,
            id: g.player(owner).battlefield[0].id,
        };
        if mode == "activated" {
            let id = g.player(One).battlefield.last().unwrap().id;
            g.activate_damage(One, id, target)?;
        } else {
            g.cast_from_x(
                CastFrom::Hand(0),
                if mode == "area" { Target::None } else { target },
                if mode == "uncounterable" { 5 } else { 0 },
            )?;
        }
        state(mode, "announced", &g, owner, name);
        if mode == "stifled" {
            let trigger = g
                .stack_targets()
                .next_back()
                .ok_or("missing ward trigger")?
                .1;
            g.add_card_to_zone(
                One,
                forge_native::game::card_identity::PlayerZone::Hand,
                card("Stifle")?,
            );
            g.cast_from(CastFrom::Hand(0), trigger)?;
        } else if mode == "bounce" {
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        g.resolve_top()?;
        state(mode, "first", &g, owner, name);
        g.resolve_stack()?;
        state(mode, "done", &g, owner, name);
    }
    Ok(())
}
