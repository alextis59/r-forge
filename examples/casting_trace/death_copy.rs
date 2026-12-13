use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    },
};

fn state(mode: &str, step: &str, g: &Game) {
    let mut tokens = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .map(|b| {
            let c = &b.card;
            let (p, t) = b.power_toughness().unwrap();
            format!(
                "{}/{p}/{t}/{}/{}/{}/{}/{}/{}/{}/{}",
                c.name,
                c.colors,
                c.legendary,
                c.has_type("Zombie"),
                c.has_type("God"),
                b.can_transform(),
                c.is_transformed(),
                c.displayed_face() == forge_native::game::CardFace::Back,
                b.keywords().vigilance
            )
        })
        .collect::<Vec<_>>();
    tokens.sort();
    println!(
        "TRACE death-copy-{mode}-{step}|{}|{}",
        g.stack_size(),
        tokens.join(";")
    );
}

fn heliod(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "own", "one", "two", "three", "left", "entered", "flash", "front", "no-red",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Plains")?);
        p.put_in_play(card(if mode == "no-red" {
            "Plains"
        } else {
            "Mountain"
        })?);
        p.put_in_play(card("Heliod, the Radiant Dawn")?);
        let source = PermanentRef {
            controller: One,
            id: p.battlefield.last().unwrap().id,
        };
        let draw = if mode == "own" { One } else { Two };
        let holder = if draw == One { &mut p } else { &mut q };
        holder.library = vec![card("Plains")?; 5];
        p.hand.push(card("Hill Giant")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        if !matches!(mode, "entered" | "front") {
            g.transform_permanent(source);
        }
        g.draw_cards(
            draw,
            match mode {
                "one" => 1,
                "three" | "no-red" => 3,
                _ => 2,
            },
        );
        if mode == "entered" {
            g.transform_permanent(source);
        }
        if mode == "left" {
            g.move_from_battlefield(One, source.id, Destination::Hand)?;
        }
        if matches!(mode, "flash" | "front") {
            g.active = Two;
        }
        g.check_state_effects();
        let cast = g
            .cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
            .is_ok();
        println!("TRACE heliod-cost-{mode}|{cast}|{}", g.stack_size());
    }
    for mode in ["none", "return", "left"] {
        let mut p = Player::default();
        for _ in 0..4 {
            p.put_in_play(card("Plains")?);
        }
        p.graveyard
            .extend([card("Heliod, the Radiant Dawn")?, card("Runeclaw Bear")?]);
        if mode != "none" {
            p.graveyard.push(card("Rancor")?);
        }
        p.hand.push(card("Heliod, the Radiant Dawn")?);
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        g.cast_main(0, Target::None)?;
        g.resolve_top()?;
        println!("TRACE heliod-return-{mode}-entry|{}", g.stack_size());
        if mode == "left" {
            g.move_from_graveyard(One, 2, Destination::Exile)?;
        }
        g.resolve_stack()?;
        let mut names: Vec<_> = g.player(One).hand.iter().map(|c| c.name).collect();
        names.sort();
        println!("TRACE heliod-return-{mode}-result|{}", names.join(";"));
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    heliod(db)?;
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "front",
        "back",
        "both-die",
        "opponent",
        "exile",
        "source-left",
        "yard-left",
        "stifled",
        "doubled",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for name in ["Island", "Swamp"] {
            for _ in 0..4 {
                p.put_in_play(card(name)?);
            }
        }
        q.put_in_play(card("Island")?);
        p.put_in_play(card("Ratadrabik of Urborg")?);
        let source = p.battlefield.last().unwrap().id;
        let opponent = mode == "opponent";
        let owner = if opponent { Two } else { One };
        let holder = if opponent { &mut q } else { &mut p };
        holder.put_in_play(card("Heliod, the Radiant Dawn")?);
        let heliod = PermanentRef {
            controller: owner,
            id: holder.battlefield.last().unwrap().id,
        };
        if mode == "doubled" {
            p.put_in_play(card("Anointed Procession")?);
        }
        p.hand.push(card(if mode == "both-die" {
            "Damnation"
        } else {
            "Murder"
        })?);
        q.hand.push(card("Stifle")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.check_state_effects();
        if mode == "back" {
            g.activate_board_ability(Play {
                source: heliod,
                ability: 0,
                targets: Targets::All,
            })?;
            g.resolve_stack()?;
        }
        if mode == "exile" {
            g.move_from_battlefield(owner, heliod.id, Destination::Exile)?;
        } else {
            g.cast_main(
                0,
                if mode == "both-die" {
                    Target::None
                } else {
                    heliod.target()
                },
            )?;
            g.resolve_top()?;
        }
        g.check_state_effects();
        state(mode, "death", &g);
        match mode {
            "source-left" => g.move_from_battlefield(One, source, Destination::Hand)?,
            "yard-left" => {
                let i = g
                    .player(One)
                    .graveyard
                    .iter()
                    .position(|c| c.name.starts_with("Heliod,"))
                    .ok_or("missing dead Heliod")?;
                g.move_from_graveyard(One, i, Destination::Exile)?;
            }
            "stifled" => {
                let target = g
                    .stack_targets()
                    .next_back()
                    .ok_or("missing death trigger")?
                    .1;
                g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            }
            _ => {}
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
        if matches!(mode, "front" | "back") {
            let token = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.is_token)
                .ok_or("missing token")?;
            if !g.transform_permanent(PermanentRef {
                controller: One,
                id: token.id,
            }) {
                return Err("token could not transform".into());
            }
            state(mode, "changed", &g);
        }
    }
    Ok(())
}
