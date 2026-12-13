use super::*;
use forge_native::game::{Phase, Seat, card_identity::PlayerZone};

fn board(g: &Game, seat: Seat) -> String {
    let p = g.player(seat);
    let mut creatures: Vec<_> = p
        .battlefield
        .iter()
        .filter(|b| b.card.has_type("Creature"))
        .map(|b| {
            format!(
                "{}/{}/{}",
                b.card.name, b.plus_one_counters, b.minus_one_counters
            )
        })
        .collect();
    creatures.sort();
    format!(
        "{}:{}:{}",
        p.poison,
        p.hand.iter().filter(|c| c.name == "Plains").count(),
        creatures.join(",")
    )
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(cat.get(name).ok_or_else(|| format!("unknown {name}"))?);
    for line in include_str!("../../fixtures/counter-events.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let [mode, own, other, actions]: [&str; 4] = line
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "invalid counter scenario")?;
        let mut players = [Player::default(), Player::default()];
        for (seat, names) in [(One, own), (Two, other)] {
            let p = &mut players[seat as usize];
            for name in names.split(';').filter(|n| *n != "-") {
                p.put_in_play(card(name)?);
                p.battlefield.last_mut().unwrap().summoning_sick = false;
            }
            for land in ["Bayou"; 7]
                .into_iter()
                .chain(["Volcanic Island"; 4])
                .chain(["Plains"; 3])
            {
                p.put_in_play(card(land)?);
            }
            p.library = vec![card("Plains")?; 12];
        }
        let mut g = Game::new(players);
        g.phase = Phase::Main1;
        g.check_state_effects();
        for (step, action) in actions.split('|').enumerate() {
            if action == "next-turn" {
                g.phase = Phase::End;
                g.advance()?;
                while g.phase != Phase::Main1 {
                    g.advance()?;
                }
            } else if action == "resolve" {
                g.resolve_top().map_err(|e| format!("{mode}/{step}: {e}"))?;
            } else if action == "all" {
                g.resolve_stack()?;
            } else if let Some(names) = action.strip_prefix("attack ") {
                g.phase = Phase::Combat;
                let indices: Vec<_> = names
                    .split('+')
                    .map(|n| {
                        g.player(One)
                            .battlefield
                            .iter()
                            .position(|b| b.card.name == n)
                            .ok_or("missing attacker")
                    })
                    .collect::<Result<_, _>>()?;
                g.declare_attackers(&indices, |_| false)?;
            } else {
                let (caster, name, target) = if action == "stifle" {
                    let top = g
                        .abilities_on_stack()
                        .next_back()
                        .ok_or("missing trigger")?;
                    (Two, "Stifle", Target::Ability(top.id))
                } else {
                    let s = action.strip_prefix("cast ").ok_or("unknown action")?;
                    let (name, target) = if let Some((name, target)) = s.split_once(" > ") {
                        let (side, victim) = target.split_once('/').ok_or("missing seat")?;
                        let controller = if side == "own" { One } else { Two };
                        let b = g
                            .player(controller)
                            .battlefield
                            .iter()
                            .find(|b| b.card.name == victim)
                            .ok_or("missing target")?;
                        (
                            name,
                            Target::Creature {
                                controller,
                                id: b.id,
                            },
                        )
                    } else {
                        (s, Target::None)
                    };
                    (One, name, target)
                };
                let index = match g.player(caster).hand.iter().position(|c| c.name == name) {
                    Some(i) => i,
                    None => {
                        let i = g.player(caster).hand.len();
                        g.add_card_to_zone(caster, PlayerZone::Hand, card(name)?);
                        i
                    }
                };
                g.cast_with_priority(caster, CastFrom::Hand(index), target, 0)
                    .map_err(|e| format!("{mode} {name}: {e}"))?;
            }
            println!(
                "TRACE counter-event-{mode}-{step}|{}|{}|{}",
                g.stack_size(),
                board(&g, One),
                board(&g, Two)
            );
        }
    }
    Ok(())
}
