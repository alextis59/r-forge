use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::{CardId, PlayerZone},
    },
};

fn state(mode: &str, step: &str, g: &Game, id: CardId) -> Result<(), String> {
    let p = g.player(One);
    let summary = if let Some(b) = p.battlefield.iter().find(|b| b.card.game_id == Some(id)) {
        let c = &b.card;
        format!(
            "{}|Battlefield|{}|{}|{}|{}|{}|{}",
            c.name,
            c.legendary,
            c.has_type("Creature"),
            b.is_planeswalker(),
            b.plus_one_counters,
            b.loyalty_counters,
            b.has_indestructible()
        )
    } else {
        let c = p
            .graveyard
            .iter()
            .find(|c| c.game_id == Some(id))
            .ok_or("lost Spark Double")?;
        format!(
            "{}|Graveyard|{}|{}|{}|0|0|{}",
            c.name,
            c.legendary,
            c.has_type("Creature"),
            c.has_type("Planeswalker"),
            c.keywords.indestructible
        )
    };
    println!("TRACE spark-double-{mode}-{step}|{summary}");
    Ok(())
}

fn gideon(db: &Catalog) -> Result<(), String> {
    use forge_native::game::{
        CastFrom,
        depths::PermanentRef,
        loyalty::{self, Targets},
    };
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "own-bolt",
        "enemy-bolt",
        "unpreventable",
        "grant",
        "empty",
        "exile",
        "target-left",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..3 {
            p.put_in_play(card("Plains")?);
        }
        q.put_in_play(card("Mountain")?);
        p.put_in_play(card("Runeclaw Bear")?);
        q.put_in_play(card("Hill Giant")?);
        let helper = PermanentRef {
            controller: One,
            id: p.battlefield.last().unwrap().id,
        };
        let enemy = PermanentRef {
            controller: Two,
            id: q.battlefield.last().unwrap().id,
        };
        if mode == "unpreventable" {
            q.put_in_play(card("Leyline of Punishment")?);
        }
        let exiling = matches!(mode, "exile" | "target-left");
        if exiling {
            p.put_in_play(card("Gideon Blackblade")?);
            p.battlefield.last_mut().unwrap().loyalty_counters = 7;
        } else {
            p.hand.push(card("Gideon Blackblade")?);
        }
        q.hand.push(card("Lightning Bolt")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if exiling {
            g.check_state_effects();
        } else {
            g.cast_main(0, Target::None)?;
            g.resolve_stack()?;
        }
        let i = g
            .player(One)
            .battlefield
            .iter()
            .position(|b| b.card.name == "Gideon Blackblade")
            .unwrap();
        let host = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[i].id,
        };
        if mode.ends_with("bolt") || mode == "unpreventable" {
            if mode == "enemy-bolt" {
                g.active = Two;
                g.check_state_effects();
            }
            g.cast_with_priority(Two, CastFrom::Hand(0), host.target(), 0)?;
        } else {
            let exile = matches!(mode, "exile" | "target-left");
            g.activate_loyalty(
                One,
                loyalty::Play {
                    source: host.id,
                    ability: usize::from(exile),
                    x: 0,
                    targets: match mode {
                        "empty" => Targets::None,
                        "grant" => Targets::Permanent(helper),
                        _ => Targets::Permanent(enemy),
                    },
                },
            )?;
            if mode == "target-left" {
                g.move_from_battlefield(Two, enemy.id, Destination::Hand)?;
            }
        }
        g.resolve_stack()?;
        let walker = &g.player(One).battlefield[i];
        let helper = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == helper.id)
            .unwrap();
        let zone = if g.player(Two).exile.iter().any(|c| c.name == "Hill Giant") {
            "Exile"
        } else if g.player(Two).hand.iter().any(|c| c.name == "Hill Giant") {
            "Hand"
        } else {
            "Battlefield"
        };
        println!(
            "TRACE gideon-blackblade-{mode}|{}|{}|{}|{}|{zone}",
            walker.card.has_type("Creature"),
            walker.loyalty_counters,
            walker.marked_damage(),
            helper.has_indestructible()
        );
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    gideon(db)?;
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "bear",
        "isamaru",
        "opponent",
        "walker",
        "gideon",
        "season",
        "mentor",
        "solemnity",
        "season-bear",
        "copy-again",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for name in ["Island"; 12].into_iter().chain(["Plains"; 6]) {
            p.put_in_play(card(name)?);
        }
        let original = match mode {
            "bear" | "season-bear" => "Runeclaw Bear",
            "isamaru" | "opponent" | "copy-again" => "Isamaru, Hound of Konda",
            "walker" => "Jace Beleren",
            _ => "Gideon Blackblade",
        };
        let walker = matches!(original, "Jace Beleren" | "Gideon Blackblade");
        if walker {
            p.hand.push(card(original)?);
        } else if mode == "opponent" {
            q.put_in_play(card(original)?);
        } else {
            p.put_in_play(card(original)?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if walker {
            g.cast_main(0, Target::None)?;
            g.resolve_stack()?;
        }
        if let Some(name) = match mode {
            "season" | "season-bear" => Some("Doubling Season"),
            "mentor" => Some("Conclave Mentor"),
            "solemnity" => Some("Solemnity"),
            _ => None,
        } {
            g.add_card_to_zone(One, PlayerZone::Hand, card(name)?);
            g.put_from_hand_onto_battlefield(One, 0)?;
        }
        let spark = g.add_card_to_zone(One, PlayerZone::Hand, card("Spark Double")?);
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
        state(mode, "entry", &g, spark)?;
        if mode == "copy-again" {
            let original = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == original && b.card.game_id != Some(spark))
                .ok_or("missing original")?;
            g.move_from_battlefield(One, original.id, Destination::Hand)?;
            let id = g.add_card_to_zone(One, PlayerZone::Hand, card("Clone")?);
            g.cast_main(g.player(One).hand.len() - 1, Target::None)?;
            g.resolve_stack()?;
            state(mode, "clone", &g, id)?;
        } else if mode == "gideon" {
            g.active = Two;
            g.check_state_effects();
            state(mode, "opponent-turn", &g, spark)?;
        }
    }
    Ok(())
}

pub(super) fn benchmark(db: &Catalog) -> Result<(), String> {
    use forge_native::game::SimulationKind;
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    let mut p = Player::default();
    for name in ["Plains", "Island"] {
        for _ in 0..7 {
            p.put_in_play(card(name)?);
        }
    }
    p.hand
        .extend([card("Gideon Blackblade")?, card("Spark Double")?]);
    let mut initial = Game::new([p, Player::default()]);
    initial.phase = Phase::Main1;
    initial.check_state_effects();
    let spark = initial.player(One).hand[1].game_id;
    for round in -1..7 {
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let mut sim = initial.simulation_copy(SimulationKind::Standard, true);
            for _ in 0..2 {
                sim.cast_main(0, Target::None)?;
                sim.resolve_simulation_stack()?;
                std::hint::black_box(forge_native::state_evaluator::game_position(&sim, One));
            }
            let copy = sim
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.game_id == spark)
                .ok_or("missing simulated Spark Double")?;
            if (copy.plus_one_counters, copy.loyalty_counters) != (1, 5) {
                return Err("incorrect simulated Spark Double".into());
            }
        }
        if round >= 0 {
            println!("BENCH {}", start.elapsed().as_nanos());
        }
    }
    Ok(())
}
