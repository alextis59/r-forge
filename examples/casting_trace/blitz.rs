use super::{CastFrom, Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{BlitzOrigin, Commander, Phase, SpellMana, card_identity::PlayerZone};
fn trace(mode: &str, step: &str, g: &Game, name: &str) {
    let p = g.player(One);
    let body = p
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .map_or_else(
            || "-".into(),
            |b| {
                let (a, t) = b.power_toughness().unwrap();
                format!("{}/{}/{a}/{t}", b.blitz_instances(), b.has_haste())
            },
        );
    let mut hand: Vec<_> = p.hand.iter().map(|c| c.name).collect();
    hand.sort();
    let mut grave: Vec<_> = p.graveyard.iter().map(|c| c.name).collect();
    grave.sort();
    println!(
        "TRACE blitz-{mode}-{step}|{}|{}|{body}|{}|{}|{}|{}",
        p.life,
        p.battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        hand.join(","),
        grave.join(","),
        p.exile.len(),
        g.stack_size()
    );
}
pub(super) fn run<'a>(catalog: &'a Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "regular",
        "granted",
        "removed-on-stack",
        "removed-after",
        "stifle-sac",
        "stifle-draw",
        "exile",
        "discount",
        "underdog",
        "sabin",
        "sabin-granted",
        "below",
        "enemy",
        "counterspell",
        "riot",
        "riot-underdog",
        "rogue-token",
        "treasure-token",
        "rhino-token",
    ] {
        let grave = matches!(mode, "underdog" | "sabin");
        let riot = mode.starts_with("riot");
        let printed = grave || mode.ends_with("-token") || mode == "riot-underdog";
        let name = match mode {
            "underdog" | "riot-underdog" => "Tenacious Underdog",
            "sabin" | "sabin-granted" => "Sabin, Master Monk",
            "below" => "Grizzly Bears",
            "rogue-token" => "Girder Goons",
            "treasure-token" => "Riveteers Requisitioner",
            "rhino-token" => "Workshop Warchief",
            _ => "Serra Angel",
        };
        let mut p = Player::default();
        let mut q = Player::default();
        if !printed {
            (if mode == "enemy" { &mut q } else { &mut p })
                .put_in_play(card("Henzie \"Toolbox\" Torre")?);
        }
        if mode == "discount" {
            p.commanders.push(Commander {
                name: "Isamaru, Hound of Konda",
                color_identity: 1,
                command_casts: 2,
                return_to_command: true,
            });
        }
        if riot {
            p.put_in_play(card("Rhythm of the Wild")?);
        }
        if mode == "exile" {
            q.put_in_play(card("Kalitas, Traitor of Ghet")?);
        }
        let land = match mode {
            "underdog" | "riot-underdog" | "rogue-token" => "Swamp",
            "rhino-token" => "Forest",
            "treasure-token" | "sabin" | "sabin-granted" => "Mountain",
            _ => "Plains",
        };
        let land_count = match mode {
            "discount" => 3,
            "rhino-token" => 6,
            _ => 5,
        };
        for _ in 0..land_count {
            p.put_in_play(card(land)?);
        }
        q.put_in_play(card("Island")?);
        q.put_in_play(card("Island")?);
        p.library.push(card("Wastes")?);
        (if grave { &mut p.graveyard } else { &mut p.hand }).push(card(name)?);
        if mode == "sabin" {
            p.hand.push(card("Forest")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = if riot { Phase::Main1 } else { Phase::Main2 };
        if riot {
            g.set_life_total(Two, 2);
        }
        let source = if grave {
            CastFrom::Graveyard(g.player(One).graveyard[0].graveyard_id.unwrap())
        } else {
            CastFrom::Hand(0)
        };
        let mana = if mode == "regular" {
            SpellMana::Printed
        } else {
            SpellMana::Blitz(if printed {
                BlitzOrigin::Printed
            } else {
                BlitzOrigin::Granted
            })
        };
        let cast = g.cast_from_with_mana(One, source, Target::None, 0, mana);
        if matches!(mode, "below" | "enemy") {
            println!("TRACE blitz-{mode}-legal|{}", cast.is_ok());
            continue;
        }
        cast?;
        trace(mode, "cast", &g, name);
        let respond = |g: &mut Game<'a>, spell: &str, target: Target| {
            g.add_card_to_zone(Two, PlayerZone::Hand, card(spell)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
                .map_err(str::to_owned)
        };
        if mode == "counterspell" {
            let t = g.stack_targets().next_back().unwrap().1;
            respond(&mut g, "Counterspell", t)?;
        }
        let henzie = Target::Creature {
            controller: One,
            id: 0,
        };
        if mode == "removed-on-stack" {
            respond(&mut g, "Unsummon", henzie)?;
        }
        while g.stack_size() != 0 {
            g.resolve_top()?
        }
        if mode == "removed-after" {
            respond(&mut g, "Unsummon", henzie)?;
            g.resolve_top()?;
        }
        trace(mode, "resolved", &g, name);
        g.phase = Phase::Main2;
        g.advance()?;
        trace(mode, "end", &g, name);
        if mode == "stifle-sac" {
            let t = g.stack_targets().next_back().unwrap().1;
            respond(&mut g, "Stifle", t)?;
        }
        if g.stack_size() != 0 {
            g.resolve_top()?;
        }
        trace(mode, "first", &g, name);
        if mode == "stifle-draw" {
            let t = g.stack_targets().next_back().unwrap().1;
            respond(&mut g, "Stifle", t)?;
        }
        while g.stack_size() != 0 {
            g.resolve_top()?
        }
        trace(mode, "done", &g, name);
        if mode.ends_with("-token") {
            let tokens: Vec<_> = g
                .player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.is_token)
                .map(|b| format!("{}/{}", b.card.name, b.tapped))
                .collect();
            println!("TRACE blitz-{mode}-tokens|{}", tokens.join(","));
        }
    }
    Ok(())
}
