use super::*;
use forge_native::game::{Phase, card_identity::PlayerZone};

fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(Two);
    let stats = p
        .battlefield
        .iter()
        .find(|b| b.card.name == "Psychatog")
        .and_then(|b| b.power_toughness())
        .map_or_else(
            || "gone".into(),
            |(power, toughness)| format!("{power}/{toughness}"),
        );
    println!(
        "TRACE atog-{mode}-{step}|{}|{stats}|{}|{}|{}|{}",
        g.stack_size(),
        p.hand.len(),
        p.graveyard.len(),
        p.exile.len(),
        g.combo_progress(Two)
    );
}

pub(super) fn bench_board(db: &Catalog) -> Result<Game<'_>, String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing Atog benchmark card")?);
    let (mut me, mut foe) = (Player::default(), Player::default());
    me.put_in_play(card("Psychatog")?);
    me.library = vec![card("Island")?; 4];
    foe.library = me.library.clone();
    me.hand = vec![card("Island")?; 2];
    me.graveyard = me.hand.clone();
    let mut g = Game::before_first_upkeep([foe, me], Two);
    g.phase = Phase::Main1;
    Ok(g)
}

pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut g = board.clone();
    let source = g.player(Two).battlefield[0].id;
    let start = std::time::Instant::now();
    for i in 0..4 {
        if i < 2 {
            g.activate_discard_pump(Two, source, 0, forge_native::mana::Color::Blue)?;
        } else {
            let yard = &g.player(Two).graveyard;
            let cards = [yard[0].graveyard_id.unwrap(), yard[1].graveyard_id.unwrap()];
            g.activate_graveyard_pump(Two, source, &cards)?;
        }
        g.resolve_stack()?;
    }
    let elapsed = start.elapsed().as_nanos();
    let p = g.player(Two);
    if p.battlefield[0].power_toughness() != Some((5, 6))
        || g.stack_size() != 0
        || !p.hand.is_empty()
        || !p.graveyard.is_empty()
        || p.exile.len() != 4
    {
        return Err("Atog benchmark result".into());
    }
    Ok(elapsed)
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    for madness in [false, true] {
        choices(db, madness)?;
    }
    necratog(db)?;
    let card = |n: &str| parse_card(db.get(n).ok_or("missing Atog card")?);
    for mode in ["resolve", "counter", "bounce"] {
        let (mut me, mut foe) = (Player::default(), Player::default());
        for (n, count) in [("Giant Growth", 10), ("Wild Mongrel", 1), ("Psychatog", 2)] {
            me.library.extend(std::iter::repeat_n(card(n)?, count));
        }
        foe.library = vec![card("Island")?; 4];
        foe.put_in_play(card("Island")?);
        let mut g = Game::with_starting_player([foe, me], Two);
        g.phase = Phase::Main1;
        for _ in 0..3 {
            g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Island")?);
        }
        trace(mode, "before", &g);
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Psychatog")?);
        g.add_card_to_zone(Two, PlayerZone::Hand, card("Island")?);
        let source = g.player(Two).battlefield[0].id;
        trace(mode, "ready", &g);
        g.activate_discard_pump(Two, source, 0, forge_native::mana::Color::Blue)?;
        trace(mode, "discarded", &g);
        let payment: Vec<_> = g
            .player(Two)
            .graveyard
            .iter()
            .take(2)
            .map(|c| c.graveyard_id.unwrap())
            .collect();
        g.activate_graveyard_pump(Two, source, &payment)?;
        trace(mode, "exiled", &g);
        if mode != "resolve" {
            let (response, target) = if mode == "counter" {
                (
                    "Stifle",
                    Target::Ability(g.abilities_on_stack().last().unwrap().id),
                )
            } else {
                (
                    "Unsummon",
                    Target::Creature {
                        controller: Two,
                        id: source,
                    },
                )
            };
            g.add_card_to_zone(One, PlayerZone::Hand, card(response)?);
            g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
            g.resolve_top()?;
            trace(mode, "response", &g);
        }
        let mut i = 0;
        while g.stack_size() > 0 {
            g.resolve_top()?;
            trace(mode, &format!("resolved{i}"), &g);
            i += 1;
        }
    }
    Ok(())
}

fn necratog(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing Necratog card")?);
    let (mut me, mut foe) = (Player::default(), Player::default());
    me.put_in_play(card("Necratog")?);
    me.library = vec![card("Island")?; 4];
    foe.library = me.library.clone();
    for name in ["Grizzly Bears", "Hill Giant", "Forest"] {
        me.graveyard.push(card(name)?);
    }
    let mut g = Game::with_starting_player([foe, me], Two);
    g.phase = Phase::Main1;
    for step in 0..5 {
        if step == 1 || step == 2 {
            let p = g.player(Two);
            let id = p
                .graveyard
                .iter()
                .rev()
                .find(|c| c.has_type("Creature"))
                .unwrap()
                .graveyard_id
                .unwrap();
            g.activate_graveyard_pump(Two, p.battlefield[0].id, &[id])?;
        }
        if step >= 3 {
            g.resolve_top()?;
        }
        let p = g.player(Two);
        let mut exiled: Vec<_> = p.exile.iter().map(|c| c.name).collect();
        exiled.sort();
        let (power, toughness) = p.battlefield[0].power_toughness().unwrap();
        println!(
            "TRACE necratog-{step}|{}|{power}/{toughness}|{}|{}",
            g.stack_size(),
            p.graveyard.len(),
            exiled.join(",")
        );
    }
    Ok(())
}

fn choices(db: &Catalog, madness: bool) -> Result<(), String> {
    use forge_native::opening_hand::Library;
    let card = |n: &str| parse_card(db.get(n).ok_or("missing Atog plan card")?);
    let mut me = Player::default();
    for (name, count) in [
        ("Giant Growth", 10),
        ("Psychatog", 3),
        ("Basking Rootwalla", if madness { 4 } else { 0 }),
    ] {
        me.library.extend(std::iter::repeat_n(card(name)?, count));
    }
    let pool: Vec<_> = [
        "Grizzly Bears",
        "Island",
        "Basking Rootwalla",
        "Psychatog",
        "Giant Growth",
        "Giant Growth",
        "Forest",
    ]
    .into_iter()
    .map(card)
    .collect::<Result<_, _>>()?;
    let mut g = Game::with_starting_player([Player::default(), me], Two);
    g.phase = Phase::Main1;
    let p = g.player(Two);
    let opening = Library::new(p.library.iter().map(|c| c.opening)).with_deck_plan(&p.deck_plan);
    for step in 0..7 {
        if let Some((name, zone)) = match step {
            1 => Some(("Basking Rootwalla", PlayerZone::Hand)),
            2 => Some(("Psychatog", PlayerZone::Hand)),
            3 | 4 => Some(("Island", PlayerZone::Hand)),
            5 => Some(("Swamp", PlayerZone::Hand)),
            6 => Some(("Forest", PlayerZone::Battlefield)),
            _ => None,
        } {
            g.add_card_to_zone(Two, zone, card(name)?);
        }
        let p = g.player(Two);
        let hand: Vec<_> = p.hand.iter().map(|c| c.opening).collect();
        let names = g
            .madness_tutor_picks(Two, pool.iter(), 3)
            .ok_or("missing Atog tutor selection")?
            .into_iter()
            .map(|i| pool[i].name)
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "TRACE atog-choices-{madness}-{step}|{}|{}|{names}",
            g.combo_progress(Two),
            opening.discard_combo_hand_bonus(&hand)
        );
    }
    Ok(())
}
