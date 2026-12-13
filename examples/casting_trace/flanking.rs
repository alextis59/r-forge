use super::{CastFrom, Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{Attack, Phase, Seat, depths::PermanentRef};

fn board(player: &Player) -> String {
    let mut bodies: Vec<_> = player
        .battlefield
        .iter()
        .filter_map(|b| {
            let (p, t) = b.power_toughness()?;
            Some(format!(
                "{}/{p}/{t}/{}/{}/{}",
                b.card.name,
                b.flanking_instances(),
                b.exalted_instances(),
                b.marked_damage()
            ))
        })
        .collect();
    bodies.sort();
    let mut grave: Vec<_> = player.graveyard.iter().map(|c| c.name).collect();
    grave.sort();
    format!("{}|{}|{}", player.life, bodies.join(","), grave.join(","))
}
fn trace(mode: &str, step: &str, g: &Game) {
    println!(
        "TRACE {mode}-{step}|{}|{}|{}",
        board(g.player(One)),
        board(g.player(Two)),
        g.stack_size()
    );
}
fn host(g: &Game, controller: Seat, name: &str) -> PermanentRef {
    let id = g
        .player(controller)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id;
    PermanentRef { controller, id }
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    flanking(&card)?;
    retaliation(&card)?;
    liege(&card)?;
    combat_removal(&card)?;
    Ok(())
}

fn flanking<'a>(
    card: &impl Fn(&str) -> Result<forge_native::game::Card<'a>, String>,
) -> Result<(), String> {
    for mode in [
        "single",
        "two-grants",
        "two-blockers",
        "flanking-blocker",
        "other-controller",
        "master",
        "stifle",
        "bounce-grant",
        "exalted",
        "attacking-together",
        "aura",
        "trample-grant",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card(match mode {
            "aura" => "Grizzly Bears",
            "trample-grant" => "Hill Giant",
            _ => "Sidewinder Sliver",
        })?);
        p.put_in_play(card(match mode {
            "two-grants" | "stifle" | "bounce-grant" => "Sidewinder Sliver",
            "master" => "Cavalry Master",
            "trample-grant" => "Surrak Dragonclaw",
            "exalted" | "attacking-together" => "Sublime Archangel",
            _ => "Grizzly Bears",
        })?);
        for b in &mut p.battlefield {
            b.summoning_sick = false;
        }
        if matches!(mode, "attacking-together" | "exalted") {
            p.put_in_play(card("Cathedral of War")?);
        }
        q.put_in_play(card(match mode {
            "flanking-blocker" => "Benalish Cavalry",
            "trample-grant" => "Grizzly Bears",
            "other-controller" => "Sidewinder Sliver",
            _ => "Hill Giant",
        })?);
        if mode == "two-blockers" {
            q.put_in_play(card("Centaur Courser")?);
        }
        q.put_in_play(card("Island")?);
        if mode == "aura" {
            for _ in 0..2 {
                p.put_in_play(card("Mountain")?);
            }
            p.hand.push(card("Agility")?);
        }
        if mode == "stifle" {
            q.hand.push(card("Stifle")?);
        }
        if mode == "bounce-grant" {
            q.hand.push(card("Unsummon")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if mode == "aura" {
            let attacker = host(&g, One, "Grizzly Bears");
            g.cast_main(0, attacker.target())?;
            g.resolve_stack()?;
        }
        g.check_state_effects();
        trace(mode, "ready", &g);
        g.phase = Phase::Combat;
        let attackers: &[usize] = if mode == "attacking-together" {
            &[0, 1]
        } else {
            &[0]
        };
        g.declare_attackers(attackers, |_| false)?;
        trace(mode, "attack", &g);
        g.resolve_stack()?;
        let mut blocks = vec![Attack {
            attacker: 0,
            blockers: if mode == "two-blockers" {
                vec![0, 1]
            } else {
                vec![0]
            },
        }];
        if attackers.len() == 2 {
            blocks.push(Attack {
                attacker: 1,
                blockers: vec![],
            });
        }
        g.declare_blocks_with_priority(&blocks)?;
        trace(mode, "blocked", &g);
        if mode == "stifle" {
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing flanking trigger")?
                .1;
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        if mode == "bounce-grant" {
            let target = PermanentRef {
                controller: One,
                id: g.player(One).battlefield[1].id,
            };
            g.cast_with_priority(Two, CastFrom::Hand(0), target.target(), 0)?;
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "first", &g);
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        g.advance_combat_damage()?;
        g.resolve_stack()?;
        trace(mode, "damage", &g);
        g.phase = Phase::End;
        g.advance()?;
        trace(mode, "cleanup", &g);
    }
    Ok(())
}

fn retaliation<'a>(
    card: &impl Fn(&str) -> Result<forge_native::game::Card<'a>, String>,
) -> Result<(), String> {
    for mode in [
        "pierce",
        "own-source",
        "other-player",
        "to-creature",
        "stifled",
        "source-gone",
        "victim-gone",
        "shroud",
        "prevented",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Spear of Heliod")?);
        let shooter = if mode == "own-source" { One } else { Two };
        let owner = if shooter == One { &mut p } else { &mut q };
        owner.put_in_play(card("Prodigal Pyromancer")?);
        owner.battlefield.last_mut().unwrap().summoning_sick = false;
        q.put_in_play(card("Grizzly Bears")?);
        for _ in 0..3 {
            p.put_in_play(card("Plains")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Plains")?);
        }
        q.put_in_play(card("Island")?);
        if let Some(spell) = match mode {
            "stifled" => Some("Stifle"),
            "source-gone" => Some("Disenchant"),
            "victim-gone" => Some("Unsummon"),
            "shroud" => Some("Mage's Guile"),
            "prevented" => Some("Mending Hands"),
            _ => None,
        } {
            q.hand.push(card(spell)?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.check_state_effects();
        let spear = host(&g, One, "Spear of Heliod");
        let mage = host(&g, shooter, "Prodigal Pyromancer");
        if g.activate_retaliation(spear, mage).is_ok() {
            return Err("mage dealt no damage".into());
        }
        if mode == "prevented" {
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)?;
            g.resolve_stack()?;
        }
        let hit = match mode {
            "to-creature" => host(&g, Two, "Grizzly Bears").target(),
            "other-player" => Target::Player(Two),
            _ => Target::Player(One),
        };
        g.activate_damage(shooter, mage.id, hit)?;
        g.resolve_stack()?;
        let label = format!("retaliation-{mode}");
        trace(&label, "damage", &g);
        let valid = g.activate_retaliation(spear, mage).is_ok();
        println!("TRACE {label}-legal|{valid}");
        if valid {
            let target = match mode {
                "stifled" => g.stack_targets().next_back().map(|(_, target)| target),
                "source-gone" => Some(spear.target()),
                "victim-gone" | "shroud" => Some(mage.target()),
                _ => None,
            };
            if let Some(t) = target {
                g.cast_with_priority(Two, CastFrom::Hand(0), t, 0)?;
            }
        }
        trace(&label, "stack", &g);
        g.resolve_stack()?;
        trace(&label, "done", &g);
    }
    Ok(())
}

fn liege<'a>(
    card: &impl Fn(&str) -> Result<forge_native::game::Card<'a>, String>,
) -> Result<(), String> {
    for mode in [
        "accept",
        "decline",
        "two-lieges",
        "bounce",
        "countered",
        "doubled",
        "opponent-upkeep",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Creakwood Liege")?);
        if mode == "two-lieges" {
            p.put_in_play(card("Creakwood Liege")?);
        }
        if mode == "doubled" {
            p.put_in_play(card("Doubling Season")?);
        }
        p.put_in_play(card("Grizzly Bears")?);
        p.put_in_play(card("Scathe Zombies")?);
        q.put_in_play(card("Grizzly Bears")?);
        q.put_in_play(card("Island")?);
        if mode == "bounce" {
            q.hand.push(card("Unsummon")?);
        }
        if mode == "countered" {
            q.hand.push(card("Stifle")?);
        }
        let mut g =
            Game::with_starting_player([p, q], if mode == "opponent-upkeep" { Two } else { One });
        let label = format!("liege-{mode}");
        trace(&label, "upkeep", &g);
        if mode == "bounce" {
            let liege = host(&g, One, "Creakwood Liege");
            g.cast_with_priority(Two, CastFrom::Hand(0), liege.target(), 0)?;
            g.resolve_top()?;
        }
        if mode == "countered" {
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing upkeep trigger")?
                .1;
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            g.resolve_stack()?;
        }
        while g.stack_size() > 0 {
            g.resolve_optional_tokens(mode != "decline")?;
        }
        trace(&label, "done", &g);
    }
    Ok(())
}

fn combat_removal<'a>(
    card: &impl Fn(&str) -> Result<forge_native::game::Card<'a>, String>,
) -> Result<(), String> {
    for mode in [
        "exile",
        "sweep",
        "regenerate",
        "own-damage",
        "end-step",
        "next-upkeep",
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Prodigal Pyromancer")?);
        p.battlefield[0].summoning_sick = false;
        for _ in 0..4 {
            p.put_in_play(card("Plains")?);
        }
        p.hand.push(card("Reciprocate")?);
        p.hand.push(card("Retaliate")?);
        let mut q = Player::default();
        for n in ["Hill Giant", "River Boa", "Grizzly Bears", "Forest"] {
            q.put_in_play(card(n)?);
        }
        q.battlefield[0].summoning_sick = false;
        q.battlefield[1].summoning_sick = false;
        let mut g = Game::with_starting_player([p, q], Two);
        g.phase = Phase::Main1;
        let mage = host(&g, One, "Prodigal Pyromancer");
        if mode == "own-damage" {
            g.activate_damage(One, mage.id, Target::Player(One))?;
            g.resolve_stack()?;
        }
        g.phase = Phase::Combat;
        g.declare_attackers(&[0, 1], |_| false)?;
        g.declare_blocks_with_priority(&[
            Attack {
                attacker: 0,
                blockers: vec![],
            },
            Attack {
                attacker: 1,
                blockers: vec![],
            },
        ])?;
        g.advance_combat_damage()?;
        let label = format!("combat-removal-{mode}");
        trace(&label, "damage", &g);
        if mode == "end-step" {
            g.phase = Phase::End;
        }
        if mode == "next-upkeep" {
            g.phase = Phase::End;
            g.advance()?;
        }
        let boa = host(&g, Two, "River Boa");
        let choices = [
            host(&g, Two, "Hill Giant"),
            boa,
            host(&g, Two, "Grizzly Bears"),
            mage,
        ]
        .map(|b| {
            g.clone()
                .cast_with_priority(One, CastFrom::Hand(0), b.target(), 0)
                .is_ok()
                .to_string()
        });
        println!("TRACE {label}-targets|{}", choices.join("/"));
        if mode != "next-upkeep" {
            if mode == "exile" {
                g.cast_with_priority(One, CastFrom::Hand(0), boa.target(), 0)?;
            } else {
                g.cast_with_priority(One, CastFrom::Hand(1), Target::None, 0)?;
            }
            if mode == "regenerate" {
                g.activate_regeneration(Two, boa.id)?;
            }
            g.resolve_stack()?;
        }
        trace(&label, "done", &g);
        let mut exiled: Vec<_> = g.player(Two).exile.iter().map(|c| c.name).collect();
        exiled.sort();
        println!("TRACE {label}-exile|{}", exiled.join(","));
    }
    Ok(())
}

pub(super) fn bench_board(catalog: &Catalog) -> Result<Game<'_>, String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..2 {
        p.put_in_play(card("Sidewinder Sliver")?);
    }
    q.put_in_play(card("Hill Giant")?);
    p.battlefield[0].summoning_sick = false;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| false)?;
    Ok(g)
}
pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut g = board.clone();
    let blocks = [Attack {
        attacker: 0,
        blockers: vec![0],
    }];
    let start = std::time::Instant::now();
    g.declare_blocks_with_priority(&blocks)?;
    if g.stack_size() != 2 {
        return Err("expected two flanking triggers".into());
    }
    g.resolve_stack()?;
    g.advance_combat_damage()?;
    let elapsed = start.elapsed().as_nanos();
    let p = g.player(One);
    let q = g.player(Two);
    if p.graveyard.len() != 1
        || p.graveyard[0].name != "Sidewinder Sliver"
        || q.graveyard.len() != 1
        || q.graveyard[0].name != "Hill Giant"
        || p.battlefield.len() != 1
        || p.battlefield[0].flanking_instances() != 1
        || p.life != 20
        || q.life != 20
        || g.stack_size() != 0
    {
        return Err("flanking combat diverged".into());
    }
    Ok(elapsed)
}
