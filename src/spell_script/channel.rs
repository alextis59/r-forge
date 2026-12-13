use super::{done, expect, fields, take, token_effect};
use crate::game::channel::{Ability, Effect};
use std::collections::HashMap;

/// Compile the legendary-land cycle. Each card can also be played as its printed mana land.
pub(crate) fn compile<'a>(
    raw: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(raw)?;
    expect(&mut f, "PrecostDesc", "Channel —")?;
    expect(&mut f, "ActivationZone", "Hand")?;
    let cost: crate::mana::ManaCost = take(&mut f, "Cost")?
        .strip_suffix(" Discard<1/CARDNAME>")
        .ok_or("unsupported channel cost")?
        .parse()?;
    let reduction = take(&mut f, "ReduceCost")?;
    if cost.x_symbols != 0
        || vars.get(reduction).copied().unwrap_or(reduction)
            != "Count$Valid Creature.Legendary+YouCtrl"
    {
        return Err("unsupported channel reduction".into());
    }
    f.remove("TgtPrompt");
    f.remove("StackDescription");
    let effect = match take(&mut f, "AB")? {
        "Destroy" => {
            expect(
                &mut f,
                "ValidTgts",
                "Artifact.OppCtrl,Enchantment.OppCtrl,Land.nonBasic+OppCtrl",
            )?;
            let mut sub = fields(
                vars.get(take(&mut f, "SubAbility")?)
                    .ok_or("missing channel search")?,
            )?;
            for (k, v) in [
                ("DB", "ChangeZone"),
                ("Optional", "True"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land.hasABasicLandType"),
                ("ChangeNum", "1"),
                ("DefinedPlayer", "TargetedController"),
                ("ShuffleNonMandatory", "True"),
            ] {
                expect(&mut sub, k, v)?;
            }
            done(&sub)?;
            Effect::DestroyAndSearch
        }
        "ChangeZone" => {
            expect(
                &mut f,
                "ValidTgts",
                "Artifact,Creature,Enchantment,Planeswalker",
            )?;
            expect(&mut f, "Origin", "Battlefield")?;
            expect(&mut f, "Destination", "Hand")?;
            Effect::Bounce
        }
        "DealDamage" => {
            expect(&mut f, "ValidTgts", "Creature.attacking,Creature.blocking")?;
            Effect::CombatDamage(
                take(&mut f, "NumDmg")?
                    .parse()
                    .map_err(|_| "unsupported channel damage")?,
            )
        }
        "Mill" => {
            expect(&mut f, "Defined", "You")?;
            let n = take(&mut f, "NumCards")?
                .parse()
                .map_err(|_| "unsupported channel mill count")?;
            let mut sub = fields(
                vars.get(take(&mut f, "SubAbility")?)
                    .ok_or("missing channel return")?,
            )?;
            for (k, v) in [
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Hand"),
                ("ChangeType", "Creature.YouOwn,Planeswalker.YouOwn"),
                ("ChangeNum", "1"),
                ("Mandatory", "True"),
                ("Hidden", "True"),
            ] {
                expect(&mut sub, k, v)?;
            }
            sub.remove("StackDescription");
            done(&sub)?;
            Effect::MillAndReturn(n)
        }
        "Token" => {
            expect(&mut f, "PumpKeywords", "Haste")?;
            expect(&mut f, "PumpDuration", "EOT")?;
            Effect::HastyTokens(token_effect(&mut f, vars)?)
        }
        _ => return Err("unsupported channel effect".into()),
    };
    done(&f)?;
    Ok(Ability { cost, effect })
}
