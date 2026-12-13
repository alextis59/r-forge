use super::{done, expect, fields, take, targeted_entry_permanent};
use crate::game::{
    EntryAction, EntryPermanentEffect, EntrySubject,
    batch_entry::TargetPump,
    explore::{Amount, Attack, Replacement, Revealed, Reward, RewardEffect},
    protection, validity,
};
use std::collections::HashMap;

fn amount(action: &mut HashMap<&str, &str>, vars: &HashMap<&str, &str>) -> Result<Amount, String> {
    let value = action.remove("Num").unwrap_or("1");
    if vars.get(value) == Some(&"Count$xPaid") {
        Ok(Amount::PaidX)
    } else {
        Ok(Amount::Fixed(
            value.parse().map_err(|_| "unsupported explore count")?,
        ))
    }
}

pub(super) fn entry<'a>(
    action: &mut HashMap<&str, &'a str>,
    subject: EntrySubject,
    vars: &HashMap<&str, &'a str>,
) -> Result<EntryAction<'a>, String> {
    let amount = amount(action, vars)?;
    if action.contains_key("ValidTgts") {
        let Amount::Fixed(count) = amount else {
            return Err("targeted explore requires a fixed count".into());
        };
        return targeted_entry_permanent(
            action,
            EntryPermanentEffect::Explore {
                count,
                protection: 0,
            },
        );
    }
    let entrant = match action.remove("Defined") {
        Some("TriggeredCardLKICopy") => true,
        None | Some("Self")
            if matches!(
                subject,
                EntrySubject::This
                    | EntrySubject::ThisKicked
                    | EntrySubject::ThisKickedWith(_)
                    | EntrySubject::ThisCastByController
            ) =>
        {
            false
        }
        _ => return Err("unsupported entry explorer".into()),
    };
    Ok(EntryAction::Explore { amount, entrant })
}

pub(crate) fn attack<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Attack<'a>, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "AttackersDeclared")?;
    expect(&mut trigger, "AttackingPlayer", "You")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let mut pump = linked(&mut trigger, "Execute", vars)?;
    done(&trigger)?;
    expect(&mut pump, "DB", "Pump")?;
    let valid = take(&mut pump, "ValidTgts")?;
    if !validity::battlefield_filter_supported(valid) {
        return Err("unsupported attack explorer filter".into());
    }
    pump.remove("TgtPrompt");
    let protection = protection::quality(take(&mut pump, "KW")?)
        .ok_or("unsupported protection for attacking explorer")?;
    let mut explore = linked(&mut pump, "SubAbility", vars)?;
    done(&pump)?;
    expect(&mut explore, "DB", "Explore")?;
    expect(&mut explore, "Defined", "Targeted")?;
    let Amount::Fixed(count) = amount(&mut explore, vars)? else {
        return Err("unsupported attack explore count".into());
    };
    done(&explore)?;
    Ok(Attack {
        valid,
        count,
        protection,
    })
}

pub(crate) fn reward<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Reward<'a>, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "Explores")?;
    expect(&mut trigger, "ValidCard", "Creature.YouCtrl")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let revealed = match trigger.remove("ValidExplored") {
        None => Revealed::Any,
        Some("Land") => Revealed::Land,
        Some("Card.nonLand") => Revealed::Nonland,
        _ => return Err("unsupported explored card filter".into()),
    };
    let mut action = linked(&mut trigger, "Execute", vars)?;
    done(&trigger)?;
    let effect = match take(&mut action, "DB")? {
        "PutCounter" => {
            expect(&mut action, "CounterType", "P1P1")?;
            if action.contains_key("Defined") {
                expect(&mut action, "Defined", "Self")?;
            }
            let count = action
                .remove("CounterNum")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "invalid exploration counter count")?;
            let life = if action.contains_key("SubAbility") {
                let mut gain = linked(&mut action, "SubAbility", vars)?;
                expect(&mut gain, "DB", "GainLife")?;
                let life = take(&mut gain, "LifeAmount")?
                    .parse()
                    .map_err(|_| "invalid exploration life gain")?;
                done(&gain)?;
                life
            } else {
                0
            };
            RewardEffect::Counters { count, life }
        }
        "Pump" if action.contains_key("ValidTgts") => {
            let valid = take(&mut action, "ValidTgts")?;
            if !validity::battlefield_filter_supported(valid) {
                return Err("unsupported exploration reward target".into());
            }
            let mut pump = TargetPump::default();
            action.remove("TgtPrompt");
            expect(&mut action, "IsCurse", "True")?;
            super::entry_pump_values(&mut action, &mut pump)?;
            if pump.keywords != Default::default() {
                return Err("unsupported keyword in targeted exploration reward".into());
            }
            RewardEffect::TargetedStats {
                valid,
                power: pump.power,
                toughness: pump.toughness,
            }
        }
        "Pump" => {
            let mut pump = TargetPump::default();
            super::entry_pump_values(&mut action, &mut pump)?;
            if action.contains_key("SubAbility") {
                let mut grant = linked(&mut action, "SubAbility", vars)?;
                expect(&mut grant, "DB", "Effect")?;
                expect(&mut grant, "RememberObjects", "Self")?;
                expect(&mut grant, "ExileOnMoved", "Battlefield")?;
                let mut evasion = linked(&mut grant, "StaticAbilities", vars)?;
                expect(&mut evasion, "Mode", "CantBlockBy")?;
                expect(&mut evasion, "ValidAttacker", "Card.IsRemembered")?;
                evasion.remove("Description");
                done(&evasion)?;
                done(&grant)?;
                pump.keywords.unblockable = true;
            }
            RewardEffect::Pump(pump)
        }
        "ChangeZone" => {
            expect(&mut action, "Origin", "Hand")?;
            expect(&mut action, "Destination", "Battlefield")?;
            expect(&mut action, "ChangeType", "Land")?;
            expect(&mut action, "ChangeNum", "1")?;
            expect(&mut action, "Tapped", "True")?;
            RewardEffect::PutLandTapped
        }
        _ => return Err("unsupported exploration reward".into()),
    };
    done(&action)?;
    Ok(Reward { revealed, effect })
}

fn linked<'a>(
    parent: &mut HashMap<&str, &'a str>,
    field: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<HashMap<&'a str, &'a str>, String> {
    fields(
        vars.get(take(parent, field)?)
            .ok_or("missing linked explore effect")?,
    )
}

pub(crate) fn replacement(line: &str, vars: &HashMap<&str, &str>) -> Result<Replacement, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Event", "Explore")?;
    expect(&mut trigger, "ActiveZones", "Battlefield")?;
    expect(&mut trigger, "ValidExplorer", "Creature.YouCtrl")?;
    let mut effect = linked(&mut trigger, "ReplaceWith", vars)?;
    trigger.remove("Description");
    done(&trigger)?;
    if effect.get("DB") == Some(&"Scry") {
        expect(&mut effect, "DB", "Scry")?;
        let count = effect
            .remove("ScryNum")
            .unwrap_or("1")
            .parse()
            .map_err(|_| "invalid scry count before exploration")?;
        let mut explore = linked(&mut effect, "SubAbility", vars)?;
        done(&effect)?;
        expect(&mut explore, "DB", "Explore")?;
        expect(&mut explore, "Defined", "ReplacedCard")?;
        done(&explore)?;
        return Ok(Replacement::Scry(count));
    }
    expect(&mut effect, "DB", "Explore")?;
    expect(&mut effect, "Defined", "ReplacedCard")?;
    let Amount::Fixed(count) = amount(&mut effect, vars)? else {
        return Err("unsupported replacement explore count".into());
    };
    done(&effect)?;
    Ok(Replacement::Repeat(count))
}
