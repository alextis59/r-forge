use super::{done, expect, fields, take, token_effect};
use crate::game::{
    damage_received::{Amount, Effect, Rule},
    entry_damage,
};
use std::collections::HashMap;

pub(crate) fn compile<'a>(raw: &'a str, vars: &HashMap<&str, &'a str>) -> Result<Rule<'a>, String> {
    let mut trigger = fields(raw)?;
    expect(&mut trigger, "Mode", "DamageDoneOnce")?;
    expect(&mut trigger, "ValidTarget", "Card.Self")?;
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let optional = match trigger.remove("OptionalDecider") {
        None => false,
        Some("You") => true,
        _ => return Err("unsupported damage trigger decider".into()),
    };
    let combat = match trigger.remove("CombatDamage") {
        None => None,
        Some("True") => Some(true),
        Some("False") => Some(false),
        _ => return Err("invalid combat damage condition".into()),
    };
    let lookup = |name| fields(vars.get(name).ok_or("missing damage trigger effect")?);
    let mut action = lookup(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    let amount = |value: &str| match value.parse::<u16>() {
        Ok(amount) => Ok(Amount::Fixed(amount)),
        Err(_) if vars.get(value) == Some(&"TriggerCount$DamageAmount") => Ok(Amount::Damage),
        Err(_) => Err("unsupported received damage amount".to_string()),
    };
    let effect = match take(&mut action, "DB")? {
        "Draw" => {
            expect(&mut action, "Defined", "You")?;
            Effect::Draw(amount(action.remove("NumCards").unwrap_or("1"))?)
        }
        api @ ("GainLife" | "LoseLife") => {
            let opponents = match action.remove("Defined").unwrap_or("You") {
                "You" => false,
                "Player.Opponent" => true,
                _ => return Err("unsupported life change recipients after damage".into()),
            };
            Effect::Life {
                amount: amount(take(&mut action, "LifeAmount")?)?,
                gain: api == "GainLife",
                opponents,
            }
        }
        api @ ("PutCounter" | "PutCounterAll") => {
            let other_creatures = api == "PutCounterAll";
            if other_creatures {
                expect(&mut action, "ValidCards", "Creature.StrictlyOther+YouCtrl")?;
            } else {
                expect(&mut action, "Defined", "Self")?;
            }
            expect(&mut action, "CounterType", "P1P1")?;
            Effect::PlusCounters {
                amount: amount(take(&mut action, "CounterNum")?)?,
                other_creatures,
            }
        }
        "Token" => {
            let count = amount(action.remove("TokenAmount").unwrap_or("1"))?;
            let token = token_effect(&mut action, vars)?;
            if token.opponent {
                return Err("unsupported token owner after damage".into());
            }
            Effect::Tokens(token, count)
        }
        "DealDamage" if let Some(valid) = action.remove("ValidTgts") => {
            action.remove("TgtPrompt");
            action.remove("ValidTgtsDesc");
            let prevent_life_gain = action.contains_key("RememberDamaged");
            if prevent_life_gain {
                expect(&mut action, "RememberDamaged", "True")?;
                let mut effect = lookup(take(&mut action, "SubAbility")?)?;
                expect(&mut effect, "DB", "Effect")?;
                expect(&mut effect, "Duration", "Permanent")?;
                expect(&mut effect, "RememberObjects", "Player.IsRemembered")?;
                let mut restriction = lookup(take(&mut effect, "StaticAbilities")?)?;
                expect(&mut restriction, "Mode", "CantGainLife")?;
                expect(&mut restriction, "ValidPlayer", "Player.IsRemembered")?;
                restriction.remove("Description");
                done(&restriction)?;
                let mut cleanup = lookup(take(&mut effect, "SubAbility")?)?;
                done(&effect)?;
                expect(&mut cleanup, "DB", "Cleanup")?;
                expect(&mut cleanup, "ClearRemembered", "True")?;
                done(&cleanup)?;
            }
            Effect::TargetedDamage {
                amount: amount(take(&mut action, "NumDmg")?)?,
                targets: entry_damage::Targets::parse(valid)?,
                prevent_life_gain,
            }
        }
        "DealDamage" => {
            let all_players = match take(&mut action, "Defined")? {
                "You" => false,
                "Player" => true,
                _ => return Err("unsupported damage recipients after damage".into()),
            };
            Effect::DealDamage {
                amount: amount(take(&mut action, "NumDmg")?)?,
                all_players,
            }
        }
        "Untap" => {
            expect(&mut action, "Defined", "Self")?;
            Effect::Untap
        }
        "ChoosePlayer" => {
            expect(&mut action, "Defined", "You")?;
            expect(&mut action, "Choices", "Opponent")?;
            expect(&mut action, "Random", "True")?;
            let mut damage = lookup(take(&mut action, "SubAbility")?)?;
            for (key, value) in [
                ("DB", "DealDamage"),
                ("Defined", "ChosenPlayer"),
                ("UnlessCost", "Sac<1/Creature.!token/a nontoken creature>"),
                ("UnlessPayer", "ChosenPlayer"),
            ] {
                expect(&mut damage, key, value)?;
            }
            if vars.get(take(&mut damage, "NumDmg")?) != Some(&"Count$CardPower") {
                return Err("expected source power damage to the random opponent".into());
            }
            let mut cleanup = lookup(take(&mut damage, "SubAbility")?)?;
            done(&damage)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearChosenPlayer", "True")?;
            done(&cleanup)?;
            Effect::PowerDamageUnlessSacrifice
        }
        _ => return Err("unsupported effect when dealt damage".into()),
    };
    done(&action)?;
    Ok(Rule {
        combat,
        optional,
        effect,
    })
}
