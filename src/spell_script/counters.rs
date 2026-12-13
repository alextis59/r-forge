use super::{done, expect, fields, take};
use crate::game::{
    AttackTrigger, CounterFilter, CounterModifier, CounterReplacement, CounterScope, EntryCounters,
    TokenMultiplier,
};
use std::collections::HashMap;

type Fields<'a> = HashMap<&'a str, &'a str>;

pub(crate) fn player_energy(mut action: Fields<'_>) -> Result<u16, String> {
    expect(&mut action, "DB", "PutCounter")?;
    expect(&mut action, "Defined", "You")?;
    expect(&mut action, "CounterType", "ENERGY")?;
    let amount = action
        .remove("CounterNum")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid energy counter count")?;
    done(&action)?;
    Ok(amount)
}

pub(crate) fn permanent_graveyard_energy(trigger: &str, action: &str) -> Result<u16, String> {
    let mut trigger = fields(trigger)?;
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Permanent.YouCtrl"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    player_energy(fields(action)?)
}

pub(crate) fn owned_graveyard_counter_removal(
    trigger: &str,
    action: &str,
) -> Result<crate::game::zone_triggers::GraveyardCounterRemoval, String> {
    let mut trigger = fields(trigger)?;
    for (field, value) in [
        ("Mode", "ChangesZoneAll"),
        ("Origin", "Any"),
        ("Destination", "Graveyard"),
        ("ValidCards", "Permanent.YouOwn+!token"),
        ("TriggerZones", "Battlefield"),
        ("NoResolvingCheck", "True"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    take(&mut trigger, "Execute")?;
    let threshold = take(&mut trigger, "IsPresent")?
        .strip_prefix("Card.Self+counters_GE")
        .and_then(|v| v.strip_suffix("_M1M1"))
        .ok_or("unsupported self counter requirement")?;
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "RemoveCounter")?;
    expect(&mut action, "Defined", "Self")?;
    expect(&mut action, "CounterType", "M1M1")?;
    let amount = take(&mut action, "CounterNum")?
        .parse()
        .map_err(|_| "invalid counter removal amount")?;
    done(&action)?;
    Ok(crate::game::zone_triggers::GraveyardCounterRemoval {
        threshold: threshold
            .parse()
            .map_err(|_| "invalid counter requirement")?,
        amount,
    })
}

fn replacement<'a>(
    script: &'a str,
    event: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<(Fields<'a>, Fields<'a>), String> {
    let mut rule = fields(script)?;
    expect(&mut rule, "Event", event)?;
    expect(&mut rule, "ActiveZones", "Battlefield")?;
    rule.remove("Description");
    let action = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing replacement effect")?,
    )?;
    Ok((rule, action))
}

pub(crate) fn add_counter<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<CounterReplacement, String> {
    let (mut rule, mut action) = replacement(script, "AddCounter", vars)?;
    expect(&mut action, "DB", "ReplaceCounter")?;
    let scope = match (rule.remove("ValidCard"), rule.remove("ValidPlayer")) {
        (Some("Card.Self"), None) => CounterScope::SelfCard,
        (Some("Permanent.YouCtrl+inZoneBattlefield"), None) => CounterScope::ControlledPermanent,
        (Some("Creature.YouCtrl" | "Creature.YouCtrl+inZoneBattlefield"), None) => {
            CounterScope::ControlledCreature
        }
        (Some("Artifact.YouCtrl+inZoneBattlefield,Creature.YouCtrl+inZoneBattlefield"), None) => {
            CounterScope::ControlledArtifactOrCreature
        }
        (Some("Creature.inZoneBattlefield"), None) => CounterScope::AnyCreature,
        (None, Some("You")) => CounterScope::ControlledPlayer,
        _ => return Err("unsupported counter recipient".into()),
    };
    let only_effects = match rule.remove("EffectOnly") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported counter source".into()),
    };
    let filter = match (
        rule.remove("ValidCounterType"),
        action.remove("ValidCounterType"),
    ) {
        (None, None) => CounterFilter::All,
        (Some("P1P1"), Some("P1P1")) => CounterFilter::Plus,
        (Some("M1M1"), Some("M1M1")) => CounterFilter::Minus,
        _ => return Err("unsupported counter filter".into()),
    };
    if action.remove("ChooseCounter").is_some_and(|v| v != "True") {
        return Err("unsupported counter selection".into());
    }
    let expr = vars
        .get(take(&mut action, "Amount")?)
        .ok_or("missing counter arithmetic")?;
    let modifier = match *expr {
        "ReplaceCount$CounterNum/Twice" => CounterModifier::Double,
        v if let Some(n) = v.strip_prefix("ReplaceCount$CounterNum/Minus.") => {
            CounterModifier::Subtract(n.parse().map_err(|_| "invalid counter reduction")?)
        }
        v => CounterModifier::Add(
            v.strip_prefix("ReplaceCount$CounterNum/Plus.")
                .ok_or("unsupported counter arithmetic")?
                .parse()
                .map_err(|_| "invalid extra counter amount")?,
        ),
    };
    done(&rule)?;
    done(&action)?;
    Ok(CounterReplacement {
        scope,
        filter,
        modifier,
        only_effects,
    })
}

pub(crate) fn token_multiplier<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<TokenMultiplier, String> {
    let (mut rule, mut action) = replacement(script, "CreateToken", vars)?;
    if rule.remove("EffectOnly").is_some_and(|v| v != "True") {
        return Err("unsupported token source".into());
    }
    let scope = match rule.remove("ValidToken") {
        None => TokenMultiplier::BothPlayers,
        Some("Card.YouCtrl") => TokenMultiplier::Controller,
        _ => return Err("unsupported doubled token filter".into()),
    };
    expect(&mut action, "DB", "ReplaceToken")?;
    expect(&mut action, "Type", "Amount")?;
    done(&rule)?;
    done(&action)?;
    Ok(scope)
}

pub(crate) fn entry_counters<'a>(
    keyword: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<EntryCounters<'a>, String> {
    let mut parts = keyword.split(':');
    let (
        Some("ETBReplacement"),
        Some("Other"),
        Some(effect),
        Some("Mandatory"),
        Some("Battlefield"),
        Some(subject),
        None,
    ) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    )
    else {
        return Err("unsupported entry replacement keyword".into());
    };
    let excluded_creature_type = subject
        .strip_prefix("Creature.YouCtrl+Other+non")
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphabetic()))
        .ok_or("unsupported entering creature filter")?;
    let mut action = fields(vars.get(effect).ok_or("missing entry counter effect")?)?;
    expect(&mut action, "DB", "PutCounter")?;
    expect(&mut action, "ETB", "True")?;
    expect(&mut action, "Defined", "ReplacedCard")?;
    expect(&mut action, "CounterType", "P1P1")?;
    let amount = take(&mut action, "CounterNum")?
        .parse()
        .map_err(|_| "unsupported entry counter amount")?;
    done(&action)?;
    Ok(EntryCounters {
        excluded_creature_type,
        amount,
    })
}

pub(crate) fn controlled_attack_damage(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<Option<u16>, String> {
    let mut trigger = fields(script)?;
    if trigger.get("ValidCard") != Some(&"Creature.YouCtrl") {
        return Ok(None);
    }
    expect(&mut trigger, "Mode", "Attacks")?;
    expect(&mut trigger, "ValidCard", "Creature.YouCtrl")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing attack damage effect")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "DealDamage")?;
    expect(
        &mut action,
        "Defined",
        "TriggeredDefender.Opponent & Valid Planeswalker.TriggeredDefender",
    )?;
    let amount = take(&mut action, "NumDmg")?
        .parse()
        .map_err(|_| "unsupported attack damage amount")?;
    done(&action)?;
    Ok(Some(amount))
}

pub(crate) fn attack_trigger<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<AttackTrigger, String> {
    let mut trigger = fields(script)?;
    expect(&mut trigger, "Mode", "Attacks")?;
    if !matches!(
        take(&mut trigger, "ValidCard")?,
        "Card.Self" | "Creature.Self"
    ) {
        return Err("unsupported attacking source".into());
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing attack trigger effect")?,
    )?;
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    if trigger.contains_key("Secondary") {
        expect(&mut trigger, "Secondary", "True")?;
    }
    if action.get("DB") == Some(&"Play") && action.get("ValidZone") == Some(&"Graveyard") {
        expect(&mut trigger, "OptionalDecider", "You")?;
        done(&trigger)?;
        for (key, value) in [
            ("DB", "Play"),
            ("ValidZone", "Graveyard"),
            ("Valid", "Card.YouOwn"),
            ("ValidSA", "Spell.Artifact,Spell.Instant,Spell.Sorcery"),
            ("Controller", "You"),
            ("Optional", "True"),
            ("ReplaceGraveyard", "Exile"),
            ("ReplaceGraveyardValid", "Instant,Sorcery"),
        ] {
            expect(&mut action, key, value)?;
        }
        done(&action)?;
        return Ok(AttackTrigger::PlayFromGraveyard);
    }
    done(&trigger)?;
    if action.get("DB") == Some(&"PumpAll")
        && action.get("ValidCards") == Some(&"Creature.attacking+Other")
    {
        expect(&mut action, "DB", "PumpAll")?;
        expect(&mut action, "ValidCards", "Creature.attacking+Other")?;
        expect(&mut action, "KW", "Indestructible")?;
        done(&action)?;
        return Ok(AttackTrigger::ProtectOtherAttackers);
    }
    if action.get("DB") == Some(&"PutCounter")
        && matches!(
            action.get("ValidTgts"),
            Some(&("Creature" | "Creature.attacking"))
        )
    {
        expect(&mut action, "DB", "PutCounter")?;
        let attacking_only = take(&mut action, "ValidTgts")? == "Creature.attacking";
        let count = creature_counter_amount(&mut action)?;
        done(&action)?;
        return Ok(AttackTrigger::TargetCounters {
            count,
            attacking_only,
        });
    }
    if action.get("DB") == Some(&"PutCounterAll")
        && action.get("ValidCards") == Some(&"Creature.YouCtrl+tapped")
    {
        expect(&mut action, "DB", "PutCounterAll")?;
        expect(&mut action, "ValidCards", "Creature.YouCtrl+tapped")?;
        expect(&mut action, "CounterType", "P1P1")?;
        let amount = take(&mut action, "CounterNum")?
            .parse()
            .map_err(|_| "unsupported attack counter amount")?;
        done(&action)?;
        return Ok(AttackTrigger::CountersOnTappedCreatures(amount));
    }
    if action.get("DB") == Some(&"Dig") && action.get("DestinationZone") == Some(&"Exile") {
        for (k, v) in [
            ("DB", "Dig"),
            ("Defined", "TriggeredDefendingPlayer"),
            ("DestinationZone", "Exile"),
            ("ChangeNum", "All"),
        ] {
            expect(&mut action, k, v)?;
        }
        let count = take(&mut action, "DigNum")?
            .parse()
            .map_err(|_| "invalid attack exile count")?;
        done(&action)?;
        return Ok(AttackTrigger::DefenderExilesTop(count));
    }
    if action.get("DB") == Some(&"Dig") {
        for (field, value) in [
            ("DB", "Dig"),
            ("Defined", "TriggeredDefendingPlayer"),
            ("DigNum", "1"),
            ("Reveal", "True"),
            ("ChangeNum", "All"),
            ("ChangeValid", "Land"),
            ("LibraryPosition2", "0"),
        ] {
            expect(&mut action, field, value)?;
        }
        done(&action)?;
        return Ok(AttackTrigger::DefenderRevealsLand);
    }
    if action.get("DB") == Some(&"Pump") {
        expect(&mut action, "DB", "Pump")?;
        expect(&mut action, "ValidTgts", "Creature.Other+attacking")?;
        action.remove("TgtPrompt");
        expect(&mut action, "KW", "Flying")?;
        done(&action)?;
        return Ok(AttackTrigger::GiveAnotherAttackerFlying);
    }
    expect(&mut action, "CounterType", "P1P1")?;
    let effect = if action.contains_key("AB") {
        expect(&mut action, "AB", "PutCounter")?;
        let energy = take(&mut action, "Cost")?
            .strip_prefix("PayEnergy<")
            .and_then(|s| s.strip_suffix('>'))
            .ok_or("unsupported attack trigger cost")?
            .parse()
            .map_err(|_| "invalid energy cost")?;
        let counters = take(&mut action, "CounterNum")?
            .parse()
            .map_err(|_| "invalid counter amount")?;
        AttackTrigger::PayEnergyForCounters { energy, counters }
    } else {
        expect(&mut action, "DB", "MultiplyCounter")?;
        expect(&mut action, "Defined", "Valid Creature.YouCtrl")?;
        AttackTrigger::DoubleCreatureCounters
    };
    done(&action)?;
    Ok(effect)
}

pub(crate) fn attack_counter_doubler(
    script: &str,
    action: &str,
) -> Result<Option<crate::game::AttackCounterDoubler>, String> {
    use crate::game::AttackCounterDoubler;
    if crate::ability::field(action, "DB") != Some("MultiplyCounter")
        || crate::ability::field(action, "Defined") != Some("TriggeredAttackerLKICopy")
    {
        return Ok(None);
    }
    let mut trigger = fields(script)?;
    let rule = match trigger.remove("ValidCard") {
        Some("Card.Self" | "Creature.Self") => AttackCounterDoubler::Source,
        Some("Creature.YouCtrl+counters_GE1_P1P1") => AttackCounterDoubler::ControlledWithCounters,
        Some("Card.EquippedBy") => AttackCounterDoubler::Equipped,
        Some("Card.AttachedBy") => AttackCounterDoubler::Attached,
        _ => return Ok(None),
    };
    expect(&mut trigger, "Mode", "Attacks")?;
    take(&mut trigger, "Execute")?;
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "MultiplyCounter")?;
    expect(&mut action, "Defined", "TriggeredAttackerLKICopy")?;
    expect(&mut action, "CounterType", "P1P1")?;
    done(&action)?;
    Ok(Some(rule))
}

pub(super) fn creature_counter_amount(action: &mut HashMap<&str, &str>) -> Result<u16, String> {
    expect(action, "CounterType", "P1P1")?;
    action.remove("TgtPrompt");
    action.remove("ValidTgtsDesc");
    action
        .remove("CounterNum")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "unsupported targeted counter count".into())
}

pub(crate) fn proliferate_cost(script: &str) -> Result<(crate::mana::ManaCost, bool), String> {
    let mut action = fields(script)?;
    expect(&mut action, "AB", "Proliferate")?;
    let raw = take(&mut action, "Cost")?;
    let (mana, taps) = match raw {
        "T" => ("0", true),
        _ => raw
            .strip_suffix(" T")
            .map_or((raw, false), |mana| (mana, true)),
    };
    let cost: crate::mana::ManaCost = mana.parse()?;
    if cost.x_symbols != 0 {
        return Err("unsupported variable proliferate activation".into());
    }
    done(&action)?;
    Ok((cost, taps))
}

pub(crate) fn monstrosity(
    script: &str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<crate::game::monstrosity::Monstrosity, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "PutCounter")?;
    let cost: crate::mana::ManaCost = take(&mut f, "Cost")?.parse()?;
    let counters = match take(&mut f, "Monstrosity")? {
        "X" if cost.x_symbols > 0 => None,
        n => Some(n.parse().map_err(|_| "unsupported monstrosity amount")?),
    };
    let discount = f
        .remove("ReduceCost")
        .map(|key| {
            let expression = vars.get(key).ok_or("missing monstrosity cost reduction")?;
            crate::game::spell_cost::GraveyardDiscount::parse(expression)
        })
        .transpose()?;
    done(&f)?;
    Ok(crate::game::monstrosity::Monstrosity {
        cost,
        counters,
        discount,
    })
}

pub(crate) fn monstrous_keywords(
    script: &str,
) -> Result<crate::game::monstrosity::MonstrousKeywords, String> {
    let mut f = fields(script)?;
    expect(&mut f, "Mode", "Continuous")?;
    expect(&mut f, "AffectedDefined", "Self")?;
    expect(&mut f, "Affected", "Card.IsMonstrous")?;
    f.remove("Description");
    let mut grants = crate::game::monstrosity::MonstrousKeywords::default();
    for keyword in take(&mut f, "AddKeyword")?.split(" & ") {
        match keyword {
            "Flying" => grants.flying = true,
            "Hexproof" => grants.hexproof = true,
            "Indestructible" => grants.indestructible = true,
            "Menace" => grants.menace = true,
            "Reach" => grants.reach = true,
            "Trample" => grants.trample = true,
            _ => return Err(format!("unsupported monstrous keyword {keyword}")),
        }
    }
    done(&f)?;
    Ok(grants)
}
pub(crate) fn life_gain_counter(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(u16, bool), String> {
    let mut trigger = fields(line)?;
    for (key, value) in [
        ("Mode", "LifeGained"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut put = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing life gain counter action")?,
    )?;
    done(&trigger)?;
    expect(&mut put, "DB", "PutCounter")?;
    expect(&mut put, "CounterType", "P1P1")?;
    let targeted = put.contains_key("ValidTgts");
    if targeted {
        expect(
            &mut put,
            "ValidTgts",
            "Creature.YouCtrl,Enchantment.YouCtrl",
        )?;
        put.remove("TgtPrompt");
    } else {
        expect(&mut put, "Defined", "Self")?;
    }
    let amount = put
        .remove("CounterNum")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "variable life gain counter count")?;
    done(&put)?;
    Ok((amount, targeted))
}

pub(super) fn creature_spell(f: &mut Fields<'_>) -> Result<crate::game::Effect<'static>, String> {
    use crate::game::{Effect, StatCounter};
    expect(f, "ValidTgts", "Creature")?;
    let kind = take(f, "CounterType")?;
    if f.contains_key("IsCurse") {
        expect(f, "IsCurse", "True")?;
    }
    let count = f
        .remove("CounterNum")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "unsupported creature counter number")?;
    use crate::game::rule_counters::Kind;
    Ok(match kind {
        "P1P1" => Effect::PlaceCounters(StatCounter::Plus, count),
        "M1M1" => Effect::PlaceCounters(StatCounter::Minus, count),
        "SHIELD" => Effect::PlaceRuleCounters(Kind::Shield, count),
        "STUN" => Effect::PlaceRuleCounters(Kind::Stun, count),
        "FINALITY" => Effect::PlaceRuleCounters(Kind::Finality, count),
        _ => return Err("unsupported creature counter type".into()),
    })
}

pub(super) fn delayed_poison(
    f: &mut Fields<'_>,
    vars: &HashMap<&str, &str>,
) -> Result<u16, String> {
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("RememberObjects", "Targeted"),
        ("ValidCard", "Card.IsTriggerRemembered"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ThisTurn", "True"),
    ] {
        expect(f, field, value)?;
    }
    let mut action = fields(
        vars.get(take(f, "Execute")?)
            .ok_or("missing delayed poison action")?,
    )?;
    expect(&mut action, "DB", "Poison")?;
    expect(&mut action, "Defined", "TriggeredCardController")?;
    let n = take(&mut action, "Num")?
        .parse()
        .map_err(|_| "unsupported delayed poison amount")?;
    done(&action)?;
    Ok(n)
}

pub(crate) fn counter_draw<'a>(
    line: &'a str,
    vars: &HashMap<&str, &str>,
) -> Result<&'a str, String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "CounterAddedAll")?;
    expect(&mut f, "CounterType", "P1P1")?;
    expect(&mut f, "TriggerZones", "Battlefield")?;
    expect(&mut f, "ActivationLimit", "1")?;
    let kind = take(&mut f, "Valid")?
        .strip_suffix(".YouCtrl")
        .filter(|ty| crate::game::animation::creature_type(ty))
        .ok_or("unsupported counter draw recipient")?;
    let mut action = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing counter draw action")?,
    )?;
    expect(&mut action, "DB", "Draw")?;
    done(&action)?;
    done(&f)?;
    Ok(kind)
}

pub(crate) fn counter_placement_trigger<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::PlusCounterTrigger<'a>, String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "CounterAddedOnce")?;
    expect(&mut f, "TriggerZones", "Battlefield")?;
    expect(&mut f, "CounterType", "P1P1")?;
    let recipient = super::board_ability::filter(take(&mut f, "ValidCard")?)?;
    if recipient.own != Some(true) {
        return Err("unsupported counter trigger recipient".into());
    }
    let mut action = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing counter trigger action")?,
    )?;
    use crate::game::PlusCounterEffect;
    let effect = match take(&mut action, "DB")? {
        "PutCounter" if recipient.other => {
            let optional = match f.remove("OptionalDecider") {
                None => false,
                Some("You") => true,
                Some(_) => return Err("unsupported optional counter decider".into()),
            };
            expect(&mut action, "Defined", "Self")?;
            expect(&mut action, "CounterType", "P1P1")?;
            let amount = take(&mut action, "CounterNum")?
                .parse()
                .map_err(|_| "nonliteral triggered counter count")?;
            PlusCounterEffect::AddToSource { amount, optional }
        }
        "DealDamage" => {
            expect(&mut f, "ValidSource", "You")?;
            expect(&mut action, "ValidTgts", "Opponent")?;
            if vars.get(take(&mut action, "NumDmg")?) != Some(&"TriggerCount$Amount") {
                return Err("unsupported damage from placed counters".into());
            }
            action.remove("TgtPrompt");
            PlusCounterEffect::DamageOpponent
        }
        _ => return Err("unsupported counter placement action".into()),
    };
    done(&action)?;
    done(&f)?;
    Ok(crate::game::PlusCounterTrigger { recipient, effect })
}

pub(crate) fn red_damage_counters<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<u16, String> {
    let mut trigger = fields(line)?;
    for (field, value) in [
        ("Mode", "DamageDealtOnce"),
        ("TriggerZones", "Battlefield"),
        ("ValidSource", "Card.RedSource+YouCtrl"),
        ("ValidTarget", "Player,Permanent"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing damage counter action")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "PutCounter")?;
    expect(&mut action, "Defined", "Self")?;
    expect(&mut action, "CounterType", "P1P1")?;
    let amount = take(&mut action, "CounterNum")?
        .parse()
        .map_err(|_| "nonliteral damage counter count")?;
    done(&action)?;
    Ok(amount)
}
