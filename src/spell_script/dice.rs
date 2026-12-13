use super::{done, expect, fields, take};
use crate::game::{
    StatCounter, TokenCount,
    batch_entry::TargetPump,
    dice::{
        Action, DamageRecipient, Instruction, Plan, Reaction, ResultCheck, RollCount, Spec, Step,
        Trigger, Value,
    },
    phase_trigger::PlayerFilter,
    validity::{Comparison, battlefield_filter_supported},
};
use std::{
    collections::{HashMap, HashSet},
    num::NonZeroU16,
    ops::RangeInclusive,
};

fn spec(f: &mut HashMap<&str, &str>, fixed_count: bool) -> Result<Spec, String> {
    let sides: NonZeroU16 = f
        .remove("Sides")
        .unwrap_or("6")
        .parse()
        .map_err(|_| "invalid die sides")?;
    let count = f
        .remove("Amount")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "variable die count")?;
    let ignore_lowest = f
        .remove("IgnoreLower")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "variable ignored die count")?;
    if fixed_count && ignore_lowest > count {
        return Err("more ignored dice than dice rolled".into());
    }
    let modifier = f
        .remove("Modifier")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "variable dice modifier")?;
    let to_visit = flag(f, "ToVisitYourAttractions")?;
    if to_visit && (sides.get() != 6 || count != 1 || ignore_lowest != 0) {
        return Err("visit instruction must roll one six-sided die".into());
    }
    if f.get("StackDescription") == Some(&"SpellDescription") {
        f.remove("StackDescription");
    }
    if matches!(f.get("AILogic"), Some(&"Combat" | &"AtOppEOT")) {
        f.remove("AILogic");
    }
    Ok(Spec {
        sides,
        count,
        ignore_lowest,
        modifier,
        to_visit,
    })
}

pub(super) fn plan<'a>(
    f: &mut HashMap<&str, &'a str>,
    follow_up: Option<&'a str>,
    vars: &HashMap<&str, &'a str>,
    permanent: bool,
) -> Result<Plan<'a>, String> {
    defined(f, "You")?;
    let count = match f
        .get("Amount")
        .copied()
        .map(|raw| vars.get(raw).copied().unwrap_or(raw))
    {
        Some("Count$xPaid") => RollCount::PaidX,
        Some(value) if value.starts_with("Count$Valid ") => {
            let filter = value.strip_prefix("Count$Valid ").unwrap();
            if !battlefield_filter_supported(filter) {
                return Err("unsupported permanent filter for dice count".into());
            }
            RollCount::MatchingPermanents(filter)
        }
        Some(value) if value.starts_with("Count$TotalManaSpent Treasure") => {
            let suffix = value.strip_prefix("Count$TotalManaSpent Treasure").unwrap();
            let plus = if suffix.is_empty() {
                0
            } else {
                suffix
                    .strip_prefix("/Plus.")
                    .ok_or("unsupported Treasure mana arithmetic")?
                    .parse()
                    .map_err(|_| "invalid Treasure mana addition")?
            };
            RollCount::TreasureMana { plus }
        }
        _ => RollCount::Fixed,
    };
    if count != RollCount::Fixed {
        f.remove("Amount");
    }
    let spec = spec(f, count == RollCount::Fixed)?;
    if count != RollCount::Fixed && spec.to_visit {
        return Err("a visit roll cannot use a variable dice count".into());
    }
    let bindings = ResultBindings {
        total: f.remove("ResultSVar"),
        different: flag(f, "DifferentResults")?,
        parity: flag(f, "EvenOddResults")?,
        maximums: flag(f, "MaxRollsResults")?,
        triggered: false,
    };
    let mut cases = Vec::new();
    if let Some(table) = f.remove("ResultSubAbilities") {
        for entry in table.split(',') {
            let (limits, key) = entry
                .split_once(':')
                .ok_or("invalid die result table entry")?;
            let range = range(limits)?;
            if cases
                .iter()
                .any(|(previous, _): &(RangeInclusive<i32>, _)| {
                    previous.start() <= range.end() && range.start() <= previous.end()
                })
            {
                return Err("overlapping die result ranges".into());
            }
            cases.push((range, instructions(Some(key), bindings, permanent, vars)?));
        }
    }
    let then = instructions(follow_up, bindings, permanent, vars)?;
    Ok(Plan {
        spec,
        count,
        cases: cases.into_boxed_slice(),
        then,
    })
}

pub(super) fn scry_plan<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Spec, String> {
    let follow_up = f.remove("SubAbility");
    let plan = plan(f, follow_up, vars, false)?;
    if plan.count != RollCount::Fixed
        || plan.spec.to_visit
        || !plan.cases.is_empty()
        || !matches!(
            plan.then.as_slice(),
            [Instruction {
                step: Step::Action(Action::Scry(Value::Total)),
                condition: None
            }]
        )
    {
        return Err("unsupported phase roll follow-up".into());
    }
    Ok(plan.spec)
}

pub(crate) fn trigger<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Trigger<'a>, String> {
    let mut f = fields(script)?;
    let once = match take(&mut f, "Mode")? {
        "RolledDie" => false,
        "RolledDieOnce" => true,
        _ => return Err("unsupported dice trigger mode".into()),
    };
    let player = match f.remove("ValidPlayer") {
        Some("You") => PlayerFilter::Controller,
        Some("Opponent") => PlayerFilter::Opponent,
        None | Some("Player") => PlayerFilter::Any,
        _ => return Err("unsupported roller filter".into()),
    };
    let visit_only = flag(&mut f, "RolledToVisitAttractions")?;
    let natural = flag(&mut f, "Natural")?;
    let sides = f
        .remove("ValidSides")
        .map(str::parse)
        .transpose()
        .map_err(|_| "invalid dice trigger sides")?;
    let number = f
        .remove("Number")
        .map(str::parse)
        .transpose()
        .map_err(|_| "invalid die number")?;
    let mut check = Vec::new();
    if let Some(results) = f.remove("ValidResult") {
        for condition in results.split(',') {
            check.push(match condition {
                "Highest" => ResultCheck::Highest,
                s => {
                    let (op, value) = s
                        .parse()
                        .ok()
                        .map(|n| (Comparison::Eq, n))
                        .or_else(|| Comparison::parse(s))
                        .ok_or("invalid die result restriction")?;
                    ResultCheck::Compare(op, value)
                }
            });
        }
    }
    if once && (number.is_some() || !check.is_empty() || natural) {
        return Err("per-die restriction on a single trigger for the whole roll".into());
    }
    let execute = take(&mut f, "Execute")?;
    let mut optional = match f.remove("OptionalDecider") {
        None => false,
        Some("You") => true,
        _ => return Err("unsupported dice trigger decision maker".into()),
    };
    flag(&mut f, "Secondary")?;
    let mut action = fields(vars.get(execute).ok_or("missing dice trigger action")?)?;
    let reaction = match f.remove("TriggerZones").unwrap_or("Battlefield") {
        "Battlefield" if action.get("DB") == Some(&"TapOrUntap") => {
            expect(&mut action, "DB", "TapOrUntap")?;
            let valid = take(&mut action, "ValidTgts")?;
            if !battlefield_filter_supported(valid) {
                return Err("unsupported tap-or-untap target".into());
            }
            action.remove("TgtPrompt");
            done(&action)?;
            // TapOrUntapEffect allows the controller to leave the card in its current state.
            optional = true;
            Reaction::TapOrUntap(valid)
        }
        "Battlefield"
            if action.get("DB") == Some(&"ChangeZone")
                && action.get("Origin") == Some(&"Graveyard") =>
        {
            expect(&mut action, "DB", "ChangeZone")?;
            let rule = super::targeted_entry_graveyard(&mut action, vars, optional)?;
            done(&action)?;
            Reaction::MoveGraveyard(rule)
        }
        "Battlefield" => Reaction::Actions(
            instructions(
                Some(execute),
                ResultBindings {
                    triggered: true,
                    ..ResultBindings::default()
                },
                true,
                vars,
            )?
            .into(),
        ),
        "Graveyard" => {
            for (key, value) in [
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Graveyard"),
            ] {
                expect(&mut action, key, value)?;
            }
            optional |= flag(&mut action, "Optional")?;
            let battlefield = match take(&mut action, "Destination")? {
                "Hand" => false,
                "Battlefield" => true,
                _ => return Err("unsupported destination for dice-triggered self-return".into()),
            };
            if battlefield && visit_only {
                // Lifetime Pass Holder's printed trigger offers a choice even though the pinned
                // script omits OptionalDecider and Optional on the return.
                optional |= crate::ability::field(script, "TriggerDescription")
                    .is_some_and(|description| description.contains("you may return"));
            }
            done(&action)?;
            Reaction::ReturnSelf { battlefield }
        }
        _ => return Err("unsupported dice trigger zone".into()),
    };
    done(&f)?;
    Ok(Trigger {
        once,
        player,
        sides,
        number,
        visit_only,
        natural,
        optional,
        check: check.into_boxed_slice(),
        reaction,
    })
}

pub(crate) fn extra_die<'a>(script: &'a str, vars: &HashMap<&str, &'a str>) -> Result<(), String> {
    let mut rule = fields(script)?;
    for (key, value) in [
        ("Event", "RollDice"),
        ("ActiveZones", "Battlefield"),
        ("ValidPlayer", "You"),
    ] {
        expect(&mut rule, key, value)?;
    }
    let mut add = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing replacement die count")?,
    )?;
    let mut ignore = fields(
        vars.get(take(&mut add, "SubAbility")?)
            .ok_or("missing extra die's ignore effect")?,
    )?;
    for (effect, name, value) in [
        (&mut add, "Number", "ReplaceCount$Number/Plus.1"),
        (&mut ignore, "Ignore", "ReplaceCount$Ignore/Plus.1"),
    ] {
        expect(effect, "DB", "ReplaceEffect")?;
        expect(effect, "VarName", name)?;
        expect(effect, "VarValue", value)?;
        done(effect)?;
    }
    rule.remove("Description");
    done(&rule)
}

pub(super) fn choose_extra_die<'a>(
    activation: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    let linked = |key| fields(vars.get(key).ok_or("missing dice replacement clause")?);
    for (key, value) in [
        ("RememberObjects", "Targeted"),
        ("ExileOnMoved", "Battlefield"),
    ] {
        expect(activation, key, value)?;
    }
    let mut rule = linked(take(activation, "ReplacementEffects")?)?;
    expect(&mut rule, "Event", "RollDice")?;
    expect(&mut rule, "ValidPlayer", "Player.IsRemembered")?;
    rule.remove("Description");
    let mut add = linked(take(&mut rule, "ReplaceWith")?)?;
    done(&rule)?;
    for (key, value) in [
        ("DB", "ReplaceEffect"),
        ("VarName", "Number"),
        ("VarValue", "ReplaceCount$Number/Plus.1"),
    ] {
        expect(&mut add, key, value)?;
    }
    let mut ignore = linked(take(&mut add, "SubAbility")?)?;
    done(&add)?;
    for (key, value) in [
        ("DB", "ReplaceEffect"),
        ("VarName", "IgnoreChosen"),
        ("VarType", "Map"),
        ("VarKey", "You"),
        ("VarValue", "1"),
    ] {
        expect(&mut ignore, key, value)?;
    }
    let mut expire = linked(take(&mut ignore, "SubAbility")?)?;
    done(&ignore)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Command"),
        ("Destination", "Exile"),
    ] {
        expect(&mut expire, key, value)?;
    }
    done(&expire)
}

#[derive(Clone, Copy, Default)]
struct ResultBindings<'a> {
    total: Option<&'a str>,
    triggered: bool,
    different: bool,
    parity: bool,
    maximums: bool,
}

fn instructions<'a>(
    next: Option<&'a str>,
    bindings: ResultBindings<'a>,
    permanent: bool,
    vars: &HashMap<&str, &'a str>,
) -> Result<Vec<Instruction<'a>>, String> {
    instruction_chain(next, bindings, permanent, vars, &mut HashSet::new())
}

fn instruction_chain<'a>(
    mut next: Option<&'a str>,
    bindings: ResultBindings<'a>,
    permanent: bool,
    vars: &HashMap<&str, &'a str>,
    seen: &mut HashSet<&'a str>,
) -> Result<Vec<Instruction<'a>>, String> {
    let mut visited = Vec::new();
    let mut instructions = Vec::new();
    while let Some(key) = next {
        if !seen.insert(key) {
            return Err("cyclic die result follow-up".into());
        }
        visited.push(key);
        let mut f = fields(vars.get(key).ok_or("missing die result follow-up")?)?;
        next = f.remove("SubAbility");
        if f.get("StackDescription") == Some(&"None") {
            f.remove("StackDescription");
        }
        let amount = |value| amount(value, bindings, vars);
        let condition = if let Some(left) = f.remove("ConditionCheckSVar") {
            let (op, right) = f
                .remove("ConditionSVarCompare")
                .unwrap_or("GE1")
                .split_at_checked(2)
                .ok_or("missing dice comparison")?;
            Some((
                amount(left)?,
                Comparison::operator(op).ok_or("unsupported dice comparison")?,
                amount(right)?,
            ))
        } else {
            None
        };
        let op = take(&mut f, "DB")?;
        if op == "Branch" {
            let left = amount(take(&mut f, "BranchConditionSVar")?)?;
            let (op, right) = f
                .remove("BranchConditionSVarCompare")
                .unwrap_or("GE1")
                .split_at_checked(2)
                .ok_or("missing dice branch comparison")?;
            let comparison =
                Comparison::operator(op).ok_or("unsupported dice branch comparison")?;
            let yes =
                instruction_chain(f.remove("TrueSubAbility"), bindings, permanent, vars, seen)?;
            let no =
                instruction_chain(f.remove("FalseSubAbility"), bindings, permanent, vars, seen)?;
            done(&f)?;
            instructions.push(Instruction {
                step: Step::Branch {
                    test: (left, comparison, amount(right)?),
                    yes: yes.into_boxed_slice(),
                    no: no.into_boxed_slice(),
                },
                condition,
            });
            continue;
        }
        let action = match op {
            "Draw" | "Scry" | "Mill" => {
                defined(&mut f, "You")?;
                match op {
                    "Draw" => Action::Draw(amount(f.remove("NumCards").unwrap_or("1"))?),
                    "Scry" => Action::Scry(amount(take(&mut f, "ScryNum")?)?),
                    _ => Action::Mill(amount(take(&mut f, "NumCards")?)?),
                }
            }
            "Dig" | "Surveil" => Action::SelectLibrary(super::library_selection(op, &mut f)?),
            "GainLife" | "LoseLife" => {
                let opponents = match f.remove("Defined").unwrap_or("You") {
                    "You" => false,
                    "Opponent" | "Player.Opponent" => true,
                    _ => return Err("unsupported die roll life recipient".into()),
                };
                Action::Life {
                    amount: amount(take(&mut f, "LifeAmount")?)?,
                    lose: op == "LoseLife",
                    opponents,
                }
            }
            "DealDamage" if bindings.triggered => {
                let recipient = match take(&mut f, "Defined")? {
                    "Opponent" | "Player.Opponent" => DamageRecipient::Opponents,
                    "Self" => DamageRecipient::Source,
                    _ => return Err("unsupported dice damage recipient".into()),
                };
                Action::Damage(amount(take(&mut f, "NumDmg")?)?, recipient)
            }
            "Token" => {
                let count = amount(f.remove("TokenAmount").unwrap_or("1"))?;
                let token = super::token_effect(&mut f, vars)?;
                debug_assert_eq!(token.count, TokenCount::Fixed(1));
                Action::Tokens(token, count)
            }
            "OpenAttraction" => Action::OpenAttractions(super::attraction::open(&mut f)?),
            "WinsGame" => {
                defined(&mut f, "You")?;
                Action::Win
            }
            "PutCounter" if permanent => {
                defined(&mut f, "Self")?;
                let counter = match take(&mut f, "CounterType")? {
                    "P1P1" => StatCounter::Plus,
                    "M1M1" => StatCounter::Minus,
                    "CHARGE" => StatCounter::Charge,
                    _ => return Err("unsupported die roll counter type".into()),
                };
                Action::Counters(counter, amount(f.remove("CounterNum").unwrap_or("1"))?)
            }
            "Pump" if permanent => {
                defined(&mut f, "Self")?;
                let power = amount(f.remove("NumAtt").unwrap_or("0"))?;
                let toughness = amount(f.remove("NumDef").unwrap_or("0"))?;
                let mut pump = TargetPump::default();
                super::entry_pump_values(&mut f, &mut pump)?;
                Action::Pump(pump, power, toughness)
            }
            _ => return Err(format!("unsupported die roll follow-up {op}")),
        };
        done(&f)?;
        instructions.push(Instruction {
            step: Step::Action(action),
            condition,
        });
    }
    for key in visited {
        seen.remove(key);
    }
    Ok(instructions)
}

fn amount<'a>(
    text: &'a str,
    bindings: ResultBindings<'a>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Value<'a>, String> {
    if let Ok(n) = text.parse() {
        return Ok(Value::Fixed(n));
    }
    let text = text.strip_prefix('+').unwrap_or(text);
    if bindings.total == Some(text) {
        return Ok(Value::Total);
    }
    let variable = vars.get(text).copied().unwrap_or(text);
    match variable.strip_prefix("SVar$").unwrap_or(variable) {
        "TriggerCount$Result" if bindings.triggered => Ok(Value::Total),
        "TriggerCountMax$Result" if bindings.triggered => Ok(Value::Highest),
        "DifferentResults" if bindings.different => Ok(Value::Different),
        "EvenResults" if bindings.parity => Ok(Value::Even),
        "OddResults" if bindings.parity => Ok(Value::Odd),
        "MaxRolls" if bindings.maximums => Ok(Value::Maximums),
        value
            if let Some(filter) = value.strip_prefix("Count$Valid ")
                && battlefield_filter_supported(filter) =>
        {
            Ok(Value::MatchingPermanents(filter))
        }
        _ => Err(format!("unsupported die roll amount {text}")),
    }
}

fn flag(fields: &mut HashMap<&str, &str>, key: &str) -> Result<bool, String> {
    match fields.remove(key) {
        None => Ok(false),
        Some("True") => Ok(true),
        _ => Err(format!("unsupported dice flag {key}")),
    }
}

fn defined(fields: &mut HashMap<&str, &str>, expected: &str) -> Result<(), String> {
    if fields.contains_key("Defined") {
        expect(fields, "Defined", expected)
    } else {
        Ok(())
    }
}

fn range(text: &str) -> Result<RangeInclusive<i32>, String> {
    let (from, to) = if let Some(low) = text.strip_suffix('+') {
        (
            low.parse().map_err(|_| "invalid die result range")?,
            i32::MAX,
        )
    } else {
        let (low, high) = text.split_once('-').unwrap_or((text, text));
        (
            low.parse().map_err(|_| "invalid die result lower bound")?,
            high.parse().map_err(|_| "invalid die result upper bound")?,
        )
    };
    if from > to {
        return Err("reversed die result range".into());
    }
    Ok(from..=to)
}
