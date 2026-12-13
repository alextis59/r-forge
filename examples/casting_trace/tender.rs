use super::*;
use forge_native::{
    game::{
        Destination, Phase,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color::{Blue, Green, White},
};

fn trace(mode: &str, step: &str, g: &Game) {
    let player = g.player(One);
    let mut board: Vec<_> = player
        .battlefield
        .iter()
        .map(|b| {
            let stats = b
                .power_toughness()
                .map_or_else(|| "-".into(), |(p, t)| format!("{p}/{t}"));
            format!("{}/{}/{stats}", b.card.name, b.tapped)
        })
        .collect();
    board.sort();
    let mana: Vec<_> = [1, 2, 4, 8, 16, 32]
        .iter()
        .map(|bit| {
            player
                .mana_pool
                .iter()
                .filter(|&&m| m & bit != 0)
                .count()
                .to_string()
        })
        .collect();
    println!(
        "TRACE tender-{mode}-{step}|{}|{}|{}",
        g.stack_size(),
        board.join(","),
        mana.join(",")
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(db.get(name).ok_or("missing Tender trace card")?);
    for mode in ["untap", "remove-aura", "remove-subject", "stifle", "elder"] {
        let elder = mode == "elder";
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card(if elder {
            "Faeburrow Elder"
        } else {
            "Bloom Tender"
        })?);
        p.battlefield[0].summoning_sick = false;
        if elder {
            p.put_in_play(card("Merfolk of the Pearl Trident")?);
        }
        q.put_in_play(card("Raging Goblin")?);
        q.put_in_play(card("Island")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if !elder {
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Freed from the Real")?);
        }
        let producer = g.player(One).battlefield[0].id;
        let other = g.player(One).battlefield[1].id;
        trace(mode, "start", &g);
        if elder {
            g.move_from_battlefield(One, other, Destination::Hand)?;
            trace(mode, "lost-blue", &g);
        }
        g.activate_mana_filter(One, producer, 0, &[if elder { White } else { Blue }, Green])?;
        trace(mode, "mana", &g);
        if elder {
            continue;
        }
        let source = PermanentRef {
            controller: One,
            id: other,
        };
        g.activate_board_ability(Play {
            source,
            ability: 1,
            targets: Targets::All,
        })?;
        trace(mode, "paid", &g);
        match mode {
            "remove-aura" => g.move_from_battlefield(One, other, Destination::Hand)?,
            "remove-subject" => g.move_from_battlefield(One, producer, Destination::Hand)?,
            "stifle" => {
                let top = g.abilities_on_stack().last().unwrap().id;
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)?;
            }
            _ => {}
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        if mode == "untap" {
            g.activate_mana_filter(One, producer, 0, &[Blue, Green])?;
            trace(mode, "second-mana", &g);
            g.activate_board_ability(Play {
                source,
                ability: 0,
                targets: Targets::All,
            })?;
            g.resolve_stack()?;
            trace(mode, "tap-done", &g);
        }
    }
    Ok(())
}
