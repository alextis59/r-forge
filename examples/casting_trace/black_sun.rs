use super::*;
use forge_native::game::{CastFrom, Phase, Seat};

fn state(mode: &str, step: &str, g: &Game) {
    let board = |seat: Seat| {
        let mut names = g
            .player(seat)
            .battlefield
            .iter()
            .filter_map(|b| {
                let (power, toughness) = b.power_toughness()?;
                Some(format!(
                    "{}/{power}/{toughness}/{}/{}/{}/{}",
                    b.card.name,
                    b.has_indestructible(),
                    b.keywords().flying,
                    b.tapped,
                    b.card.regeneration.is_some()
                ))
            })
            .collect::<Vec<_>>();
        names.sort();
        names.join(",")
    };
    let mut dead = [One, Two]
        .iter()
        .flat_map(|&s| g.player(s).graveyard.iter().map(|c| c.name))
        .collect::<Vec<_>>();
    dead.sort();
    println!(
        "TRACE black-sun-{mode}-{step}|{}|{}|{}|{}",
        board(One),
        board(Two),
        dead.join(","),
        g.stack_size()
    );
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in ["x0", "x2", "x3", "x6", "regen", "counter"] {
        let mut p = Player::default();
        for _ in 0..8 {
            p.put_in_play(card("Swamp")?);
        }
        for n in ["Grizzly Bears", "Ornithopter"] {
            p.put_in_play(card(n)?);
        }
        p.hand.push(card("Day of Black Sun")?);
        let mut q = Player::default();
        for n in [
            "Island",
            "Island",
            "Forest",
            "Darksteel Myr",
            "Endless Cockroaches",
            "Air Elemental",
            "River Boa",
        ] {
            q.put_in_play(card(n)?);
        }
        if mode == "counter" {
            q.hand.push(card("Counterspell")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.check_state_effects();
        let x = mode
            .strip_prefix('x')
            .and_then(|n| n.parse().ok())
            .unwrap_or(3);
        g.cast_with_priority(One, CastFrom::Hand(0), Target::None, x)?;
        state(mode, "cast", &g);
        if mode == "regen" {
            let id = g.player(Two).battlefield.last().unwrap().id;
            g.activate_regeneration(Two, id)?;
            g.resolve_top()?;
        }
        if mode == "counter" {
            let target = Target::Spell(g.top_spell_id().unwrap());
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        g.resolve_top()?;
        state(mode, "resolved", &g);
        g.resolve_stack()?;
        if mode == "regen" {
            g.phase = Phase::End;
            g.advance()?;
            let boa = g
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == "River Boa")
                .unwrap();
            println!(
                "TRACE black-sun-regen-expired|{}",
                boa.card.regeneration.is_some()
            );
        }
    }
    Ok(())
}
