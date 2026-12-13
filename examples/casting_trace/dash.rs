use super::{CastFrom, Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::{
    duel::{PriorityPlay, choose_priority_play},
    game::{Phase, SpellMana, card_identity::PlayerZone},
    state_evaluator::creature,
};

fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let mut bodies: Vec<_> = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (power, toughness) = b.power_toughness()?;
            Some(format!(
                "{}/{power}/{toughness}/{}/{}/{}",
                b.card.name,
                b.has_haste(),
                b.was_dashed(),
                creature(b)?
            ))
        })
        .collect();
    bodies.sort();
    let mut hand: Vec<_> = p.hand.iter().map(|c| c.name).collect();
    let mut grave: Vec<_> = p.graveyard.iter().map(|c| c.name).collect();
    hand.sort();
    grave.sort();
    let tapped = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    println!(
        "TRACE dash-{mode}-{step}|{tapped}|{}|{}|{}|{}",
        bodies.join(","),
        hand.join(","),
        grave.join(","),
        g.stack_size()
    );
}
pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "regular",
        "dash",
        "riot",
        "bounce-recast",
        "counter-trigger",
        "counter-spell",
        "reduced",
        "two-reducers",
        "scout",
        "blocked",
        "main-two",
    ] {
        let scout = matches!(mode, "scout" | "blocked" | "main-two");
        let discount = matches!(mode, "reduced" | "two-reducers");
        let name = if scout || mode == "riot" {
            "Mardu Scout"
        } else if discount {
            "Sprinting Warbrute"
        } else {
            "Lightning Berserker"
        };
        let mut p = Player::default();
        let mut q = Player::default();
        if mode == "riot" {
            p.put_in_play(card("Rhythm of the Wild")?);
        }
        if discount {
            p.put_in_play(card("Warbringer")?);
        }
        if mode == "two-reducers" {
            p.put_in_play(card("Warbringer")?);
        }
        if mode == "blocked" {
            q.put_in_play(card("Craw Wurm")?);
        }
        p.put_in_play(card("Mountain")?);
        if mode != "two-reducers" {
            p.put_in_play(card(if scout || discount {
                "Plains"
            } else {
                "Mountain"
            })?);
        }
        q.put_in_play(card("Island")?);
        q.put_in_play(card("Island")?);
        p.hand.push(card(name)?);
        p.library = vec![card("Runeclaw Bear")?; 6];
        q.library = p.library.clone();
        let mut g = Game::new([p, q]);
        if mode == "riot" {
            g.set_life_total(Two, 2);
        }
        g.phase = if mode == "main-two" {
            Phase::Main2
        } else {
            Phase::Main1
        };
        if scout || mode == "dash" {
            let preferred = choose_priority_play(&mut g, One, Default::default())
                == Some(PriorityPlay::Dash(CastFrom::Hand(0)));
            println!("TRACE dash-{mode}-preferred|{preferred}");
        }
        let mana = if mode == "regular" {
            SpellMana::Printed
        } else {
            SpellMana::Dash
        };
        g.cast_hand_with_mana(One, 0, Target::None, 0, mana)?;
        println!(
            "TRACE dash-{mode}-mana-value|{}",
            g.stack_cards().next().unwrap().printed_mana_value()
        );
        trace(mode, "cast", &g);
        if mode == "counter-spell" {
            let target = g.stack_targets().next_back().unwrap().1;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Counterspell")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        while g.stack_size() != 0 {
            g.resolve_top()?
        }
        trace(mode, "resolved", &g);
        if mode == "dash" {
            let id = g.player(One).battlefield.last().unwrap().id;
            g.activate_self_pump(One, id)?;
            g.resolve_top()?;
            trace(mode, "pumped", &g);
        }
        if mode == "bounce-recast" {
            let id = g.player(One).battlefield.last().unwrap().id;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Unsummon")?);
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id,
                },
                0,
            )?;
            g.resolve_top()?;
            g.cast_main(0, Target::None)?;
            g.resolve_top()?;
        }
        g.phase = Phase::Main2;
        g.advance()?;
        trace(mode, "end", &g);
        if mode == "counter-trigger" {
            let target = g.stack_targets().next_back().unwrap().1;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        while g.stack_size() != 0 {
            g.resolve_top()?
        }
        trace(mode, "done", &g);
    }
    Ok(())
}
