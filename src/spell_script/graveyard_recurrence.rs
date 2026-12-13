use super::{done, expect, fields, take};
use crate::game::DelayedEntryReturn;
use std::collections::HashMap;

pub(crate) fn exile_for_upkeep_return(trigger: &str, action: &str) -> Result<u8, String> {
    let mut trigger = fields(trigger)?;
    for (field, value) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("OptionalDecider", "You"),
        ("TriggerZones", "Graveyard"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;

    let mut action = fields(action)?;
    expect(&mut action, "AB", "ChangeZone")?;
    expect(&mut action, "Origin", "Graveyard")?;
    expect(&mut action, "Destination", "Battlefield")?;
    let color = take(&mut action, "Cost")?
        .strip_prefix("ExileFromGrave<1/Creature.")
        .and_then(|kind| kind.strip_suffix("+Other>"))
        .ok_or("unsupported upkeep graveyard cost")?;
    let color = super::named_color(color)
        .filter(|&mask| mask != 0)
        .ok_or("unsupported upkeep exile color")?;
    done(&action)?;
    Ok(color)
}

pub(crate) fn return_at_end_step(
    trigger: &str,
    action: &str,
    vars: &HashMap<&str, &str>,
) -> Result<DelayedEntryReturn, String> {
    let mut trigger = fields(trigger)?;
    expect(&mut trigger, "Mode", "ChangesZone")?;
    expect(&mut trigger, "Destination", "Battlefield")?;
    expect(&mut trigger, "TriggerZones", "Graveyard")?;
    let rule = match (trigger.remove("Origin"), take(&mut trigger, "ValidCard")?) {
        (Some("Graveyard"), "Creature.YouOwn+Other") => DelayedEntryReturn::FromGraveyard,
        (None, "Creature.YouOwn+YouCtrl+Other+wasCastFromGraveyard") => {
            if trigger.contains_key("Secondary") {
                expect(&mut trigger, "Secondary", "True")?;
            }
            DelayedEntryReturn::CastFromGraveyard
        }
        _ => return Err("unsupported delayed graveyard return trigger".into()),
    };
    take(&mut trigger, "Execute")?;
    done(&trigger)?;

    let mut action = fields(action)?;
    expect(&mut action, "DB", "DelayedTrigger")?;
    expect(&mut action, "Mode", "Phase")?;
    expect(&mut action, "Phase", "End of Turn")?;
    let mut returns = fields(
        vars.get(take(&mut action, "Execute")?)
            .ok_or("missing delayed return")?,
    )?;
    done(&action)?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
        ("Tapped", "True"),
    ] {
        expect(&mut returns, field, value)?;
    }
    done(&returns)?;
    Ok(rule)
}
