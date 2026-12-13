use super::*;
use forge_native::game::{
    Destination, Phase, Seat,
    card_identity::PlayerZone,
    depths::PermanentRef,
    loyalty::{Play, Targets},
    player_effect::PlayerEffect,
};

fn state(mode: &str, step: &str, g: &Game) {
    let mut fields = Vec::new();
    for seat in [One, Two] {
        let p = g.player(seat);
        let mut board = Vec::new();
        for b in &p.battlefield {
            let c = &b.card;
            if matches!(c.name, "Plains" | "Island" | "Mountain") {
                continue;
            }
            let stats = b
                .power_toughness()
                .map_or_else(|| "-".into(), |(p, t)| format!("{p}/{t}"));
            board.push(format!(
                "{}={stats}/{}/{}/{}/{}/{}/{}/{}",
                c.name,
                b.loyalty_counters,
                b.marked_damage(),
                b.keywords().flying,
                b.indestructible_instances(),
                b.is_planeswalker(),
                c.has_type("Ally"),
                b.lifelink_instances()
            ));
        }
        board.sort();
        let mut command = p
            .command_zone
            .iter()
            .filter_map(|c| match c.player_effect {
                Some(PlayerEffect::Emblem { .. }) => Some(c.game_name().into_owned()),
                Some(PlayerEffect::PreventAllDamageTo(_)) => Some("shield".into()),
                _ => None,
            })
            .collect::<Vec<_>>();
        command.sort();
        fields.push(format!("{};{}", board.join(","), command.join(",")));
    }
    println!(
        "TRACE white-walker-{mode}-{step}|{}|{}",
        g.stack_size(),
        fields.join("|")
    );
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing planeswalker trace card")?);
    for mode in [
        "soldier",
        "knight",
        "pump-own",
        "pump-enemy",
        "pump-blink",
        "elspeth-emblem",
        "counter-emblem",
        "gideon-emblem",
        "two-emblems",
        "two-elspeth-emblems",
        "animate",
        "shock",
        "wither",
        "banefire",
        "blink-before",
        "blink-after",
    ] {
        let elspeth = matches!(
            mode,
            "soldier"
                | "pump-own"
                | "pump-enemy"
                | "pump-blink"
                | "elspeth-emblem"
                | "counter-emblem"
                | "two-elspeth-emblems"
        );
        let name = if elspeth {
            "Elspeth, Knight-Errant"
        } else {
            "Gideon, Ally of Zendikar"
        };
        let mut p = Player::default();
        p.library = vec![card("Plains")?; 6];
        for n in [
            "Plains",
            "Plains",
            "Plains",
            "Plains",
            "Forest",
            "Sol Ring",
            "Grizzly Bears",
        ] {
            p.put_in_play(card(n)?);
        }
        if matches!(
            mode,
            "elspeth-emblem" | "counter-emblem" | "two-elspeth-emblems"
        ) {
            p.put_in_play(card("Doubling Season")?);
        }
        p.hand.push(card(name)?);
        let mut q = Player::default();
        q.library.clone_from(&p.library);
        q.put_in_play(card("Hill Giant")?);
        q.put_in_play(card("Mountain")?);
        q.put_in_play(card("Island")?);
        if mode == "wither" {
            q.put_in_play(card("Everlasting Torment")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
        let host = |g: &Game, seat: Seat, name: &str| -> Result<PermanentRef, String> {
            g.player(seat)
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .map(|b| PermanentRef {
                    controller: seat,
                    id: b.id,
                })
                .ok_or_else(|| format!("missing {name}"))
        };
        let src = host(&g, One, name)?;
        let mut targets = Targets::None;
        let ability = match mode {
            "knight" => 1,
            "pump-own" | "pump-blink" | "pump-enemy" => {
                let (s, n) = if mode == "pump-own" {
                    (One, "Grizzly Bears")
                } else {
                    (Two, "Hill Giant")
                };
                targets = Targets::Permanent(host(&g, s, n)?);
                1
            }
            "elspeth-emblem"
            | "counter-emblem"
            | "two-elspeth-emblems"
            | "gideon-emblem"
            | "two-emblems" => 2,
            _ => 0,
        };
        let play = Play {
            source: src.id,
            ability,
            targets,
            x: 0,
        };
        state(mode, "entered", &g);
        g.activate_loyalty(One, play)?;
        state(mode, "paid", &g);
        if mode == "counter-emblem" {
            let top = g
                .abilities_on_stack()
                .next_back()
                .ok_or("missing emblem ability")?
                .id;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)?;
        }
        if matches!(mode, "blink-before" | "pump-blink") {
            let (r, n) = if mode == "blink-before" {
                (src, name)
            } else {
                (host(&g, Two, "Hill Giant")?, "Hill Giant")
            };
            g.move_from_battlefield(r.controller, r.id, Destination::Hand)?;
            let index = g
                .player(r.controller)
                .hand
                .iter()
                .position(|c| c.name == n)
                .ok_or("missing returned card")?;
            g.put_from_hand_onto_battlefield(r.controller, index)?;
            g.check_state_effects();
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
        if matches!(mode, "shock" | "wither" | "banefire") {
            if mode == "banefire" {
                for _ in 0..6 {
                    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain")?);
                }
                g.add_card_to_zone(One, PlayerZone::Hand, card("Banefire")?);
                g.cast_with_priority(One, CastFrom::Hand(0), src.target(), 5)?;
            } else {
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Shock")?);
                g.cast_with_priority(Two, CastFrom::Hand(0), src.target(), 0)?;
            }
            g.resolve_stack()?;
        }
        if mode == "blink-after" {
            g.move_from_battlefield(One, src.id, Destination::Hand)?;
        }
        if mode.contains("emblem") {
            if matches!(mode, "two-emblems" | "two-elspeth-emblems") {
                for _ in 0..4 {
                    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains")?);
                }
                g.add_card_to_zone(One, PlayerZone::Hand, card(name)?);
                g.cast_main(0, Target::None)?;
                g.resolve_stack()?;
                g.activate_loyalty(
                    One,
                    Play {
                        source: host(&g, One, name)?.id,
                        ..play
                    },
                )?;
                g.resolve_stack()?;
            }
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Hill Giant")?);
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Chandra Nalaar")?);
        }
        state(mode, "later", &g);
        g.phase = Phase::End;
        while g.active == One {
            g.advance()?;
            g.resolve_stack()?;
        }
        state(mode, "cleaned", &g);
    }
    visitor(cat)?;
    pacifism(cat)
}

fn visitor(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing Sorin trace card")?);
    let name = "Sorin, Solemn Visitor";
    for mode in [
        "visitor-plus",
        "visitor-counter-plus",
        "visitor-vampire",
        "visitor-upkeep",
        "visitor-counter-upkeep",
        "visitor-empty",
        "visitor-twice",
    ] {
        let emblem = matches!(
            mode,
            "visitor-upkeep" | "visitor-counter-upkeep" | "visitor-empty" | "visitor-twice"
        );
        let mut p = Player::default();
        for n in [
            "Plains",
            "Plains",
            "Swamp",
            "Swamp",
            "Grizzly Bears",
            "Vampire Nighthawk",
        ] {
            p.put_in_play(card(n)?);
        }
        p.hand.push(card(name)?);
        if emblem {
            p.put_in_play(card("Doubling Season")?);
        }
        p.library = vec![card("Plains")?; 8];
        let mut q = Player::default();
        q.library.clone_from(&p.library);
        q.put_in_play(card("Island")?);
        if mode != "visitor-empty" {
            q.put_in_play(card("Hill Giant")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
        let source = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id;
        g.activate_loyalty(
            One,
            Play {
                source,
                ability: if emblem {
                    2
                } else if mode == "visitor-vampire" {
                    1
                } else {
                    0
                },
                targets: Targets::None,
                x: 0,
            },
        )?;
        state(mode, "paid", &g);
        let counter = |g: &mut Game<'_>| -> Result<(), String> {
            let id = g
                .abilities_on_stack()
                .next_back()
                .ok_or("missing ability to counter")?
                .id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
            Ok(())
        };
        if mode == "visitor-counter-plus" {
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            counter(&mut g)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
        g.move_from_battlefield(One, source, Destination::Hand)?;
        g.add_card_to_zone(One, PlayerZone::Battlefield, card("Runeclaw Bear")?);
        if mode == "visitor-twice" {
            g.put_from_hand_onto_battlefield(One, 0)?;
            let id = g.player(One).battlefield.last().unwrap().id;
            g.activate_loyalty(
                One,
                Play {
                    source: id,
                    ability: 2,
                    targets: Targets::None,
                    x: 0,
                },
            )?;
            g.resolve_stack()?;
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Grizzly Bears")?);
        }
        state(mode, "later", &g);
        for (next, label) in [(Two, "opp"), (One, "own"), (Two, "again")] {
            g.phase = Phase::End;
            while g.active != next {
                g.advance()?;
            }
            state(mode, label, &g);
            if label == "opp" && mode == "visitor-counter-upkeep" {
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                counter(&mut g)?;
            }
            g.resolve_stack()?;
            state(mode, &format!("{label}-resolved"), &g);
        }
    }
    Ok(())
}

fn pacifism(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::Attack;
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing aura trace card")?);
    let mut p = Player::default();
    for n in ["Plains", "Plains", "Grizzly Bears"] {
        p.put_in_play(card(n)?);
    }
    let mut q = Player::default();
    q.put_in_play(card("Hill Giant")?);
    p.battlefield[2].summoning_sick = false;
    q.battlefield[0].summoning_sick = false;
    p.hand.push(card("Pacifism")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let check = |g: &Game, step: &str| -> Result<(), String> {
        let mut attacks = g.clone();
        attacks.active = Two;
        attacks.phase = Phase::Combat;
        let attack = attacks.declare_attackers(&[0], |_| false).is_ok();
        let mut blocks = g.clone();
        blocks.active = One;
        blocks.phase = Phase::Combat;
        blocks.declare_attackers(&[2], |_| false)?;
        let block = blocks
            .declare_blocks(&[Attack {
                attacker: 2,
                blockers: vec![0],
            }])
            .is_ok();
        println!("TRACE white-pacifism-{step}|{attack}/{block}");
        Ok(())
    };
    check(&g, "before")?;
    let giant = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    g.cast_main(0, giant.target())?;
    g.resolve_stack()?;
    check(&g, "attached")?;
    g.move_from_battlefield(
        One,
        g.player(One).battlefield.last().unwrap().id,
        Destination::Hand,
    )?;
    check(&g, "removed")
}
