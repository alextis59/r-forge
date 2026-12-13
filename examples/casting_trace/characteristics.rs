use super::{Catalog, Game, One, Player, Two, parse_card};
use forge_native::game::{
    Attack, CastFrom, Destination, Phase, SimulationKind, card_identity::PlayerZone,
};

fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let mut stats = p
        .battlefield
        .iter()
        .filter(|b| b.card.name.ends_with("goyf"))
        .map(|b| {
            let (p, t) = b.power_toughness().unwrap();
            format!("{}={p}/{t}", b.card.name)
        })
        .collect::<Vec<_>>();
    stats.sort_unstable();
    let zones = [&p.hand, &p.graveyard, &p.exile].map(|z| {
        let mut names = z.iter().map(|c| c.name).collect::<Vec<_>>();
        names.sort_unstable();
        names.join(",")
    });
    println!(
        "TRACE grave-stats-{mode}-{step}|{}|{}/{}|{}|{}|{}",
        stats.join(","),
        p.life,
        g.player(Two).life,
        g.stack_size(),
        p.library.len(),
        zones.join("|")
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing graveyard trace card")?);
    for mode in ["mill", "exile", "stifle", "blocked", "source-left"] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.graveyard.push(card("Forest")?);
        q.graveyard.push(card("Shock")?);
        for name in ["Plains", "Island", "Grizzly Bears"] {
            p.library.push(card(name)?);
        }
        for name in ["Barrowgoyf", "Tarmogoyf", "Lhurgoyf"] {
            p.put_in_play(card(name)?);
        }
        p.battlefield[0].summoning_sick = false;
        match mode {
            "blocked" => {
                q.put_in_play(card("Grizzly Bears")?);
            }
            "exile" => {
                q.put_in_play(card("Leyline of the Void")?);
            }
            "stifle" => {
                q.put_in_play(card("Island")?);
            }
            _ => {}
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        trace(mode, "initial", &g);
        trace(
            mode,
            "copy",
            &g.simulation_copy(SimulationKind::Standard, true),
        );
        g.advance()?;
        g.begin_attacks(&[0], |_| true)?;
        g.declare_blocks(&[Attack {
            attacker: 0,
            blockers: if mode == "blocked" {
                vec![0]
            } else {
                Vec::new()
            },
        }])?;
        g.advance_combat_damage()?;
        trace(mode, "damage", &g);
        if mode == "stifle" {
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing mill trigger")?
                .1;
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        } else if mode == "source-left" {
            let id = g.player(One).battlefield[0].id;
            g.move_from_battlefield(One, id, Destination::Hand)?;
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
    }
    let (mut p, mut q) = (Player::default(), Player::default());
    q.graveyard.push(card("Memnite")?);
    p.graveyard.push(card("Forest")?);
    p.hand.push(card("Tarmogoyf")?);
    p.put_in_play(card("Barrowgoyf")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let source = g.player(One).battlefield[0].id;
    g.move_from_battlefield(One, source, Destination::Hand)?;
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Shock")?);
    for (stage, board) in [
        ("live", &g),
        ("copy", &g.simulation_copy(SimulationKind::Standard, true)),
    ] {
        let mut hand = board
            .player(One)
            .hand
            .iter()
            .map(|c| {
                let (p, t) = board.zone_creature_stats(One, c).unwrap();
                format!("{}={p}/{t}", c.name)
            })
            .collect::<Vec<_>>();
        hand.sort_unstable();
        let left = board
            .left_battlefield_this_turn()
            .map(|(_, b)| {
                let (p, t) = b.power_toughness().unwrap();
                format!("{}={p}/{t}", b.card.name)
            })
            .collect::<Vec<_>>();
        println!(
            "TRACE grave-stats-zones-{stage}|{}|{}",
            hand.join(","),
            left.join(",")
        );
    }
    let mut p = Player::default();
    p.put_in_play(card("Glorious Anthem")?);
    p.put_in_play(card("Walking Ballista")?);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let anthem = g.player(One).battlefield[0].card.game_id.unwrap();
    g.detach_scenario_permanent(One, anthem).unwrap();
    let copy = g.simulation_copy(SimulationKind::Standard, true);
    println!(
        "TRACE grave-stats-state-check|{}/{}|{}/{}",
        g.player(One).battlefield.len(),
        g.player(One).graveyard.len(),
        copy.player(One).battlefield.len(),
        copy.player(One).graveyard.len()
    );
    let mut p = Player::default();
    for name in [
        "Glorious Anthem",
        "Levitation",
        "Glorious Anthem",
        "Walking Ballista",
    ] {
        p.put_in_play(card(name)?);
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let original_anthem = g.player(One).battlefield[0].card.game_id.unwrap();
    let levitation = g.player(One).battlefield[1].card.game_id.unwrap();
    let mut mapped = g.clone();
    mapped
        .move_scenario_permanent_to_hand(One, original_anthem)
        .unwrap();
    mapped.detach_scenario_permanent(One, levitation).unwrap();
    g.detach_scenario_permanent(One, original_anthem).unwrap();
    g.detach_scenario_permanent(One, levitation).unwrap();
    let mut copy = g.simulation_copy(SimulationKind::Standard, true);
    anthem_state("copy", &copy);
    anthem_state(
        "nested",
        &copy.simulation_copy(SimulationKind::Standard, true),
    );
    copy.add_card_to_zone(One, PlayerZone::Battlefield, card("Grizzly Bears")?);
    anthem_state("new-recipient", &copy);
    let remaining = copy
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Glorious Anthem")
        .unwrap()
        .id;
    copy.move_from_battlefield(One, remaining, Destination::Hand)?;
    anthem_state("lost-mapped-source", &copy);
    let ballista = copy
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Walking Ballista")
        .ok_or("lost recipient")?
        .id;
    copy.move_from_battlefield(One, ballista, Destination::Hand)?;
    let hand = copy
        .player(One)
        .hand
        .iter()
        .position(|c| c.name == "Walking Ballista")
        .unwrap();
    copy.put_from_hand_onto_battlefield(One, hand)?;
    anthem_state("new-visit", &copy);
    let mut g = mapped;
    anthem_state(
        "mapped-to-hand",
        &g.simulation_copy(SimulationKind::Standard, true),
    );
    g.check_state_effects();
    anthem_state("live-state-check", &g);
    Ok(())
}

fn anthem_state(stage: &str, g: &Game) {
    let p = g.player(One);
    let mut stats = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (p, t) = b.power_toughness()?;
            Some(format!("{}={p}/{t}/{}", b.card.name, b.keywords().flying))
        })
        .collect::<Vec<_>>();
    stats.sort_unstable();
    let mut grave = p.graveyard.iter().map(|c| c.name).collect::<Vec<_>>();
    grave.sort_unstable();
    println!(
        "TRACE copied-anthem-{stage}|{}|{}",
        stats.join(","),
        grave.join(",")
    );
}

pub(super) fn benchmark(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing graveyard benchmark card")?);
    let (mut p, mut q) = (Player::default(), Player::default());
    p.graveyard.push(card("Forest")?);
    q.graveyard.push(card("Memnite")?);
    p.library = vec![card("Forest")?; 30];
    q.library = vec![card("Swamp")?; 30];
    p.put_in_play(card("Barrowgoyf")?);
    p.put_in_play(card("Tarmogoyf")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let id = g.player(One).battlefield[1].card.game_id.unwrap();
    let orphan = g.detach_scenario_permanent(One, id).unwrap();
    g.remember_characteristic_effect(&orphan.card);
    for round in -1..7 {
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let copy = g.simulation_copy(SimulationKind::Standard, true);
            let board = &copy.player(One).battlefield;
            if board.len() != 1 || board[0].power_toughness() != Some((3, 4)) {
                return Err("incorrect copied graveyard characteristics".into());
            }
        }
        if round >= 0 {
            println!("BENCH {}", start.elapsed().as_nanos());
        }
    }
    Ok(())
}
