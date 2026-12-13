use super::*;
use forge_native::{duel::position_value, game::Target, mana::Color};

fn check_brawl_fortification(land_name: &str, stays_attached: bool) {
    use forge_native::game::{card_identity::PlayerZone, depths::PermanentRef};
    let mut p = player();
    p.put_in_play(installed_card(land_name));
    p.put_in_play(installed_card("Darksteel Garrison"));
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main1;
    let land = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    let fort = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[1].id,
    };
    game.attach_permanent(fort, land).unwrap();
    game.check_state_effects();

    let board = &game.player(One).battlefield;
    assert!(board[1].card.has_type("Fortification"));
    assert!(!board[1].card.has_type("Equipment"));
    assert_eq!(board[1].equipment_target(One), Some(land));
    assert!(game.is_fortified(land));
    assert!(!game.is_equipped(land));
    assert!(board[0].has_indestructible());

    game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Bludgeon Brawl"),
    );
    game.check_state_effects();
    let board = &game.player(One).battlefield;
    assert!(!board[1].card.has_type("Fortification"));
    assert!(board[1].card.has_type("Equipment"));
    assert!(!game.is_fortified(land));
    assert_eq!(game.is_equipped(land), stays_attached);
    assert_eq!(
        board[1].equipment_target(One),
        stays_attached.then_some(land)
    );
    assert_eq!(board[0].has_indestructible(), stays_attached);
}

#[test]
fn testBludgeonBrawlFortification() {
    check_brawl_fortification("Mountain", false);
}

#[test]
fn testBludgeonBrawlFortificationDryad() {
    check_brawl_fortification("Dryad Arbor", true);
}

#[test]
fn testBludgeonBrawlLatticeAura() {
    use forge_native::game::{card_identity::PlayerZone, depths::PermanentRef};
    let mut game = Game::with_starting_player([player(), player()], Two);
    game.phase = Phase::Main1;
    game.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Runeclaw Bear"),
    );
    game.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Lifelink"));
    let bear = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    assert_eq!(game.player(Two).battlefield[1].enchanted, Some(bear));

    game.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Mycosynth Lattice"),
    );
    let aura = &game.player(Two).battlefield[1];
    assert_eq!(aura.enchanted, Some(bear));
    assert!(!game.is_equipped(bear));
    assert!(aura.card.has_type("Artifact"));
    assert!(!aura.card.has_type("Equipment"));

    game.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Bludgeon Brawl"),
    );
    let aura = &game.player(Two).battlefield[1];
    assert_eq!(aura.enchanted, Some(bear));
    assert!(aura.card.has_type("Artifact"));
    assert!(aura.card.has_type("Equipment"));
    assert!(game.is_equipped(bear));
    assert_eq!(game.player(Two).battlefield[0].lifelink_instances(), 1);
    assert_eq!(
        game.player(Two).battlefield[0].power_toughness(),
        Some((3, 2))
    );
}

#[test]
fn testBludgeonBrawlLatticeCurse() {
    use forge_native::game::{card_identity::PlayerZone, depths::PermanentRef};
    let mut p = player();
    p.put_in_play(installed_card("Cruel Reality"));
    p.battlefield[0].enchanted_player = Some(One);
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main1;
    let curse = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    game.attach_player_aura(curse, One).unwrap();
    assert_eq!(game.player(One).battlefield[0].enchanted_player, Some(One));

    game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Mycosynth Lattice"),
    );
    let body = &game.player(One).battlefield[0];
    assert_eq!(body.enchanted_player, Some(One));
    assert!(body.card.has_type("Artifact"));

    game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Bludgeon Brawl"),
    );
    assert!(
        !game
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.id == curse.id || b.enchanted_player == Some(One))
    );
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Cruel Reality")
    );
}

#[test]
fn testVolrathsShapeshifter() {
    use forge_native::game::card_identity::PlayerZone;
    let mut game = Game::new([player(), player()]);
    game.phase = Phase::Main1;
    let id = game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Volrath's Shapeshifter"),
    );
    let shapeshifter = |g: &Game<'static>| {
        let body = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.game_id == Some(id))
            .unwrap();
        (
            body.card.name,
            body.power_toughness(),
            body.keywords(),
            body.card.graveyard_text_discard.as_deref().copied(),
        )
    };
    let original = shapeshifter(&game);
    assert_eq!(original.0, "Volrath's Shapeshifter");
    assert_eq!(original.1, Some((0, 1)));
    assert_eq!(original.3, Some(forge_native::mana::ManaCost::generic(2)));

    game.add_card_to_zone(One, PlayerZone::Graveyard, installed_card("Abattoir Ghoul"));
    game.check_state_effects();
    let copied = shapeshifter(&game);
    assert_eq!(copied.0, "Abattoir Ghoul");
    assert_eq!(copied.1, Some((3, 2)));
    assert!(copied.2.first_strike);
    assert_eq!(copied.3, original.3);

    game.add_card_to_zone(One, PlayerZone::Graveyard, installed_card("Plains"));
    game.check_state_effects();
    let restored = shapeshifter(&game);
    assert_eq!(restored, original);
    assert_eq!(restored.2, Default::default());
}
#[test]
fn testVoloJournal() {
    let mut p = player();
    for (name, count) in [("Island", 7), ("Mountain", 2), ("Forest", 2)] {
        for _ in 0..count {
            p.put_in_play(installed_card(name));
        }
    }
    p.hand.extend(
        [
            "Volo, Itinerant Scholar",
            "Cathartic Adept",
            "Cathartic Adept",
            "Drowner Initiate",
            "Atog",
            "Atog",
        ]
        .map(installed_card),
    );
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    game.check_state_effects();
    let mut simulation = game
        .simulate_play(true, |g| g.cast_main(0, Target::None))
        .unwrap();
    for _ in 0..5 {
        simulation.cast_main(0, Target::None).unwrap();
        simulation.resolve_with_responses().unwrap();
    }
    let journal = simulation
        .player(Two)
        .battlefield
        .iter()
        .find(|body| body.card.name == "Volo's Journal")
        .expect("Volo created a Journal");
    let mut types = journal.noted_creature_types().to_vec();
    types.sort_unstable();
    assert_eq!(types, ["Atog", "Human", "Merfolk", "Wizard"]);
    assert!(journal.has_hexproof());
}

#[test]
fn testTransform() {
    use forge_native::game::SimulationKind;
    let front = "Liliana, Heretical Healer";
    let back = "Liliana, Defiant Necromancer";
    let mut p = player();
    for name in ["Swamp", "Swamp", "Swamp", front] {
        p.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card(front));
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let liliana = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == front)
        .unwrap();
    assert!(liliana.card.has_type("Creature"));
    assert_eq!(liliana.power_toughness(), Some((2, 3)));

    let played = game
        .simulate_play(true, |g| g.cast_main(0, Target::None))
        .unwrap();
    let copied = played.simulation_copy(SimulationKind::Standard, true);
    for state in [&played, &copied] {
        let board = &state.player(Two).battlefield;
        assert!(board.iter().all(|body| body.card.name != front));
        let liliana = board.iter().find(|body| body.card.name == back).unwrap();
        assert!(liliana.is_planeswalker());
        assert_eq!(liliana.loyalty_counters, 3);
        assert_eq!(
            board
                .iter()
                .filter(|body| body.card.is_token && body.card.has_type("Zombie"))
                .count(),
            1
        );
    }
}

#[test]
fn testEpochrasite() {
    let mut p = player();
    for _ in 0..7 {
        p.put_in_play(installed_card("Swamp"));
    }
    p.graveyard.push(installed_card("Epochrasite"));
    p.hand.push(installed_card("Animate Dead"));
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main2;
    let target = Target::Graveyard {
        owner: One,
        first: game.player(One).graveyard[0].graveyard_id.unwrap(),
        second: None,
    };
    let sim = game
        .simulate_play(true, |g| g.cast_main(0, target))
        .unwrap();
    let epochrasite = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Epochrasite")
        .unwrap();
    assert_eq!(epochrasite.plus_one_counters, 3);
    assert_eq!(epochrasite.power_toughness(), Some((3, 4)));
    assert_eq!(game.player(One).graveyard[0].name, "Epochrasite");
}

#[test]
fn testCantBePrevented() {
    let mut p = player();
    for name in [
        "Polukranos, Unchained",
        "Phyrexian Hydra",
        "Leyline of Punishment",
        "Mountain",
        "Mountain",
    ] {
        p.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card("Pyroclasm"));
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main1;
    game.check_state_effects();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 6);
    let sim = game
        .after_one_play(|g| g.cast_main(0, Target::None))
        .unwrap();
    let polukranos = &sim.player(One).battlefield[0];
    let hydra = &sim.player(One).battlefield[1];
    assert_eq!(
        (
            polukranos.card.name,
            polukranos.plus_one_counters,
            polukranos.marked_damage()
        ),
        ("Polukranos, Unchained", 4, 2)
    );
    assert_eq!(
        (
            hydra.card.name,
            hydra.plus_one_counters,
            hydra.minus_one_counters,
            hydra.marked_damage()
        ),
        ("Phyrexian Hydra", 0, 0, 2)
    );
}

#[test]
fn testDamagePreventedTrigger() {
    use forge_native::game::loyalty::{self, Cost};
    let mut p = player();
    for name in ["Selfless Squire", "Mountain", "Ajani Steadfast"] {
        p.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card("Lightning Bolt"));
    p.battlefield[2].loyalty_counters = 8;
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let host = &game.player(One).battlefield[2];
    let play = loyalty::Play {
        source: host.id,
        ability: host
            .card
            .loyalty_abilities
            .iter()
            .position(|a| a.cost == Cost::Remove(7))
            .unwrap(),
        x: 0,
        targets: loyalty::Targets::None,
    };
    let mut sim = game
        .after_one_play(|g| g.activate_loyalty(One, play))
        .unwrap();
    sim.cast_main(0, Target::Player(One)).unwrap();
    sim.resolve_simulation_stack().unwrap();
    let squire = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Selfless Squire")
        .unwrap();
    assert_eq!(sim.player(One).life, 19);
    assert_eq!(squire.plus_one_counters, 2);
    assert_eq!(squire.power_toughness(), Some((3, 3)));
}

#[test]
fn testAlphaBrawl() {
    use forge_native::game::depths::PermanentRef;
    let mut defender = player();
    for name in [
        "Phantom Nishoba",
        "Stormwild Capridor",
        "Ajani's Pridemate",
        "Indestructibility",
        "Runeclaw Bear",
    ] {
        defender.put_in_play(installed_card(name));
    }
    let nishoba = defender.battlefield[0].id;
    defender.battlefield[3].enchanted = Some(PermanentRef {
        controller: One,
        id: defender.battlefield[2].id,
    });
    let mut attacker = player();
    for _ in 0..8 {
        attacker.put_in_play(installed_card("Mountain"));
    }
    attacker.hand.push(installed_card("Alpha Brawl"));
    let mut g = Game::with_starting_player([defender, attacker], Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    let sim = g
        .after_one_play(|g| {
            g.cast_main(
                0,
                Target::Creature {
                    controller: One,
                    id: nishoba,
                },
            )
        })
        .unwrap();
    let p = sim.player(One);
    assert!(!p.battlefield.iter().any(|b| b.card.name == "Runeclaw Bear"));
    for (name, damage, counters, stats) in [
        ("Phantom Nishoba", 0, 6, (6, 6)),
        ("Stormwild Capridor", 0, 7, (8, 10)),
        ("Ajani's Pridemate", 7, 1, (3, 3)),
    ] {
        let b = p.battlefield.iter().find(|b| b.card.name == name).unwrap();
        assert_eq!(
            (b.marked_damage(), b.plus_one_counters, b.power_toughness()),
            (damage, counters, Some(stats)),
            "{name}"
        );
    }
    assert_eq!(p.life, 34);
}

#[test]
fn testTypeOfPermanentChanging() {
    use forge_native::game::{
        SimulationKind,
        loyalty::{Cost, Play, Targets},
    };
    let mut p = player();
    p.put_in_play(installed_card("Sarkhan, the Dragonspeaker"));
    let sarkhan = &mut p.battlefield[0];
    sarkhan.loyalty_counters = 4;
    let source = sarkhan.id;
    let ability = sarkhan
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.cost == Cost::Add(1))
        .unwrap();
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let walker = &game.player(Two).battlefield[0];
    assert!(walker.is_planeswalker() && !walker.card.has_type("Creature"));
    let sim = game
        .after_one_play(|g| {
            g.activate_loyalty(
                Two,
                Play {
                    source,
                    ability,
                    x: 0,
                    targets: Targets::None,
                },
            )
        })
        .unwrap();
    for state in [&sim, &sim.simulation_copy(SimulationKind::Standard, true)] {
        let dragon = state
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Sarkhan, the Dragonspeaker")
            .unwrap();
        assert!(dragon.card.has_type("Creature") && !dragon.is_planeswalker());
    }
}

#[test]
fn testVituGhaziAndCytoshape() {
    let mut p = player();
    for land in ["Plains", "Island", "Forest"] {
        for _ in 0..7 {
            p.put_in_play(installed_card(land));
        }
    }
    p.put_in_play(installed_card("Wastes"));
    let id = p.battlefield.last().unwrap().id;
    p.put_in_play(installed_card("Raging Goblin"));
    p.hand = vec![
        installed_card("Awakening of Vitu-Ghazi"),
        installed_card("Cytoshape"),
    ];
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main1;
    let target = Target::Creature {
        controller: One,
        id,
    };
    let mut sim = game.after_one_play(|g| g.cast_main(0, target)).unwrap();
    sim.cast_main(0, target).unwrap();
    sim.resolve_simulation_stack().unwrap();
    let awakened = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.id == id)
        .unwrap();
    assert_eq!(awakened.card.name, "Vitu-Ghazi");
    assert_eq!(awakened.plus_one_counters, 9);
    assert!(awakened.has_haste() && awakened.card.has_type("Goblin"));
}

#[test]
fn testCloneTransform() {
    let mut p = player();
    p.put_in_play(installed_card("Elite Vanguard"));
    for land in ["Forest", "Forest", "Forest", "Forest", "Island"] {
        p.put_in_play(installed_card(land));
    }
    p.hand = vec![installed_card("Cytoshape"), installed_card("Moonmist")];
    let mut opponent = player();
    opponent.put_in_play(installed_card("Kruin Outlaw"));
    let mut game = Game::new([p, opponent]);
    game.phase = Phase::Main1;
    let outlaw = &game.player(Two).battlefield[0];
    let id = outlaw.card.game_id;
    let target = Target::Creature {
        controller: Two,
        id: outlaw.id,
    };
    let check = |sim: &Game, name, cloned, back| {
        let body = sim
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.game_id == id)
            .unwrap();
        assert_eq!((body.card.name, body.is_cloned()), (name, cloned));
        assert!(body.physical_card().is_transforming_card());
        assert!(body.physical_card().other_face().is_some() && body.can_transform());
        assert_eq!(body.physical_card().is_transformed(), back);
        for expected in ["Kruin Outlaw", "Elite Vanguard", "Terror of Kruin Pass"] {
            let count = [One, Two]
                .into_iter()
                .flat_map(|s| &sim.player(s).battlefield)
                .filter(|b| b.card.name == expected)
                .count();
            assert_eq!(
                count,
                usize::from(expected == name) + usize::from(expected == "Elite Vanguard")
            );
        }
    };
    check(&game, "Kruin Outlaw", false, false);
    let vanguard = &game.player(One).battlefield[0];
    assert!(!vanguard.physical_card().is_transforming_card() && !vanguard.can_transform());
    let mut sim = game.after_one_play(|g| g.cast_main(0, target)).unwrap();
    assert!(position_value(&sim, One) > 0);
    check(&sim, "Elite Vanguard", true, false);
    sim.cast_main(0, Target::None).unwrap();
    sim.resolve_simulation_stack().unwrap();
    assert!(position_value(&sim, One) > 0);
    check(&sim, "Elite Vanguard", true, true);
    sim.phase = Phase::End;
    sim.advance().unwrap();
    check(&sim, "Terror of Kruin Pass", false, true);
}

fn simulate_soul_summons(top: &str) -> (Game<'static>, u64) {
    let mut p = player();
    p.put_in_play(installed_card("Plains"));
    p.put_in_play(installed_card("Plains"));
    p.hand.push(installed_card("Soul Summons"));
    p.library.push(installed_card(top));
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main2;
    let copy = game
        .after_one_play(|g| g.cast_main(0, Target::None))
        .unwrap();
    let body = copy
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name.is_empty())
        .unwrap();
    assert!(body.card.face_down);
    let id = body.id;
    (copy, id)
}

#[test]
fn testManifest() {
    let (game, id) = simulate_soul_summons("Ornithopter");
    let body = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.id == id)
        .unwrap();
    assert_eq!(body.power_toughness().unwrap().0, 2);
    assert!(!body.card.keywords.flying);
    assert!(game.unmanifest_cost(Two, id).is_some());
    let turned = game.after_one_play(|g| g.unmanifest(Two, id)).unwrap();
    let ornithopter = turned
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Ornithopter")
        .unwrap();
    assert_eq!(ornithopter.power_toughness().unwrap().0, 0);
    assert!(ornithopter.card.keywords.flying);
    assert!(turned.unmanifest_cost(Two, id).is_none());
    let copy = turned.simulation_copy(forge_native::game::SimulationKind::Standard, true);
    assert!(copy.unmanifest_cost(Two, id).is_none());
}

fn check_no_unmanifest(top: &str) {
    let (game, id) = simulate_soul_summons(top);
    assert!(game.unmanifest_cost(Two, id).is_none());
    let copy = game.simulation_copy(forge_native::game::SimulationKind::Standard, true);
    assert!(
        copy.player(Two)
            .battlefield
            .iter()
            .any(|b| b.id == id && b.card.name.is_empty())
    );
    assert!(copy.unmanifest_cost(Two, id).is_none());
}
#[test]
fn testManifest2() {
    check_no_unmanifest("Plains");
}
#[test]
fn testManifest3() {
    check_no_unmanifest("Dryad Arbor");
}

#[test]
fn testChosenColors() {
    use forge_native::game::{
        SimulationKind, card_identity::PlayerZone::Battlefield, cast_restriction::EntryChoice,
    };
    let mut game = Game::with_starting_player([player(), player()], Two);
    game.phase = Phase::Main2;
    let bear = game.add_card_to_zone(Two, Battlefield, installed_card("Runeclaw Bear"));
    game.with_entry_choices(&[(Two, EntryChoice::Color(Color::Green))], |board| {
        Ok(board.add_card_to_zone(Two, Battlefield, installed_card("Hall of Triumph")))
    })
    .unwrap();
    let toughness = |board: &Game| {
        board
            .player(Two)
            .battlefield
            .iter()
            .find(|body| body.card.game_id == Some(bear))
            .unwrap()
            .power_toughness()
            .unwrap()
            .1
    };
    assert_eq!(toughness(&game), 3);
    let copy = game.simulation_copy(SimulationKind::Standard, true);
    assert_eq!(toughness(&copy), 3);
}

#[test]
fn testTypeLayerDependency() {
    use forge_native::game::card_identity::PlayerZone::Battlefield;
    let mut game = Game::new([player(), player()]);
    game.phase = Phase::Main2;
    let pool = game.add_card_to_zone(One, Battlefield, installed_card("Breeding Pool"));
    game.add_card_to_zone(One, Battlefield, installed_card("Life and Limb"));
    game.add_card_to_zone(One, Battlefield, installed_card("Blood Moon"));
    let land = game.card_by_id(pool).unwrap();
    assert!(land.has_type("Mountain"));
    assert!(!land.has_type("Creature"));

    game.add_card_to_zone(One, Battlefield, installed_card("Shroofus Sproutsire"));
    let land = game.card_by_id(pool).unwrap();
    assert!(land.has_type("Creature") && land.has_type("Mountain"));
}

#[test]
fn testEtbTriggers() {
    let mut ai = player();
    ai.put_in_play(installed_card("Black Knight"));
    for _ in 0..5 {
        ai.put_in_play(installed_card("Swamp"));
    }
    ai.hand.push(installed_card("Gray Merchant of Asphodel"));
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main2;
    let before = position_value(&g, Two);
    let simulation = g.after_one_play(|g| g.cast_main(0, Target::None)).unwrap();
    assert!(position_value(&simulation, Two) > before);
    assert_eq!(simulation.player(Two).life, 24);
    assert_eq!(simulation.player(One).life, 16);
}
#[test]
fn testFindingOwnCard() {
    use forge_native::game::card_identity::PlayerZone::{Battlefield, Hand};
    let mut game = Game::with_starting_player([player(), player()], Two);
    game.add_card_to_zone(One, Hand, installed_card("Skull Fracture"));
    game.add_card_to_zone(One, Hand, installed_card("Runeclaw Bear"));
    let own = game.add_card_to_zone(Two, Hand, installed_card("Skull Fracture"));
    game.add_card_to_zone(Two, Battlefield, installed_card("Swamp"));
    game.phase = Phase::Main2;
    let simulation = game
        .after_one_play(|g| {
            let i = g
                .player(Two)
                .hand
                .iter()
                .position(|c| c.game_id == Some(own))
                .ok_or("missing copied spell")?;
            g.cast_main(i, One)
        })
        .unwrap();
    assert_eq!(simulation.player(One).hand.len(), 1);
    assert!(simulation.player(Two).hand.is_empty());
    assert_eq!(simulation.player(Two).graveyard[0].game_id, Some(own));
    assert_eq!(game.player(One).hand.len(), 2);
    assert_eq!(game.player(Two).hand[0].game_id, Some(own));
}
#[test]
fn testTokenAbilities() {
    let mut ai = player();
    for _ in 0..3 {
        ai.put_in_play(installed_card("Forest"));
    }
    ai.hand.push(installed_card("Call the Scions"));
    let mut game = Game::new([player(), ai]);
    game.active = Two;
    game.phase = Phase::Main1;
    let mut sim = game.clone();
    sim.cast_main(0, Target::None).unwrap();
    sim.resolve_stack().unwrap();
    assert!(position_value(&sim, Two) > 0);
    let copy = sim.clone();
    for g in [&sim, &copy] {
        let scion = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Eldrazi Scion Token")
            .unwrap();
        assert_eq!(scion.power_toughness(), Some((1, 1)));
        assert!(scion.summoning_sick);
        assert_eq!(
            scion.card.mana_ability,
            Some(forge_native::mana::PermanentMana {
                spending: None,
                grant: None,
                tap_helper: None,
                effect: None,
                life: 0,
                required_artifacts: 0,
                counter_cost: None,
                colors: 1 << Color::Colorless as u8,
                adds_chosen_color: false,
                taps: false,
                sacrifice: forge_native::mana::SacrificeCost::Source,
                amount: 1
            })
        );
    }
    assert_eq!(game.player(Two).battlefield.len(), 3);
}

#[test]
fn testMarkedDamage() {
    let mut ai = player();
    ai.put_in_play(installed_card("Hill Giant"));
    ai.put_in_play(installed_card("Mountain"));
    ai.hand.push(installed_card("Shock"));
    let mut game = Game::new([player(), ai]);
    game.active = Two;
    game.phase = Phase::Main2;
    let giant = &game.player(Two).battlefield[0];
    assert_eq!(giant.power_toughness(), Some((3, 3)));
    assert_eq!(giant.marked_damage(), 0);
    let mut simulation = game.clone();
    simulation
        .cast_main(
            0,
            Target::Creature {
                controller: Two,
                id: giant.id,
            },
        )
        .unwrap();
    simulation.resolve_stack().unwrap();
    for g in [&simulation, &simulation.clone()] {
        let giant = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Hill Giant")
            .unwrap();
        assert_eq!(giant.marked_damage(), 2);
    }
}

#[test]
fn testBasicSpellFizzling() {
    let mut ai = player();
    ai.library.push(installed_card("Swamp"));
    ai.put_in_play(installed_card("Bear Cub"));
    for _ in 0..5 {
        ai.put_in_play(installed_card("Swamp"));
    }
    for _ in 0..2 {
        ai.put_in_play(installed_card("Island"));
    }
    ai.hand
        .extend([installed_card("Annihilate"), installed_card("Mage's Guile")]);
    let mut game = Game::new([ai, player()]);
    game.phase = Phase::Main2;
    let mut sim = game.clone();
    let bear = Target::Creature {
        controller: One,
        id: sim.player(One).battlefield[0].id,
    };
    sim.cast_main(0, bear).unwrap();
    assert_eq!(sim.stack_size(), 1);
    sim.cast_with_priority(One, forge_native::game::CastFrom::Hand(0), bear, 0)
        .unwrap();
    sim.resolve_stack().unwrap();
    assert!(sim.player(One).hand.is_empty());
    assert_eq!(sim.player(One).library.len(), 1);
    assert_eq!(sim.player(One).battlefield[0].card.name, "Bear Cub");
}

fn simulate_grumgully_entry(name: &'static str, swamps: usize) -> Game<'static> {
    let mut ai = player();
    ai.put_in_play(installed_card("Grumgully, the Generous"));
    ai.hand.push(installed_card(name));
    for land in std::iter::repeat_n("Forest", 7).chain(std::iter::repeat_n("Swamp", swamps)) {
        ai.put_in_play(installed_card(land));
    }
    let mut game = Game::new([ai, player()]);
    game.phase = Phase::Main2;
    let mut sim = game.clone();
    sim.cast_main(0, Target::None).unwrap();
    sim.resolve_stack().unwrap();
    sim
}

#[test]
fn testETBCounterMowu() {
    let name = "Mowu, Loyal Companion";
    let sim = simulate_grumgully_entry(name, 0);
    assert_eq!(
        sim.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .plus_one_counters,
        2
    );
}

#[test]
fn testETBCounterCorpsejack() {
    let name = "Corpsejack Menace";
    let sim = simulate_grumgully_entry(name, 7);
    assert_eq!(
        sim.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .plus_one_counters,
        1
    );
}

#[test]
fn testEnergy() {
    let mut ai = player();
    ai.put_in_play(installed_card("Island"));
    ai.hand.push(installed_card("Thriving Turtle"));
    let mut game = Game::new([player(), ai]);
    game.active = Two;
    game.phase = Phase::Main2;
    assert_eq!(game.player(Two).energy, 0);
    let mut sim = game.clone();
    sim.cast_main(0, Target::None).unwrap();
    sim.resolve_stack().unwrap();
    assert_eq!(sim.player(Two).energy, 2);
    let copy = sim.clone();
    assert_eq!(copy.player(Two).energy, 2);
    assert_eq!(game.player(Two).energy, 0);
}

#[test]
fn testETBCounterCorpsejackMentor() {
    let mut ai = player();
    ai.put_in_play(installed_card("Grumgully, the Generous"));
    let bodies = ["Corpsejack Menace", "Conclave Mentor"];
    for name in bodies {
        ai.graveyard.push(installed_card(name));
    }
    ai.hand.push(installed_card("Ever After"));
    for _ in 0..7 {
        ai.put_in_play(installed_card("Swamp"));
    }
    let mut game = Game::new([ai, player()]);
    game.phase = Phase::Main2;
    let gy = &game.player(One).graveyard;
    let targets = Target::Graveyard {
        owner: One,
        first: gy[0].graveyard_id.unwrap(),
        second: gy[1].graveyard_id,
    };
    let mut sim = game.clone();
    sim.cast_main(0, targets).unwrap();
    sim.resolve_stack().unwrap();
    for name in bodies {
        let body = sim
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap();
        assert_eq!(body.plus_one_counters, 1);
    }
}

#[test]
fn testEverAfterWithWaywardServant() {
    let mut ai = player();
    for _ in 0..8 {
        ai.put_in_play(installed_card("Swamp"));
    }
    ai.hand.push(installed_card("Ever After"));
    ai.graveyard.extend([
        installed_card("Wayward Servant"),
        installed_card("Raging Goblin"),
    ]);
    let mut game = Game::new([ai, player()]);
    game.phase = Phase::Main1;
    let graveyard = &game.player(One).graveyard;
    let targets = Target::Graveyard {
        owner: One,
        first: graveyard[0].graveyard_id.unwrap(),
        second: graveyard[1].graveyard_id,
    };
    let original = position_value(&game, One);
    let mut sim = game.clone();
    sim.cast_main(0, targets).unwrap();
    sim.resolve_stack().unwrap();
    assert!(position_value(&sim, One) > original);
    at(&mut sim, 1, Phase::Main2);
    assert_eq!(sim.player(One).life, 21);
    let goblin = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Raging Goblin")
        .unwrap();
    assert_eq!(goblin.card.colors & (4 | 8), 4 | 8);
    assert!(goblin.card.has_type("Zombie"));
}

fn simulate_stage(board: &[&str], target_name: &str) -> Game<'static> {
    use forge_native::game::depths::{Action, PermanentRef};
    let mut p = player();
    for n in board {
        p.put_in_play(installed_card(n));
    }
    let mut game = Game::new([player(), p]);
    game.active = Two;
    game.phase = Phase::Main2;
    let target = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == target_name)
        .unwrap();
    if target_name == "Dark Depths" {
        assert!(target.ice_counters > 0);
    } else {
        assert!(target.card.is_land());
    }
    let stage = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Thespian's Stage")
        .unwrap();
    assert_eq!(stage.card.copy_land_cost, Some(2));
    let from = PermanentRef {
        controller: Two,
        id: stage.id,
    };
    let to = PermanentRef {
        controller: Two,
        id: target.id,
    };
    let mut sim = game.clone();
    sim.activate_permanent_ability(from, Action::CopyLand(to))
        .unwrap();
    sim.resolve_stack().unwrap();
    sim
}
#[test]
fn testDarkDepthsCopy() {
    let g = simulate_stage(
        &["Swamp", "Swamp", "Dark Depths", "Thespian's Stage"],
        "Dark Depths",
    );
    let board = &g.player(Two).battlefield;
    assert!(
        !board
            .iter()
            .any(|b| matches!(b.card.name, "Dark Depths" | "Thespian's Stage"))
    );
    assert!(board.iter().any(|b| b.card.name == "Marit Lage"));
}
#[test]
fn testThespianStageSelfCopy() {
    let g = simulate_stage(&["Swamp", "Swamp", "Thespian's Stage"], "Thespian's Stage");
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Thespian's Stage")
            .unwrap()
            .card
            .is_land()
    );
}

#[test]
fn testGameCopyWiresPlayerEffectCards() {
    use forge_native::game::player_effect::PlayerEffect;
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    let p = Two;
    game.keyword_effect(p);
    game.set_city_blessing(p, true);
    game.become_monarch(p);
    let count = |g: &Game, name: &str| {
        [One, Two]
            .into_iter()
            .flat_map(|s| &g.player(s).command_zone)
            .filter(|c| c.name == name)
            .count()
    };
    for name in ["Keyword Effects", "City's Blessing", "The Monarch"] {
        assert_eq!(count(&game, name), 1);
    }
    let mut copy = game.clone();
    copy.keyword_effect(p);
    assert_eq!(count(&copy, "Keyword Effects"), 1);
    assert!(copy.player(p).has_effect(PlayerEffect::CityBlessing));
    assert_eq!(count(&copy, "City's Blessing"), 1);
    copy.remove_monarch_effect(p);
    assert_eq!(count(&copy, "The Monarch"), 0);
    assert_eq!(count(&game, "The Monarch"), 1);
}

#[test]
fn testGameCopyPreservesCardIds() {
    use forge_native::game::card_identity::PlayerZone::*;
    let mut game = Game::new([Player::default(), Player::default()]);
    let p = Two;
    let opp = One;
    game.phase = Phase::Main1;
    game.add_card_to_zone(p, Battlefield, installed_card("Plains"));
    game.add_card_to_zone(p, Battlefield, installed_card("Plains"));
    game.next_card_id();
    game.add_card_to_zone(p, Battlefield, installed_card("Runeclaw Bear"));
    game.next_card_id();
    game.next_card_id();
    let treasure = game.token_prototype("c_a_treasure_sac", "???", p).unwrap();
    game.add_card_to_zone(p, Battlefield, treasure);
    game.add_card_to_zone(opp, Hand, installed_card("Island"));
    game.next_card_id();
    game.add_card_to_zone(opp, Graveyard, installed_card("Shock"));
    game.next_card_id();
    game.add_card_to_zone(p, Library, installed_card("Forest"));
    let mut copy = game.clone();
    let mut ids = std::collections::HashSet::new();
    for card in game.cards_in_game() {
        let id = card.game_id.unwrap();
        let other = copy.card_by_id(id).unwrap();
        assert_eq!(other.name, card.name);
        assert_eq!(other.game_id, Some(id));
        assert!(ids.insert(id));
    }
    assert_eq!(ids.len(), 7);
    assert!(!ids.contains(&copy.next_card_id()));
}

#[test]
fn testCostLibraryMovement() {
    use forge_native::ability::mana::cost_moves_library;
    for (cost, moves) in [
        ("T Mill<1>", true),
        ("T Draw<1/You>", true),
        ("T ExileFromTop<1/Card>", true),
        ("T", false),
        ("T Sac<1/CARDNAME>", false),
        ("T Discard<1/Card>", false),
        ("T ExileFromGrave<1/CARDNAME>", false),
        ("T ExileFromHand<1/CARDNAME>", false),
    ] {
        assert_eq!(cost_moves_library(cost), moves, "{cost}");
    }
}

#[test]
fn testEffectLibraryMovement() {
    use forge_native::ability::mana::effect_moves_library;
    for api in [
        "Draw",
        "Mill",
        "Surveil",
        "Dig",
        "DigUntil",
        "Discover",
        "Learn",
        "Explore",
        "Seek",
        "Heist",
        "Connive",
        "Manifest",
        "ManifestDread",
        "Cloak",
    ] {
        assert!(effect_moves_library(api, ""), "{api}");
    }
    for api in [
        "Scry",
        "Shuffle",
        "Reveal",
        "PeekAndReveal",
        "RearrangeTopOfLibrary",
        "GainLife",
        "DealDamage",
    ] {
        assert!(!effect_moves_library(api, ""), "{api}");
    }
}
#[test]
fn testEffectLibraryMovementFollowsZoneParams() {
    use forge_native::ability::mana::effect_moves_library;
    for (api, params, moves) in [
        ("ChangeZone", "Origin$ Library | Destination$ Hand", true),
        (
            "ChangeZone",
            "Origin$ Graveyard | Destination$ Battlefield",
            false,
        ),
        ("Play", "ValidZone$ Library", true),
        ("Play", "", false),
        ("ChangeZone", "Origin$ All | Destination$ Exile", true),
        ("Manifest", "ChoiceZone$ Hand", false),
        ("Manifest", "", true),
    ] {
        assert_eq!(effect_moves_library(api, params), moves, "{api} {params}");
    }
}
fn check_mana_sources(names: &[&str], immediate: bool) {
    use forge_native::ability::mana::{activated_abilities, mana_abilities};
    for name in names {
        let script = card_database().get(name).unwrap();
        let activation = activated_abilities(script)
            .unwrap()
            .into_iter()
            .find(|a| a.adds_mana)
            .unwrap();
        assert_eq!(activation.is_mana_ability, immediate, "{name}");
        let available = mana_abilities(script).unwrap();
        if immediate {
            assert!(!available.is_empty(), "{name}");
        } else {
            assert!(!available.contains(&activation), "{name}");
        }
    }
}
#[test]
fn testLibraryMovementLosesManaAbility() {
    check_mana_sources(
        &[
            "Charmed Pendant",
            "Deranged Assistant",
            "Millikin",
            "Manakin and Millikin",
            "Chromatic Sphere",
            "Darkwater Egg",
            "Mossfire Egg",
            "Shadowblood Egg",
            "Skycloud Egg",
            "Sungrass Egg",
            "Rainbow Dash",
            "Selvala, Explorer Returned",
        ],
        false,
    );
}
#[test]
fn testManaAbilityKeptWithoutLibraryMovement() {
    check_mana_sources(
        &[
            "Astrolabe",
            "Barbed Sextant",
            "Brass Infiniscope",
            "Gilanra, Caller of Wirewood",
            "Shaun & Rebecca, Agents",
            "Metalworker",
            "Rosheen, Roaring Prophet",
            "Sacellum Godspeaker",
            "Forest",
        ],
        true,
    );
}

#[test]
fn testDeathsShadow() {
    let mut p = player();
    p.life = 1;
    p.put_in_play(installed_card("Platinum Angel"));
    p.put_in_play(installed_card("Death's Shadow"));
    let mut foe = player();
    foe.put_in_play(installed_card("Mountain"));
    foe.hand.push(installed_card("Shock"));
    let mut game = Game::new([p, foe]);
    game.phase = Phase::Main1;
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((12, 12))
    );
    game.cast_with_priority(
        Two,
        forge_native::game::CastFrom::Hand(0),
        Target::Player(One),
        0,
    )
    .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).life, -1);
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((13, 13))
    );
}

#[test]
fn testPlayerXCount() {
    let mut p = player();
    p.put_in_play(installed_card("Bloodghast"));
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main1;
    assert!(!game.player(One).battlefield[0].has_haste());
    game.set_life_total(Two, 5);
    assert!(game.player(One).battlefield[0].has_haste());
}

#[test]
fn testEnchantedAbilities() {
    use forge_native::game::{SimulationKind, depths::PermanentRef};
    let mut p = player();
    p.put_in_play(installed_card("Runeclaw Bear"));
    let id = p.battlefield[0].id;
    p.battlefield[0].summoning_sick = false;
    p.put_in_play(installed_card("Lifelink"));
    p.battlefield[1].enchanted = Some(PermanentRef {
        controller: Two,
        id,
    });
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    game.check_state_effects();
    assert_eq!(game.player(Two).battlefield[0].lifelink_instances(), 1);
    let copy = game.simulation_copy(SimulationKind::Standard, true);
    let bear = copy
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Runeclaw Bear")
        .unwrap();
    assert_eq!(bear.lifelink_instances(), 1);
}

#[test]
fn testEquippedAbilities() {
    let mut p = player();
    p.put_in_play(installed_card("Runeclaw Bear"));
    p.battlefield[0].summoning_sick = false;
    p.put_in_play(installed_card("Whispersilk Cloak"));
    p.battlefield[1].attached_to = Some(p.battlefield[0].id);
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    let id = game.player(Two).battlefield[0].card.game_id.unwrap();
    assert_eq!(game.player(Two).battlefield[0].shroud_instances(), 1);
    let copy = game.simulation_copy(forge_native::game::SimulationKind::Standard, true);
    let bear = copy
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(id))
        .unwrap();
    assert_eq!(bear.shroud_instances(), 1);
}

#[test]
fn testStaticEffectsMonstrous() {
    let mut p = player();
    p.put_in_play(installed_card("Fleecemane Lion"));
    let lion = &mut p.battlefield[0];
    lion.summoning_sick = false;
    lion.monstrous = true;
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    let check = |g: &Game| {
        let lion = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Fleecemane Lion")
            .unwrap();
        assert!(lion.monstrous);
        assert_eq!(lion.hexproof_instances(), 1);
        assert_eq!(lion.indestructible_instances(), 1);
    };
    check(&game);
    check(&game.simulation_copy(forge_native::game::SimulationKind::Standard, true));
}

#[test]
fn testGameCopyPreservesFaceDownExileState() {
    let mut p = player();
    p.put_in_play(installed_card("Island"));
    p.put_in_play(installed_card("Island"));
    p.hand.push(installed_card("Behold the Multiverse"));
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    let id = game.player(Two).hand[0].game_id.unwrap();
    game.defer_card(Two, 0).unwrap();
    let copy = game.simulation_copy(forge_native::game::SimulationKind::Standard, true);
    let foretold = copy.card_by_id(id).unwrap();
    assert!(foretold.face_down);
    assert!(foretold.is_foretold());
    assert_eq!(
        copy.visible_exile(Two, Two)
            .next()
            .unwrap()
            .unwrap()
            .game_id,
        Some(id)
    );
    assert!(copy.visible_exile(Two, One).next().unwrap().is_none());
}

#[test]
fn testSimulateUnmorph() {
    let mut p = player();
    p.put_in_play(installed_card("Ruthless Ripper").face_down_morph().unwrap());
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main2;
    let id = g.player(Two).battlefield[0].id;
    assert_eq!(g.player(One).life, 20);
    assert!(matches!(
        g.turn_up_rule(Two, id).unwrap().cost,
        forge_native::game::morph::TurnUpCost::RevealColor(4)
    ));
    let after = g.simulate_announced_turn_up(Two, id).unwrap();
    assert_eq!(after.player(One).life, 18);
    assert_eq!(g.player(One).life, 20);
    assert!(g.player(Two).battlefield[0].card.face_down);
}

fn simulate_kalitas_ignition(gisela: bool, palisade: bool) -> Game<'static> {
    use forge_native::game::depths::PermanentRef;
    let mut p = player();
    for _ in 0..5 {
        p.put_in_play(installed_card("Mountain"));
    }
    p.put_in_play(installed_card("Kalitas, Traitor of Ghet"));
    let kalitas = p.battlefield.last().unwrap().id;
    p.put_in_play(installed_card("Ajani's Pridemate"));
    let pride = p.battlefield.last().unwrap().id;
    if gisela {
        p.put_in_play(installed_card("Gisela, Blade of Goldnight"));
    } else {
        p.put_in_play(installed_card("Indestructibility"));
        p.battlefield.last_mut().unwrap().enchanted = Some(PermanentRef {
            controller: One,
            id: pride,
        });
    }
    p.hand.push(installed_card("Chandra's Ignition"));
    let mut q = player();
    q.put_in_play(installed_card("Brood Monitor"));
    if palisade {
        q.put_in_play(installed_card("Palisade Giant"));
    }
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main2;
    game.check_state_effects();
    game.simulate_play(true, |g| {
        g.cast_main(
            0,
            Target::Creature {
                controller: One,
                id: kalitas,
            },
        )
    })
    .unwrap()
}

fn check_ignition_result(sim: &Game, damage: u32, life: (i32, i32)) {
    let board = &sim.player(One).battlefield;
    let host = board
        .iter()
        .find(|b| b.card.name == "Kalitas, Traitor of Ghet")
        .unwrap();
    let mate = board
        .iter()
        .find(|b| b.card.name == "Ajani's Pridemate")
        .unwrap();
    assert_eq!((host.marked_damage(), mate.marked_damage()), (0, damage));
    assert_eq!(mate.plus_one_counters, 1);
    assert_eq!(mate.power_toughness(), Some((3, 3)));
    assert_eq!((sim.player(One).life, sim.player(Two).life), life);
}

#[test]
fn testLifelinkDamageSpell() {
    let sim = simulate_kalitas_ignition(false, false);
    assert!(
        sim.player(Two)
            .battlefield
            .iter()
            .all(|b| b.card.name != "Brood Monitor")
    );
    check_ignition_result(&sim, 3, (29, 17));
}

#[test]
fn testLifelinkDamageSpellMultiplier() {
    let sim = simulate_kalitas_ignition(true, false);
    assert!(
        sim.player(Two)
            .battlefield
            .iter()
            .all(|b| b.card.name != "Brood Monitor")
    );
    let gisela = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Gisela, Blade of Goldnight")
        .unwrap();
    assert_eq!(gisela.marked_damage(), 1);
    check_ignition_result(&sim, 1, (34, 14));
}

#[test]
fn testLifelinkDamageSpellRedirected() {
    let sim = simulate_kalitas_ignition(false, true);
    let enemy = &sim.player(Two).battlefield;
    assert!(enemy.iter().all(|b| b.card.name != "Palisade Giant"));
    let brood = enemy
        .iter()
        .find(|b| b.card.name == "Brood Monitor")
        .unwrap();
    assert_eq!(brood.marked_damage(), 0);
    check_ignition_result(&sim, 3, (32, 20));
}

#[test]
fn testKalitasNumberOfTokens() {
    let mut p = player();
    for name in [
        "Kalitas, Traitor of Ghet",
        "Anointed Procession",
        "Swamp",
        "Mountain",
        "Mountain",
        "Mountain",
        "Mountain",
    ] {
        p.put_in_play(installed_card(name));
    }
    p.hand
        .extend(["Fatal Push", "Electrify"].map(installed_card));
    let mut q = player();
    q.put_in_play(installed_card("Raging Goblin"));
    q.put_in_play(installed_card("Raging Goblin"));
    let targets = [0, 1].map(|i| Target::Creature {
        controller: Two,
        id: q.battlefield[i].id,
    });
    let mut sim = Game::new([p, q]);
    sim.phase = Phase::Main2;
    for (i, target) in targets.into_iter().enumerate() {
        sim = sim.simulate_play(true, |g| g.cast_main(0, target)).unwrap();
        assert!(position_value(&sim, One) > 0);
        assert_eq!(
            sim.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.game_name() == "Zombie Token")
                .count(),
            2 * (i + 1)
        );
    }
}

#[test]
fn testMassRemovalVsKalitas() {
    let mut p = player();
    p.put_in_play(installed_card("Kalitas, Traitor of Ghet"));
    for _ in 0..4 {
        p.put_in_play(installed_card("Plains"));
    }
    let mut q = player();
    for _ in 0..2 {
        q.put_in_play(installed_card("Aboroth"));
    }
    p.hand.push(installed_card("Wrath of God"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main2;
    let sim = game
        .simulate_play(true, |g| g.cast_main(0, Target::None))
        .unwrap();
    assert!(position_value(&sim, One) > 0);
    assert_eq!(
        sim.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.game_name() == "Zombie Token")
            .count(),
        2
    );
}

#[test]
fn testLifelinkDamageSpellMultipleDamage() {
    for stage in 0..3 {
        let mut p = player();
        for _ in 0..5 {
            p.put_in_play(installed_card("Mountain"));
        }
        for name in ["Soulfire Grand Master", "Ajani's Pridemate"] {
            p.put_in_play(installed_card(name));
        }
        p.hand.push(installed_card("Cone of Flame"));
        let mut q = player();
        for name in ["Runeclaw Bear", "Hill Giant"] {
            q.put_in_play(installed_card(name));
        }
        let targets = [q.battlefield[0].id, q.battlefield[1].id].map(|id| Target::Creature {
            controller: Two,
            id,
        });
        if stage >= 1 {
            q.put_in_play(installed_card("Everlasting Torment"));
        }
        if stage == 2 {
            q.put_in_play(installed_card("Melira, Sylvok Outcast"));
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.check_state_effects();
        let sim = g
            .simulate_play(true, |g| {
                g.cast_target_clauses(
                    One,
                    forge_native::game::CastFrom::Hand(0),
                    &[&[targets[0]], &[targets[1]], &[Two.into()]],
                )
            })
            .unwrap();
        let pride = sim
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Ajani's Pridemate")
            .unwrap();
        let gain = u16::from(stage == 0);
        assert_eq!(pride.plus_one_counters, gain);
        assert_eq!(pride.power_toughness(), Some((2 + gain, 2 + gain)));
        for (i, name) in ["Runeclaw Bear", "Hill Giant"].into_iter().enumerate() {
            let b = sim
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .unwrap();
            let damage = (i + 1) as u16;
            let minus = if stage == 1 { damage } else { 0 };
            assert_eq!(
                b.marked_damage(),
                if stage == 0 { u32::from(damage) } else { 0 }
            );
            assert_eq!((b.plus_one_counters, b.minus_one_counters), (0, minus));
            let printed = (i + 2) as u16;
            assert_eq!(
                b.power_toughness(),
                Some((printed - minus, printed - minus))
            );
        }
        assert_eq!(
            (sim.player(One).life, sim.player(Two).life),
            (if stage == 0 { 26 } else { 20 }, 17)
        );
    }
}

fn simulate_split_damage(
    host_name: &str,
    recipient: &str,
    spells: &[&str],
    mountains: usize,
) -> Game<'static> {
    use forge_native::game::depths::PermanentRef;
    let mut p = player();
    for _ in 0..mountains {
        p.put_in_play(installed_card("Mountain"));
    }
    for name in [
        "Soulfire Grand Master",
        "Ajani's Pridemate",
        host_name,
        recipient,
    ] {
        p.put_in_play(installed_card(name));
    }
    p.hand = spells.iter().map(|name| installed_card(name)).collect();
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let body = |name| {
        game.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
    };
    let host = body(host_name);
    let to = body(recipient);
    assert_eq!(host.marked_damage(), 0);
    if host_name == "Spirit en-Kor" {
        assert_eq!(host.power_toughness(), Some((2, 2)));
    }
    let pt = if recipient == "Air Elemental" { 4 } else { 2 };
    assert_eq!(
        (to.power_toughness(), to.marked_damage()),
        (Some((pt, pt)), 0)
    );
    let host = PermanentRef {
        controller: One,
        id: host.id,
    };
    let to = PermanentRef {
        controller: One,
        id: to.id,
    };
    let mut sim = game
        .simulate_play(true, |g| g.activate_damage_redirection(host, host, to))
        .unwrap();
    for _ in spells {
        sim = sim
            .simulate_play(true, |g| g.cast_main(0, host.target()))
            .unwrap();
    }
    let p = sim.player(One);
    assert_eq!(
        p.battlefield
            .iter()
            .find(|b| b.id == host.id)
            .unwrap()
            .marked_damage(),
        1
    );
    let pride = p
        .battlefield
        .iter()
        .find(|b| b.card.name == "Ajani's Pridemate")
        .unwrap();
    let count = spells.len() as u16;
    assert_eq!(pride.plus_one_counters, count);
    assert_eq!(pride.power_toughness(), Some((2 + count, 2 + count)));
    sim
}
#[test]
fn testEnKor() {
    let sim = simulate_split_damage("Spirit en-Kor", "Runeclaw Bear", &["Shock"], 1);
    let p = sim.player(One);
    assert_eq!(
        p.battlefield
            .iter()
            .find(|b| b.card.name == "Runeclaw Bear")
            .unwrap()
            .marked_damage(),
        1
    );
    assert_eq!(p.life, 22);
}
#[test]
fn testRazia() {
    let sim = simulate_split_damage(
        "Razia, Boros Archangel",
        "Runeclaw Bear",
        &["Alchemist's Greeting"],
        5,
    );
    let p = sim.player(One);
    assert!(p.battlefield.iter().all(|b| b.card.name != "Runeclaw Bear"));
    assert_eq!(p.life, 24);
}
#[test]
fn testRazia2() {
    let sim = simulate_split_damage(
        "Razia, Boros Archangel",
        "Air Elemental",
        &["Shock", "Shock"],
        3,
    );
    let p = sim.player(One);
    assert_eq!(
        p.battlefield
            .iter()
            .find(|b| b.card.name == "Air Elemental")
            .unwrap()
            .marked_damage(),
        3
    );
    assert_eq!(p.life, 24);
}

#[test]
fn testGlarecaster() {
    use forge_native::game::depths::PermanentRef;
    let mut p = player();
    p.put_in_play(installed_card("Glarecaster"));
    for _ in 0..7 {
        p.put_in_play(installed_card("Plains"));
        p.put_in_play(installed_card("Mountain"));
    }
    p.hand.push(installed_card("Inferno"));
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    let host = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let sim = g
        .simulate_play(true, |g| g.activate_damage_redirection(host, host, Two))
        .unwrap();
    assert!(position_value(&sim, One) > 0);
    let sim = sim
        .simulate_play(true, |g| g.cast_main(0, Target::None))
        .unwrap();
    let body = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Glarecaster")
        .unwrap();
    assert_eq!(body.marked_damage(), 0);
    assert_eq!((sim.player(One).life, sim.player(Two).life), (20, 2));
}

#[test]
fn testActivateAbilityTriggers() {
    let mut p = player();
    for _ in 0..3 {
        p.put_in_play(installed_card("Plains"));
    }
    p.put_in_play(installed_card("Herald of Anafenza"));
    p.battlefield[3].summoning_sick = false;
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main1;
    let before = g.player(Two).battlefield[3].id;
    let sim = g
        .simulate_play(true, |g| g.activate_outlast(Two, before))
        .unwrap();
    assert!(position_value(&sim, Two) > 0);
    let p = sim.player(Two);
    let herald = p
        .battlefield
        .iter()
        .find(|b| b.card.name == "Herald of Anafenza")
        .unwrap();
    assert!(herald.tapped);
    assert_eq!(herald.plus_one_counters, 1);
    assert_eq!(herald.power_toughness(), Some((2, 3)));
    let warrior = p
        .battlefield
        .iter()
        .find(|b| b.card.is_token && b.card.has_type("Warrior"))
        .unwrap();
    assert_eq!(warrior.card.game_name(), "Warrior Token");
    assert!(warrior.summoning_sick);
    assert_eq!(warrior.power_toughness(), Some((1, 1)));
}

#[test]
fn testStaticAbilities() {
    let mut p = player();
    for name in [
        "Sidewinder Sliver",
        "Herald of Anafenza",
        "Plains",
        "Plains",
        "Plains",
        "Spear of Heliod",
    ] {
        p.put_in_play(installed_card(name));
    }
    p.battlefield[0].summoning_sick = false;
    p.battlefield[1].summoning_sick = false;
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g.check_state_effects();
    let sliver = |game: &Game| {
        let body = game
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Sidewinder Sliver")
            .unwrap();
        (body.flanking_instances(), body.power_toughness())
    };
    assert_eq!(sliver(&g), (1, Some((2, 2))));
    let herald = &g.player(Two).battlefield[1];
    assert!(herald.card.outlast_cost.is_some());
    let sim = g
        .simulate_play(true, |copy| copy.activate_outlast(Two, herald.id))
        .unwrap();
    assert!(position_value(&sim, Two) > 0);
    assert_eq!(sliver(&sim), (1, Some((2, 2))));
    assert_eq!(sliver(&g), (1, Some((2, 2))));
}

#[test]
fn testStaticMultiPump() {
    let mut p = player();
    for _ in 0..2 {
        p.put_in_play(installed_card("Creakwood Liege"));
    }
    let mut g = Game::new([player(), p]);
    g.active = Two;
    g.phase = Phase::Main1;
    g.check_state_effects();
    for body in &g.player(Two).battlefield {
        assert_eq!(body.power_toughness(), Some((4, 4)));
    }
}

#[test]
fn testRiotEnchantment() {
    let mut p = player();
    for n in ["Rhythm of the Wild", "Mountain", "Forest"] {
        p.put_in_play(installed_card(n));
    }
    p.hand.push(installed_card("Zhur-Taa Goblin"));
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    let sim = g
        .simulate_play(true, |copy| copy.cast_main(0, Target::None))
        .unwrap();
    assert!(position_value(&sim, One) > 0);
    let b = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Zhur-Taa Goblin")
        .unwrap();
    assert_eq!(b.plus_one_counters + u16::from(b.has_haste()), 2);
}

#[test]
fn testDash() {
    use forge_native::game::{CastFrom, SpellMana};
    let mut p = player();
    p.put_in_play(installed_card("Mountain"));
    p.put_in_play(installed_card("Mountain"));
    p.hand.push(installed_card("Lightning Berserker"));
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    let source = CastFrom::Hand(0);
    assert!(
        game.spell_mana_options(Two, Two, source)
            .contains(&SpellMana::Dash)
    );
    let cast = game
        .simulate_play(true, |g| {
            g.cast_from_with_mana(Two, source, Target::None, 0, SpellMana::Dash)
        })
        .unwrap();
    assert!(position_value(&cast, Two) > 0);
    let berserker = |g: &Game| {
        let b = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Lightning Berserker")
            .unwrap();
        assert!(b.was_dashed());
        assert!(!b.summoning_sick || b.has_haste());
        (b.id, b.power_toughness().unwrap())
    };
    let (id, stats) = berserker(&cast);
    assert_eq!(stats, (1, 1));
    assert!(cast.can_pay_self_pump(Two, id));
    let pump = cast
        .simulate_play(true, |g| g.activate_self_pump(Two, id))
        .unwrap();
    assert_eq!(berserker(&pump).1, (2, 1));
}

#[test]
fn testHenzie() {
    use forge_native::game::{BlitzOrigin, CastFrom, SpellMana};
    let mut p = player();
    p.put_in_play(installed_card("Henzie \"Toolbox\" Torre"));
    p.library.push(installed_card("Wastes"));
    for _ in 0..5 {
        p.put_in_play(installed_card("Plains"));
    }
    p.hand.push(installed_card("Serra Angel"));
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let blitz = game.spell_mana_options(One, One, CastFrom::Hand(0))[1];
    assert_eq!(blitz, SpellMana::Blitz(BlitzOrigin::Granted));
    let mut sim = game
        .simulate_play(true, |g| {
            g.cast_hand_with_mana(One, 0, Target::None, 0, blitz)
        })
        .unwrap();
    let angel = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Serra Angel")
        .unwrap();
    assert_eq!(angel.blitz_instances(), 1);
    assert!(angel.has_haste());
    while sim.active == One {
        sim.advance().unwrap();
        sim.resolve_with_responses().unwrap();
    }
    assert_eq!(sim.player(One).hand.len(), 1);
    assert_eq!(sim.player(One).hand[0].name, "Wastes");
    assert!(
        sim.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Serra Angel")
    );
}

fn simulate_xathrid(spell: &str, lands: &[&str], phase: Phase) -> Game<'static> {
    let mut p = player();
    for name in ["Teysa Karlov", "Xathrid Necromancer"]
        .into_iter()
        .chain(lands.iter().copied())
    {
        p.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card(spell));
    let mut g = Game::new([p, player()]);
    g.phase = phase;
    let sim = g
        .simulate_play(true, |copy| copy.cast_main(0, Target::None))
        .unwrap();
    assert!(position_value(&sim, One) > 0);
    sim
}
#[test]
fn testTeysaKarlovXathridNecromancer() {
    let sim = simulate_xathrid("Wrath of God", &["Plains"; 4], Phase::Main2);
    assert_eq!(
        sim.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Zombie Token")
            .count(),
        4
    );
}
#[test]
fn testDoubleTeysaKarlovXathridNecromancer() {
    let sim = simulate_xathrid(
        "Teysa Karlov",
        &["Plains", "Plains", "Plains", "Swamp"],
        Phase::Main1,
    );
    assert_eq!(
        sim.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Zombie Token")
            .count(),
        3
    );
}

#[test]
fn testHushbringer() {
    use forge_native::game::card_identity::PlayerZone::Library;
    let mut p = player();
    for name in [
        "Naban, Dean of Iteration",
        "Hushbringer",
        "Ingenious Artillerist",
        "Forest",
        "Forest",
        "Island",
        "Island",
        "Island",
        "Mountain",
        "Mountain",
    ] {
        p.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card("Genesis Ultimatum"));
    let mut g = Game::new([p, player()]);
    for name in ["Spellbook", "Memnarch"] {
        g.add_card_to_zone(One, Library, installed_card(name));
    }
    g.phase = Phase::Main2;
    g.check_state_effects();
    let sim = g
        .simulate_play(true, |copy| copy.cast_main(0, Target::None))
        .unwrap();
    assert_eq!(sim.player(Two).life, 18);
}

fn simulate_gitrog(protect: Option<&str>, spell: &str) -> Game<'static> {
    use forge_native::game::depths::PermanentRef;
    let mut p = player();
    for name in ["Teysa Karlov", "The Gitrog Monster", "Dryad Arbor"] {
        p.put_in_play(installed_card(name));
    }
    if let Some(name) = protect {
        let id = p
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id;
        p.put_in_play(installed_card("Indestructibility"));
        p.battlefield.last_mut().unwrap().enchanted = Some(PermanentRef {
            controller: One,
            id,
        });
    }
    for _ in 0..4 {
        p.put_in_play(installed_card("Plains"));
        p.library.push(installed_card("Plains"));
    }
    p.hand.push(installed_card(spell));
    let mut g = Game::with_starting_player([p, player()], Two);
    g.active = One;
    g.phase = Phase::Main2;
    g.check_state_effects();
    let sim = g
        .simulate_play(true, |g| g.cast_main(0, Target::None))
        .unwrap();
    assert!(position_value(&sim, One) > 0);
    sim
}
#[test]
fn testTeysaKarlovGitrogMonster() {
    assert_eq!(
        simulate_gitrog(None, "Armageddon").player(One).hand.len(),
        2
    );
}
#[test]
fn testTeysaKarlovGitrogMonsterGitrogDies() {
    assert_eq!(
        simulate_gitrog(Some("Teysa Karlov"), "Wrath of God")
            .player(One)
            .hand
            .len(),
        0
    );
}
#[test]
fn testTeysaKarlovGitrogMonsterTeysaDies() {
    assert_eq!(
        simulate_gitrog(Some("The Gitrog Monster"), "Wrath of God")
            .player(One)
            .hand
            .len(),
        1
    );
}

#[test]
fn testPathtoExileActofTreason() {
    let mut p = player();
    let mut opp = player();
    opp.put_in_play(installed_card("Serra Angel"));
    p.hand
        .extend(["Act of Treason", "Path to Exile"].map(installed_card));
    for _ in 0..4 {
        p.put_in_play(installed_card("Plateau"));
    }
    p.library.push(installed_card("Forest"));
    opp.library.push(installed_card("Island"));
    let mut game = Game::new([p, opp]);
    game.phase = Phase::Main1;
    game.check_state_effects();
    let original = &game.player(Two).battlefield[0];
    let card_id = original.card.game_id;
    let sim = game
        .simulate_play(true, |g| {
            g.cast_main(
                0,
                Target::Creature {
                    controller: Two,
                    id: original.id,
                },
            )
        })
        .unwrap();
    let angel = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == card_id)
        .unwrap();
    let after = sim
        .simulate_play(true, |g| {
            g.cast_main(
                0,
                Target::Creature {
                    controller: One,
                    id: angel.id,
                },
            )
        })
        .unwrap();
    let lands = &after.player(One).battlefield;
    assert_eq!(lands.iter().filter(|b| b.card.name == "Forest").count(), 1);
    assert!(
        lands
            .iter()
            .find(|b| b.card.name == "Forest")
            .unwrap()
            .tapped
    );
    assert!(after.player(Two).battlefield.is_empty());
    assert_eq!(after.player(Two).exile[0].game_id, card_id);
}
#[test]
fn testControlLayerDependency() {
    use forge_native::game::{CastFrom, card_identity::PlayerZone};
    let mut p = player();
    let mut opp = player();
    p.put_in_play(installed_card("Bear Cub"));
    for _ in 0..6 {
        p.put_in_play(installed_card("Island"));
    }
    for _ in 0..5 {
        opp.put_in_play(installed_card("Island"));
    }
    opp.put_in_play(installed_card("Vedalken Orrery"));
    opp.hand.push(installed_card("Mind Control"));
    let mut game = Game::new([p, opp]);
    game.phase = Phase::Main2;
    let original = &game.player(One).battlefield[0];
    let bear = original.card.game_id;
    let mut sim = game
        .simulate_play(true, |g| {
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id: original.id,
                },
                0,
            )
        })
        .unwrap();
    sim.add_card_to_zone(One, PlayerZone::Hand, installed_card("Confiscate"));
    let aura = sim
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Mind Control")
        .unwrap()
        .id;
    let initial = sim.simulation_copy(forge_native::game::SimulationKind::Standard, true);
    assert!(
        initial
            .player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.game_id == bear)
    );
    let after = initial
        .simulate_play(true, |g| {
            g.cast_main(
                0,
                Target::Creature {
                    controller: Two,
                    id: aura,
                },
            )
        })
        .unwrap();
    assert!(
        after
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.card.game_id == bear)
    );
}

#[test]
fn testAmassTrigger() {
    let mut p = player();
    p.put_in_play(installed_card("Woodland Champion"));
    for _ in 0..5 {
        p.put_in_play(installed_card("Island"));
    }
    p.hand.push(installed_card("Eternal Skylord"));
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    let original = forge_native::state_evaluator::game_position(&g, One).strategic;
    let simulated = g
        .after_one_play(|sim| sim.cast_main(0, Target::None))
        .unwrap();
    assert!(forge_native::state_evaluator::game_position(&simulated, One).strategic > original);
    let board = &simulated.player(One).battlefield;
    let champion = board
        .iter()
        .find(|b| b.card.name == "Woodland Champion")
        .unwrap();
    assert_eq!(champion.plus_one_counters, 1);
    assert_eq!(
        board.iter().filter(|b| b.card.has_type("Creature")).count(),
        3
    );
}

#[test]
fn testCounterAddedAllTriggerRespectsCounterType() {
    let mut p = player();
    for name in ["Cloaked Cadet", "Swamp", "Forest"] {
        p.put_in_play(installed_card(name));
    }
    p.library
        .extend((0..2).map(|_| installed_card("Runeclaw Bear")));
    p.hand = ["Virulent Wound", "Battlegrowth"]
        .map(installed_card)
        .to_vec();
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    game.check_state_effects();
    let hand = game.player(Two).hand.len();
    let target = Target::Creature {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    let wound = game.after_one_play(|sim| sim.cast_main(0, target)).unwrap();
    assert_eq!(wound.player(Two).battlefield[0].minus_one_counters, 1);
    assert_eq!(wound.player(Two).hand.len(), hand - 1);
    let growth = game.after_one_play(|sim| sim.cast_main(1, target)).unwrap();
    assert_eq!(growth.player(Two).battlefield[0].plus_one_counters, 1);
    assert_eq!(growth.player(Two).hand.len(), hand);
}

#[test]
fn testFloatingMana() {
    use forge_native::game::card_identity::PlayerZone;
    let mut game = Game::with_starting_player([player(), player()], Two);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Swamp"));
    let ids = ["Dark Ritual", "Dark Confidant", "Deathrite Shaman"]
        .map(|name| game.add_card_to_zone(Two, PlayerZone::Hand, installed_card(name)));
    game.phase = Phase::Main2;
    game.check_state_effects();
    for (id, mana) in ids.into_iter().zip([3, 1, 0]) {
        game = game
            .after_one_play(|sim| {
                let index = sim
                    .player(Two)
                    .hand
                    .iter()
                    .position(|c| c.game_id == Some(id))
                    .ok_or("missing copied card")?;
                sim.cast_main(index, Target::None)
            })
            .unwrap();
        let pool = &game.player(Two).mana_pool;
        assert_eq!(pool.len(), mana);
        assert!(pool.iter().all(|&unit| unit == 1 << Color::Black as u8));
    }
}

#[test]
fn testNecroticOozeActivateOnce() {
    use forge_native::game::card_identity::PlayerZone;
    let mut game = Game::new([player(), player()]);
    game.phase = Phase::Main1;
    for _ in 0..7 {
        for land in ["Swamp", "Forest"] {
            game.add_card_to_zone(One, PlayerZone::Battlefield, installed_card(land));
        }
    }
    game.add_card_to_zone(
        One,
        PlayerZone::Graveyard,
        installed_card("Basking Rootwalla"),
    );
    game.add_card_to_zone(One, PlayerZone::Hand, installed_card("Necrotic Ooze"));
    let sim = game
        .after_one_play(|g| g.cast_main(0, Target::None))
        .unwrap();
    let ooze = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Necrotic Ooze")
        .unwrap();
    let ability = ooze.card.self_pump.unwrap();
    assert_eq!(ability.cost, "1 G".parse().unwrap());
    assert_eq!(ability.activation_limit, Some(1));
}

#[test]
fn testPlaneswalkerEmblems() {
    use forge_native::game::{
        SimulationKind,
        loyalty::{Effect, Play, Targets},
    };
    let mut p = player();
    p.put_in_play(installed_card("Runeclaw Bear"));
    p.put_in_play(installed_card("Gideon, Ally of Zendikar"));
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let walker = &game.player(Two).battlefield[1];
    let ability = walker
        .card
        .loyalty_abilities
        .iter()
        .position(|a| {
            a.description.starts_with("You get an emblem")
                && matches!(a.effect, Effect::Emblem { .. })
        })
        .unwrap();
    let play = Play {
        source: walker.id,
        ability,
        targets: Targets::None,
        x: 0,
    };
    assert!(game.can_activate_loyalty(Two, play));
    let mut sim = game.simulation_copy(SimulationKind::Standard, true);
    sim.activate_loyalty(Two, play).unwrap();
    sim.resolve_stack().unwrap();
    let power = |game: &Game| {
        game.player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Runeclaw Bear")
            .unwrap()
            .power_toughness()
            .unwrap()
            .0
    };
    assert_eq!(power(&sim), 3);
    let mut copy = sim.simulation_copy(SimulationKind::Standard, true);
    copy.check_state_effects();
    assert_eq!(power(&copy), 3);
    assert_eq!(power(&game), 2);
}

#[test]
fn testPlaneswalkerAbilities() {
    use forge_native::game::{
        SimulationKind,
        loyalty::{Cost, Effect, Play, Targets},
    };
    let mut p = player();
    p.put_in_play(installed_card("Sorin, Solemn Visitor"));
    p.battlefield[0].loyalty_counters = 5;
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let ability = |g: &Game| {
        let b = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Sorin, Solemn Visitor")
            .unwrap();
        let ability = b
            .card
            .loyalty_abilities
            .iter()
            .position(|a| {
                a.cost == Cost::Remove(2)
                    && matches!(a.effect, Effect::Tokens(_))
                    && a.description.starts_with("Create a 2/2 black Vampire")
            })
            .unwrap();
        Play {
            source: b.id,
            ability,
            targets: Targets::None,
            x: 0,
        }
    };
    let play = ability(&game);
    assert!(game.can_activate_loyalty(Two, play));
    let mut sim = game.simulation_copy(SimulationKind::Standard, true);
    sim.activate_loyalty(Two, play).unwrap();
    sim.resolve_stack().unwrap();
    assert!(
        sim.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.is_token && b.card.name == "Vampire Token")
    );
    let copy = sim.simulation_copy(SimulationKind::Standard, true);
    for state in [&sim, &copy] {
        let minus_two = ability(state);
        assert!(!state.can_activate_loyalty(Two, minus_two));
        assert_eq!(
            state.loyalty_activations_this_turn(Two, minus_two.source),
            1
        );
    }
}

#[test]
fn testDistributeCountersAbility() {
    let mut p = player();
    for name in ["Ornithopter", "Runeclaw Bear", "Ajani, Mentor of Heroes"] {
        p.put_in_play(installed_card(name));
    }
    p.battlefield[2].loyalty_counters = 4;
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let host = &game.player(Two).battlefield[2];
    let plus = host
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.description.starts_with("Distribute"))
        .unwrap();
    let plays = game.divided_loyalty_plays(Two, host.id, plus);
    assert_eq!(plays.len(), 2);
    for play in plays {
        let sim = game
            .after_one_play(|sim| sim.activate_loyalty(Two, play))
            .unwrap();
        let counters = |name| {
            sim.player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .unwrap()
                .plus_one_counters
        };
        assert_eq!(counters("Ornithopter") + counters("Runeclaw Bear"), 3);
    }
}

#[test]
fn testLKITransformableTokenCopy() {
    use forge_native::game::{
        CardFace,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    };
    let mut p = player();
    for name in [
        "Ratadrabik of Urborg",
        "Heliod, the Radiant Dawn",
        "Island",
        "Island",
        "Island",
        "Island",
        "Swamp",
        "Swamp",
        "Swamp",
    ] {
        p.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card("Murder"));
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main2;
    game.check_state_effects();
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[1].id,
    };
    let transform = Play {
        source,
        ability: 0,
        targets: Targets::default(),
    };
    let mut simulation = game
        .after_one_play(|g| g.activate_board_ability(transform))
        .unwrap();
    let transformed = simulation
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Heliod, the Warped Eclipse")
        .unwrap();
    assert_eq!(transformed.id, source.id);
    simulation.cast_main(0, source.target()).unwrap();
    simulation.resolve_simulation_stack().unwrap();
    let token = simulation
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Heliod, the Warped Eclipse")
        .unwrap();
    assert!(token.card.is_token && token.can_transform() && token.card.is_transformed());
    assert_eq!(token.card.displayed_face(), CardFace::Back);
    assert_eq!(token.power_toughness(), Some((2, 2)));
    assert!(token.card.has_type("Zombie") && !token.card.legendary);
    assert_eq!(
        game.player(One).battlefield[1].card.name,
        "Heliod, the Radiant Dawn"
    );
}

#[test]
fn testSparkDoubleAndGideon() {
    let mut p = player();
    for name in ["Plains", "Island"] {
        for _ in 0..7 {
            p.put_in_play(installed_card(name));
        }
    }
    p.hand.extend([
        installed_card("Gideon Blackblade"),
        installed_card("Spark Double"),
    ]);
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    let spark = g.player(One).hand[1].game_id.unwrap();
    let mut sim = g.after_one_play(|g| g.cast_main(0, Target::None)).unwrap();
    sim.cast_main(0, Target::None).unwrap();
    sim.resolve_simulation_stack().unwrap();
    let copy = sim
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(spark))
        .unwrap();
    assert_eq!(copy.plus_one_counters, 1);
    assert_eq!(copy.loyalty_counters, 5);
    assert!(copy.is_planeswalker() && !copy.card.legendary);
}
