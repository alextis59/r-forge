use super::{CastFrom, Catalog, Game, One, Player, Two, parse_card};
use forge_native::game::{Phase, Seat, card_identity::PlayerZone, depths::PermanentRef};

fn record(mode: &str, step: &str, g: &Game) {
    super::record_creature_board(&format!("split-{mode}"), step, g);
}
pub(super) fn run<'a>(catalog: &'a Catalog) -> Result<(), String> {
    let card = |name| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    let cast = |g: &mut Game<'a>, seat, name, t| -> Result<(), String> {
        g.add_card_to_zone(seat, PlayerZone::Hand, card(name)?);
        let index = g
            .player(seat)
            .hand
            .iter()
            .rposition(|c| c.name == name)
            .ok_or("missing spell")?;
        g.cast_with_priority(seat, CastFrom::Hand(index), t, 0)?;
        Ok(())
    };
    for mode in [
        "en-kor",
        "several",
        "self",
        "stifle",
        "expires",
        "source-leaves",
        "recipient-leaves",
        "razia",
        "opponent",
        "razia-leaves",
        "protected-leaves",
        "successive",
        "torment",
        "chain",
        "paid",
    ] {
        let razia = matches!(
            mode,
            "razia"
                | "opponent"
                | "razia-leaves"
                | "protected-leaves"
                | "successive"
                | "torment"
                | "chain"
        );
        let name = if razia {
            "Razia, Boros Archangel"
        } else if mode == "paid" {
            "Zealous Inquisitor"
        } else {
            "Spirit en-Kor"
        };
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card(name)?);
        p.battlefield[0].summoning_sick = false;
        p.put_in_play(card("Runeclaw Bear")?);
        let foreign = matches!(mode, "opponent" | "paid");
        let dest = if foreign { &mut q } else { &mut p };
        dest.put_in_play(card(if mode == "chain" {
            "Spirit en-Kor"
        } else {
            "Air Elemental"
        })?);
        p.put_in_play(card("Soulfire Grand Master")?);
        p.put_in_play(card("Ajani's Pridemate")?);
        if mode == "torment" {
            q.put_in_play(card("Everlasting Torment")?);
        }
        for _ in 0..5 {
            p.put_in_play(card("Mountain")?);
        }
        for _ in 0..2 {
            p.put_in_play(card("Plains")?);
            q.put_in_play(card("Island")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let reference = |s: Seat, i: usize| PermanentRef {
            controller: s,
            id: g.player(s).battlefield[i].id,
        };
        let host = reference(One, 0);
        let bear = reference(One, 1);
        let to = if mode == "self" {
            host
        } else if foreign {
            reference(Two, 0)
        } else {
            reference(One, 2)
        };
        let from = if matches!(mode, "razia-leaves" | "protected-leaves") {
            bear
        } else {
            host
        };
        if mode == "chain" {
            g.activate_damage_redirection(to, to, bear)?;
        }
        g.activate_damage_redirection(host, from, to)?;
        if mode == "several" {
            g.activate_damage_redirection(host, from, to)?;
        }
        record(mode, "stack", &g);
        match mode {
            "stifle" => {
                let t = g.stack_targets().next_back().ok_or("missing ability")?.1;
                cast(&mut g, Two, "Stifle", t)?;
            }
            "source-leaves" | "razia-leaves" => cast(&mut g, Two, "Unsummon", host.target())?,
            "recipient-leaves" => cast(&mut g, Two, "Unsummon", to.target())?,
            _ => {}
        }
        g.resolve_stack()?;
        if mode == "protected-leaves" {
            cast(&mut g, Two, "Unsummon", from.target())?;
            g.resolve_stack()?;
        }
        if mode == "expires" {
            g.phase = Phase::End;
            g.advance()?;
        }
        record(mode, "ready", &g);
        let present = |r: PermanentRef| {
            g.player(r.controller)
                .battlefield
                .iter()
                .any(|b| b.id == r.id)
        };
        let target = if present(from) {
            from
        } else if present(bear) {
            bear
        } else {
            host
        };
        cast(
            &mut g,
            One,
            if matches!(mode, "razia" | "opponent" | "torment" | "chain") {
                "Alchemist's Greeting"
            } else {
                "Shock"
            },
            target.target(),
        )?;
        g.resolve_stack()?;
        record(mode, "damage", &g);
        if mode == "successive" {
            cast(&mut g, One, "Shock", host.target())?;
            g.resolve_stack()?;
            record(mode, "again", &g);
        }
    }
    glarecaster(catalog)?;
    ordered(catalog)?;
    Ok(())
}

fn glarecaster<'a>(catalog: &'a Catalog) -> Result<(), String> {
    let card = |name| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    let cast = |g: &mut Game<'a>, seat, name, target| -> Result<(), String> {
        g.add_card_to_zone(seat, PlayerZone::Hand, card(name)?);
        let index = g
            .player(seat)
            .hand
            .iter()
            .rposition(|c| c.name == name)
            .ok_or("missing spell")?;
        g.cast_with_priority(seat, CastFrom::Hand(index), target, 0)?;
        Ok(())
    };
    for mode in [
        "all",
        "separate",
        "source-leaves",
        "recipient-leaves",
        "stifle",
        "unpreventable",
        "combat",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Glarecaster")?);
        q.put_in_play(card("Air Elemental")?);
        q.battlefield[0].summoning_sick = false;
        for _ in 0..7 {
            p.put_in_play(card("Plains")?);
            p.put_in_play(card("Mountain")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        if mode == "unpreventable" {
            p.put_in_play(card("Everlasting Torment")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let host = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        };
        let dest = PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[0].id,
        };
        g.activate_damage_redirection(
            host,
            host,
            if matches!(mode, "recipient-leaves" | "combat") {
                dest.target()
            } else {
                Two.into()
            },
        )?;
        if mode == "stifle" {
            let ability = g
                .stack_targets()
                .next_back()
                .ok_or("missing Glarecaster ability")?
                .1;
            cast(&mut g, Two, "Stifle", ability)?;
        }
        if mode == "source-leaves" {
            cast(&mut g, Two, "Unsummon", host.target())?;
        }
        g.resolve_stack()?;
        if mode == "recipient-leaves" {
            cast(&mut g, Two, "Unsummon", dest.target())?;
            g.resolve_stack()?;
        }
        let label = format!("glare-{mode}");
        record(&label, "ready", &g);
        match mode {
            "separate" | "source-leaves" => cast(&mut g, One, "Shock", One.into())?,
            "combat" => {
                g.active = Two;
                g.phase = Phase::Combat;
                g.begin_attacks(&[0], |_| false)?;
                g.finish_declared_blocks(&[forge_native::game::Attack {
                    attacker: 0,
                    blockers: vec![0],
                }])?;
            }
            _ => cast(&mut g, One, "Inferno", forge_native::game::Target::None)?,
        }
        g.resolve_stack()?;
        record(&label, "damage", &g);
        if mode == "separate" {
            cast(&mut g, One, "Shock", host.target())?;
            g.resolve_stack()?;
            record(&label, "again", &g);
        }
    }
    Ok(())
}

fn ordered(catalog: &Catalog) -> Result<(), String> {
    use forge_native::game::{DamageReplacement, player_effect::PlayerEffect};
    let card = |name| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in [
        "split-before-furnace",
        "furnace-before-split",
        "split-before-gisela",
        "gisela-before-split",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        for n in [
            "Razia, Boros Archangel",
            "Darksteel Myr",
            if mode.contains("furnace") {
                "Furnace of Rath"
            } else {
                "Gisela, Blade of Goldnight"
            },
            "Soulfire Grand Master",
            "Ajani's Pridemate",
        ] {
            p.put_in_play(card(n)?);
        }
        q.put_in_play(card("Darksteel Myr")?);
        for _ in 0..5 {
            p.put_in_play(card("Mountain")?);
        }
        p.hand.push(card("Alchemist's Greeting")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let r = |s: Seat, i: usize| PermanentRef {
            controller: s,
            id: g.player(s).battlefield[i].id,
        };
        let host = r(One, 0);
        let from = r(One, 1);
        let to = r(Two, 0);
        let modifier = r(One, 2);
        g.activate_damage_redirection(host, from, to)?;
        g.resolve_stack()?;
        let id = g
            .player(One)
            .command_zone
            .iter()
            .find(|c| matches!(c.player_effect, Some(PlayerEffect::SplitDamage(_))))
            .and_then(|c| c.game_id)
            .ok_or("missing redirection")?;
        g.set_damage_replacement_order(
            One,
            vec![if mode.starts_with("split") {
                DamageReplacement::CommandEffect(id)
            } else {
                DamageReplacement::Permanent(modifier)
            }],
        );
        g.cast_main(0, from.target())?;
        g.resolve_stack()?;
        record(mode, "damage", &g);
    }
    Ok(())
}

pub(super) fn bench_board(catalog: &Catalog) -> Result<Game<'_>, String> {
    let card = |name| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    let mut p = Player::default();
    for n in [
        "Razia, Boros Archangel",
        "Air Elemental",
        "Soulfire Grand Master",
        "Ajani's Pridemate",
        "Mountain",
        "Mountain",
        "Mountain",
    ] {
        p.put_in_play(card(n)?);
    }
    p.battlefield[0].summoning_sick = false;
    p.hand = vec![card("Shock")?; 2];
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    Ok(g)
}
pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut g = board.clone();
    let host = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let to = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    let start = std::time::Instant::now();
    g.activate_damage_redirection(host, host, to)?;
    g.resolve_stack()?;
    for _ in 0..2 {
        g.cast_main(0, host.target())?;
        g.resolve_stack()?;
    }
    let elapsed = start.elapsed().as_nanos();
    let p = g.player(One);
    if !p.battlefield[0].tapped
        || p.battlefield[0].marked_damage() != 1
        || p.battlefield[1].marked_damage() != 3
        || p.battlefield[3].plus_one_counters != 2
        || p.life != 24
        || p.graveyard.len() != 2
        || g.stack_size() != 0
    {
        return Err("unexpected redirection benchmark state".into());
    }
    Ok(elapsed)
}
