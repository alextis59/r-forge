use super::{done, expect, fields, take, token_effect};
use crate::game::{Reanimation, saga::Chapter};
use std::{collections::HashMap, sync::Arc};

pub(crate) fn compile<'a>(
    keyword: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Arc<[Chapter<'a>]>, String> {
    let (total, list) = keyword
        .strip_prefix("Chapter:")
        .and_then(|k| k.split_once(':'))
        .ok_or("malformed chapters")?;
    let total: u16 = total.parse().map_err(|_| "invalid chapter count")?;
    let entries = list
        .split(',')
        .map(|id| {
            let mut action = fields(vars.get(id).ok_or("missing chapter effect")?)?;
            let effect = match take(&mut action, "DB")? {
                "Token" => {
                    let effect = token_effect(&mut action, vars)?;
                    if effect.count == crate::game::TokenCount::PaidX {
                        return Err("unsupported paid X for chapter".into());
                    }
                    Chapter::Tokens(effect)
                }
                "Draw" => {
                    if action.contains_key("Defined") {
                        expect(&mut action, "Defined", "You")?;
                    }
                    Chapter::Draw(
                        action
                            .remove("NumCards")
                            .unwrap_or("1")
                            .parse()
                            .map_err(|_| "nonliteral chapter draw")?,
                    )
                }
                "GainLife" => {
                    if action.contains_key("Defined") {
                        expect(&mut action, "Defined", "You")?;
                    }
                    Chapter::GainLife(
                        take(&mut action, "LifeAmount")?
                            .parse()
                            .map_err(|_| "nonliteral chapter life")?,
                    )
                }
                "Sacrifice" => {
                    expect(&mut action, "Defined", "Player.Opponent")?;
                    if action.remove("Amount").is_some_and(|n| n != "1") {
                        return Err("unsupported chapter sacrifice amount".into());
                    }
                    let valid = take(&mut action, "SacValid")?;
                    super::phase_sacrifice::validate_filter(valid)?;
                    Chapter::OpponentSacrifice(valid)
                }
                "Discard" if action.get("Defined") == Some(&"Player.Opponent") => {
                    expect(&mut action, "Defined", "Player.Opponent")?;
                    expect(&mut action, "Mode", "TgtChoose")?;
                    Chapter::OpponentDiscard(
                        action
                            .remove("NumCards")
                            .unwrap_or("1")
                            .parse()
                            .map_err(|_| "nonliteral chapter discard")?,
                    )
                }
                "Discard" => {
                    // This chapter remembers the cards actually discarded for its subsequent draw.
                    expect(&mut action, "Defined", "You")?;
                    expect(&mut action, "Optional", "True")?;
                    expect(&mut action, "Mode", "TgtChoose")?;
                    expect(&mut action, "RememberDiscarded", "True")?;
                    let maximum = take(&mut action, "NumCards")?
                        .parse()
                        .map_err(|_| "nonliteral chapter discard")?;
                    let mut draw = fields(
                        vars.get(take(&mut action, "SubAbility")?)
                            .ok_or("missing chapter draw")?,
                    )?;
                    expect(&mut draw, "DB", "Draw")?;
                    if vars.get(take(&mut draw, "NumCards")?) != Some(&"Remembered$Amount") {
                        return Err("unsupported chapter draw amount".into());
                    }
                    cleanup(take(&mut draw, "SubAbility")?, vars)?;
                    done(&draw)?;
                    Chapter::DiscardUpToAndDraw(maximum)
                }
                "PumpAll" => {
                    let kind = take(&mut action, "ValidCards")?
                        .strip_suffix(".YouCtrl")
                        .filter(|kind| {
                            *kind == "Creature" || crate::game::animation::creature_type(kind)
                        })
                        .ok_or("unsupported chapter pump recipients")?;
                    let power = action
                        .remove("NumAtt")
                        .unwrap_or("0")
                        .parse()
                        .map_err(|_| "nonliteral chapter power")?;
                    let toughness = action
                        .remove("NumDef")
                        .unwrap_or("0")
                        .parse()
                        .map_err(|_| "nonliteral chapter toughness")?;
                    Chapter::PumpControlled {
                        kind,
                        power,
                        toughness,
                    }
                }
                "Animate" => {
                    use crate::game::board_ability::GrantedAbility;
                    expect(&mut action, "Defined", "Self")?;
                    expect(&mut action, "Duration", "Permanent")?;
                    let spell = *vars
                        .get(take(&mut action, "Abilities")?)
                        .ok_or("missing chapter ability")?;
                    let granted = if crate::ability::field(spell, "AB") == Some("Mana") {
                        let super::CompiledMana::Simple(ability) =
                            super::mana_ability(spell, spell)?
                        else {
                            return Err("unsupported chapter mana ability".into());
                        };
                        GrantedAbility::Mana(ability)
                    } else {
                        GrantedAbility::Board(Arc::new(super::board_ability::special_activation(
                            spell, vars,
                        )?))
                    };
                    Chapter::GrantAbility(granted)
                }
                "ChangeZone" if action.get("Origin") == Some(&"Library") => {
                    for (key, value) in [
                        ("Origin", "Library"),
                        ("Destination", "Battlefield"),
                        ("ChangeType", "Artifact.ManaCost0,Artifact.ManaCost1"),
                        ("ChangeNum", "1"),
                    ] {
                        expect(&mut action, key, value)?;
                    }
                    Chapter::FindCheapArtifact
                }
                "ChangeZone" if action.get("Origin") == Some(&"Graveyard") => {
                    expect(&mut action, "Origin", "Graveyard")?;
                    expect(&mut action, "Destination", "Battlefield")?;
                    expect(&mut action, "GainControl", "True")?;
                    let target_type =
                        super::reanimate::target_type(take(&mut action, "ValidTgts")?)
                            .ok_or("unsupported chapter graveyard target")?;
                    for field in ["TargetMin", "TargetMax", "ChangeNum"] {
                        if action.remove(field).is_some_and(|n| n != "1") {
                            return Err("unsupported graveyard chapter target count".into());
                        }
                    }
                    action.remove("TgtPrompt");
                    Chapter::Reanimate(Reanimation {
                        target_type,
                        limit: crate::game::ReanimationLimit::ONE,
                        black_zombies: false,
                        any_graveyard: true,
                        lose_mana_value: false,
                    })
                }
                "ChangeZone" => {
                    expect(&mut action, "Origin", "Battlefield")?;
                    expect(&mut action, "Destination", "Exile")?;
                    expect(&mut action, "RememberChanged", "True")?;
                    let mut ret = fields(
                        vars.get(take(&mut action, "SubAbility")?)
                            .ok_or("missing transformed return")?,
                    )?;
                    for (key, value) in [
                        ("DB", "ChangeZone"),
                        ("Defined", "Remembered"),
                        ("Origin", "Exile"),
                        ("Destination", "Battlefield"),
                        ("Transformed", "True"),
                        ("GainControl", "True"),
                    ] {
                        expect(&mut ret, key, value)?;
                    }
                    cleanup(take(&mut ret, "SubAbility")?, vars)?;
                    done(&ret)?;
                    Chapter::ReturnTransformed
                }
                api => return Err(format!("unsupported chapter effect {api}")),
            };
            done(&action)?;
            Ok(effect)
        })
        .collect::<Result<Vec<_>, String>>()?;
    if total == 0 || entries.len() != usize::from(total) {
        return Err("invalid number of chapters".into());
    }
    Ok(entries.into())
}

fn cleanup(id: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(vars.get(id).ok_or("missing chapter cleanup")?)?;
    expect(&mut f, "DB", "Cleanup")?;
    expect(&mut f, "ClearRemembered", "True")?;
    done(&f)
}
