use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(crate) fn peek_transform(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let lookup = |key: &str| fields(vars.get(key).ok_or("missing peek ability")?);
    let mut trigger = fields(line)?;
    for (key, value) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut peek = lookup(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    for (key, value) in [
        ("DB", "PeekAndReveal"),
        ("PeekAmount", "1"),
        ("RevealOptional", "True"),
        ("RememberRevealed", "True"),
        ("AILogic", "InstantOrSorcery"),
    ] {
        expect(&mut peek, key, value)?;
    }
    let mut transform = lookup(take(&mut peek, "SubAbility")?)?;
    done(&peek)?;
    for (key, value) in [
        ("DB", "SetState"),
        ("Defined", "Self"),
        ("Mode", "Transform"),
        ("ConditionDefined", "Remembered"),
        ("ConditionPresent", "Card.Instant,Card.Sorcery"),
        ("ConditionCompare", "EQ1"),
    ] {
        expect(&mut transform, key, value)?;
    }
    let mut cleanup = lookup(take(&mut transform, "SubAbility")?)?;
    done(&transform)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)
}

/// Reveal the top card, put it into hand, and lose life equal to its mana value.
pub(crate) fn compile(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let lookup = |key: &str| fields(vars.get(key).ok_or("missing revealed-card ability")?);
    let mut trigger = fields(line)?;
    for (key, value) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut dig = lookup(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    for (key, value) in [
        ("DB", "Dig"),
        ("DigNum", "1"),
        ("Reveal", "True"),
        ("ChangeNum", "All"),
        ("ChangeValid", "Card"),
        ("DestinationZone", "Hand"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut dig, key, value)?;
    }
    let mut loss = lookup(take(&mut dig, "SubAbility")?)?;
    done(&dig)?;
    expect(&mut loss, "DB", "LoseLife")?;
    if vars.get(take(&mut loss, "LifeAmount")?) != Some(&"Remembered$CardManaCost") {
        return Err("unsupported life loss for revealed card".into());
    }
    let mut cleanup = lookup(take(&mut loss, "SubAbility")?)?;
    done(&loss)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)
}
