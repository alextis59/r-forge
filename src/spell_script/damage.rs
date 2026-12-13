//! Continuous damage, life and counter rules on battlefield permanents.
use super::{done, expect, fields, take};

pub(super) fn counted_player_damage<'a>(
    repeat: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::CountedPlayerDamage<'a>, String> {
    use crate::game::{CountedPlayerDamage, validity::battlefield_filter_supported};

    expect(repeat, "DamageMap", "True")?;
    let opponents_only = match take(repeat, "RepeatPlayers")? {
        "Player" => false,
        "Opponent" | "Player.Opponent" => true,
        _ => return Err("unsupported repeated damage recipients".into()),
    };
    let price_of_progress_ai = match repeat.remove("AILogic") {
        None => false,
        Some("PriceOfProgress") => true,
        _ => return Err("unsupported repeated damage strategy".into()),
    };
    let mut damage = fields(
        vars.get(take(repeat, "RepeatSubAbility")?)
            .ok_or("missing repeated damage ability")?,
    )?;
    expect(&mut damage, "DB", "DealDamage")?;
    expect(&mut damage, "Defined", "Remembered")?;
    let count = vars
        .get(take(&mut damage, "NumDmg")?)
        .and_then(|expr| expr.strip_prefix("Count$Valid "))
        .ok_or("unsupported repeated damage amount")?;
    done(&damage)?;
    let (filter, multiplier) = match count.split_once("/Times.") {
        Some((filter, number)) => (
            filter,
            number.parse().map_err(|_| "invalid damage multiplier")?,
        ),
        None => (count, 1),
    };
    let filter = filter
        .strip_suffix("+RememberedPlayerCtrl")
        .or_else(|| filter.strip_suffix(".RememberedPlayerCtrl"))
        .filter(|filter| battlefield_filter_supported(filter))
        .ok_or("unsupported permanents counted for repeated damage")?;
    Ok(CountedPlayerDamage {
        filter,
        multiplier,
        opponents_only,
        price_of_progress_ai,
    })
}

pub(crate) fn exile_graveyard_for_damage(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (field, value) in [
        ("Event", "DamageDone"),
        ("ActiveZones", "Battlefield"),
        ("ValidTarget", "You"),
    ] {
        expect(&mut rule, field, value)?;
    }
    let mut exile = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing damage exile")?,
    )?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Hidden", "True"),
        ("Mandatory", "True"),
        ("ChangeType", "Card"),
        ("DefinedPlayer", "ReplacedTarget"),
        ("Origin", "Graveyard"),
        ("Destination", "Exile"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut exile, field, value)?;
    }
    let amount = take(&mut exile, "ChangeNum")?;
    if vars.get(amount) != Some(&"ReplaceCount$DamageAmount")
        || vars.get(take(&mut exile, "ConditionCheckSVar")?)
            != Some(&"Count$ValidGraveyard Card.YouOwn")
        || take(&mut exile, "ConditionSVarCompare")?.strip_prefix("GE") != Some(amount)
    {
        return Err("unsupported damage exile quantity or condition".into());
    }
    let mut lose = fields(
        vars.get(take(&mut exile, "SubAbility")?)
            .ok_or("missing loss after damage exile")?,
    )?;
    expect(&mut lose, "DB", "LosesGame")?;
    expect(&mut lose, "Defined", "You")?;
    if vars.get(take(&mut lose, "ConditionCheckSVar")?)
        != Some(&"Count$ValidExile Card.IsRemembered")
        || take(&mut lose, "ConditionSVarCompare")?.strip_prefix("LT") != Some(amount)
    {
        return Err("unsupported loss condition after damage exile".into());
    }
    let mut cleanup = fields(
        vars.get(take(&mut lose, "SubAbility")?)
            .ok_or("missing damage exile cleanup")?,
    )?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    rule.remove("Description");
    for action in [&rule, &exile, &lose, &cleanup] {
        done(action)?;
    }
    Ok(())
}
use std::collections::HashMap;

pub(crate) fn prevented_damage_trigger(
    raw: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut trigger = fields(raw)?;
    for (key, value) in [
        ("Mode", "DamagePreventedOnce"),
        ("ValidTarget", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing prevented damage trigger")?,
    )?;
    done(&trigger)?;
    for (key, value) in [
        ("DB", "PutCounter"),
        ("Defined", "Self"),
        ("CounterType", "P1P1"),
    ] {
        expect(&mut action, key, value)?;
    }
    if vars.get(take(&mut action, "CounterNum")?) != Some(&"TriggerCount$DamageAmount") {
        return Err("unsupported prevented damage counter count".into());
    }
    done(&action)
}

pub(crate) fn counter_prevention(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::CounterPrevention, String> {
    use crate::game::{CounterChange, CounterPrevention, StatCounter};
    let mut rule = fields(line)?;
    for (key, value) in [
        ("Event", "DamageDone"),
        ("ActiveZones", "Battlefield"),
        ("PreventionEffect", "True"),
    ] {
        expect(&mut rule, key, value)?;
    }
    let requires_plus_counter = match take(&mut rule, "ValidTarget")? {
        "Card.Self" => false,
        "Card.Self+counters_GE1_P1P1" => true,
        _ => return Err("unsupported prevention recipient".into()),
    };
    let combat = match rule.remove("IsCombat") {
        None => None,
        Some("True") => Some(true),
        Some("False") => Some(false),
        _ => return Err("invalid combat requirement".into()),
    };
    let even_if_unpreventable = match rule.remove("AlwaysReplace") {
        None | Some("False") => false,
        Some("True") => true,
        _ => return Err("invalid prevention replacement flag".into()),
    };
    rule.remove("Description");
    let mut action = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing damage replacement action")?,
    )?;
    done(&rule)?;
    if !matches!(take(&mut action, "Defined")?, "Self" | "ReplacedTarget") {
        return Err("unsupported prevention counter recipient".into());
    }
    let change = match (take(&mut action, "DB")?, take(&mut action, "CounterType")?) {
        ("PutCounter", "P1P1") => CounterChange::Add(StatCounter::Plus),
        ("PutCounter", "M1M1") => CounterChange::Add(StatCounter::Minus),
        ("RemoveCounter", "P1P1") => CounterChange::RemovePlus,
        _ => return Err("unsupported prevention counter action".into()),
    };
    let amount = take(&mut action, "CounterNum")?;
    let fixed_amount = if vars.get(amount) == Some(&"ReplaceCount$DamageAmount") {
        None
    } else {
        Some(
            amount
                .parse()
                .map_err(|_| "unsupported prevention counter count")?,
        )
    };
    done(&action)?;
    Ok(CounterPrevention {
        change,
        fixed_amount,
        requires_plus_counter,
        combat,
        even_if_unpreventable,
    })
}

pub(super) fn brawl<'a>(
    mut pump: HashMap<&str, &'a str>,
    next: Option<&str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    expect(&mut pump, "ValidTgts", "Creature.OppCtrl")?;
    expect(&mut pump, "RememberTargets", "True")?;
    pump.remove("TgtPrompt");
    done(&pump)?;
    let mut outward = fields(
        next.and_then(|k| vars.get(k))
            .ok_or("missing group damage")?,
    )?;
    for (key, value) in [
        ("DB", "DamageAll"),
        (
            "ValidCards",
            "Creature.!IsRemembered+ControlledBy TargetedController",
        ),
        ("DamageSource", "Targeted"),
        ("NumDmg", "Remembered$CardPower"),
    ] {
        expect(&mut outward, key, value)?;
    }
    outward.remove("StackDescription");
    let mut inward = fields(
        vars.get(take(&mut outward, "SubAbility")?)
            .ok_or("missing return damage")?,
    )?;
    done(&outward)?;
    for (key, value) in [
        ("DB", "EachDamage"),
        (
            "ValidCards",
            "Creature.!IsRemembered+ControlledBy TargetedController",
        ),
        ("NumDmg", "Count$CardPower"),
        ("Defined", "Remembered"),
    ] {
        expect(&mut inward, key, value)?;
    }
    inward.remove("StackDescription");
    let mut cleanup = fields(
        vars.get(take(&mut inward, "SubAbility")?)
            .ok_or("missing damage cleanup")?,
    )?;
    done(&inward)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)
}

pub(crate) fn continuous(
    line: &str,
    vars: &HashMap<&str, &str>,
    rules: &mut crate::game::DamageRules,
) -> Result<bool, String> {
    let mut f = fields(line)?;
    let mode = take(&mut f, "Mode")?;
    f.remove("Description");
    let field = match mode {
        "CantChangeLife" if f.get("ValidPlayer") == Some(&"You") => {
            expect(&mut f, "ValidPlayer", "You")?;
            &mut rules.freeze_controller_life
        }
        "CantGainLife" if f.get("ValidPlayer") == Some(&"Player") => {
            expect(&mut f, "ValidPlayer", "Player")?;
            &mut rules.no_gain
        }
        "CantPreventDamage" if f.is_empty() => &mut rules.unpreventable,
        "WitherDamage" if f.is_empty() => &mut rules.wither,
        "CantPutCounter"
            if f.get("CounterType") == Some(&"POISON") && f.get("ValidPlayer") == Some(&"You") =>
        {
            expect(&mut f, "CounterType", "POISON")?;
            expect(&mut f, "ValidPlayer", "You")?;
            &mut rules.no_poison
        }
        "CantPutCounter"
            if f.get("CounterType") == Some(&"M1M1")
                && f.get("ValidCard") == Some(&"Creature.YouCtrl") =>
        {
            expect(&mut f, "CounterType", "M1M1")?;
            expect(&mut f, "ValidCard", "Creature.YouCtrl")?;
            &mut rules.no_minus
        }
        "Continuous"
            if f.get("Affected") == Some(&"Creature.OppCtrl")
                && f.get("RemoveKeyword") == Some(&"Infect") =>
        {
            expect(&mut f, "Affected", "Creature.OppCtrl")?;
            expect(&mut f, "RemoveKeyword", "Infect")?;
            &mut rules.strip_infect
        }
        "Continuous"
            if f.get("Affected") == Some(&"Creature.YouCtrl+withPersist")
                && f.contains_key("AddSVar") =>
        {
            expect(&mut f, "Affected", "Creature.YouCtrl+withPersist")?;
            if vars.get(take(&mut f, "AddSVar")?) != Some(&"SVar:SacMe:3") {
                return Err("unsupported granted persist preference".into());
            }
            &mut rules.prefer_persist
        }
        _ => return Ok(false),
    };
    done(&f)?;
    *field = true;
    Ok(true)
}

pub(crate) fn life_floor(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::LifeFloor, String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Event", "LifeReduced")?;
    expect(&mut rule, "ActiveZones", "Battlefield")?;
    expect(&mut rule, "IsDamage", "True")?;
    let threshold = take(&mut rule, "ValidPlayer")?
        .strip_prefix("You.lifeGE")
        .ok_or("unsupported life floor player")?;
    if take(&mut rule, "Result")?.strip_prefix("LT") != Some(threshold) {
        return Err("unsupported life floor condition".into());
    }
    let minimum: i32 = threshold.parse().map_err(|_| "invalid life floor")?;
    if minimum < 0 {
        return Err("negative life floor".into());
    }
    let requires_creature = match rule.remove("IsPresent") {
        None => false,
        Some("Creature.YouCtrl") => true,
        _ => return Err("unsupported life floor permanent".into()),
    };
    let mut action = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing life reduction")?,
    )?;
    rule.remove("Description");
    done(&rule)?;
    expect(&mut action, "DB", "ReplaceEffect")?;
    expect(&mut action, "VarName", "Amount")?;
    let difference = vars
        .get(take(&mut action, "VarValue")?)
        .and_then(|v| v.strip_prefix("ReplaceCount$Amount/LimitMax."))
        .ok_or("unsupported life loss limit")?;
    if vars
        .get(difference)
        .and_then(|v| v.strip_prefix("Count$YourLifeTotal/Minus."))
        != Some(threshold)
    {
        return Err("mismatched life floor".into());
    }
    done(&action)?;
    Ok(crate::game::LifeFloor {
        minimum,
        requires_creature,
    })
}

pub(crate) fn double_life_loss_on_own_turn(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (key, value) in [
        ("Event", "LifeReduced"),
        ("ActiveZones", "Battlefield"),
        ("ValidPlayer", "Opponent"),
        ("PlayerTurn", "True"),
    ] {
        expect(&mut rule, key, value)?;
    }
    let mut action = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing life loss multiplier")?,
    )?;
    rule.remove("Description");
    done(&rule)?;
    expect(&mut action, "DB", "ReplaceEffect")?;
    expect(&mut action, "VarName", "Amount")?;
    expect(&mut action, "VarValue", "ReplaceCount$Amount/Twice")?;
    done(&action)
}

pub(crate) fn prevent_monarch_damage_life_loss(line: &str) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (key, value) in [
        ("Event", "LifeReduced"),
        ("ValidPlayer", "You"),
        ("IsDamage", "True"),
        ("Monarch", "True"),
        ("Layer", "CantHappen"),
        ("ActiveZones", "Battlefield"),
    ] {
        expect(&mut rule, key, value)?;
    }
    rule.remove("Description");
    done(&rule)
}

pub(crate) fn cost_per_extra_target(
    line: &str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<(), String> {
    let mut f = super::fields(line)?;
    for (key, value) in [
        ("Mode", "RaiseCost"),
        ("ValidCard", "Card.Self"),
        ("Type", "Spell"),
        ("Relative", "True"),
        ("EffectZone", "All"),
    ] {
        super::expect(&mut f, key, value)?;
    }
    let amount = super::take(&mut f, "Amount")?;
    if vars.get(amount) != Some(&"TargetedObjects$Amount/Minus.1") {
        return Err("unsupported per-target cost".into());
    }
    f.remove("Description");
    super::done(&f)
}

pub(crate) fn evenly_divided_x(
    f: &mut std::collections::HashMap<&str, &str>,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<(), String> {
    for (key, value) in [
        ("ValidTgts", "Any"),
        ("NumDmg", "X"),
        ("TargetMin", "0"),
        ("DivideEvenly", "RoundedDown"),
    ] {
        super::expect(f, key, value)?;
    }
    let max = super::take(f, "TargetMax")?;
    if vars.get("X") != Some(&"Count$xPaid")
        || vars.get(max) != Some(&"SVar$MaxPlayers/Plus.MaxPermanents")
        || vars.get("MaxPlayers") != Some(&"PlayerCountPlayers$Amount")
        || vars.get("MaxPermanents") != Some(&"Count$Valid Any")
    {
        return Err("unsupported even damage division".into());
    }
    Ok(())
}

pub(crate) fn self_prevention(line: &str) -> Result<crate::game::SelfDamagePrevention, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Event", "DamageDone"),
        ("ValidTarget", "Card.Self"),
        ("Prevent", "True"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    if let Some(zone) = f.remove("ActiveZones")
        && zone != "Battlefield"
    {
        return Err("unsupported self-prevention zone".into());
    }
    let controller_turn = match f.remove("PlayerTurn") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported self-prevention turn".into()),
    };
    let combat = match f.remove("IsCombat") {
        None => None,
        Some("True") => Some(true),
        Some("False") => Some(false),
        _ => return Err("unsupported self-prevention combat condition".into()),
    };
    let maximum = f
        .remove("DamageAmount")
        .map(|amount| {
            amount
                .strip_prefix("LE")
                .and_then(|n| n.parse().ok())
                .ok_or("unsupported self-prevention damage limit")
        })
        .transpose()?;
    done(&f)?;
    Ok(crate::game::SelfDamagePrevention {
        controller_turn,
        combat,
        maximum,
    })
}

pub(crate) fn empty_library_form(
    line: &str,
) -> Result<crate::game::animation::Animation<'_>, String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Mode", "Continuous")?;
    expect(&mut rule, "AffectedDefined", "Self")?;
    super::draw_triggers::require_empty_library(&mut rule)?;
    let power = take(&mut rule, "SetPower")?
        .parse()
        .map_err(|_| "invalid empty-library power")?;
    let toughness = take(&mut rule, "SetToughness")?
        .parse()
        .map_err(|_| "invalid empty-library toughness")?;
    let mut keywords = crate::game::Keywords::default();
    if let Some(granted) = rule.remove("AddKeyword") {
        for keyword in granted.split(" & ") {
            match keyword {
                "Flying" => keywords.flying = true,
                "Vigilance" => keywords.vigilance = true,
                _ => return Err(format!("unsupported empty-library keyword {keyword}")),
            }
        }
    }
    rule.remove("Description");
    done(&rule)?;
    Ok(crate::game::animation::Animation {
        power,
        toughness,
        keywords,
        ..Default::default()
    })
}

pub(crate) fn own_turn_creature(
    line: &str,
) -> Result<crate::game::animation::Animation<'_>, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Self"),
        ("EffectZone", "Battlefield"),
        ("Condition", "PlayerTurn"),
        ("AddKeyword", "Indestructible"),
    ] {
        expect(&mut f, k, v)?;
    }
    let types = take(&mut f, "AddType")?;
    if !types.split(" & ").any(|t| t == "Creature")
        || types
            .split(" & ")
            .any(|t| t != "Creature" && !crate::game::animation::creature_type(t))
    {
        return Err("unsupported own-turn creature types".into());
    }
    let power = take(&mut f, "SetPower")?
        .parse()
        .map_err(|_| "invalid own-turn power")?;
    let toughness = take(&mut f, "SetToughness")?
        .parse()
        .map_err(|_| "invalid own-turn toughness")?;
    f.remove("Description");
    done(&f)?;
    Ok(crate::game::animation::Animation {
        cost: crate::mana::ManaCost::ZERO,
        power,
        toughness,
        types,
        name: None,
        permanent: true,
        colors: None,
        all_types: false,
        types_only: false,
        remove_types: false,
        remove_card_types: false,
        keywords: crate::game::Keywords {
            indestructible: true,
            ..Default::default()
        },
        lifelink: false,
        deathtouch: false,
    })
}
