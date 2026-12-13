use super::{done, expect, fields, take};
use crate::mana::ManaCost;
use std::collections::HashMap;

pub(crate) const GRAVEYARD_ENCHANT: &str =
    "Enchant:Creature.inZoneGraveyard:creature card in a graveyard";

pub(crate) fn sticker_reanimation(first: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut next = first;
    for (api, parameters) in [
        (
            "ChangeZone",
            &[
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Creature.YouOwn"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("Mandatory", "True"),
                ("RememberChanged", "True"),
            ][..],
        ),
        (
            "Animate",
            &[
                ("Defined", "Self"),
                ("Types", "Aura"),
                ("Duration", "Permanent"),
                (
                    "Keywords",
                    "Enchant:Creature.IsRemembered:creature put onto the battlefield with CARDNAME",
                ),
            ][..],
        ),
        ("Attach", &[("Defined", "Remembered")][..]),
        (
            "DelayedTrigger",
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.Self"),
                ("Origin", "Battlefield"),
                ("RememberObjects", "RememberedLKI"),
            ][..],
        ),
        (
            "SacrificeAll",
            &[("Defined", "DelayTriggerRememberedLKI")][..],
        ),
    ] {
        let mut action = fields(
            vars.get(next)
                .ok_or("missing linked sticker reanimation effect")?,
        )?;
        expect(&mut action, "DB", api)?;
        for &(key, value) in parameters {
            expect(&mut action, key, value)?;
        }
        match api {
            "ChangeZone" => {
                action.remove("SelectPrompt");
                next = take(&mut action, "SubAbility")?;
            }
            "DelayedTrigger" => {
                next = take(&mut action, "Execute")?;
            }
            "SacrificeAll" => {}
            _ => {
                next = take(&mut action, "SubAbility")?;
            }
        }
        done(&action)?;
    }
    Ok(())
}

pub(crate) fn sticker_aura_cleanup(script: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut trigger = fields(script)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Any"),
        ("ValidCard", "Card.Self"),
        ("Static", "True"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut effect = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing sticker Aura cleanup")?,
    )?;
    done(&trigger)?;
    expect(&mut effect, "DB", "Cleanup")?;
    expect(&mut effect, "ClearRemembered", "True")?;
    done(&effect)
}

/// Check each link of the entry ability, including the object remembered by the delayed trigger.
pub(crate) fn reanimate_trigger(trigger: &str, vars: &HashMap<&str, &str>) -> Result<bool, String> {
    let mut f = fields(trigger)?;
    expect(&mut f, "Mode", "ChangesZone")?;
    expect(&mut f, "ValidCard", "Card.Self")?;
    let mut next = take(&mut f, "Execute")?;
    let cleanup = f.get("Origin") == Some(&"Battlefield");
    if cleanup {
        expect(&mut f, "Origin", "Battlefield")?;
        expect(&mut f, "Destination", "Any")?;
        expect(&mut f, "Static", "True")?;
    } else {
        expect(&mut f, "Origin", "Any")?;
        expect(&mut f, "Destination", "Battlefield")?;
        expect(&mut f, "IsPresent", "Card.StrictlySelf")?;
    }
    done(&f)?;
    let stages: &[(&str, &[(&str, &str)])] = if cleanup {
        &[("Cleanup", &[("ClearRemembered", "True")])]
    } else {
        &[
            (
                "ChangeZone",
                &[
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("Defined", "Enchanted"),
                    ("RememberChanged", "True"),
                    ("GainControl", "True"),
                ],
            ),
            (
                "Animate",
                &[
                    ("Defined", "Self"),
                    (
                        "Keywords",
                        "Enchant:Creature.IsRemembered:creature put onto the battlefield with CARDNAME",
                    ),
                    ("RemoveKeywords", GRAVEYARD_ENCHANT),
                    ("Duration", "Permanent"),
                ],
            ),
            ("Attach", &[("Defined", "Remembered")]),
            (
                "DelayedTrigger",
                &[
                    ("Mode", "ChangesZone"),
                    ("ValidCard", "Card.Self"),
                    ("Origin", "Battlefield"),
                    ("RememberObjects", "RememberedLKI"),
                ],
            ),
            ("SacrificeAll", &[("Defined", "DelayTriggerRememberedLKI")]),
        ]
    };
    for (i, &(api, parameters)) in stages.iter().enumerate() {
        let mut action = fields(vars.get(next).ok_or("missing graveyard Aura action")?)?;
        expect(&mut action, "DB", api)?;
        for &(key, value) in parameters {
            expect(&mut action, key, value)?;
        }
        if i + 1 < stages.len() {
            next = take(
                &mut action,
                if api == "DelayedTrigger" {
                    "Execute"
                } else {
                    "SubAbility"
                },
            )?;
        }
        done(&action)?;
    }
    Ok(!cleanup)
}

/// Whether the continuous bonus applies only while the host is a creature.
pub(crate) fn bonus(line: &str) -> Result<(bool, crate::game::aura::Bonus), String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "Continuous")?;
    expect(&mut f, "AffectedDefined", "Enchanted")?;
    let creatures_only = match f.remove("Affected") {
        Some("Creature") => true,
        None | Some("Permanent" | "Card") => false,
        _ => return Err("unsupported enchanted permanent filter".into()),
    };
    let mut grant = crate::game::aura::Bonus::default();
    for (key, stat) in [
        ("AddPower", &mut grant.power),
        ("AddToughness", &mut grant.toughness),
    ] {
        if let Some(value) = f.remove(key) {
            *stat = value
                .parse()
                .map_err(|_| "variable enchanted creature stats")?;
        }
    }
    if let Some(keywords) = f.remove("AddKeyword") {
        for keyword in keywords.split(" & ") {
            match keyword {
                "Lifelink" => grant.lifelink = true,
                "Indestructible" => grant.indestructible = true,
                "Flying" => grant.flying = true,
                "Flanking" => {
                    grant.flanking = grant
                        .flanking
                        .checked_add(1)
                        .ok_or("too many flanking grants")?
                }
                "Trample" => grant.trample = true,
                "First Strike" | "First strike" => grant.first_strike = true,
                "Double Strike" | "Double strike" => grant.double_strike = true,
                _ => return Err(format!("unsupported enchanted keyword {keyword}")),
            }
        }
    }
    f.remove("Description");
    done(&f)?;
    Ok((creatures_only, grant))
}

pub(crate) fn name_sticker_bonus(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::aura::NameStickerBonus, String> {
    use crate::game::aura::{Bonus, NameStickerBonus};
    let mut fields = fields(script)?;
    expect(&mut fields, "Mode", "Continuous")?;
    expect(&mut fields, "AffectedDefined", "Enchanted")?;
    expect(&mut fields, "Affected", "Creature")?;
    let (name, modifies_power) = match (fields.remove("AddPower"), fields.remove("AddToughness")) {
        (Some(name), None) => (name, true),
        (None, Some(name)) => (name, false),
        _ => return Err("expected one enchanted name sticker stat".into()),
    };
    let (kind, expression) = vars
        .get(name)
        .and_then(|n| n.strip_prefix("Count$CardStickers."))
        .and_then(|n| n.split_once('.'))
        .ok_or("unsupported enchanted sticker stat")?;
    let (letters, multiplier) = expression.split_once('/').unwrap_or((expression, ""));
    let letters = letters
        .parse()
        .map_err(|_| "invalid name sticker letter threshold")?;
    let multiplier = match multiplier {
        "Twice" => 2,
        "" => 1,
        _ => return Err("unsupported enchanted sticker stat multiplier".into()),
    };
    let (minimum, maximum) = match kind {
        "NameMinLetters" => (letters, usize::MAX),
        "NameMaxLetters" => (0, letters),
        _ => return Err("unsupported name sticker letter filter".into()),
    };
    fields.remove("Description");
    done(&fields)?;
    Ok(NameStickerBonus {
        minimum,
        maximum,
        per_sticker: Bonus {
            power: if modifies_power { multiplier } else { 0 },
            toughness: if modifies_power { 0 } else { multiplier },
            ..Bonus::default()
        },
    })
}

pub(crate) fn prevent_untap(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Event", "Untap"),
        ("ActiveZones", "Battlefield"),
        ("ValidCard", "Permanent.EnchantedBy"),
        ("ValidStepTurnToController", "You"),
        ("Layer", "CantHappen"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn prevent_beam(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "CantBeBeamedUp")?;
    expect(&mut f, "ValidCard", "Permanent.EnchantedBy")?;
    expect(&mut f, "Secondary", "True")?;
    done(&f)
}
pub(crate) fn tap_on_entry(line: &str, vars: &HashMap<&str, &str>) -> Result<ManaCost, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut action = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing Aura trigger action")?,
    )?;
    done(&f)?;
    expect(&mut action, "AB", "Tap")?;
    expect(&mut action, "Defined", "Enchanted")?;
    let fee: ManaCost = take(&mut action, "Cost")?.parse()?;
    done(&action)?;
    if fee.x_symbols != 0 {
        return Err("variable Aura trigger cost".into());
    }
    Ok(fee)
}

pub(crate) fn combat_restriction(line: &str) -> Option<crate::game::aura::Bonus> {
    let mode = crate::ability::field(line, "Mode")?;
    let mut f = fields(line).ok()?;
    f.remove("Mode");
    let mut bonus = crate::game::aura::Bonus::default();
    match mode {
        "MustAttack" => {
            expect(&mut f, "ValidCreature", "Creature.EnchantedBy").ok()?;
            bonus.must_attack = true;
        }
        "CantAttack" | "CantBlock" | "CantAttack,CantBlock" | "CantBlock,CantAttack" => {
            expect(&mut f, "ValidCard", "Creature.EnchantedBy").ok()?;
            bonus.cant_attack = mode.contains("CantAttack");
            bonus.cant_block = mode.contains("CantBlock");
        }
        _ => return None,
    }
    f.remove("Description");
    if f.remove("Secondary").is_some_and(|s| s != "True") {
        return None;
    }
    done(&f).ok()?;
    Some(bonus)
}
pub(crate) fn granted_board_ability<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::board_ability::Ability<'a>, String> {
    let mut rule = fields(line)?;
    for (field, value) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Enchanted"),
        ("Affected", "Creature"),
    ] {
        expect(&mut rule, field, value)?;
    }
    let ability = vars
        .get(take(&mut rule, "AddAbility")?)
        .ok_or("missing ability granted by Aura")?;
    rule.remove("Description");
    done(&rule)?;
    let compiled = super::board_ability::compile(ability)?;
    if compiled.effect != crate::game::board_ability::Effect::CopySourceUntilEndStep {
        return Err("unsupported ability granted by Aura".into());
    }
    Ok(compiled)
}
