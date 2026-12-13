use super::*;
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::{CastFrom, Outcome, Phase, depths::PermanentRef, rooms::Door},
    mana::Color::Blue,
};

fn grove_state(mode: &str, step: &str, game: &Game) {
    let p = game.player(One);
    let shroud = p
        .battlefield
        .iter()
        .filter(|b| b.card.name == "Sterling Grove")
        .map(|b| b.shroud_instances().to_string())
        .collect::<String>();
    let worship = |seat| {
        game.player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Worship")
            .unwrap()
            .shroud_instances()
    };
    println!(
        "TRACE grove-{mode}-{step}|{shroud}/{}/{}|{}|{}|{}|{}",
        worship(One),
        worship(Two),
        game.stack_size(),
        p.graveyard.len(),
        p.library.len(),
        p.library.last().map_or("-", |c| c.name)
    );
}

fn arcade_state(doors: u8, spell: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let bear = p
        .battlefield
        .iter()
        .find(|b| b.card.name == "Bear Cub")
        .unwrap();
    let enchanted = |c: &Card| c.has_type("Enchantment");
    let pending = g.stack_cards().any(|c| c.name == spell && enchanted(c));
    let entered = p
        .battlefield
        .iter()
        .any(|b| b.card.name == spell && enchanted(&b.card));
    println!(
        "TRACE arcade-{doors}-{spell}-{step}|{}/{}/{}|{}|{pending}/{entered}|{}",
        enchanted(&bear.card),
        enchanted(&g.player(Two).battlefield[0].card),
        enchanted(
            &p.battlefield
                .iter()
                .find(|b| b.card.is_land())
                .unwrap()
                .card
        ),
        g.stack_size(),
        bear.plus_one_counters
    );
}

fn rancor_state(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let zone = if g.stack_cards().any(|c| c.name == "Rancor") {
        "Stack"
    } else if p.hand.iter().any(|c| c.name == "Rancor") {
        "Hand"
    } else if p.battlefield.iter().any(|b| b.card.name == "Rancor") {
        "Battlefield"
    } else if p.graveyard.iter().any(|c| c.name == "Rancor") {
        "Graveyard"
    } else if p.exile.iter().any(|c| c.name == "Rancor") {
        "Exile"
    } else {
        "-"
    };
    let bear = p.battlefield.iter().find(|b| b.card.name == "Bear Cub");
    println!(
        "TRACE rancor-{mode}-{step}|{zone}|{}|{}|{}",
        g.stack_size(),
        bear.and_then(|b| b.power_toughness()).map_or(0, |v| v.0),
        bear.is_some_and(|b| b.keywords().trample)
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in ["single", "double", "stifle", "miss"] {
        let mut p = Player::default();
        for n in ["Forest", "Worship", "Sterling Grove"] {
            p.put_in_play(card(n)?);
        }
        if mode == "double" {
            p.put_in_play(card("Sterling Grove")?);
        }
        p.library.push(card("Forest")?);
        if mode != "miss" {
            p.library.push(card("Underworld Dreams")?);
        }
        p.library.push(card("Forest")?);
        let mut q = Player::default();
        for n in ["Island", "Worship"] {
            q.put_in_play(card(n)?);
        }
        if mode == "stifle" {
            q.hand.push(card("Stifle")?);
        }
        let mut g = Game::new([p, q]);
        g.check_state_effects();
        let source = g.player(One).battlefield[2].id;
        if matches!(mode, "single" | "miss") {
            for active in [One, Two] {
                for (phase, label) in [
                    (Phase::Main1, "MAIN1"),
                    (Phase::Main2, "MAIN2"),
                    (Phase::End, "END_OF_TURN"),
                ] {
                    g.active = active;
                    g.phase = phase;
                    let want = choose_priority_play(&mut g, One, AiPolicy::default())
                        == Some(PriorityPlay::SacrificeTutor(source));
                    println!("TRACE grove-{mode}-ai-{}-{label}|{want}", active == One);
                }
            }
        }
        g.active = One;
        g.phase = Phase::Main2;
        grove_state(mode, "before", &g);
        g.activate_sacrifice_tutor(One, source)?;
        grove_state(mode, "paid", &g);
        if mode == "stifle" {
            let id = g.abilities_on_stack().last().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
            grove_state(mode, "answered", &g);
        }
        g.resolve_stack()?;
        grove_state(mode, "resolved", &g);
    }
    for doors in 0..=3 {
        for spell in ["Grizzly Bears", "Worship", "Giant Growth"] {
            let mut p = Player::default();
            for n in [
                "Secret Arcade",
                "Forest",
                "Forest",
                "Plains",
                "Plains",
                "Plains",
                "Plains",
                "Bear Cub",
            ] {
                p.put_in_play(card(n)?);
            }
            p.hand.push(card(spell)?);
            let mut q = Player::default();
            q.put_in_play(card("Silvercoat Lion")?);
            let mut g = Game::new([p, q]);
            g.phase = Phase::Main1;
            let room = PermanentRef {
                controller: One,
                id: g.player(One).battlefield[0].id,
            };
            let mut open = Vec::new();
            if doors & 1 != 0 {
                open.push(Door::Left);
            }
            if doors & 2 != 0 {
                open.push(Door::Right);
            }
            g.set_unlocked_doors(room, &open)?;
            arcade_state(doors, spell, "before", &g);
            let target = if spell == "Giant Growth" {
                Target::Creature {
                    controller: One,
                    id: g.player(One).battlefield.last().unwrap().id,
                }
            } else {
                Target::None
            };
            g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
            arcade_state(doors, spell, "cast", &g);
            if doors == 3 && spell == "Grizzly Bears" {
                g.set_unlocked_doors(room, &[Door::Right])?;
                arcade_state(doors, spell, "locked", &g);
            }
            while g.stack_size() > 0 {
                g.resolve_top()?;
                arcade_state(
                    doors,
                    spell,
                    if g.stack_size() == 0 {
                        "done"
                    } else {
                        "trigger"
                    },
                    &g,
                );
            }
        }
    }
    for mode in ["none", "loss", "gain", "mana", "counter"] {
        let mut p = Player::default();
        for n in [
            "Gremlin Tamer",
            "Secret Arcade",
            "Night of Souls' Betrayal",
            "Island",
        ] {
            p.put_in_play(card(n)?);
        }
        p.hand.push(card("Sterling Grove")?);
        if mode == "counter" {
            p.hand.push(card("Stifle")?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        let room = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[1].id,
        };
        g.set_room_snapshot(room, &[Door::Left, Door::Right], &[])?;
        g.put_from_hand_onto_battlefield(One, 0)?;
        let mut n = 0;
        while g.outcome == Outcome::InProgress && g.stack_size() != 0 && n < 110 {
            if n == 30 {
                match mode {
                    "loss" => g.set_life_total(One, g.player(One).life - 1),
                    "gain" => g.set_life_total(One, g.player(One).life + 1),
                    "mana" => {
                        let id = g.player(One).battlefield[3].id;
                        g.activate_mana(One, id, Blue, None)?;
                    }
                    "counter" => {
                        let id = g.abilities_on_stack().last().unwrap().id;
                        g.cast_with_priority(One, CastFrom::Hand(0), Target::Ability(id), 0)?;
                    }
                    _ => {}
                }
            }
            g.resolve_top()?;
            n += 1;
        }
        println!(
            "TRACE arcade-loop-{mode}|{n}|{}|{}|{}",
            g.outcome != Outcome::InProgress,
            g.player(One).life,
            g.stack_size()
        );
    }
    for mode in ["return", "exiled", "stifle", "fizzle"] {
        let mut p = Player::default();
        for n in ["Forest", "Bear Cub"] {
            p.put_in_play(card(n)?);
        }
        p.hand.push(card("Rancor")?);
        let mut q = Player::default();
        for n in ["Mountain", "Island"] {
            q.put_in_play(card(n)?);
        }
        q.hand.push(card("Lightning Bolt")?);
        if mode == "stifle" {
            q.hand.push(card("Stifle")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let bear = Target::Creature {
            controller: One,
            id: g.player(One).battlefield[1].id,
        };
        g.cast_with_priority(One, CastFrom::Hand(0), bear, 0)?;
        if mode != "fizzle" {
            g.resolve_stack()?;
        }
        rancor_state(mode, "aura", &g);
        g.cast_with_priority(Two, CastFrom::Hand(0), bear, 0)?;
        g.resolve_top()?;
        rancor_state(mode, "bolt", &g);
        if mode == "exiled" {
            let at = g
                .player(One)
                .graveyard
                .iter()
                .position(|c| c.name == "Rancor")
                .ok_or("missing dead Rancor")?;
            g.exile_from_graveyard(One, at)?;
        }
        if mode == "stifle" {
            let id = g.abilities_on_stack().last().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
        }
        g.resolve_stack()?;
        rancor_state(mode, "done", &g);
    }
    Ok(())
}
