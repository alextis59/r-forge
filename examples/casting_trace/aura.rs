use super::{Catalog, Game, One, Player, Target, Two, names, parse_card};
use forge_native::game::{Attack, CastFrom, Phase};

fn state(p: &Player) -> String {
    let mut creatures: Vec<_> = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (power, toughness) = b.power_toughness()?;
            Some(format!(
                "{}/{power}/{toughness}/{}/{}/{}/{}",
                b.card.game_name(),
                b.lifelink_instances(),
                b.indestructible_instances(),
                b.marked_damage(),
                b.plus_one_counters
            ))
        })
        .collect();
    creatures.sort();
    format!("{}|{}|{}", p.life, creatures.join(","), names(&p.graveyard))
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "lifelink",
        "double-link",
        "spirit",
        "enemy-spirit",
        "enemy-lifelink",
        "both",
        "aura-gone",
        "host-gone",
        "aura-then-host",
        "host-with-spirit",
        "stifle",
        "gift",
        "weight",
        "ignition",
        "linked-ignition",
        "fizzle",
        "furnace-ignition",
        "stacked-ignition",
        "opposing-triple-ignition",
        "shield-ignition",
        "furnace-first-shield-ignition",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        let ignition = mode.ends_with("ignition") || mode == "fizzle";
        let controller = if mode.starts_with("enemy-") { Two } else { One };
        let host_name = if ignition || matches!(mode, "gift" | "weight") {
            "Runeclaw Bear"
        } else {
            "Prodigal Sorcerer"
        };
        let side = if controller == One { &mut p } else { &mut q };
        side.put_in_play(card(host_name)?);
        let host = side.battlefield[0].id;
        p.put_in_play(card("Ajani's Pridemate")?);
        let pride = p.battlefield.last().unwrap().id;
        for (land, n) in [("Plains", 7), ("Mountain", 5), ("Swamp", 1)] {
            for _ in 0..n {
                p.put_in_play(card(land)?);
            }
        }
        if ignition {
            p.hand.push(card("Indestructibility")?);
            for name in ["Grizzly Bears", "Wall of Air"] {
                q.put_in_play(card(name)?);
            }
            if matches!(
                mode,
                "furnace-ignition"
                    | "stacked-ignition"
                    | "shield-ignition"
                    | "furnace-first-shield-ignition"
            ) {
                q.put_in_play(card("Furnace of Rath")?);
            }
            if mode == "stacked-ignition" {
                p.put_in_play(card("Fiery Emancipation")?);
            }
            if mode == "opposing-triple-ignition" {
                q.put_in_play(card("City on Fire")?);
            }
            if mode.ends_with("shield-ignition") {
                q.put_in_play(card("Samite Healer")?);
            }
        }
        let name = match mode {
            "gift" => "Gift of Orzhova",
            "weight" => "Dead Weight",
            "stifle" => "Spirit Link",
            m if m.contains("spirit") => "Spirit Link",
            _ => "Lifelink",
        };
        p.hand.push(card(name)?);
        if matches!(mode, "double-link" | "both" | "linked-ignition") {
            p.hand.push(card(if mode == "double-link" {
                "Lifelink"
            } else {
                "Spirit Link"
            })?);
        }
        if ignition {
            p.hand.push(card("Chandra's Ignition")?);
        }
        if mode == "stifle" {
            q.put_in_play(card("Island")?);
            q.hand.push(card("Stifle")?);
        }
        if matches!(mode, "aura-gone" | "aura-then-host") {
            q.put_in_play(card("Plains")?);
            q.put_in_play(card("Plains")?);
            q.hand.push(card("Disenchant")?);
        }
        if matches!(
            mode,
            "host-gone" | "aura-then-host" | "host-with-spirit" | "fizzle"
        ) {
            q.put_in_play(card("Island")?);
            q.hand.push(card("Unsummon")?);
        }
        let mut game = Game::with_starting_player([p, q], One);
        game.phase = Phase::Main1;
        let target = Target::Creature {
            controller,
            id: host,
        };
        if mode.ends_with("shield-ignition") {
            let id = game
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Samite Healer")
                .unwrap()
                .id;
            if mode.starts_with("furnace-first") {
                let furnace = game
                    .player(Two)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == "Furnace of Rath")
                    .unwrap()
                    .id;
                game.set_multipliers_before_prevention(
                    Two,
                    vec![forge_native::game::depths::PermanentRef {
                        controller: Two,
                        id: furnace,
                    }],
                );
            }
            game.activate_prevention(Two, id, Two.into())?;
            game.resolve_stack()?;
        }
        if ignition {
            game.cast_main(
                0,
                Target::Creature {
                    controller: One,
                    id: pride,
                },
            )?;
            game.resolve_stack()?;
        }
        game.cast_main(0, target)?;
        game.resolve_stack()?;
        if matches!(mode, "double-link" | "both" | "linked-ignition") {
            game.cast_main(0, target)?;
            game.resolve_stack()?;
        }
        for step in ["attached", "damage", "settled"] {
            if step == "damage" && mode != "weight" {
                if mode == "gift" {
                    game.phase = Phase::Combat;
                    game.begin_attacks(&[0], |_| true)?;
                    game.declare_blocks_with_priority(&[Attack {
                        attacker: 0,
                        blockers: vec![],
                    }])?;
                    game.advance_combat_damage()?;
                } else {
                    if ignition {
                        game.cast_main(0, target)?;
                    } else {
                        game.activate_damage(controller, host, controller.opponent().into())?;
                    }
                    if matches!(mode, "aura-gone" | "aura-then-host") {
                        let aura = game
                            .player(One)
                            .battlefield
                            .iter()
                            .find(|b| b.card.name == "Lifelink")
                            .unwrap();
                        game.cast_with_priority(
                            Two,
                            CastFrom::Hand(0),
                            Target::Creature {
                                controller: One,
                                id: aura.id,
                            },
                            0,
                        )?;
                        game.resolve_top()?;
                    }
                    if matches!(
                        mode,
                        "host-gone" | "aura-then-host" | "host-with-spirit" | "fizzle"
                    ) {
                        game.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
                        game.resolve_top()?;
                    }
                    game.resolve_top()?;
                }
            }
            if step == "settled" {
                if mode == "stifle" {
                    let trigger = game
                        .stack_targets()
                        .next_back()
                        .ok_or("missing Spirit Link trigger")?
                        .1;
                    game.cast_with_priority(Two, CastFrom::Hand(0), trigger, 0)?;
                }
                game.resolve_stack()?;
            }
            println!(
                "TRACE aura-{mode}-{step}|{}|{}|{}",
                state(game.player(One)),
                state(game.player(Two)),
                game.stack_size()
            );
        }
    }
    Ok(())
}
