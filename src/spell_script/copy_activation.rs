use super::{done, expect, fields, loyalty::sub};
use crate::mana::ManaCost;
use std::collections::HashMap;

pub(crate) fn trigger(line: &str, vars: &HashMap<&str, &str>) -> Result<Option<ManaCost>, String> {
    let field = |key| crate::ability::field(line, key);
    if field("Mode") != Some("AbilityCast") || field("ValidSA") != Some("SpellAbility.!ManaAbility")
    {
        return Ok(None);
    }
    let mut trigger = fields(line)?;
    for (key, value) in [
        ("Mode", "AbilityCast"),
        ("ValidActivatingPlayer", "You"),
        ("ValidSA", "SpellAbility.!ManaAbility"),
        ("TriggerZones", "Battlefield"),
        ("OptionalDecider", "You"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut effect = sub(&mut trigger, "Execute", vars)?;
    done(&trigger)?;
    expect(&mut effect, "AB", "CopySpellAbility")?;
    expect(&mut effect, "Defined", "TriggeredSpellAbility")?;
    expect(&mut effect, "MayChooseTarget", "True")?;
    let cost: ManaCost = super::take(&mut effect, "Cost")?.parse()?;
    done(&effect)?;
    if cost.x_symbols != 0 {
        return Err("variable activation copy cost".into());
    }
    Ok(Some(cost))
}
