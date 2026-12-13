//! Player protection on cast-entry and linked effects counting burden counters.
use super::{done, expect, fields, take};
use std::collections::HashMap;

fn burden_amount(
    f: &mut HashMap<&str, &str>,
    key: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    if vars.get(take(f, key)?) != Some(&"Count$CardCounters.BURDEN") {
        return Err("unsupported counter expression".into());
    }
    Ok(())
}

pub(crate) fn draw(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "PutCounter"),
        ("Cost", "T"),
        ("Defined", "Self"),
        ("CounterType", "BURDEN"),
        ("CounterNum", "1"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut draw = fields(
        vars.get(take(&mut f, "SubAbility")?)
            .ok_or("missing burden draw")?,
    )?;
    f.remove("AILogic");
    done(&f)?;
    expect(&mut draw, "DB", "Draw")?;
    expect(&mut draw, "Defined", "You")?;
    burden_amount(&mut draw, "NumCards", vars)?;
    done(&draw)
}

pub(crate) fn protect(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("ValidCard", "Card.wasCastByYou+Self"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut effect = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing cast-entry effect")?,
    )?;
    done(&f)?;
    for (k, v) in [
        ("DB", "Pump"),
        ("Defined", "You"),
        ("Duration", "UntilYourNextTurn"),
        ("KW", "Protection from everything"),
    ] {
        expect(&mut effect, k, v)?;
    }
    done(&effect)
}

pub(crate) fn upkeep(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut effect = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing upkeep effect")?,
    )?;
    done(&f)?;
    expect(&mut effect, "DB", "LoseLife")?;
    burden_amount(&mut effect, "LifeAmount", vars)?;
    done(&effect)
}
