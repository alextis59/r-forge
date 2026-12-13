use super::*;
use forge_native::game::{
    Phase, Seat, card_identity::PlayerZone, cauldron::GraveyardCard, graveyard_recovery::Play,
};

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    death_recovery(db)?;
    typed_fetch(db)?;
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown card {n}"))?);
    for line in include_str!("../../fixtures/graveyard-recovery.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let [label, name, target, owner, response, lands]: [&str; 6] = line
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "invalid recovery fixture")?;
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card(name)?);
        let source = p.battlefield[0].id;
        p.battlefield[0].summoning_sick = false;
        for land in lands.split('|').filter(|l| *l != "-") {
            p.put_in_play(card(land)?);
        }
        for land in ["Island", "Swamp", "Swamp", "Swamp"] {
            q.put_in_play(card(land)?);
        }
        p.library.push(card("Mountain")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let owner = if owner == "self" { One } else { Two };
        let target = if target == "-" {
            None
        } else {
            g.add_card_to_zone(owner, PlayerZone::Graveyard, card(target)?);
            Some(GraveyardCard {
                owner,
                id: g
                    .player(owner)
                    .graveyard
                    .last()
                    .unwrap()
                    .graveyard_id
                    .unwrap(),
            })
        };
        let mut activated = false;
        for ability in 0..g.player(One).battlefield[0].card.graveyard_recovery.len() {
            if g.activate_graveyard_recovery(
                One,
                Play {
                    source,
                    ability,
                    target,
                },
            )
            .is_ok()
            {
                activated = true;
                break;
            }
        }
        if !activated {
            return Err(format!("cannot activate {label}"));
        }
        let trace = |g: &Game, step: &str| {
            let p = g.player(One);
            let host = p
                .battlefield
                .iter()
                .find(|b| b.id == source)
                .map_or("gone", |b| if b.tapped { "tapped" } else { "ready" });
            let names = |cards: &[Card]| {
                let mut n: Vec<_> = cards.iter().map(|c| c.name).collect();
                n.sort();
                n.join(",")
            };
            let library = |s: Seat| {
                g.player(s)
                    .library
                    .iter()
                    .rev()
                    .map(|c| c.name)
                    .collect::<Vec<_>>()
                    .join(",")
            };
            println!(
                "TRACE recovery-{label}-{step}|{}|{}|{host}|{}|{}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                p.life,
                p.battlefield
                    .iter()
                    .filter(|b| b.tapped && b.card.has_type("Basic"))
                    .count(),
                names(&p.hand),
                names(&p.graveyard),
                names(&p.exile),
                library(One),
                names(&g.player(Two).graveyard),
                names(&g.player(Two).exile),
                library(Two)
            );
        };
        trace(&g, "paid");
        if response != "-" {
            g.add_card_to_zone(Two, PlayerZone::Hand, card(response)?);
            let to = match response {
                "Stifle" => Target::Ability(g.abilities_on_stack().last().unwrap().id),
                "Coffin Purge" => {
                    let t = target.unwrap();
                    Target::Graveyard {
                        owner: t.owner,
                        first: t.id,
                        second: None,
                    }
                }
                "Murder" => Target::Creature {
                    controller: One,
                    id: source,
                },
                _ => return Err("unknown recovery response".into()),
            };
            g.cast_with_priority(Two, CastFrom::Hand(0), to, 0)?;
            g.resolve_top()?;
            trace(&g, "answered");
        }
        g.resolve_stack()?;
        trace(&g, "done");
    }
    for spell in ["Second Sunrise", "Faith's Reward"] {
        for counter in [false, true] {
            sunrise(db, spell, counter)?;
        }
    }
    for response in ["pass", "Stifle", "Disenchant"] {
        rest_in_peace(db, response)?;
    }
    for case in ["all-legal", "one-left", "none-left", "zero", "ai"] {
        distorting_wake(db, case)?;
    }
    Ok(())
}

fn typed_fetch(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing fetch land trace card")?);
    for mode in ["dual", "tapped", "stifle", "no-match", "mirage"] {
        let host = if mode == "mirage" {
            "Flood Plain"
        } else {
            "Flooded Strand"
        };
        let land = match mode {
            "tapped" => "Glacial Floodplain",
            "no-match" => "Wastes",
            _ => "Tundra",
        };
        let mut p = Player::default();
        p.put_in_play(card(host)?);
        p.battlefield[0].tapped = false;
        p.library.push(card(land)?);
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        g.activate_basic_land_search(One, g.player(One).battlefield[0].id)?;
        let state = |step: &str, g: &Game| {
            let p = g.player(One);
            let lib: Vec<_> = p.library.iter().rev().map(|c| c.name).collect();
            let mut board: Vec<_> = p.battlefield.iter().map(|b| b.card.name).collect();
            board.sort();
            let mut grave: Vec<_> = p.graveyard.iter().map(|c| c.name).collect();
            grave.sort();
            println!(
                "TRACE typed-fetch-{mode}-{step}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                p.life,
                lib.join(","),
                board.join(","),
                p.battlefield.iter().any(|b| b.tapped),
                grave.join(",")
            );
        };
        state("paid", &g);
        if mode == "stifle" {
            let top = g.abilities_on_stack().next_back().unwrap().id;
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island")?);
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)?;
        }
        g.resolve_stack()?;
        state("resolved", &g);
    }
    Ok(())
}

fn death_recovery(db: &Catalog) -> Result<(), String> {
    use forge_native::game::Destination;
    let card = |n: &str| parse_card(db.get(n).ok_or("missing death recovery card")?);
    for (mode, host, target) in [
        ("self", "Golgari Thug", ""),
        ("other", "Myr Retriever", "Memnite"),
        ("spell", "Living Lightning", "Shock"),
        ("battlefield", "Driver of the Dead", "Grizzly Bears"),
        ("vanished", "Living Lightning", "Shock"),
        ("no-other", "Myr Retriever", ""),
    ] {
        let mut p = Player::default();
        p.put_in_play(card(host)?);
        let mut q = Player::default();
        for _ in 0..3 {
            q.put_in_play(card("Swamp")?);
        }
        q.hand.push(card("Murder")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        if !target.is_empty() {
            g.add_card_to_zone(One, PlayerZone::Graveyard, card(target)?);
        }
        let id = g.player(One).battlefield[0].id;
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
        let state = |step: &str, g: &Game| {
            let p = g.player(One);
            let sorted = |cards: &[Card]| {
                let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
                names.sort();
                names.join(",")
            };
            let mut board: Vec<_> = p.battlefield.iter().map(|b| b.card.name).collect();
            board.sort();
            let library: Vec<_> = p.library.iter().rev().map(|c| c.name).collect();
            println!(
                "TRACE death-recovery-{mode}-{step}|{}|{}|{}|{}|{}",
                g.stack_size(),
                sorted(&p.graveyard),
                library.join(","),
                sorted(&p.hand),
                board.join(",")
            );
        };
        state("died", &g);
        if mode == "vanished" {
            g.move_from_graveyard(One, 0, Destination::Hand)?;
        }
        g.resolve_stack()?;
        state("finished", &g);
    }
    Ok(())
}

fn sunrise(db: &Catalog, spell: &str, counter: bool) -> Result<(), String> {
    use forge_native::game::Destination;
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown card {n}"))?);
    let (mut p, mut q) = (Player::default(), Player::default());
    for name in [
        "Plains",
        "Plains",
        "Plains",
        "Plains",
        "Wastes",
        "Jace Beleren",
        "Conjurer's Bauble",
    ] {
        p.put_in_play(card(name)?);
    }
    for n in ["Island", "Grizzly Bears"] {
        q.put_in_play(card(n)?);
    }
    p.library.push(card("Mountain")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let depart = |g: &mut Game, seat, name: &str| -> Result<(), String> {
        let id = g
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .ok_or("missing departure")?
            .id;
        Ok(g.move_from_battlefield(seat, id, Destination::Graveyard)?)
    };
    depart(&mut g, One, "Wastes")?;
    g.turn += 1;
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Sol Ring")?);
    depart(&mut g, One, "Jace Beleren")?;
    depart(&mut g, Two, "Grizzly Bears")?;
    g.add_card_to_zone(One, PlayerZone::Hand, card(spell)?);
    g.cast_from(CastFrom::Hand(0), Target::None)?;
    let source = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Conjurer's Bauble")
        .unwrap()
        .id;
    g.activate_graveyard_recovery(
        One,
        Play {
            source,
            ability: 0,
            target: None,
        },
    )?;
    let trace = |g: &Game, step: &str| {
        println!(
            "TRACE sunrise-{spell}-{counter}-{step}|{}|{}|{}|{}|{}|{}|{}",
            g.stack_size(),
            zone_names(g, One, PlayerZone::Battlefield),
            zone_names(g, One, PlayerZone::Graveyard),
            zone_names(g, One, PlayerZone::Hand),
            zone_names(g, Two, PlayerZone::Battlefield),
            zone_names(g, Two, PlayerZone::Graveyard),
            zone_names(g, One, PlayerZone::Library)
        );
    };
    trace(&g, "paid");
    if counter {
        let id = g.abilities_on_stack().last().unwrap().id;
        g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
        g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
    }
    g.resolve_top()?;
    trace(&g, "response");
    g.resolve_stack()?;
    trace(&g, "done");
    Ok(())
}

fn zone_names(g: &Game, seat: Seat, zone: PlayerZone) -> String {
    let p = g.player(seat);
    let mut names: Vec<_> = match zone {
        PlayerZone::Battlefield => p.battlefield.iter().map(|b| b.card.name).collect(),
        PlayerZone::Graveyard => p.graveyard.iter().map(|c| c.name).collect(),
        PlayerZone::Exile => p.exile.iter().map(|c| c.name).collect(),
        PlayerZone::Hand => p.hand.iter().map(|c| c.name).collect(),
        PlayerZone::Library => p.library.iter().rev().map(|c| c.name).collect(),
        _ => unreachable!(),
    };
    if zone != PlayerZone::Library {
        names.sort();
    }
    names.join(",")
}

fn rest_in_peace(db: &Catalog, response: &str) -> Result<(), String> {
    use PlayerZone::{Battlefield, Exile, Graveyard};
    use forge_native::game::Destination;
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown card {n}"))?);
    let (mut p, mut q) = (Player::default(), Player::default());
    for name in ["Plains", "Plains"] {
        p.put_in_play(card(name)?);
    }
    for name in ["Island", "Plains", "Ornithopter"] {
        q.put_in_play(card(name)?);
    }
    let creature = q.battlefield.last().unwrap().id;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, Graveyard, card("Grizzly Bears")?);
    g.add_card_to_zone(Two, Graveyard, card("Mountain")?);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Rest in Peace")?);
    g.cast_from(CastFrom::Hand(0), Target::None)?;
    g.resolve_top()?;
    let trace = |g: &Game, step: &str| {
        println!(
            "TRACE rest-in-peace-{response}-{step}|{}|{}|{}|{}|{}|{}|{}",
            g.stack_size(),
            zone_names(g, One, Battlefield),
            zone_names(g, Two, Battlefield),
            zone_names(g, One, Graveyard),
            zone_names(g, Two, Graveyard),
            zone_names(g, One, Exile),
            zone_names(g, Two, Exile)
        );
    };
    g.move_from_battlefield(Two, creature, Destination::Graveyard)?;
    trace(&g, "entered");
    if response != "pass" {
        let target = match response {
            "Stifle" => Target::Ability(
                g.abilities_on_stack()
                    .last()
                    .ok_or("missing entry trigger")?
                    .id,
            ),
            "Disenchant" => Target::Creature {
                controller: One,
                id: g
                    .player(One)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == "Rest in Peace")
                    .ok_or("missing enchantment")?
                    .id,
            },
            _ => return Err(format!("unknown response {response}")),
        };
        g.add_card_to_zone(Two, PlayerZone::Hand, card(response)?);
        g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        g.resolve_top()?;
        trace(&g, "answered");
    }
    g.resolve_stack()?;
    trace(&g, "done");
    Ok(())
}

fn distorting_wake(db: &Catalog, case: &str) -> Result<(), String> {
    use PlayerZone::{Battlefield, Hand};
    use forge_native::game::{Destination, depths::PermanentRef};
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown card {n}"))?);
    let (mut p, mut q) = (Player::default(), Player::default());
    for _ in 0..6 {
        p.put_in_play(card("Island")?);
    }
    p.put_in_play(card("Ornithopter")?);
    for n in ["Runeclaw Bear", "Colossal Dreadmaw"] {
        q.put_in_play(card(n)?);
    }
    let own = PermanentRef {
        controller: One,
        id: p.battlefield.last().unwrap().id,
    };
    let bear = PermanentRef {
        controller: Two,
        id: q.battlefield[0].id,
    };
    p.hand.push(card("Distorting Wake")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let source = CastFrom::Hand(0);
    let targets = match case {
        "ai" => g.preferred_bounce_targets(One, source),
        "zero" => Vec::new(),
        _ => vec![own, bear],
    };
    let x = targets.len() as u16;
    let mut names: Vec<_> = targets
        .iter()
        .map(|t| {
            g.player(t.controller)
                .battlefield
                .iter()
                .find(|b| b.id == t.id)
                .unwrap()
                .card
                .name
        })
        .collect();
    names.sort();
    let names = names.join(",");
    if case == "ai" {
        g.try_ai_cast(source, |_| Target::None)?;
    } else {
        g.cast_returning_x_nonlands(One, source, x, &targets)?;
    }
    let trace = |g: &Game, step: &str| {
        println!(
            "TRACE wake-{case}-{step}|{x}|{names}|{}|{}|{}|{}|{}|{}|{}",
            g.stack_size(),
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            zone_names(g, One, Battlefield),
            zone_names(g, Two, Battlefield),
            zone_names(g, One, Hand),
            zone_names(g, Two, Hand),
            zone_names(g, One, PlayerZone::Graveyard)
        );
    };
    trace(&g, "paid");
    if matches!(case, "one-left" | "none-left") {
        g.move_from_battlefield(One, own.id, Destination::Graveyard)?;
        if case == "none-left" {
            g.move_from_battlefield(Two, bear.id, Destination::Graveyard)?;
        }
    }
    g.resolve_top()?;
    trace(&g, "done");
    Ok(())
}
