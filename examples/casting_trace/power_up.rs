use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
        power_up::Payment,
    },
};

fn state(mode: &str, step: &str, g: &Game, ok: bool) {
    let board = &g.player(One).battlefield;
    let mut counters: Vec<_> = board
        .iter()
        .filter(|b| b.card.name == "Brave Brawler")
        .map(|b| b.plus_one_counters.to_string())
        .collect();
    counters.sort();
    let tapped = board
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    println!(
        "TRACE power-up-{mode}-{step}|{ok}|{}|{tapped}|{}",
        g.stack_size(),
        counters.join(",")
    );
}

fn decisions(db: &Catalog) -> Result<(), String> {
    use forge_native::{
        duel::{AiPolicy, PriorityPlay, choose_priority_play},
        game::{Attack, Target},
    };
    let card = |name: &str| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in [
        "main1",
        "main2",
        "own-end",
        "enemy-end",
        "enemy-main",
        "blocked",
        "wins",
        "dies",
        "already-wins",
        "unblocked-below",
        "unblocked-above",
        "unblocked-lethal",
        "defends",
        "shock",
        "destroy",
        "recent",
        "recent-end",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Brave Brawler")?);
        q.put_in_play(card(match mode {
            "wins" => "Memnite",
            "dies" => "Colossal Dreadmaw",
            "already-wins" => "Ornithopter",
            _ => "Giant Spider",
        })?);
        for _ in 0..5 {
            p.put_in_play(card("Plains")?);
        }
        for land in ["Mountain", "Swamp"] {
            for _ in 0..3 {
                q.put_in_play(card(land)?);
            }
        }
        let defending = mode.starts_with("enemy") || mode == "defends";
        let mut g = Game::with_starting_player([p, q], if defending { Two } else { One });
        g.turn = if mode.starts_with("recent") { 1 } else { 2 };
        g.phase = match mode {
            "main1" | "recent" | "enemy-main" | "shock" | "destroy" => Phase::Main1,
            "main2" => Phase::Main2,
            "blocked" | "wins" | "dies" | "already-wins" | "unblocked-below"
            | "unblocked-above" | "unblocked-lethal" | "defends" => Phase::Combat,
            _ => Phase::End,
        };
        if matches!(mode, "shock" | "destroy") {
            let bearer = g.player(One).battlefield[0].id;
            g.add_card_to_zone(
                Two,
                PlayerZone::Hand,
                card(if mode == "shock" { "Shock" } else { "Murder" })?,
            );
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id: bearer,
                },
                0,
            )?;
        }
        if g.phase == Phase::Combat {
            g.declare_attackers(&[0], |_| true)?;
            g.declare_blocks_with_priority(&[Attack {
                attacker: 0,
                blockers: if mode.starts_with("unblocked") {
                    vec![]
                } else {
                    vec![0]
                },
            }])?;
        }
        if mode == "unblocked-lethal" {
            g.set_life_total(Two, 4);
        }
        g.set_random_seed(if mode == "unblocked-below" { 3939 } else { 697 });
        let play = matches!(
            choose_priority_play(&mut g, One, AiPolicy::default()),
            Some(PriorityPlay::BoardAbility(_))
        );
        println!("TRACE power-up-policy-{mode}|{play}");
    }
    Ok(())
}

fn granted(db: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    let (mut p, mut q) = (Player::default(), Player::default());
    for _ in 0..12 {
        p.put_in_play(card("Plains")?);
    }
    p.graveyard.push(card("Brave Brawler")?);
    q.graveyard.push(card("Brave Brawler")?);
    p.hand.push(card("Necrotic Ooze")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.put_from_hand_onto_battlefield(One, 0)?;
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    for ability in [0, 0, 1, 1] {
        let ok = g
            .activate_power_up(
                Play {
                    source,
                    ability,
                    targets: Targets::All,
                },
                Payment::Normal,
            )
            .is_ok();
        g.resolve_stack()?;
        let p = g.player(One);
        let b = p.battlefield.last().unwrap();
        let tapped = p
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count();
        println!(
            "TRACE power-up-ooze-{ability}-{ok}|{}|{tapped}|{}",
            b.card.board_abilities.len(),
            b.plus_one_counters
        );
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    decisions(db)?;
    granted(db)?;
    let card = |name: &str| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    let play = |id| Play {
        source: PermanentRef {
            controller: One,
            id,
        },
        ability: 0,
        targets: Targets::All,
    };
    for mode in [
        "regular",
        "short",
        "recent",
        "recent-short",
        "generic",
        "stifle",
        "blink",
        "wonder",
        "two-wonders",
        "hulk",
        "stacking",
        "spirit",
        "spirit-paid",
        "opponent-turn",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let lands = match mode {
            "short" => 4,
            "recent" | "generic" => 3,
            "recent-short" | "hulk" => 2,
            "stacking" | "spirit" | "opponent-turn" => 0,
            "spirit-paid" => 5,
            _ => 15,
        };
        for _ in 0..lands {
            p.put_in_play(card(if mode == "generic" {
                "Island"
            } else {
                "Plains"
            })?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        if matches!(mode, "wonder" | "two-wonders") {
            p.put_in_play(card("Wonder Man, Hollywood Hero")?);
        }
        if mode == "two-wonders" {
            p.put_in_play(card("Mirror Gallery")?);
            p.put_in_play(card("Wonder Man, Hollywood Hero")?);
        }
        if matches!(mode, "hulk" | "stacking") {
            p.put_in_play(card("Hulk, Gamma Goliath")?);
        }
        let spirit = mode.contains("spirit") || mode == "opponent-turn";
        if spirit {
            p.put_in_play(card("Advancing the Spirit")?);
        }
        let fresh = mode.starts_with("recent") || matches!(mode, "generic" | "stacking");
        if !fresh {
            p.put_in_play(card("Brave Brawler")?);
        }
        if spirit {
            p.put_in_play(card("Brave Brawler")?);
        }
        let mut g = Game::new([p, q]);
        g.turn = 2;
        g.phase = Phase::Main1;
        if mode == "opponent-turn" {
            g.active = Two;
        }
        if fresh {
            g.add_card_to_zone(One, PlayerZone::Hand, card("Brave Brawler")?);
            g.put_from_hand_onto_battlefield(One, 0)?;
        }
        let ids: Vec<_> = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Brave Brawler")
            .map(|b| b.id)
            .collect();
        let mut b = ids[0];
        let ok = g
            .activate_power_up(
                play(b),
                if spirit && mode != "spirit-paid" {
                    Payment::Free
                } else {
                    Payment::Normal
                },
            )
            .is_ok();
        state(mode, "activated", &g, ok);
        if ok && mode == "stifle" {
            let t = g.stack_targets().next_back().ok_or("missing power-up")?.1;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), t, 0)?;
        }
        if ok && mode == "blink" {
            g.move_from_battlefield(One, b, Destination::Hand)?;
            g.put_from_hand_onto_battlefield(One, 0)?;
            b = g.player(One).battlefield.last().unwrap().id;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g, ok);
        let again = g
            .activate_power_up(
                play(ids.get(1).copied().unwrap_or(b)),
                if spirit {
                    Payment::Free
                } else {
                    Payment::Normal
                },
            )
            .is_ok();
        state(mode, "retry", &g, again);
        g.resolve_stack()?;
        let third = g.activate_power_up(play(b), Payment::Normal).is_ok();
        g.resolve_stack()?;
        state(mode, "third", &g, third);
    }
    Ok(())
}
