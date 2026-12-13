use super::{done, expect, fields, take};
use crate::game::batch_entry::TargetPump;
use std::collections::HashMap;

fn static_fields(line: &str) -> Result<HashMap<&str, &str>, String> {
    let mut rule = fields(line)?;
    rule.remove("Description");
    Ok(rule)
}

pub(crate) fn lattice_rule(
    line: &str,
    rules: &mut crate::game::artifact_attachments::LatticeRules,
) -> Result<bool, String> {
    let rule = if crate::ability::field(line, "Affected") == Some("Permanent")
        && crate::ability::field(line, "AddType") == Some("Artifact")
    {
        let mut f = static_fields(line)?;
        expect(&mut f, "Mode", "Continuous")?;
        expect(&mut f, "Affected", "Permanent")?;
        expect(&mut f, "AddType", "Artifact")?;
        done(&f)?;
        &mut rules.artifacts
    } else if crate::ability::field(line, "Affected") == Some("Card")
        && crate::ability::field(line, "SetColor") == Some("Colorless")
    {
        let mut f = static_fields(line)?;
        expect(&mut f, "Mode", "Continuous")?;
        expect(&mut f, "Affected", "Card")?;
        expect(&mut f, "AffectedZone", "All")?;
        expect(&mut f, "SetColor", "Colorless")?;
        done(&f)?;
        &mut rules.colorless
    } else if crate::ability::field(line, "ManaConversion") == Some("AnyType->AnyColor")
        && crate::ability::field(line, "Affected").is_none()
        && crate::ability::field(line, "ValidPlayer").is_none()
    {
        let mut f = static_fields(line)?;
        expect(&mut f, "Mode", "ManaConvert")?;
        expect(&mut f, "ManaConversion", "AnyType->AnyColor")?;
        done(&f)?;
        &mut rules.mana
    } else {
        return Ok(false);
    };
    if std::mem::replace(rule, true) {
        return Err("duplicate artifact layer effect".into());
    }
    Ok(true)
}

pub(crate) fn convert_artifacts(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut rule = static_fields(line)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("Affected", "Artifact.nonCreature+nonEquipment"),
        (
            "AddKeyword",
            "Equip:X:::XAlternative$ Number$ConvertedManaCost",
        ),
        ("AddType", "Equipment"),
        ("RemoveArtifactTypes", "True"),
    ] {
        expect(&mut rule, key, value)?;
    }
    let mut bonus = static_fields(
        vars.get(take(&mut rule, "AddStaticAbility")?)
            .ok_or("missing generated equipment bonus")?,
    )?;
    done(&rule)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Equipped"),
        ("Affected", "Creature"),
        ("AddPower", "ConvertedManaCost"),
    ] {
        expect(&mut bonus, key, value)?;
    }
    done(&bonus)
}

pub(crate) fn fortified_indestructible(line: &str) -> Result<(), String> {
    let mut rule = static_fields(line)?;
    expect(&mut rule, "Mode", "Continuous")?;
    expect(&mut rule, "Affected", "Land.FortifiedBy")?;
    expect(&mut rule, "AddKeyword", "Indestructible")?;
    done(&rule)
}

pub(crate) fn fortified_tap(line: &str, vars: &HashMap<&str, &str>) -> Result<TargetPump, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "Taps")?;
    expect(&mut trigger, "ValidCard", "Land.FortifiedBy")?;
    let mut effect = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing fortified land tap effect")?,
    )?;
    done(&trigger)?;
    expect(&mut effect, "DB", "Pump")?;
    expect(&mut effect, "ValidTgts", "Creature")?;
    let power = take(&mut effect, "NumAtt")?
        .parse()
        .map_err(|_| "invalid power change")?;
    let toughness = take(&mut effect, "NumDef")?
        .parse()
        .map_err(|_| "invalid toughness change")?;
    done(&effect)?;
    Ok(TargetPump {
        power,
        toughness,
        ..Default::default()
    })
}
