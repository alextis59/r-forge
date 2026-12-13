use super::*;
use forge_native::game::{
    Destination, Phase,
    board_ability::{Play, Targets},
    card_identity::PlayerZone,
    depths::PermanentRef,
};

fn trace(mode: &str, step: &str, game: &Game) {
    let p = game.player(One);
    let mut creatures: Vec<_> = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (power, toughness) = b.power_toughness()?;
            let name = b.card.name;
            Some(format!(
                "{name}/{power}/{toughness}/{}/{}/{}",
                b.has_haste(),
                b.tapped,
                b.is_attacking()
            ))
        })
        .collect();
    creatures.sort();
    let names = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    println!(
        "TRACE hanweir-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        creatures.join(","),
        names(&p.exile),
        names(&p.hand),
        names(&p.graveyard),
        p.battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        game.stack_size()
    );
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing Hanweir card")?);
    for mode in [
        "meld",
        "missing",
        "partner-gone",
        "land-gone",
        "counter",
        "attack-front",
        "attack-back",
        "attack-lost",
        "attack-counter",
        "haste",
        "wrong-owner",
        "bounce",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Hanweir Battlements")?);
        if mode == "wrong-owner" {
            q.put_in_play(card("Hanweir Garrison")?);
        } else if mode != "missing" {
            p.put_in_play(card("Hanweir Garrison")?);
        }
        for _ in 0..5 {
            p.put_in_play(card("Mountain")?);
        }
        q.put_in_play(card("Island")?);
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main1;
        if mode != "attack-front" {
            let play = Play {
                source: PermanentRef {
                    controller: One,
                    id: 0,
                },
                ability: usize::from(mode != "haste"),
                targets: if mode == "haste" {
                    Targets::One(PermanentRef {
                        controller: One,
                        id: 1,
                    })
                } else {
                    Targets::All
                },
            };
            game.activate_board_ability(play)?;
            trace(mode, "paid", &game);
            if mode == "partner-gone" || mode == "land-gone" {
                game.move_from_battlefield(
                    One,
                    u64::from(mode == "partner-gone"),
                    Destination::Hand,
                )?;
            }
            if mode == "counter" {
                super::meld::stifle(&mut game, card("Stifle")?)?;
            }
            game.resolve_stack()?;
            trace(mode, "resolved", &game);
        }
        let attacker = game
            .player(One)
            .battlefield
            .iter()
            .position(|b| b.card.has_type("Creature"));
        if mode.starts_with("attack") {
            let i = attacker.ok_or("missing Hanweir attacker")?;
            let id = game.player(One).battlefield[i].id;
            game.advance()?;
            game.declare_attackers(&[i], |_| false)?;
            trace(mode, "declare", &game);
            if mode == "attack-lost" {
                game.move_from_battlefield(One, id, Destination::Hand)?;
            }
            if mode == "attack-counter" {
                super::meld::stifle(&mut game, card("Stifle")?)?;
            }
            game.resolve_stack()?;
            trace(mode, "tokens", &game);
        }
        if mode == "bounce" {
            let target = Target::Creature {
                controller: One,
                id: game.player(One).battlefield[attacker.unwrap()].id,
            };
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Unsummon")?);
            game.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            game.resolve_stack()?;
            trace(mode, "departed", &game);
        }
    }
    Ok(())
}
