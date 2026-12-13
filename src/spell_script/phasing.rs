//! Linked phasing with a command-zone effect that remembers the creature and its source.
use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(super) fn until_source_leaves<'a>(
    action: &mut HashMap<&'a str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    let lookup = |key: &str| fields(vars.get(key).ok_or("missing linked phasing ability")?);
    expect(action, "ValidTgts", "Creature")?;
    expect(action, "WontPhaseInNormal", "True")?;
    expect(action, "ConditionPresent", "Card.Self")?;
    let mut effect = lookup(take(action, "SubAbility")?)?;
    for (key, value) in [
        ("DB", "Effect"),
        ("RememberObjects", "Targeted"),
        ("ImprintCards", "Self"),
        ("ConditionPresent", "Card.Self"),
        ("Duration", "Permanent"),
        ("ForgetOnPhasedIn", "True"),
    ] {
        expect(&mut effect, key, value)?;
    }
    let mut trigger = lookup(take(&mut effect, "Triggers")?)?;
    done(&effect)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Any"),
        ("ValidCard", "Card.IsImprinted"),
        ("TriggerZones", "Command"),
        ("TriggerController", "TriggeredCardController"),
        ("Static", "True"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut release = lookup(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    for (key, value) in [
        ("DB", "Phases"),
        ("Defined", "Remembered"),
        ("Tapped", "True"),
        ("PhaseInOrOut", "True"),
    ] {
        expect(&mut release, key, value)?;
    }
    let mut cleanup = lookup(take(&mut release, "SubAbility")?)?;
    done(&release)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Command"),
        ("Destination", "Exile"),
        ("Defined", "Self"),
    ] {
        expect(&mut cleanup, key, value)?;
    }
    done(&cleanup)
}
