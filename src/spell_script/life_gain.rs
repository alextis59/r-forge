use super::{done, expect, fields, take};
use crate::game::life_gain::{Change, Recipient, Replacement};
use crate::game::life_trigger::{Amount, Effect, Event, Player, Rule};
use std::collections::HashMap;

pub(crate) fn trigger<'a>(
    line: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<Rule<'a>>, String> {
    let mut rule = fields(line)?;
    let event = match rule.get("Mode") {
        Some(&"LifeGained") => Event::Gain,
        Some(&"LifeLost") => Event::Loss,
        _ => return Ok(None),
    };
    let script = rule
        .get("Execute")
        .and_then(|action| vars.get(action))
        .ok_or("missing life-change trigger effect")?;
    let mut action = fields(script)?;
    let (effect, amount_field) = match action.remove("DB") {
        Some("GainLife") => {
            if action
                .remove("Defined")
                .is_some_and(|player| player != "You")
            {
                return Ok(None);
            }
            (Effect::Gain, "LifeAmount")
        }
        Some("LoseLife") => match (action.remove("ValidTgts"), action.remove("Defined")) {
            (Some("Opponent"), None) => (Effect::TargetLoses, "LifeAmount"),
            (None, Some("Opponent" | "Player.Opponent")) => (Effect::OpponentsLose, "LifeAmount"),
            _ => return Ok(None),
        },
        Some("Draw") => {
            if action
                .remove("Defined")
                .is_some_and(|player| player != "You")
            {
                return Ok(None);
            }
            (Effect::Draw, "NumCards")
        }
        Some("Mill") if action.remove("Defined") == Some("TriggeredPlayer") => {
            (Effect::Mill, "NumCards")
        }
        Some("PutCounter") if action.remove("CounterType") == Some("P1P1") => {
            if action
                .remove("Defined")
                .is_some_and(|target| target != "Self")
            {
                return Ok(None);
            }
            if event == Event::Gain
                && rule.get("ValidPlayer") == Some(&"You")
                && !rule.contains_key("FirstTime")
                && !rule.contains_key("PlayerTurn")
                && action
                    .get("CounterNum")
                    .is_some_and(|n| n.parse::<u16>().is_ok())
            {
                return Ok(None); // Use the existing fixed controller counter trigger.
            }
            (Effect::CounterSource, "CounterNum")
        }
        Some("PutCounterAll") if action.remove("CounterType") == Some("P1P1") => {
            let selectors = take(&mut action, "ValidCards")?;
            for selector in selectors.split(',') {
                let kind = selector
                    .strip_suffix(".YouCtrl")
                    .ok_or("unsupported counter group controller")?;
                if kind.contains('.') {
                    return Err("unsupported counter group qualifier".into());
                }
                super::board_ability::filter(selector)?;
            }
            (Effect::CounterGroup(selectors), "CounterNum")
        }
        _ => return Ok(None),
    };
    rule.remove("Mode");
    rule.remove("Execute");
    rule.remove("TriggerDescription");
    expect(&mut rule, "TriggerZones", "Battlefield")?;
    let player = match take(&mut rule, "ValidPlayer")? {
        "You" => Player::Controller,
        "Opponent" => Player::Opponent,
        "Player" => Player::Any,
        _ => return Ok(None),
    };
    let condition = |rule: &mut HashMap<&str, &str>, field| match rule.remove(field) {
        None => Ok(false),
        Some("True") => Ok(true),
        Some(_) => Err(format!("unsupported life-change condition {field}")),
    };
    let own_turn = condition(&mut rule, "PlayerTurn")?;
    let first_only = condition(&mut rule, "FirstTime")?;
    done(&rule)?;
    let amount = action.remove(amount_field).unwrap_or("1");
    let amount = if let Ok(fixed) = amount.parse() {
        Amount::Fixed(fixed)
    } else {
        let value = vars.get(amount).ok_or("unknown life-change amount")?;
        let multiplier = match *value {
            "TriggerCount$LifeAmount" => 1,
            value => value
                .strip_prefix("TriggerCount$LifeAmount/Times.")
                .ok_or("unsupported life-change amount")?
                .parse()
                .map_err(|_| "invalid life-change multiplier")?,
        };
        Amount::Changed(multiplier)
    };
    done(&action)?;
    Ok(Some(Rule {
        event,
        player,
        own_turn,
        first_only,
        amount,
        effect,
    }))
}

pub(crate) fn replacement(line: &str, vars: &HashMap<&str, &str>) -> Result<Replacement, String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Event", "GainLife")?;
    expect(&mut rule, "ActiveZones", "Battlefield")?;
    let recipient = match (rule.remove("ValidPlayer"), rule.remove("ValidSource")) {
        (None, None) => Recipient::Any,
        (Some("You"), None) => Recipient::Controller,
        (Some("Opponent"), None) => Recipient::Opponent,
        (None, Some("SpellAbility")) => {
            expect(&mut rule, "SourceController", "True")?;
            Recipient::AbilityController
        }
        _ => return Err("unsupported life-gain recipient".into()),
    };
    let life_at_most = if let Some(key) = rule.remove("CheckSVar") {
        if vars.get(key) != Some(&"Count$YourLifeTotal") {
            return Err("unsupported life-gain replacement condition".into());
        }
        Some(
            take(&mut rule, "SVarCompare")?
                .strip_prefix("LE")
                .ok_or("unsupported life-gain replacement comparison")?
                .parse()
                .map_err(|_| "invalid life-gain replacement threshold")?,
        )
    } else {
        None
    };
    let prevent = match rule.remove("Prevent") {
        Some("True") => true,
        None => false,
        _ => return Err("unsupported life-gain prevention flag".into()),
    };
    let change = if prevent {
        Change::Prevent
    } else {
        let mut action = fields(
            vars.get(take(&mut rule, "ReplaceWith")?)
                .ok_or("missing life-gain replacement effect")?,
        )?;
        let change = match take(&mut action, "DB")? {
            "ReplaceEffect" => {
                expect(&mut action, "VarName", "LifeGained")?;
                let amount = vars
                    .get(take(&mut action, "VarValue")?)
                    .ok_or("missing life-gain replacement amount")?;
                if *amount == "ReplaceCount$LifeGained/Twice" {
                    Change::Double
                } else {
                    Change::Add(
                        amount
                            .strip_prefix("ReplaceCount$LifeGained/Plus.")
                            .ok_or("unsupported life-gain replacement amount")?
                            .parse()
                            .map_err(|_| "invalid life-gain replacement increase")?,
                    )
                }
            }
            "LoseLife" => {
                expect(&mut action, "Defined", "ReplacedPlayer")?;
                require_replaced_gain(&mut action, "LifeAmount", vars)?;
                Change::LoseLife
            }
            "Draw" if recipient == Recipient::Controller => {
                expect(&mut action, "Defined", "You")?;
                require_replaced_gain(&mut action, "NumCards", vars)?;
                Change::Draw
            }
            _ => return Err("unsupported life-gain replacement effect".into()),
        };
        done(&action)?;
        change
    };
    let ai_priority = match rule.remove("AILogic") {
        Some("NoLife") => 0,
        Some("LoseLife") => 1,
        Some("LichDraw") => 2,
        Some("DoubleLife") => 3,
        None => 4,
        _ => return Err("unsupported life-gain replacement AI logic".into()),
    };
    rule.remove("Description");
    done(&rule)?;
    Ok(Replacement {
        recipient,
        change,
        life_at_most,
        ai_priority,
    })
}

fn require_replaced_gain(
    action: &mut HashMap<&str, &str>,
    field: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    if vars.get(take(action, field)?) == Some(&"ReplaceCount$LifeGained") {
        Ok(())
    } else {
        Err("expected the replaced life-gain amount".into())
    }
}
