use super::{done, expect, fields, take};
use crate::mana::ManaCost;
use std::collections::HashMap;

fn discard(script: &str) -> Result<ManaCost, String> {
    let mut f = fields(script)?;
    for (name, value) in [
        ("AB", "Discard"),
        ("Defined", "You"),
        ("NumCards", "1"),
        ("Mode", "TgtChoose"),
        ("AILogic", "VolrathsShapeshifter"),
    ] {
        expect(&mut f, name, value)?;
    }
    let cost: ManaCost = take(&mut f, "Cost")?.parse()?;
    if cost.x_symbols > 0 {
        return Err("unsupported variable discard activation".into());
    }
    done(&f)?;
    Ok(cost)
}

pub(crate) fn compile(
    static_rule: &str,
    printed: &str,
    vars: &HashMap<&str, &str>,
) -> Result<ManaCost, String> {
    let mut f = fields(static_rule)?;
    for (name, value) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Self"),
        ("EffectZone", "Battlefield"),
        ("GainTextOf", "TopOfGraveyard.Creature"),
    ] {
        expect(&mut f, name, value)?;
    }
    let gained = vars
        .get(take(&mut f, "GainTextAbilities")?)
        .ok_or("missing ability retained by text effect")?;
    f.remove("Description");
    done(&f)?;
    let printed = discard(printed)?;
    if printed != discard(gained)? {
        return Err("text effect changes discard payment".into());
    }
    Ok(printed)
}
