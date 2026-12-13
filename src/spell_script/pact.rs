//! Read the linked damage replacement, life gain, cleanup and delayed upkeep of Intervention Pact.
use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(super) fn prevention<'a>(
    mut choose: HashMap<&str, &'a str>,
    next: Option<&str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<&'a str, String> {
    expect(&mut choose, "Choices", "Card,Emblem")?;
    expect(&mut choose, "AILogic", "NeedsPrevention")?;
    done(&choose)?;
    let read = |key: &str| {
        fields(
            vars.get(key)
                .ok_or_else(|| format!("missing Pact effect {key}"))?,
        )
    };
    let mut effect = read(next.ok_or("missing prevention effect")?)?;
    for (k, v) in [
        ("DB", "Effect"),
        ("ConditionDefined", "ChosenCard"),
        ("ConditionPresent", "Card,Emblem"),
    ] {
        expect(&mut effect, k, v)?;
    }
    let mut replacement = read(take(&mut effect, "ReplacementEffects")?)?;
    let delayed = take(&mut effect, "SubAbility")?;
    done(&effect)?;
    for (k, v) in [
        ("Event", "DamageDone"),
        ("ValidSource", "Card.ChosenCardStrict,Emblem.ChosenCard"),
        ("ValidTarget", "You"),
        ("PreventionEffect", "True"),
    ] {
        expect(&mut replacement, k, v)?;
    }
    replacement.remove("Description");
    let mut gain = read(take(&mut replacement, "ReplaceWith")?)?;
    done(&replacement)?;
    expect(&mut gain, "DB", "GainLife")?;
    expect(&mut gain, "Defined", "You")?;
    if vars.get(take(&mut gain, "LifeAmount")?) != Some(&"ReplaceCount$DamageAmount") {
        return Err("unsupported prevented life amount".into());
    }
    let mut cleanup = read(take(&mut gain, "SubAbility")?)?;
    done(&gain)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Command"),
        ("Destination", "Exile"),
    ] {
        expect(&mut cleanup, k, v)?;
    }
    done(&cleanup)?;
    Ok(delayed)
}
