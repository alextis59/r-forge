use super::*;
use forge_native::game::{
    Phase,
    card_identity::PlayerZone,
    loyalty::{Play, Targets},
};

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown {n}"))?);
    for mode in [
        "discard",
        "empty",
        "madness",
        "edict",
        "self",
        "no-creature",
        "piles",
        "single",
        "creatures",
        "tie",
        "stifle",
        "protected",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let ability = match mode {
            "discard" | "empty" | "madness" => 0,
            "edict" | "self" | "no-creature" | "protected" => 1,
            _ => 2,
        };
        p.put_in_play(card("Liliana of the Veil")?);
        p.battlefield[0].loyalty_counters = 6;
        let source = p.battlefield[0].id;
        match mode {
            "discard" | "madness" => {
                p.hand.push(card(if mode == "discard" {
                    "Island"
                } else {
                    "Fiery Temper"
                })?);
                q.hand.push(card("Plains")?);
            }
            "self" => {
                p.put_in_play(card("Grizzly Bears")?);
            }
            _ => {}
        }
        let board: &[&str] = match mode {
            "edict" => &["Slippery Bogle", "Hill Giant"],
            "no-creature" => &["Forest"],
            "single" => &["Craw Wurm"],
            "tie" => &["Forest", "Forest"],
            "creatures" => &["Grizzly Bears", "Hill Giant", "Ornithopter", "Craw Wurm"],
            "piles" | "stifle" => &[
                "Forest",
                "Hill Giant",
                "Ornithopter",
                "Craw Wurm",
                "Sol Ring",
            ],
            "protected" => &["Grizzly Bears", "Plains", "Plains", "Plains"],
            _ => &[],
        };
        for n in board {
            q.put_in_play(card(n)?);
        }
        if mode == "stifle" {
            q.put_in_play(card("Island")?);
        }
        p.library.push(card("Forest")?);
        q.library.push(card("Forest")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.activate_loyalty(
            One,
            Play {
                source,
                ability,
                x: 0,
                targets: if ability == 0 {
                    Targets::None
                } else {
                    Targets::Player(if mode == "self" { One } else { Two })
                },
            },
        )?;
        let trace = |g: &Game, step: &str| {
            let names = |mut ns: Vec<&str>| {
                ns.sort();
                ns.join(",")
            };
            let cards = |cs: &[Card]| names(cs.iter().map(|c| c.name).collect());
            let (p, q) = (g.player(One), g.player(Two));
            println!(
                "TRACE liliana-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                cards(&p.hand),
                cards(&q.hand),
                names(q.battlefield.iter().map(|b| b.card.name).collect()),
                cards(&p.graveyard),
                cards(&q.graveyard),
                cards(&p.exile)
            );
        };
        trace(&g, "paid");
        if mode == "stifle" || mode == "protected" {
            let (spell, target) = if mode == "stifle" {
                (
                    "Stifle",
                    Target::Ability(
                        g.abilities_on_stack()
                            .last()
                            .ok_or("missing loyalty ability")?
                            .id,
                    ),
                )
            } else {
                ("Teferi's Protection", Target::None)
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card(spell)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        g.resolve_top()?;
        trace(&g, "resolved");
        g.resolve_stack()?;
        trace(&g, "done");
    }
    Ok(())
}
