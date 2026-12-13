use super::{done, expect, fields, take};
use crate::game::{
    Phase,
    phase_sacrifice::{Amount, Instruction, Penalty, PlayerFilter, Rule, Who},
};
use crate::mana::ManaCost;
use std::{collections::HashMap, sync::Arc};

pub(super) fn validate_filter(valid: &str) -> Result<(), String> {
    for clause in valid.split(',') {
        let (kind, quality) = clause.split_once('.').unwrap_or((clause, ""));
        if !matches!(
            kind,
            "Permanent" | "Creature" | "Land" | "Artifact" | "Enchantment" | "Planeswalker"
        ) || !matches!(
            quality,
            "" | "!token" | "Other" | "nonVampire" | "nonZombie" | "MonoColor"
        ) {
            return Err("unsupported sacrifice filter".into());
        }
    }
    Ok(())
}

pub(crate) fn compile<'a>(
    trigger: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Rule<'a>, String> {
    let linked = |name: &str| fields(vars.get(name).ok_or("missing sacrifice subability")?);
    let mut t = fields(trigger)?;
    expect(&mut t, "Mode", "Phase")?;
    expect(&mut t, "TriggerZones", "Battlefield")?;
    let phase = match take(&mut t, "Phase")? {
        "Upkeep" => Phase::Upkeep,
        "End of Turn" => Phase::End,
        _ => return Err("unsupported sacrifice phase".into()),
    };
    let subject = t.remove("ValidPlayer");
    let enchanted_player_only = subject == Some("Player.EnchantedBy");
    let turn = match subject {
        None | Some("Player" | "Player.EnchantedBy") => PlayerFilter::Any,
        Some("You") => PlayerFilter::Controller,
        Some("Opponent") => PlayerFilter::Opponent,
        _ => return Err("unsupported sacrifice turn".into()),
    };
    let mut action = linked(take(&mut t, "Execute")?)?;
    done(&t)?;
    expect(&mut action, "DB", "Sacrifice")?;
    if action.remove("Amount").is_some_and(|n| n != "1") {
        return Err("unsupported sacrifice amount".into());
    }
    let valid = action.remove("SacValid").unwrap_or("Self");
    let who = match action.remove("Defined") {
        None | Some("You") => Who::Controller,
        Some("Opponent") => Who::Opponent,
        Some("TriggeredPlayer") => Who::Active,
        Some("Player") => Who::Each,
        _ => return Err("unsupported sacrificing player".into()),
    };
    let instruction = if valid == "Self" && who == Who::Controller {
        let unless = if let Some(mana) = action.remove("UnlessCost") {
            expect(&mut action, "UnlessPayer", "You")?;
            let cost: ManaCost = mana.parse()?;
            if cost.x_symbols != 0 || mana.contains('P') {
                return Err("unsupported phase payment".into());
            }
            Some(Arc::new(cost))
        } else {
            None
        };
        Instruction::Source { unless }
    } else {
        validate_filter(valid)?;
        action.remove("SacMessage");
        let penalty = if enchanted_player_only {
            if who != Who::Active {
                return Err("unsupported enchanted player sacrifice recipient".into());
            }
            expect(&mut action, "RememberSacrificed", "True")?;
            let mut lose = linked(take(&mut action, "SubAbility")?)?;
            expect(&mut lose, "DB", "LoseLife")?;
            expect(&mut lose, "Defined", "TriggeredPlayer")?;
            if vars.get(take(&mut lose, "ConditionCheckSVar")?) != Some(&"Remembered$Amount") {
                return Err("unsupported sacrifice failure condition".into());
            }
            expect(&mut lose, "ConditionSVarCompare", "EQ0")?;
            let life = take(&mut lose, "LifeAmount")?
                .parse()
                .map_err(|_| "invalid sacrifice life loss")?;
            let mut clear = linked(take(&mut lose, "SubAbility")?)?;
            done(&lose)?;
            expect(&mut clear, "DB", "Cleanup")?;
            expect(&mut clear, "ClearRemembered", "True")?;
            done(&clear)?;
            Some(Penalty {
                life: Amount::Fixed(life),
                sacrifice_source: false,
            })
        } else if action.contains_key("Optional") {
            expect(&mut action, "Optional", "True")?;
            expect(&mut action, "RememberSacrificed", "True")?;
            let mut lose = linked(take(&mut action, "SubAbility")?)?;
            expect(&mut lose, "DB", "LoseLife")?;
            let after_loss = take(&mut lose, "SubAbility")?;
            let amount = take(&mut lose, "LifeAmount")?;
            let life = if let Ok(n) = amount.parse() {
                Amount::Fixed(n)
            } else {
                let (count, factor) = vars
                    .get(amount)
                    .and_then(|v| v.strip_prefix("SVar$"))
                    .and_then(|v| v.split_once("/Times."))
                    .ok_or("unsupported sacrifice life amount")?;
                if vars.get(count) != Some(&"Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn") {
                    return Err("unsupported graveyard count".into());
                }
                Amount::GraveyardSpells(
                    factor
                        .parse()
                        .map_err(|_| "invalid sacrifice life multiplier")?,
                )
            };
            let (sacrifice_source, cleanup) = match (who, take(&mut lose, "Defined")?) {
                (Who::Opponent, "OppNonRememberedController") => (false, after_loss),
                (Who::Active, "TriggeredPlayer") => {
                    let mut sacrifice = linked(after_loss)?;
                    expect(&mut sacrifice, "DB", "Sacrifice")?;
                    expect(&mut sacrifice, "SacValid", "Self")?;
                    for f in [&mut lose, &mut sacrifice] {
                        expect(f, "ConditionDefined", "Remembered")?;
                        expect(f, "ConditionPresent", "Card")?;
                        expect(f, "ConditionCompare", "EQ0")?;
                    }
                    let cleanup = take(&mut sacrifice, "SubAbility")?;
                    done(&sacrifice)?;
                    (true, cleanup)
                }
                _ => return Err("unsupported sacrifice penalty recipient".into()),
            };
            done(&lose)?;
            let mut clear = linked(cleanup)?;
            expect(&mut clear, "DB", "Cleanup")?;
            expect(&mut clear, "ClearRemembered", "True")?;
            done(&clear)?;
            Some(Penalty {
                life,
                sacrifice_source,
            })
        } else {
            None
        };
        Instruction::Choose {
            who,
            valid,
            penalty,
        }
    };
    done(&action)?;
    Ok(Rule {
        phase,
        turn,
        enchanted_player_only,
        instruction,
    })
}
