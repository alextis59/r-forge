use super::{done, expect, fields, take};
use crate::game::{Effect, Reanimation, ReanimationLimit, ReanimationTarget};
use std::collections::HashMap;

pub(super) fn target_type(valid: &str) -> Option<ReanimationTarget> {
    match valid {
        "Creature" => Some(ReanimationTarget::Creature),
        "Planeswalker" => Some(ReanimationTarget::Planeswalker),
        "Creature,Planeswalker" | "Planeswalker,Creature" => {
            Some(ReanimationTarget::CreatureOrPlaneswalker)
        }
        _ => None,
    }
}

pub(super) fn distinct_mana_values<'a>(
    fields: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Effect<'a>, String> {
    for (field, value) in [
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
        ("TargetMin", "0"),
        ("ValidTgts", "Creature.YouOwn+cmcLEX"),
        ("TargetsWithDifferentCMC", "True"),
    ] {
        expect(fields, field, value)?;
    }
    if vars.get("X") != Some(&"Count$xPaid")
        || vars.get(take(fields, "TargetMax")?) != Some(&"Count$ValidGraveyard Creature.YouOwn")
    {
        return Err("unsupported graveyard target limits".into());
    }
    fields.remove("TgtPrompt");
    Ok(Effect::Reanimate(Reanimation {
        target_type: ReanimationTarget::Creature,
        limit: ReanimationLimit::DistinctUpToX,
        black_zombies: false,
        any_graveyard: false,
        lose_mana_value: false,
    }))
}

pub(super) fn return_all<'a>(
    fields: &mut HashMap<&str, &'a str>,
) -> Result<crate::game::GraveyardReturn<'a>, String> {
    expect(fields, "Origin", "Graveyard")?;
    expect(fields, "Destination", "Battlefield")?;
    let filter = match fields.remove("Defined") {
        Some(defined) => defined
            .strip_prefix("ValidGraveyard ")
            .ok_or("unsupported graveyard selection")?,
        None => take(fields, "ChangeType")?,
    };
    for item in filter.split(',') {
        let (ty, scope) = item.split_once('.').unwrap_or((item, ""));
        if !matches!(
            ty,
            "Permanent"
                | "Creature"
                | "Land"
                | "Artifact"
                | "Enchantment"
                | "Planeswalker"
                | "Battle"
        ) || !scope.split('+').all(|q| {
            matches!(
                q,
                "" | "YouOwn" | "YouCtrl" | "ThisTurnEnteredFrom_Battlefield"
            )
        }) {
            return Err("unsupported mass graveyard return filter".into());
        }
    }
    let mut flag = |key| match fields.remove(key) {
        None => Ok(false),
        Some("True") => Ok(true),
        _ => Err(format!("unsupported {key} on graveyard return")),
    };
    Ok(crate::game::GraveyardReturn {
        filter,
        gain_control: flag("GainControl")?,
        tapped: flag("Tapped")?,
    })
}

/// The life-loss clause reads the targeted card's last known mana value after its zone change.
pub(super) fn with_life_loss<'a>(
    mut spell: HashMap<&str, &'a str>,
    next: Option<&str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Effect<'a>, String> {
    for (key, value) in [
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
        ("GainControl", "True"),
        ("ValidTgts", "Creature"),
        ("ChangeNum", "1"),
        ("RememberLKI", "True"),
    ] {
        expect(&mut spell, key, value)?;
    }
    spell.remove("TgtPrompt");
    done(&spell)?;
    let mut loss = fields(
        vars.get(next.ok_or("missing life loss")?)
            .ok_or("missing life-loss definition")?,
    )?;
    expect(&mut loss, "DB", "LoseLife")?;
    expect(&mut loss, "Defined", "You")?;
    if vars.get(take(&mut loss, "LifeAmount")?) != Some(&"RememberedLKI$CardManaCost") {
        return Err("unsupported reanimation life amount".into());
    }
    let mut cleanup = fields(
        vars.get(take(&mut loss, "SubAbility")?)
            .ok_or("missing reanimation cleanup")?,
    )?;
    done(&loss)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(Effect::Reanimate(Reanimation {
        target_type: ReanimationTarget::Creature,
        limit: ReanimationLimit::ONE,
        black_zombies: false,
        any_graveyard: true,
        lose_mana_value: true,
    }))
}

pub(super) fn living_death<'a>(
    mut spell: HashMap<&str, &'a str>,
    next: Option<&str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Effect<'a>, String> {
    let ability = |name: &str| fields(vars.get(name).ok_or("missing mass reanimation ability")?);
    for (key, value) in [
        ("ChangeType", "Creature"),
        ("Origin", "Graveyard"),
        ("Destination", "Exile"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut spell, key, value)?;
    }
    spell.remove("AILogic");
    done(&spell)?;
    let mut sacrifice = ability(next.ok_or("missing sacrifice")?)?;
    expect(&mut sacrifice, "DB", "SacrificeAll")?;
    expect(&mut sacrifice, "ValidCards", "Creature")?;
    let mut restore = ability(take(&mut sacrifice, "SubAbility")?)?;
    done(&sacrifice)?;
    match take(&mut restore, "DB")? {
        "ChangeZone" => expect(&mut restore, "Defined", "Remembered")?,
        "ChangeZoneAll" => expect(&mut restore, "ChangeType", "Card.IsRemembered")?,
        _ => return Err("unsupported mass reanimation return".into()),
    }
    expect(&mut restore, "Origin", "Exile")?;
    expect(&mut restore, "Destination", "Battlefield")?;
    let mut cleanup = ability(take(&mut restore, "SubAbility")?)?;
    done(&restore)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(Effect::LivingDeath)
}

pub(crate) fn fade_exile(script: &str) -> Result<crate::game::FadeTarget, String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("AB", "ChangeZone"),
        ("Cost", "SubCounter<1/FADE>"),
        ("Origin", "Battlefield"),
        ("Destination", "Exile"),
    ] {
        expect(&mut f, k, v)?;
    }
    let kind = match take(&mut f, "ValidTgts")? {
        "Creature" => crate::game::FadeTarget::Creature,
        "Land" => crate::game::FadeTarget::Land,
        _ => return Err("unsupported fade exile target".into()),
    };
    done(&f)?;
    Ok(kind)
}
pub(crate) fn return_linked_exile(script: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut trigger = fields(script)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Any"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, k, v)?;
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing leave-play ability")?,
    )?;
    done(&trigger)?;
    let (api, filter, value) = match action.get("DB") {
        Some(&"ChangeZoneAll") => ("ChangeZoneAll", "ChangeType", "Card.ExiledWithSource"),
        _ => ("ChangeZone", "Defined", "ExiledWith"),
    };
    expect(&mut action, "DB", api)?;
    expect(&mut action, filter, value)?;
    expect(&mut action, "Origin", "Exile")?;
    expect(&mut action, "Destination", "Battlefield")?;
    done(&action)
}
