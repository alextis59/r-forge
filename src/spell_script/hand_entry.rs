//! Linked, optional hand-to-battlefield activations and their upkeep triggers.
use super::{done, expect, fields, take};
use crate::game::{
    EntryFilter, HandEntry,
    hand_entry::{Placement, PlacementFilter},
};
use crate::mana::ManaCost;
use std::collections::HashMap;

pub(super) fn placement<'a>(
    f: &mut HashMap<&str, &'a str>,
    follow: Option<&str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Placement, String> {
    expect(f, "Origin", "Hand")?;
    expect(f, "Destination", "Battlefield")?;
    for (field, value) in [("ChangeNum", "1"), ("Optional", "You")] {
        if f.contains_key(field) {
            expect(f, field, value)?;
        }
    }
    let filter = match take(f, "ChangeType")? {
        "Land" => PlacementFilter::Land { owned: false },
        "Land.YouOwn" => PlacementFilter::Land { owned: true },
        "Permanent.cmcLEX" if vars.get("X") == Some(&"Count$xPaid") => {
            PlacementFilter::PermanentUpToPaidX
        }
        "Creature" => {
            expect(f, "RememberChanged", "True")?;
            let mut sacrifice = fields(
                follow
                    .and_then(|key| vars.get(key))
                    .ok_or("missing hand placement sacrifice")?,
            )?;
            expect(&mut sacrifice, "DB", "SacrificeAll")?;
            expect(&mut sacrifice, "Defined", "Remembered")?;
            expect(&mut sacrifice, "UnlessPayer", "You")?;
            let keep_reduction = take(&mut sacrifice, "UnlessCost")?
                .strip_prefix("DefinedCost_Remembered_Minus")
                .ok_or("unsupported hand placement payment")?
                .parse()
                .map_err(|_| "invalid hand placement cost reduction")?;
            let mut clear = super::loyalty::sub(&mut sacrifice, "SubAbility", vars)?;
            done(&sacrifice)?;
            expect(&mut clear, "DB", "Cleanup")?;
            expect(&mut clear, "ClearRemembered", "True")?;
            done(&clear)?;
            PlacementFilter::Creature { keep_reduction }
        }
        _ => return Err("unsupported hand placement filter".into()),
    };
    let tapped = f.contains_key("Tapped");
    if tapped {
        expect(f, "Tapped", "True")?;
    }
    let kicked = f.contains_key("Condition");
    if kicked {
        expect(f, "Condition", "Kicked")?;
    }
    Ok(Placement {
        filter,
        tapped,
        kicked,
    })
}

pub(crate) fn activation(script: &str, vars: &HashMap<&str, &str>) -> Result<HandEntry, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "ChangeZone")?;
    expect(&mut f, "Origin", "Hand")?;
    expect(&mut f, "Destination", "Battlefield")?;
    let cost = take(&mut f, "Cost")?;
    let (mana, tap) = match cost {
        "T" => (ManaCost::ZERO, true),
        s if s.ends_with(" T") => (s[..s.len() - 2].parse()?, true),
        s => (s.parse()?, false),
    };
    if mana.x_symbols != 0 || (!tap && mana.remaining() == 0) {
        return Err("unsupported hand entry activation cost".into());
    }
    let filter = match take(&mut f, "ChangeType")? {
        "Creature" | "Creature.YouCtrl" => EntryFilter::Creature,
        "Creature.ChosenType" => EntryFilter::ChosenType,
        "Creature.cmcEQX+YouCtrl" if vars.get("X") == Some(&"Count$CardCounters.CHARGE") => {
            EntryFilter::Charge
        }
        "Creature.YouCtrl+totalPT_LE5" => EntryFilter::TotalStats(5),
        _ => return Err("unsupported hand entry filter".into()),
    };
    for (key, value) in [
        ("ChangeNum", "1"),
        ("Optional", "You"),
        ("StackDescription", "SpellDescription"),
        ("AILogic", "BeforeCombat"),
    ] {
        if f.contains_key(key) {
            expect(&mut f, key, value)?;
        }
    }
    let sneak = if let Some(sub) = f.remove("SubAbility") {
        expect(&mut f, "RememberChanged", "True")?;
        if f.contains_key("ForgetOtherRemembered") {
            expect(&mut f, "ForgetOtherRemembered", "True")?;
        }
        let mut pump = fields(vars.get(sub).ok_or("missing hand entry subability")?)?;
        for (key, value) in [
            ("DB", "Animate"),
            ("Keywords", "Haste"),
            ("Defined", "Remembered"),
            ("Duration", "Permanent"),
            ("AtEOT", "Sacrifice"),
        ] {
            expect(&mut pump, key, value)?;
        }
        let mut clear = fields(
            vars.get(take(&mut pump, "SubAbility")?)
                .ok_or("missing hand entry cleanup")?,
        )?;
        expect(&mut clear, "DB", "Cleanup")?;
        expect(&mut clear, "ClearRemembered", "True")?;
        done(&clear)?;
        done(&pump)?;
        true
    } else {
        false
    };
    done(&f)?;
    Ok(HandEntry {
        mana,
        tap,
        filter,
        sneak,
    })
}

pub(crate) fn charge_at_upkeep(script: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("OptionalDecider", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut effect = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing charge counter effect")?,
    )?;
    for (k, v) in [
        ("DB", "PutCounter"),
        ("Defined", "Self"),
        ("CounterType", "CHARGE"),
        ("CounterNum", "1"),
        ("AILogic", "ChargeToBestCMC"),
    ] {
        expect(&mut effect, k, v)?;
    }
    done(&effect)?;
    done(&f)
}
