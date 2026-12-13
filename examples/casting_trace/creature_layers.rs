use super::*;
use forge_native::game::{
    CastFrom, Destination, Phase, Seat, card_identity::PlayerZone, depths::PermanentRef,
};
use forge_native::mana::Color;

const CREATURES: [&str; 3] = ["Serra Angel", "Arcbound Worker", "Llanowar Elves"];

pub(super) fn run_colors<'a>(db: &'a Catalog) -> Result<(), String> {
    let parse = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    let start = || -> Game<'a> {
        let mut game = Game::with_starting_player([Player::default(), Player::default()], Two);
        game.phase = Phase::Main1;
        game
    };
    let enter = |game: &mut Game<'a>, name| {
        let id = game.add_card_to_zone(Two, PlayerZone::Battlefield, parse(name)?);
        game.player(Two)
            .battlefield
            .iter()
            .find(|body| body.card.game_id == Some(id))
            .map(|body| PermanentRef {
                controller: Two,
                id: body.id,
            })
            .ok_or_else(|| format!("{name} did not enter the battlefield"))
    };
    let state = |game: &Game, step, reference: PermanentRef| {
        let card = &game
            .player(reference.controller)
            .battlefield
            .iter()
            .find(|body| body.id == reference.id)
            .ok_or("missing color trace subject")?
            .card;
        println!("TRACE color-layer-{step}|{}|{}", card.name, card.colors);
        Ok::<(), String>(())
    };
    let mut game = start();
    let mongrel = enter(&mut game, "Wild Mongrel")?;
    let pump = |game: &mut Game<'a>, color| {
        let index = game.player(Two).hand.len();
        game.add_card_to_zone(Two, PlayerZone::Hand, parse("Plains")?);
        game.activate_discard_pump(Two, mongrel.id, index, color)?;
        game.resolve_stack()?;
        Ok::<(), String>(())
    };
    state(&game, "printed", mongrel)?;
    pump(&mut game, Color::Red)?;
    state(&game, "pump-before", mongrel)?;
    let first = enter(&mut game, "Mycosynth Lattice")?;
    state(&game, "lattice-after-pump", mongrel)?;
    pump(&mut game, Color::Blue)?;
    state(&game, "pump-after-lattice", mongrel)?;
    let second = enter(&mut game, "Mycosynth Lattice")?;
    state(&game, "second-lattice", mongrel)?;
    game.move_from_battlefield(Two, second.id, Destination::Graveyard)?;
    state(&game, "remove-second", mongrel)?;
    game.phase = Phase::End;
    game.advance()?;
    state(&game, "pump-expires", mongrel)?;
    game.move_from_battlefield(Two, first.id, Destination::Graveyard)?;
    state(&game, "remove-first", mongrel)?;

    game.active = Two;
    game.phase = Phase::Main1;
    let village = enter(&mut game, "Treetop Village")?;
    let forest = enter(&mut game, "Forest")?;
    enter(&mut game, "Forest")?;
    let lattice = enter(&mut game, "Mycosynth Lattice")?;
    state(&game, "village-before-animation", village)?;
    game.activate_animation(village)?;
    game.resolve_stack()?;
    state(&game, "animation-after-lattice", village)?;
    enter(&mut game, "Mycosynth Lattice")?;
    state(&game, "lattice-after-animation", village)?;
    game.move_from_battlefield(Two, lattice.id, Destination::Graveyard)?;
    enter(&mut game, "Life and Limb")?;
    state(&game, "limb-after-lattice", forest)?;
    enter(&mut game, "Mycosynth Lattice")?;
    state(&game, "lattice-after-limb", forest)?;

    let mut game = start();
    for _ in 0..5 {
        enter(&mut game, "Swamp")?;
    }
    enter(&mut game, "Mycosynth Lattice")?;
    let elf = game.add_card_to_zone(One, PlayerZone::Graveyard, parse("Llanowar Elves")?);
    let graveyard_id = game.player(One).graveyard[0]
        .graveyard_id
        .ok_or("missing graveyard ID")?;
    game.add_card_to_zone(Two, PlayerZone::Hand, parse("Rise from the Grave")?);
    game.cast_main(
        0,
        Target::Graveyard {
            owner: One,
            first: graveyard_id,
            second: None,
        },
    )?;
    game.resolve_stack()?;
    let elf = PermanentRef {
        controller: Two,
        id: game
            .player(Two)
            .battlefield
            .iter()
            .find(|body| body.card.game_id == Some(elf))
            .ok_or("Elf was not reanimated")?
            .id,
    };
    state(&game, "reanimation-adds-black", elf)?;
    let after = enter(&mut game, "Mycosynth Lattice")?;
    state(&game, "lattice-after-reanimation", elf)?;
    game.move_from_battlefield(Two, after.id, Destination::Graveyard)?;
    state(&game, "remove-latest-after-reanimation", elf)?;
    Ok(())
}

fn cast<'a>(g: &mut Game<'a>, db: &'a Catalog, name: &str) -> Result<u64, String> {
    let card = parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?)?;
    let id = g.add_card_to_zone(One, PlayerZone::Hand, card);
    let i = g
        .player(One)
        .hand
        .iter()
        .position(|c| c.game_id == Some(id))
        .ok_or("missing spell")?;
    g.cast_with_priority(One, CastFrom::Hand(i), Target::None, 0)?;
    g.resolve_stack()?;
    g.player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(id))
        .map(|b| b.id)
        .ok_or_else(|| format!("{name} did not enter the battlefield"))
}

fn state(g: &Game, mode: &str, step: &str) -> Result<(), String> {
    let p = g.player(One);
    for name in CREATURES {
        let Some(b) = p.battlefield.iter().find(|b| b.card.name == name) else {
            if !p.graveyard.iter().any(|c| c.name == name) {
                return Err(format!("missing {name} at {mode}-{step}"));
            }
            println!("TRACE creature-layer-{mode}-{step}|{name}|graveyard");
            continue;
        };
        let (power, toughness) = b.power_toughness().ok_or("missing creature stats")?;
        println!(
            "TRACE creature-layer-{mode}-{step}|{name}|{power}/{toughness}|{}|{}|{}|{}|{}",
            b.plus_one_counters,
            b.keywords().flying,
            b.has_vigilance(),
            b.card.mana_abilities().count(),
            b.card.modular_instances()
        );
    }
    Ok(())
}

fn dress_down(db: &Catalog) -> Result<(), String> {
    let parse = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in ["pump-first", "dress-first", "double-removal"] {
        let mut p = Player::default();
        for (land, count) in [("Island", 4), ("Plains", 8), ("Forest", 2)] {
            for _ in 0..count {
                p.put_in_play(parse(land)?);
            }
        }
        p.library = vec![parse("Plains")?; 10];
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        let id = cast(&mut g, db, "Serra Angel")?;
        if mode == "double-removal" {
            cast(&mut g, db, "Humility")?;
        }
        for step in ["first", "second", "end"] {
            if step == "end" {
                g.advance()?;
            } else if (step == "first") == (mode == "pump-first") {
                let index = g.player(One).hand.len();
                g.add_card_to_zone(One, PlayerZone::Hand, parse("Ranger's Guile")?);
                g.cast_with_priority(
                    One,
                    CastFrom::Hand(index),
                    Target::Creature {
                        controller: One,
                        id,
                    },
                    0,
                )?;
            } else {
                cast(&mut g, db, "Dress Down")?;
            }
            g.resolve_stack()?;
            let player = g.player(One);
            let angel = player
                .battlefield
                .iter()
                .find(|b| b.id == id)
                .ok_or("missing angel")?;
            let (power, toughness) = angel.power_toughness().ok_or("missing angel stats")?;
            println!(
                "TRACE dress-down-{mode}-{step}|{power}/{toughness}|{}|{}|{}|{}|{}",
                angel.keywords().flying,
                angel.has_vigilance(),
                angel.has_hexproof(),
                10 - player.library.len(),
                player
                    .graveyard
                    .iter()
                    .filter(|c| c.name == "Dress Down")
                    .count()
            );
        }
    }
    Ok(())
}

fn ravager(db: &Catalog) -> Result<(), String> {
    let parse = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in ["self", "worker", "land"] {
        let mut p = Player::default();
        for _ in 0..6 {
            p.put_in_play(parse("Forest")?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        let id = cast(&mut g, db, "Arcbound Ravager")?;
        let victim = match mode {
            "worker" => cast(&mut g, db, "Arcbound Worker")?,
            "land" => {
                let added = g.add_card_to_zone(One, PlayerZone::Battlefield, parse("Ancient Den")?);
                g.player(One)
                    .battlefield
                    .iter()
                    .find(|b| b.card.game_id == Some(added))
                    .ok_or("missing artifact land")?
                    .id
            }
            _ => id,
        };
        g.add_card_to_zone(One, PlayerZone::Hand, parse("Battlegrowth")?);
        g.cast_with_priority(
            One,
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id,
            },
            0,
        )?;
        g.resolve_stack()?;
        g.activate_sacrifice_counters(One, id, victim)?;
        let items = g.stack_size();
        g.resolve_stack()?;
        let paid = g
            .player(One)
            .graveyard
            .iter()
            .find(|c| c.has_type("Artifact"))
            .ok_or("missing sacrificed artifact")?
            .name;
        let counters = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .map_or(0, |b| b.plus_one_counters);
        println!("TRACE ravager-{mode}|{paid}|{items}|{counters}");
    }
    Ok(())
}

fn copies(db: &Catalog) -> Result<(), String> {
    let parse = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for name in ["Clone", "Spark Double"] {
        for removal in ["none", "Humility", "Dress Down"] {
            let mut p = Player::default();
            for land in ["Island", "Plains"] {
                for _ in 0..5 {
                    p.put_in_play(parse(land)?);
                }
            }
            p.put_in_play(parse("Serra Angel")?);
            p.library = vec![parse("Plains")?; 5];
            let mut g = Game::new([p, Player::default()]);
            g.phase = Phase::Main2;
            let source = if removal == "none" {
                None
            } else {
                Some(g.add_card_to_zone(One, PlayerZone::Battlefield, parse(removal)?))
            };
            let index = g.player(One).hand.len();
            let id = g.add_card_to_zone(One, PlayerZone::Hand, parse(name)?);
            g.cast_with_priority(One, CastFrom::Hand(index), Target::None, 0)?;
            g.resolve_stack()?;
            for step in ["enter", "leave"] {
                if step == "leave"
                    && let Some(s) = source
                {
                    let source_id = g
                        .player(One)
                        .battlefield
                        .iter()
                        .find(|b| b.card.game_id == Some(s))
                        .ok_or("missing source")?
                        .id;
                    g.move_from_battlefield(One, source_id, Destination::Hand)?;
                    g.check_state_effects();
                    g.resolve_stack()?;
                }
                let p = g.player(One);
                let (card, zone, stats) =
                    if let Some(b) = p.battlefield.iter().find(|b| b.card.game_id == Some(id)) {
                        (
                            &b.card,
                            "Battlefield",
                            b.power_toughness().ok_or("missing copied stats")?,
                        )
                    } else {
                        let c = p
                            .graveyard
                            .iter()
                            .find(|c| c.game_id == Some(id))
                            .ok_or("missing copy")?;
                        let forge_native::game::Permanent::Creature {
                            power, toughness, ..
                        } = c.permanent
                        else {
                            return Err("missing printed stats".into());
                        };
                        (c, "Graveyard", (power, toughness))
                    };
                println!(
                    "TRACE copy-loss-{name}-{removal}-{step}|{}|{zone}|{}/{}",
                    card.name, stats.0, stats.1
                );
            }
        }
    }
    Ok(())
}

fn modular(db: &Catalog) -> Result<(), String> {
    let parse = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in [
        "fixed",
        "extra",
        "double",
        "enemy",
        "absent",
        "sunburst",
        "one-color",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        if mode == "extra" {
            q.put_in_play(parse("Authority of the Consuls")?);
        }
        if mode == "double" {
            p.put_in_play(parse("Doubling Season")?);
        }
        let lands = if mode == "sunburst" {
            ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"]
        } else {
            ["Forest"; 6]
        };
        for land in lands {
            p.put_in_play(parse(land)?);
        }
        if mode == "enemy" {
            q.put_in_play(parse("Ornithopter")?);
        } else if mode != "absent" {
            p.put_in_play(parse("Ornithopter")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let name = if matches!(mode, "sunburst" | "one-color") {
            "Arcbound Wanderer"
        } else {
            "Arcbound Worker"
        };
        let id = cast(&mut g, db, name)?;
        let target = Target::Creature {
            controller: One,
            id,
        };
        if mode == "extra" {
            if !g
                .player(One)
                .battlefield
                .iter()
                .any(|b| b.id == id && b.tapped)
            {
                return Err("expected the creature to enter tapped".into());
            }
            g.add_card_to_zone(One, PlayerZone::Hand, parse("Burst of Strength")?);
            g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
            g.resolve_stack()?;
            if g.player(One)
                .battlefield
                .iter()
                .any(|b| b.id == id && b.tapped)
            {
                return Err("Burst of Strength did not untap the creature".into());
            }
        }
        let counters = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .ok_or("missing modular creature")?
            .plus_one_counters;
        for _ in 0..2 {
            g.add_card_to_zone(One, PlayerZone::Battlefield, parse("Mountain")?);
        }
        g.add_card_to_zone(One, PlayerZone::Hand, parse("Shatter")?);
        g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
        g.resolve_top()?;
        let triggers = g.stack_size();
        g.resolve_stack()?;
        let received = [One, Seat::Two]
            .into_iter()
            .flat_map(|seat| &g.player(seat).battlefield)
            .find(|b| b.card.name == "Ornithopter")
            .map_or(0, |b| b.plus_one_counters);
        println!("TRACE modular-{mode}|{counters}|{triggers}|{received}");
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    for mode in [
        "before",
        "after",
        "duplicate",
        "grant-first",
        "grant-last",
        "anthem",
    ] {
        let mut p = Player::default();
        for (land, count) in [("Plains", 14), ("Island", 5), ("Forest", 5)] {
            let card = parse_card(db.get(land).ok_or("missing land")?)?;
            for _ in 0..count {
                p.put_in_play(card.clone());
            }
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        let mut first = None;
        if mode == "after" {
            first = Some(cast(&mut g, db, "Humility")?);
        }
        for creature in CREATURES {
            cast(&mut g, db, creature)?;
        }
        if mode == "grant-first" {
            cast(&mut g, db, "Levitation")?;
        }
        if mode == "anthem" {
            cast(&mut g, db, "Glorious Anthem")?;
        }
        state(&g, mode, "entry")?;
        let first = match first {
            Some(id) => id,
            None => cast(&mut g, db, "Humility")?,
        };
        if mode == "grant-last" {
            cast(&mut g, db, "Levitation")?;
        }
        let second = if mode == "duplicate" {
            Some(cast(&mut g, db, "Humility")?)
        } else {
            None
        };
        state(&g, mode, "active")?;
        for (source, step) in [(Some(first), "removed"), (second, "restored")] {
            if let Some(id) = source {
                g.move_from_battlefield(One, id, Destination::Hand)?;
                g.check_state_effects();
                g.resolve_stack()?;
                state(&g, mode, step)?;
            }
        }
    }
    modular(db)?;
    dress_down(db)?;
    ravager(db)?;
    copies(db)
}

pub(super) fn bench_board(db: &Catalog) -> Result<Game<'_>, String> {
    let parse = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    let mut p = Player::default();
    for name in ["Serra Angel", "Llanowar Elves", "Air Elemental"] {
        p.put_in_play(parse(name)?);
    }
    let q = p.clone();
    p.hand.push(parse("Humility")?);
    Ok(Game::new([p, q]))
}

pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut g = board.clone();
    let start = std::time::Instant::now();
    g.put_from_hand_onto_battlefield(One, 0)?;
    g.check_state_effects();
    g.resolve_stack()?;
    for (active, expected_size) in [(true, 4), (false, 3)] {
        if !active {
            let id = g
                .player(One)
                .battlefield
                .last()
                .ok_or("missing Humility")?
                .id;
            g.move_from_battlefield(One, id, Destination::Hand)?;
            g.check_state_effects();
            g.resolve_stack()?;
        }
        if g.player(One).battlefield.len() != expected_size {
            return Err("incorrect benchmark battlefield".into());
        }
        for seat in [One, Two] {
            for b in &g.player(seat).battlefield[..3] {
                let elf = b.card.name == "Llanowar Elves";
                let power = if active || elf { 1 } else { 4 };
                if b.power_toughness() != Some((power, power))
                    || b.keywords().flying != (!active && !elf)
                    || b.card.mana_abilities().count() != usize::from(!active && elf)
                {
                    return Err(format!("incorrect benchmark state for {}", b.card.name));
                }
            }
        }
    }
    Ok(start.elapsed().as_nanos())
}
