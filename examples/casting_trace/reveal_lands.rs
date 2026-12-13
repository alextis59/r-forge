use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Game, Phase, Player,
        Seat::{One, Two},
    },
};

fn primal(db: &Catalog) -> Result<(), String> {
    use forge_native::{game::Target, mana::Color};
    let card = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for (mode, name) in [
        ("spell", "Flamekin Brawler"),
        ("wrong-spell", "Raging Goblin"),
        ("changeling", "Universal Automaton"),
        ("ability", "Flamekin Brawler"),
        ("wrong-ability", "Pygmy Pyrosaur"),
        ("cycling", "Lava Serpent"),
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Primal Beyond")?);
        if mode.ends_with("ability") {
            p.put_in_play(card(name)?);
        } else {
            p.hand.push(card(name)?);
        }
        if mode == "cycling" {
            p.put_in_play(card("Forest")?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        let id = g.player(One).battlefield[0].id;
        g.activate_mana(One, id, Color::Red, None)?;
        let ok = match mode {
            "ability" | "wrong-ability" => {
                g.activate_self_pump(One, g.player(One).battlefield[1].id)
            }
            "cycling" => g.cycle(One, 0),
            _ => g.cast_main(0, Target::None),
        }
        .is_ok();
        let p = g.player(One);
        let red = 1 << Color::Red as u8;
        let floating = p.mana_pool.iter().filter(|&&m| m == red).count()
            + p.restricted_mana_pool
                .iter()
                .filter(|m| m.mana == red)
                .count();
        println!("TRACE primal-{mode}|{ok}|{}|{floating}", g.stack_size());
    }
    Ok(())
}

fn village(db: &Catalog) -> Result<(), String> {
    use forge_native::game::{
        board_ability::{Play, Targets},
        depths::PermanentRef,
    };
    let card = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    let mut p = Player::default();
    for name in ["Mountain", "Flamekin Village", "Grizzly Bears"] {
        p.put_in_play(card(name)?);
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let refs = |i: usize| PermanentRef {
        controller: One,
        id: g.player(One).battlefield[i].id,
    };
    g.activate_board_ability(Play {
        source: refs(1),
        ability: 0,
        targets: Targets::One(refs(2)),
    })?;
    for step in ["announced", "resolved", "cleanup"] {
        if step == "resolved" {
            g.resolve_stack()?;
        }
        if step == "cleanup" {
            while g.active == One {
                g.advance()?;
            }
        }
        let board = &g.player(One).battlefield;
        println!(
            "TRACE flamekin-village-{step}|{}|{}|{}",
            g.stack_size(),
            board[1].tapped,
            board[2].has_haste()
        );
    }
    Ok(())
}

fn stage_copies(db: &Catalog) -> Result<(), String> {
    use forge_native::game::{
        card_identity::PlayerZone,
        depths::{Action, PermanentRef},
    };
    let card = |n| parse_card(db.get(n).ok_or("missing Stage fixture card")?);
    let mut p = Player::default();
    for _ in 0..7 {
        p.put_in_play(card("Plains")?);
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let plains = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let mut first = None;
    for step in ["self", "copy", "basic"] {
        g.add_card_to_zone(One, PlayerZone::Battlefield, card("Thespian's Stage")?);
        let source = PermanentRef {
            controller: One,
            id: g.player(One).battlefield.last().unwrap().id,
        };
        let target = match step {
            "self" => source,
            "copy" => first.ok_or("missing first Stage")?,
            _ => plains,
        };
        first.get_or_insert(source);
        g.activate_permanent_ability(source, Action::CopyLand(target))?;
        g.resolve_stack()?;
        let p = g.player(One);
        let source = &p
            .battlefield
            .iter()
            .find(|b| b.id == source.id)
            .ok_or("missing Stage")?
            .card;
        println!(
            "TRACE land-stage-{step}|{}|{}",
            source.name,
            forge_native::state_evaluator::land_value(p, source)
        );
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| {
        parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?)
            .map_err(|e| format!("{name}: {e}"))
    };
    for leader in [
        "none",
        "Isamaru, Hound of Konda",
        "Jasmine Boreal",
        "Ulamog, the Ceaseless Hunger",
    ] {
        let mut p = Player::default();
        for name in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            p.put_in_play(card(name)?);
            p.library.push(card(name)?);
        }
        p.hand.push(card("Command Tower")?);
        let players = [p, Player::default()];
        let mut g = if leader == "none" {
            Game::new(players)
        } else {
            Game::commander_game(
                players,
                [vec![card(leader)?], vec![card("Isamaru, Hound of Konda")?]],
            )?
        };
        g.phase = Phase::Main1;
        let before = forge_native::state_evaluator::game_position(&g, One).strategic;
        g.play_land(0)?;
        let after = forge_native::state_evaluator::game_position(&g, One).strategic;
        println!("TRACE land-tower-{leader}|{}", after - before);
    }
    stage_copies(db)?;
    primal(db)?;
    village(db)?;
    for line in include_str!("../../fixtures/reveal-lands.tsv")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [case, land, hand, opposing] = fields[..] else {
            return Err(format!("invalid reveal land fixture: {line}"));
        };
        let (mut p, mut other) = (Player::default(), Player::default());
        if opposing != "-" {
            other.put_in_play(card(opposing)?);
        }
        other.hand.push(card("Island")?);
        p.library.push(card("Swamp")?);
        if hand != "-" {
            for name in hand.split(';') {
                p.hand.push(card(name)?);
            }
        }
        let index = p.hand.len();
        p.hand.push(card(land)?);
        let mut g = Game::new([p, other]);
        g.phase = Phase::Main1;
        g.play_land(index)?;
        let p = g.player(One);
        let revealed: Vec<_> = p
            .hand
            .iter()
            .filter(|c| c.seen_in_hand_by == Some((Two, g.turn)))
            .map(|c| c.name)
            .collect();
        let tapped = p
            .battlefield
            .iter()
            .find(|b| b.card.name == land)
            .ok_or("missing reveal land")?
            .tapped;
        println!(
            "TRACE reveal-land-{case}|{tapped}|{}|{}|{}",
            revealed.join(";"),
            p.hand.len(),
            g.stack_size()
        );
    }
    Ok(())
}
