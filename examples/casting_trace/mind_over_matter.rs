use super::*;
use forge_native::game::{
    Destination, Phase,
    board_ability::{Play, Targets},
    card_identity::PlayerZone,
    depths::PermanentRef,
};

fn trace(mode: &str, step: &str, g: &Game, target: PermanentRef) {
    let p = g.player(One);
    let state = g
        .player(target.controller)
        .battlefield
        .iter()
        .find(|b| b.id == target.id)
        .map_or("gone", |b| if b.tapped { "true" } else { "false" });
    println!(
        "TRACE mind-{mode}-{step}|{}|{}|{}|{state}",
        g.stack_size(),
        p.hand.len(),
        p.graveyard.len()
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing tap or untap card")?);
    for mode in [
        "enemy",
        "own",
        "untap",
        "leave-tapped",
        "untap-in-response",
        "fizzle",
        "source-gone",
        "counter",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Mind Over Matter")?);
        p.hand.push(card("Plains")?);
        q.put_in_play(card("Island")?);
        let own = matches!(mode, "own" | "untap" | "untap-in-response");
        let side = if own { &mut p } else { &mut q };
        side.put_in_play(card(if own { "Tolarian Academy" } else { "Memnite" })?);
        side.battlefield.last_mut().unwrap().tapped = matches!(mode, "untap" | "leave-tapped");
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let source = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        };
        let controller = if own { One } else { Two };
        let target = PermanentRef {
            controller,
            id: g.player(controller).battlefield.last().unwrap().id,
        };
        trace(mode, "ready", &g, target);
        g.activate_board_ability_discarding(
            Play {
                source,
                ability: 0,
                targets: Targets::One(target),
            },
            0,
        )?;
        trace(mode, "paid", &g, target);
        match mode {
            "untap-in-response" => g.activate_mana_filter(One, target.id, 0, &[])?,
            "fizzle" => g.move_from_battlefield(target.controller, target.id, Destination::Hand)?,
            "source-gone" => {
                g.move_from_battlefield(source.controller, source.id, Destination::Hand)?
            }
            "counter" => {
                let ability = g.abilities_on_stack().last().ok_or("missing activation")?;
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability.id), 0)?;
            }
            _ => {}
        }
        trace(mode, "response", &g, target);
        if matches!(mode, "untap" | "untap-in-response") {
            g.resolve_top_tap_or_untap(false)?;
        }
        while g.stack_size() != 0 {
            g.resolve_top()?;
        }
        trace(mode, "resolved", &g, target);
    }
    Ok(())
}
