use super::{CastFrom, Catalog, Game, One, Player, Target, Two, names, parse_card};
use forge_native::game::{Phase, Seat};

fn state(p: &Player) -> String {
    let mut creatures: Vec<_> = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (power, toughness) = b.power_toughness()?;
            Some(format!(
                "{}/{power}/{toughness}/{}/{}",
                b.card.game_name(),
                b.marked_damage(),
                b.plus_one_counters
            ))
        })
        .collect();
    creatures.sort();
    format!(
        "{}|{}|{}",
        creatures.join(","),
        names(&p.graveyard),
        names(&p.exile)
    )
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in [
        "wrath",
        "mirror",
        "lethal",
        "tokens",
        "undying",
        "grow",
        "stifle",
        "push",
        "revolt-response",
        "over-limit",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Kalitas, Traitor of Ghet")?);
        p.put_in_play(card("Grizzly Bears")?);
        let enemy = match mode {
            "undying" => "Young Wolf",
            "over-limit" => "Air Elemental",
            "push" | "revolt-response" => "Hill Giant",
            _ => "Runeclaw Bear",
        };
        q.put_in_play(card(enemy)?);
        if mode == "mirror" {
            q.put_in_play(card("Kalitas, Traitor of Ghet")?);
        }
        if mode == "wrath" {
            q.put_in_play(card("Aboroth")?);
        }
        for (land, n) in [("Plains", 4), ("Swamp", 4), ("Mountain", 4), ("Island", 1)] {
            for _ in 0..n {
                p.put_in_play(card(land)?);
            }
        }
        for land in ["Plains", "Plains", "Island"] {
            q.put_in_play(card(land)?);
        }
        for name in match mode {
            "lethal" => vec!["Lightning Bolt", "Pyroclasm"],
            "grow" | "stifle" | "push" => vec!["Fatal Push"],
            "revolt-response" | "over-limit" => vec!["Fatal Push", "Unsummon"],
            "undying" => vec!["Electrify"],
            _ => vec!["Wrath of God"],
        } {
            p.hand.push(card(name)?);
        }
        if mode == "stifle" {
            q.hand.push(card("Stifle")?);
        }
        if mode == "tokens" {
            q.hand.push(card("Raise the Alarm")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let target = |s: Seat, g: &Game, i: usize| Target::Creature {
            controller: s,
            id: g.player(s).battlefield[i].id,
        };
        let kalitas = g.player(One).battlefield[0].id;
        let ally = target(One, &g, 1);
        let victim = target(Two, &g, 0);
        let cast = |g: &mut Game, seat, name, t| -> Result<(), String> {
            let index = g
                .player(seat)
                .hand
                .iter()
                .position(|c| c.name == name)
                .ok_or("missing spell in trace hand")?;
            g.cast_with_priority(seat, CastFrom::Hand(index), t, 0)?;
            Ok(())
        };
        if mode == "tokens" {
            cast(&mut g, Two, "Raise the Alarm", Target::None)?;
            g.resolve_stack()?;
        }
        if mode == "lethal" {
            cast(
                &mut g,
                One,
                "Lightning Bolt",
                Target::Creature {
                    controller: One,
                    id: kalitas,
                },
            )?;
            g.resolve_stack()?;
        }
        if matches!(mode, "grow" | "stifle") {
            cast(&mut g, One, "Fatal Push", victim)?;
            g.resolve_stack()?;
        }
        for step in ["ready", "cast", "done"] {
            if step == "cast" {
                match mode {
                    "grow" | "stifle" => {
                        let zombie = g
                            .player(One)
                            .battlefield
                            .iter()
                            .find(|b| b.card.is_token)
                            .ok_or("missing Zombie")?
                            .id;
                        g.activate_sacrifice_counters(One, kalitas, zombie)?;
                    }
                    "wrath" | "mirror" | "tokens" => {
                        cast(&mut g, One, "Wrath of God", Target::None)?
                    }
                    "lethal" => cast(&mut g, One, "Pyroclasm", Target::None)?,
                    "undying" => cast(&mut g, One, "Electrify", victim)?,
                    _ => cast(&mut g, One, "Fatal Push", victim)?,
                }
            }
            if step == "done" {
                if matches!(mode, "revolt-response" | "over-limit") {
                    cast(&mut g, One, "Unsummon", ally)?;
                }
                if mode == "stifle" {
                    let ability = g.stack_targets().next_back().ok_or("missing activation")?.1;
                    cast(&mut g, Two, "Stifle", ability)?;
                }
                g.resolve_stack()?;
            }
            println!(
                "TRACE kalitas-{mode}-{step}|{}|{}|{}",
                state(g.player(One)),
                state(g.player(Two)),
                g.stack_size()
            );
        }
    }
    cumulative(catalog)?;
    gravecrawler(catalog)?;
    ordered_damage(catalog)?;
    Ok(())
}

fn cumulative(catalog: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(catalog.get(name).unwrap());
    for mode in [
        "Aboroth",
        "Doubling Season",
        "Solemnity",
        "Gallowbraid",
        "Illusionary Forces",
        "Stifle",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        let name = if matches!(mode, "Doubling Season" | "Solemnity" | "Stifle") {
            "Aboroth"
        } else {
            mode
        };
        p.put_in_play(card(name)?);
        if matches!(mode, "Doubling Season" | "Solemnity") {
            p.put_in_play(card(mode)?);
        }
        if mode == "Illusionary Forces" {
            p.put_in_play(card("Island")?);
        }
        if mode == "Stifle" {
            q.put_in_play(card("Island")?);
            q.hand.push(card("Stifle")?);
        }
        p.library = vec![card("Plains")?; 4];
        q.library = p.library.clone();
        let mut game = Game::new([p, q]);
        for turn in 0..3 {
            if turn > 0 {
                loop {
                    game.advance()?;
                    if game.active == One && game.phase == Phase::Upkeep {
                        break;
                    }
                    game.resolve_stack()?;
                }
            }
            if turn == 0 && mode == "Stifle" {
                let target = game
                    .stack_targets()
                    .next_back()
                    .ok_or("missing cumulative upkeep")?
                    .1;
                game.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            }
            game.resolve_stack()?;
            let p = game.player(One);
            let host = p
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .map_or_else(
                    || "gone".to_owned(),
                    |b| format!("{}/{}", b.age_counters, b.minus_one_counters),
                );
            println!(
                "TRACE cumulative-{mode}-{turn}|{host}|{}|{}",
                p.life,
                names(&p.graveyard)
            );
        }
    }
    Ok(())
}

fn gravecrawler(catalog: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(catalog.get(name).unwrap());
    for mode in [
        "no-zombie",
        "own",
        "removed",
        "foreign-zombie",
        "foreign-owner-zombie",
        "foreign-both",
        "foreign-neither",
    ] {
        let foreign = mode.starts_with("foreign");
        let mut p = Player::default();
        let mut q = Player::default();
        if matches!(mode, "own" | "removed" | "foreign-zombie" | "foreign-both") {
            p.put_in_play(card("Walking Corpse")?);
        }
        if matches!(mode, "foreign-owner-zombie" | "foreign-both") {
            q.put_in_play(card("Walking Corpse")?);
        }
        for n in ["Swamp", "Swamp", "Swamp", "Mountain", "Island"] {
            p.put_in_play(card(n)?);
        }
        if foreign {
            q.graveyard.push(card("Gravecrawler")?);
            p.hand.push(card("Shaman's Trance")?);
        } else {
            p.graveyard.push(card("Gravecrawler")?);
        }
        if mode == "removed" {
            p.hand.push(card("Unsummon")?);
        }
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main1;
        if foreign {
            game.cast_main(0, Target::None)?;
            game.resolve_stack()?;
        }
        if mode == "removed" {
            let id = game.player(One).battlefield[0].id;
            game.cast_main(
                0,
                Target::Creature {
                    controller: One,
                    id,
                },
            )?;
            game.resolve_stack()?;
        }
        let owner = if foreign { Two } else { One };
        let id = game.player(owner).graveyard[0].graveyard_id.unwrap();
        let action = game.graveyard_casts_for(One, owner, id).next();
        let played =
            action.is_some_and(|s| game.cast_with_priority(One, s, Target::None, 0).is_ok());
        game.resolve_stack()?;
        println!(
            "TRACE gravecrawler-{mode}|{played}|{}|{}",
            state(game.player(One)),
            state(game.player(Two))
        );
    }
    Ok(())
}

fn ordered_damage(catalog: &Catalog) -> Result<(), String> {
    use forge_native::game::{DamageReplacement as Replace, depths::PermanentRef};
    let card = |name| parse_card(catalog.get(name).unwrap());
    for mode in [
        "gisela-protect",
        "gisela-double",
        "redirect",
        "banefire",
        "shield-first",
        "redirect-first",
        "halve-first",
        "double-first",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        for _ in 0..6 {
            p.put_in_play(card("Mountain")?);
        }
        if mode == "gisela-double" {
            p.put_in_play(card("Gisela, Blade of Goldnight")?);
        }
        if matches!(
            mode,
            "gisela-protect" | "banefire" | "halve-first" | "double-first"
        ) {
            q.put_in_play(card("Gisela, Blade of Goldnight")?);
        }
        if matches!(
            mode,
            "redirect" | "banefire" | "shield-first" | "redirect-first"
        ) {
            q.put_in_play(card("Palisade Giant")?);
        }
        if matches!(mode, "halve-first" | "double-first") {
            p.put_in_play(card("Furnace of Rath")?);
        }
        if matches!(mode, "shield-first" | "redirect-first") {
            q.put_in_play(card("Samite Healer")?);
            q.battlefield.last_mut().unwrap().summoning_sick = false;
        }
        p.hand.push(card(if mode == "banefire" {
            "Banefire"
        } else {
            "Lightning Bolt"
        })?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let permanent = |g: &Game, side: Seat, name: &str| PermanentRef {
            controller: side,
            id: g
                .player(side)
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .unwrap()
                .id,
        };
        if matches!(mode, "shield-first" | "redirect-first") {
            let healer = permanent(&g, Two, "Samite Healer");
            g.activate_prevention(Two, healer.id, Two.into())?;
            g.resolve_stack()?;
        }
        if let Some(first) = match mode {
            "shield-first" => Some(Replace::Shield(Two.into())),
            "redirect-first" => Some(Replace::Permanent(permanent(&g, Two, "Palisade Giant"))),
            "halve-first" => Some(Replace::Permanent(permanent(
                &g,
                Two,
                "Gisela, Blade of Goldnight",
            ))),
            "double-first" => Some(Replace::Permanent(permanent(&g, One, "Furnace of Rath"))),
            _ => None,
        } {
            g.set_damage_replacement_order(Two, vec![first]);
        }
        g.cast_from_x(
            CastFrom::Hand(0),
            Two.into(),
            if mode == "banefire" { 5 } else { 0 },
        )?;
        g.resolve_stack()?;
        println!(
            "TRACE ordered-damage-{mode}|{}|{}|{}|{}",
            g.player(One).life,
            g.player(Two).life,
            state(g.player(One)),
            state(g.player(Two))
        );
    }
    Ok(())
}
