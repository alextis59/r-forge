use super::{done, expect, fields, take};
use crate::game::{
    source_choice::{DamageFilter, Recipients, Rule},
    validity::source_filter_supported,
};
use std::collections::HashMap;

pub(super) fn compile<'a>(
    fields: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Rule<'a>, String> {
    let recipients = match fields.remove("Defined") {
        None | Some("You") => Recipients::Activator,
        Some("Opponent") => Recipients::Opponents,
        Some("Player") => Recipients::All,
        _ => return Err("unsupported source-choice player".into()),
    };
    let amount = fields
        .remove("Amount")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid source-choice count")?;
    let filter = fields.remove("Choices");
    if filter.is_some_and(|filter| !source_filter_supported(filter)) {
        return Err("unsupported source-choice filter".into());
    }
    let remember = match fields.remove("RememberChosen") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported source-choice memory".into()),
    };
    fields.remove("ChoiceTitle");
    let prevent_once = if let Some(effect) = fields.remove("SubAbility") {
        expect(fields, "AILogic", "NeedsPrevention")?;
        if recipients != Recipients::Activator || amount != 1 || remember {
            return Err("unsupported source prevention choices".into());
        }
        Some(compile_shield(filter, effect, vars)?)
    } else {
        None
    };
    Ok(Rule {
        recipients,
        amount,
        filter,
        remember,
        prevent_once,
    })
}

fn compile_shield(
    filter: Option<&str>,
    effect: &str,
    vars: &HashMap<&str, &str>,
) -> Result<DamageFilter, String> {
    let (shield, suffix) = match filter {
        Some("Artifact") => (DamageFilter::Artifact, "Artifact"),
        Some("Land") => (DamageFilter::Land, "Land"),
        Some("Card.WhiteSource") => (DamageFilter::Color(1), "WhiteSource"),
        Some("Card.BlueSource") => (DamageFilter::Color(2), "BlueSource"),
        Some("Card.BlackSource") => (DamageFilter::Color(4), "BlackSource"),
        Some("Card.RedSource") => (DamageFilter::Color(8), "RedSource"),
        Some("Card.GreenSource") => (DamageFilter::Color(16), "GreenSource"),
        _ => return Err("unsupported prevention-source filter".into()),
    };
    let linked = |name| fields(vars.get(name).ok_or("missing source-choice subability")?);
    let mut effect = linked(effect)?;
    for (key, value) in [
        ("DB", "Effect"),
        ("ConditionDefined", "ChosenCard"),
        ("ConditionPresent", "Card"),
        ("ConditionCompare", "GE1"),
    ] {
        expect(&mut effect, key, value)?;
    }
    let mut replacement = linked(take(&mut effect, "ReplacementEffects")?)?;
    let mut cleanup = linked(take(&mut effect, "SubAbility")?)?;
    done(&effect)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearChosenCard", "True")?;
    done(&cleanup)?;
    for (key, value) in [
        ("Event", "DamageDone"),
        ("ValidTarget", "You"),
        ("PreventionEffect", "True"),
    ] {
        expect(&mut replacement, key, value)?;
    }
    expect(
        &mut replacement,
        "ValidSource",
        &format!("Card.ChosenCardStrict+{suffix}"),
    )?;
    replacement.remove("Description");
    let mut exile = linked(take(&mut replacement, "ReplaceWith")?)?;
    done(&replacement)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Command"),
        ("Destination", "Exile"),
    ] {
        expect(&mut exile, key, value)?;
    }
    done(&exile)?;
    Ok(shield)
}
