use super::{done, expect, fields, take, token_effect};
use std::collections::HashMap;

pub(crate) fn look(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("Affected", "Card.TopLibrary+YouCtrl"),
        ("AffectedZone", "Library"),
        ("MayLookAt", "You"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    done(&f)
}
pub(crate) fn play(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        (
            "Affected",
            "Artifact.TopLibrary+YouCtrl+nonLand,Card.TopLibrary+Colorless+YouCtrl+nonLand",
        ),
        ("AffectedZone", "Library"),
        ("MayPlay", "True"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    done(&f)
}
pub(crate) fn exile(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "Dig"),
        ("Cost", "T PayLife<1>"),
        ("Defined", "You"),
        ("DigNum", "1"),
        ("ChangeNum", "All"),
        ("DestinationZone", "Exile"),
    ] {
        expect(&mut f, k, v)?;
    }
    done(&f)
}
pub(crate) fn rearrange(line: &str) -> Result<(crate::mana::ManaCost, u16), String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "RearrangeTopOfLibrary")?;
    expect(&mut f, "Defined", "You")?;
    let cost: crate::mana::ManaCost = take(&mut f, "Cost")?.parse()?;
    if cost.x_symbols > 0 {
        return Err("variable rearrange activation".into());
    }
    let n = take(&mut f, "NumCards")?
        .parse()
        .map_err(|_| "unsupported rearrange count")?;
    f.remove("AIRespondsToOwnAbility");
    done(&f)?;
    Ok((cost, n))
}
pub(crate) fn draw(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "Draw"),
        ("Cost", "T"),
        ("Defined", "You"),
        ("NumCards", "1"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("AILogic");
    let mut ret = fields(
        vars.get(take(&mut f, "SubAbility")?)
            .ok_or("missing top return")?,
    )?;
    done(&f)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Battlefield"),
        ("Destination", "Library"),
        ("LibraryPosition", "0"),
    ] {
        expect(&mut ret, k, v)?;
    }
    done(&ret)
}
pub(crate) fn cast_token<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
    valid_card: &str,
) -> Result<crate::game::TokenEffect<'a>, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "SpellCast"),
        ("ValidCard", valid_card),
        ("ValidActivatingPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut effect = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing cast token effect")?,
    )?;
    done(&f)?;
    expect(&mut effect, "DB", "Token")?;
    let t = token_effect(&mut effect, vars)?;
    done(&effect)?;
    Ok(t)
}
