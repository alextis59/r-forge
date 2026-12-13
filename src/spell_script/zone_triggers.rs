use super::{done, expect, fields, take};

pub(crate) fn lose_on_leaving(line: &str, action: &str) -> Result<(), String> {
    let mut trigger = fields(line)?;
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Any"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut loss = fields(action)?;
    expect(&mut loss, "DB", "LosesGame")?;
    expect(&mut loss, "Defined", "You")?;
    done(&loss)
}

pub(crate) fn opponent_draws_on_leaving(line: &str, action: &str) -> Result<u16, String> {
    let mut trigger = fields(line)?;
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Any"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut draw = fields(action)?;
    expect(&mut draw, "DB", "Draw")?;
    expect(&mut draw, "ValidTgts", "Opponent")?;
    let count = draw
        .remove("NumCards")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid opponent departure draw count")?;
    done(&draw)?;
    Ok(count)
}

pub(crate) fn counters_on_other_departure(line: &str, action: &str) -> Result<u16, String> {
    let mut trigger = fields(line)?;
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Any"),
        ("ValidCard", "Permanent.Other"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut counters = fields(action)?;
    expect(&mut counters, "DB", "PutCounter")?;
    expect(&mut counters, "Defined", "Self")?;
    expect(&mut counters, "CounterType", "P1P1")?;
    let count = take(&mut counters, "CounterNum")?
        .parse()
        .map_err(|_| "invalid departure counter count")?;
    done(&counters)?;
    Ok(count)
}
use crate::game::zone_triggers::{Event, Host, Rule};
use std::collections::HashMap;

pub(crate) fn life_gain_recovery(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::life_recovery::Rule, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "LifeGained")?;
    expect(&mut trigger, "TriggerZones", "Graveyard")?;
    let opponents = match take(&mut trigger, "ValidPlayer")? {
        "Opponent" => true,
        "You" => false,
        _ => return Err("unsupported life recovery player".into()),
    };
    let first_only = trigger.contains_key("FirstTime");
    if first_only {
        expect(&mut trigger, "FirstTime", "True")?;
    }
    let optional = trigger.contains_key("OptionalDecider");
    if optional {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing life recovery action")?,
    )?;
    done(&trigger)?;
    expect(
        &mut action,
        if optional { "AB" } else { "DB" },
        "ChangeZone",
    )?;
    if action.contains_key("Defined") {
        expect(&mut action, "Defined", "Self")?;
    }
    expect(&mut action, "Origin", "Graveyard")?;
    expect(&mut action, "Destination", "Hand")?;
    let payment = if optional {
        let cost: crate::mana::ManaCost = take(&mut action, "Cost")?.parse()?;
        if cost.x_symbols != 0 {
            return Err("unsupported variable life recovery payment".into());
        }
        Some(cost)
    } else {
        None
    };
    done(&action)?;
    Ok(crate::game::life_recovery::Rule {
        opponents,
        first_only,
        payment,
    })
}

pub(crate) fn land_played(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::land_play::Rule, String> {
    use crate::game::land_play::{Effect, PlayerMatch, Rule, SourceEffect};

    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "LandPlayed")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let (player, other) = match take(&mut trigger, "ValidCard")? {
        "Land" => (PlayerMatch::Any, false),
        "Land.Other" => (PlayerMatch::Any, true),
        "Land.YouCtrl" => (PlayerMatch::Controller, false),
        "Land.Other+YouCtrl" | "Land.YouCtrl+Other" => (PlayerMatch::Controller, true),
        "Land.OppCtrl" => (PlayerMatch::Opponent, false),
        _ => return Err("unsupported played land filter".into()),
    };
    let action = vars
        .get(take(&mut trigger, "Execute")?)
        .ok_or("missing played land action")?;
    let after_first = trigger.contains_key("NotFirstLand");
    if after_first {
        expect(&mut trigger, "NotFirstLand", "True")?;
    }
    let optional = trigger.remove("OptionalDecider");
    done(&trigger)?;
    let mut action = fields(action)?;
    let defined = action.remove("Defined");
    let effect = match take(&mut action, "DB")? {
        "Sacrifice" if matches!(defined, None | Some("Self")) => {
            Effect::Source(SourceEffect::Sacrifice)
        }
        "ChangeZone" => match (
            take(&mut action, "Origin")?,
            take(&mut action, "Destination")?,
        ) {
            ("Battlefield", "Hand") if matches!(defined, None | Some("Self")) => {
                Effect::Source(SourceEffect::Return)
            }
            ("Hand", "Battlefield") if defined.is_none() => {
                expect(&mut action, "ChangeType", "Land")?;
                expect(&mut action, "ChangeNum", "1")?;
                Effect::MayPutLand
            }
            _ => return Err("unsupported played land zone change".into()),
        },
        "PutCounter" if defined == Some("Self") => {
            expect(&mut action, "CounterType", "P1P1")?;
            Effect::Source(SourceEffect::PlusCounters(
                action
                    .remove("CounterNum")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "unsupported played land counter amount")?,
            ))
        }
        "Draw" => Effect::Draw {
            land_player: match defined {
                Some("TriggeredCardController") => true,
                None | Some("You") => false,
                _ => return Err("unsupported played land draw recipient".into()),
            },
            amount: action
                .remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "unsupported played land draw amount")?,
        },
        "DealDamage" if defined == Some("You") => Effect::DamageController(
            take(&mut action, "NumDmg")?
                .parse()
                .map_err(|_| "unsupported played land damage amount")?,
        ),
        _ => return Err("unsupported played land effect".into()),
    };
    match (optional, effect) {
        (Some("You"), Effect::MayPutLand) => {}
        (None, Effect::MayPutLand) | (Some(_), _) => {
            return Err("unsupported played land trigger decider".into());
        }
        (None, _) => {}
    }
    done(&action)?;
    Ok(Rule {
        player,
        other,
        after_first,
        effect,
    })
}

pub(super) fn life_condition<'a>(
    f: &mut HashMap<&str, &'a str>,
) -> Result<Option<&'a str>, String> {
    let Some(present) = f.remove("ConditionPresent") else {
        return Ok(None);
    };
    expect(f, "ConditionCompare", "EQ0")?;
    let ty = present
        .strip_suffix(".YouCtrl")
        .filter(|ty| crate::game::animation::creature_type(ty))
        .ok_or("unsupported life change condition")?;
    Ok(Some(ty))
}

pub(crate) fn controller_life<'a>(
    line: &str,
    vars: &HashMap<&str, &'a str>,
    upkeep: bool,
) -> Result<Option<crate::game::zone_triggers::LifeChange<'a>>, String> {
    let field = crate::ability::field;
    let Some(action) = field(line, "Execute").and_then(|k| vars.get(k)) else {
        return Ok(None);
    };
    let sign = match field(action, "DB") {
        Some("GainLife") => 1,
        Some("LoseLife") => -1,
        _ => return Ok(None),
    };
    let recipient = field(action, "Defined");
    if recipient != Some("You") && (upkeep || recipient != Some("TriggeredCardController")) {
        return Ok(None);
    }
    let Some(amount) = field(action, "LifeAmount").and_then(|v| v.parse::<u16>().ok()) else {
        return Ok(None);
    };
    let required: &[(&str, &str)] = if upkeep {
        &[
            ("Mode", "Phase"),
            ("Phase", "Upkeep"),
            ("ValidPlayer", "You"),
        ]
    } else {
        &[
            ("Mode", "ChangesZone"),
            ("Origin", "Battlefield"),
            ("Destination", "Any"),
            ("ValidCard", "Card.Self"),
        ]
    };
    let mut trigger = fields(line)?;
    if required
        .iter()
        .any(|&(key, value)| trigger.remove(key) != Some(value))
    {
        return Ok(None);
    }
    trigger.remove("Execute");
    if trigger.contains_key("Secondary") {
        expect(&mut trigger, "Secondary", "True")?;
    }
    if trigger
        .remove("TriggerZones")
        .is_some_and(|zone| zone != "Battlefield")
        || !trigger.is_empty()
    {
        return Ok(None);
    }
    // Conditional and optional life changes are handled by the corresponding specialized rules.
    let mut action = fields(action)?;
    let Ok(unless_controls) = life_condition(&mut action) else {
        return Ok(None);
    };
    if action
        .keys()
        .any(|&k| !matches!(k, "DB" | "Defined" | "LifeAmount"))
    {
        return Ok(None);
    }
    Ok(Some(crate::game::zone_triggers::LifeChange {
        amount: sign * i32::from(amount),
        unless_controls,
    }))
}

pub(crate) fn nonland_untap_lock(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (key, value) in [
        ("Event", "Untap"),
        ("ActiveZones", "Battlefield"),
        ("ValidCard", "Permanent.nonLand"),
        ("ValidStepTurnToController", "You"),
        ("Layer", "CantHappen"),
    ] {
        expect(&mut f, key, value)?;
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn modifier(line: &str) -> Result<Rule<'_>, String> {
    let mut f = fields(line)?;
    let disable = match take(&mut f, "Mode")? {
        "DisableTriggers" => true,
        "Panharmonicon" => false,
        _ => return Err("unsupported zone trigger modifier".into()),
    };
    expect(&mut f, "ValidMode", "ChangesZone,ChangesZoneAll")?;
    let event = match (f.remove("Origin"), take(&mut f, "Destination")?) {
        (None, "Battlefield") => Event::Entry,
        (Some("Battlefield"), "Graveyard") => Event::Death,
        _ => return Err("unsupported trigger modifier zone".into()),
    };
    let host = match f.remove("ValidCard") {
        None if disable => Host::Any,
        Some("Permanent.YouCtrl") => Host::ControlledPermanent,
        Some("Permanent.OppCtrl+inZoneBattlefield") => Host::OpposingPermanent,
        _ => return Err("unsupported trigger modifier source".into()),
    };
    let causes = take(&mut f, "ValidCause")?;
    if !causes.split(',').all(|c| {
        matches!(
            c.strip_suffix(".YouCtrl").unwrap_or(c),
            "Permanent" | "Creature" | "Artifact" | "Wizard" | "Land" | "Enchantment"
        )
    }) {
        return Err("unsupported zone trigger cause".into());
    }
    f.remove("Description");
    if f.contains_key("Secondary") {
        expect(&mut f, "Secondary", "True")?;
    }
    done(&f)?;
    Ok(Rule {
        event,
        disable,
        host,
        causes,
    })
}

pub(crate) fn source_modifier(
    line: &str,
) -> Result<crate::game::trigger_sources::Rule<'_>, String> {
    use crate::game::{animation::creature_type, trigger_sources::Rule};
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "Panharmonicon")?;
    let valid = take(&mut f, "ValidCard")?;
    if !valid.split(',').all(|clause| {
        let Some((kind, qualifiers)) = clause.split_once('.') else {
            return false;
        };
        (matches!(kind, "Card" | "Permanent" | "Creature" | "Battle") || creature_type(kind))
            && qualifiers.split('+').all(|q| {
                matches!(
                    q,
                    "YouCtrl" | "YouDontOwn" | "Other" | "ChosenType" | "Legendary" | "Colorless"
                ) || creature_type(q)
                    || q.strip_prefix("powerLE")
                        .is_some_and(|n| n.parse::<u16>().is_ok())
            })
    }) {
        return Err("unsupported source of additional triggers".into());
    }
    let enduring_story = match f.remove("Condition") {
        None => false,
        Some("EnduringStory") => true,
        _ => return Err("unsupported additional trigger condition".into()),
    };
    f.remove("Description");
    done(&f)?;
    Ok(Rule {
        valid,
        enduring_story,
    })
}

pub(crate) fn artifact_damage(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (field, value) in [
        ("Mode", "ChangesZoneAll"),
        ("ValidCards", "Artifact.YouCtrl"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, field, value)?;
    }
    let mut action = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing batch entry damage")?,
    )?;
    done(&f)?;
    expect(&mut action, "DB", "DealDamage")?;
    expect(&mut action, "Defined", "Opponent")?;
    if vars.get(take(&mut action, "NumDmg")?) != Some(&"TriggerCount$Amount") {
        return Err("unsupported artifact entry damage amount".into());
    }
    done(&action)
}

pub(crate) fn artifact_ability(
    line: &str,
    abilities: &mut crate::game::artifact_control::Abilities,
) -> Result<(), String> {
    let mut f = fields(line)?;
    let slot = match take(&mut f, "AB")? {
        "Animate" => {
            expect(&mut f, "ValidTgts", "Permanent")?;
            expect(&mut f, "Types", "Artifact")?;
            expect(&mut f, "Duration", "Permanent")?;
            &mut abilities.make
        }
        "GainControl" => {
            expect(&mut f, "ValidTgts", "Artifact")?;
            &mut abilities.gain
        }
        _ => return Err("unsupported artifact activation".into()),
    };
    let cost: crate::mana::ManaCost = take(&mut f, "Cost")?.parse()?;
    if cost.x_symbols > 0 || slot.replace(cost).is_some() {
        return Err("unsupported artifact activation cost".into());
    }
    done(&f)
}

pub(crate) fn land_graveyard(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::zone_triggers::LandGraveyard, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "ChangesZoneAll"),
        ("ValidCards", "Land.YouOwn+!token"),
        ("Origin", "Any"),
        ("Destination", "Graveyard"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut db = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing graveyard land draw")?,
    )?;
    done(&f)?;
    use crate::game::zone_triggers::LandGraveyard;
    if db.contains_key("Defined") {
        expect(&mut db, "Defined", "You")?;
    }
    let effect = match take(&mut db, "DB")? {
        "Draw" => LandGraveyard::Draw(
            db.remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "invalid land-trigger draw")?,
        ),
        "GainLife" => LandGraveyard::GainLife(
            take(&mut db, "LifeAmount")?
                .parse()
                .map_err(|_| "invalid land-trigger gain")?,
        ),
        _ => return Err("unsupported graveyard land trigger".into()),
    };
    done(&db)?;
    Ok(effect)
}
pub(crate) fn upkeep_land(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut db = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing land sacrifice cost")?,
    )?;
    done(&f)?;
    for (k, v) in [
        ("DB", "Sacrifice"),
        ("UnlessPayer", "You"),
        ("UnlessCost", "Sac<1/Land>"),
    ] {
        expect(&mut db, k, v)?;
    }
    done(&db)
}

pub(crate) fn token_batch_counters(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "ChangesZoneAll")?;
    expect(&mut trigger, "ValidCards", "Card.token+YouCtrl")?;
    expect(&mut trigger, "Destination", "Battlefield")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing token counter effect")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "PutCounter")?;
    expect(&mut action, "Defined", "Self")?;
    expect(&mut action, "CounterType", "P1P1")?;
    if vars.get(take(&mut action, "CounterNum")?) != Some(&"TriggerCount$Amount") {
        return Err("unsupported token counter amount".into());
    }
    done(&action)
}
