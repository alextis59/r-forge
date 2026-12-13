use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(crate) fn controller(script: &str) -> Result<(), String> {
    let mut rule = fields(script)?;
    for (field, value) in [
        ("Mode", "Continuous"),
        ("Affected", "Opponent"),
        ("ControlOpponentsSearchingLibrary", "You"),
    ] {
        expect(&mut rule, field, value)?;
    }
    rule.remove("Description");
    done(&rule)
}

pub(crate) fn exile(script: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut rule = fields(script)?;
    for (field, value) in [
        ("Event", "Moved"),
        ("ValidCard", "Card.OppOwn"),
        ("FoundSearchingLibrary", "True"),
        ("Origin", "Library"),
        ("ActiveZones", "Battlefield"),
    ] {
        expect(&mut rule, field, value)?;
    }
    let lookup = |key| fields(vars.get(key).ok_or("missing search replacement effect")?);
    let mut exile = lookup(take(&mut rule, "ReplaceWith")?)?;
    rule.remove("Description");
    done(&rule)?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Hidden", "True"),
        ("Origin", "All"),
        ("Destination", "Exile"),
        ("Defined", "ReplacedCard"),
    ] {
        expect(&mut exile, field, value)?;
    }
    let mut effect = lookup(take(&mut exile, "SubAbility")?)?;
    done(&exile)?;
    for (field, value) in [
        ("DB", "Effect"),
        ("Duration", "Permanent"),
        ("RememberObjects", "ReplacedCard"),
        ("ForgetOnMoved", "Exile"),
    ] {
        expect(&mut effect, field, value)?;
    }
    let mut permission = lookup(take(&mut effect, "StaticAbilities")?)?;
    done(&effect)?;
    for (field, value) in [
        ("Mode", "Continuous"),
        ("MayPlay", "True"),
        ("Affected", "Card.IsRemembered"),
        ("AffectedZone", "Exile"),
        ("MayPlayIgnoreColor", "True"),
    ] {
        expect(&mut permission, field, value)?;
    }
    permission.remove("Description");
    done(&permission)
}
