use super::{done, expect, fields, take};
use crate::{
    game::stickers::{Choices, Entry, FollowUp, Put},
    sticker::Kind,
};
use std::collections::HashMap;

pub(super) fn ticket_amount(action: &mut HashMap<&str, &str>) -> Result<u16, String> {
    expect(action, "Defined", "You")?;
    expect(action, "CounterType", "TICKET")?;
    take(action, "CounterNum")?
        .parse()
        .map_err(|_| "invalid ticket amount".into())
}
pub(crate) fn entry<'a>(trigger: &'a str, vars: &HashMap<&str, &'a str>) -> Result<Entry, String> {
    let mut t = fields(trigger)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut t, key, value)?;
    }
    if t.remove("TriggerZones").is_some_and(|v| v != "Battlefield") {
        return Err("unsupported sticker trigger zone".into());
    }
    let may_trigger = match t.remove("OptionalDecider") {
        Some("You") => true,
        None => false,
        _ => return Err("unsupported optional sticker trigger".into()),
    };
    let strictly_self = match t.remove("IsPresent") {
        None => false,
        Some("Card.StrictlySelf") => true,
        _ => return Err("unsupported sticker trigger presence".into()),
    };
    let mut next = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing sticker effect")?,
    )?;
    done(&t)?;
    let mut tickets = 0;
    if next.get("DB") == Some(&"PutCounter") {
        expect(&mut next, "DB", "PutCounter")?;
        expect(&mut next, "CounterType", "TICKET")?;
        expect(&mut next, "Defined", "You")?;
        tickets = take(&mut next, "CounterNum")?
            .parse()
            .map_err(|_| "invalid ticket count")?;
        let sub = *vars
            .get(take(&mut next, "SubAbility")?)
            .ok_or("missing ticket follow-up")?;
        done(&next)?;
        next = fields(sub)?;
    }
    let sub = next.remove("SubAbility");
    let max_tickets_from_x = next.get("MaxTickets") == Some(&"X");
    if max_tickets_from_x {
        if vars.get("X") != Some(&"Count$xPaid") {
            return Err("unsupported sticker ticket budget".into());
        }
        next.remove("MaxTickets");
    }
    let mut put = placement(next)?;
    let follow_up = if let Some(name) = sub {
        let mut f = fields(vars.get(name).ok_or("missing sticker follow-up")?)?;
        match f.get("DB").copied() {
            Some("PutSticker") if placement(f.clone())? == put => FollowUp::Repeat,
            Some("GainLife") => {
                expect(&mut f, "DB", "GainLife")?;
                expect(&mut f, "Defined", "You")?;
                expect(&mut f, "LifeAmount", "StickerUniqueVowels")?;
                done(&f)?;
                FollowUp::VowelLife
            }
            Some("PutCounter") => {
                expect(&mut f, "DB", "PutCounter")?;
                expect(&mut f, "Defined", "Self")?;
                expect(&mut f, "CounterType", "P1P1")?;
                expect(&mut f, "CounterNum", "StickerUniqueVowels")?;
                done(&f)?;
                FollowUp::VowelCounters
            }
            Some("Mana") => {
                expect(&mut f, "DB", "Mana")?;
                expect(&mut f, "Amount", "StickerUniqueVowels")?;
                let color = match take(&mut f, "Produced")? {
                    "W" => 1,
                    "U" => 2,
                    "B" => 4,
                    "R" => 8,
                    "G" => 16,
                    "C" => 32,
                    _ => return Err("unsupported sticker mana color".into()),
                };
                done(&f)?;
                FollowUp::VowelMana(color)
            }
            Some("Dig") => {
                for (k, v) in [
                    ("DB", "Dig"),
                    ("DigNum", "StickerUniqueVowels"),
                    ("ChangeNum", "1"),
                    ("DestinationZone2", "Library"),
                    ("LibraryPosition2", "-1"),
                ] {
                    expect(&mut f, k, v)?;
                }
                done(&f)?;
                FollowUp::VowelDig
            }
            Some("ImmediateTrigger")
                if put.kind == Some(Kind::Name) && put.choices == Choices::Source =>
            {
                expect(&mut f, "DB", "ImmediateTrigger")?;
                expect(&mut f, "ConditionCheckSVar", "StickersPlaced")?;
                expect(&mut f, "ConditionSVarCompare", "GE1")?;
                let mut action = fields(
                    vars.get(take(&mut f, "Execute")?)
                        .ok_or("missing sticker reaction")?,
                )?;
                action.remove("TgtPrompt");
                expect(&mut action, "TargetMin", "0")?;
                let result = match take(&mut action, "DB")? {
                    "Pump" => {
                        expect(&mut f, "RememberSVarAmount", "StickerUniqueVowels")?;
                        expect(&mut action, "ValidTgts", "Creature")?;
                        expect(&mut action, "IsCurse", "True")?;
                        if vars.get(take(&mut action, "TargetMax")?)
                            != Some(&"Count$TriggerRememberAmount")
                        {
                            return Err("unsupported sticker reaction target count".into());
                        }
                        let parse =
                            |values: &mut HashMap<&str, &str>, stat| -> Result<i16, String> {
                                take(values, stat)?
                                    .parse()
                                    .map_err(|_| "invalid sticker stat adjustment".into())
                            };
                        FollowUp::ShrinkForVowels {
                            power: parse(&mut action, "NumAtt")?,
                            toughness: parse(&mut action, "NumDef")?,
                        }
                    }
                    "Fight" => {
                        expect(&mut action, "Defined", "Enchanted")?;
                        expect(&mut action, "ValidTgts", "Creature.YouDontCtrl")?;
                        expect(&mut action, "TargetMax", "1")?;
                        FollowUp::EnchantedCreatureFights
                    }
                    _ => return Err("unsupported sticker reaction".into()),
                };
                done(&f)?;
                done(&action)?;
                result
            }
            Some("ChangeZone")
                if strictly_self
                    && put.kind == Some(Kind::Name)
                    && put.choices == Choices::Source
                    && put.optional =>
            {
                super::aura::sticker_reanimation(name, vars)?;
                FollowUp::ReanimateWithAura
            }
            _ => return Err("unsupported sticker follow-up".into()),
        }
    } else {
        FollowUp::None
    };
    if strictly_self && follow_up != FollowUp::ReanimateWithAura {
        return Err("unsupported condition on sticker entry".into());
    }
    if may_trigger && (tickets != 0 || put.choices != Choices::Source) {
        return Err("unsupported optional ticket trigger".into());
    }
    put.optional |= may_trigger;
    Ok(Entry {
        max_tickets_from_x,
        tickets,
        put,
        follow_up,
        optional_trigger: may_trigger,
    })
}
pub(crate) fn owned_grant(script: &str) -> Result<(), String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("Affected", "Card.Self"),
        ("GainsStickerAbilitiesOf", "Card.YouOwn+Other"),
        ("GainsAbilitiesOfZones", "Battlefield,Graveyard"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    done(&f)
}
pub(super) fn placement(mut next: HashMap<&str, &str>) -> Result<Put, String> {
    expect(&mut next, "DB", "PutSticker")?;
    let choices = match next.remove("Defined") {
        Some("Self") => Choices::Source,
        Some(_) => return Err("unsupported defined sticker recipient".into()),
        None => match take(&mut next, "Choices")? {
            "Creature.YouOwn" => Choices::Creature,
            "Creature.YouOwn+ThisTurnEntered" => Choices::CreatureEnteredThisTurn,
            "Permanent.nonLand+YouOwn" => Choices::Nonland,
            _ => return Err("unsupported sticker recipient".into()),
        },
    };
    next.remove("ChoiceTitle");
    let kind = next
        .remove("Kind")
        .map(|k| Kind::parse(k).ok_or("unknown sticker kind"))
        .transpose()?;
    let mut flag = |key| {
        next.remove(key)
            .map(|s| {
                if s == "True" {
                    Ok(true)
                } else {
                    Err("unsupported sticker flag")
                }
            })
            .transpose()
            .map(|b| b.unwrap_or(false))
    };
    let optional = flag("Optional")?;
    let no_ticket_cost = flag("NoTicketCost")?;
    let max_tickets = next
        .remove("MaxTickets")
        .map(|s| s.parse().map_err(|_| "invalid sticker budget"))
        .transpose()?;
    done(&next)?;
    Ok(Put {
        choices,
        kind,
        optional,
        no_ticket_cost,
        max_tickets,
    })
}

pub(crate) fn counters_on_placement(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<u16, String> {
    let mut trigger = fields(script)?;
    for (field, value) in [
        ("Mode", "StickerPlaced"),
        ("ValidPlayer", "You"),
        ("ValidCard", "Creature"),
        ("StickerKind", "Ability"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    let mut effect = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing ability sticker effect")?,
    )?;
    done(&trigger)?;
    expect(&mut effect, "DB", "PutCounter")?;
    expect(&mut effect, "Defined", "TriggeredCard")?;
    expect(&mut effect, "CounterType", "P1P1")?;
    let n = take(&mut effect, "CounterNum")?
        .parse()
        .map_err(|_| "invalid ability sticker counter count")?;
    done(&effect)?;
    Ok(n)
}

pub(crate) fn attack_letter(trigger: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut t = fields(trigger)?;
    for (k, v) in [
        ("Mode", "Attacks"),
        ("ValidCard", "Card.Self"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut t, k, v)?;
    }
    let mut choose = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing sticker letter choice")?,
    )?;
    done(&t)?;
    for (k, v) in [
        ("DB", "ChooseType"),
        ("Type", "Letter"),
        ("Defined", "You"),
        (
            "ValidTypes",
            "A,B,C,D,E,F,G,H,I,J,K,L,M,N,O,P,Q,R,S,T,U,V,W,X,Y,Z",
        ),
    ] {
        expect(&mut choose, k, v)?;
    }
    let mut pump = fields(
        vars.get(take(&mut choose, "SubAbility")?)
            .ok_or("missing sticker letter pump")?,
    )?;
    done(&choose)?;
    expect(&mut pump, "DB", "Pump")?;
    expect(&mut pump, "Defined", "Self")?;
    let power = take(&mut pump, "NumAtt")?;
    expect(&mut pump, "NumDef", power)?;
    if vars.get(power) != Some(&"Count$CardStickers.NameStartsWith.ChosenType") {
        return Err("unsupported letter pump".into());
    }
    done(&pump)
}

pub(crate) fn attack_tap(
    trigger: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::sticker::AttackTap, String> {
    let mut t = fields(trigger)?;
    for (k, v) in [
        ("Mode", "Attacks"),
        ("ValidCard", "Card.Self"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut t, k, v)?;
    }
    let mut action = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing sticker attack effect")?,
    )?;
    done(&t)?;
    expect(&mut action, "DB", "TapAll")?;
    let mut rule = crate::sticker::AttackTap {
        power: false,
        toughness: false,
    };
    for test in take(&mut action, "ValidCards")?.split(',') {
        let condition = test
            .strip_prefix("Creature.OppCtrl+")
            .ok_or("unsupported sticker attack recipient")?;
        if let Some(s) = condition.strip_prefix("powerEQ")
            && vars.get(s) == Some(&"Count$CardPower")
        {
            rule.power = true;
        } else if let Some(s) = condition.strip_prefix("toughnessEQ")
            && vars.get(s) == Some(&"Count$CardToughness")
        {
            rule.toughness = true;
        } else {
            return Err("unsupported sticker stat comparison".into());
        }
    }
    done(&action)?;
    Ok(rule)
}

pub(crate) fn attack<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::sticker::AttackEffect<'a>, String> {
    use crate::sticker::AttackEffect;
    if let Some((effect, false)) = super::attack_tokens(script, vars)? {
        return Ok(AttackEffect::Tokens(effect));
    }

    let mut trigger = fields(script)?;
    for (key, value) in [
        ("Mode", "Attacks"),
        ("ValidCard", "Card.Self"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let non_brushwagg = match trigger.remove("IsPresent") {
        Some("Card.Self+nonBrushwagg") => true,
        None => false,
        _ => return Err("unsupported attack trigger condition for a sticker".into()),
    };
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing sticker attack ability")?,
    )?;
    done(&trigger)?;
    let amount = |action: &mut HashMap<&str, &str>, field| {
        take(action, field)?
            .parse::<u16>()
            .map_err(|_| "invalid sticker attack amount".to_owned())
    };
    let effect = match take(&mut action, "DB")? {
        "Pump" if non_brushwagg => {
            expect(&mut action, "Defined", "Self")?;
            let key = take(&mut action, "NumAtt")?;
            if vars.get(key.strip_prefix('+').unwrap_or(key))
                != Some(&"Count$ValidSelf Card$AllTypes")
            {
                return Err("unsupported sticker pump by card types".into());
            }
            AttackEffect::PumpForTypes
        }
        "PutCounter" if action.contains_key("Bolster") => {
            AttackEffect::Bolster(amount(&mut action, "Bolster")?)
        }
        "Untap" => {
            expect(&mut action, "ValidTgts", "Permanent")?;
            action.remove("TgtPrompt");
            AttackEffect::UntapPermanent
        }
        "GainLife" => {
            expect(&mut action, "Defined", "You")?;
            let life = amount(&mut action, "LifeAmount")?;
            let draw = if let Some(name) = action.remove("SubAbility") {
                let mut draw = fields(vars.get(name).ok_or("missing sticker draw ability")?)?;
                expect(&mut draw, "DB", "Draw")?;
                expect(&mut draw, "Defined", "You")?;
                let count = amount(&mut draw, "NumCards")?;
                done(&draw)?;
                count
            } else {
                0
            };
            AttackEffect::LifeAndDraw { life, draw }
        }
        "PutCounter" => match take(&mut action, "CounterType")? {
            "TICKET" => {
                expect(&mut action, "Defined", "You")?;
                AttackEffect::Tickets(amount(&mut action, "CounterNum")?)
            }
            "P1P1" => {
                expect(&mut action, "Defined", "Self")?;
                AttackEffect::Counters(amount(&mut action, "CounterNum")?)
            }
            _ => return Err("unsupported sticker attack counters".into()),
        },
        kind @ ("Pump" | "PumpAll") => {
            let all = kind == "PumpAll";
            if all {
                expect(&mut action, "ValidCards", "Creature.YouCtrl")?;
            } else {
                expect(&mut action, "Defined", "Self")?;
            }
            let stat = |action: &mut HashMap<&str, &str>, field| {
                take(action, field)?
                    .parse::<i32>()
                    .map_err(|_| "invalid sticker attack pump".to_owned())
            };
            AttackEffect::Pump {
                power: stat(&mut action, "NumAtt")?,
                toughness: stat(&mut action, "NumDef")?,
                all,
            }
        }
        "Scry" => AttackEffect::Scry(amount(&mut action, "ScryNum")?),
        "Proliferate" => AttackEffect::Proliferate,
        _ => return Err("unsupported sticker attack effect".into()),
    };
    done(&action)?;
    if non_brushwagg && !matches!(effect, AttackEffect::PumpForTypes) {
        return Err("unsupported effect for the non-Brushwagg attack trigger".into());
    }
    Ok(effect)
}

pub(crate) fn pump_for_blockers(script: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut trigger = fields(script)?;
    for (field, value) in [
        ("Mode", "AttackerBlocked"),
        ("ValidCard", "Card.Self"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    let key = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(vars.get(key).ok_or("missing blocked attacker pump")?)?;
    expect(&mut action, "DB", "Pump")?;
    expect(&mut action, "Defined", "Self")?;
    let power = take(&mut action, "NumAtt")?;
    let toughness = take(&mut action, "NumDef")?;
    if power != toughness
        || vars.get(power.strip_prefix('+').unwrap_or(power))
            != Some(&"Count$Valid Creature.blockingTriggeredAttacker")
    {
        return Err("unsupported pump for the creatures blocking this attacker".into());
    }
    done(&action)
}

pub(crate) fn blocker_pump(script: &str, vars: &HashMap<&str, &str>) -> Result<(i16, i16), String> {
    let mut trigger = fields(script)?;
    for (field, value) in [
        ("Mode", "AttackerBlockedByCreature"),
        ("ValidCard", "Card.Self"),
        ("ValidBlocker", "Creature"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    let key = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(
        vars.get(key)
            .ok_or("missing effect for the blocking creature")?,
    )?;
    expect(&mut action, "DB", "Pump")?;
    expect(&mut action, "Defined", "TriggeredBlockerLKICopy")?;
    if action
        .remove("IsCurse")
        .is_some_and(|value| value != "True")
    {
        return Err("unsupported blocker pump curse flag".into());
    }
    let power = take(&mut action, "NumAtt")?
        .parse()
        .map_err(|_| "invalid blocker power adjustment")?;
    let toughness = take(&mut action, "NumDef")?
        .parse()
        .map_err(|_| "invalid blocker toughness adjustment")?;
    done(&action)?;
    Ok((power, toughness))
}

pub(crate) fn departure<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::sticker::Departure<'a>, String> {
    use crate::sticker::{Departure, DepartureEffect};
    let mut trigger = fields(script)?;
    expect(&mut trigger, "Mode", "ChangesZone")?;
    expect(&mut trigger, "Origin", "Battlefield")?;
    let death_only = match take(&mut trigger, "Destination")? {
        "Graveyard" => true,
        "Any" => false,
        _ => return Err("unsupported sticker departure zone".into()),
    };
    let your_creatures = match take(&mut trigger, "ValidCard")? {
        "Card.Self" => false,
        "Creature.YouCtrl" if death_only => true,
        _ => return Err("unsupported sticker departure subject".into()),
    };
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let optional = match trigger.remove("OptionalDecider") {
        None => false,
        Some("You") => true,
        _ => return Err("unsupported optional sticker departure trigger".into()),
    };
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing sticker departure ability")?,
    )?;
    done(&trigger)?;
    action.remove("TgtPrompt");
    let count = |amount: &str| {
        amount
            .parse::<u16>()
            .map_err(|_| "invalid sticker departure amount")
    };
    let effect = match take(&mut action, "DB")? {
        "Draw" if !optional => {
            if action.contains_key("Defined") {
                expect(&mut action, "Defined", "You")?;
            }
            DepartureEffect::Draw(count(action.remove("NumCards").unwrap_or("1"))?)
        }
        "Token" if !optional => {
            let effect = super::token_effect(&mut action, vars)?;
            if !matches!(effect.count, crate::game::TokenCount::Fixed(_)) {
                return Err("unsupported sticker departure token count".into());
            }
            DepartureEffect::Tokens(effect)
        }
        "PutCounter" if action.get("CounterType") == Some(&"TICKET") && !optional => {
            expect(&mut action, "CounterType", "TICKET")?;
            expect(&mut action, "Defined", "You")?;
            DepartureEffect::Tickets(count(take(&mut action, "CounterNum")?)?)
        }
        "PutCounter" => {
            expect(&mut action, "CounterType", "P1P1")?;
            expect(&mut action, "ValidTgts", "Creature")?;
            if vars.get(take(&mut action, "CounterNum")?) != Some(&"TriggeredCard$CardPower") {
                return Err("unsupported sticker departure counter calculation".into());
            }
            DepartureEffect::CountersForPower
        }
        "LoseLife" if !optional => {
            expect(&mut action, "Defined", "Player.Opponent")?;
            let loss = count(take(&mut action, "LifeAmount")?)?;
            let mut life = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing sticker drain life gain")?,
            )?;
            expect(&mut life, "DB", "GainLife")?;
            expect(&mut life, "Defined", "You")?;
            let gain = count(take(&mut life, "LifeAmount")?)?;
            done(&life)?;
            DepartureEffect::Drain { loss, gain }
        }
        "Destroy" => DepartureEffect::Destroy(super::board_ability::filter(take(
            &mut action,
            "ValidTgts",
        )?)?),
        "ChangeZone" => {
            expect(&mut action, "Destination", "Hand")?;
            match take(&mut action, "Origin")? {
                "Battlefield" => {
                    expect(&mut action, "ValidTgts", "Creature")?;
                    DepartureEffect::BounceCreature
                }
                "Graveyard" => {
                    if action.contains_key("Mandatory") {
                        expect(&mut action, "Mandatory", "True")?;
                    }
                    let filter =
                        super::graveyard_recovery::target(take(&mut action, "ValidTgts")?, true)?;
                    if filter.other {
                        return Err("unsupported other card sticker recovery".into());
                    }
                    DepartureEffect::Recover(filter)
                }
                _ => return Err("unsupported sticker return origin".into()),
            }
        }
        "Discard" if !optional => {
            expect(&mut action, "ValidTgts", "Player")?;
            expect(&mut action, "Mode", "TgtChoose")?;
            DepartureEffect::Discard(count(take(&mut action, "NumCards")?)?)
        }
        _ => return Err("unsupported sticker departure effect".into()),
    };
    done(&action)?;
    if your_creatures && !matches!(effect, DepartureEffect::Drain { .. }) {
        return Err("unsupported sticker effect for another creature dying".into());
    }
    Ok(Departure {
        death_only,
        your_creatures,
        optional,
        effect,
    })
}

pub(crate) fn combat_stats(trigger: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut t = fields(trigger)?;
    for (key, value) in [
        ("Mode", "Phase"),
        ("Phase", "BeginCombat"),
        ("TriggerZones", "Battlefield"),
        ("OptionalDecider", "You"),
    ] {
        expect(&mut t, key, value)?;
    }
    let mut action = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing combat ability")?,
    )?;
    done(&t)?;
    for (key, value) in [
        ("DB", "Animate"),
        ("Defined", "Self"),
        ("Duration", "Permanent"),
    ] {
        expect(&mut action, key, value)?;
    }
    for (key, expr) in [
        ("Power", "Count$Valid Permanent.YouCtrl$StickerPower"),
        (
            "Toughness",
            "Count$Valid Permanent.YouCtrl$StickerToughness",
        ),
    ] {
        if vars.get(take(&mut action, key)?) != Some(&expr) {
            return Err("unsupported sticker total".into());
        }
    }
    done(&action)
}
