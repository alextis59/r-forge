use super::{done, expect, fields, take};
use crate::game::morph::{Morph, TurnUpCost, TurnUpEffect};
use std::collections::HashMap;

pub(crate) fn keyword(raw: &str, megamorph: bool) -> Result<Morph, String> {
    let cost = if let Some(reveal) = raw
        .strip_prefix("Reveal<1/Card.")
        .and_then(|s| s.strip_suffix('>'))
    {
        let color = match reveal {
            "White/white" => 1,
            "Blue/blue" => 2,
            "Black/black" => 4,
            "Red/red" => 8,
            "Green/green" => 16,
            _ => return Err("unsupported morph reveal cost".into()),
        };
        TurnUpCost::RevealColor(color)
    } else {
        match raw {
            "Return<2/Island>" => TurnUpCost::Return {
                count: 2,
                kind: "Island",
            },
            "Return<1/Bird>" => TurnUpCost::Return {
                count: 1,
                kind: "Bird",
            },
            "Discard<1/Card>" => TurnUpCost::Discard(None),
            "Discard<1/Zombie>" => TurnUpCost::Discard(Some("Zombie")),
            "Sac<1/Creature.Other/another creature>" => TurnUpCost::Sacrifice {
                count: 1,
                kind: "Creature",
            },
            "Sac<2/Mountain>" => TurnUpCost::Sacrifice {
                count: 2,
                kind: "Mountain",
            },
            "PayLife<5>" => TurnUpCost::PayLife(5),
            _ => TurnUpCost::Mana(raw.parse()?),
        }
    };
    Ok(Morph { cost, megamorph })
}

pub(crate) fn turn_up_effect<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<TurnUpEffect<'a>, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "TurnFaceUp")?;
    expect(&mut trigger, "ValidCard", "Card.Self")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let mut effect = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing face-up trigger effect")?,
    )?;
    done(&trigger)?;
    let result = match take(&mut effect, "DB")? {
        "LoseLife" => {
            expect(&mut effect, "ValidTgts", "Player")?;
            effect.remove("TgtPrompt");
            TurnUpEffect::LoseTargetLife(
                take(&mut effect, "LifeAmount")?
                    .parse()
                    .map_err(|_| "variable life loss")?,
            )
        }
        "Draw" => {
            expect(&mut effect, "Defined", "You")?;
            TurnUpEffect::Draw(
                take(&mut effect, "NumCards")?
                    .parse()
                    .map_err(|_| "variable draw")?,
            )
        }
        "GainLife" => {
            expect(&mut effect, "Defined", "You")?;
            TurnUpEffect::GainLife(
                take(&mut effect, "LifeAmount")?
                    .parse()
                    .map_err(|_| "variable life gain")?,
            )
        }
        "PumpAll" => {
            expect(&mut effect, "ValidCards", "Creature")?;
            expect(&mut effect, "NumAtt", "-X")?;
            expect(&mut effect, "NumDef", "-X")?;
            if vars.get("X").copied() != Some("Count$xPaid") {
                return Err("unsupported turn-up pump amount".into());
            }
            TurnUpEffect::ShrinkAllByX
        }
        "DealDamage" => {
            expect(&mut effect, "ValidTgts", "Creature")?;
            expect(&mut effect, "TargetMin", "1")?;
            let total = take(&mut effect, "NumDmg")?;
            expect(&mut effect, "TargetMax", total)?;
            expect(&mut effect, "DividedAsYouChoose", total)?;
            effect.remove("TgtPrompt");
            TurnUpEffect::DivideCreatureDamage(
                total.parse().map_err(|_| "variable divided damage")?,
            )
        }
        "Token" => TurnUpEffect::Tokens(super::token_effect(&mut effect, vars)?),
        "SkipPhase" => {
            expect(&mut effect, "Defined", "Player.Opponent")?;
            expect(&mut effect, "Step", "Untap")?;
            TurnUpEffect::SkipOpponentsUntap
        }
        _ => return Err("unsupported turn-up effect".into()),
    };
    done(&effect)?;
    Ok(result)
}
pub(crate) fn turn_down_others(line: &str) -> Result<(), String> {
    let mut f = super::fields(line)?;
    super::expect(&mut f, "DB", "SetState")?;
    super::expect(&mut f, "Defined", "Valid Creature.!token+Other+faceUp")?;
    super::expect(&mut f, "Mode", "TurnFaceDown")?;
    super::done(&f)
}
