use super::*;
use forge_native::game::{
    Destination, Phase,
    board_ability::{Play, Targets},
    card_identity::PlayerZone,
    depths::PermanentRef,
};

fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let find = |name| p.battlefield.iter().find(|b| b.card.name == name);
    let god = find("Heliod, Sun-Crowned").map_or("absent".into(), |b| {
        format!(
            "{}/{}/{}",
            b.card.has_type("Creature"),
            b.card.has_type("God"),
            b.plus_one_counters
        )
    });
    let ballista = find("Walking Ballista").map_or("absent".into(), |b| {
        format!("{}/{}", b.plus_one_counters, b.lifelink_instances() > 0)
    });
    let tapped = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    println!(
        "TRACE heliod-{mode}-{step}|{}|{}|{}|{god}|{ballista}|{tapped}",
        g.stack_size(),
        p.life,
        g.player(Two).life
    );
}
pub(super) fn bench_board(db: &Catalog) -> Result<Game<'_>, String> {
    let mut p = Player::default();
    for name in [
        "Heliod, Sun-Crowned",
        "Plains",
        "Plains",
        "Walking Ballista",
    ] {
        p.put_in_play(parse_card(
            db.get(name).ok_or("missing Heliod benchmark card")?,
        )?);
    }
    p.battlefield.last_mut().unwrap().plus_one_counters = 2;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    Ok(g)
}
pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut g = board.clone();
    let body = |index: usize| PermanentRef {
        controller: One,
        id: g.player(One).battlefield[index].id,
    };
    let (source, ballista) = (body(0), body(3));
    let start = std::time::Instant::now();
    g.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::One(ballista),
    })?;
    g.resolve_stack()?;
    g.activate_counter_damage(One, ballista.id, Target::Player(Two))?;
    g.resolve_stack()?;
    let ns = start.elapsed().as_nanos();
    let b = &g.player(One).battlefield[3];
    if (
        g.player(One).life,
        g.player(Two).life,
        b.plus_one_counters,
        b.lifelink_instances(),
        g.stack_size(),
    ) != (21, 19, 2, 1, 0)
    {
        return Err("incomplete Heliod sequence".into());
    }
    Ok(ns)
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(db.get(name).ok_or_else(|| format!("unknown {name}"))?);
    for devotion in [3, 4, 5] {
        let mut p = Player::default();
        for _ in 0..devotion {
            p.put_in_play(card("Savannah Lions")?);
        }
        for _ in 0..3 {
            p.put_in_play(card("Plains")?);
        }
        p.put_in_play(card("Grumgully, the Generous")?);
        p.hand.push(card("Heliod, Sun-Crowned")?);
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        let mode = format!("entry-{devotion}");
        trace(&mode, "paid", &g);
        g.resolve_stack()?;
        trace(&mode, "entered", &g);
    }
    for mode in [
        "devotion",
        "only-enchantment",
        "loop",
        "counter-trigger",
        "remove-source",
        "remove-target",
        "life-locked",
        "stronger-creature",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Heliod, Sun-Crowned")?);
        for _ in 0..2 {
            p.put_in_play(card("Plains")?);
        }
        q.put_in_play(card("Island")?);
        if mode == "devotion" {
            p.put_in_play(card("Serra Angel")?);
            p.put_in_play(card("Savannah Lions")?);
            q.put_in_play(card("Serra Angel")?);
        } else if mode != "only-enchantment" {
            if mode == "life-locked" {
                p.put_in_play(card("Platinum Emperion")?);
            }
            if mode == "stronger-creature" {
                p.put_in_play(card("Serra Angel")?);
            }
            p.put_in_play(card("Walking Ballista")?);
            p.battlefield.last_mut().unwrap().plus_one_counters = 2;
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.check_state_effects();
        if mode == "devotion" {
            trace(mode, "four", &g);
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Savannah Lions")?);
            g.check_state_effects();
            trace(mode, "five", &g);
            let extra = g.player(One).battlefield.last().unwrap().id;
            g.move_from_battlefield(One, extra, Destination::Hand)?;
            g.check_state_effects();
            trace(mode, "four-again", &g);
            continue;
        }
        if mode == "only-enchantment" {
            g.set_life_total(One, 23);
            trace(mode, "gained", &g);
            g.resolve_stack()?;
            trace(mode, "done", &g);
            continue;
        }
        let source = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        };
        let ballista = PermanentRef {
            controller: One,
            id: g.player(One).battlefield.last().unwrap().id,
        };
        g.activate_board_ability(Play {
            source,
            ability: 0,
            targets: Targets::One(ballista),
        })?;
        trace(mode, "paid", &g);
        g.resolve_stack()?;
        trace(mode, "linked", &g);
        g.activate_counter_damage(One, ballista.id, Target::Player(Two))?;
        trace(mode, "shot", &g);
        g.resolve_top()?;
        trace(mode, "damage", &g);
        match mode {
            "counter-trigger" => {
                let id = g.abilities_on_stack().last().unwrap().id;
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
            }
            "remove-source" | "remove-target" => {
                g.move_from_battlefield(
                    One,
                    if mode == "remove-source" {
                        source.id
                    } else {
                        ballista.id
                    },
                    Destination::Hand,
                )?;
            }
            _ => {}
        }
        g.resolve_stack()?;
        trace(mode, "done", &g);
        if mode == "stronger-creature" {
            println!(
                "TRACE heliod-competing-counter|{}",
                g.player(One)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == "Serra Angel")
                    .unwrap()
                    .plus_one_counters
            );
        }
    }
    Ok(())
}
