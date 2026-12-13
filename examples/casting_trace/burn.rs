use super::*;
use forge_native::game::{Destination, Phase, card_identity::PlayerZone, modal::ModeChoice};

fn state(mode: &str, step: &str, g: &Game) {
    let q = g.player(Two);
    let library = q.library.iter().rev().map(|c| c.name).collect::<Vec<_>>();
    let mut hand = q.hand.iter().map(|c| c.name).collect::<Vec<_>>();
    hand.sort();
    let mut board = q
        .battlefield
        .iter()
        .filter(|b| b.power_toughness().is_some() || b.is_planeswalker())
        .map(|b| {
            format!(
                "{}/{}/{}",
                b.card.name,
                b.marked_damage(),
                b.loyalty_counters
            )
        })
        .collect::<Vec<_>>();
    board.sort();
    println!(
        "TRACE burn-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        g.player(One).life,
        q.life,
        library.join(","),
        hand.join(","),
        board.join(",")
    );
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing burn trace card")?);
    for mode in [
        "land", "spell", "empty", "double", "remove", "stifle", "walker",
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Goblin Guide")?);
        if mode == "double" {
            p.put_in_play(card("Goblin Guide")?);
        }
        let mut q = Player::default();
        if mode == "double" {
            q.library.push(card("Shock")?);
        }
        if mode != "empty" {
            q.library
                .push(card(if mode == "spell" { "Shock" } else { "Forest" })?);
        }
        if mode == "walker" {
            q.put_in_play(card("Garruk Wildspeaker")?);
        }
        if mode == "stifle" {
            q.put_in_play(card("Island")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        if mode == "walker" {
            let id = g.player(Two).battlefield[0].id;
            g.declare_attacks_at(&[0], &[(0, id)], |_| false)?;
        } else {
            let attackers: &[usize] = if mode == "double" { &[0, 1] } else { &[0] };
            g.declare_attackers(attackers, |_| false)?;
        }
        state(mode, "attack", &g);
        if mode == "remove" {
            g.move_from_battlefield(One, g.player(One).battlefield[0].id, Destination::Hand)?;
        }
        if mode == "stifle" {
            let (_, target) = g
                .stack_targets()
                .next_back()
                .ok_or("missing Guide trigger")?;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        if mode == "double" {
            g.resolve_top()?;
            state(mode, "once", &g);
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
    }
    for mode in [
        "gain-self",
        "gain-foe",
        "prevent-player",
        "prevent-bear",
        "prevent-walker",
        "prevent-unpreventable",
        "spike-player",
        "spike-walker",
        "spike-blink",
    ] {
        let mut p = Player::default();
        for n in ["Plains", "Mountain", "Mountain", "Mountain"] {
            p.put_in_play(card(n)?);
        }
        if mode == "prevent-unpreventable" {
            p.put_in_play(card("Everlasting Torment")?);
        }
        p.hand.push(card(if mode.starts_with("spike") {
            "Lava Spike"
        } else {
            "Healing Salve"
        })?);
        let mut q = Player::default();
        q.library.push(card("Forest")?);
        for n in ["Grizzly Bears", "Garruk Wildspeaker"] {
            q.put_in_play(card(n)?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let walker = g.player(Two).battlefield[1].id;
        let target = match mode {
            "gain-self" => One.into(),
            "prevent-bear" => Target::Creature {
                controller: Two,
                id: g.player(Two).battlefield[0].id,
            },
            "prevent-walker" | "spike-blink" | "spike-walker" => Target::Creature {
                controller: Two,
                id: walker,
            },
            _ => Two.into(),
        };
        if mode.starts_with("spike") {
            g.cast_main(0, target)?;
            if mode == "spike-blink" {
                g.move_from_battlefield(Two, walker, Destination::Hand)?;
            }
        } else {
            let choice = ModeChoice::targeted(usize::from(mode.starts_with("prevent")), target);
            g.cast_modal(One, CastFrom::Hand(0), &[choice])?;
        }
        state(mode, "cast", &g);
        g.resolve_stack()?;
        state(mode, "resolved", &g);
        if mode.starts_with("prevent") {
            for i in 0..2 {
                g.add_card_to_zone(One, PlayerZone::Hand, card("Shock")?);
                g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
                g.resolve_stack()?;
                state(mode, &format!("shock{i}"), &g);
            }
        }
    }
    Ok(())
}
