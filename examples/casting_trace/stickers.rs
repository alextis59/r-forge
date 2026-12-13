use super::*;
use forge_native::{
    game::{Destination, Permanent, Phase},
    sticker::Sheet,
};
use std::sync::Arc;
fn state(label: &str, g: &Game, c: &Card, stats: (u16, u16)) {
    let p = g.player(One);
    println!(
        "TRACE sticker-play-{label}|{}|{}/{}|{}|{}|{}|{}|{}",
        c.display_name(),
        stats.0,
        stats.1,
        c.stickers().len(),
        p.tickets,
        g.available_stickers(One, p.tickets).len(),
        g.stack_size(),
        p.life
    );
}
fn words(cat: &Catalog, name: &str, land: &str, phase: Phase) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing name sticker trace card")?);
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(Sheet::parse(
            cat.get("Eldrazi Guacamole Tightrope").unwrap(),
        )?)],
        42,
    );
    for _ in 0..6 {
        p.put_in_play(card(land)?);
    }
    p.library = vec![card("Forest")?; 7];
    p.hand.push(card(name)?);
    let mut g = Game::new([p, Player::default()]);
    g.phase = phase;
    let suffix = if phase == Phase::Main2 { "-main2" } else { "" };
    let state = |phase: &str, g: &Game, c: &Card, counters: u16| {
        let p = g.player(One);
        println!(
            "TRACE sticker-word-{name}{suffix}-{phase}|{}|{}|{counters}|{}|{}|{}|{}|{}",
            c.display_name(),
            c.stickers().len(),
            p.mana_pool.iter().filter(|&&m| m == 8).count(),
            p.life,
            p.hand.len(),
            p.library.len(),
            g.stack_size()
        );
    };
    state("hand", &g, &g.player(One).hand[0], 0);
    g.cast_main(0, Target::None)?;
    state("cast", &g, g.stack_cards().next().unwrap(), 0);
    g.resolve_top()?;
    let position = |g: &Game| {
        g.player(One)
            .battlefield
            .iter()
            .position(|b| b.card.name == name)
            .unwrap()
    };
    let entry = &g.player(One).battlefield[position(&g)];
    state("enters", &g, &entry.card, entry.plus_one_counters);
    g.resolve_stack()?;
    let host = &g.player(One).battlefield[position(&g)];
    state("resolved", &g, &host.card, host.plus_one_counters);
    g.move_from_battlefield(One, host.id, Destination::Hand)?;
    state("bounced", &g, g.player(One).hand.last().unwrap(), 0);
    Ok(())
}
fn shared_abilities(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::{cauldron::GraveyardCard, depths::PermanentRef};
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing sticker sharing fixture")?);
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(Sheet::parse(
            cat.get("Ancestral Hot Dog Minotaur").unwrap(),
        )?)],
        42,
    );
    for n in [
        "Pin Collection",
        "Grizzly Bears",
        "Clandestine Chameleon",
        "Plains",
        "Plains",
    ] {
        p.put_in_play(card(n)?);
    }
    p.battlefield[0].attached_to = Some(1);
    p.graveyard.push(card("Grizzly Bears")?);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    for stage in [
        "equipped",
        "flying",
        "afflict",
        "reequipped",
        "corpse-hidden",
        "pins-graveyard",
        "pins-hidden",
    ] {
        match stage {
            "flying" | "afflict" => {
                let keyword = if stage == "flying" {
                    "Flying"
                } else {
                    "Afflict:2"
                };
                let id = g
                    .available_stickers(One, u16::MAX)
                    .into_iter()
                    .find(|(_, s)| s.keywords == keyword)
                    .unwrap()
                    .0;
                if stage == "flying" {
                    g.place_sticker(
                        One,
                        id,
                        PermanentRef {
                            controller: One,
                            id: 0,
                        },
                        0,
                        true,
                    )?;
                } else {
                    g.place_sticker(
                        One,
                        id,
                        GraveyardCard {
                            owner: One,
                            id: g.player(One).graveyard[0].graveyard_id.unwrap(),
                        },
                        0,
                        true,
                    )?;
                }
            }
            "reequipped" => {
                g.equip(0, 2)?;
                g.resolve_stack()?;
            }
            "corpse-hidden" | "pins-hidden" => g.move_from_graveyard(One, 0, Destination::Hand)?,
            "pins-graveyard" => g.move_from_battlefield(One, 0, Destination::Graveyard)?,
            _ => {}
        }
        let body = |id| {
            g.player(One)
                .battlefield
                .iter()
                .find(|b| b.id == id)
                .unwrap()
        };
        let bear = body(1);
        let chameleon = body(2);
        let (bp, bt) = bear.power_toughness().unwrap();
        let (cp, ct) = chameleon.power_toughness().unwrap();
        println!(
            "TRACE sticker-share-{stage}|{bp}/{bt}|{}|{}|{cp}/{ct}|{}|{}|{}",
            bear.keywords().flying,
            bear.card.stickers().len(),
            chameleon.keywords().flying,
            chameleon
                .card
                .afflict_abilities()
                .map(u32::from)
                .sum::<u32>(),
            chameleon.card.stickers().len()
        );
    }
    Ok(())
}
fn shared_activation(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::depths::PermanentRef;
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing shared activation fixture")?);
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(Sheet::parse(
            cat.get("Unhinged Beast Hunt").unwrap(),
        )?)],
        42,
    );
    p.put_in_play(card("Clandestine Chameleon")?);
    p.put_in_play(card("Grizzly Bears")?);
    let mut q = Player::default();
    q.hand = vec![card("Mind Control")?; 2];
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    for stage in [
        "before",
        "sticker",
        "donor-stolen",
        "recipient-stolen",
        "donor-hidden",
        "recipient-hidden",
    ] {
        match stage {
            "sticker" => {
                let id = g
                    .available_stickers(One, u16::MAX)
                    .into_iter()
                    .find(|(_, s)| s.slot == "STK7")
                    .unwrap()
                    .0;
                g.place_sticker(
                    One,
                    id,
                    PermanentRef {
                        controller: One,
                        id: 1,
                    },
                    0,
                    true,
                )?;
            }
            "donor-stolen" | "recipient-stolen" => {
                let id = u64::from(stage == "donor-stolen");
                g.cast_without_paying(
                    Two,
                    0,
                    Target::Creature {
                        controller: One,
                        id,
                    },
                )?;
                g.resolve_stack()?;
            }
            "donor-hidden" | "recipient-hidden" => {
                let name = if stage == "donor-hidden" {
                    "Grizzly Bears"
                } else {
                    "Clandestine Chameleon"
                };
                let id = g
                    .player(Two)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == name)
                    .unwrap()
                    .id;
                g.move_from_battlefield(Two, id, Destination::Hand)?;
            }
            _ => {}
        }
        let host = [One, Two]
            .iter()
            .flat_map(|&s| g.player(s).battlefield.iter().map(|b| &b.card))
            .chain(g.player(One).hand.iter())
            .find(|c| c.name == "Clandestine Chameleon")
            .unwrap();
        println!(
            "TRACE sticker-share-activation-{stage}|{}|{}",
            host.board_abilities.len(),
            host.stickers().len()
        );
    }
    Ok(())
}
fn ambassador(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::depths::PermanentRef;
    for mode in [
        "none",
        "response",
        "lost",
        "opponent",
        "departed",
        "timestamp",
    ] {
        let card = |n: &str| parse_card(cat.get(n).ok_or("missing Ambassador fixture")?);
        let mut p = Player::default();
        p.put_in_play(card("Ambassador Blorpityblorpboop")?);
        p.put_in_play(card("Sol Ring")?);
        let mut q = Player::default();
        q.put_in_play(card("Grizzly Bears")?);
        let sheet = Arc::new(Sheet::parse(
            cat.get("Eldrazi Guacamole Tightrope").unwrap(),
        )?);
        p.reveal_sticker_sheets(vec![Arc::clone(&sheet)], 42);
        q.reveal_sticker_sheets(vec![sheet], 42);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if mode == "opponent" {
            g.active = Two;
        }
        let pt = |g: &mut Game, seat, id, slot| {
            let sticker = g
                .available_stickers(seat, u16::MAX)
                .into_iter()
                .find(|(_, s)| s.slot == slot)
                .unwrap()
                .0;
            g.place_sticker(
                seat,
                sticker,
                PermanentRef {
                    controller: seat,
                    id,
                },
                0,
                true,
            )
        };
        pt(&mut g, Two, 0, "STK10")?;
        if !matches!(mode, "none" | "response") {
            pt(&mut g, One, 1, "STK10")?;
        }
        if mode == "opponent" {
            pt(&mut g, One, 1, "STK9")?;
        }
        for stage in ["start", "trigger", "response", "resolved", "later"] {
            match stage {
                "trigger" => g.advance()?,
                "response" => match mode {
                    "response" => pt(&mut g, One, 1, "STK10")?,
                    "lost" => {
                        g.move_from_battlefield(One, 1, Destination::Hand)?;
                    }
                    "departed" => {
                        g.move_from_battlefield(One, 0, Destination::Hand)?;
                    }
                    _ => {}
                },
                "resolved" => g.resolve_stack()?,
                "later" if mode == "timestamp" => pt(&mut g, One, 0, "STK9")?,
                "later" if g.player(One).battlefield.iter().any(|b| b.id == 1) => {
                    g.move_from_battlefield(One, 1, Destination::Hand)?;
                }
                _ => {}
            }
            let stats = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.id == 0)
                .and_then(|b| b.signed_power_toughness())
                .map_or_else(|| "-".into(), |(p, t)| format!("{p}/{t}"));
            println!(
                "TRACE sticker-ambassador-{mode}-{stage}|{stats}|{}",
                g.stack_size()
            );
        }
    }
    Ok(())
}
fn land_stats(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::depths::PermanentRef;
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing creature land fixture")?);
    let mut p = Player::default();
    p.put_in_play(card("Mutavault")?);
    for _ in 0..7 {
        p.put_in_play(card("Island")?);
    }
    p.put_in_play(card("Forest")?);
    p.hand.push(card("Life and Limb")?);
    p.reveal_sticker_sheets(
        vec![Arc::new(Sheet::parse(
            cat.get("Eldrazi Guacamole Tightrope").unwrap(),
        )?)],
        42,
    );
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let land = PermanentRef {
        controller: One,
        id: 0,
    };
    for step in [
        "sticker",
        "animate",
        "later-sticker",
        "limb",
        "animate-again",
        "grave",
    ] {
        match step {
            "sticker" | "later-sticker" => {
                let slot = if step == "sticker" { "STK10" } else { "STK9" };
                let (id, _) = g
                    .available_stickers(One, u16::MAX)
                    .into_iter()
                    .find(|(_, s)| s.slot == slot)
                    .unwrap();
                g.place_sticker(One, id, land, 0, true)?;
            }
            "animate" | "animate-again" => g.activate_animation(land)?,
            "limb" => g.cast_main(0, Target::None)?,
            "grave" => {
                g.move_from_battlefield(One, 0, Destination::Graveyard)?;
            }
            _ => unreachable!(),
        }
        g.resolve_stack()?;
        let (pt, count) = if step == "grave" {
            (None, g.player(One).graveyard[0].stickers().len())
        } else {
            let b = &g.player(One).battlefield[0];
            (b.signed_power_toughness(), b.card.stickers().len())
        };
        let stats = pt.map_or_else(|| "-".into(), |(p, t)| format!("{p}/{t}"));
        println!("TRACE sticker-land-{step}|{stats}|{count}");
    }
    Ok(())
}
fn power_damage(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::{CastFrom, depths::PermanentRef};
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing power damage fixture")?);
    for mode in [
        "none",
        "sheet",
        "weak",
        "touch",
        "lose-source",
        "lose-target",
        "lose-both",
        "pump",
        "counter",
        "walker",
    ] {
        let mut p = Player::default();
        for _ in 0..4 {
            p.put_in_play(card("Forest")?);
        }
        p.put_in_play(card(if mode == "touch" {
            "Vampire Nighthawk"
        } else {
            "Grizzly Bears"
        })?);
        if mode == "sheet" {
            p.reveal_sticker_sheets(
                vec![Arc::new(Sheet::parse(
                    cat.get("Eldrazi Guacamole Tightrope").unwrap(),
                )?)],
                42,
            );
            p.tickets = 1;
        }
        let name = match mode {
            "pump" => "Clear Shot",
            "counter" => "Hunter's Edge",
            "walker" => "Bite Down",
            _ => "Finishing Move",
        };
        p.hand.push(card(name)?);
        let mut q = Player::default();
        q.put_in_play(card(match mode {
            "walker" => "Jace Beleren",
            "weak" | "touch" => "Colossal Dreadmaw",
            "pump" | "counter" => "Hill Giant",
            _ => "Grizzly Bears",
        })?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let mine = PermanentRef {
            controller: One,
            id: 4,
        };
        let target = PermanentRef {
            controller: Two,
            id: 0,
        };
        println!(
            "TRACE sticker-damage-{mode}-willing|{}",
            g.choose_hand_modes(One, 0).is_some()
        );
        g.cast_target_clauses(
            One,
            CastFrom::Hand(0),
            &[&[mine.target()], &[target.target()]],
        )?;
        for stage in ["cast", "response", "resolved"] {
            if stage == "response" {
                if matches!(mode, "lose-source" | "lose-both") {
                    g.move_from_battlefield(One, mine.id, Destination::Hand)?;
                }
                if matches!(mode, "lose-target" | "lose-both") {
                    g.move_from_battlefield(Two, target.id, Destination::Hand)?;
                }
            } else if stage == "resolved" {
                g.resolve_stack()?;
            }
            let source = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.id == mine.id)
                .map_or_else(
                    || "-".into(),
                    |b| {
                        let (p, t) = b.signed_power_toughness().unwrap();
                        format!("{p}/{t}/{}", b.card.stickers().len())
                    },
                );
            let hit = g.player(Two).battlefield.first().map_or_else(
                || "-".into(),
                |b| format!("{}/{}", b.marked_damage(), b.loyalty_counters),
            );
            println!(
                "TRACE sticker-damage-{mode}-{stage}|{source}|{hit}|{}|{}|{}",
                g.player(One).life,
                g.player(One).tickets,
                g.stack_size()
            );
        }
    }
    Ok(())
}
fn choose_letter(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::{depths::PermanentRef, tap_creatures::Activation};
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(Sheet::parse(
            cat.get("Eldrazi Guacamole Tightrope").unwrap(),
        )?)],
        42,
    );
    for name in ["_____ _____ Rocketship", "Grizzly Bears"] {
        p.put_in_play(parse_card(cat.get(name).unwrap())?);
    }
    let host = PermanentRef {
        controller: One,
        id: 0,
    };
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    for word in ["Guacamole", "Eldrazi"] {
        let id = g
            .available_stickers(One, 0)
            .into_iter()
            .find(|(_, s)| s.word == word)
            .unwrap()
            .0;
        g.place_sticker(One, id, host, 0, false)?;
    }
    g.activate_tapping_creatures(&Activation {
        source: host,
        creatures: vec![1],
    })?;
    g.resolve_stack()?;
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true)?;
    for label in ["attacks", "resolved"] {
        if label == "resolved" {
            g.resolve_stack()?;
        }
        let b = &g.player(One).battlefield[0];
        let (p, t) = b.power_toughness().unwrap();
        println!(
            "TRACE sticker-letter-{label}|{}|{}|{p}/{t}|{}",
            b.card.display_name(),
            b.chosen_letter.map(String::from).unwrap_or_default(),
            g.stack_size()
        );
    }
    Ok(())
}
pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let mut sheets = cat.sticker_sheets().collect::<Result<Vec<_>, _>>()?;
    sheets.sort_by_key(|s| s.name);
    for sheet in &sheets {
        for s in &sheet.stickers {
            println!(
                "TRACE sticker-sheet-{}|{}|{}|{}|{}|{}",
                sheet.name,
                s.slot,
                s.kind.label(),
                s.tickets,
                s.description(),
                s.vowels()
            );
        }
    }
    let card = |name: &str| parse_card(cat.get(name).ok_or("missing sticker trace card")?);
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(Sheet::parse(
            cat.get("Eldrazi Guacamole Tightrope").unwrap(),
        )?)],
        42,
    );
    p.tickets = 2;
    p.put_in_play(card("Squire")?);
    for _ in 0..3 {
        p.put_in_play(card("Mountain")?);
    }
    p.hand.push(card("Ticketomaton")?);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let board = |label: &str, g: &Game| {
        let s = &g.player(One).battlefield[0];
        state(label, g, &s.card, s.power_toughness().unwrap());
    };
    board("start", &g);
    g.cast_main(0, Target::None)?;
    board("cast", &g);
    g.resolve_top()?;
    board("enters", &g);
    g.resolve_stack()?;
    board("resolved", &g);
    g.move_from_battlefield(One, 0, Destination::Graveyard)?;
    let zones = |label: &str, g: &Game, c: &Card| -> Result<(), String> {
        let Permanent::Creature {
            power, toughness, ..
        } = c.permanent
        else {
            return Err("expected Squire".into());
        };
        state(label, g, c, c.sticker_stats().unwrap_or((power, toughness)));
        Ok(())
    };
    zones("graveyard", &g, &g.player(One).graveyard[0])?;
    g.move_from_graveyard(One, 0, Destination::Hand)?;
    zones("hand", &g, &g.player(One).hand[0])?;
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(Sheet::parse(
            cat.get("Unhinged Beast Hunt").unwrap(),
        )?)],
        42,
    );
    p.put_in_play(card("Grizzly Bears")?);
    let mut q = Player::default();
    for n in ["Squire", "Hill Giant"] {
        q.put_in_play(card(n)?);
    }
    let mut g = Game::new([p, q]);
    let (id, _) = g
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.slot == "STK8")
        .unwrap();
    g.place_sticker(
        One,
        id,
        forge_native::game::depths::PermanentRef {
            controller: One,
            id: 0,
        },
        0,
        true,
    )?;
    g.phase = Phase::Combat;
    for label in ["before", "attack", "resolved"] {
        if label == "attack" {
            g.declare_attackers(&[0], |_| true)?;
        } else if label == "resolved" {
            g.resolve_stack()?;
        }
        println!(
            "TRACE sticker-attack-{label}|{}|{}|{}|{}",
            g.player(One).battlefield[0].tapped,
            g.player(Two).battlefield[0].tapped,
            g.player(Two).battlefield[1].tapped,
            g.stack_size()
        );
    }
    for (name, land) in [
        ("_____ Goblin", "Mountain"),
        ("_____ Bird Gets the Worm", "Plains"),
        ("_____-o-saurus", "Forest"),
        ("Wizards of the _____", "Island"),
        ("_____ _____ Rocketship", "Mountain"),
    ] {
        words(cat, name, land, Phase::Main1)?;
    }
    words(cat, "Wizards of the _____", "Island", Phase::Main2)?;
    choose_letter(cat)?;
    ambassador(cat)?;
    power_damage(cat)?;
    land_stats(cat)?;
    shared_abilities(cat)?;
    shared_activation(cat)
}
