use super::*;
use forge_native::game::{CastFrom, Phase, player_effect::PlayerEffect};

fn state(mode: &str, step: &str, game: &Game) {
    let p = game.player(One);
    let mut exiled = p.exile.iter().map(|c| c.name).collect::<Vec<_>>();
    exiled.sort();
    let mut dead = p.graveyard.iter().map(|c| c.name).collect::<Vec<_>>();
    dead.sort();
    let top = game
        .top_spell_id()
        .and_then(|id| game.spell_on_stack(id))
        .map_or("", |(c, _)| c.name);
    println!(
        "TRACE prepared-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}",
        p.battlefield.iter().any(|b| b.prepared.is_some()),
        exiled.join(","),
        p.command_zone
            .iter()
            .filter(|c| matches!(c.player_effect, Some(PlayerEffect::PreparedSpell { .. })))
            .count(),
        game.stack_size(),
        top,
        dead.join(","),
        p.mana_pool.len()
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in ["resolve", "counter", "bounce", "respond", "short"] {
        let mut p = Player::default();
        for _ in 0..if mode == "short" { 5 } else { 6 } {
            p.put_in_play(card("Mountain")?);
        }
        p.hand.push(card("Blazing Firesinger")?);
        let mut q = Player::default();
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        q.hand.push(card(if mode == "counter" {
            "Counterspell"
        } else {
            "Unsummon"
        })?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_stack()?;
        state(mode, "entered", &g);
        let id = g.player(One).battlefield.last().unwrap().id;
        let target = Target::Creature {
            controller: One,
            id,
        };
        if mode != "bounce" {
            let from = g
                .granted_exile_sources(One)
                .next()
                .ok_or("missing prepared spell")?;
            let result = g.cast_with_priority(One, from, Target::None, 0);
            if mode == "short" {
                result.expect_err("insufficient mana");
            } else {
                result?
            }
            state(mode, "attempt", &g);
        }
        match mode {
            "counter" => g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Spell(g.top_spell_id().unwrap()),
                0,
            )?,
            "bounce" | "respond" => g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?,
            _ => (),
        }
        g.resolve_stack()?;
        state(mode, "done", &g);
    }
    for mode in ["control", "phase"] {
        let mut p = Player::default();
        for _ in 0..6 {
            p.put_in_play(card("Mountain")?);
        }
        p.hand.push(card("Blazing Firesinger")?);
        let mut q = Player::default();
        for _ in 0..5 {
            q.put_in_play(card("Island")?);
        }
        for _ in 0..3 {
            q.put_in_play(card("Mountain")?);
        }
        q.hand.push(card("Mind Control")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_stack()?;
        let source = forge_native::game::depths::PermanentRef {
            controller: One,
            id: g.player(One).battlefield.last().unwrap().id,
        };
        if mode == "control" {
            g.active = Two;
            g.cast_from(CastFrom::Hand(0), source.target())?;
            g.resolve_stack()?;
        } else {
            g.phase_out(source)?;
        }
        let prepared = |g: &Game| {
            [One, Two].iter().any(|&s| {
                g.player(s)
                    .battlefield_including_phased()
                    .any(|b| b.prepared.is_some())
            })
        };
        println!(
            "TRACE prepared-{mode}-permission|{}|{}|{}|{}",
            g.granted_exile_sources(One).next().is_some(),
            g.granted_exile_sources(Two).next().is_some(),
            prepared(&g),
            g.player(One).exile.len()
        );
        if mode == "phase" {
            g.phase_in(source)?;
            println!(
                "TRACE prepared-phase-returned|{}|{}",
                g.granted_exile_sources(One).next().is_some(),
                prepared(&g)
            );
        } else {
            let from = g
                .granted_exile_sources(Two)
                .next()
                .ok_or("missing transferred permission")?;
            g.cast_from(from, Target::None)?;
            g.resolve_stack()?;
            println!(
                "TRACE prepared-control-cast|{}|{}|{}|{}",
                prepared(&g),
                g.player(One).exile.len(),
                g.player(Two).mana_pool.len(),
                g.player(One)
                    .command_zone
                    .iter()
                    .filter(|c| matches!(c.player_effect, Some(PlayerEffect::PreparedSpell { .. })))
                    .count()
            );
        }
    }
    for mode in [
        "ordinary",
        "idle",
        "stifle",
        "source-leaves",
        "lands-seven",
        "lands-eight",
        "land-leaves",
    ] {
        let mut p = Player::default();
        for _ in 0..if mode == "lands-seven" { 7 } else { 8 } {
            p.put_in_play(card("Forest")?);
        }
        p.put_in_play(card(if mode.starts_with("land") {
            "Emeritus of Abundance"
        } else {
            "Encouraging Aviator"
        })?);
        let mut q = Player::default();
        q.put_in_play(card("Island")?);
        q.hand.push(card("Stifle")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        let index = g.player(One).battlefield.len() - 1;
        let id = g.player(One).battlefield[index].id;
        if mode != "idle" {
            g.declare_attackers(&[index], |_| true)?;
        }
        let prepared = |g: &Game| {
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.id == id && b.prepared.is_some())
        };
        println!(
            "TRACE prepared-attack-{mode}-announced|{}|{}",
            g.stack_size(),
            prepared(&g)
        );
        if mode == "land-leaves" || mode == "source-leaves" {
            let leaving = if mode == "source-leaves" {
                id
            } else {
                g.player(One).battlefield[0].id
            };
            g.move_from_battlefield(One, leaving, forge_native::game::Destination::Hand)?;
        }
        if mode == "stifle" {
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing attack trigger")?
                .1;
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        g.resolve_stack()?;
        println!(
            "TRACE prepared-attack-{mode}-done|{}|{}",
            prepared(&g),
            g.player(One)
                .exile
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    for mode in ["seven", "eight", "nine", "prepared", "stifled", "lost-card"] {
        let mut p = Player::default();
        for _ in 0..6 {
            p.put_in_play(card("Island")?);
        }
        p.library = vec![card("Plains")?; 10];
        let payment = match mode {
            "seven" => 7,
            "nine" => 9,
            _ => 8,
        };
        p.graveyard = vec![card("Swamp")?; payment];
        p.hand.push(card("Emeritus of Ideation")?);
        let mut q = Player::default();
        q.put_in_play(card("Island")?);
        if mode == "stifled" {
            q.hand.push(card("Stifle")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_stack()?;
        if mode != "prepared" {
            let spell = g
                .granted_exile_sources(One)
                .next()
                .ok_or("missing Ancestral Recall")?;
            g.cast_from(spell, Target::Player(One))?;
            g.resolve_stack()?;
        }
        let host = g.player(One).battlefield.len() - 1;
        // Move through both turn boundaries so the creature can attack.
        for _ in 0..2 {
            g.phase = Phase::End;
            g.advance()?;
        }
        g.phase = Phase::Combat;
        g.declare_attackers(&[host], |_| true)?;
        let caster = g.player(One);
        println!(
            "TRACE ideation-{mode}-attack|{}|{}|{}",
            g.stack_size(),
            caster.battlefield[host].prepared.is_some(),
            caster.graveyard.len()
        );
        if mode == "stifled" {
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing prepare trigger")?
                .1;
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        } else if mode == "lost-card" {
            g.exile_from_graveyard(One, 0)?;
        }
        g.resolve_stack()?;
        let caster = g.player(One);
        println!(
            "TRACE ideation-{mode}-done|{}|{}|{}|{}|{}",
            g.stack_size(),
            caster.battlefield[host].prepared.is_some(),
            caster.graveyard.len(),
            caster.exile.len(),
            caster.hand.len()
        );
    }
    Ok(())
}
