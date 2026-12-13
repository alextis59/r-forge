use super::*;
use forge_native::game::Phase;

const REDCAP: &str = "Murderous Redcap";
fn id(g: &Game, n: &str) -> Result<u64, String> {
    g.player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == n)
        .map(|b| b.id)
        .ok_or_else(|| format!("missing {n}"))
}
fn cast(g: &mut Game, n: &str, target: Target) -> Result<(), String> {
    let i = g
        .player(Two)
        .hand
        .iter()
        .position(|c| c.name == n)
        .ok_or("missing spell")?;
    Ok(g.cast_with_priority(Two, CastFrom::Hand(i), target, 0)?)
}
fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(Two);
    let stats = p
        .battlefield
        .iter()
        .find(|b| b.card.name == REDCAP)
        .map_or_else(
            || "gone".to_owned(),
            |b| {
                format!(
                    "{}/{}",
                    b.power_toughness().unwrap().0,
                    b.minus_one_counters
                )
            },
        );
    println!(
        "TRACE persist-{mode}-{step}|{}|{}|{stats}|{}|{}|{}",
        g.stack_size(),
        g.player(One).life,
        p.scry_this_turn,
        p.hand.len(),
        p.graveyard.len()
    );
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing persist card")?);
    for mode in [
        "melira",
        "counter",
        "grow-stay",
        "grow-leave",
        "grow-phase",
        "two-visits",
    ] {
        let (mut me, mut foe) = (Player::default(), Player::default());
        me.library = vec![card("Runeclaw Bear")?; 4];
        foe.library = me.library.clone();
        for n in ["Swamp", "Swamp", "Swamp", "Swamp", "Forest", "Island"] {
            me.put_in_play(card(n)?);
        }
        let outlet = !mode.starts_with("grow-");
        if outlet {
            me.put_in_play(card("Viscera Seer")?);
        }
        if mode == "melira" {
            me.put_in_play(card("Melira, Sylvok Outcast")?);
        }
        me.hand.push(card(REDCAP)?);
        if mode.starts_with("grow-") || mode == "two-visits" {
            me.hand.push(card("Giant Growth")?);
        }
        if mode == "grow-phase" {
            me.put_in_play(card("Island")?);
            me.hand.push(card("Reality Ripple")?);
        }
        if mode == "grow-leave" {
            me.hand.push(card("Unsummon")?);
        }
        let mut g = Game::before_first_upkeep([foe, me], Two);
        g.phase = Phase::Main1;
        g.check_state_effects();
        cast(&mut g, REDCAP, Target::None)?;
        g.resolve_top()?;
        trace(mode, "entered", &g);
        for (name, step) in [
            ("Giant Growth", "grown"),
            ("Reality Ripple", "phased-out"),
            ("Unsummon", "returned-to-hand"),
        ] {
            if g.player(Two).hand.iter().any(|c| c.name == name) {
                let target = Target::Creature {
                    controller: Two,
                    id: id(&g, REDCAP)?,
                };
                cast(&mut g, name, target)?;
                g.resolve_top()?;
                trace(mode, step, &g);
            }
        }
        if mode != "two-visits" {
            g.resolve_top()?;
            trace(mode, "first-damage", &g);
        }
        if outlet {
            for i in 0..if mode == "two-visits" { 1 } else { 2 } {
                g.sacrifice_for_scry(Two, id(&g, "Viscera Seer")?, id(&g, REDCAP)?)?;
                trace(mode, &format!("paid{i}"), &g);
                let mut j = 0;
                while g.stack_size() > 0 {
                    g.resolve_top()?;
                    trace(mode, &format!("resolve{i}-{j}"), &g);
                    j += 1;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn bench_board(db: &Catalog) -> Result<Game<'_>, String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing persist benchmark card")?);
    let (mut me, mut foe) = (Player::default(), Player::default());
    me.library = vec![card("Runeclaw Bear")?; 4];
    foe.library = me.library.clone();
    for n in ["Viscera Seer", "Melira, Sylvok Outcast", REDCAP] {
        me.put_in_play(card(n)?);
    }
    let mut g = Game::before_first_upkeep([foe, me], Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    Ok(g)
}
pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut g = board.clone();
    let seer = id(&g, "Viscera Seer")?;
    let start = std::time::Instant::now();
    for _ in 0..4 {
        g.sacrifice_for_scry(Two, seer, id(&g, REDCAP)?)?;
        g.resolve_stack()?;
    }
    let elapsed = start.elapsed().as_nanos();
    let p = g.player(Two);
    if p.scry_this_turn != 4
        || g.player(One).life != 12
        || p.life != 20
        || !p.graveyard.is_empty()
        || !p.battlefield.iter().any(|b| {
            b.card.name == REDCAP
                && b.power_toughness() == Some((2, 2))
                && b.minus_one_counters == 0
        })
        || p.library.len() != 4
        || g.stack_size() != 0
    {
        return Err("persist benchmark result".into());
    }
    Ok(elapsed)
}
