use super::{Catalog, Game, One, Player, Two, parse_card};
use forge_native::game::{
    Card, CastFrom, Destination, Phase, Target,
    card_identity::PlayerZone,
    depths::PermanentRef,
    loyalty::{OptionalChoice, Play, Targets},
};
const WALKER: &str = "Ajani, Sleeper Agent";
fn trace(mode: &str, step: &str, g: &Game) {
    let mut values = vec![g.stack_size().to_string()];
    for seat in [One, Two] {
        let p = g.player(seat);
        values.push(format!("{}/{}", p.life, p.poison));
        values.push(super::activation::board(p));
        let names = |cards: &[Card]| {
            let mut rows: Vec<_> = cards.iter().map(|c| c.name).collect();
            rows.sort();
            rows.join(",")
        };
        values.push(names(&p.hand));
        values.push(
            p.library
                .iter()
                .rev()
                .map(|c| c.name)
                .collect::<Vec<_>>()
                .join(","),
        );
        values.push(names(&p.graveyard));
        values.push(names(&p.command_zone));
    }
    println!("TRACE sleeper-{mode}-{step}|{}", values.join("|"));
}
pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "cast-green",
        "cast-white",
        "cast-life",
        "cast-doubled",
        "put-direct",
        "reveal-creature",
        "reveal-walker",
        "keep",
        "bottom",
        "auto-land",
        "auto-instant",
        "divide",
        "part",
        "none",
        "emblem-creature",
        "emblem-stifle",
        "emblem-opponent",
        "emblem-artifact",
        "emblem-walker",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        if mode.starts_with("cast") || mode == "put-direct" {
            if mode != "put-direct" {
                for n in ["Wastes", "Forest", "Plains"] {
                    p.put_in_play(card(n)?);
                }
                match mode {
                    "cast-green" => p.put_in_play(card("Forest")?),
                    "cast-white" => p.put_in_play(card("Plains")?),
                    "cast-doubled" => p.put_in_play(card("Doubling Season")?),
                    _ => {}
                }
            }
            p.hand.push(card(WALKER)?);
            let mut g = Game::new([p, q]);
            g.phase = Phase::Main2;
            if mode == "put-direct" {
                g.put_from_hand_onto_battlefield(One, 0)?;
            } else {
                g.cast_main(0, Target::None)?;
                trace(mode, "announced", &g);
            }
            g.resolve_stack()?;
            trace(mode, "entered", &g);
            continue;
        }
        let emblem = mode.starts_with("emblem");
        let divide = matches!(mode, "divide" | "part" | "none");
        p.put_in_play(card(WALKER)?);
        p.battlefield[0].loyalty_counters = if emblem { 6 } else { 4 };
        if divide && mode != "none" {
            p.put_in_play(card("Grizzly Bears")?);
            q.put_in_play(card("Runeclaw Bear")?);
        }
        if !divide && !emblem {
            let top = match mode {
                "reveal-creature" => "Grizzly Bears",
                "reveal-walker" => "Ajani Goldmane",
                "auto-instant" => "Lightning Bolt",
                _ => "Mountain",
            };
            p.library = vec![card("Island")?, card(top)?];
        }
        if mode == "emblem-stifle" {
            q.put_in_play(card("Island")?);
        }
        if mode == "emblem-walker" {
            for _ in 0..4 {
                p.put_in_play(card("Plains")?);
            }
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let targets = if divide && mode != "none" {
            Targets::Divided([
                Some((
                    PermanentRef {
                        controller: One,
                        id: g.player(One).battlefield[1].id,
                    },
                    1,
                )),
                Some((
                    PermanentRef {
                        controller: Two,
                        id: g.player(Two).battlefield[0].id,
                    },
                    2,
                )),
                None,
            ])
        } else {
            Targets::None
        };
        g.activate_loyalty(
            One,
            Play {
                source: g.player(One).battlefield[0].id,
                ability: if emblem {
                    2
                } else if divide {
                    1
                } else {
                    0
                },
                targets,
                x: 0,
            },
        )?;
        trace(mode, "activated", &g);
        if mode == "part" {
            g.move_from_battlefield(One, g.player(One).battlefield[1].id, Destination::Hand)?;
        }
        if matches!(mode, "bottom" | "keep") {
            g.resolve_optional_loyalty(OptionalChoice::BottomRevealed(mode == "bottom"))?;
        } else {
            g.resolve_stack()?;
        }
        trace(mode, "resolved", &g);
        if emblem {
            let caster = if mode == "emblem-opponent" { Two } else { One };
            if caster == Two {
                g.active = Two;
            }
            let spell = match mode {
                "emblem-artifact" => "Spellbook",
                "emblem-walker" => "Ajani Goldmane",
                _ => "Ornithopter",
            };
            g.add_card_to_zone(caster, PlayerZone::Hand, card(spell)?);
            g.cast_with_priority(caster, CastFrom::Hand(0), Target::None, 0)?;
            trace(mode, "spell", &g);
            if mode == "emblem-stifle" {
                let trigger = g
                    .abilities_on_stack()
                    .next()
                    .ok_or("missing poison trigger")?
                    .id;
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
            }
            g.resolve_top()?;
            trace(mode, "first-resolved", &g);
            g.resolve_stack()?;
            trace(mode, "done", &g);
        }
    }
    Ok(())
}
