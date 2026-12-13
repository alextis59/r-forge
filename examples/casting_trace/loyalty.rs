use super::*;
use forge_native::game::{
    Phase,
    card_identity::PlayerZone,
    depths::PermanentRef,
    loyalty::{Play, Targets},
};

fn snapshot(mode: &str, step: &str, g: &Game) {
    let mut rows = Vec::new();
    for seat in [One, Two] {
        let p = g.player(seat);
        let mut permanents = Vec::new();
        for b in &p.battlefield {
            if b.is_planeswalker() {
                permanents.push(format!("{}={}", b.card.name, b.loyalty_counters));
            } else if let Some((a, t)) = b.power_toughness() {
                permanents.push(format!(
                    "{}={a}/{t}/{}/{}",
                    b.card.name,
                    b.marked_damage(),
                    b.keywords().trample
                ));
            } else if seat == Two && b.card.name == "Island" {
                permanents.push(format!("Island={}", b.tapped));
            }
        }
        permanents.sort();
        rows.push(format!(
            "{}/{}/{}",
            p.life,
            p.hand.len(),
            permanents.join(",")
        ));
    }
    println!(
        "TRACE loyalty-{mode}-{step}|{}|{}",
        g.stack_size(),
        rows.join("|")
    );
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    torch(cat)?;
    silver(cat)?;
    proliferate(cat)?;
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing loyalty card")?);
    for mode in [
        "untap",
        "partial",
        "beast",
        "overrun",
        "plus",
        "x",
        "last",
        "ultimate",
        "walker",
        "stifle",
        "wheel",
        "sweep",
        "tokens",
        "keep-tokens",
    ] {
        let name = match mode {
            "untap" | "partial" | "beast" | "overrun" => "Garruk Wildspeaker",
            "wheel" | "sweep" | "tokens" | "keep-tokens" => "Chandra, Flamecaller",
            _ => "Chandra Nalaar",
        };
        let mut p = Player::default();
        for i in 0..8 {
            p.put_in_play(card(if i < 4 { "Forest" } else { "Mountain" })?);
        }
        if matches!(mode, "overrun" | "ultimate" | "keep-tokens") {
            p.put_in_play(card("Doubling Season")?);
        }
        p.put_in_play(card("Grizzly Bears")?);
        p.hand.push(card(name)?);
        if mode == "wheel" {
            p.hand.extend([card("Island")?, card("Swamp")?]);
        }
        p.library = vec![card("Forest")?; 9];
        let mut q = Player::default();
        q.library.clone_from(&p.library);
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
            q.battlefield.last_mut().unwrap().tapped = true;
        }
        q.put_in_play(card("Hill Giant")?);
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
        let enemy = |g: &Game, index: usize| PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[index].id,
        };
        if mode == "walker" {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Garruk Wildspeaker")?);
        }
        snapshot(mode, "entered", &g);
        let (ability, x, targets) = match mode {
            "untap" | "partial" => (0, 0, Targets::TwoLands(enemy(&g, 0), enemy(&g, 1))),
            "beast" | "wheel" => (1, 0, Targets::None),
            "overrun" => (2, 0, Targets::None),
            "plus" => (0, 0, Targets::Player(Two)),
            "stifle" | "x" => (1, 3, Targets::Permanent(enemy(&g, 2))),
            "last" => (1, 6, Targets::Permanent(enemy(&g, 2))),
            "ultimate" => (2, 0, Targets::Player(Two)),
            "walker" => (0, 0, Targets::Permanent(enemy(&g, 3))),
            "sweep" => (2, 3, Targets::None),
            _ => (0, 0, Targets::None),
        };
        g.activate_loyalty(
            One,
            Play {
                source,
                ability,
                x,
                targets,
            },
        )?;
        snapshot(mode, "paid", &g);
        if mode == "partial" {
            let r = enemy(&g, 0);
            g.move_from_battlefield(Two, r.id, forge_native::game::Destination::Hand)?;
        }
        if mode == "stifle" {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island")?);
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            let top = g.abilities_on_stack().next_back().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)?;
        }
        g.resolve_stack()?;
        snapshot(mode, "resolved", &g);
        if matches!(mode, "tokens" | "keep-tokens") {
            g.phase = Phase::Main2;
            g.advance()?;
            snapshot(mode, "end", &g);
            if mode == "keep-tokens" {
                g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island")?);
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                let top = g.abilities_on_stack().next_back().unwrap().id;
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)?;
            }
            g.resolve_stack()?;
            snapshot(mode, "finished", &g);
        }
    }
    Ok(())
}

fn torch(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing torch card")?);
    for mode in [
        "empty",
        "land",
        "expensive",
        "paid",
        "source-leaves",
        "mana",
        "stifle",
        "removal",
        "emblem",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Chandra, Torch of Defiance")?);
        p.battlefield[0].loyalty_counters = if mode == "emblem" { 7 } else { 4 };
        if mode == "paid" {
            for _ in 0..2 {
                p.put_in_play(card("Forest")?);
            }
        }
        if matches!(mode, "paid" | "expensive") {
            p.library.push(card("Grizzly Bears")?);
        }
        if matches!(mode, "land" | "source-leaves") {
            p.library.push(card("Forest")?);
        }
        if mode == "removal" {
            q.put_in_play(card("Hill Giant")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let chandra = &g.player(One).battlefield[0];
        let physical = chandra.card.game_id.unwrap();
        let ability = match mode {
            "mana" | "stifle" => 1,
            "removal" => 2,
            "emblem" => 3,
            _ => 0,
        };
        let targets = if mode == "removal" {
            Targets::Permanent(PermanentRef {
                controller: Two,
                id: g.player(Two).battlefield[0].id,
            })
        } else {
            Targets::None
        };
        let state = |step: &str, g: &Game| {
            let p = g.player(One);
            let q = g.player(Two);
            let loyalty = p
                .battlefield
                .iter()
                .find(|b| b.is_planeswalker())
                .map_or(-1, |b| i32::from(b.loyalty_counters));
            println!(
                "TRACE torch-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                q.life,
                p.mana_pool.iter().filter(|&&m| m == 8).count(),
                p.exile.len(),
                p.library.len(),
                loyalty,
                p.battlefield
                    .iter()
                    .filter(|b| b.power_toughness().is_some())
                    .count(),
                q.battlefield
                    .iter()
                    .filter(|b| b.power_toughness().is_some())
                    .count(),
                p.command_zone
                    .iter()
                    .filter(|c| matches!(
                        c.player_effect,
                        Some(forge_native::game::player_effect::PlayerEffect::Emblem { .. })
                    ))
                    .count()
            );
        };
        g.activate_loyalty(
            One,
            Play {
                source: chandra.id,
                ability,
                targets,
                x: 0,
            },
        )?;
        state("paid", &g);
        if mode == "source-leaves" {
            g.move_scenario_permanent_to_hand(One, physical).unwrap();
        }
        if mode == "stifle" {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island")?);
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            let target = g.abilities_on_stack().next_back().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(target), 0)?;
        }
        g.resolve_top()?;
        state("first", &g);
        if mode == "emblem" {
            g.add_card_to_zone(One, PlayerZone::Hand, card("Memnite")?);
            g.cast_main(0, Target::None)?;
            state("cast", &g);
        }
        g.resolve_stack()?;
        state("finished", &g);
    }
    Ok(())
}

pub(super) fn combat(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::{Attack, Destination};
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing planeswalker combat card")?);
    for mode in [
        "mixed",
        "blocked",
        "trample",
        "vanished",
        "first-strike",
        "bolt",
        "tax",
    ] {
        let mut p = Player::default();
        p.put_in_play(card(match mode {
            "trample" => "Colossal Dreadmaw",
            "first-strike" => "Fencing Ace",
            _ => "Hill Giant",
        })?);
        p.put_in_play(card("Grizzly Bears")?);
        for b in &mut p.battlefield {
            b.summoning_sick = false;
        }
        let mut q = Player::default();
        q.put_in_play(card("Garruk Wildspeaker")?);
        if mode == "first-strike" {
            q.battlefield[0].loyalty_counters = 1;
        }
        if mode == "tax" {
            q.put_in_play(card("Ghostly Prison")?);
        }
        q.put_in_play(card("Grizzly Bears")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        let walker = g.player(Two).battlefield[0].id;
        let attackers: &[usize] = if mode == "mixed" { &[0, 1] } else { &[0] };
        g.declare_attacks_at(attackers, &[(0, walker)], |_| true)?;
        g.resolve_stack()?;
        snapshot(mode, "attacking", &g);
        let mut blocks = vec![Attack {
            attacker: 0,
            blockers: if matches!(mode, "blocked" | "trample") {
                vec![1]
            } else {
                vec![]
            },
        }];
        if mode == "mixed" {
            blocks.push(Attack {
                attacker: 1,
                blockers: vec![],
            });
        }
        g.declare_blocks_with_priority(&blocks)?;
        if mode == "vanished" {
            g.move_from_battlefield(Two, walker, Destination::Hand)?;
        }
        if mode == "bolt" {
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain")?);
            g.add_card_to_zone(One, PlayerZone::Hand, card("Lightning Bolt")?);
            g.cast_with_priority(
                One,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: Two,
                    id: walker,
                },
                0,
            )?;
            g.resolve_stack()?;
        }
        if mode == "first-strike" {
            g.advance_combat_damage()?;
            snapshot(mode, "first", &g);
        }
        g.advance_combat_damage()?;
        snapshot(mode, "damage", &g);
    }
    Ok(())
}

fn tribal_state(mode: &str, step: &str, g: &Game) {
    snapshot(mode, step, g);
    let mut traits = Vec::new();
    for b in &g.player(One).battlefield {
        if b.power_toughness().is_some() {
            traits.push(format!(
                "{}={}/{}/{}",
                b.card.name,
                b.plus_one_counters,
                b.has_deathtouch(),
                b.lifelink_instances() > 0
            ));
        }
    }
    traits.sort();
    println!("TRACE loyalty-{mode}-{step}-traits|{}", traits.join(","));
}

pub(super) fn tribal(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing Sorin card")?);
    for mode in [
        "pump-vamp",
        "pump-bear",
        "pump-grow",
        "pump-bounce",
        "deploy",
        "no-sac",
        "drain",
        "stifle-drain",
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Swamp")?);
        p.put_in_play(card("Swamp")?);
        p.put_in_play(card("Swamp")?);
        if mode == "pump-grow" {
            p.put_in_play(card("Doubling Season")?);
        }
        if !matches!(mode, "no-sac" | "deploy") {
            p.put_in_play(card(if mode == "pump-bear" {
                "Grizzly Bears"
            } else {
                "Barony Vampire"
            })?);
        }
        p.hand.push(card("Sorin, Imperious Bloodlord")?);
        if mode == "deploy" {
            p.hand.push(card("Vampire Nighthawk")?);
        }
        let mut q = Player::default();
        q.put_in_play(card("Island")?);
        if matches!(mode, "drain" | "stifle-drain") {
            q.life = 3;
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
        let source = g.player(One).battlefield.last().unwrap().id;
        let victim = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.power_toughness().is_some())
            .map(|b| b.id);
        let (ability, targets) = if mode.starts_with("pump") {
            (
                0,
                Targets::Permanent(PermanentRef {
                    controller: One,
                    id: victim.unwrap(),
                }),
            )
        } else if mode == "deploy" {
            (2, Targets::None)
        } else {
            (1, Targets::None)
        };
        tribal_state(mode, "entered", &g);
        g.activate_loyalty(
            One,
            Play {
                source,
                ability,
                x: 0,
                targets,
            },
        )?;
        tribal_state(mode, "paid", &g);
        if mode == "pump-bounce" {
            g.move_from_battlefield(One, victim.unwrap(), forge_native::game::Destination::Hand)?;
        }
        g.resolve_top()?;
        tribal_state(mode, "effect", &g);
        if mode == "stifle-drain" {
            let id = g
                .abilities_on_stack()
                .next_back()
                .ok_or("missing sacrifice trigger")?
                .id;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)?;
        }
        g.resolve_stack()?;
        tribal_state(mode, "done", &g);
    }
    Ok(())
}

pub(super) fn bench_board(cat: &Catalog) -> Result<Game<'_>, String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing loyalty benchmark card")?);
    let mut p = Player::default();
    p.put_in_play(card("Chandra Nalaar")?);
    let mut q = Player::default();
    q.put_in_play(card("Hill Giant")?);
    q.put_in_play(card("Grizzly Bears")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    Ok(g)
}

pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut g = board.clone();
    let host = g.player(One).battlefield[0].id;
    let giant = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    let start = std::time::Instant::now();
    let plan = g.loyalty_x_plan(One, host, 1).ok_or("no lethal X")?;
    g.activate_loyalty(One, plan)?;
    g.resolve_stack()?;
    let elapsed = start.elapsed().as_nanos();
    if plan.x != 3
        || plan.targets != Targets::Permanent(giant)
        || g.player(One).battlefield[0].loyalty_counters != 3
        || g.player(Two).battlefield.len() != 1
        || g.player(Two).battlefield[0].card.name != "Grizzly Bears"
        || g.player(Two).graveyard[0].name != "Hill Giant"
        || g.stack_size() != 0
    {
        return Err("unexpected result after Chandra paid X".into());
    }
    Ok(elapsed)
}

fn silver_state(mode: &str, step: &str, g: &Game) {
    let p = g.player(Two);
    let mut hand: Vec<_> = p.hand.iter().map(|c| c.name).collect();
    let mut exile: Vec<_> = p
        .exile
        .iter()
        .map(|c| format!("{}/{}", c.name, c.silver_counters))
        .collect();
    let mut bodies: Vec<_> = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .filter_map(|b| b.power_toughness())
        .map(|(p, t)| format!("{p}/{t}"))
        .collect();
    hand.sort_unstable();
    exile.sort_unstable();
    bodies.sort_unstable();
    println!(
        "TRACE karn-{mode}-{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.library.len(),
        hand.join(","),
        exile.join(","),
        bodies.join(",")
    );
}

fn silver(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing silver counter card")?);
    for mode in ["empty", "single", "pair", "source-leaves", "construct"] {
        let mut p = Player::default();
        p.put_in_play(card("Karn, Scion of Urza")?);
        p.put_in_play(card("Memnite")?);
        if mode != "empty" {
            p.library.push(card("Forest")?);
        }
        if matches!(mode, "pair" | "source-leaves") {
            p.library.insert(0, card("Hill Giant")?);
        }
        let mut g = Game::with_starting_player([Player::default(), p], Two);
        g.phase = Phase::Main2;
        let activate = |g: &mut Game, source, ability| {
            g.activate_loyalty(
                Two,
                Play {
                    source,
                    ability,
                    x: 0,
                    targets: Targets::None,
                },
            )
        };
        let karn = g.player(Two).battlefield[0].id;
        let artifact = g.player(Two).battlefield[1].id;
        activate(&mut g, karn, if mode == "construct" { 2 } else { 0 })?;
        if mode == "source-leaves" {
            g.move_from_battlefield(Two, karn, forge_native::game::Destination::Hand)?;
        }
        silver_state(mode, "paid", &g);
        g.resolve_stack()?;
        silver_state(mode, "resolved", &g);
        if mode == "source-leaves" {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Karn, Scion of Urza")?);
            let second = g.player(Two).battlefield.last().unwrap().id;
            activate(&mut g, second, 1)?;
            g.resolve_stack()?;
            silver_state(mode, "recovered", &g);
        } else if mode == "construct" {
            g.move_from_battlefield(Two, artifact, forge_native::game::Destination::Hand)?;
            g.check_state_effects();
            silver_state(mode, "one-artifact", &g);
        }
    }
    Ok(())
}

fn proliferate(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing proliferate card")?);
    for mode in [
        "walker",
        "bear",
        "experience",
        "energy",
        "ticket",
        "poison",
        "protected",
        "risky",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Karn's Bastion")?);
        for _ in 0..4 {
            p.put_in_play(card("Wastes")?);
        }
        p.put_in_play(card("Karn, Scion of Urza")?);
        p.put_in_play(card("Runeclaw Bear")?);
        p.battlefield.last_mut().unwrap().plus_one_counters = u16::from(mode == "bear");
        if matches!(mode, "experience" | "risky") {
            p.experience = 2;
        }
        if mode == "risky" {
            p.poison = 6;
        }
        p.energy = u16::from(mode == "energy");
        p.tickets = u16::from(mode == "ticket");
        if matches!(mode, "poison" | "protected") {
            q.poison = 9;
        }
        if mode == "protected" {
            q.put_in_play(card("Solemnity")?);
        }
        let mut g = Game::with_starting_player([q, p], Two);
        g.phase = Phase::Main2;
        g.check_state_effects();
        let host = g.player(Two).battlefield[0].id;
        let play = g.wants_to_proliferate(Two, host);
        if play {
            g.activate_proliferate(Two, host)?;
            g.resolve_stack()?;
        }
        let p = g.player(Two);
        println!(
            "TRACE karn-proliferate-{mode}|{play}|{}/{}/{}/{}/{}/{}/{}",
            p.battlefield[5].loyalty_counters,
            p.battlefield[6].plus_one_counters,
            p.experience,
            p.energy,
            p.tickets,
            p.poison,
            g.player(One).poison
        );
    }
    Ok(())
}
