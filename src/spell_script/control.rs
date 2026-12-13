use super::{done, expect, fields, take};
use crate::game::{
    Effect, LibrarySelection,
    artifact_attachments::EquipTiming,
    control::{Gain, Pump},
};
use std::collections::HashMap;

pub(crate) enum FlashPermission {
    All,
    Attachments,
    Equip(EquipTiming),
}

pub(crate) fn flash(line: &str) -> Result<FlashPermission, String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "CastWithFlash")?;
    expect(&mut f, "Caster", "You")?;
    let scope = match take(&mut f, "ValidSA")? {
        "Spell" => match take(&mut f, "ValidCard")? {
            "Card" => FlashPermission::All,
            "Card.Aura,Card.Equipment" | "Card.Equipment,Card.Aura" => FlashPermission::Attachments,
            _ => return Err("unsupported flash spell filter".into()),
        },
        "Activated.Equip" => FlashPermission::Equip(match f.remove("Condition") {
            None => EquipTiming::AnyTurn,
            Some("PlayerTurn") => EquipTiming::ControllerTurn,
            _ => return Err("unsupported equip timing condition".into()),
        }),
        _ => return Err("unsupported ValidSA".into()),
    };
    f.remove("Description");
    done(&f)?;
    Ok(scope)
}

pub(crate) fn aura(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Enchanted"),
        ("GainControl", "You"),
    ] {
        expect(&mut f, k, v)?;
    }
    if f.contains_key("Affected") {
        expect(&mut f, "Affected", "Permanent")?;
    }
    f.remove("Description");
    done(&f)
}

fn flag(f: &mut HashMap<&str, &str>, key: &str, value: &str) -> Result<bool, String> {
    match f.remove(key) {
        None => Ok(false),
        Some(v) if v == value => Ok(true),
        _ => Err(format!("unsupported {key} in control spell")),
    }
}

pub(super) fn spell<'a>(
    mut f: HashMap<&'a str, &'a str>,
    untap_first: bool,
    mut next: Option<&'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Vec<Effect<'a>>, String> {
    let subject = take(&mut f, "ValidTgts")?;
    if !matches!(
        subject,
        "Creature"
            | "Creature.OppCtrl"
            | "Artifact"
            | "Artifact,Creature"
            | "Artifact,Creature,Enchantment"
            | "Creature,Vehicle"
            | "Permanent"
            | "Creature.cmcLE3"
            | "Creature.powerLE2"
            | "Creature.powerLE4"
    ) {
        return Err("unsupported control target".into());
    }
    f.remove("TgtPrompt");
    if untap_first {
        done(&f)?;
        f = fields(
            next.and_then(|k| vars.get(k))
                .ok_or("missing control after untap")?,
        )?;
        expect(&mut f, "DB", "GainControl")?;
        expect(&mut f, "Defined", "Targeted")?;
        next = f.remove("SubAbility");
    }
    let untap = flag(&mut f, "Untap", "True")? || untap_first;
    let mut rule = Gain {
        subject,
        until_end: flag(&mut f, "LoseControl", "EOT")?,
        untap,
        haste: flag(&mut f, "AddKWs", "Haste")?,
        pump: None,
        counters: 0,
    };
    done(&f)?;
    if rule.haste && !rule.until_end {
        return Err("unsupported lasting haste from control spell".into());
    }
    let mut follow = None;
    if let Some(key) = next {
        let mut action = fields(vars.get(key).ok_or("missing control follow-up")?)?;
        match take(&mut action, "DB")? {
            "PutCounter" => {
                expect(&mut action, "Defined", "Targeted")?;
                expect(&mut action, "CounterType", "P1P1")?;
                rule.counters = action
                    .remove("CounterNum")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "invalid counter amount")?;
            }
            "Pump" => {
                expect(&mut action, "Defined", "Targeted")?;
                let condition = if let Some(check) = action.remove("ConditionCheckSVar") {
                    if vars.get(check).copied() != Some("Count$CastTotalManaSpent Treasure") {
                        return Err("unsupported control pump condition".into());
                    }
                    Some(super::treasure_spent_condition(
                        action.remove("ConditionSVarCompare").unwrap_or("GE1"),
                    )?)
                } else {
                    None
                };
                let power = action
                    .remove("NumAtt")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "invalid power bonus")?;
                let toughness = action
                    .remove("NumDef")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "invalid toughness bonus")?;
                let keywords = action
                    .remove("KW")
                    .map(super::temporary_pump_keywords)
                    .transpose()?
                    .unwrap_or_default();
                rule.pump = Some(Pump {
                    condition,
                    keywords,
                    power,
                    toughness,
                });
            }
            "Scry" => {
                follow = Some(Effect::SelectLibrary(LibrarySelection::Scry(
                    action
                        .remove("ScryNum")
                        .unwrap_or("1")
                        .parse()
                        .map_err(|_| "invalid scry count")?,
                )));
            }
            "Effect" => {
                super::land_untap_lock(&mut action, vars)?;
                follow = Some(Effect::SkipControlledLandUntap);
            }
            _ => return Err("unsupported control follow-up".into()),
        }
        done(&action)?;
    }
    let mut effects = vec![Effect::GainControl(rule)];
    effects.extend(follow);
    Ok(effects)
}
