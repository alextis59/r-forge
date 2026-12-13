use super::*;
use forge_native::game::{Phase, card_identity::PlayerZone};

fn state(mode: &str, step: &str, g: &Game) {
    let mut fields = Vec::new();
    for seat in [One, Two] {
        let p = g.player(seat);
        for z in [&p.hand, &p.graveyard] {
            let mut names = z.iter().map(|c| c.name).collect::<Vec<_>>();
            names.sort();
            fields.push(names.join(","));
        }
        fields.push(
            p.library
                .iter()
                .rev()
                .map(|c| c.name)
                .collect::<Vec<_>>()
                .join(","),
        );
        let mut bodies = p
            .battlefield
            .iter()
            .filter_map(|b| {
                let (p, t) = b.power_toughness()?;
                Some(format!("{}/{p}/{t}/{}", b.card.name, b.plus_one_counters))
            })
            .collect::<Vec<_>>();
        bodies.sort();
        fields.push(bodies.join(","));
    }
    println!(
        "TRACE tempo-{mode}-{step}|{}|{}",
        g.stack_size(),
        fields.join("|")
    );
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing tempo card")?);
    for mode in [
        "cut-own",
        "cut-foe",
        "cut-stifle",
        "terror",
        "disfigure",
        "digger",
        "digger-empty",
        "digger-remove",
        "clique",
        "clique-land",
        "clique-remove",
        "clique-stifle",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.library = vec![card("Plains")?; 4];
        q.library = vec![card("Forest")?; 4];
        for _ in 0..4 {
            p.put_in_play(card("Island")?);
            p.put_in_play(card("Swamp")?);
        }
        q.put_in_play(card("Island")?);
        q.put_in_play(card("Swamp")?);
        let name = if mode.starts_with("cut") {
            p.put_in_play(card("Brineborn Cutthroat")?);
            "Opt"
        } else if mode.starts_with("digger") {
            if mode != "digger-empty" {
                p.graveyard.push(card("Runeclaw Bear")?);
            }
            "Gravedigger"
        } else if mode.starts_with("clique") {
            q.hand.push(card("Swamp")?);
            if mode != "clique-land" {
                q.hand.push(card(if mode == "clique-remove" {
                    "Elvish Spirit Guide"
                } else {
                    "Serra Angel"
                })?);
            }
            "Vendilion Clique"
        } else if mode == "terror" {
            q.put_in_play(card("Hill Giant")?);
            "Terror"
        } else {
            q.put_in_play(card("Darksteel Myr")?);
            "Disfigure"
        };
        p.hand.push(card(name)?);
        let mut g = Game::with_starting_player(
            [p, q],
            if mode == "cut-stifle" || mode == "cut-foe" {
                Two
            } else {
                One
            },
        );
        g.phase = Phase::Main1;
        let target = if mode == "disfigure" || mode == "terror" {
            Target::Creature {
                controller: Two,
                id: g.player(Two).battlefield.last().unwrap().id,
            }
        } else {
            Target::None
        };
        g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
        state(mode, "cast", &g);
        if !mode.starts_with("cut") {
            g.resolve_top()?;
            state(mode, "first", &g);
        }
        if mode.ends_with("stifle") {
            let (_, t) = g
                .stack_targets()
                .next_back()
                .ok_or("missing tempo trigger")?;
            let i = g.player(Two).hand.len();
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(i), t, 0)?;
        } else if mode == "digger-remove" {
            let target = Target::Graveyard {
                owner: One,
                first: g.player(One).graveyard[0].graveyard_id.unwrap(),
                second: None,
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Cremate")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        } else if mode == "clique-remove" {
            g.activate_hand_exile_mana(Two, 1)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
    }
    Ok(())
}
