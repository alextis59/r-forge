use super::{CastFrom, Catalog, Game, One, Player, Two, activation::board, names, parse_card};
use forge_native::game::{
    Phase, SimulationKind, Target, card_identity::PlayerZone, depths::PermanentRef, loyalty,
};

fn trace(mode: &str, step: &str, game: &Game) {
    let mut values = vec![game.stack_size().to_string()];
    for seat in [One, Two] {
        let p = game.player(seat);
        values.extend([
            board(p),
            names(&p.hand),
            p.library
                .iter()
                .rev()
                .map(|c| c.name)
                .collect::<Vec<_>>()
                .join(","),
            names(&p.graveyard),
        ]);
    }
    let history = game
        .left_battlefield_this_turn()
        .map(|(seat, b)| {
            let counters = if b.is_planeswalker() {
                format!("L{}", b.loyalty_counters)
            } else {
                let (power, toughness) = b.power_toughness().unwrap();
                format!("{power}/{toughness}")
            };
            format!(
                "{}/{}/{}/{counters}",
                b.card.name,
                if seat == One { 1 } else { 2 },
                b.tapped
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    values.push(history);
    println!("TRACE fidelity-{mode}-{step}|{}", values.join("|"));
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    hydra_damage(catalog)?;
    sagas(catalog)?;
    werewolves(catalog)?;
    temporary_copies(catalog)?;
    sarkhan(catalog)?;
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "each",
        "self",
        "opponent",
        "stifle",
        "mill",
        "mill-self",
        "history",
        "returned",
        "token-history",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        if matches!(mode, "history" | "returned" | "token-history") {
            let (mut game, id) = if mode == "token-history" {
                for land in ["Plains", "Plains", "Forest"] {
                    q.put_in_play(card(land)?);
                }
                q.hand.push(card("Raise the Alarm")?);
                q.hand.push(card("Giant Growth")?);
                let mut game = Game::new([p, q]);
                game.phase = Phase::Main1;
                game.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)?;
                game.resolve_stack()?;
                let id = game
                    .player(Two)
                    .battlefield
                    .iter()
                    .find(|b| b.card.is_token)
                    .ok_or("missing Soldier")?
                    .id;
                game.cast_with_priority(
                    Two,
                    CastFrom::Hand(0),
                    Target::Creature {
                        controller: Two,
                        id,
                    },
                    0,
                )?;
                game.resolve_stack()?;
                (game, id)
            } else {
                q.put_in_play(card("Grizzly Bears")?);
                let bear = &mut q.battlefield[0];
                bear.plus_one_counters = 2;
                bear.tapped = true;
                let id = bear.id;
                (Game::new([p, q]), id)
            };
            if mode == "returned" {
                game.move_from_battlefield(Two, id, forge_native::game::Destination::Hand)?;
                game.put_from_hand_onto_battlefield(Two, 0)?;
            } else {
                game.destroy_permanent(
                    PermanentRef {
                        controller: Two,
                        id,
                    },
                    true,
                )?;
            }
            trace(mode, "live", &game);
            trace(
                mode,
                "copy",
                &game.simulation_copy(SimulationKind::Standard, false),
            );
            continue;
        }
        let mill = mode.starts_with("mill");
        p.put_in_play(card("Jace Beleren")?);
        p.battlefield[0].loyalty_counters = if mill { 10 } else { 3 };
        let source = p.battlefield[0].id;
        for seat in [&mut p, &mut q] {
            if mill {
                seat.library.push(card("Mountain")?);
                for _ in 0..17 {
                    seat.library.push(card("Plains")?);
                }
            }
            for name in ["Forest", "Narcomoeba", "Island"] {
                seat.library.push(card(name)?);
            }
        }
        if mode == "stifle" {
            q.put_in_play(card("Island")?);
        }
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main1;
        let ability = if mill {
            2
        } else {
            usize::from(!matches!(mode, "each" | "stifle"))
        };
        let targets = match mode {
            "each" | "stifle" => loyalty::Targets::None,
            "self" | "mill-self" => loyalty::Targets::Player(One),
            _ => loyalty::Targets::Player(Two),
        };
        game.activate_loyalty(
            One,
            loyalty::Play {
                source,
                ability,
                x: 0,
                targets,
            },
        )?;
        trace(mode, "activated", &game);
        if mode == "stifle" {
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            let target = game
                .abilities_on_stack()
                .last()
                .ok_or("missing loyalty ability")?;
            game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(target.id), 0)?;
        }
        game.resolve_top()?;
        trace(mode, "first", &game);
        game.resolve_stack()?;
        trace(mode, "done", &game);
    }
    danger(catalog)
}

fn hydra_damage(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for leyline in [false, true] {
        let mut p = Player::default();
        let hydras = ["Polukranos, Unchained", "Phyrexian Hydra"];
        for name in hydras {
            p.put_in_play(card(name)?);
        }
        if leyline {
            p.put_in_play(card("Leyline of Punishment")?);
        }
        for _ in 0..4 {
            p.put_in_play(card("Mountain")?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.check_state_effects();
        for i in 0..=2 {
            if i > 0 {
                g.add_card_to_zone(One, PlayerZone::Hand, card("Pyroclasm")?);
                g.cast_main(0, Target::None)?;
                g.resolve_stack()?;
            }
            let p = g.player(One);
            let stats = hydras.map(|name| {
                p.battlefield
                    .iter()
                    .find(|b| b.card.name == name)
                    .map_or_else(
                        || "gone".into(),
                        |b| {
                            let (power, toughness) = b.power_toughness().unwrap();
                            format!(
                                "{}/{}/{}/{power}/{toughness}",
                                b.plus_one_counters,
                                b.minus_one_counters,
                                b.marked_damage()
                            )
                        },
                    )
            });
            println!(
                "TRACE prevention-hydras-{leyline}-{i}|{}|{}",
                stats.join("|"),
                p.graveyard.len()
            );
        }
    }
    Ok(())
}

fn saga_state(mode: &str, step: &str, game: &Game) {
    let p = game.player(One);
    let mut objects: Vec<_> = p
        .battlefield
        .iter()
        .filter(|b| !b.card.is_land())
        .map(|b| {
            format!(
                "{}/{}/{}/{}/{}/{}{}",
                b.card.name,
                b.lore_counters,
                b.card.printed_mana_value(),
                b.card.is_token,
                b.card.is_transformed(),
                b.card.is_transforming_card(),
                b.power_toughness()
                    .map_or_else(String::new, |(p, t)| format!(
                        "/{p}/{t}/{}",
                        b.keywords().haste
                    ))
            )
        })
        .collect();
    objects.sort();
    println!(
        "TRACE saga-{mode}-{step}|{}|{}|{}",
        game.stack_size(),
        objects.join(","),
        names(&p.graveyard)
    );
}

fn werewolves(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    let mut game = Game::new([Player::default(), Player::default()]);
    for name in ["Reckless Waif", "Kruin Outlaw"] {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card(name)?);
    }
    for seat in [One, Two] {
        for _ in 0..2 {
            game.add_card_to_zone(seat, PlayerZone::Battlefield, card("Mountain")?);
        }
    }
    for casts in ["none", "one-each", "two-by-one"] {
        game.phase = Phase::Main1;
        if casts != "none" {
            for seat in [One, if casts == "one-each" { Two } else { One }] {
                game.add_card_to_zone(seat, PlayerZone::Hand, card("Shock")?);
                game.cast_with_priority(
                    seat,
                    CastFrom::Hand(0),
                    Target::Player(seat.opponent()),
                    0,
                )?;
                game.resolve_stack()?;
            }
        }
        game.phase = Phase::End;
        game.advance()?;
        saga_state("werewolves", &format!("{casts}-upkeep"), &game);
        game.resolve_stack()?;
        saga_state("werewolves", &format!("{casts}-resolved"), &game);
    }
    Ok(())
}

fn sarkhan(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for emblem in [false, true] {
        let mut p = Player::default();
        p.put_in_play(card("Sarkhan, the Dragonspeaker")?);
        p.battlefield[0].loyalty_counters = if emblem { 6 } else { 4 };
        let source = p.battlefield[0].id;
        p.library = vec![card("Mountain")?; 6];
        p.hand.push(card("Mountain")?);
        let mut game = Game::new([p, Player::default()]);
        game.turn = 3;
        game.phase = Phase::Main2;
        game.activate_loyalty(
            One,
            loyalty::Play {
                source,
                ability: if emblem { 2 } else { 0 },
                x: 0,
                targets: loyalty::Targets::None,
            },
        )?;
        game.resolve_stack()?;
        for step in [
            "resolved",
            "end",
            "after-end",
            "cleanup",
            "next-draw",
            "after-draw",
        ] {
            match step {
                "end" | "cleanup" => game.advance()?,
                "after-end" | "after-draw" => game.resolve_stack()?,
                "next-draw" => {
                    game.turn = 5;
                    game.active = One;
                    game.phase = Phase::Upkeep;
                    game.advance()?;
                }
                _ => {}
            }
            let p = game.player(One);
            let walker = p.battlefield.iter().find(|b| b.id == source);
            println!(
                "TRACE sarkhan-{}-{step}|{}|{}|{}|{}|{}|{}",
                if emblem { "emblem" } else { "dragon" },
                walker.is_some(),
                walker.is_some_and(|b| b.card.has_type("Creature")),
                walker.is_some_and(|b| b.is_planeswalker()),
                game.stack_size(),
                p.hand.len(),
                p.library.len()
            );
        }
    }
    Ok(())
}

fn temporary_copies(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for land in [false, true] {
        let mut p = Player::default();
        let mut q = Player::default();
        for (name, count) in [
            ("Forest", if land { 7 } else { 4 }),
            ("Island", if land { 7 } else { 1 }),
        ] {
            for _ in 0..count {
                p.put_in_play(card(name)?);
            }
        }
        let controller = if land { One } else { Two };
        let recipient = if land { &mut p } else { &mut q };
        recipient.put_in_play(card(if land { "Wastes" } else { "Kruin Outlaw" })?);
        let id = recipient.battlefield.last().unwrap().id;
        p.put_in_play(card(if land {
            "Raging Goblin"
        } else {
            "Elite Vanguard"
        })?);
        p.hand = if land {
            vec![card("Awakening of Vitu-Ghazi")?, card("Cytoshape")?]
        } else {
            vec![card("Cytoshape")?, card("Moonmist")?]
        };
        let mut main = Game::new([p, q]);
        main.phase = Phase::Main1;
        let mut game = main.simulation_copy(SimulationKind::Standard, false);
        let target = Target::Creature { controller, id };
        for step in ["start", "first", "second", "cleanup"] {
            if matches!(step, "first" | "second") {
                game.cast_main(
                    0,
                    if step == "first" || land {
                        target
                    } else {
                        Target::None
                    },
                )?;
                game.resolve_simulation_stack()?;
            } else if step == "cleanup" {
                game.phase = Phase::End;
                game.advance()?;
            }
            let b = game
                .player(controller)
                .battlefield
                .iter()
                .find(|b| b.id == id)
                .ok_or("missing copied permanent")?;
            let (power, toughness) = b.power_toughness().unwrap_or_default();
            println!(
                "TRACE temporary-copy-{}-{step}|{}|{}|{}|{}|{}|{}|{}|{}|{power}/{toughness}|{}",
                if land { "land" } else { "werewolf" },
                b.card.name,
                b.is_cloned(),
                b.can_transform(),
                b.physical_card().is_transformed(),
                b.card.is_land(),
                b.card.legendary,
                b.card.has_type("Goblin"),
                b.has_haste(),
                b.plus_one_counters
            );
            let copied = game.simulation_copy(SimulationKind::Standard, true);
            let found = copied
                .player(controller)
                .battlefield
                .iter()
                .find(|other| other.card.game_id == b.card.game_id)
                .ok_or("lost copied card identity")?;
            println!(
                "TRACE temporary-copy-snapshot-{}-{step}|{}|{}|{}|{}|{}|{}",
                if land { "land" } else { "werewolf" },
                found.card.name,
                found.is_cloned(),
                found.can_transform(),
                found.physical_card().is_transformed(),
                found.card.has_type("Goblin"),
                found.plus_one_counters
            );
        }
    }
    Ok(())
}

fn sagas(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in ["normal", "stifle", "double", "benalia"] {
        let mut p = Player::default();
        let mut q = Player::default();
        for _ in 0..3 {
            p.put_in_play(card(if mode == "benalia" {
                "Plains"
            } else {
                "Mountain"
            })?);
        }
        q.put_in_play(card("Island")?);
        if mode == "double" {
            p.put_in_play(card("Doubling Season")?);
        }
        p.hand.push(card(if mode == "benalia" {
            "History of Benalia"
        } else {
            "Fable of the Mirror-Breaker"
        })?);
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main1;
        game.cast_main(0, Target::None)?;
        game.resolve_top()?;
        saga_state(mode, "entry", &game);
        game.resolve_stack()?;
        saga_state(mode, "settled", &game);
        for chapter in (if mode == "double" { 3 } else { 2 })..=3 {
            game.phase = Phase::Draw;
            game.advance()?;
            saga_state(mode, &format!("chapter{chapter}"), &game);
            if chapter == 3 && mode == "stifle" {
                let trigger = game.abilities_on_stack().next().ok_or("missing chapter")?;
                game.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)?;
            }
            game.resolve_stack()?;
            saga_state(mode, &format!("after{chapter}"), &game);
        }
    }
    for mode in ["copy", "copy-stifle", "display-only"] {
        use forge_native::game::board_ability::{Play, Targets};
        let mut p = Player::default();
        let mut q = Player::default();
        for n in [
            "Kiki-Jiki, Mirror Breaker",
            "Thraben Gargoyle",
            "Parallel Lives",
        ] {
            p.put_in_play(card(n)?);
        }
        for _ in 0..6 {
            p.put_in_play(card("Mountain")?);
        }
        q.put_in_play(card("Island")?);
        let source = PermanentRef {
            controller: One,
            id: p.battlefield[0].id,
        };
        let target = PermanentRef {
            controller: One,
            id: p.battlefield[1].id,
        };
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main2;
        if mode == "display-only" {
            game.set_card_face(target, forge_native::game::CardFace::Back);
        } else {
            game.activate_board_ability(Play {
                source: target,
                ability: 0,
                targets: Targets::All,
            })?;
            game.resolve_stack()?;
        }
        game.activate_board_ability(Play {
            source,
            ability: 0,
            targets: Targets::One(target),
        })?;
        game.resolve_stack()?;
        saga_state(mode, "created", &game);
        saga_state(
            mode,
            "simulation",
            &game.simulation_copy(SimulationKind::Standard, false),
        );
        game.advance()?;
        saga_state(mode, "end", &game);
        if mode == "copy-stifle" {
            let trigger = game
                .abilities_on_stack()
                .next()
                .ok_or("missing delayed sacrifice")?;
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)?;
        }
        game.resolve_stack()?;
        saga_state(mode, "finished", &game);
    }
    Ok(())
}

fn danger(catalog: &Catalog) -> Result<(), String> {
    use forge_native::duel::{next_combat_danger, predict_next_combats_remaining_life};
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    for (stage, lives) in [
        ("empty", &[20][..]),
        ("bears", &[20, 12, 8, 5, 4, 3, 2, 1]),
        ("angels", &[20, 14, 10, 7, 5, 3]),
        ("elementals", &[20, 9, 6]),
    ] {
        let add: &[_] = match stage {
            "bears" => &[(Two, "Grizzly Bears", 2)],
            "angels" => &[(Two, "Serra Angel", 2), (One, "Grizzly Bears", 1)],
            "elementals" => &[(Two, "Air Elemental", 3)],
            _ => &[],
        };
        for &(seat, name, n) in add {
            let card = parse_card(catalog.get(name).ok_or("missing danger attacker")?)?;
            for _ in 0..n {
                game.add_card_to_zone(seat, PlayerZone::Battlefield, card.clone());
            }
        }
        for &life in lives {
            game.set_life_total(One, life);
            let serious = predict_next_combats_remaining_life(&game, One, true, true, 0, &[]);
            let ordinary = predict_next_combats_remaining_life(&game, One, false, true, 0, &[]);
            let level = next_combat_danger(&game, One);
            println!("TRACE fidelity-danger-{stage}-{life}|{serious}|{ordinary}|{level}");
        }
    }
    let card = |n| parse_card(catalog.get(n).ok_or("missing forecast card")?);
    let mut defender = Player::default();
    defender.life = 3;
    defender.put_in_play(card("Wall of Stone")?);
    let wall = defender.battlefield[0].id;
    let mut attacker = Player::default();
    attacker.put_in_play(card("Grizzly Bears")?);
    let mut game = Game::new([defender, attacker]);
    game.phase = Phase::Main1;
    for exclude in [false, true] {
        let omitted = if exclude {
            std::slice::from_ref(&wall)
        } else {
            &[]
        };
        for payment in [0, 1, 3] {
            let serious =
                predict_next_combats_remaining_life(&game, One, true, true, payment, omitted);
            let ordinary =
                predict_next_combats_remaining_life(&game, One, false, true, payment, omitted);
            println!("TRACE fidelity-payment-{exclude}-{payment}|{serious}|{ordinary}");
        }
    }
    for poison in [6, 7, 8, 9] {
        let mut defender = Player::default();
        defender.poison = poison;
        let mut attacker = Player::default();
        attacker.put_in_play(card("Glistener Elf")?);
        let mut game = Game::new([defender, attacker]);
        game.phase = Phase::Main1;
        println!(
            "TRACE fidelity-infect-{poison}|{}",
            next_combat_danger(&game, One)
        );
    }
    for (mode, life, name) in [
        ("furnace", 8, "Hill Giant"),
        ("exalted", 5, "Akrasan Squire"),
    ] {
        let mut defender = Player::default();
        defender.life = life;
        let mut attacker = Player::default();
        attacker.put_in_play(card(name)?);
        if mode == "furnace" {
            attacker.put_in_play(card("Furnace of Rath")?);
        }
        let mut game = Game::new([defender, attacker]);
        game.phase = Phase::Main1;
        println!(
            "TRACE fidelity-damage-{mode}|{}|{}",
            predict_next_combats_remaining_life(&game, One, true, true, 0, &[]),
            next_combat_danger(&game, One)
        );
    }
    Ok(())
}
