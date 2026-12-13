//! Parse the linked replacement, its finite capacity and the conditions that remove it.
use super::{done, expect, fields, take};
use crate::game::split_damage::{Ability, Limit, Targets};
use std::collections::HashMap;

pub(crate) fn ability<'a>(
    line: &'a str,
    vars: &HashMap<&'a str, &'a str>,
) -> Result<Ability<'a>, String> {
    let linked = |key: &str| fields(vars.get(key).ok_or("missing damage redirection clause")?);
    let mut a = fields(line)?;
    a.remove("TgtPrompt");
    let name = a.remove("Name");
    let (mana, tap) = match take(&mut a, "Cost")? {
        "T" => (crate::mana::ManaCost::default(), true),
        other => (other.parse::<crate::mana::ManaCost>()?, false),
    };
    if mana.x_symbols > 0 {
        return Err("unsupported redirection mana cost".into());
    }
    let (targets, mut replacement, from, to) = match take(&mut a, "AB")? {
        "Effect" => {
            let (targets, from) = match take(&mut a, "ValidTgts")? {
                scope @ ("Creature.YouCtrl" | "Creature") => {
                    expect(&mut a, "Duration", "UntilHostLeavesPlayOrEOT")?;
                    (
                        Targets::FromHost {
                            own_destination: scope == "Creature.YouCtrl",
                        },
                        "Creature.EffectSource",
                    )
                }
                "Any" => (Targets::HostOrController, "Creature.EffectSource,You"),
                _ => return Err("unsupported redirection targets".into()),
            };
            expect(&mut a, "RememberObjects", "Targeted")?;
            expect(&mut a, "ExileOnMoved", "Battlefield")?;
            (
                targets,
                linked(take(&mut a, "ReplacementEffects")?)?,
                from,
                "Remembered",
            )
        }
        "Pump" => {
            expect(&mut a, "ValidTgts", "Creature.YouCtrl")?;
            a.remove("StackDescription");
            let mut effect = linked(take(&mut a, "SubAbility")?)?;
            effect.remove("TgtPrompt");
            for (k, v) in [
                ("DB", "Effect"),
                ("ValidTgts", "Creature"),
                ("TargetUnique", "True"),
                ("RememberObjects", "ParentTarget"),
                ("ImprintCards", "ThisTargetedCard"),
                ("ConditionDefined", "ParentTarget"),
                ("ConditionPresent", "Creature"),
                ("ConditionCompare", "GE1"),
            ] {
                expect(&mut effect, k, v)?;
            }
            let mut trigger = linked(take(&mut effect, "Triggers")?)?;
            for (k, v) in [
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.IsImprinted,Card.IsRemembered"),
                ("Static", "True"),
            ] {
                expect(&mut trigger, k, v)?;
            }
            let mut cleanup = linked(take(&mut trigger, "Execute")?)?;
            done(&trigger)?;
            for (k, v) in [
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
            ] {
                expect(&mut cleanup, k, v)?;
            }
            done(&cleanup)?;
            let replacement = linked(take(&mut effect, "ReplacementEffects")?)?;
            done(&effect)?;
            (
                Targets::TwoCreatures,
                replacement,
                "Creature.IsRemembered",
                "Imprinted",
            )
        }
        _ => return Err("unsupported damage redirection activation".into()),
    };
    done(&a)?;
    replacement.remove("Description");
    expect(&mut replacement, "Event", "DamageDone")?;
    expect(&mut replacement, "ValidTarget", from)?;
    expect(&mut replacement, "DamageTarget", to)?;
    let mut split = linked(take(&mut replacement, "ReplaceWith")?)?;
    done(&replacement)?;
    let limit = if targets == Targets::HostOrController {
        for (k, v) in [
            ("DB", "ReplaceEffect"),
            ("VarName", "Affected"),
            ("VarValue", "Remembered"),
            ("VarType", "GameEntity"),
        ] {
            expect(&mut split, k, v)?;
        }
        let mut cleanup = linked(take(&mut split, "SubAbility")?)?;
        for (k, v) in [
            ("DB", "ChangeZone"),
            ("Defined", "Self"),
            ("Origin", "Command"),
            ("Destination", "Exile"),
        ] {
            expect(&mut cleanup, k, v)?;
        }
        done(&cleanup)?;
        Limit::NextEvent
    } else {
        expect(&mut split, "DB", "ReplaceSplitDamage")?;
        expect(&mut split, "DamageTarget", to)?;
        Limit::Points(match split.remove("VarName") {
            None => 1,
            Some(var) => vars
                .get(var)
                .and_then(|v| v.strip_prefix("Number$"))
                .and_then(|v| v.parse::<u16>().ok())
                .filter(|n| *n > 0)
                .ok_or("unsupported damage redirection amount")?,
        })
    };
    done(&split)?;
    Ok(Ability {
        targets,
        limit,
        mana,
        tap,
        name,
    })
}
