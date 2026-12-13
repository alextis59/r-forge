use super::{done, expect, fields, take};
use std::collections::HashMap;
pub(crate) fn conversion(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "ManaConvert"),
        ("ValidPlayer", "You"),
        ("ValidCard", "Creature.YouCtrl+inZoneBattlefield"),
        ("ValidSA", "Activated"),
        ("ManaConversion", "AnyType->AnyColor"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    done(&f)
}
pub(crate) fn grants(line: &str) -> Result<crate::game::cauldron::Recipient, String> {
    use crate::game::cauldron::Recipient;
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("EffectZone", "Battlefield"),
        ("GainsAbilitiesOf", "Creature.ExiledWithSource"),
        ("GainsAbilitiesOfZones", "Exile"),
    ] {
        expect(&mut f, k, v)?;
    }
    let recipient = match take(&mut f, "Affected")? {
        "Creature.YouCtrl+counters_GE1_P1P1" => Recipient::CounteredCreature,
        "Food.YouCtrl" => Recipient::Food,
        _ => return Err("unsupported recipient of exiled abilities".into()),
    };
    f.remove("Description");
    done(&f)?;
    Ok(recipient)
}
pub(crate) fn exile(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "ChangeZone"),
        ("Cost", "T"),
        ("Origin", "Graveyard"),
        ("Destination", "Exile"),
        ("ValidTgts", "Card"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("TgtPrompt");
    let clause = |key: &str| fields(vars.get(key).ok_or("missing linked exile effect")?);
    let mut trigger = clause(take(&mut f, "SubAbility")?)?;
    done(&f)?;
    for (k, v) in [
        ("DB", "ImmediateTrigger"),
        ("ConditionDefined", "Remembered"),
        ("ConditionPresent", "Creature"),
        ("ConditionCompare", "GE1"),
    ] {
        expect(&mut trigger, k, v)?;
    }
    let mut put = clause(take(&mut trigger, "Execute")?)?;
    let mut clean = clause(take(&mut trigger, "SubAbility")?)?;
    done(&trigger)?;
    for (k, v) in [
        ("DB", "PutCounter"),
        ("ValidTgts", "Creature.YouCtrl"),
        ("CounterType", "P1P1"),
        ("CounterNum", "1"),
    ] {
        expect(&mut put, k, v)?;
    }
    put.remove("TgtPrompt");
    done(&put)?;
    expect(&mut clean, "DB", "Cleanup")?;
    expect(&mut clean, "ClearRemembered", "True")?;
    done(&clean)
}

pub(crate) fn graveyard_grant(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (field, value) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Self"),
        ("EffectZone", "Battlefield"),
        ("GainsAbilitiesOf", "Creature"),
        ("GainsAbilitiesOfZones", "Graveyard"),
    ] {
        expect(&mut f, field, value)?;
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn opposing_creature_grant(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (field, value) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Self"),
        ("EffectZone", "Battlefield"),
        ("GainsAbilitiesOf", "Creature.OppCtrl"),
        ("GainsValidAbilities", "Activated"),
        ("ManaConversion", "AnyType->AnyColor"),
    ] {
        expect(&mut f, field, value)?;
    }
    f.remove("Description");
    done(&f)
}
