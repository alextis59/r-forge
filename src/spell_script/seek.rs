use super::{done, expect, fields, take};
use crate::game::{
    Effect,
    seek::{Branch, BranchEffect, Condition, Count, Filters, FollowUp, Rule},
    validity::{Comparison, library_filter_supported},
};
use std::collections::HashMap;

pub(super) fn rule<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Rule<'a>, String> {
    f.remove("StackDescription");
    if f.remove("Defined").is_some_and(|who| who != "You") {
        return Err("unsupported seek player".into());
    }
    let filters = match (f.remove("Type"), f.remove("Types")) {
        (None, None) => Filters::One("Card"),
        (Some(filter), None) if library_filter_supported(filter) => Filters::One(filter),
        (None, Some(types))
            if types
                .split(',')
                .map(str::trim)
                .all(library_filter_supported) =>
        {
            Filters::Separate(types)
        }
        _ => return Err("unsupported seek filter".into()),
    };
    let count = match f.remove("Num").unwrap_or("1") {
        value if vars.get(value).copied() == Some("Count$xPaid") => Count::PaidX,
        value => Count::Fixed(value.parse().map_err(|_| "unsupported seek count")?),
    };
    let top = f
        .remove("DefinedCards")
        .map(|defined| {
            defined
                .strip_prefix("Top_")
                .and_then(|value| value.strip_suffix("_OfLibrary"))
                .ok_or("unsupported seek library range")?
                .parse()
                .map_err(|_| "invalid seek library range")
        })
        .transpose()?;
    Ok(Rule {
        filters,
        count,
        top,
    })
}

pub(crate) fn token_trigger<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::TokenEffect<'a>, String> {
    let mut trigger = fields(script)?;
    expect(&mut trigger, "Mode", "SeekAll")?;
    expect(&mut trigger, "ValidPlayer", "You")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let key = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(vars.get(key).ok_or("missing seek trigger effect")?)?;
    expect(&mut action, "DB", "Token")?;
    let tokens = super::token_effect(&mut action, vars)?;
    done(&action)?;
    if matches!(tokens.count, crate::game::TokenCount::PaidX) {
        return Err("unsupported paid X in a seek trigger".into());
    }
    Ok(tokens)
}

pub(super) fn branch<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Branch<'a>, String> {
    let check = take(f, "BranchConditionSVar")?;
    let compare = f.remove("BranchConditionSVarCompare").unwrap_or("GE1");
    let condition = match vars.get(check).copied() {
        Some("Count$CastTotalManaSpent Treasure") => {
            Condition::CastMana(super::treasure_spent_condition(compare)?)
        }
        Some("Count$ValidHand Land.YouCtrl") => {
            let (op, amount) =
                Comparison::parse(compare).ok_or("invalid land in hand comparison")?;
            Condition::LandsInHand(op, amount)
        }
        _ => return Err("unsupported seek branch condition".into()),
    };
    let mut parse = |key| {
        let mut action = fields(
            vars.get(take(f, key)?)
                .ok_or("missing seek branch action")?,
        )?;
        action.remove("StackDescription");
        let action_kind = match take(&mut action, "DB")? {
            "Seek" => BranchEffect::Seek(rule(&mut action, vars)?),
            "Draw" => {
                if action.remove("Defined").is_some_and(|who| who != "You") {
                    return Err("unsupported seek branch draw recipient".to_owned());
                }
                BranchEffect::Draw(
                    action
                        .remove("NumCards")
                        .unwrap_or("1")
                        .parse()
                        .map_err(|_| "invalid seek branch draw count")?,
                )
            }
            _ => return Err("unsupported seek branch action".into()),
        };
        done(&action)?;
        Ok(action_kind)
    };
    let yes = parse("TrueSubAbility")?;
    let no = parse("FalseSubAbility")?;
    if !matches!(yes, BranchEffect::Seek(_)) && !matches!(no, BranchEffect::Seek(_)) {
        return Err("expected a seek effect in the branch".into());
    }
    Ok(Branch { condition, yes, no })
}

pub(super) fn remembered<'a>(
    mut f: HashMap<&str, &'a str>,
    next: Option<&'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Vec<Effect<'a>>, String> {
    let action = |name| -> Result<_, String> {
        let mut f = fields(vars.get(name).ok_or("missing seek follow-up")?)?;
        f.remove("StackDescription");
        Ok(f)
    };
    expect(&mut f, "RememberFound", "True")?;
    let rule = rule(&mut f, vars)?;
    done(&f)?;
    let mut transfer = action(next.ok_or("missing move of sought cards")?)?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Hand"),
        ("Defined", "Remembered"),
    ] {
        expect(&mut transfer, field, value)?;
    }
    let after_transfer = take(&mut transfer, "SubAbility")?;
    match take(&mut transfer, "Destination")? {
        "Battlefield" => {
            let tapped = match transfer.remove("Tapped") {
                None | Some("False") => false,
                Some("True") => true,
                _ => return Err("unsupported tapped seek destination".into()),
            };
            let kicked = match transfer.remove("Condition") {
                None => false,
                Some("Kicked") => true,
                _ => return Err("unsupported seek battlefield condition".into()),
            };
            done(&transfer)?;
            let mut cleanup = action(after_transfer)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&cleanup)?;
            Ok(vec![Effect::Seek(
                rule,
                Some(FollowUp::Battlefield { tapped, kicked }),
            )])
        }
        "Library" => {
            for key in ["Shuffle", "Optional", "ForgetChanged"] {
                expect(&mut transfer, key, "True")?;
            }
            done(&transfer)?;
            let mut reseek = action(after_transfer)?;
            for (field, value) in [
                ("DB", "Seek"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
            ] {
                expect(&mut reseek, field, value)?;
            }
            let mut cleanup = action(take(&mut reseek, "SubAbility")?)?;
            if self::rule(&mut reseek, vars)? != rule {
                return Err("unsupported redraw with a different seek rule".into());
            }
            done(&reseek)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            let mut effect = action(take(&mut cleanup, "SubAbility")?)?;
            done(&cleanup)?;
            expect(&mut effect, "DB", "Effect")?;
            expect(&mut effect, "Duration", "Permanent")?;
            let mut rule_script = action(take(&mut effect, "StaticAbilities")?)?;
            done(&effect)?;
            for (field, value) in [
                ("Mode", "Continuous"),
                ("Affected", "You"),
                ("SetMaxHandSize", "Unlimited"),
            ] {
                expect(&mut rule_script, field, value)?;
            }
            rule_script.remove("Description");
            done(&rule_script)?;
            Ok(vec![
                Effect::Seek(rule, Some(FollowUp::Redraw)),
                Effect::NoMaximumHandSize,
            ])
        }
        _ => Err("unsupported destination for sought cards".into()),
    }
}
