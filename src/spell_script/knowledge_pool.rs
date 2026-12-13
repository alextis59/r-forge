use super::{done, expect, fields, take};
use crate::game::{CastTrigger, CastTriggerAction, CastTriggerPlayer, SpellTriggerEvent};
use std::collections::HashMap;

pub(super) fn entry(action: &mut HashMap<&str, &str>) -> Result<u16, String> {
    for (field, value) in [
        ("ChangeNum", "All"),
        ("Defined", "Player"),
        ("DestinationZone", "Exile"),
        ("Imprint", "True"),
    ] {
        expect(action, field, value)?;
    }
    take(action, "DigNum")?
        .parse()
        .map_err(|_| "invalid library imprint count".into())
}

pub(crate) fn cast_trigger<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<CastTrigger<'a>, String> {
    let mut trigger = fields(script)?;
    expect(&mut trigger, "Mode", "SpellCast")?;
    let valid_types = take(&mut trigger, "ValidCard")?;
    if valid_types != "Card.wasCastFromTheirHand" {
        return Err("unsupported imprinted spell trigger".into());
    }
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let lookup = |key: &'a str| fields(vars.get(key).ok_or("missing imprinted spell ability")?);
    let mut exile = lookup(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "TriggeredCardLKICopy"),
        ("Origin", "Stack"),
        ("Destination", "Exile"),
        ("Imprint", "True"),
    ] {
        expect(&mut exile, field, value)?;
    }
    let mut offer = lookup(take(&mut exile, "SubAbility")?)?;
    if offer.get("DB") == Some(&"DigUntil") {
        done(&exile)?;
        possibility_storm(offer, lookup)?;
        return Ok(CastTrigger {
            event: SpellTriggerEvent::Cast,
            valid_types,
            caster: CastTriggerPlayer::Any,
            opponent_turn: false,
            action: CastTriggerAction::PossibilityStorm,
        });
    }
    expect(&mut exile, "RememberChanged", "True")?;
    done(&exile)?;
    for (field, value) in [
        ("DB", "Play"),
        ("ValidZone", "Exile"),
        ("Valid", "Card.IsImprinted+!IsRemembered+nonLand"),
        ("Controller", "TriggeredCardController"),
        ("WithoutManaCost", "True"),
        ("Optional", "True"),
        ("ConditionDefined", "TriggeredCard"),
        ("ConditionPresent", "Card.IsRemembered"),
        ("ConditionCompare", "EQ1"),
    ] {
        expect(&mut offer, field, value)?;
    }
    let mut cleanup = lookup(take(&mut offer, "SubAbility")?)?;
    done(&offer)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(CastTrigger {
        event: SpellTriggerEvent::Cast,
        valid_types,
        caster: CastTriggerPlayer::Any,
        opponent_turn: false,
        action: CastTriggerAction::ImprintCastSpell,
    })
}

fn possibility_storm<'a>(
    mut dig: HashMap<&str, &'a str>,
    lookup: impl Fn(&'a str) -> Result<HashMap<&'a str, &'a str>, String>,
) -> Result<(), String> {
    for (field, value) in [
        ("DB", "DigUntil"),
        ("Defined", "TriggeredCardController"),
        ("Valid", "Card.sharesCardTypeWith TriggeredCardLKICopy"),
        ("FoundDestination", "Exile"),
        ("RevealedDestination", "Exile"),
        ("RememberFound", "True"),
        ("ImprintRevealed", "True"),
    ] {
        expect(&mut dig, field, value)?;
    }
    dig.remove("ValidDescription");
    let mut offer = lookup(take(&mut dig, "SubAbility")?)?;
    done(&dig)?;
    for (field, value) in [
        ("DB", "Play"),
        ("Defined", "Remembered"),
        ("Controller", "TriggeredCardController"),
        ("WithoutManaCost", "True"),
        ("ValidSA", "Spell"),
        ("Optional", "True"),
    ] {
        expect(&mut offer, field, value)?;
    }
    let mut bottom = lookup(take(&mut offer, "SubAbility")?)?;
    done(&offer)?;
    for (field, value) in [
        ("DB", "ChangeZoneAll"),
        ("Origin", "Exile"),
        ("ChangeType", "Card.IsRemembered,Card.IsImprinted"),
        ("Destination", "Library"),
        ("LibraryPosition", "-1"),
        ("RandomOrder", "True"),
    ] {
        expect(&mut bottom, field, value)?;
    }
    let mut cleanup = lookup(take(&mut bottom, "SubAbility")?)?;
    done(&bottom)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    expect(&mut cleanup, "ClearImprinted", "True")?;
    done(&cleanup)
}
