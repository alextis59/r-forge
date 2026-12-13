use super::*;
use forge_native::{
    game::{
        Phase, Seat, card_identity::PlayerZone, cauldron::GraveyardCard, graveyard_exiler::Play,
    },
    mana::Color,
};

fn state(game: &Game, seat: Seat) -> String {
    let p = game.player(seat);
    let list = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort();
        names.join(",")
    };
    let mut creatures: Vec<_> = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (p, t) = b.power_toughness()?;
            Some(format!("{}/{p}/{t}/{}", b.card.name, b.tapped))
        })
        .collect();
    creatures.sort();
    let pool = (0..5)
        .map(|i| {
            p.mana_pool
                .iter()
                .filter(|&&m| m & (1 << i) != 0)
                .count()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("/");
    format!(
        "{}|{}|{}|{}|{}",
        p.life,
        pool,
        creatures.join(","),
        list(&p.graveyard),
        list(&p.exile)
    )
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(cat.get(name).ok_or("missing graveyard fixture")?);
    for mode in [
        "white",
        "blue",
        "black",
        "red",
        "green",
        "drain",
        "gain",
        "stifle",
        "source-gone",
        "competing",
        "reanimate",
        "token",
        "token-source-gone",
    ] {
        let token = mode.starts_with("token");
        let host = if token {
            "Cemetery Reaper"
        } else {
            "Deathrite Shaman"
        };
        let victim = match mode {
            "drain" => "Lightning Bolt",
            "gain" | "competing" | "reanimate" | "token" | "token-source-gone" => "Serra Angel",
            _ => "Forest",
        };
        let mut players = [Player::default(), Player::default()];
        for (seat, p) in [One, Two].into_iter().zip(&mut players) {
            if seat == One || mode == "competing" {
                p.put_in_play(card(host)?);
                p.battlefield[0].summoning_sick = false;
            }
            for land in ["Bayou"; 4].into_iter().chain(["Underground Sea"; 2]) {
                p.put_in_play(card(land)?);
            }
        }
        let mut g = Game::new(players);
        g.phase = Phase::Main1;
        g.add_card_to_zone(Two, PlayerZone::Graveyard, card(victim)?);
        let id = g.player(Two).graveyard[0].graveyard_id.unwrap();
        let candidate = |g: &Game, s| -> Result<Play, String> {
            let play = g
                .graveyard_exile_plays(s)
                .into_iter()
                .map(|(_, play)| play)
                .find(|p| p.target == GraveyardCard { owner: Two, id })
                .ok_or("missing legal graveyard activation")?;
            Ok(play)
        };
        let trace = |step: &str, g: &Game| {
            println!(
                "TRACE exiler-{mode}-{step}|{}|{}|{}",
                g.stack_size(),
                state(g, One),
                state(g, Two)
            )
        };
        if mode == "reanimate" {
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Reanimate")?);
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Vedalken Orrery")?);
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Graveyard {
                    owner: Two,
                    first: id,
                    second: None,
                },
                0,
            )?;
            trace("spell", &g);
        }
        g.activate_graveyard_exile(One, candidate(&g, One)?)?;
        trace("activated", &g);
        if matches!(mode, "source-gone" | "token-source-gone" | "stifle") {
            let (spell, target) = if mode == "stifle" {
                (
                    "Stifle",
                    Target::Ability(g.abilities_on_stack().next_back().unwrap().id),
                )
            } else {
                (
                    "Murder",
                    Target::Creature {
                        controller: One,
                        id: g.player(One).battlefield[0].id,
                    },
                )
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card(spell)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            trace("responded", &g);
        } else if mode == "competing" {
            g.activate_graveyard_exile(Two, candidate(&g, Two)?)?;
            trace("responded", &g);
        }
        let color = match mode {
            "white" => Some(Color::White),
            "blue" => Some(Color::Blue),
            "black" => Some(Color::Black),
            "red" | "source-gone" => Some(Color::Red),
            "green" => Some(Color::Green),
            _ => None,
        };
        let mut step = 0;
        while g.stack_size() > 0 {
            if let Some(color) = color
                && g.stack_size() == 1
            {
                g.resolve_graveyard_mana(color)?;
            } else {
                g.resolve_top()?;
            }
            trace(&format!("resolved-{step}"), &g);
            step += 1;
        }
    }
    Ok(())
}
