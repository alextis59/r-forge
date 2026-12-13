use super::{Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{CastFrom, Destination, Phase, SimulationKind, card_identity::PlayerZone};

fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let mut exile = p.exile.iter().map(|c| c.name).collect::<Vec<_>>();
    exile.sort_unstable();
    let mut stats = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (p, t) = b.power_toughness()?;
            Some(format!(
                "{}={p}/{t}/{}",
                b.card.name,
                forge_native::state_evaluator::creature(b)?
            ))
        })
        .collect::<Vec<_>>();
    stats.sort_unstable();
    let playable = g.granted_exile_sources(One).count() + g.granted_exile_lands(One).count();
    let effects = p
        .command_zone
        .iter()
        .filter(|c| c.game_name().contains("Abbot of Keral Keep"))
        .count();
    println!(
        "TRACE abbot-{mode}-{step}|{}|{}|{}|{playable}|{effects}|{}|{}|{}",
        g.stack_size(),
        p.library.len(),
        exile.join(","),
        1 - p.remaining_land_plays(),
        stats.join(","),
        g.player(Two).life
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing Abbot trace card")?);
    for mode in ["regular", "one-life", "frozen"] {
        let mut p = Player::default();
        p.life = if mode == "one-life" { 1 } else { 20 };
        p.put_in_play(card("Mana Confluence")?);
        if mode == "one-life" {
            p.put_in_play(card("Platinum Angel")?);
        }
        if mode == "frozen" {
            p.put_in_play(card("Platinum Emperion")?);
        }
        let mut game = Game::new([p, Player::default()]);
        game.phase = Phase::Main1;
        let id = game.player(One).battlefield[0].id;
        let usable = game
            .activate_mana(One, id, forge_native::mana::Color::Red, None)
            .is_ok();
        let p = game.player(One);
        println!(
            "TRACE confluence-{mode}|{usable}|{}|{}|{}",
            p.life,
            p.battlefield[0].tapped,
            p.mana_pool.len()
        );
    }
    for mode in [
        "land", "spent", "spell", "bounce", "stifle", "empty", "double", "expire",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..3 {
            p.put_in_play(card("Mountain")?);
        }
        q.put_in_play(card("Island")?);
        if mode == "double" {
            p.put_in_play(card("Panharmonicon")?);
            p.library.push(card("Mountain")?);
        }
        if mode != "empty" {
            p.library.push(card(if matches!(mode, "land" | "spent") {
                "Mountain"
            } else {
                "Lightning Bolt"
            })?);
        }
        if mode == "spent" {
            p.hand.push(card("Mountain")?);
        }
        p.hand.push(card("Abbot of Keral Keep")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        if mode == "spent" {
            g.play_land(0)?;
        }
        g.cast_main(0, Target::None)?;
        g.resolve_top()?;
        trace(mode, "entry", &g);
        if mode == "bounce" {
            let b = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Abbot of Keral Keep")
                .unwrap();
            g.move_from_battlefield(One, b.id, Destination::Hand)?;
        }
        if mode == "stifle" {
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing Abbot trigger")?
                .1;
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        if matches!(mode, "empty" | "stifle") {
            continue;
        }
        if matches!(mode, "double" | "bounce") {
            trace(
                mode,
                "copy",
                &g.simulation_copy(SimulationKind::Standard, true),
            );
        }
        if mode == "expire" {
            g.advance()?;
            g.advance()?;
            trace(mode, "expired", &g);
            continue;
        }
        if g.player(One).exile[0].is_land() {
            if g.can_play_land() {
                let play = g
                    .granted_exile_lands(One)
                    .next()
                    .ok_or("missing exiled land")?
                    .0;
                g.play_land_from_exile(play)?;
            }
            trace(mode, "land", &g);
        } else {
            let from = g
                .granted_exile_sources(One)
                .next()
                .ok_or("missing exiled spell")?;
            g.cast_with_priority(One, from, Target::Player(Two), 0)?;
            trace(mode, "cast", &g);
            g.resolve_top()?;
            trace(mode, "top", &g);
            g.resolve_stack()?;
            trace(mode, "done", &g);
        }
    }
    Ok(())
}
