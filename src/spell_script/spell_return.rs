use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(crate) fn grants_lifelink(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("AddKeyword", "Lifelink"),
        ("Affected", "Instant.YouCtrl,Sorcery.YouCtrl"),
        ("AffectedZone", "Stack"),
    ] {
        expect(&mut f, key, value)?;
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn activation(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::mana::ManaCost, String> {
    let mut a = fields(line)?;
    expect(&mut a, "AB", "Effect")?;
    let cost: crate::mana::ManaCost = take(&mut a, "Cost")?.parse()?;
    if cost.x_symbols > 0 {
        return Err("unsupported next-spell return cost".into());
    }
    let linked = |key: &str| fields(vars.get(key).ok_or("missing next-spell return clause")?);
    let mut trigger = linked(take(&mut a, "Triggers")?)?;
    done(&a)?;
    for (k, v) in [
        ("Mode", "SpellCast"),
        (
            "ValidCard",
            "Sorcery.YouOwn+wasCastFromYourHand,Instant.YouOwn+wasCastFromYourHand",
        ),
        ("ValidActivatingPlayer", "You"),
        ("Static", "True"),
    ] {
        expect(&mut trigger, k, v)?;
    }
    let mut effect = linked(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    expect(&mut effect, "DB", "Effect")?;
    expect(&mut effect, "RememberObjects", "TriggeredCard")?;
    let mut replacement = linked(take(&mut effect, "ReplacementEffects")?)?;
    let cleanup = take(&mut effect, "SubAbility")?;
    done(&effect)?;
    for (k, v) in [
        ("Event", "Moved"),
        ("ValidCard", "Card.IsRemembered"),
        ("Origin", "Stack"),
        ("Destination", "Graveyard"),
        ("Fizzle", "False"),
    ] {
        expect(&mut replacement, k, v)?;
    }
    replacement.remove("Description");
    let mut change = linked(take(&mut replacement, "ReplaceWith")?)?;
    done(&replacement)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Defined", "Remembered"),
        ("Origin", "Stack"),
        ("Destination", "Hand"),
        ("SubAbility", cleanup),
    ] {
        expect(&mut change, k, v)?;
    }
    done(&change)?;
    let mut end = linked(cleanup)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Command"),
        ("Destination", "Exile"),
    ] {
        expect(&mut end, k, v)?;
    }
    done(&end)?;
    Ok(cost)
}
