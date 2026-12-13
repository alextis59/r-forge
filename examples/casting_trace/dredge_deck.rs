use super::*;
use forge_native::game::{Phase, Seat, card_identity::PlayerZone};

fn zones(label: &str, g: &Game, seat: Seat) {
    let p = g.player(seat);
    let mut exile: Vec<_> = p.exile.iter().map(|c| c.name).collect();
    exile.sort();
    println!(
        "TRACE led-{label}|{}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.life,
        p.hand.len(),
        p.library.len(),
        p.graveyard.len(),
        p.battlefield.len(),
        exile.join(",")
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let c = |name| parse_card(db.get(name).ok_or_else(|| format!("unknown card {name}"))?);
    let deck = forge_native::deck::DeckList::parse(
        include_str!("../../fixtures/decks/led_dredge.dck"),
        |name| parse_card(db.get(name).ok_or("missing Dredge card")?),
    )?;
    let mut counts = std::collections::BTreeMap::new();
    for card in deck.main {
        *counts.entry(card.name).or_insert(0_u32) += 1;
    }
    let cards = counts
        .into_iter()
        .map(|(name, count)| format!("{count} {name}"))
        .collect::<Vec<_>>();
    println!("TRACE led-deck|{}", cards.join(","));
    for (name, land) in [
        ("Anger", "Volcanic Island"),
        ("Wonder", "Tundra"),
        ("Valor", "Savannah"),
        ("Brawn", "Taiga"),
        ("Filth", "Underground Sea"),
    ] {
        let mut p = Player::default();
        p.put_in_play(c("Grizzly Bears")?);
        p.graveyard.push(c(name)?);
        let mut q = Player::default();
        q.put_in_play(c("Grizzly Bears")?);
        q.put_in_play(c(land)?);
        let mut g = Game::new([p, q]);
        let state = |g: &Game| {
            let grant = |seat| {
                let k = g.player(seat).battlefield[0].keywords();
                match name {
                    "Anger" => k.haste,
                    "Wonder" => k.flying,
                    "Valor" => k.first_strike,
                    "Brawn" => k.trample,
                    "Filth" => k.landwalk != 0,
                    _ => unreachable!(),
                }
            };
            println!("TRACE incarnation-{name}|{}|{}", grant(One), grant(Two));
        };
        state(&g);
        let land_id = g.add_card_to_zone(One, PlayerZone::Battlefield, c(land)?);
        state(&g);
        g.move_scenario_permanent_to_hand(One, land_id)
            .ok_or("missing typed land")?;
        g.check_state_effects();
        state(&g);
        g.add_card_to_zone(One, PlayerZone::Battlefield, c(land)?);
        state(&g);
        g.move_from_graveyard(One, 0, forge_native::game::Destination::Hand)?;
        state(&g);
    }
    for stifle in [false, true] {
        let mut p = Player::default();
        for _ in 0..5 {
            p.put_in_play(c("Mountain")?);
        }
        p.hand.extend([c("Ox of Agonas")?, c("Plains")?]);
        p.library = vec![c("Forest")?; 5];
        let mut q = Player::default();
        q.put_in_play(c("Island")?);
        q.hand.push(c("Stifle")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.cast_main(0, Target::None)?;
        g.resolve_top()?;
        zones(&format!("ox-{stifle}-entered"), &g, One);
        if stifle {
            let target = g
                .abilities_on_stack()
                .last()
                .ok_or("missing Ox trigger")?
                .id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(target), 0)?;
        }
        g.resolve_stack()?;
        zones(&format!("ox-{stifle}-resolved"), &g, One);
    }
    let mut p = Player::default();
    for _ in 0..4 {
        p.put_in_play(c("Swamp")?);
    }
    p.hand.push(c("Dread Return")?);
    p.graveyard.push(c("Ashen Rider")?);
    let mut q = Player::default();
    for _ in 0..3 {
        q.put_in_play(c("Swamp")?);
    }
    q.put_in_play(c("Shivan Dragon")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let id = g.player(One).graveyard[0]
        .graveyard_id
        .ok_or("missing graveyard visit")?;
    g.cast_main(
        0,
        Target::Graveyard {
            owner: One,
            first: id,
            second: None,
        },
    )?;
    g.resolve_top()?;
    zones("rider-entered", &g, Two);
    g.resolve_stack()?;
    zones("rider-exiled", &g, Two);
    let rider = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Ashen Rider")
        .ok_or("missing rider")?
        .id;
    g.add_card_to_zone(Two, PlayerZone::Hand, c("Murder")?);
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Creature {
            controller: One,
            id: rider,
        },
        0,
    )?;
    g.resolve_top()?;
    zones("rider-died", &g, Two);
    g.resolve_stack()?;
    zones("rider-finished", &g, Two);
    for mode in ["mana", "six", "self", "opponent"] {
        let mut p = Player::default();
        p.put_in_play(c("Cephalid Coliseum")?);
        p.put_in_play(c("Island")?);
        p.graveyard = vec![c("Mountain")?; if mode == "six" { 6 } else { 7 }];
        let mut q = Player::default();
        let target = if mode == "opponent" {
            q.library = vec![c("Forest")?; 5];
            Two
        } else {
            p.library = vec![c("Forest")?; 5];
            One
        };
        let coliseum = p.battlefield[0].id;
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        if mode == "mana" {
            g.activate_mana(One, coliseum, forge_native::mana::Color::Blue, None)?;
        } else if mode == "six" {
            if g.activate_draw_for(One, coliseum, target).is_ok() {
                return Err("threshold at six".into());
            }
        } else {
            g.activate_draw_for(One, coliseum, target)?;
        }
        zones(&format!("coliseum-{mode}-activated"), &g, target);
        g.resolve_stack()?;
        zones(&format!("coliseum-{mode}-resolved"), &g, target);
    }
    Ok(())
}
