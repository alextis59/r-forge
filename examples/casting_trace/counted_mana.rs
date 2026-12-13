use super::*;
use forge_native::{
    game::{Destination, Phase},
    mana::Color::{Black, Blue, Colorless, Green, White},
};
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing counted mana card")?);
    for count in [0, 2] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Swamp")?);
        p.hand.push(card("Bubbling Muck")?);
        q.put_in_play(card("Urborg, Tomb of Yawgmoth")?);
        q.put_in_play(card("Tolarian Academy")?);
        for _ in 0..count {
            q.put_in_play(card("Memnite")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
        let source = g.player(Two).battlefield[1].id;
        g.activate_mana_filter(Two, source, 0, &vec![Blue; count])?;
        let pool = &g.player(Two).mana_pool;
        println!(
            "TRACE counted-academy-swamp-{count}|{}/{}|{}",
            pool.iter().filter(|&&m| m == 2).count(),
            pool.iter().filter(|&&m| m == 4).count(),
            g.stack_size()
        );
    }
    for (name, others, remove, color) in [
        ("Tolarian Academy", &[][..], false, Blue),
        (
            "Tolarian Academy",
            &["Memnite", "Ornithopter", "Grizzly Bears"],
            true,
            Blue,
        ),
        ("Gaea's Cradle", &["Memnite", "Grizzly Bears"], false, Green),
        ("Circle of Dreams Druid", &["Grizzly Bears"], false, Green),
        (
            "Serra's Sanctum",
            &["Glorious Anthem", "Sanctum Weaver"],
            true,
            White,
        ),
        ("Sanctum Weaver", &["Glorious Anthem"], false, White),
        (
            "Overgrown Battlement",
            &["Wall of Omens", "Grizzly Bears"],
            false,
            Green,
        ),
        (
            "Powerstone Shard",
            &["Powerstone Shard", "Memnite"],
            false,
            Colorless,
        ),
        (
            "Baldur's Gate",
            &["Plains", "Plains", "Azorius Guildgate", "Simic Guildgate"],
            false,
            White,
        ),
        (
            "Cabal Coffers",
            &[
                "Plains",
                "Plains",
                "Swamp",
                "Snow-Covered Swamp",
                "Underground Sea",
            ],
            false,
            Black,
        ),
        (
            "Cabal Stronghold",
            &[
                "Plains",
                "Plains",
                "Plains",
                "Swamp",
                "Snow-Covered Swamp",
                "Underground Sea",
            ],
            false,
            Black,
        ),
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card(name)?);
        p.battlefield[0].summoning_sick = false;
        for &piece in others {
            p.put_in_play(card(piece)?);
            q.put_in_play(card(piece)?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let mode = format!(
            "{}-{}{}",
            name.replace(" ", "-"),
            others.len(),
            if remove { "-remove" } else { "" }
        );
        let trace = |g: &Game, step| {
            let p = g.player(One);
            let colors = p
                .mana_pool
                .iter()
                .fold(0u16, |mask, c| mask | (c & 63))
                .count_ones();
            println!(
                "TRACE counted-{mode}-{step}|{}|{}|{colors}|{}",
                p.battlefield[0].tapped,
                p.mana_pool.len(),
                g.stack_size()
            );
        };
        trace(&g, "ready");
        if remove {
            let victim = g.player(One).battlefield[1].id;
            g.move_from_battlefield(One, victim, Destination::Hand)?;
        }
        let p = g.player(One);
        let host = &p.battlefield[0];
        let count = p.mana_filter_output(&host.card.mana_filters[0]).amount();
        g.activate_mana_filter(One, host.id, 0, &vec![color; count])?;
        trace(&g, "mana");
    }
    Ok(())
}
