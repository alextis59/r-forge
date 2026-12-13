use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(crate) fn end_step(line: &str, vars: &HashMap<&str, &str>) -> Result<u16, String> {
    let lookup = |name| fields(vars.get(name).ok_or("missing linked donation effect")?);
    let mut trigger = fields(line)?;
    for (field, value) in [
        ("Mode", "Phase"),
        ("Phase", "End of Turn"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    let mut recipient = lookup(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    expect(&mut recipient, "DB", "Pump")?;
    expect(&mut recipient, "ValidTgts", "Opponent")?;
    let mut transfer = lookup(take(&mut recipient, "SubAbility")?)?;
    done(&recipient)?;
    for (field, value) in [
        ("DB", "GainControl"),
        ("ValidTgts", "Creature.YouCtrl"),
        ("TargetMin", "0"),
        ("TargetMax", "1"),
        ("NewController", "ParentTarget"),
    ] {
        expect(&mut transfer, field, value)?;
    }
    transfer.remove("TgtPrompt");
    let mut counters = lookup(take(&mut transfer, "SubAbility")?)?;
    done(&transfer)?;
    expect(&mut counters, "DB", "PutCounter")?;
    expect(&mut counters, "Defined", "TargetedCard")?;
    expect(&mut counters, "CounterType", "P1P1")?;
    let count = take(&mut counters, "CounterNum")?
        .parse()
        .map_err(|_| "nonliteral donation counters")?;
    let mut tap = lookup(take(&mut counters, "SubAbility")?)?;
    done(&counters)?;
    expect(&mut tap, "DB", "Tap")?;
    expect(&mut tap, "Defined", "Targeted")?;
    let mut goad = lookup(take(&mut tap, "SubAbility")?)?;
    done(&tap)?;
    expect(&mut goad, "DB", "Goad")?;
    expect(&mut goad, "Defined", "Targeted")?;
    expect(&mut goad, "Duration", "Permanent")?;
    let mut grant = lookup(take(&mut goad, "SubAbility")?)?;
    done(&goad)?;
    expect(&mut grant, "DB", "Animate")?;
    expect(&mut grant, "Defined", "Targeted")?;
    expect(&mut grant, "Duration", "Permanent")?;
    let mut rule = lookup(take(&mut grant, "staticAbilities")?)?;
    done(&grant)?;
    expect(&mut rule, "Mode", "CantSacrifice")?;
    expect(&mut rule, "ValidCard", "Card.Self")?;
    rule.remove("Description");
    done(&rule)?;
    Ok(count)
}

pub(crate) fn drawn_for_attack(trigger: &str, action: &str) -> Result<u16, String> {
    let mut trigger = fields(trigger)?;
    expect(&mut trigger, "Mode", "Attacks")?;
    expect(&mut trigger, "ValidCard", "Creature.YouDontCtrl+YouOwn")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "Draw")?;
    expect(&mut action, "Defined", "You")?;
    let count = take(&mut action, "NumCards")?
        .parse()
        .map_err(|_| "nonliteral attack draw")?;
    done(&action)?;
    Ok(count)
}
