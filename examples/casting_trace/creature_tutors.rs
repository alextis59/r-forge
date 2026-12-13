use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card, simulation_plan},
    game::{
        Game, Phase, Player,
        Seat::{One, Two},
        card_identity::PlayerZone,
    },
};

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let load = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for tutor in ["Green Sun's Zenith", "Chord of Calling", "Nature's Rhythm"] {
        for mode in ["original", "colors", "empty", "zero", "convoke"] {
            let mut g = Game::new([Player::default(), Player::default()]);
            g.phase = Phase::Main2;
            for name in ["Forest"; 3] {
                g.add_card_to_zone(One, PlayerZone::Battlefield, load(name)?);
            }
            let extras: &[&str] = if mode == "convoke" {
                &["Grizzly Bears"; 2]
            } else {
                &[
                    "Mountain", "Mountain", "Mountain", "Plains", "Plains", "Plains",
                ]
            };
            for name in extras {
                g.add_card_to_zone(One, PlayerZone::Battlefield, load(name)?);
            }
            let library: &[&str] = match mode {
                "original" => &[
                    "Birds of Paradise",
                    "Grizzly Bears",
                    "Endurance",
                    "Apex Devastator",
                    "Emrakul, the Aeons Torn",
                ],
                "colors" => &["Grizzly Bears", "Hill Giant", "Serra Angel"],
                "empty" => &["Plains", "Island"],
                "zero" => &["Dryad Arbor", "Island"],
                _ => &["Grizzly Bears", "Apex Devastator"],
            };
            for name in library {
                g.add_card_to_zone(One, PlayerZone::Library, load(name)?);
            }
            g.add_card_to_zone(Two, PlayerZone::Graveyard, load("Lightning Bolt")?);
            g.add_card_to_zone(Two, PlayerZone::Library, load("Mountain")?);
            let id = g.add_card_to_zone(One, PlayerZone::Hand, load(tutor)?);
            g.check_state_effects();
            for own_turn in [true, false] {
                for (phase, label) in [
                    (Phase::Main1, "MAIN1"),
                    (Phase::Main2, "MAIN2"),
                    (Phase::End, "END_OF_TURN"),
                ] {
                    let mut probe = g.clone();
                    probe.active = if own_turn { One } else { Two };
                    probe.phase = phase;
                    let decision = choose_priority_play(&mut probe, One, AiPolicy::default());
                    let (name, x) = match decision {
                        None => ("pass", -1),
                        Some(PriorityPlay::Cast(source, target)) => (
                            source
                                .card_in(&probe, One)
                                .ok_or("missing tutor candidate")?
                                .name,
                            i32::from(probe.ai_x_for(One, source, target)),
                        ),
                        Some(play) => return Err(format!("unexpected priority play {play:?}")),
                    };
                    println!("TRACE tutor-priority-{tutor}-{mode}-{own_turn}-{label}|{name}|{x}");
                }
            }
            let plan = simulation_plan(&g, One);
            let mut x = -1;
            if let Some(first) = plan.decisions.first() {
                let PriorityPlay::Cast(source, target) = first.action else {
                    return Err(format!("unexpected tutor play {:?}", first.action));
                };
                g.try_ai_cast(source, |_| target)?;
                x = i32::from(g.stack_cards().next().ok_or("missing tutor spell")?.x_paid);
                g.resolve_top()?;
            }
            let pending = g.stack_size();
            g.resolve_stack()?;
            let p = g.player(One);
            let zone = [PlayerZone::Hand, PlayerZone::Library, PlayerZone::Graveyard]
                .into_iter()
                .find(|&z| p.card_ids_in_zone(z).contains(&id))
                .ok_or("missing resolved tutor")?;
            let mut creatures: Vec<_> = p
                .battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some())
                .map(|b| b.card.name)
                .collect();
            creatures.sort();
            println!(
                "TRACE tutor-{tutor}-{mode}|{x}|{}|{zone:?}|{}|{}|{pending}|{}",
                creatures.join(","),
                p.library.len(),
                p.battlefield.iter().filter(|b| b.tapped).count(),
                g.player(Two).graveyard.len()
            );
        }
    }
    Ok(())
}

pub(super) fn mixed_hands(db: &Catalog) -> Result<std::time::Duration, String> {
    use forge_native::game::{SpellMana, Target};
    let card = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    let hands = include_str!("../../fixtures/creature-spell-hands.tsv");
    let mut elapsed = std::time::Duration::ZERO;
    for (hand, line) in hands.lines().enumerate() {
        let (land, spells) = line.split_once('\t').ok_or("missing hand")?;
        for lands in [0, 3, 5, 9] {
            for (phase, label) in [(Phase::Main1, "MAIN1"), (Phase::Main2, "MAIN2")] {
                let mut opponent = Player::default();
                opponent.put_in_play(card("Grizzly Bears")?);
                opponent.battlefield[0].summoning_sick = false;
                let mut game = Game::new([Player::default(), opponent]);
                game.phase = phase;
                for _ in 0..lands {
                    game.add_card_to_zone(One, PlayerZone::Battlefield, card(land)?);
                }
                for name in [
                    "Birds of Paradise",
                    "Grizzly Bears",
                    "Endurance",
                    "Rumbling Baloth",
                    "Apex Devastator",
                    "Emrakul, the Aeons Torn",
                ] {
                    game.add_card_to_zone(One, PlayerZone::Library, card(name)?);
                }
                for name in spells.split('\t') {
                    game.add_card_to_zone(One, PlayerZone::Hand, card(name)?);
                }
                game.add_card_to_zone(Two, PlayerZone::Graveyard, card("Lightning Bolt")?);
                game.add_card_to_zone(Two, PlayerZone::Library, card("Mountain")?);
                game.check_state_effects();
                let start = std::time::Instant::now();
                let (name, x, evoked) =
                    match choose_priority_play(&mut game, One, AiPolicy::default()) {
                        None => ("pass", 0, false),
                        Some(PriorityPlay::Cast(source, target)) => {
                            let name = source.card_in(&game, One).ok_or("missing spell")?.name;
                            game.try_ai_cast(source, |_| target)?;
                            let cast = game
                                .stack_cards()
                                .next()
                                .ok_or("cast was missing from stack")?;
                            (name, cast.x_paid, false)
                        }
                        Some(PriorityPlay::Evoke { source, exile }) => {
                            let name = source
                                .card_in(&game, One)
                                .ok_or("missing evoke spell")?
                                .name;
                            game.cast_from_with_mana(
                                One,
                                source,
                                Target::None,
                                0,
                                SpellMana::Evoke(exile),
                            )?;
                            (name, 0, true)
                        }
                        Some(other) => {
                            return Err(format!("unexpected mixed hand choice {other:?}"));
                        }
                    };
                elapsed += start.elapsed();
                let p = game.player(One);
                let mut exiled: Vec<_> = p.exile.iter().map(|c| c.name).collect();
                exiled.sort();
                let tapped = p.battlefield.iter().filter(|b| b.tapped).count();
                println!(
                    "TRACE tutor-hand-{hand}-{lands}-{label}|{name}|{x}|{evoked}|{}|{tapped}",
                    exiled.join(",")
                );
            }
        }
    }
    Ok(elapsed)
}

pub(super) fn destruction(db: &Catalog) -> Result<(), String> {
    use forge_native::game::{CastFrom, Destination, Target};
    let card = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in [
        "ordinary",
        "bounce-target",
        "bounce-source",
        "stifle",
        "regenerate",
        "no-regeneration",
        "friendly",
        "immune",
    ] {
        let mut g = Game::new([Player::default(), Player::default()]);
        g.phase = Phase::Main2;
        for seat in [One, Two] {
            for _ in 0..4 {
                g.add_card_to_zone(seat, PlayerZone::Library, card("Mountain")?);
            }
        }
        for _ in 0..5 {
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Swamp")?);
        }
        for name in [
            "Island",
            "Forest",
            "Black Knight",
            "Juggernaut",
            "White Knight",
        ] {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card(name)?);
        }
        let destroyer = if mode == "no-regeneration" {
            "Nekrataal"
        } else {
            "Shriekmaw"
        };
        let name = if matches!(mode, "regenerate" | "no-regeneration") {
            "River Boa"
        } else {
            "Grizzly Bears"
        };
        let owner = if mode == "friendly" { One } else { Two };
        let victim = if mode != "immune" {
            g.add_card_to_zone(owner, PlayerZone::Battlefield, card(name)?);
            g.player(owner).battlefield.last().map(|b| b.id)
        } else {
            None
        };
        g.add_card_to_zone(One, PlayerZone::Hand, card(destroyer)?);
        g.cast_main(0, Target::None)?;
        g.resolve_top()?;
        let pending = g.stack_size();
        let target = g
            .triggered_zone_change_targets()
            .and_then(|v| v.into_iter().next())
            .and_then(|r| {
                g.player(r.controller)
                    .battlefield
                    .iter()
                    .find(|b| b.id == r.id)
            })
            .map_or("-", |b| b.card.name);
        match mode {
            "bounce-target" => g.move_from_battlefield(
                owner,
                victim.ok_or("missing creature")?,
                Destination::Hand,
            )?,
            "bounce-source" => g.move_from_battlefield(
                One,
                g.player(One)
                    .battlefield
                    .last()
                    .ok_or("missing Shriekmaw")?
                    .id,
                Destination::Hand,
            )?,
            "stifle" => {
                let top = g
                    .abilities_on_stack()
                    .last()
                    .ok_or("missing destroy ability")?
                    .id;
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)?;
            }
            "regenerate" | "no-regeneration" => {
                g.activate_regeneration(Two, victim.ok_or("missing River Boa")?)?
            }
            _ => {}
        }
        g.resolve_stack()?;
        let p = g.player(owner);
        let surviving = p.battlefield.iter().find(|b| b.card.name == name);
        let zone = if victim.is_none() {
            "-"
        } else if surviving.is_some() {
            "Battlefield"
        } else if p.graveyard.iter().any(|c| c.name == name) {
            "Graveyard"
        } else if p.hand.iter().any(|c| c.name == name) {
            "Hand"
        } else {
            return Err(format!("lost {name}"));
        };
        let mut graveyard: Vec<_> = g.player(Two).graveyard.iter().map(|c| c.name).collect();
        graveyard.sort();
        println!(
            "TRACE shriekmaw-{mode}|{pending}|{target}|{zone}|{}|{}|{}",
            surviving.is_some_and(|b| b.tapped),
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == destroyer),
            graveyard.join(",")
        );
    }
    Ok(())
}
