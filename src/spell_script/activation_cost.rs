use super::{done, expect, fields, take};
use crate::game::activation_cost::{Amount, Controller, Rule};
use std::collections::HashMap;

pub(crate) fn reduction<'a>(
    script: &'a str,
    vars: &HashMap<&str, &str>,
    aura: bool,
) -> Result<Option<Rule<'a>>, String> {
    let field = |key| crate::ability::field(script, key);
    if field("Mode") != Some("ReduceCost") || field("Type") != Some("Ability") {
        return Ok(None);
    }
    let mut fields = fields(script)?;
    expect(&mut fields, "Mode", "ReduceCost")?;
    expect(&mut fields, "Type", "Ability")?;
    if fields.contains_key("AffectedZone") {
        expect(&mut fields, "AffectedZone", "Battlefield")?;
    }
    let valid = take(&mut fields, "ValidCard")?;
    let (kind, qualifier) = valid.split_once('.').unwrap_or((valid, ""));
    let kind =
        crate::game::validity::type_name(kind).ok_or("unsupported ability discount card type")?;
    let (controller, token_only) = match qualifier {
        "" => (Controller::Any, false),
        "YouCtrl" => (Controller::Same, false),
        "token+YouCtrl" => (Controller::Same, true),
        "EnchantedBy" if aura => (Controller::Enchanted, false),
        _ => return Err("unsupported ability discount subject".into()),
    };
    let amount = match take(&mut fields, "Amount")? {
        "X" if vars.get("X") == Some(&"Count$CardPower") => Amount::SourcePower,
        literal => Amount::Fixed(
            literal
                .parse()
                .map_err(|_| "unsupported ability discount amount")?,
        ),
    };
    let leaves_one = match fields.remove("MinMana") {
        None | Some("0") => false,
        Some("1") => true,
        _ => return Err("unsupported ability discount minimum mana".into()),
    };
    fields.remove("Description");
    done(&fields)?;
    Ok(Some(Rule {
        kind,
        controller,
        token_only,
        amount,
        leaves_one,
    }))
}
