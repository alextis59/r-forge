use super::*;
use forge_native::game::{Destination, Phase, card_identity::PlayerZone};
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown {n}"))?);
    for mode in [
        "probe",
        "peek",
        "fizzle",
        "emperion",
        "fetch",
        "counter-fetch",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        q.hand.push(card("Hill Giant")?);
        p.library.push(card("Forest")?);
        q.library.push(card("Plains")?);
        p.put_in_play(card("Island")?);
        if mode == "fizzle" {
            for _ in 0..3 {
                q.put_in_play(card("Plains")?);
            }
        }
        if mode == "emperion" {
            q.put_in_play(card("Platinum Emperion")?);
        }
        if mode.ends_with("fetch") {
            q.put_in_play(card("Evolving Wilds")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.check_state_effects();
        let trace = |g: &Game, step: &str| {
            let (p, q) = (g.player(One), g.player(Two));
            let seen = q
                .hand
                .iter()
                .find(|c| c.name == "Hill Giant")
                .unwrap()
                .seen_in_hand_by
                .is_some_and(|(s, _)| s == One);
            let cards = |cs: &[Card]| {
                let mut n: Vec<_> = cs.iter().map(|c| c.name).collect();
                n.sort();
                n.join(",")
            };
            let mut board: Vec<_> = q
                .battlefield
                .iter()
                .map(|b| format!("{}{}", b.card.name, if b.tapped { "(T)" } else { "" }))
                .collect();
            board.sort();
            println!(
                "TRACE protection-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                q.life,
                q.can_pay_life(0),
                q.can_pay_life(1),
                seen,
                cards(&p.hand),
                board.join(","),
                cards(&q.graveyard),
                cards(&q.exile),
                cards(&p.graveyard)
            );
        };
        let attempt_life_change = |g: &mut Game| {
            g.set_life_total(Two, g.player(Two).life - 3);
            g.set_life_total(Two, g.player(Two).life + 1);
        };
        if mode.ends_with("fetch") {
            g.activate_basic_land_search(Two, g.player(Two).battlefield[0].id)?;
            trace(&g, "paid");
            if mode == "counter-fetch" {
                let top = g.abilities_on_stack().last().unwrap().id;
                g.add_card_to_zone(One, PlayerZone::Hand, card("Stifle")?);
                g.cast_with_priority(One, CastFrom::Hand(0), Target::Ability(top), 0)?;
            }
        } else if mode == "emperion" {
            attempt_life_change(&mut g);
            trace(&g, "locked");
            g.move_from_battlefield(Two, g.player(Two).battlefield[0].id, Destination::Hand)?;
            attempt_life_change(&mut g);
        } else {
            g.add_card_to_zone(
                One,
                PlayerZone::Hand,
                card(if mode == "peek" {
                    "Peek"
                } else {
                    "Gitaxian Probe"
                })?,
            );
            g.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)?;
            trace(&g, "paid");
            if mode == "fizzle" {
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Teferi's Protection")?);
                g.cast_with_priority(Two, CastFrom::Hand(1), Target::None, 0)?;
                g.resolve_top()?;
                attempt_life_change(&mut g);
                trace(&g, "protected");
            }
        }
        g.resolve_stack()?;
        trace(&g, "done");
    }
    Ok(())
}
