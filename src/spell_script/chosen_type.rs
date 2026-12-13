use super::{cast_restriction::creature_type_policy, done, expect, fields, take};
use crate::game::chosen_type::{Action, Rule, Selection};
use std::collections::HashMap;

pub(super) fn compile(script: &str, vars: &HashMap<&str, &str>) -> Result<Rule, String> {
    let mut choice = fields(script)?;
    expect(&mut choice, "SP", "ChooseType")?;
    expect(&mut choice, "Type", "Creature")?;
    if choice.remove("Defined").is_some_and(|who| who != "You") {
        return Err("unsupported creature type chooser".into());
    }
    let policy = creature_type_policy(choice.remove("AILogic"))?;
    let key = take(&mut choice, "SubAbility")?;
    done(&choice)?;
    let mut effect = fields(vars.get(key).ok_or("missing chosen creature type effect")?)?;
    let action = match take(&mut effect, "DB")? {
        "Draw" => {
            if vars.get(take(&mut effect, "NumCards")?)
                != Some(&"Count$Valid Permanent.ChosenType+YouCtrl")
            {
                return Err("unsupported chosen creature type draw count".into());
            }
            Action::Draw
        }
        "DestroyAll" => {
            if effect
                .remove("Zone")
                .is_some_and(|zone| zone != "Battlefield")
            {
                return Err("unsupported chosen creature type destroy zone".into());
            }
            let selection = selection(take(&mut effect, "ValidCards")?)?;
            if selection.controlled {
                return Err("unsupported controlled creature destruction filter".into());
            }
            Action::Destroy(selection)
        }
        "PumpAll" => {
            let selection = selection(take(&mut effect, "ValidCards")?)?;
            let power = effect
                .remove("NumAtt")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "nonliteral chosen creature type power")?;
            let toughness = effect
                .remove("NumDef")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "nonliteral chosen creature type toughness")?;
            let indestructible = match effect.remove("KW") {
                None => false,
                Some("Indestructible") => true,
                _ => return Err("unsupported chosen creature type keyword".into()),
            };
            if effect.contains_key("IsCurse") {
                expect(&mut effect, "IsCurse", "True")?;
            }
            Action::Pump {
                selection,
                power,
                toughness,
                indestructible,
            }
        }
        "ChangeZoneAll" => {
            expect(&mut effect, "ChangeType", "Creature.ChosenType+YouOwn")?;
            expect(&mut effect, "Origin", "Graveyard")?;
            expect(&mut effect, "Destination", "Battlefield")?;
            Action::Return
        }
        _ => return Err("unsupported chosen creature type effect".into()),
    };
    done(&effect)?;
    Ok(Rule { policy, action })
}

fn selection(filter: &str) -> Result<Selection, String> {
    let (negated, controlled) = match filter {
        "Creature.ChosenType" => (false, false),
        "Creature.IsNotChosenType" => (true, false),
        "Creature.YouCtrl+ChosenType" | "Creature.ChosenType+YouCtrl" => (false, true),
        _ => return Err("unsupported chosen creature type filter".into()),
    };
    Ok(Selection {
        negated,
        controlled,
    })
}
