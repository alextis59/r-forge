use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::{CardId, PlayerZone},
        cast_restriction::{Chosen, EntryChoice},
        depths::PermanentRef,
        loyalty,
    },
    mana::Color,
};

fn activate(g: &Game, seat: Seat, id: CardId, zone: PlayerZone) -> bool {
    let mut g = g.clone();
    g.active = seat;
    g.phase = Phase::Main1;
    let p = g.player(seat);
    match zone {
        PlayerZone::Hand => {
            let i = p.hand.iter().position(|c| c.game_id == Some(id)).unwrap();
            match p.hand[i].name {
                "Street Wraith" => g.cycle(seat, i),
                "Ash Barrens" => g.activate_hand_search(seat, i, 0),
                "Simian Spirit Guide" => g.activate_hand_exile_mana(seat, i),
                _ => unreachable!(),
            }
        }
        PlayerZone::Graveyard => {
            let visit = p
                .graveyard
                .iter()
                .find(|c| c.game_id == Some(id))
                .unwrap()
                .graveyard_id
                .unwrap();
            g.activate_graveyard_ability(seat, visit)
        }
        PlayerZone::Battlefield => {
            let b = p
                .battlefield
                .iter()
                .find(|b| b.card.game_id == Some(id))
                .unwrap();
            let source = b.id;
            match b.card.name {
                "Goblin Bombardment" => {
                    let creature = p
                        .battlefield
                        .iter()
                        .find(|b| b.card.name == "Flying Men")
                        .unwrap()
                        .id;
                    g.sacrifice_for_damage(seat, source, creature, Target::Player(seat.opponent()))
                }
                "Flooded Strand" => g.activate_basic_land_search(seat, source),
                "Jace Beleren" => g.activate_loyalty(
                    seat,
                    loyalty::Play {
                        source,
                        ability: 0,
                        x: 0,
                        targets: loyalty::Targets::None,
                    },
                ),
                "Island" => g.activate_mana(seat, source, Color::Blue, None),
                "Ash Barrens" => g.activate_mana(seat, source, Color::Colorless, None),
                "Chromatic Sphere" => g.activate_library_mana(seat, source),
                "Chromatic Star" => g.activate_mana_filter(seat, source, 0, &[Color::Green]),
                _ => unreachable!(),
            }
        }
        _ => unreachable!(),
    }
    .is_ok()
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| -> Result<Card, String> {
        parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?)
            .map_err(|e| format!("{n}: {e}"))
    };
    use PlayerZone::{Battlefield as B, Graveyard as G, Hand as H};
    let mut p = Player::default();
    p.put_in_play(card("Forest")?);
    p.put_in_play(card("Chromatic Star")?);
    p.library.push(card("Island")?);
    p.hand.push(card("Lightning Bolt")?);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let needle = card("Pithing Needle")?;
    g.with_entry_choices(&[(Two, EntryChoice::Name(&card("Chromatic Star")?))], |g| {
        g.add_card_to_zone(Two, B, needle);
        Ok(())
    })?;
    g.cast_main(0, Target::Player(Two))?;
    for step in 0..3 {
        let p = g.player(One);
        println!(
            "TRACE needle-star-payment-{step}|{}|{}|{}|{}",
            g.stack_size(),
            p.graveyard.iter().any(|c| c.name == "Chromatic Star"),
            p.hand.iter().any(|c| c.name == "Island"),
            g.player(Two).life
        );
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
    }

    for mode in ["hand", "key-hand", "mana", "nonmana", "empty"] {
        let mut p = Player::default();
        p.put_in_play(card("Plains")?);
        p.put_in_play(card("Plains")?);
        p.hand.push(card("Sorcerous Spyglass")?);
        let mut opp = Player::default();
        match mode {
            "hand" | "key-hand" => {
                opp.hand.push(card("Llanowar Elves")?);
                opp.library.push(card("Elvish Mystic")?);
                if mode == "key-hand" {
                    opp.registered_key_cards =
                        vec!["Elvish Mystic".into(), "Llanowar Elves".into()].into();
                }
            }
            "mana" => {
                opp.put_in_play(card("Island")?);
                opp.hand.push(card("Flying Men")?);
            }
            "nonmana" => {
                opp.put_in_play(card("Flying Men")?);
                opp.hand.push(card("Street Wraith")?);
            }
            _ => {}
        }
        let mut g = Game::new([p, opp]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
        let body = g.player(One).battlefield.last().unwrap();
        let Some(Chosen::Name(name)) = &body.entry_choice else {
            return Err("spyglass missing name".into());
        };
        let remembered = |c: &Card| c.seen_in_hand_by == Some((One, g.turn));
        let seen = g.player(Two).hand.iter().any(remembered);
        let unseen = g.player(Two).library.iter().any(remembered);
        println!("TRACE spyglass-{mode}|{name}|{seen}|{unseen}");
    }

    for (name, zone, mana) in [
        ("Goblin Bombardment", B, false),
        ("Flooded Strand", B, false),
        ("Jace Beleren", B, false),
        ("Street Wraith", H, false),
        ("Hellspark Elemental", G, false),
        ("Simian Spirit Guide", H, true),
        ("Island", B, true),
        ("Chromatic Sphere", B, false),
        ("Chromatic Star", B, true),
        ("Ash Barrens", H, false),
        ("Ash Barrens", B, true),
    ] {
        let mut p = Player::default();
        for n in ["Mountain", "Swamp", "Plains", "Flying Men"] {
            p.put_in_play(card(n)?);
        }
        p.library.push(card("Island")?);
        let mut g = Game::new([p.clone(), p]);
        let id = g.add_card_to_zone(One, zone, card(name)?);
        let own = g.add_card_to_zone(Two, zone, card(name)?);
        let needle = card("Pithing Needle")?;
        let needle_id = g
            .with_entry_choices(&[(Two, EntryChoice::Name(&card("Mountain")?))], |g| {
                Ok(g.add_card_to_zone(Two, B, needle))
            })?;
        let source = PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield.last().unwrap().id,
        };
        let before = activate(&g, One, id, zone);
        g.add_named_card(source, &card(name)?)?;
        let named = activate(&g, One, id, zone);
        let both = activate(&g, Two, own, zone);
        g.phase_out(source)?;
        let phased = activate(&g, One, id, zone);
        g.phase_in(source)?;
        let back = activate(&g, One, id, zone);
        g.move_scenario_permanent_to_hand(Two, needle_id)
            .ok_or("missing Needle")?;
        println!(
            "TRACE needle-{name}-{zone:?}-{mana}|{before}|{named}|{both}|{phased}|{back}|{}",
            activate(&g, One, id, zone)
        );
    }

    for mode in [
        "outlet",
        "fetch",
        "mana",
        "cycling",
        "library-mana",
        "key-card",
        "fallback",
    ] {
        let mut p = Player::default();
        let mut opp = Player::default();
        p.put_in_play(card("Plains")?);
        p.hand.push(card("Pithing Needle")?);
        match mode {
            "outlet" => {
                opp.put_in_play(card("Goblin Bombardment")?);
                opp.put_in_play(card("Flying Men")?);
            }
            "fetch" => {
                opp.put_in_play(card("Flooded Strand")?);
                opp.put_in_play(card("Island")?);
            }
            "mana" => opp.put_in_play(card("Llanowar Elves")?),
            "cycling" => opp.hand.push(card("Street Wraith")?),
            "library-mana" => {
                opp.put_in_play(card("Chromatic Sphere")?);
                opp.put_in_play(card("Chromatic Star")?);
            }
            "key-card" => {
                opp.put_in_play(card("Jace Beleren")?);
                opp.put_in_play(card("Goblin Bombardment")?);
                opp.registered_key_cards = vec!["Goblin Bombardment".into()].into();
            }
            _ => {}
        }
        let mut g = Game::new([p, opp]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
        let Some(Chosen::Name(name)) = &g.player(One).battlefield.last().unwrap().entry_choice
        else {
            return Err("missing named card".into());
        };
        println!("TRACE needle-choice-{mode}|{name}");
    }
    Ok(())
}
