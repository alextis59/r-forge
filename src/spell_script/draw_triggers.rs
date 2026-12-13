use super::{done, expect, fields, take, token_effect};
use std::collections::HashMap;

pub(crate) fn group_replacement(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::draw::GroupReplacement, String> {
    use crate::game::draw::GroupReplacement;
    let mut rule = fields(line)?;
    expect(&mut rule, "Event", "DrawCards")?;
    expect(&mut rule, "ActiveZones", "Battlefield")?;
    rule.remove("Description");
    let mut action = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing group draw effect")?,
    )?;
    expect(&mut action, "DB", "Draw")?;
    let replacement = match take(&mut rule, "ValidPlayer")? {
        "You" => {
            if vars.get(take(&mut rule, "CheckSVar")?) != Some(&"Count$ValidHand Card.YouOwn") {
                return Err("unsupported group draw condition".into());
            }
            let maximum = take(&mut rule, "SVarCompare")?
                .strip_prefix("LE")
                .and_then(|n| n.parse().ok())
                .ok_or("unsupported group draw hand limit")?;
            let extra = take(&mut action, "NumCards")?
                .strip_prefix("ReplaceCount$Number/Plus.")
                .and_then(|n| n.parse().ok())
                .ok_or("unsupported group draw amount")?;
            GroupReplacement::AddWithSmallHand { maximum, extra }
        }
        "Player.Opponent" => {
            expect(&mut rule, "Number", "GE2")?;
            expect(&mut action, "Defined", "You & ReplacedPlayer")?;
            GroupReplacement::EachDrawsOne
        }
        _ => return Err("unsupported group draw player".into()),
    };
    done(&rule)?;
    done(&action)?;
    Ok(replacement)
}

pub(crate) fn drawn<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::draw::Trigger<'a>, String> {
    use crate::game::draw::{DrawSubject, Trigger, TriggerEffect};

    let mut t = fields(line)?;
    expect(&mut t, "Mode", "Drawn")?;
    expect(&mut t, "TriggerZones", "Battlefield")?;
    flag(&mut t, "Secondary")?;
    let subject = match (t.remove("ValidCard"), t.remove("ValidPlayer")) {
        (None | Some("Card"), None | Some("Player")) => DrawSubject::Any,
        (Some("Card.YouCtrl"), None) | (None, Some("You")) => DrawSubject::ControllerDraws,
        (Some("Card.OppCtrl"), None) | (None, Some("Opponent" | "Player.Opponent")) => {
            DrawSubject::OpponentDraws
        }
        (Some("Card.YouOwn"), None) => DrawSubject::ControllerOwnsCard,
        (Some("Card.OppOwn"), None) => DrawSubject::OpponentOwnsCard,
        _ => return Err("unsupported draw trigger subject".into()),
    };
    let number = t
        .remove("Number")
        .map(str::parse)
        .transpose()
        .map_err(|_| "unsupported draw trigger ordinal")?;
    let first_in_draw_step = match t.remove("FirstCardInDrawStep") {
        None => None,
        Some("True") => Some(true),
        Some("False") => Some(false),
        _ => return Err("invalid first draw step flag".into()),
    };
    let mut action = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing draw trigger")?,
    )?;
    done(&t)?;
    let literal = |f: &mut HashMap<&str, &str>, field, default| {
        f.remove(field)
            .or(default)
            .ok_or_else(|| format!("missing field {field}"))?
            .parse::<u16>()
            .map_err(|_| format!("unsupported draw trigger {field}"))
    };
    let effect = match take(&mut action, "DB")? {
        "DealDamage" if action.contains_key("ValidTgts") => {
            TriggerEffect::TargetedDamage(super::targeted_trigger_damage(&mut action, vars)?)
        }
        "DealDamage" => {
            let amount = literal(&mut action, "NumDmg", None)?;
            match take(&mut action, "Defined")? {
                "TriggeredPlayer" | "TriggeredCardController" => {
                    TriggerEffect::DamageDrawer(amount)
                }
                "TriggeredCardOwner" => TriggerEffect::DamageCardOwner(amount),
                _ => return Err("unsupported recipient of draw damage".into()),
            }
        }
        "Token" => TriggerEffect::Tokens(token_effect(&mut action, vars)?),
        "PutCounter" => {
            expect(&mut action, "Defined", "Self")?;
            let counter = super::phase_trigger::stat_counter(take(&mut action, "CounterType")?)?;
            TriggerEffect::Counters(counter, literal(&mut action, "CounterNum", Some("1"))?)
        }
        "GainLife" => {
            expect(&mut action, "Defined", "You")?;
            TriggerEffect::GainLife(literal(&mut action, "LifeAmount", None)?)
        }
        "LoseLife" => {
            if !matches!(
                take(&mut action, "Defined")?,
                "TriggeredPlayer" | "TriggeredCardController"
            ) {
                return Err("unsupported recipient of draw life loss".into());
            }
            TriggerEffect::DrawerLosesLife(literal(&mut action, "LifeAmount", None)?)
        }
        "Draw" => {
            if action.remove("Defined").unwrap_or("You") != "You" {
                return Err("unsupported recipient of triggered draw".into());
            }
            TriggerEffect::Draw(literal(&mut action, "NumCards", Some("1"))?)
        }
        _ => return Err("unsupported draw trigger effect".into()),
    };
    done(&action)?;
    Ok(Trigger {
        subject,
        number,
        first_in_draw_step,
        effect,
    })
}

pub(crate) fn combat_draw(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut t = fields(line)?;
    for (key, value) in [
        ("Mode", "DamageDone"),
        ("ValidSource", "Card.Self"),
        ("ValidTarget", "Player"),
        ("CombatDamage", "True"),
    ] {
        expect(&mut t, key, value)?;
    }
    let mut action = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing combat draw")?,
    )?;
    done(&t)?;
    expect(&mut action, "DB", "Draw")?;
    expect(&mut action, "Defined", "You & TriggeredTarget")?;
    if vars.get(take(&mut action, "NumCards")?) != Some(&"TriggerCount$DamageAmount") {
        return Err("unsupported combat draw count".into());
    }
    done(&action)
}

pub(crate) fn combat_hit<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::combat_hit::Effect<'a>, String> {
    use crate::game::combat_hit::{Amount, Effect};
    let mut trigger = fields(script)?;
    for (key, value) in [
        ("Mode", "DamageDone"),
        ("ValidSource", "Card.Self"),
        ("CombatDamage", "True"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let target = take(&mut trigger, "ValidTarget")?;
    let (planeswalkers, players) = match target {
        "Player" => (false, true),
        "Planeswalker" => (true, false),
        "Player,Planeswalker" | "Planeswalker,Player" => (true, true),
        _ => return Err("unsupported combat damage target".into()),
    };
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing combat damage effect")?,
    )?;
    let optional = if action.get("DB") == Some(&"Draw") {
        let trigger_decider = trigger.remove("OptionalDecider");
        let action_decider = action.remove("OptionalDecider");
        if [trigger_decider, action_decider]
            .into_iter()
            .flatten()
            .any(|who| who != "You")
        {
            return Err("unsupported combat draw decision".into());
        }
        trigger_decider.is_some() || action_decider.is_some()
    } else {
        false
    };
    done(&trigger)?;
    let formula = |raw: &'a str| vars.get(raw).copied().unwrap_or(raw);
    let amount = |expr: &str| match expr {
        "TriggerCount$DamageAmount" => Ok(Amount::Damage),
        literal => literal
            .parse::<u16>()
            .map(Amount::Fixed)
            .map_err(|_| "unsupported amount for combat damage effect"),
    };
    let api = take(&mut action, "DB")?;
    if planeswalkers && api != "Draw" {
        return Err("unsupported planeswalker combat damage effect".into());
    }
    let effect = match api {
        "Draw" => {
            if action.remove("Defined").unwrap_or("You") != "You" {
                return Err("unsupported combat draw recipient".into());
            }
            let count = amount(formula(take(&mut action, "NumCards")?))?;
            if planeswalkers {
                Effect::DrawOnPlaneswalker {
                    count,
                    players,
                    optional,
                }
            } else if count == Amount::Damage {
                Effect::Draw { optional }
            } else {
                return Err("unsupported damage-based combat draw".into());
            }
        }
        "Mill" => {
            expect(&mut action, "Defined", "TriggeredTarget")?;
            let expr = formula(take(&mut action, "NumCards")?);
            let (expr, multiplier) = expr
                .strip_suffix("/Twice")
                .map_or((expr, 1), |expr| (expr, 2));
            Effect::Mill {
                count: amount(expr)?,
                multiplier,
            }
        }
        "Discard" => {
            expect(&mut action, "Defined", "TriggeredTarget")?;
            let random = match take(&mut action, "Mode")? {
                "Random" => true,
                "TgtChoose" => false,
                _ => return Err("unsupported combat discard mode".into()),
            };
            let count = amount(formula(action.remove("NumCards").unwrap_or("1")))?;
            Effect::Discard { count, random }
        }
        "LoseLife" => {
            expect(&mut action, "Defined", "TriggeredTarget")?;
            if formula(take(&mut action, "LifeAmount")?) != "TriggeredTarget$LifeTotal/HalfUp" {
                return Err("unsupported combat life loss amount".into());
            }
            Effect::LoseHalfLife
        }
        "PutCounter" => {
            expect(&mut action, "Defined", "Self")?;
            expect(&mut action, "CounterType", "P1P1")?;
            Effect::Counters(amount(formula(action.remove("CounterNum").unwrap_or("1")))?)
        }
        "DigUntil" => combat_exile_until_nonland(&mut action, vars)?,
        "Token" => {
            let rule = super::combat_tokens(script, vars)?;
            if rule.cast_victims_top_card
                || rule.effect.count != crate::game::TokenCount::CombatDamage
                || rule.effect.opponent
            {
                return Err("unsupported combat sticker token effect".into());
            }
            return Ok(Effect::Tokens(rule.effect));
        }
        "ChangeZone" => {
            expect(&mut action, "Origin", "Battlefield")?;
            expect(&mut action, "Destination", "Exile")?;
            expect(&mut action, "ValidTgts", "Creature.YouCtrl")?;
            expect(&mut action, "RememberChanged", "True")?;
            action.remove("TgtPrompt");
            let mut returning = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing combat sticker return effect")?,
            )?;
            for (key, value) in [
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
            ] {
                expect(&mut returning, key, value)?;
            }
            let mut cleanup = fields(
                vars.get(take(&mut returning, "SubAbility")?)
                    .ok_or("missing combat sticker cleanup")?,
            )?;
            done(&returning)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&cleanup)?;
            Effect::Blink
        }
        _ => return Err("unsupported combat damage effect".into()),
    };
    done(&action)?;
    Ok(effect)
}

fn combat_exile_until_nonland<'a>(
    action: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::combat_hit::Effect<'a>, String> {
    for (field, value) in [
        ("Defined", "TriggeredTarget"),
        ("Valid", "Card.nonLand"),
        ("FoundDestination", "Exile"),
        ("RevealedDestination", "Exile"),
        ("ImprintFound", "True"),
    ] {
        expect(action, field, value)?;
    }
    action.remove("ValidDescription");
    let linked = |key| fields(vars.get(key).ok_or("missing combat exile follow-up")?);
    let mut counter = linked(take(action, "SubAbility")?)?;
    for (field, value) in [
        ("DB", "PutCounter"),
        ("Defined", "Self"),
        ("CounterType", "P1P1"),
        ("RememberPut", "True"),
        ("Optional", "True"),
    ] {
        expect(&mut counter, field, value)?;
    }
    let counters = take(&mut counter, "CounterNum")?
        .parse()
        .map_err(|_| "invalid combat exile counter count")?;
    let mut effect = linked(take(&mut counter, "SubAbility")?)?;
    done(&counter)?;
    for (field, value) in [
        ("DB", "Effect"),
        ("RememberObjects", "Imprinted"),
        ("ForgetOnMoved", "Exile"),
        ("ConditionDefined", "Remembered"),
        ("ConditionPresent", "Card"),
        ("ConditionCompare", "EQ0"),
    ] {
        expect(&mut effect, field, value)?;
    }
    let mut play = linked(take(&mut effect, "StaticAbilities")?)?;
    for (field, value) in [
        ("Mode", "Continuous"),
        ("MayPlay", "True"),
        ("MayPlayIgnoreType", "True"),
        ("Affected", "Card.nonLand+IsRemembered"),
        ("AffectedZone", "Exile"),
    ] {
        expect(&mut play, field, value)?;
    }
    play.remove("Description");
    done(&play)?;
    let mut cleanup = linked(take(&mut effect, "SubAbility")?)?;
    done(&effect)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    expect(&mut cleanup, "ClearImprinted", "True")?;
    done(&cleanup)?;
    Ok(crate::game::combat_hit::Effect::ExileUntilNonland { counters })
}

/// Damage to a player by this creature or by each Ninja its controller controls.
pub(crate) fn player_hit(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<Option<(bool, crate::game::ninjutsu::Hit)>, String> {
    use crate::game::ninjutsu::Hit;
    let mut t = fields(line)?;
    let tribal = match t.get("ValidSource").copied() {
        Some("Ninja.YouCtrl") => true,
        Some("Card.Self") => false,
        _ => return Ok(None),
    };
    if t.get("ValidTarget") != Some(&"Player") || t.get("CombatDamage") != Some(&"True") {
        return Ok(None);
    }
    let mut action = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing player damage effect")?,
    )?;
    let optional = t.remove("OptionalDecider");
    if optional.is_some_and(|s| s != "You") {
        return Ok(None);
    }
    let hit = match action.get("DB").copied() {
        Some("Mill") if !tribal && optional.is_some() => {
            expect(&mut action, "DB", "Mill")?;
            expect(&mut action, "Defined", "You")?;
            expect(&mut action, "RememberMilled", "True")?;
            if vars.get(take(&mut action, "NumCards")?) != Some(&"TriggerCount$DamageAmount") {
                return Err("unsupported combat mill count".into());
            }
            let mut change = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing mill follow-up")?,
            )?;
            for (key, value) in [
                ("DB", "ChangeZone"),
                ("Hidden", "True"),
                ("Origin", "Graveyard,Exile"),
                ("Destination", "Hand"),
                ("ChangeType", "Creature.IsRemembered"),
                ("Optional", "True"),
            ] {
                expect(&mut change, key, value)?;
            }
            change.remove("SelectPrompt");
            let mut clean = fields(
                vars.get(take(&mut change, "SubAbility")?)
                    .ok_or("missing mill cleanup")?,
            )?;
            expect(&mut clean, "DB", "Cleanup")?;
            expect(&mut clean, "ClearRemembered", "True")?;
            done(&change)?;
            done(&clean)?;
            Hit::MillForCreature
        }
        Some("Draw") if action.get("Defined").is_none_or(|s| *s == "You") => {
            action.remove("DB");
            action.remove("Defined");
            let count = action
                .remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "variable combat draw")?;
            Hit::Draw {
                count,
                optional: optional.is_some(),
            }
        }
        Some("Dig") if tribal && optional.is_none() => {
            for (k, v) in [
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("Reveal", "True"),
                ("ChangeNum", "All"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Hand"),
                ("RememberChanged", "True"),
            ] {
                expect(&mut action, k, v)?;
            }
            let mut loss = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing life loss")?,
            )?;
            expect(&mut loss, "DB", "LoseLife")?;
            expect(&mut loss, "Defined", "Player.Opponent")?;
            if vars.get(take(&mut loss, "LifeAmount")?) != Some(&"Remembered$CardManaCost") {
                return Err("unsupported revealed mana value".into());
            }
            let mut clean = fields(
                vars.get(take(&mut loss, "SubAbility")?)
                    .ok_or("missing cleanup")?,
            )?;
            expect(&mut clean, "DB", "Cleanup")?;
            expect(&mut clean, "ClearRemembered", "True")?;
            done(&clean)?;
            done(&loss)?;
            Hit::RevealTopLoseLife
        }
        _ => return Ok(None),
    };
    for key in ["Mode", "ValidTarget", "CombatDamage", "ValidSource"] {
        t.remove(key);
    }
    if t.remove("TriggerZones").is_some_and(|v| v != "Battlefield") {
        return Err("unsupported combat damage trigger zone".into());
    }
    done(&action)?;
    done(&t)?;
    Ok(Some((tribal, hit)))
}

/// Resolve the token ability's continuation, including the duration and mana terms of its cast permission.
pub(super) fn exile_victims_top_card(
    start: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut dig = fields(vars.get(start).ok_or("missing combat exile subability")?)?;
    expect(&mut dig, "DB", "Dig")?;
    exile_top_permission(&mut dig, vars, false)
}

pub(super) fn exile_top_permission<'a>(
    dig: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
    play_land: bool,
) -> Result<(), String> {
    let get = |key: &str| {
        fields(
            vars.get(key)
                .ok_or_else(|| format!("missing exile subability {key}"))?,
        )
    };
    for (key, value) in [
        ("Defined", if play_land { "You" } else { "TriggeredTarget" }),
        ("DigNum", "1"),
        ("ChangeNum", "All"),
        ("DestinationZone", "Exile"),
        ("RememberChanged", "True"),
    ] {
        expect(dig, key, value)?;
    }
    let mut effect = get(take(dig, "SubAbility")?)?;
    done(dig)?;
    for (key, value) in [
        ("DB", "Effect"),
        (
            if play_land {
                "ExileOnMoved"
            } else {
                "ForgetOnMoved"
            },
            "Exile",
        ),
        (
            "RememberObjects",
            if play_land {
                "RememberedCard"
            } else {
                "Remembered"
            },
        ),
    ] {
        expect(&mut effect, key, value)?;
    }
    let mut permission = get(take(&mut effect, "StaticAbilities")?)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("MayPlay", "True"),
        (
            "Affected",
            if play_land {
                "Card.IsRemembered"
            } else {
                "Card.IsRemembered+nonLand"
            },
        ),
        ("AffectedZone", "Exile"),
    ] {
        expect(&mut permission, key, value)?;
    }
    permission.remove("Description");
    done(&permission)?;
    let mut cleanup = get(take(&mut effect, "SubAbility")?)?;
    done(&effect)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)
}

pub(crate) fn single_replacement<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::draw::Replacement<'a>, String> {
    use crate::game::draw::{Change, Look, Recipient, Replacement, Timing};
    let mut rule = fields(line)?;
    expect(&mut rule, "Event", "Draw")?;
    expect(&mut rule, "ActiveZones", "Battlefield")?;
    let recipient = match rule.remove("ValidPlayer") {
        Some("You") => Recipient::Controller,
        Some("Opponent") => Recipient::Opponents,
        None | Some("Player") => Recipient::Any,
        _ => return Err("unsupported draw replacement recipient".into()),
    };
    let empty_hand = flag(&mut rule, "Hellbent")?;
    let timing = match (
        flag(&mut rule, "NotFirstCardInDrawStep")?,
        flag(&mut rule, "FirstExtraCardDrawnThisTurn")?,
    ) {
        (false, false) => Timing::Any,
        (true, false) => Timing::Extra,
        (false, true) => Timing::FirstExtraThisTurn,
        (true, true) => return Err("conflicting draw replacement timing".into()),
    };
    let empty_library = if rule.contains_key("IsPresent") {
        require_empty_library(&mut rule)?;
        true
    } else {
        false
    };
    let optional = flag(&mut rule, "Optional")?;
    let change = if flag(&mut rule, "Prevent")? {
        if optional {
            if recipient != Recipient::Controller
                || vars.get(take(&mut rule, "AICheckSVar")?)
                    != Some(&"Count$ValidLibrary Card.YouOwn")
            {
                return Err("unsupported optional draw prevention".into());
            }
            expect(&mut rule, "AISVarCompare", "EQ0")?;
        }
        Change::Prevent
    } else {
        let mut action = replacement_action(&mut rule, "ReplaceWith", vars)?;
        let api = take(&mut action, "DB")?;
        if optional && api != "GenericChoice" {
            return Err("unsupported optional draw replacement effect".into());
        }
        let change = match api {
            "GenericChoice" if optional && recipient == Recipient::Controller => {
                Change::RevealUntil {
                    random_bottom: reveal_until_choice(&mut action, vars)?,
                }
            }
            "Draw" => {
                if action.remove("Defined").is_some_and(|who| who != "You") {
                    return Err("unsupported replacement draw recipient".into());
                }
                let count = take(&mut action, "NumCards")?
                    .parse()
                    .map_err(|_| "invalid replacement draw count")?;
                let life_loss =
                    if action.contains_key("SubAbility") && recipient == Recipient::Controller {
                        let mut loss = replacement_action(&mut action, "SubAbility", vars)?;
                        expect(&mut loss, "DB", "LoseLife")?;
                        expect(&mut loss, "Defined", "You")?;
                        let amount = take(&mut loss, "LifeAmount")?
                            .parse()
                            .map_err(|_| "invalid replacement draw life loss")?;
                        done(&loss)?;
                        amount
                    } else {
                        0
                    };
                if recipient == Recipient::Controller {
                    Change::Draw { count, life_loss }
                } else {
                    Change::ControllerDraws(count)
                }
            }
            "Token" => Change::Token(token_effect(&mut action, vars)?),
            "Discard" => {
                discard_draw_chain(&mut action, vars)?;
                Change::DiscardThenDrawOrMill
            }
            "Dig"
                if recipient == Recipient::Controller
                    && !action.contains_key("DestinationZone") =>
            {
                if action.remove("Defined").is_some_and(|who| who != "You") {
                    return Err("unsupported draw look recipient".into());
                }
                let count = take(&mut action, "DigNum")?
                    .parse()
                    .map_err(|_| "invalid draw look count")?;
                let look = match (
                    action.remove("ChangeNum"),
                    action.remove("ChangeValid"),
                    action.remove("DestinationZone2"),
                    flag(&mut action, "Reveal")?,
                    flag(&mut action, "NoReveal")?,
                ) {
                    (None | Some("1"), None | Some("Card"), None, false, _) => Look::ChooseOne {
                        count,
                        graveyard: false,
                    },
                    (None | Some("1"), None | Some("Card"), Some("Graveyard"), false, _) => {
                        Look::ChooseOne {
                            count,
                            graveyard: true,
                        }
                    }
                    (Some("All"), Some("Creature"), None, true, false) => {
                        Look::RevealCreatures(count)
                    }
                    _ => return Err("unsupported draw look effect".into()),
                };
                Change::Look(look)
            }
            api @ ("ChangeZone" | "Dig" | "ChoosePlayer") => {
                use crate::game::draw_exile::Mode;
                let mode = super::draw_exile::replacement(api, &mut action, vars)?;
                if matches!(mode, Mode::PlayUntilCleanup(_) | Mode::Contract)
                    && recipient != Recipient::Controller
                {
                    return Err("unsupported draw exile controller".into());
                }
                Change::Exile(mode)
            }
            "WinsGame" if empty_library && recipient == Recipient::Controller => {
                expect(&mut action, "Defined", "You")?;
                Change::Win
            }
            "PutCounter" if empty_library && recipient == Recipient::Controller => {
                expect(&mut action, "Defined", "Self")?;
                expect(&mut action, "CounterType", "P1P1")?;
                let count = action
                    .remove("CounterNum")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "invalid replacement counter count")?;
                Change::PlusCounters(count)
            }
            _ => return Err("unsupported single draw replacement effect".into()),
        };
        done(&action)?;
        change
    };
    rule.remove("Description");
    done(&rule)?;
    Ok(Replacement {
        recipient,
        timing,
        empty_hand,
        empty_library,
        optional,
        change,
    })
}

pub(super) fn require_empty_library(rule: &mut HashMap<&str, &str>) -> Result<(), String> {
    expect(rule, "IsPresent", "Card.YouOwn")?;
    expect(rule, "PresentZone", "Library")?;
    expect(rule, "PresentCompare", "EQ0")
}

fn reveal_until_choice<'a>(
    action: &mut HashMap<&'a str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<bool, String> {
    expect(action, "Defined", "You")?;
    let choices = take(action, "Choices")?;
    let (a, b) = choices
        .split_once(',')
        .ok_or("expected two reveal-until choices")?;
    let parse = |name| -> Result<_, String> {
        let mut dig = fields(vars.get(name).ok_or("missing reveal-until action")?)?;
        for (field, value) in [
            ("DB", "DigUntil"),
            ("FoundDestination", "Hand"),
            ("RevealedDestination", "Library"),
            ("RevealedLibraryPosition", "-1"),
        ] {
            expect(&mut dig, field, value)?;
        }
        dig.remove("ValidDescription");
        dig.remove("SpellDescription");
        let land = match take(&mut dig, "Valid")? {
            "Card.Land" => true,
            "Card.nonLand" => false,
            _ => return Err("unsupported reveal-until filter".into()),
        };
        let random = flag(&mut dig, "RevealRandomOrder")?;
        done(&dig)?;
        Ok((land, random))
    };
    let (land_a, random_a) = parse(a.trim())?;
    let (land_b, random_b) = parse(b.trim())?;
    if land_a == land_b || random_a != random_b {
        return Err("unsupported reveal-until modes".into());
    }
    Ok(random_a)
}

fn flag(fields: &mut HashMap<&str, &str>, key: &str) -> Result<bool, String> {
    match fields.remove(key) {
        None => Ok(false),
        Some("True") => Ok(true),
        _ => Err(format!("unsupported {key} value")),
    }
}

fn replacement_action<'a>(
    source: &mut HashMap<&str, &'a str>,
    field: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<HashMap<&'a str, &'a str>, String> {
    fields(
        vars.get(take(source, field)?)
            .ok_or("missing draw replacement action")?,
    )
}

fn discard_draw_chain<'a>(
    discard: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    for (field, value) in [
        ("Defined", "ReplacedPlayer"),
        ("Mandatory", "True"),
        ("NumCards", "1"),
        ("Mode", "TgtChoose"),
        ("RememberDiscarded", "True"),
    ] {
        expect(discard, field, value)?;
    }
    let mut draw = replacement_action(discard, "SubAbility", vars)?;
    let mut mill = replacement_action(&mut draw, "SubAbility", vars)?;
    for (action, operation, compare) in [(&mut draw, "Draw", "GE1"), (&mut mill, "Mill", "EQ0")] {
        for (field, value) in [
            ("DB", operation),
            ("Defined", "ReplacedPlayer"),
            ("NumCards", "1"),
            ("ConditionDefined", "Remembered"),
            ("ConditionPresent", "Card"),
            ("ConditionCompare", compare),
        ] {
            expect(action, field, value)?;
        }
    }
    let mut cleanup = replacement_action(&mut mill, "SubAbility", vars)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&draw)?;
    done(&mill)?;
    done(&cleanup)
}

pub(crate) fn limit(line: &str) -> Result<crate::game::draw::Limit, String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "CantDraw")?;
    let opponents_only = match take(&mut f, "ValidPlayer")? {
        "Opponent" => true,
        "Player" => false,
        _ => return Err("unsupported draw limit player".into()),
    };
    let per_turn = f
        .remove("DrawLimit")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "invalid draw limit")?;
    f.remove("Description");
    done(&f)?;
    Ok(crate::game::draw::Limit {
        opponents_only,
        per_turn,
    })
}
