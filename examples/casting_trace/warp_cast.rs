use super::*;
use forge_native::game::{Phase, SpellMana, player_effect::PlayerEffect};

fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let board = p
        .battlefield
        .iter()
        .filter(|b| b.card.name == "Starfield Shepherd")
        .count();
    let effects = p
        .command_zone
        .iter()
        .filter(|c| matches!(c.player_effect, Some(PlayerEffect::Warped { .. })))
        .count();
    let mut hand: Vec<_> = p.hand.iter().map(|c| c.name).collect();
    hand.sort_unstable();
    println!(
        "TRACE warp-{mode}-{step}|{}|{board}|{}|{effects}|{}|{}",
        g.stack_size(),
        p.exile.len(),
        g.granted_exile_sources(One).count(),
        hand.join(",")
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing warp trace card")?);
    for mode in ["creature", "basic", "empty", "stifle", "bounce", "counter"] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.library = vec![card("Mountain")?; 10];
        if mode != "empty" {
            p.library.push(card(if mode == "basic" {
                "Snow-Covered Plains"
            } else {
                "Llanowar Elves"
            })?);
        }
        for _ in 0..8 {
            p.put_in_play(card("Plains")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        p.put_in_play(card("Momo, Friendly Flier")?);
        p.hand.push(card("Starfield Shepherd")?);
        let response = match mode {
            "counter" => Some("Counterspell"),
            "bounce" => Some("Unsummon"),
            "stifle" => Some("Stifle"),
            _ => None,
        };
        if let Some(name) = response {
            q.hand.push(card(name)?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from_with_mana(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Warp)?;
        println!(
            "TRACE warp-{mode}-cost|{}",
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped && b.card.is_land())
                .count()
        );
        if mode == "counter" {
            let id = g
                .stack_targets()
                .next_back()
                .ok_or("missing warped spell")?
                .1;
            g.cast_with_priority(Two, CastFrom::Hand(0), id, 0)?;
        }
        g.resolve_stack()?;
        trace(mode, "entered", &g);
        if mode == "bounce" {
            let id = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Starfield Shepherd")
                .ok_or("missing Shepherd")?
                .id;
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id,
                },
                0,
            )?;
            g.resolve_stack()?;
        }
        g.phase = Phase::Main2;
        g.advance()?;
        if mode == "stifle" {
            let id = g
                .abilities_on_stack()
                .last()
                .ok_or("missing warp exile trigger")?
                .id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
        }
        g.resolve_stack()?;
        trace(mode, "end", &g);
        if !g.player(One).exile.is_empty() {
            g.turn = 3;
            g.phase = Phase::Main1;
            trace(mode, "later", &g);
            let source = g
                .granted_exile_sources(One)
                .next()
                .ok_or("missing warp recast permission")?;
            g.cast_from(source, Target::None)?;
            g.resolve_stack()?;
            trace(mode, "recast", &g);
        }
    }
    Ok(())
}
