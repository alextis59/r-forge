use super::{Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{CastFrom, Phase, Seat, card_identity::PlayerZone};

fn state(mode: &str, step: &str, g: &Game, name: &str) {
    let mut cards = Vec::new();
    for (n, side) in [(1, One), (2, Two)] {
        let p = g.player(side);
        for b in &p.battlefield {
            if b.card.name == name {
                let (power, toughness) = b.power_toughness().unwrap();
                cards.push(format!(
                    "{n}/Battlefield/{name}/{power}/{toughness}/{}",
                    b.plus_one_counters
                ));
            } else if b.card.name == "Animate Dead" {
                let zone = if b.enchanted.is_some() {
                    "Battlefield"
                } else if b.enchanted_graveyard.is_some() {
                    "Graveyard"
                } else {
                    "-"
                };
                cards.push(format!("{n}/Battlefield/Animate Dead/{zone}"));
            }
        }
        for (zone, group) in [
            ("Graveyard", &p.graveyard),
            ("Exile", &p.exile),
            ("Hand", &p.hand),
        ] {
            for c in group
                .iter()
                .filter(|c| c.name == name || c.name == "Animate Dead")
            {
                let mut record = format!("{n}/{zone}/{}", c.name);
                if zone == "Exile" {
                    record.push_str(&format!("/{}", c.time_counters));
                }
                cards.push(record);
            }
        }
    }
    cards.sort();
    println!(
        "TRACE reanimation-aura-{mode}-{step}|{}|{}",
        g.stack_size(),
        cards.join(",")
    );
}

fn permanent(g: &Game, seat: Seat, name: &str) -> Target {
    let id = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id;
    Target::Creature {
        controller: seat,
        id,
    }
}

pub(super) fn run<'a>(catalog: &'a Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "epoch",
        "protected",
        "stifle-entry",
        "remove-aura",
        "remove-target",
        "stifle-sacrifice",
        "bounce",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        for _ in 0..7 {
            p.put_in_play(card("Swamp")?);
        }
        for land in ["Plains", "Plains", "Island", "Island"] {
            q.put_in_play(card(land)?);
        }
        let name = if mode == "protected" {
            "White Knight"
        } else {
            "Epochrasite"
        };
        q.graveyard.push(card(name)?);
        p.hand.push(card("Animate Dead")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let response = |g: &mut Game<'a>, spell: &str, target| -> Result<(), String> {
            let i = g.player(Two).hand.len();
            g.add_card_to_zone(Two, PlayerZone::Hand, card(spell)?);
            Ok(g.cast_with_priority(Two, CastFrom::Hand(i), target, 0)?)
        };
        let trigger = |g: &Game| Target::Ability(g.abilities_on_stack().last().unwrap().id);
        let id = g.player(Two).graveyard[0].graveyard_id.unwrap();
        g.cast_main(
            0,
            Target::Graveyard {
                owner: Two,
                first: id,
                second: None,
            },
        )?;
        if mode == "remove-target" {
            g.exile_from_graveyard(Two, 0)?;
        }
        g.resolve_top()?;
        state(mode, "entry", &g, name);
        if mode == "stifle-entry" {
            let target = trigger(&g);
            response(&mut g, "Stifle", target)?;
        }
        if mode == "remove-aura" {
            let target = permanent(&g, One, "Animate Dead");
            response(&mut g, "Disenchant", target)?;
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        state(mode, "response", &g, name);
        g.resolve_stack()?;
        state(mode, "returned", &g, name);
        if mode == "stifle-entry" {
            g.exile_from_graveyard(Two, 0)?;
        }
        if matches!(mode, "epoch" | "stifle-sacrifice" | "bounce") {
            let target = permanent(&g, One, "Animate Dead");
            response(&mut g, "Disenchant", target)?;
            g.resolve_top()?;
            state(mode, "leave", &g, name);
            if mode == "stifle-sacrifice" {
                let target = trigger(&g);
                response(&mut g, "Stifle", target)?;
            }
            if mode == "bounce" {
                let target = permanent(&g, One, name);
                response(&mut g, "Unsummon", target)?;
            }
            g.resolve_top()?;
            state(mode, "sacrifice", &g, name);
        }
        g.resolve_stack()?;
        state(mode, "settled", &g, name);
    }
    Ok(())
}
