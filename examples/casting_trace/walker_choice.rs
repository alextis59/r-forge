use super::*;
use forge_native::game::{
    Destination, Phase,
    card_identity::PlayerZone,
    depths::PermanentRef,
    loyalty::{Play, Targets},
};

fn state(mode: &str, step: &str, g: &Game) {
    let sides = [One, Two].map(|seat| {
        let p = g.player(seat);
        let mut board: Vec<_> = p
            .battlefield
            .iter()
            .map(|b| {
                let suffix = if b.is_planeswalker() {
                    format!("={}", b.loyalty_counters)
                } else if b.tapped {
                    "*".into()
                } else {
                    String::new()
                };
                format!("{}{suffix}", b.card.name)
            })
            .collect();
        board.sort();
        let library: Vec<_> = p.library.iter().rev().map(|c| c.name).collect();
        let mut exile: Vec<_> = p.exile.iter().map(|c| c.name).collect();
        exile.sort();
        format!(
            "{}/{}/{}/{}/{}",
            p.life,
            p.hand.len(),
            board.join(","),
            library.join(","),
            exile.join(",")
        )
    });
    println!(
        "TRACE walker-{mode}-{step}|{}|{}",
        g.stack_size(),
        sides.join("|")
    );
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    sweep_plan(cat)?;
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing planeswalker trace card")?);
    for mode in [
        "untap",
        "counter-untap",
        "tuck",
        "short-tuck",
        "fizzle-tuck",
        "draw-emblem",
        "no-target",
        "bolt",
        "sweep",
        "zero",
        "deploy",
    ] {
        let ugin = matches!(mode, "bolt" | "sweep" | "zero" | "deploy");
        let emblem = matches!(mode, "draw-emblem" | "no-target");
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card(if ugin {
            "Ugin, the Spirit Dragon"
        } else {
            "Teferi, Hero of Dominaria"
        })?);
        p.battlefield[0].loyalty_counters = if ugin { 10 } else { 8 };
        for i in 0..if mode == "deploy" { 7 } else { 3 } {
            p.library.insert(
                0,
                card(if mode == "deploy" && i == 6 {
                    "Grizzly Bears"
                } else {
                    "Forest"
                })?,
            );
        }
        q.library = vec![card("Island")?; if mode == "short-tuck" { 1 } else { 4 }];
        if mode != "no-target" {
            q.put_in_play(card("Hill Giant")?);
        }
        if matches!(mode, "sweep" | "zero") {
            q.put_in_play(card("Dryad Arbor")?);
            q.put_in_play(card("Memnite")?);
            p.put_in_play(card("Grizzly Bears")?);
        }
        if mode.contains("untap") {
            for land in ["Island", "Plains"] {
                p.put_in_play(card(land)?);
                p.battlefield.last_mut().unwrap().tapped = true;
            }
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let source = g.player(One).battlefield[0].id;
        let ability = if mode.contains("tuck") || matches!(mode, "sweep" | "zero") {
            1
        } else if emblem || mode == "deploy" {
            2
        } else {
            0
        };
        let targets = if mode.contains("tuck") {
            Targets::Permanent(PermanentRef {
                controller: Two,
                id: g.player(Two).battlefield[0].id,
            })
        } else if mode == "bolt" {
            Targets::Player(Two)
        } else {
            Targets::None
        };
        g.activate_loyalty(
            One,
            Play {
                source,
                ability,
                targets,
                x: if mode == "sweep" { 4 } else { 0 },
            },
        )?;
        state(mode, "paid", &g);
        if let Targets::Permanent(r) = targets
            && mode == "fizzle-tuck"
        {
            g.move_from_battlefield(r.controller, r.id, Destination::Hand)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
        if mode.contains("untap") {
            g.move_from_battlefield(One, source, Destination::Hand)?;
            g.advance()?;
            state(mode, "end", &g);
            if mode == "counter-untap" {
                g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island")?);
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                let id = g.abilities_on_stack().next_back().unwrap().id;
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
            }
            g.resolve_stack()?;
            state(mode, "finished", &g);
        } else if emblem {
            g.draw_cards(One, 2);
            g.check_state_effects();
            state(mode, "draw", &g);
            g.resolve_stack()?;
            state(mode, "finished", &g);
        }
    }
    Ok(())
}

fn sweep_plan(cat: &Catalog) -> Result<(), String> {
    use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing sweep plan card")?);
    for mode in ["empty", "burn", "pair", "friendly", "reserve", "colorless"] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Ugin, the Spirit Dragon")?);
        p.battlefield[0].loyalty_counters = if mode == "reserve" { 2 } else { 7 };
        if mode == "colorless" {
            q.put_in_play(card("Myr Enforcer")?);
        } else if mode != "empty" {
            q.put_in_play(card("Grizzly Bears")?);
            if mode != "burn" {
                q.put_in_play(card("Grizzly Bears")?);
            }
            if mode == "friendly" {
                for _ in 0..2 {
                    p.put_in_play(card("Grizzly Bears")?);
                }
            }
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let x = match choose_priority_play(&mut g, One, AiPolicy::default()) {
            Some(PriorityPlay::Loyalty(play)) if play.ability == 1 => i32::from(play.x),
            _ => -1,
        };
        println!("TRACE walker-sweep-plan-{mode}|{x}");
    }
    Ok(())
}
