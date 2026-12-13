use super::{done, expect, fields, loyalty::sub, take};
use std::collections::HashMap;

pub(crate) fn return_transformed<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<crate::game::TokenEffect<'a>>, String> {
    let mut trigger = fields(line)?;
    if trigger.get("ValidCard") != Some(&"Creature.!token+Other+YouCtrl") {
        return Ok(None);
    }
    let mut exile = sub(&mut trigger, "Execute", vars)?;
    if exile.get("DB") != Some(&"ChangeZone") || exile.get("Destination") != Some(&"Exile") {
        return Ok(None);
    }
    if exile
        .get("SubAbility")
        .and_then(|key| vars.get(key))
        .and_then(|script| crate::ability::field(script, "Transformed"))
        != Some("True")
    {
        return Ok(None);
    }
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Creature.!token+Other+YouCtrl"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    trigger.remove("TriggerDescription");
    done(&trigger)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Exile"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut exile, key, value)?;
    }
    let mut returning = sub(&mut exile, "SubAbility", vars)?;
    done(&exile)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "Remembered"),
        ("Origin", "Exile"),
        ("Destination", "Battlefield"),
        ("Transformed", "True"),
        ("ForgetOtherRemembered", "True"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut returning, key, value)?;
    }
    let mut token = sub(&mut returning, "SubAbility", vars)?;
    done(&returning)?;
    for (key, value) in [
        ("DB", "Token"),
        ("ConditionDefined", "Remembered"),
        ("ConditionPresent", "Card"),
        ("ConditionCompare", "GE1"),
    ] {
        expect(&mut token, key, value)?;
    }
    let mut cleanup = sub(&mut token, "SubAbility", vars)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    let effect = super::token_effect(&mut token, vars)?;
    done(&token)?;
    Ok(Some(effect))
}

pub(crate) fn return_to_hand(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<Option<crate::game::death_recovery::SelfReturn>, String> {
    let mut trigger = fields(line)?;
    if trigger.get("Mode") != Some(&"ChangesZone")
        || trigger.get("Origin") != Some(&"Battlefield")
        || trigger.get("Destination") != Some(&"Graveyard")
    {
        return Ok(None);
    }
    let (only_owned, creature) = match trigger.get("ValidCard").copied() {
        Some("Card.Self") => (false, false),
        Some("Card.Self+YouOwn") => (true, false),
        Some("Card.Self+Creature") => (false, true),
        _ => return Ok(None),
    };
    let Some(text) = trigger.get("Execute").and_then(|k| vars.get(k)) else {
        return Ok(None);
    };
    let mut effect = fields(text)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Hand"),
        ("Defined", "TriggeredNewCardLKICopy"),
    ] {
        if effect.remove(key) != Some(value) {
            return Ok(None);
        }
    }
    done(&effect)?;
    for key in ["Mode", "Origin", "Destination", "ValidCard", "Execute"] {
        trigger.remove(key);
    }
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let optional = match trigger.remove("OptionalDecider") {
        None => false,
        Some("You") => true,
        _ => return Err("unsupported return to hand decider".into()),
    };
    done(&trigger)?;
    Ok(Some(crate::game::death_recovery::SelfReturn {
        only_owned,
        creature,
        optional,
    }))
}

pub(crate) fn suspend(line: &str, vars: &HashMap<&str, &str>) -> Result<Option<u16>, String> {
    let mut trigger = fields(line)?;
    let lookup = |name: &str| fields(vars.get(name).ok_or("missing death suspend effect")?);
    if trigger.get("Destination") != Some(&"Graveyard") {
        return Ok(None);
    }
    let Some(action) = trigger.get("Execute").and_then(|k| vars.get(k)) else {
        return Ok(None);
    };
    if crate::ability::field(action, "Destination") != Some("Exile")
        || crate::ability::field(action, "Defined") != Some("TriggeredNewCardLKICopy")
    {
        return Ok(None);
    }
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    trigger.remove("Execute");
    done(&trigger)?;
    let mut exile = fields(action)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Exile"),
        ("Defined", "TriggeredNewCardLKICopy"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut exile, key, value)?;
    }
    let mut counters = lookup(take(&mut exile, "SubAbility")?)?;
    done(&exile)?;
    for (key, value) in [
        ("DB", "PutCounter"),
        ("Defined", "Remembered"),
        ("CounterType", "TIME"),
    ] {
        expect(&mut counters, key, value)?;
    }
    let time = take(&mut counters, "CounterNum")?
        .parse()
        .map_err(|_| "invalid suspend time")?;
    let mut grant = lookup(take(&mut counters, "SubAbility")?)?;
    done(&counters)?;
    for (key, value) in [
        ("DB", "Pump"),
        ("Defined", "Remembered"),
        ("KW", "Suspend"),
        ("PumpZone", "Exile"),
        ("Duration", "Permanent"),
    ] {
        expect(&mut grant, key, value)?;
    }
    let mut cleanup = lookup(take(&mut grant, "SubAbility")?)?;
    done(&grant)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(Some(time))
}

pub(super) fn take_permanent_exile(action: &mut HashMap<&str, &str>) -> Result<(), String> {
    for (key, value) in [
        ("ValidTgts", "Permanent"),
        ("Origin", "Battlefield"),
        ("Destination", "Exile"),
    ] {
        expect(action, key, value)?;
    }
    action.remove("TgtPrompt");
    done(action)
}

pub(crate) fn exiles_permanent(line: &str, vars: &HashMap<&str, &str>) -> Result<bool, String> {
    let mut trigger = fields(line)?;
    if trigger.get("Origin") != Some(&"Battlefield")
        || trigger.get("Destination") != Some(&"Graveyard")
    {
        return Ok(false);
    }
    let Some(raw) = trigger.get("Execute").and_then(|key| vars.get(key)) else {
        return Ok(false);
    };
    let mut action = fields(raw)?;
    if action.get("DB") != Some(&"ChangeZone")
        || action.get("ValidTgts") != Some(&"Permanent")
        || action.get("Destination") != Some(&"Exile")
    {
        return Ok(false);
    }
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    trigger.remove("Execute");
    trigger.remove("Secondary");
    done(&trigger)?;
    action.remove("DB");
    take_permanent_exile(&mut action)?;
    Ok(true)
}

pub(crate) fn opponent_sacrifices(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::DeathSacrifice, String> {
    use crate::game::DeathSacrifice;
    let mut trigger = fields(line)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
    ] {
        expect(&mut trigger, k, v)?;
    }
    match take(&mut trigger, "ValidCard")? {
        "Creature.YouCtrl" | "Card.Self,Creature.Other+YouCtrl" => {}
        _ => return Err("unsupported sacrifice death trigger".into()),
    }
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing triggered sacrifice")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "Sacrifice")?;
    let rule = match take(&mut action, "Defined")? {
        "Player.Other" => DeathSacrifice::OtherPlayers,
        "Player.Opponent" => DeathSacrifice::Opponents,
        _ => return Err("unsupported sacrificing player".into()),
    };
    expect(&mut action, "SacValid", "Creature")?;
    done(&action)?;
    Ok(rule)
}

pub(crate) fn shuffle_instead(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut replacement = fields(line)?;
    for (k, v) in [
        ("Event", "Moved"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut replacement, k, v)?;
    }
    replacement.remove("Description");
    let mut action = fields(
        vars.get(take(&mut replacement, "ReplaceWith")?)
            .ok_or("missing graveyard replacement")?,
    )?;
    done(&replacement)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Hidden", "True"),
        ("Origin", "All"),
        ("Destination", "Library"),
        ("Defined", "ReplacedCard"),
        ("Reveal", "True"),
        ("Shuffle", "True"),
    ] {
        expect(&mut action, k, v)?;
    }
    done(&action)
}

pub(crate) fn exile_instead(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::GraveyardExileRule, String> {
    use crate::game::GraveyardExileRule;
    let mut r = fields(line)?;
    for (key, value) in [
        ("Event", "Moved"),
        ("ActiveZones", "Battlefield"),
        ("Destination", "Graveyard"),
    ] {
        expect(&mut r, key, value)?;
    }
    let mut rule = match (r.remove("ValidCard"), r.remove("ValidLKI")) {
        (Some("Card"), None) => GraveyardExileRule::All,
        (Some("Card.!token+OppOwn"), None) => GraveyardExileRule::OpposingNontoken,
        (Some("Instant,Sorcery"), None) => GraveyardExileRule::InstantOrSorcery,
        (None, Some("Creature.OppCtrl")) => {
            expect(&mut r, "Origin", "Battlefield")?;
            GraveyardExileRule::OpposingCreatureDeaths
        }
        _ => return Err("unsupported graveyard exile replacement filter".into()),
    };
    r.remove("Description");
    let mut action = fields(
        vars.get(take(&mut r, "ReplaceWith")?)
            .ok_or("missing graveyard exile effect")?,
    )?;
    done(&r)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Hidden", "True"),
        ("Origin", "All"),
        ("Destination", "Exile"),
        ("Defined", "ReplacedCard"),
    ] {
        expect(&mut action, key, value)?;
    }
    if let Some(counter) = action.remove("WithCountersType") {
        if counter != "VOID" || rule != GraveyardExileRule::OpposingNontoken {
            return Err("unsupported exile replacement counter".into());
        }
        rule = GraveyardExileRule::OpposingNontokenWithVoid;
    }
    done(&action)?;
    Ok(rule)
}

pub(crate) fn exile_for_token<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::TokenEffect<'a>, String> {
    let mut r = fields(line)?;
    for (key, value) in [
        ("Event", "Moved"),
        ("ActiveZones", "Battlefield"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidLKI", "Creature.!token+OppCtrl"),
    ] {
        expect(&mut r, key, value)?;
    }
    r.remove("Description");
    let mut movement = fields(
        vars.get(take(&mut r, "ReplaceWith")?)
            .ok_or("missing death replacement effect")?,
    )?;
    done(&r)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Exile"),
        ("Defined", "ReplacedCard"),
    ] {
        expect(&mut movement, key, value)?;
    }
    let mut creation = fields(
        vars.get(take(&mut movement, "SubAbility")?)
            .ok_or("missing replacement token")?,
    )?;
    done(&movement)?;
    expect(&mut creation, "DB", "Token")?;
    let token = super::token_effect(&mut creation, vars)?;
    done(&creation)?;
    if token.opponent || !matches!(token.count, crate::game::TokenCount::Fixed(_)) {
        return Err("unsupported death replacement token recipient or count".into());
    }
    Ok(token)
}

pub(crate) fn sacrifice_for_counters<'a>(
    line: &'a str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::sacrifice_counters::Ability<'a>, String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "PutCounter")?;
    expect(&mut f, "CounterType", "P1P1")?;
    let (mana, cost) = take(&mut f, "Cost")?
        .split_once("Sac<1/")
        .ok_or("expected sacrifice cost")?;
    let selector = cost
        .strip_suffix('>')
        .ok_or("invalid sacrifice cost")?
        .split('/')
        .next()
        .unwrap();
    if !selector.split(';').all(|clause| {
        let ty = clause.strip_suffix(".Other").unwrap_or(clause);
        matches!(ty, "Permanent" | "Card") || crate::game::validity::type_name(ty).is_some()
    }) {
        return Err("unsupported sacrifice selector for counters".into());
    }
    let cost: crate::mana::ManaCost = if mana.trim().is_empty() {
        crate::mana::ManaCost::ZERO
    } else {
        mana.trim().parse()?
    };
    let count = take(&mut f, "CounterNum")?
        .parse()
        .map_err(|_| "invalid counter count")?;
    if cost.x_symbols != 0 {
        return Err("unsupported X in sacrifice cost".into());
    }
    let mut gain_life = 0;
    if let Some(key) = f.remove("SubAbility") {
        let mut sub = fields(vars.get(key).ok_or("missing sacrifice follow-up")?)?;
        expect(&mut sub, "DB", "GainLife")?;
        if sub.contains_key("Defined") {
            expect(&mut sub, "Defined", "You")?;
        }
        gain_life = take(&mut sub, "LifeAmount")?
            .parse()
            .map_err(|_| "variable life gain")?;
        done(&sub)?;
    }
    done(&f)?;
    Ok(crate::game::sacrifice_counters::Ability {
        cost,
        selector,
        gain_life,
        count,
    })
}

pub(crate) fn legendary_death_copy<'a>(
    line: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<crate::game::copy_tokens::Characteristics<'a>>, String> {
    let mut trigger = fields(line)?;
    if trigger.get("ValidCard") != Some(&"Creature.Legendary+Other+YouCtrl")
        || trigger
            .get("Execute")
            .and_then(|k| vars.get(k))
            .and_then(|a| crate::ability::field(a, "DB"))
            != Some("CopyPermanent")
    {
        return Ok(None);
    }
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("TriggerZones", "Battlefield"),
        ("ValidCard", "Creature.Legendary+Other+YouCtrl"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut action = fields(vars[take(&mut trigger, "Execute")?])?;
    done(&trigger)?;
    expect(&mut action, "DB", "CopyPermanent")?;
    expect(&mut action, "Defined", "TriggeredCardLKICopy")?;
    let nonlegendary = if action.contains_key("NonLegendary") {
        expect(&mut action, "NonLegendary", "True")?;
        true
    } else {
        false
    };
    let subtype = take(&mut action, "AddTypes")?;
    if !crate::game::animation::creature_type(subtype) {
        return Err("unsupported death copy subtype".into());
    }
    let colors = match take(&mut action, "AddColors")? {
        "White" => 1,
        "Blue" => 2,
        "Black" => 4,
        "Red" => 8,
        "Green" => 16,
        _ => return Err("unsupported death copy color".into()),
    };
    let power = take(&mut action, "SetPower")?
        .parse()
        .map_err(|_| "invalid death copy power")?;
    let toughness = take(&mut action, "SetToughness")?
        .parse()
        .map_err(|_| "invalid death copy toughness")?;
    done(&action)?;
    Ok(Some(crate::game::copy_tokens::Characteristics {
        subtype,
        colors,
        power,
        toughness,
        nonlegendary,
        replace_creature_types: false,
        replace_colors: false,
    }))
}

pub(crate) fn death_tokens<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<crate::game::zone_triggers::DeathTokens<'a>>, String> {
    let mut trigger = fields(line)?;
    if trigger.get("Origin") != Some(&"Battlefield")
        || trigger.get("Destination") != Some(&"Graveyard")
    {
        return Ok(None);
    }
    use crate::game::{
        characteristic_amount::Counter, zone_triggers::DeathTokenSubject as Subject,
    };
    let subject = match trigger.get("ValidCard").copied() {
        Some("Card.Self") => Subject::This,
        Some("Creature.Human+YouCtrl+Other,Card.Self") => Subject::ThisAndOtherControlled("Human"),
        Some("Creature.OppCtrl") => Subject::OpposingCreature,
        Some("Creature.YouCtrl+!token+HasCounters") => Subject::ControlledNontokenWithCounters,
        _ => return Ok(None),
    };
    let Some(raw) = trigger.get("Execute").and_then(|key| vars.get(key)) else {
        return Ok(None);
    };
    if crate::ability::field(raw, "DB") != Some("Token") {
        return Ok(None);
    }
    let mut action = fields(raw)?;
    expect(&mut trigger, "Mode", "ChangesZone")?;
    for key in ["ValidCard", "Origin", "Destination", "Execute"] {
        trigger.remove(key);
    }
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    done(&trigger)?;
    action.remove("DB");
    let counter_amount = action
        .get("TokenAmount")
        .and_then(|amount| vars.get(amount))
        .and_then(|expression| expression.strip_prefix("TriggeredCard$CardCounters."))
        .map(|name| Counter::parse(name).ok_or("unsupported counter on dying permanent"))
        .transpose()?;
    if counter_amount.is_some() {
        action.remove("TokenAmount");
    }
    if action.get("TokenOwner") == Some(&"TriggeredCardController")
        && subject != Subject::OpposingCreature
    {
        action.remove("TokenOwner");
    }
    let token = super::token_effect(&mut action, vars)?;
    done(&action)?;
    if token.count == crate::game::TokenCount::PaidX {
        return Err("unsupported death token X".into());
    }
    Ok(Some(crate::game::zone_triggers::DeathTokens {
        effect: token,
        subject,
        counter_amount,
    }))
}

pub(crate) fn destroy_damage_source(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::DestroyDamageSource, String> {
    use crate::game::DestroyDamageSource;
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "DamageDone")?;
    expect(&mut trigger, "ValidTarget", "You")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let rule = match take(&mut trigger, "ValidSource")? {
        "Human" => DestroyDamageSource::Human,
        "Creature.inZoneBattlefield" => DestroyDamageSource::BattlefieldCreature,
        _ => return Err("unsupported damaging source filter".into()),
    };
    let mut destroy = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing destroy effect")?,
    )?;
    done(&trigger)?;
    expect(&mut destroy, "DB", "Destroy")?;
    expect(&mut destroy, "Defined", "TriggeredSourceLKICopy")?;
    done(&destroy)?;
    Ok(rule)
}

pub(crate) fn graveyard_shuffle(
    trigger: &str,
    action: &str,
) -> Result<crate::game::GraveyardShuffle, String> {
    use crate::game::GraveyardShuffle;
    let mut t = super::fields(trigger)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Any"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
    ] {
        super::expect(&mut t, key, value)?;
    }
    super::take(&mut t, "Execute")?;
    super::done(&t)?;
    let mut f = super::fields(action)?;
    for (key, value) in [
        ("Origin", "Graveyard"),
        ("Destination", "Library"),
        ("Shuffle", "True"),
    ] {
        super::expect(&mut f, key, value)?;
    }
    let rule = match super::take(&mut f, "DB")? {
        "ChangeZone" => {
            super::expect(&mut f, "Defined", "TriggeredCardLKICopy")?;
            GraveyardShuffle::SelfCard
        }
        "ChangeZoneAll" => {
            super::expect(&mut f, "Defined", "TriggeredCardOwner")?;
            super::expect(&mut f, "ChangeType", "Card")?;
            GraveyardShuffle::AllCards
        }
        _ => return Err("unsupported graveyard shuffle".into()),
    };
    super::done(&f)?;
    Ok(rule)
}

pub(crate) fn draw(script: &str, vars: &HashMap<&str, &str>) -> Result<Option<u16>, String> {
    let get = |k| crate::ability::field(script, k);
    if get("Origin") != Some("Battlefield")
        || get("Destination") != Some("Graveyard")
        || get("ValidCard") != Some("Card.Self")
    {
        return Ok(None);
    }
    let Some(action) = get("Execute").and_then(|k| vars.get(k)) else {
        return Ok(None);
    };
    if crate::ability::field(action, "DB") != Some("Draw")
        || crate::ability::field(action, "Defined") != Some("TriggeredCardController")
    {
        return Ok(None);
    }
    let mut t = fields(script)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut t, k, v)?;
    }
    t.remove("Execute");
    done(&t)?;
    let mut a = fields(action)?;
    expect(&mut a, "DB", "Draw")?;
    expect(&mut a, "Defined", "TriggeredCardController")?;
    let amount = a
        .remove("NumCards")
        .unwrap_or("1")
        .parse::<u16>()
        .map_err(|_| "invalid death draw count")?;
    done(&a)?;
    Ok(Some(amount))
}

pub(crate) fn creature_budget(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<Option<u16>, String> {
    let get = |field| crate::ability::field(script, field);
    if get("Origin") != Some("Battlefield")
        || get("Destination") != Some("Graveyard")
        || get("ValidCard") != Some("Card.Self")
    {
        return Ok(None);
    }
    let Some(action) = get("Execute").and_then(|key| vars.get(key)) else {
        return Ok(None);
    };
    if crate::ability::field(action, "Origin") != Some("Library")
        || crate::ability::field(action, "WithTotalCMC").is_none()
    {
        return Ok(None);
    }
    let mut trigger = fields(script)?;
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    trigger.remove("Execute");
    done(&trigger)?;
    let mut action = fields(action)?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Library"),
        ("Destination", "Battlefield"),
        ("ChangeType", "Creature.YouCtrl"),
    ] {
        expect(&mut action, field, value)?;
    }
    let amount = take(&mut action, "ChangeNum")?;
    if vars.get(amount) != Some(&"Count$ValidLibrary Creature.YouCtrl") {
        return Err("unsupported creature search count".into());
    }
    let budget = take(&mut action, "WithTotalCMC")?
        .parse()
        .map_err(|_| "invalid creature search mana-value budget")?;
    done(&action)?;
    Ok(Some(budget))
}

pub(crate) fn gain_for_creature_damaged_by_source(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut t = fields(script)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Creature.DamagedBy"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut t, key, value)?;
    }
    let mut f = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing damaged creature death effect")?,
    )?;
    done(&t)?;
    expect(&mut f, "DB", "GainLife")?;
    expect(&mut f, "Defined", "You")?;
    if vars.get(take(&mut f, "LifeAmount")?) != Some(&"TriggeredCard$CardToughness") {
        return Err("unsupported damage death life amount".into());
    }
    done(&f)
}

pub(crate) fn return_with_stun_on_death<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<u16, String> {
    let mut trigger = fields(script)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("ValidCard", "Card.Self+!HasCounters"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut action = sub(&mut trigger, "Execute", vars)?;
    done(&trigger)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
        ("Tapped", "True"),
        ("Defined", "TriggeredCard"),
        ("WithCountersType", "STUN"),
    ] {
        expect(&mut action, key, value)?;
    }
    let count = take(&mut action, "WithCountersAmount")?
        .parse()
        .map_err(|_| "invalid stun counter count")?;
    done(&action)?;
    Ok(count)
}
