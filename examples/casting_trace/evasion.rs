use super::*;

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    furor(db)?;
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown card {n}"))?);
    for line in include_str!("../../fixtures/combat-evasion.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let (attacker, blockers) = line
            .split_once('\t')
            .ok_or("invalid combat evasion fixture")?;
        for blocker in blockers.split('|') {
            let (mut p, mut q) = (Player::default(), Player::default());
            p.put_in_play(card(attacker)?);
            q.put_in_play(card(blocker)?);
            p.battlefield[0].summoning_sick = false;
            q.battlefield[0].summoning_sick = false;
            let mut g = Game::new([p, q]);
            g.phase = forge_native::game::Phase::Combat;
            let a = forge_native::state_evaluator::creature(&g.player(One).battlefield[0])
                .ok_or("missing attacker")?;
            let b = forge_native::state_evaluator::creature(&g.player(Two).battlefield[0])
                .ok_or("missing blocker")?;
            let legal = g.combat(&[(0, Some(0))]).is_ok();
            println!("TRACE evasion-{attacker}-{blocker}|{legal}|{a}|{b}");
        }
    }
    for mode in ["untaxed", "tax", "affordable", "walker", "sick"] {
        let (mut p, mut q) = (Player::default(), Player::default());
        q.put_in_play(card("Trove of Temptation")?);
        if mode != "untaxed" {
            q.put_in_play(card("Propaganda")?);
        }
        if matches!(mode, "walker" | "sick") {
            q.put_in_play(card("Jace Beleren")?);
        }
        if mode == "affordable" {
            for _ in 0..2 {
                p.put_in_play(card("Island")?);
            }
        }
        p.put_in_play(card("Grizzly Bears")?);
        p.battlefield.last_mut().unwrap().summoning_sick = mode == "sick";
        let mut g = Game::new([p, q]);
        g.phase = forge_native::game::Phase::Combat;
        println!(
            "TRACE trove-{mode}|{}",
            g.declare_attackers(&[], |_| true).is_ok()
        );
    }
    for owners_turn in [false, true] {
        let mut p = Player::default();
        p.put_in_play(card("Trove of Temptation")?);
        let mut g = Game::new([p, Player::default()]);
        g.active = if owners_turn { One } else { Two };
        g.phase = forge_native::game::Phase::Main2;
        g.advance()?;
        let triggers = g.stack_size();
        g.resolve_stack()?;
        let treasures = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Treasure"))
            .count();
        println!("TRACE trove-end-{owners_turn}|{triggers}|{treasures}");
    }
    Ok(())
}

fn furor(db: &Catalog) -> Result<(), String> {
    use forge_native::game::{
        Destination, Phase, SimulationKind, Target, card_identity::PlayerZone,
    };
    let card = |name| parse_card(db.get(name).ok_or("missing Furor trace card")?);
    let mut p = Player::default();
    for name in ["Mountain", "Kird Ape", "Wild Nacatl"] {
        p.put_in_play(card(name)?);
    }
    p.battlefield[1].summoning_sick = false;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let state = |stage: &str, g: &Game| {
        let mut stats = g
            .player(One)
            .battlefield
            .iter()
            .filter_map(|b| {
                let (p, t) = b.power_toughness()?;
                Some(format!(
                    "{}={p}/{t}/{}",
                    b.card.name,
                    forge_native::state_evaluator::creature(b)?
                ))
            })
            .collect::<Vec<_>>();
        stats.sort_unstable();
        println!("TRACE furor-{stage}|{}", stats.join(","));
    };
    state("mountain", &g);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Savannah")?);
    state("forest-plains", &g);
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Blood Moon")?);
    state("blood-moon", &g);
    let moon = g.player(Two).battlefield[0].id;
    g.move_from_battlefield(Two, moon, Destination::Hand)?;
    state("restored", &g);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Furor of the Bitten")?);
    let ape = g.player(One).battlefield[1].id;
    g.cast_main(
        0,
        Target::Creature {
            controller: One,
            id: ape,
        },
    )?;
    g.resolve_stack()?;
    state("enchanted", &g);
    g.phase = Phase::Combat;
    let valid = |list: &[usize]| {
        g.simulation_copy(SimulationKind::Standard, true)
            .begin_attacks(list, |_| true)
            .is_ok()
    };
    println!("TRACE furor-declare|{}|{}", valid(&[]), valid(&[1]));
    let aura = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Furor of the Bitten")
        .ok_or("missing resolved Aura")?
        .id;
    g.move_from_battlefield(One, aura, Destination::Hand)?;
    state("detached", &g);
    Ok(())
}
