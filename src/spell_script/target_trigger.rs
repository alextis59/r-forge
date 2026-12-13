use super::{done, expect, fields, take};
use crate::game::{
    Destination,
    target_trigger::{Cause, Effect, Rule},
};
use std::collections::HashMap;

pub(crate) fn heroic(trigger: &str, vars: &HashMap<&str, &str>) -> Result<Rule, String> {
    let mut trigger = fields(trigger)?;
    for (field, value) in [
        ("Mode", "SpellCast"),
        ("ValidActivatingPlayer", "You"),
        ("TargetsValid", "Card.Self"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let key = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(vars.get(key).ok_or("missing heroic effect")?)?;
    expect(&mut action, "DB", "PutCounter")?;
    expect(&mut action, "Defined", "Self")?;
    expect(&mut action, "CounterType", "P1P1")?;
    let count = action
        .remove("CounterNum")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid heroic counter amount")?;
    done(&action)?;
    Ok(Rule {
        cause: Cause::ControllerCast,
        effect: Effect::Counters(count),
    })
}

pub(crate) fn compile(trigger: &str, vars: &HashMap<&str, &str>) -> Result<Rule, String> {
    let num = |raw: &str| {
        raw.parse::<u16>()
            .map_err(|_| "invalid amount for targeting trigger")
    };
    let mut trigger = fields(trigger)?;
    expect(&mut trigger, "Mode", "BecomesTarget")?;
    expect(&mut trigger, "ValidTarget", "Card.Self")?;
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let cause = match trigger.remove("ValidSource") {
        None | Some("SpellAbility") => Cause::Any,
        Some("Spell") => Cause::Spell,
        Some("Spell.YouCtrl") => Cause::ControllerSpell,
        Some("Spell.OppCtrl") => Cause::OpponentSpell,
        Some("Spell.Aura") => Cause::AuraSpell,
        Some("SpellAbility.OppCtrl") => Cause::OpponentSpellOrAbility,
        _ => return Err("unsupported cause of targeting trigger".into()),
    };
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing effect for targeting trigger")?,
    )?;
    let deciders = [
        trigger.remove("OptionalDecider"),
        action.remove("OptionalDecider"),
    ];
    if deciders.into_iter().flatten().any(|who| who != "You") {
        return Err("unsupported targeting trigger decision maker".into());
    }
    let optional = deciders.into_iter().any(|who| who.is_some());
    done(&trigger)?;
    let effect = match take(&mut action, "DB")? {
        "DealDamage" if !optional => {
            expect(&mut action, "Defined", "TriggeredSourceController")?;
            Effect::Damage(num(take(&mut action, "NumDmg")?)?)
        }
        "Draw" => {
            if action.contains_key("Defined") {
                expect(&mut action, "Defined", "You")?;
            }
            Effect::Draw {
                count: num(action.remove("NumCards").unwrap_or("1"))?,
                optional,
            }
        }
        "Sacrifice" if !optional => {
            if action.contains_key("ValidCard") {
                expect(&mut action, "ValidCard", "Card.Self")?;
            }
            if action.contains_key("SacValid") {
                expect(&mut action, "SacValid", "Self")?;
            }
            Effect::Sacrifice
        }
        "ChangeZone" if !optional => {
            expect(&mut action, "Defined", "Self")?;
            expect(&mut action, "Origin", "Battlefield")?;
            Effect::Move(match take(&mut action, "Destination")? {
                "Hand" => Destination::Hand,
                "Exile" => Destination::Exile,
                "Library" => {
                    expect(&mut action, "Shuffle", "True")?;
                    Destination::ShuffleIntoLibrary
                }
                _ => return Err("unsupported destination for targeting trigger".into()),
            })
        }
        _ => return Err("unsupported effect for targeting trigger".into()),
    };
    done(&action)?;
    Ok(Rule { cause, effect })
}
