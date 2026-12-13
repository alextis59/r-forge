use super::{done, expect, fields, take};
use std::collections::HashMap;
pub(crate) fn no_untap(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Event", "Untap"),
        ("ValidCard", "Card.Self"),
        ("ValidStepTurnToController", "You"),
        ("Layer", "CantHappen"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    done(&f)
}
pub(crate) fn skip(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Event", "BeginTurn"),
        ("ActiveZones", "Battlefield"),
        ("ValidPlayer", "You"),
        ("IsPresent", "Card.Self+tapped"),
        ("Optional", "True"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    let mut untap = fields(
        vars.get(take(&mut f, "ReplaceWith")?)
            .ok_or("missing turn replacement")?,
    )?;
    done(&f)?;
    expect(&mut untap, "DB", "Untap")?;
    expect(&mut untap, "Defined", "Self")?;
    untap.remove("AILogic");
    done(&untap)
}
pub(crate) fn extra(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [("AB", "AddTurn"), ("Cost", "T"), ("NumTurns", "1")] {
        expect(&mut f, k, v)?;
    }
    done(&f)
}
pub(crate) fn untap(line: &str) -> Result<(crate::mana::ManaCost, bool), String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "Untap")?;
    let other = match take(&mut f, "ValidTgts")? {
        "Artifact" => false,
        "Artifact.Other" => true,
        _ => return Err("unsupported untap target".into()),
    };
    let cost = take(&mut f, "Cost")?;
    let mana = if cost == "T" {
        crate::mana::ManaCost::ZERO
    } else {
        cost.strip_suffix(" T")
            .ok_or("unsupported untap cost")?
            .parse()?
    };
    if mana.x_symbols > 0 {
        return Err("variable untap cost".into());
    }
    f.remove("TgtPrompt");
    done(&f)?;
    Ok((mana, other))
}
pub(crate) fn unblockable(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::mana::ManaCost, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "Effect"),
        ("ValidTgts", "Creature"),
        ("RememberObjects", "Targeted"),
        ("ExileOnMoved", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mana: crate::mana::ManaCost = take(&mut f, "Cost")?
        .strip_suffix(" T")
        .ok_or("unsupported evasion cost")?
        .parse()?;
    if mana.x_symbols > 0 {
        return Err("variable evasion cost".into());
    }
    let mut static_rule = fields(
        vars.get(take(&mut f, "StaticAbilities")?)
            .ok_or("missing blocking restriction")?,
    )?;
    f.remove("StackDescription");
    f.remove("AILogic");
    done(&f)?;
    expect(&mut static_rule, "Mode", "CantBlockBy")?;
    expect(&mut static_rule, "ValidAttacker", "Card.IsRemembered")?;
    static_rule.remove("Description");
    done(&static_rule)?;
    Ok(mana)
}

pub(crate) fn prevent_attacker_damage(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::vault::AttackerTarget, String> {
    use crate::game::vault::AttackerTarget;
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "Untap"),
        ("Cost", "T"),
        ("AILogic", "PreventCombatDamage"),
    ] {
        expect(&mut f, k, v)?;
    }
    let target = match take(&mut f, "ValidTgts")? {
        "Creature.attacking" => AttackerTarget::Any,
        "Creature.attacking+withShadow" => AttackerTarget::WithShadow,
        _ => return Err("unsupported attacking creature restriction".into()),
    };
    f.remove("TgtPrompt");
    let effect = take(&mut f, "SubAbility")?;
    done(&f)?;
    let mut effect = fields(vars.get(effect).ok_or("missing combat prevention effect")?)?;
    for (k, v) in [
        ("DB", "Effect"),
        ("RememberObjects", "Targeted"),
        ("ExileOnMoved", "Battlefield"),
    ] {
        expect(&mut effect, k, v)?;
    }
    let mut directions = Vec::new();
    for key in take(&mut effect, "ReplacementEffects")?.split(',') {
        let mut rule = fields(vars.get(key).ok_or("missing damage replacement")?)?;
        for (k, v) in [
            ("Event", "DamageDone"),
            ("Prevent", "True"),
            ("IsCombat", "True"),
        ] {
            expect(&mut rule, k, v)?;
        }
        if rule.contains_key("Secondary") {
            expect(&mut rule, "Secondary", "True")?;
        }
        let outgoing = rule.contains_key("ValidSource");
        expect(
            &mut rule,
            if outgoing {
                "ValidSource"
            } else {
                "ValidTarget"
            },
            "Card.IsRemembered",
        )?;
        rule.remove("Description");
        done(&rule)?;
        directions.push(outgoing);
    }
    done(&effect)?;
    directions.sort_unstable();
    if directions != [false, true] {
        return Err("expected both directions of combat damage prevention".into());
    }
    Ok(target)
}
