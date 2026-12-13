use super::{done, expect, fields, take};
use crate::game::attachment_transfer::{Items, RecipientRule, Rule};
use std::collections::HashMap;

pub(crate) fn token_attachment(keyword: &str) -> Option<crate::game::EntryTrigger<'static>> {
    use crate::game::{EntryAction, EntrySubject, EntryTrigger, TokenCount, TokenEffect};
    let script = match keyword {
        "Living Weapon" => "b_0_0_phyrexian_germ",
        "For Mirrodin" => "r_2_2_rebel",
        "Job select" => "c_1_1_hero",
        _ => return None,
    };
    Some(EntryTrigger {
        subject: EntrySubject::This,
        required_cast_mana: None,
        needs_no_tapped_lands: false,
        action: EntryAction::EquipNewToken(TokenEffect {
            script,
            count: TokenCount::Fixed(1),
            opponent: false,
            tapped: false,
        }),
        optional_life: false,
        optional: false,
        group: false,
        activation_limit: None,
        from_graveyard: false,
        entering_controller_land_count: None,
    })
}

pub(crate) fn first_equip_free(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::artifact_attachments::FirstEquip, String> {
    use crate::game::artifact_attachments::FirstEquip;
    let mut f = fields(line)?;
    for (key, value) in [
        ("Mode", "AlternativeCost"),
        ("ValidSA", "Activated.Equip"),
        ("ValidPlayer", "You"),
        ("Cost", "0"),
    ] {
        expect(&mut f, key, value)?;
    }
    let count = take(&mut f, "CheckSVar")?;
    if vars.get(count) != Some(&"Count$ThisTurnActivated_Activated.Equip+YouCtrl")
        || !matches!(take(&mut f, "SVarCompare")?, "LT1" | "EQ0")
    {
        return Err("unsupported first equip activation count".into());
    }
    let condition = match f.remove("Condition") {
        None => FirstEquip::AnyTurn,
        Some("PlayerTurn") => FirstEquip::ControllerTurn,
        Some("EnduringStory") => FirstEquip::EnduringStory,
        _ => return Err("unsupported first equip condition".into()),
    };
    f.remove("Description");
    done(&f)?;
    Ok(condition)
}

pub(super) fn entry_transfer<'a>(
    f: &mut HashMap<&str, &'a str>,
    optional: bool,
) -> Result<Rule<'a>, String> {
    let (items, recipient) = match (f.remove("Object"), f.remove("Defined")) {
        (None | Some("Self"), Some("TriggeredCardLKICopy")) => {
            (Items::Source, RecipientRule::Entrant)
        }
        (Some(object), None | Some("Self")) => {
            let items = transfer_items(f, object)?;
            (items, RecipientRule::Source)
        }
        _ => return Err("unsupported attachment transfer participants".into()),
    };
    Ok(Rule {
        items,
        recipient,
        optional,
    })
}

fn transfer_items<'a>(
    f: &mut HashMap<&str, &'a str>,
    object: &'a str,
) -> Result<Items<'a>, String> {
    let valid = object
        .strip_prefix("Valid ")
        .ok_or("unsupported attachment transfer items")?;
    if !valid
        .split(',')
        .all(|clause| matches!(clause.split('.').next(), Some("Equipment" | "Aura")))
        || !crate::game::validity::battlefield_filter_supported(valid)
    {
        return Err("unsupported attachment transfer filter".into());
    }
    match f.remove("Optional") {
        Some("True" | "False") => Ok(Items::Choose(valid)),
        None => Ok(Items::All(valid)),
        _ => Err("unsupported attachment selection".into()),
    }
}

pub(crate) fn combat_attachment_transfer<'a>(
    trigger: &str,
    action: &'a str,
) -> Result<Rule<'a>, String> {
    let mut t = fields(trigger)?;
    for (field, value) in [
        ("Mode", "Phase"),
        ("Phase", "BeginCombat"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut t, field, value)?;
    }
    take(&mut t, "Execute")?;
    let optional = t.contains_key("OptionalDecider");
    if optional {
        expect(&mut t, "OptionalDecider", "You")?;
    }
    done(&t)?;

    let mut f = fields(action)?;
    expect(&mut f, "DB", "Attach")?;
    expect(&mut f, "Defined", "Targeted")?;
    let object = take(&mut f, "Object")?;
    let items = transfer_items(&mut f, object)?;
    let valid = take(&mut f, "ValidTgts")?;
    let (permanent, player) = valid
        .strip_suffix(",Player")
        .or_else(|| valid.strip_prefix("Player,"))
        .map_or((valid, false), |valid| (valid, true));
    if !crate::game::validity::battlefield_filter_supported(permanent)
        || f.remove("TargetMin").is_some_and(|min| min != "1")
        || f.remove("TargetMax").is_some_and(|max| max != "1")
    {
        return Err("unsupported combat attachment recipient".into());
    }
    f.remove("TgtPrompt");
    done(&f)?;
    Ok(Rule {
        items,
        recipient: RecipientRule::Targeted { permanent, player },
        optional,
    })
}

pub(super) fn attach_trigger<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
    optional: bool,
) -> Result<crate::game::artifact_attachments::AttachTrigger<'a>, String> {
    use crate::game::{
        artifact_attachments::{AttachBonus, AttachTrigger},
        validity::battlefield_filter_supported,
    };

    let (targets_equipment, use_entrant) = match (f.remove("Object"), f.remove("Defined")) {
        (Some("Targeted" | "ThisTargetedCard"), Some("Self")) => (true, false),
        (Some("Targeted" | "ThisTargetedCard"), Some("TriggeredCardLKICopy")) => (true, true),
        (None | Some("Self"), None | Some("Targeted")) => (false, false),
        (Some("TriggeredCardLKICopy"), None | Some("Targeted")) => (false, true),
        _ => return Err("unsupported attachment participants".into()),
    };
    let valid = take(f, "ValidTgts")?;
    if !battlefield_filter_supported(valid)
        || targets_equipment
            && !valid
                .split(',')
                .all(|clause| clause == "Equipment" || clause.starts_with("Equipment."))
    {
        return Err("unsupported attachment target".into());
    }
    let minimum = f
        .remove("TargetMin")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid minimum attachment targets")?;
    let maximum = f.remove("TargetMax").unwrap_or("1");
    let maximum = if vars
        .get(maximum)
        .and_then(|expr| expr.strip_prefix("Count$Valid "))
        == Some(valid)
    {
        usize::MAX
    } else {
        maximum
            .parse()
            .map_err(|_| "unsupported maximum attachment targets")?
    };
    if minimum > maximum || maximum == 0 || !targets_equipment && maximum != 1 {
        return Err("unsupported attachment target count".into());
    }
    let preferred = f.remove("AITgts");
    if preferred.is_some_and(|filter| !battlefield_filter_supported(filter)) {
        return Err("unsupported attachment preference".into());
    }
    f.remove("TgtPrompt");
    f.remove("ValidTgtsDesc");
    f.remove("StackDescription");
    let follow_up = if let Some(name) = f.remove("SubAbility") {
        if targets_equipment {
            return Err("unsupported follow-up for an equipment target".into());
        }
        let mut sub = fields(vars.get(name).ok_or("missing attachment follow-up")?)?;
        expect(&mut sub, "DB", "Pump")?;
        expect(&mut sub, "Defined", "Targeted")?;
        let valid = if let Some(filter) = sub.remove("ConditionPresent") {
            expect(&mut sub, "ConditionDefined", "Targeted")?;
            if !battlefield_filter_supported(filter) {
                return Err("unsupported attachment follow-up condition".into());
            }
            Some(filter)
        } else {
            None
        };
        let mut pump = Default::default();
        super::entry_pump_values(&mut sub, &mut pump)?;
        done(&sub)?;
        Some(AttachBonus { valid, pump })
    } else {
        None
    };
    Ok(AttachTrigger {
        valid,
        preferred,
        minimum,
        maximum,
        targets_equipment,
        use_entrant,
        optional,
        follow_up,
    })
}

pub(crate) fn attack_attach<'a>(
    script: &str,
    action: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::artifact_attachments::AttachTrigger<'a>, String> {
    let mut trigger = fields(script)?;
    expect(&mut trigger, "Mode", "Attacks")?;
    expect(&mut trigger, "ValidCard", "Card.Self")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    trigger.remove("Secondary");
    take(&mut trigger, "Execute")?;
    let optional = trigger.contains_key("OptionalDecider");
    if optional {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "Attach")?;
    let rule = attach_trigger(&mut action, vars, optional)?;
    if rule.use_entrant || !rule.targets_equipment {
        return Err("unsupported attack attachment".into());
    }
    done(&action)?;
    Ok(rule)
}

pub(super) fn named_filter(filter: &str, prefix: &str) -> bool {
    filter.split(',').all(|clause| {
        clause
            .strip_prefix(prefix)
            .is_some_and(|name| !name.is_empty() && !name.contains(['+', '.', '$', '/']))
    })
}

/// Check the distinct equipment names counted by the condition against the objects attached.
pub(super) fn attach_created<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<&'a str, String> {
    expect(f, "RememberTokens", "True")?;
    let total = take(f, "ConditionCheckSVar")?;
    let required = take(f, "ConditionSVarCompare")?
        .strip_prefix("EQ")
        .and_then(|n| n.parse::<usize>().ok())
        .ok_or("invalid equipment count")?;
    f.remove("StackDescription");
    let lookup = |key: &str| vars.get(key).copied().ok_or("missing attachment SVar");
    let mut repeat = fields(lookup(take(f, "SubAbility")?)?)?;
    for (k, v) in [
        ("DB", "RepeatEach"),
        ("UseImprinted", "True"),
        ("ConditionDefined", "Remembered"),
        ("ConditionPresent", "Card"),
    ] {
        expect(&mut repeat, k, v)?;
    }
    let names = take(&mut repeat, "RepeatCards")?;
    let prefix = "Equipment.YouCtrl+named";
    if !named_filter(names, prefix) {
        return Err("unsupported attachment filter".into());
    }
    let mut expected: Vec<_> = names.split(',').map(|s| &s[prefix.len()..]).collect();
    expected.sort_unstable();
    expected.dedup();
    if expected.len() != required {
        return Err("attachment count does not match equipment list".into());
    }
    let mut pending = vec![total];
    let mut counted = Vec::new();
    while let Some(key) = pending.pop() {
        let expr = lookup(key)?;
        if let Some(name) = expr
            .strip_prefix("Count$Valid Equipment.YouCtrl+named")
            .and_then(|s| s.strip_suffix("/LimitMax.1"))
        {
            counted.push(name);
        } else if let Some((a, b)) = expr
            .strip_prefix("SVar$")
            .and_then(|s| s.split_once("/Plus."))
        {
            pending.extend([a, b]);
        } else {
            return Err("unsupported named equipment condition".into());
        }
        if counted.len() + pending.len() > required {
            return Err("too many named equipment terms".into());
        }
    }
    counted.sort_unstable();
    if counted != expected {
        return Err("attachment condition counts different equipment".into());
    }
    let mut attach = fields(lookup(take(&mut repeat, "RepeatSubAbility")?)?)?;
    for (k, v) in [
        ("DB", "Attach"),
        ("Object", "Imprinted"),
        ("Defined", "Remembered"),
    ] {
        expect(&mut attach, k, v)?;
    }
    done(&attach)?;
    let mut cleanup = fields(lookup(take(&mut repeat, "SubAbility")?)?)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    repeat.remove("StackDescription");
    done(&repeat)?;
    Ok(names)
}

pub(crate) fn exile_damaged(trigger: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut t = fields(trigger)?;
    for (k, v) in [
        ("Mode", "DamageDone"),
        ("ValidSource", "Card.EquippedBy"),
        ("ValidTarget", "Creature"),
    ] {
        expect(&mut t, k, v)?;
    }
    let mut action = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing equipment damage effect")?,
    )?;
    done(&t)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Defined", "TriggeredTargetLKICopy"),
        ("Origin", "Battlefield"),
        ("Destination", "Exile"),
    ] {
        expect(&mut action, k, v)?;
    }
    done(&action)
}
