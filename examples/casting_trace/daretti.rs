use super::{CastFrom, Catalog, Game, One, Player, Two, parse_card};
use forge_native::game::{
    Destination, Phase, Target,
    card_identity::PlayerZone,
    cauldron::GraveyardCard,
    loyalty::{Play, Targets},
};

fn trace(mode: &str, step: &str, g: &Game) {
    let mut values = vec![g.stack_size().to_string()];
    for seat in [One, Two] {
        let p = g.player(seat);
        values.push(p.life.to_string());
        let mut board: Vec<_> = p
            .battlefield
            .iter()
            .map(|b| {
                if b.card.is_token {
                    let (power, toughness) = b.power_toughness().unwrap();
                    format!(
                        "{}/{power}/{toughness}/{}/{}",
                        b.card.name,
                        b.has_deathtouch(),
                        b.lifelink_instances() > 0
                    )
                } else if b.is_planeswalker() {
                    format!("{}/{}", b.card.name, b.loyalty_counters)
                } else {
                    b.card.name.into()
                }
            })
            .collect();
        board.sort();
        let names = |cards: &[forge_native::game::Card]| {
            let mut list: Vec<_> = cards.iter().map(|c| c.name).collect();
            list.sort_unstable();
            list.join(",")
        };
        values.extend([
            names(&p.hand),
            board.join(","),
            names(&p.graveyard),
            names(&p.exile),
            names(&p.command_zone),
            p.library.len().to_string(),
        ]);
    }
    println!("TRACE daretti-{mode}-{step}|{}", values.join("|"));
}

pub(super) fn run<'a>(catalog: &'a Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    let stifle = |g: &mut Game<'a>| -> Result<(), String> {
        g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
        let id = g
            .abilities_on_stack()
            .last()
            .ok_or("missing Stifle target")?
            .id;
        g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
        Ok(())
    };
    for mode in [
        "discard-auto",
        "discard-one",
        "discard-two",
        "exchange",
        "no-fodder",
        "target-gone",
        "countered",
        "emblem-return",
        "emblem-counter-first",
        "emblem-counter-end",
        "emblem-grave-exile",
        "emblem-bounced",
        "emblem-multiple",
        "emblem-wurm",
        "emblem-wurm-doubled",
    ] {
        let discard = mode.starts_with("discard");
        let emblem = mode.starts_with("emblem");
        let (mut p, mut q) = (Player::default(), Player::default());
        if mode.contains("counter") {
            q.put_in_play(card("Island")?);
        }
        p.put_in_play(card("Daretti, Scrap Savant")?);
        p.battlefield[0].loyalty_counters = if emblem { 10 } else { 3 };
        let wurm = mode.starts_with("emblem-wurm");
        if wurm {
            for _ in 0..3 {
                q.put_in_play(card("Swamp")?);
            }
        }
        let artifact = if wurm { "Wurmcoil Engine" } else { "Sol Ring" };
        if !discard && mode != "no-fodder" {
            p.put_in_play(card(artifact)?);
        }
        if mode == "emblem-multiple" {
            p.put_in_play(card("Lotus Petal")?);
        }
        if wurm {
            p.put_in_play(card("Impact Tremors")?);
        }
        if mode == "emblem-wurm-doubled" {
            p.put_in_play(card("Doubling Season")?);
        }
        if discard {
            for n in ["Mountain", "Swamp", "Sol Ring"] {
                p.hand.push(card(n)?);
            }
            p.library = vec![card("Plains")?; 4];
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let targets = if discard || emblem {
            Targets::None
        } else {
            g.add_card_to_zone(One, PlayerZone::Graveyard, card("Thran Dynamo")?);
            Targets::Graveyard(GraveyardCard {
                owner: One,
                id: g.player(One).graveyard[0].graveyard_id.unwrap(),
            })
        };
        g.activate_loyalty(
            One,
            Play {
                source: g.player(One).battlefield[0].id,
                ability: if discard {
                    0
                } else if emblem {
                    2
                } else {
                    1
                },
                x: 0,
                targets,
            },
        )?;
        trace(mode, "activated", &g);
        if mode == "target-gone" {
            g.exile_from_graveyard(One, 0)?;
        }
        if mode == "countered" {
            stifle(&mut g)?;
        }
        if matches!(mode, "discard-one" | "discard-two") {
            g.resolve_top_choosing_discards(|hand, max| {
                assert_eq!(max, 2);
                hand.iter()
                    .enumerate()
                    .filter(|(_, c)| {
                        c.name == "Sol Ring" || mode == "discard-two" && c.name == "Mountain"
                    })
                    .map(|(i, _)| i)
                    .collect()
            })?;
        } else {
            g.resolve_stack()?;
        }
        trace(mode, "resolved", &g);
        if !emblem {
            continue;
        }
        let to = if mode == "emblem-bounced" {
            Destination::Hand
        } else {
            Destination::Graveyard
        };
        for name in if mode == "emblem-multiple" {
            &["Sol Ring", "Lotus Petal"][..]
        } else {
            std::slice::from_ref(&artifact)
        } {
            let id = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == *name)
                .unwrap()
                .id;
            if wurm {
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Murder")?);
                g.cast_with_priority(
                    Two,
                    CastFrom::Hand(0),
                    Target::Creature {
                        controller: One,
                        id,
                    },
                    0,
                )?;
                g.resolve_top()?;
            } else {
                g.move_from_battlefield(One, id, to)?;
            }
        }
        trace(mode, "left", &g);
        if mode == "emblem-counter-first" {
            stifle(&mut g)?;
        }
        g.resolve_stack()?;
        trace(mode, "death-resolved", &g);
        if mode == "emblem-grave-exile" {
            let id = g
                .player(One)
                .graveyard
                .iter()
                .position(|c| c.name == "Sol Ring")
                .unwrap();
            g.exile_from_graveyard(One, id)?;
        }
        g.advance()?;
        trace(mode, "end-step", &g);
        if mode == "emblem-counter-end" {
            stifle(&mut g)?;
        }
        g.resolve_stack()?;
        trace(mode, "end-resolved", &g);
    }
    Ok(())
}
