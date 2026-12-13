use super::{Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{Destination, Phase, card_identity::PlayerZone};

fn trace(mode: &str, step: &str, g: &Game) {
    let owner = g.player(Two);
    let mut creatures: Vec<_> = owner
        .battlefield
        .iter()
        .filter(|b| b.power_toughness().is_some())
        .map(|b| b.card.name)
        .collect();
    let mut hand: Vec<_> = owner.hand.iter().map(|c| c.name).collect();
    creatures.sort_unstable();
    hand.sort_unstable();
    println!(
        "TRACE warp-{mode}-{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        owner.life,
        creatures.join(","),
        hand.join(","),
        owner.library.len()
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(db.get(n).ok_or("missing Warp trace card")?);
    for mode in [
        "returns",
        "demon-stays",
        "demon-leaves",
        "demon-enters",
        "fizzle",
        "eye",
    ] {
        let mut game = Game::new([Player::default(), Player::default()]);
        game.phase = Phase::Main2;
        for _ in 0..3 {
            game.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain")?);
        }
        let victim = if mode == "eye" {
            "Pilgrim's Eye"
        } else {
            "Raving Oni-Slave"
        };
        game.add_card_to_zone(Two, PlayerZone::Battlefield, card(victim)?);
        if matches!(mode, "demon-stays" | "demon-leaves") {
            game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Renegade Demon")?);
        }
        let id = game.player(Two).battlefield[0].id;
        game.add_card_to_zone(One, PlayerZone::Hand, card("Chaos Warp")?);
        game.cast_main(
            0,
            Target::Creature {
                controller: Two,
                id,
            },
        )?;
        if mode == "fizzle" {
            game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island")?);
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Unsummon")?);
            game.cast_with_priority(
                Two,
                forge_native::game::CastFrom::Hand(0),
                Target::Creature {
                    controller: Two,
                    id,
                },
                0,
            )?;
            game.resolve_top()?;
        }
        trace(mode, "cast", &game);
        if mode == "fizzle" {
            game.resolve_top()?;
        }
        game.resolve_top()?;
        trace(mode, "warped", &game);
        if mode == "demon-enters" {
            game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Renegade Demon")?);
        }
        if mode == "demon-leaves" {
            let id = game
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Renegade Demon")
                .unwrap()
                .id;
            game.move_from_battlefield(Two, id, Destination::Hand)?;
        }
        if mode == "eye" {
            game.add_card_to_zone(Two, PlayerZone::Library, card("Island")?);
        }
        while game.stack_size() > 0 {
            game.resolve_top()?;
        }
        trace(mode, "done", &game);
    }
    Ok(())
}
