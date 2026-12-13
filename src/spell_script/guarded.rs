use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(crate) fn discard_counter(line: &str, vars: &HashMap<&str, &str>) -> Result<bool, String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "Counter")?;
    expect(&mut f, "ValidTgts", "Card")?;
    expect(&mut f, "TargetType", "Spell")?;
    let cost = take(&mut f, "Cost")?;
    let filter = cost
        .strip_prefix("Discard<")
        .and_then(|s| s.strip_suffix('>'))
        .ok_or("unsupported counter cost")?;
    if !matches!(
        filter.split('/').collect::<Vec<_>>().as_slice(),
        ["1", "Card.cmcEQX"] | ["1", "Card.cmcEQX", _]
    ) || vars.get("X") != Some(&"Targeted$CardManaCost")
    {
        return Err("unsupported counter discard filter".into());
    }
    let guarded = match f.remove("AILogic") {
        Some("Never") => true,
        None => false,
        Some(_) => return Err("unsupported counter AI logic".into()),
    };
    f.remove("TgtPrompt");
    done(&f)?;
    Ok(guarded)
}

pub(crate) fn draw_to_hand_size(
    trigger: &str,
    action: &str,
    vars: &HashMap<&str, &str>,
) -> Result<u16, String> {
    let mut f = fields(trigger)?;
    expect(&mut f, "Mode", "SpellCast")?;
    expect(&mut f, "ValidCard", "Card.Self")?;
    take(&mut f, "Execute")?;
    let count = take(&mut f, "CheckSVar")?;
    let goal: u16 = take(&mut f, "SVarCompare")?
        .strip_prefix("LT")
        .ok_or("unsupported cast trigger condition")?
        .parse()
        .map_err(|_| "invalid hand size")?;
    done(&f)?;
    let mut draw = fields(action)?;
    expect(&mut draw, "DB", "Draw")?;
    expect(&mut draw, "Defined", "You")?;
    let amount = take(&mut draw, "NumCards")?;
    done(&draw)?;
    if vars.get(count) != Some(&"Count$ValidHand Card.YouOwn")
        || vars.get(amount).copied() != Some(format!("Number${goal}/Minus.{count}").as_str())
    {
        return Err("unsupported draw difference".into());
    }
    Ok(goal)
}

pub(crate) fn exile_on_cast(trigger: &str, action: &str) -> Result<u16, String> {
    let mut t = fields(trigger)?;
    expect(&mut t, "Mode", "SpellCast")?;
    expect(&mut t, "ValidCard", "Card.Self")?;
    take(&mut t, "Execute")?;
    done(&t)?;
    let mut a = fields(action)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("ValidTgts", "Permanent"),
        ("Origin", "Battlefield"),
        ("Destination", "Exile"),
    ] {
        expect(&mut a, k, v)?;
    }
    let min = take(&mut a, "TargetMin")?;
    expect(&mut a, "TargetMax", min)?;
    done(&a)?;
    min.parse()
        .map_err(|_| "invalid cast trigger target count".into())
}
