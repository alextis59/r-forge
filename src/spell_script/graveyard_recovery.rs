use super::{done, expect, fields, take};
use crate::{
    game::{
        Destination,
        animation::creature_type,
        graveyard_recovery::{Ability, Cost, Filter},
    },
    mana::ManaCost,
};
use std::collections::HashMap;

fn known_type(s: &str) -> bool {
    matches!(
        s,
        "Artifact"
            | "Creature"
            | "Land"
            | "Enchantment"
            | "Planeswalker"
            | "Battle"
            | "Sorcery"
            | "Instant"
            | "Equipment"
            | "Vehicle"
            | "Basic"
            | "Arcane"
            | "Ugin"
    ) || creature_type(s)
}
pub(crate) fn target(spec: &str, death: bool) -> Result<Filter<'_>, String> {
    let (kind, qualifiers) = spec.split_once('.').unwrap_or((spec, ""));
    if !matches!(kind, "Card" | "Permanent") && !known_type(kind) {
        return Err(format!("unsupported graveyard recovery type {kind}"));
    }
    let mut f = Filter {
        kind,
        ..Default::default()
    };
    for q in qualifiers.split('+').filter(|s| !s.is_empty()) {
        match q {
            "YouCtrl" | "YouOwn" => f.own = true,
            "OppOwn" if death => f.opposing = true,
            "Other" if death => f.other = true,
            "nonCreature" => f.noncreature = true,
            "nonLand" => f.nonland = true,
            "AdventureCard" => f.adventure = true,
            "cmcLTX" if death => f.below_trigger_mana_value = true,
            _ if q.starts_with("cmcLE") && f.max_value.is_none() => {
                f.max_value = Some(q[5..].parse().map_err(|_| "invalid recovery mana value")?);
            }
            _ if let Some(color) = super::named_color(q)
                && f.color.is_none() =>
            {
                f.color = Some(color)
            }
            _ if known_type(q) && f.subtype.is_none() => f.subtype = Some(q),
            _ => return Err(format!("unsupported graveyard recovery qualifier {q}")),
        }
    }
    Ok(f)
}
fn cost(text: &str) -> Result<Cost, String> {
    let mut c = Cost {
        mana: ManaCost::ZERO,
        tap: false,
        sacrifice: false,
        life: 0,
        plus: 0,
    };
    let mut mana = Vec::new();
    for token in text.split_whitespace() {
        match token {
            "T" if !c.tap => c.tap = true,
            "Sac<1/CARDNAME>" if !c.sacrifice => c.sacrifice = true,
            t if let Some(n) = t.strip_prefix("PayLife<").and_then(|v| v.strip_suffix('>'))
                && c.life == 0 =>
            {
                c.life = n.parse().map_err(|_| "invalid recovery life cost")?
            }
            t if let Some(n) = t
                .strip_prefix("SubCounter<")
                .and_then(|v| v.strip_suffix("/P1P1>"))
                && c.plus == 0 =>
            {
                c.plus = n.parse().map_err(|_| "invalid recovery counter cost")?
            }
            t => mana.push(t),
        }
    }
    if !mana.is_empty() {
        c.mana = mana.join(" ").parse()?;
    }
    if c.mana.x_symbols > 0 {
        return Err("unsupported recovery X cost".into());
    }
    Ok(c)
}

pub(crate) fn trigger<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<(crate::game::death_recovery::Rule<'a>, bool)>, String> {
    use crate::game::death_recovery::{MoveTo, Rule};
    let mut trigger = fields(line)?;
    let other_artifact = match trigger.get("ValidCard").copied() {
        Some("Card.Self") => false,
        Some("Artifact.Other+YouCtrl") => true,
        _ => return Ok(None),
    };
    let cast = match trigger.get("Mode") {
        Some(&"SpellCast") if !other_artifact => true,
        Some(&"ChangesZone")
            if trigger.get("Origin") == Some(&"Battlefield")
                && trigger.get("Destination") == Some(&"Graveyard") =>
        {
            false
        }
        _ => return Ok(None),
    };
    let Some(text) = trigger.get("Execute").and_then(|k| vars.get(k)) else {
        return Ok(None);
    };
    if crate::ability::field(text, "DB") != Some("ChangeZone")
        || crate::ability::field(text, "Origin") != Some("Graveyard")
        || crate::ability::field(text, "ValidTgts").is_none()
    {
        return Ok(None);
    }
    let mut action = fields(text)?;
    let to = match take(&mut action, "Destination")? {
        "Battlefield" => MoveTo::Battlefield,
        "Hand" => MoveTo::Zone(Destination::Hand),
        "Library" => MoveTo::Zone(Destination::Library(
            action
                .remove("LibraryPosition")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "invalid death recovery library position")?,
        )),
        "Exile" => MoveTo::Zone(Destination::Exile),
        _ => return Err("unsupported death recovery destination".into()),
    };
    if !cast {
        trigger.remove("Origin");
        trigger.remove("Destination");
    }
    for k in ["Mode", "ValidCard", "Execute"] {
        trigger.remove(k);
    }
    if trigger.contains_key("TriggerZones") {
        expect(
            &mut trigger,
            "TriggerZones",
            if cast { "Stack" } else { "Battlefield" },
        )?;
    }
    if other_artifact && trigger.contains_key("Secondary") {
        expect(&mut trigger, "Secondary", "True")?;
    }
    let optional = match trigger.remove("OptionalDecider") {
        None => false,
        Some("You") => true,
        _ => return Err("unsupported death recovery chooser".into()),
    };
    let optional_target = match (
        action.remove("TargetMin").unwrap_or("1"),
        action.remove("TargetMax").unwrap_or("1"),
    ) {
        ("0", "1") => true,
        ("1", "1") => false,
        _ => return Err("unsupported death recovery target count".into()),
    };
    let own = !cast && action.contains_key("TargetsWithDefinedController");
    if own {
        expect(
            &mut action,
            "TargetsWithDefinedController",
            "TriggeredCardController",
        )?;
    }
    let filters = take(&mut action, "ValidTgts")?
        .split(',')
        .map(|s| {
            let mut f = target(s, !cast)?;
            f.own |= own;
            if f.below_trigger_mana_value && vars.get("X") != Some(&"TriggeredCard$CardManaCost") {
                return Err("expected mana value of the departing permanent".into());
            }
            if other_artifact && f.other {
                return Err("unsupported source exclusion for another artifact's departure".into());
            }
            Ok(f)
        })
        .collect::<Result<Vec<_>, String>>()?
        .into();
    for k in ["DB", "Origin", "TgtPrompt"] {
        action.remove(k);
    }
    done(&action)?;
    done(&trigger)?;
    Ok(Some((
        Rule {
            filters,
            to,
            optional,
            optional_target,
        },
        other_artifact,
    )))
}
pub(crate) fn compile<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Vec<Ability<'a>>, String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "ChangeZone")?;
    expect(&mut f, "Origin", "Graveyard")?;
    let destination = match take(&mut f, "Destination")? {
        "Hand" => Destination::Hand,
        "Library" => match f.remove("LibraryPosition").unwrap_or("0") {
            "0" => Destination::Library(0),
            "-1" => Destination::Library(-1),
            _ => return Err("unsupported library position".into()),
        },
        _ => return Err("unsupported recovery destination".into()),
    };
    let filters = take(&mut f, "ValidTgts")?
        .split(',')
        .map(|s| target(s, false))
        .collect::<Result<Vec<_>, _>>()?
        .into();
    let optional_target = match (
        f.remove("TargetMin").unwrap_or("1"),
        f.remove("TargetMax").unwrap_or("1"),
    ) {
        ("1", "1") => false,
        ("0", "1") => true,
        _ => return Err("unsupported number of graveyard targets".into()),
    };
    let sorcery = match f.remove("SorcerySpeed") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported recovery timing".into()),
    };
    let draw = if let Some(next) = f.remove("SubAbility") {
        let mut a = fields(vars.get(next).ok_or("missing recovery subability")?)?;
        expect(&mut a, "DB", "Draw")?;
        expect(&mut a, "Defined", "You")?;
        let n = take(&mut a, "NumCards")?
            .parse()
            .map_err(|_| "unsupported recovery draw amount")?;
        done(&a)?;
        n
    } else {
        0
    };
    let primary = cost(take(&mut f, "Cost")?)?;
    let alternate = f.remove("AlternateCost").map(cost).transpose()?;
    f.remove("TgtPrompt");
    f.remove("ValidTgtsDesc");
    done(&f)?;
    let rule = Ability {
        filters,
        cost: primary,
        destination,
        optional_target,
        sorcery,
        draw,
        description: crate::ability::field(line, "SpellDescription").unwrap_or(""),
    };
    let mut rules = vec![rule];
    if let Some(other) = alternate {
        rules.push(Ability {
            cost: other,
            ..rules[0].clone()
        });
    }
    Ok(rules)
}
