use super::{done, expect, fields, take};
use crate::game::AlternateMana;
use std::collections::HashMap;

pub(crate) fn printed_cost<'a>(
    line: &'a str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::alternative_cost::AlternativeCost<'a>, String> {
    use crate::game::{
        BasicLandType, Destination,
        alternative_cost::{AlternativeCost, Condition, Objects},
    };
    let mut fields = fields(line)?;
    expect(&mut fields, "Mode", "AlternativeCost")?;
    let controller_only = match take(&mut fields, "ValidSA")? {
        "Spell.Self" => false,
        "Spell" => {
            expect(&mut fields, "ValidCard", "Card.Self")?;
            expect(&mut fields, "ValidPlayer", "You")?;
            true
        }
        _ => return Err("unsupported alternate ability filter".into()),
    };
    expect(&mut fields, "EffectZone", "All")?;
    let cost = take(&mut fields, "Cost")?;
    if cost.is_empty() {
        return Err("empty alternative cost".into());
    }
    let condition = if fields.contains_key("Condition") {
        expect(&mut fields, "Condition", "NotPlayerTurn")?;
        Condition::OpposingTurn
    } else if let Some(present) = fields.remove("IsPresent") {
        if present == "Card.IsCommander+YouCtrl" {
            Condition::ControlsCommander
        } else {
            let own = present
                .strip_suffix(".YouCtrl")
                .and_then(BasicLandType::parse)
                .ok_or("unsupported alternative cost presence")?;
            Condition::LandTypes {
                own,
                opposing: None,
            }
        }
    } else if fields.contains_key("CheckSecondSVar") {
        let mut own = None;
        let mut opposing = None;
        for key in ["CheckSVar", "CheckSecondSVar"] {
            let (land, side) = vars
                .get(take(&mut fields, key)?)
                .and_then(|v| v.strip_prefix("Count$Valid "))
                .and_then(|s| s.split_once('.'))
                .ok_or("unsupported alternative cost condition")?;
            let kind = BasicLandType::parse(land).ok_or("unknown alternative cost land type")?;
            match side {
                "YouCtrl" => own = Some(kind),
                "OppCtrl" => opposing = Some(kind),
                _ => return Err("unsupported alternative cost controller".into()),
            }
        }
        Condition::LandTypes {
            own: own.ok_or("missing required controlled land")?,
            opposing: Some(opposing.ok_or("missing required opposing land")?),
        }
    } else {
        Condition::Always
    };
    fields.remove("Description");
    done(&fields)?;
    let mut rule = AlternativeCost {
        condition,
        controller_only,
        ..Default::default()
    };
    let mut mana = Vec::new();
    for token in cost.split_inclusive('>') {
        let Some((before, args)) = token.split_once('<') else {
            mana.extend(token.split_ascii_whitespace());
            continue;
        };
        let mut words = before.split_ascii_whitespace();
        let action = words.next_back().ok_or("missing alternative cost action")?;
        mana.extend(words);
        let args = args.strip_suffix('>').ok_or("unclosed alternative cost")?;
        if action == "PayLife" {
            rule.life = rule
                .life
                .checked_add(args.parse().map_err(|_| "invalid alternative life cost")?)
                .ok_or("life cost overflow")?;
            continue;
        }
        if rule.objects != Objects::None {
            return Err("unsupported combination of alternative cost objects".into());
        }
        let mut parts = args.split('/');
        rule.count = parts
            .next()
            .and_then(|n| n.parse().ok())
            .filter(|&n| n > 0)
            .ok_or("invalid alternative cost count")?;
        let filter = parts.next().ok_or("missing alternative cost filter")?;
        parts.next(); // optional description printed to the player
        if parts.next().is_some() {
            return Err("unsupported alternative cost filter".into());
        }
        rule.objects = match action {
            "Return" | "Sac"
                if filter == "Land.Basic"
                    || crate::game::BasicLandType::parse(filter).is_some() =>
            {
                Objects::Land {
                    kind: filter,
                    destination: if action == "Sac" {
                        Destination::Graveyard
                    } else {
                        Destination::Hand
                    },
                }
            }
            "ExileFromHand" => {
                let color = filter
                    .strip_prefix("Card.")
                    .and_then(|s| super::named_color(s.strip_suffix("+Other").unwrap_or(s)))
                    .filter(|&mask| mask != 0)
                    .ok_or("unsupported alternative exile filter")?;
                Objects::ExileColor(color)
            }
            _ => return Err(format!("unsupported alternative cost {action}<{args}>")),
        };
    }
    if !mana.is_empty() {
        rule.mana = mana.join(" ").parse()?;
    }
    Ok(rule)
}

pub(crate) fn grant(line: &str, vars: &HashMap<&str, &str>) -> Result<AlternateMana, String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "Continuous")?;
    expect(&mut f, "MayPlay", "True")?;
    expect(&mut f, "MayPlayDontGrantZonePermissions", "True")?;
    let grant = match take(&mut f, "Affected")? {
        "Card.nonLand+cmcLEX" if vars.get("X") == Some(&"Count$CardCounters.TIME") => {
            expect(&mut f, "MayPlayAltManaCost", "0")?;
            expect(&mut f, "MayPlayLimit", "1")?;
            expect(
                &mut f,
                "AffectedZone",
                "Hand,Graveyard,Library,Exile,Command",
            )?;
            AlternateMana::TimeCounters
        }
        "Card.nonLand+ControlledBy Player.Active"
            if vars.get("Y") == Some(&"Count$ThisTurnCast_Card.ControlledBy Player.Active") =>
        {
            expect(&mut f, "MayPlayWithoutManaCost", "True")?;
            expect(&mut f, "MayPlayPlayer", "Player.Active")?;
            expect(&mut f, "AffectedZone", "All")?;
            expect(&mut f, "CheckSVar", "Y")?;
            expect(&mut f, "SVarCompare", "EQ0")?;
            AlternateMana::FirstSpell
        }
        affected if affected.starts_with("Card.nonLand+YouDontOwn+cmcLE") => {
            let limit = affected["Card.nonLand+YouDontOwn+cmcLE".len()..]
                .parse()
                .map_err(|_| "invalid foreign spell mana value")?;
            expect(&mut f, "MayPlayAltManaCost", "0")?;
            expect(&mut f, "MayPlayLimit", "1")?;
            expect(
                &mut f,
                "AffectedZone",
                "Hand,Graveyard,Library,Exile,Command",
            )?;
            AlternateMana::ForeignAtMost(limit)
        }
        _ => return Err("unsupported alternate mana grant".into()),
    };
    f.remove("Description");
    done(&f)?;
    Ok(grant)
}

pub(crate) fn heist_on_upkeep(line: &str, effect: &str) -> Result<bool, String> {
    let mut ability = fields(effect)?;
    expect(&mut ability, "DB", "Heist")?;
    expect(&mut ability, "ValidTgts", "Opponent")?;
    done(&ability)?;
    let mut f = fields(line)?;
    take(&mut f, "Execute")?;
    let upkeep = match take(&mut f, "Mode")? {
        "Phase" => {
            expect(&mut f, "Phase", "Upkeep")?;
            expect(&mut f, "ValidPlayer", "You")?;
            expect(&mut f, "TriggerZones", "Battlefield")?;
            true
        }
        "ChangesZone" => {
            expect(&mut f, "ValidCard", "Card.Self")?;
            expect(&mut f, "Origin", "Any")?;
            expect(&mut f, "Destination", "Battlefield")?;
            false
        }
        _ => return Err("unsupported heist trigger".into()),
    };
    if f.contains_key("Secondary") {
        expect(&mut f, "Secondary", "True")?;
    }
    done(&f)?;
    Ok(upkeep)
}

pub(crate) fn upkeep(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut effect = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing time counter effect")?,
    )?;
    done(&f)?;
    for (k, v) in [
        ("DB", "PutCounter"),
        ("Defined", "Self"),
        ("CounterType", "TIME"),
        ("CounterNum", "1"),
    ] {
        expect(&mut effect, k, v)?;
    }
    done(&effect)
}

pub(crate) fn wheel(line: &str, vars: &HashMap<&str, &str>) -> Result<u16, String> {
    let linked = |name: &str| fields(vars.get(name).ok_or("missing cast entry clause")?);
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("ValidCard", "Card.wasCastByYou+Self"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut shuffle = linked(take(&mut f, "Execute")?)?;
    done(&f)?;
    for (k, v) in [
        ("DB", "ChangeZoneAll"),
        ("Origin", "Graveyard,Hand"),
        ("Destination", "Library"),
        ("ChangeType", "Card.YouOwn"),
        ("Shuffle", "True"),
    ] {
        expect(&mut shuffle, k, v)?;
    }
    let mut draw = linked(take(&mut shuffle, "SubAbility")?)?;
    done(&shuffle)?;
    expect(&mut draw, "DB", "Draw")?;
    expect(&mut draw, "Defined", "You")?;
    let count = take(&mut draw, "NumCards")?
        .parse()
        .map_err(|_| "unsupported cast entry draw count")?;
    done(&draw)?;
    Ok(count)
}
