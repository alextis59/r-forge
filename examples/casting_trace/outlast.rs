use super::{CastFrom, Catalog, Game, One, Player, Two, parse_card, record_creature_board};
use forge_native::game::{Phase, depths::PermanentRef};

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "normal",
        "trigger-stifled",
        "ability-stifled",
        "bounce",
        "doubled",
        "no-counters",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Herald of Anafenza")?);
        p.battlefield[0].summoning_sick = false;
        if mode == "doubled" {
            p.put_in_play(card("Doubling Season")?);
        }
        if mode == "no-counters" {
            q.put_in_play(card("Solemnity")?);
        }
        for _ in 0..3 {
            p.put_in_play(card("Plains")?);
        }
        q.put_in_play(card("Island")?);
        if mode.ends_with("stifled") {
            q.hand.push(card("Stifle")?);
        }
        if mode == "bounce" {
            q.hand.push(card("Unsummon")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let host = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        };
        g.activate_outlast(One, host.id)?;
        let label = format!("outlast-{mode}");
        record_creature_board(&label, "activated", &g);
        if mode.ends_with("stifled") {
            let mut abilities = g.stack_targets();
            let target = if mode == "ability-stifled" {
                abilities.next()
            } else {
                abilities.next_back()
            }
            .ok_or("missing outlast stack entry")?
            .1;
            drop(abilities);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            g.resolve_top()?;
        }
        if mode == "bounce" {
            g.cast_with_priority(Two, CastFrom::Hand(0), host.target(), 0)?;
            g.resolve_top()?;
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        record_creature_board(&label, "first", &g);
        g.resolve_stack()?;
        record_creature_board(&label, "done", &g);
    }
    Ok(())
}
