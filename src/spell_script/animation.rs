use super::{done, expect, fields, take};
use crate::game::animation::{Animation, creature_type};
use std::collections::HashMap;

pub(crate) fn tap_power(
    raw: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::tap_creatures::PowerRule, String> {
    use crate::game::tap_creatures::{PowerRule, PowerSubject, PowerValue, StationPower};
    let mut f = fields(raw)?;
    expect(&mut f, "Mode", "TapPowerValue")?;
    let subject = match take(&mut f, "ValidCard")? {
        "Card.Self" => PowerSubject::SelfOnly,
        "Creature.YouCtrl" => PowerSubject::YourCreatures,
        "Creature.powerLTtoughness+YouCtrl" => PowerSubject::YourCreaturesWithHigherToughness,
        _ => return Err("unsupported tap power subject".into()),
    };
    let value = match take(&mut f, "Value")? {
        "Toughness" => PowerValue::Toughness,
        key if vars.get(key) == Some(&"Count$CardPower/Twice") => PowerValue::TwicePower,
        n => PowerValue::Add(n.parse().map_err(|_| "unsupported tap power value")?),
    };
    let mut rule = PowerRule {
        subject,
        value,
        crew: false,
        saddle: false,
        station: StationPower::None,
    };
    for kind in take(&mut f, "ValidSA")?.split(',') {
        match kind {
            "Activated.Crew+Vehicle" => rule.crew = true,
            "Activated.Saddle+Mount" => rule.saddle = true,
            "Activated.Station" => rule.station = StationPower::Any,
            "Activated.Station+Spacecraft" if rule.station != StationPower::Any => {
                rule.station = StationPower::Spacecraft;
            }
            "Activated.Station+Spacecraft" => {}
            _ => return Err("unsupported tap power ability".into()),
        }
    }
    f.remove("Description");
    done(&f)?;
    Ok(rule)
}

/// Compile self-animation with fixed characteristics until cleanup.
pub(crate) fn compile<'a>(
    raw: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Animation<'a>, String> {
    let mut f = fields(raw)?;
    expect(&mut f, "AB", "Animate")?;
    let cost: crate::mana::ManaCost = take(&mut f, "Cost")?.parse()?;
    if cost.x_symbols != 0 {
        return Err("variable animation cost".into());
    }
    let mut rule = characteristics(&mut f)?;
    rule.cost = cost;
    if let Some(name) = f.remove("SubAbility") {
        let mut sub = fields(vars.get(name).ok_or("missing animation subability")?)?;
        expect(&mut sub, "DB", "Effect")?;
        expect(&mut sub, "ExileOnMoved", "Battlefield")?;
        expect(&mut sub, "RememberObjects", "Self")?;
        let mut ability = fields(
            vars.get(take(&mut sub, "StaticAbilities")?)
                .ok_or("missing animation static ability")?,
        )?;
        expect(&mut ability, "Mode", "CantBlockBy")?;
        expect(&mut ability, "ValidAttacker", "Card.IsRemembered")?;
        ability.remove("Description");
        done(&ability)?;
        done(&sub)?;
        rule.keywords.unblockable = true;
    }
    done(&f)?;
    Ok(rule)
}

pub(super) fn characteristics<'a>(f: &mut HashMap<&str, &'a str>) -> Result<Animation<'a>, String> {
    expect(f, "Defined", "Self")?;
    form(f)
}

pub(super) fn form<'a>(f: &mut HashMap<&str, &'a str>) -> Result<Animation<'a>, String> {
    let power = take(f, "Power")?
        .parse()
        .map_err(|_| "variable animation power")?;
    let toughness = take(f, "Toughness")?
        .parse()
        .map_err(|_| "variable animation toughness")?;
    let types = take(f, "Types")?;
    if !types.split(',').any(|s| s == "Creature")
        || !types
            .split(',')
            .all(|s| matches!(s, "Creature" | "Artifact" | "Legendary") || creature_type(s))
    {
        return Err("unsupported animation types".into());
    }
    let mut flag = |name| match f.remove(name) {
        None | Some("False") => Ok(false),
        Some("True") => Ok(true),
        _ => Err("unsupported animation type flag"),
    };
    let all_types = flag("AddAllCreatureTypes")?;
    let remove_types = flag("RemoveCreatureTypes")?;
    let remove_card_types = flag("RemoveCardTypes")?;
    if remove_card_types && types.split(',').any(|t| t == "Artifact") {
        return Err("unsupported replacement of artifact types".into());
    }
    let mut colors = None;
    if let Some(raw) = f.remove("Colors") {
        expect(f, "OverwriteColors", "True")?;
        let mut mask = 0;
        for color in raw.split(',') {
            mask |= super::named_color(color).ok_or("unsupported animation color")?;
        }
        colors = Some(mask);
    }
    let mut rule = Animation {
        power,
        toughness,
        types,
        colors,
        all_types,
        remove_types,
        remove_card_types,
        ..Default::default()
    };
    if let Some(raw) = f.remove("Keywords") {
        for kw in raw.split(" & ") {
            match kw {
                "Flying" => rule.keywords.flying = true,
                "Reach" => rule.keywords.reach = true,
                "Haste" => rule.keywords.haste = true,
                "Vigilance" => rule.keywords.vigilance = true,
                "Infect" => rule.keywords.infect = true,
                "Trample" => rule.keywords.trample = true,
                "Menace" => rule.keywords.menace = true,
                "First Strike" => rule.keywords.first_strike = true,
                "Double Strike" => rule.keywords.double_strike = true,
                "Hexproof" => rule.keywords.hexproof = true,
                "Indestructible" => rule.keywords.indestructible = true,
                "Lifelink" => rule.lifelink = true,
                "Deathtouch" => rule.deathtouch = true,
                _ => return Err(format!("unsupported animation keyword {kw}")),
            }
        }
    }
    Ok(rule)
}

pub(crate) fn compile_tap_ability<'a>(
    kind: crate::game::tap_creatures::Kind,
    requirement: u16,
    pt: Option<&str>,
    statics: &mut Vec<&'a str>,
    triggers: &mut Vec<&'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::tap_creatures::Ability<'a>, String> {
    use crate::game::tap_creatures::{Ability, Kind};
    use std::sync::Arc;
    let mut a = Ability::new(kind, requirement);
    if matches!(kind, Kind::Crew | Kind::Station) {
        let (power, toughness) = pt
            .and_then(|p| p.split_once('/'))
            .ok_or("missing printed vehicle or spacecraft stats")?;
        let mut form = Animation {
            types: if kind == Kind::Crew {
                "Artifact,Creature"
            } else {
                "Creature"
            },
            power: power.parse().map_err(|_| "variable printed power")?,
            toughness: toughness
                .parse()
                .map_err(|_| "variable printed toughness")?,
            ..Default::default()
        };
        if kind == Kind::Station {
            let mut remaining = Vec::new();
            for raw in statics.drain(..) {
                let mut f = fields(raw)?;
                let threshold = f
                    .get("Affected")
                    .and_then(|v| v.strip_prefix("Card.counters_GE"))
                    .and_then(|v| v.strip_suffix("_CHARGE"));
                let Some(value) = threshold else {
                    remaining.push(raw);
                    continue;
                };
                if a.station_threshold.is_some() {
                    return Err("unsupported multiple station thresholds".into());
                }
                a.station_threshold =
                    Some(value.parse().map_err(|_| "variable station threshold")?);
                f.remove("Affected");
                expect(&mut f, "Mode", "Continuous")?;
                expect(&mut f, "AffectedDefined", "Self")?;
                expect(&mut f, "AddType", "Creature")?;
                if let Some(kw) = f.remove("AddKeyword") {
                    match kw {
                        "Flying" => form.keywords.flying = true,
                        "Vigilance" => form.keywords.vigilance = true,
                        "Trample" => form.keywords.trample = true,
                        _ => return Err("unsupported station keyword".into()),
                    }
                }
                f.remove("Description");
                done(&f)?;
            }
            *statics = remaining;
        }
        a.form = Some(Arc::new(form));
    }
    let mut remaining = Vec::new();
    for raw in triggers.drain(..) {
        let mut t = fields(raw)?;
        let mode = t.get("Mode").copied();
        let effect = t.get("Execute").and_then(|k| vars.get(k)).copied();
        if kind == Kind::Crew
            && matches!(mode, Some("Attacks" | "Blocks"))
            && effect
                .is_some_and(|v| super::super::ability::field(v, "Cost") == Some("Draw<1/You>"))
        {
            let mut f = fields(effect.unwrap())?;
            expect(&mut f, "AB", "Discard")?;
            expect(&mut f, "Defined", "You")?;
            expect(&mut f, "Mode", "TgtChoose")?;
            expect(&mut f, "NumCards", "1")?;
            expect(&mut f, "Cost", "Draw<1/You>")?;
            done(&f)?;
            t.remove("Execute");
            t.remove("Mode");
            expect(&mut t, "ValidCard", "Card.Self")?;
            if let Some(value) = t.remove("Secondary")
                && value != "True"
            {
                return Err("unsupported combat loot trigger".into());
            }
            done(&t)?;
            let flag = if mode == Some("Attacks") {
                &mut a.attack_loot
            } else {
                &mut a.block_loot
            };
            if std::mem::replace(flag, true) {
                return Err("duplicate combat loot trigger".into());
            }
        } else if kind == Kind::Saddle
            && mode == Some("Attacks")
            && t.get("ValidCard") == Some(&"Card.Self+IsSaddled")
        {
            t.remove("Mode");
            t.remove("ValidCard");
            t.remove("Execute");
            expect(&mut t, "TriggerZones", "Battlefield")?;
            done(&t)?;
            let mut f = fields(effect.ok_or("missing saddled attack trigger")?)?;
            expect(&mut f, "DB", "Token")?;
            let effect = super::token_effect(&mut f, vars)?;
            done(&f)?;
            if a.saddled_token.replace(effect).is_some() {
                return Err("multiple saddled attack triggers".into());
            }
        } else {
            remaining.push(raw);
        }
    }
    *triggers = remaining;
    Ok(a)
}
