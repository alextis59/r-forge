use super::*;
use forge_native::game::{Phase, Seat, card_identity::PlayerZone};

fn location(game: &Game, name: &str) -> Result<Target, String> {
    for s in [One, Two] {
        if let Some(b) = game
            .player(s)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
        {
            return Ok(Target::Creature {
                controller: s,
                id: b.id,
            });
        }
    }
    Err(format!("missing {name}"))
}
fn cast<'a>(
    g: &mut Game<'a>,
    cat: &'a Catalog,
    spell: &str,
    actor: Seat,
    target: Target,
) -> Result<(), String> {
    let i = g.player(actor).hand.len();
    g.add_card_to_zone(
        actor,
        PlayerZone::Hand,
        parse_card(cat.get(spell).ok_or("missing spell")?)?,
    );
    if spell == "Clever Concealment" {
        let Target::Creature { controller, id } = target else {
            return Err("select a permanent".into());
        };
        if controller != actor {
            return Err("select a controlled permanent".into());
        }
        g.cast_targeting_controlled_permanents(actor, CastFrom::Hand(i), &[id])?;
    } else {
        g.cast_with_priority(actor, CastFrom::Hand(i), target, 0)?;
    }
    Ok(())
}
fn trace(mode: &str, step: &str, g: &Game) {
    let board = |seat| {
        let mut rows = Vec::new();
        for b in &g.player(seat).battlefield {
            if b.card.name == "Grizzly Bears" {
                let (p, t) = b.power_toughness().unwrap();
                rows.push(format!(
                    "bear/{}/{}/{}/{}",
                    p,
                    t,
                    b.has_haste(),
                    b.keywords().trample
                ));
            } else if let Some(host) = b.enchanted {
                let card = &g
                    .player(host.controller)
                    .battlefield
                    .iter()
                    .find(|x| x.id == host.id)
                    .unwrap()
                    .card;
                rows.push(format!("{}/{}", b.card.name, card.name));
            } else if b.card.is_land() && b.card.has_type("Basic") {
                rows.push(format!("{}/{}", b.card.name, b.tapped));
            }
        }
        rows.sort();
        rows.join(",")
    };
    let dead = |seat| {
        let p = g.player(seat);
        [
            ("Exile", &p.exile),
            ("Hand", &p.hand),
            ("Graveyard", &p.graveyard),
        ]
        .into_iter()
        .find(|(_, v)| v.iter().any(|c| c.name == "Grizzly Bears"))
        .map_or("-", |(s, _)| s)
    };
    println!(
        "TRACE layers-{mode}-{step}|{}|{}|{}|{}|{}",
        board(One),
        board(Two),
        dead(One),
        dead(Two),
        g.stack_size()
    );
}
pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    damage(cat)?;
    linked(cat)?;
    let card = |n| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "cleanup",
        "threaten",
        "mutiny",
        "trample",
        "instinct",
        "path",
        "response",
        "bounce",
        "fizzle",
        "aura-falls",
        "aura-stolen",
        "inner-destroyed",
        "outer-destroyed",
        "temporary-over-aura",
        "own-target",
        "phase-aura",
        "phase-bear",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        for a in [&mut p, &mut q] {
            for _ in 0..6 {
                a.put_in_play(card("Tundra")?);
            }
            for _ in 0..4 {
                a.put_in_play(card("Plateau")?);
            }
            a.put_in_play(card("Vedalken Orrery")?);
        }
        p.library.push(card("Forest")?);
        q.library.push(card("Island")?);
        let owner = if mode == "own-target" { &mut p } else { &mut q };
        owner.put_in_play(card("Grizzly Bears")?);
        owner.battlefield.last_mut().unwrap().tapped = true;
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let first = match mode {
            "aura-falls"
            | "aura-stolen"
            | "outer-destroyed"
            | "inner-destroyed"
            | "temporary-over-aura"
            | "phase-aura"
            | "phase-bear" => "Mind Control",
            "response" | "fizzle" => "Path to Exile",
            "mutiny" => "Mark of Mutiny",
            "threaten" => "Threaten",
            "instinct" => "Traitorous Instinct",
            "trample" => "Traitorous Blood",
            _ => "Act of Treason",
        };
        let bear = location(&g, "Grizzly Bears")?;
        cast(&mut g, cat, first, One, bear)?;
        if mode == "response" {
            cast(&mut g, cat, "Act of Treason", One, bear)?;
        }
        if mode == "fizzle" {
            cast(&mut g, cat, "Unsummon", Two, bear)?;
        }
        g.resolve_top()?;
        trace(mode, "first", &g);
        let second = match mode {
            "path" => Some(("Path to Exile", One, "Grizzly Bears")),
            "bounce" => Some(("Unsummon", Two, "Grizzly Bears")),
            "aura-falls" => Some(("Disenchant", Two, "Mind Control")),
            "aura-stolen" | "outer-destroyed" | "inner-destroyed" => {
                Some(("Confiscate", Two, "Mind Control"))
            }
            "temporary-over-aura" => Some(("Act of Treason", Two, "Grizzly Bears")),
            "phase-aura" => Some(("Clever Concealment", One, "Mind Control")),
            "phase-bear" => Some(("Reality Ripple", Two, "Grizzly Bears")),
            _ => None,
        };
        if let Some((spell, actor, target)) = second {
            let r = location(&g, target)?;
            cast(&mut g, cat, spell, actor, r)?;
        }
        while g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "second", &g);
        if matches!(mode, "inner-destroyed" | "outer-destroyed") {
            let target = location(
                &g,
                if mode == "inner-destroyed" {
                    "Mind Control"
                } else {
                    "Confiscate"
                },
            )?;
            cast(&mut g, cat, "Disenchant", One, target)?;
        }
        while g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "third", &g);
        g.advance()?;
        g.advance()?;
        trace(mode, "cleanup", &g);
        if matches!(mode, "phase-aura" | "phase-bear") {
            let name = if mode == "phase-bear" {
                "Grizzly Bears"
            } else {
                "Mind Control"
            };
            let id = g
                .player(One)
                .battlefield_including_phased()
                .find(|b| b.card.name == name)
                .ok_or("missing phased permanent")?
                .id;
            g.phase_in(forge_native::game::depths::PermanentRef {
                controller: One,
                id,
            })?;
            trace(mode, "phased-in", &g);
        }
    }
    Ok(())
}

fn damage(cat: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in ["player", "bounced", "hexproof", "hexproof-bounced"] {
        let mut p = Player::default();
        let mut q = Player::default();
        for n in ["Vedalken Orrery", "Mountain", "Mountain", "Mountain"] {
            p.put_in_play(card(n)?);
        }
        for n in [
            "Prodigal Pyromancer",
            "Primal Huntbeast",
            "Lifelink",
            "Island",
        ] {
            q.put_in_play(card(n)?);
        }
        q.battlefield[2].enchanted = Some(forge_native::game::depths::PermanentRef {
            controller: Two,
            id: q.battlefield[0].id,
        });
        q.battlefield[0].summoning_sick = false;
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.check_state_effects();
        let mage = location(&g, "Prodigal Pyromancer")?;
        let Target::Creature { id, .. } = mage else {
            unreachable!()
        };
        let target = if mode.starts_with("hexproof") {
            location(&g, "Primal Huntbeast")?
        } else {
            Target::Player(One)
        };
        g.activate_damage(Two, id, target)?;
        cast(&mut g, cat, "Act of Treason", One, mage)?;
        g.resolve_top()?;
        if mode.ends_with("bounced") {
            let target = location(&g, "Prodigal Pyromancer")?;
            cast(&mut g, cat, "Unsummon", Two, target)?;
        }
        while g.stack_size() > 0 {
            g.resolve_top()?;
        }
        let beast = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Primal Huntbeast")
            .unwrap();
        println!(
            "TRACE layers-ping-{mode}|{}|{}|{}|{}",
            g.player(One).life,
            g.player(Two).life,
            beast.marked_damage(),
            g.stack_size()
        );
    }
    Ok(())
}
fn linked(cat: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    for before in [false, true] {
        let mut p = Player::default();
        let mut q = Player::default();
        for n in ["Swamp", "Swamp", "Swamp", "Plains", "Plains"] {
            p.put_in_play(card(n)?);
        }
        for _ in 0..6 {
            q.put_in_play(card("Island")?);
        }
        q.put_in_play(card("Vedalken Orrery")?);
        q.put_in_play(card("Grizzly Bears")?);
        p.hand.push(card("Oubliette")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.cast_main(0, Target::None)?;
        g.resolve_top()?;
        if !before {
            g.resolve_top()?;
        }
        let prison = location(&g, "Oubliette")?;
        cast(&mut g, cat, "Confiscate", Two, prison)?;
        while g.stack_size() > 0 {
            g.resolve_top()?;
        }
        let mode = format!("prison-{before}");
        trace(&mode, "taken", &g);
        let prison = location(&g, "Oubliette")?;
        cast(&mut g, cat, "Disenchant", One, prison)?;
        while g.stack_size() > 0 {
            g.resolve_top()?;
        }
        if !g
            .player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears" && b.tapped)
        {
            return Err("prison did not release its target tapped".into());
        }
        trace(&mode, "released", &g);
    }
    Ok(())
}
