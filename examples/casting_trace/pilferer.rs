use super::{CastFrom, Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{Attack, Destination, Phase, SpellMana, card_identity::PlayerZone};

fn trace(mode: &str, step: &str, g: &Game) {
    let mut exile: Vec<_> = g.player(Two).exile.iter().map(|c| c.name).collect();
    exile.sort();
    let treasure = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.has_type("Treasure"))
        .count();
    let effects = g
        .player(One)
        .command_zone
        .iter()
        .filter(|c| c.game_name().contains("Ragavan"))
        .count();
    println!(
        "TRACE pilferer-{mode}-{step}|{}|{treasure}|{}|{}|{effects}|{}",
        g.player(Two).life,
        exile.join(","),
        g.granted_exile_sources(One).count(),
        g.stack_size()
    );
}
pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "hit",
        "land",
        "expire",
        "empty",
        "blocked",
        "stifle",
        "bounce-source",
        "treasure",
        "wrong-color",
        "doubled",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.library = vec![card("Runeclaw Bear")?; 6];
        if mode != "empty" {
            q.library = vec![card("Runeclaw Bear")?; 5];
            q.library.push(card(if mode == "land" {
                "Island"
            } else {
                "Merfolk of the Pearl Trident"
            })?);
        }
        if mode == "doubled" {
            p.put_in_play(card("Doubling Season")?);
        }
        if mode == "blocked" {
            q.put_in_play(card("Hill Giant")?);
        }
        p.put_in_play(card("Mountain")?);
        p.put_in_play(card("Mountain")?);
        q.put_in_play(card("Island")?);
        p.hand.push(card("Ragavan, Nimble Pilferer")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::Dash)?;
        g.resolve_top()?;
        let i = g.player(One).battlefield.len() - 1;
        let id = g.player(One).battlefield[i].id;
        g.advance()?;
        g.declare_attackers(&[i], |_| true)?;
        g.declare_blocks_with_priority(&[Attack {
            attacker: i,
            blockers: if mode == "blocked" {
                vec![0]
            } else {
                Vec::new()
            },
        }])?;
        g.advance_combat_damage()?;
        trace(mode, "hit", &g);
        if matches!(mode, "bounce-source" | "stifle") {
            let (n, target) = if mode == "stifle" {
                (
                    "Stifle",
                    g.stack_targets().next_back().ok_or("missing hit")?.1,
                )
            } else {
                (
                    "Unsummon",
                    Target::Creature {
                        controller: One,
                        id,
                    },
                )
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card(n)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        while g.stack_size() != 0 {
            g.resolve_top()?
        }
        while g.phase != Phase::Main2 {
            g.advance()?;
        }
        trace(mode, "main2", &g);
        if matches!(mode, "treasure" | "wrong-color") {
            if mode == "wrong-color" {
                let token = g
                    .player(One)
                    .battlefield
                    .iter()
                    .find(|b| b.card.has_type("Treasure"))
                    .ok_or("missing treasure")?
                    .id;
                g.move_from_battlefield(One, token, Destination::Graveyard)?;
                g.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain")?);
            }
            let source = g
                .granted_exile_sources(One)
                .next()
                .ok_or("missing cast permission")?;
            let paid = g.cast_from(source, Target::None).is_ok();
            println!("TRACE pilferer-{mode}-paid|{paid}");
            if paid {
                g.resolve_top()?;
                let fish = g
                    .player(One)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == "Merfolk of the Pearl Trident")
                    .ok_or("missing stolen creature")?
                    .id;
                g.move_from_battlefield(One, fish, Destination::Hand)?;
                println!(
                    "TRACE pilferer-{mode}-owner-hand|{}",
                    g.player(Two)
                        .hand
                        .iter()
                        .any(|c| c.name == "Merfolk of the Pearl Trident")
                );
            }
        }
        g.advance()?;
        while g.stack_size() != 0 {
            g.resolve_top()?
        }
        g.advance()?;
        trace(mode, "next", &g);
    }
    Ok(())
}
