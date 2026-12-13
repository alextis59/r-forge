use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(crate) fn engineer(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "ChangeZone"),
        ("Cost", "R T Sac<1/Artifact>"),
        ("ValidTgts", "Artifact.cmcLE3+YouCtrl"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("TgtPrompt");
    done(&f)
}

pub(crate) fn welder(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "Pump"),
        ("Cost", "T"),
        ("ValidTgts", "Artifact"),
        ("RememberObjects", "ThisTargetedCard"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("TgtPrompt");
    f.remove("StackDescription");
    let clause = |key: &str| fields(vars.get(key).ok_or("missing artifact exchange clause")?);
    let mut yard = clause(take(&mut f, "SubAbility")?)?;
    done(&f)?;
    for (k, v) in [
        ("DB", "Pump"),
        ("ValidTgts", "Artifact"),
        ("TargetsWithDefinedController", "ParentTargetedController"),
        ("TgtZone", "Graveyard"),
        ("PumpZone", "Graveyard"),
        ("ImprintCards", "ThisTargetedCard"),
    ] {
        expect(&mut yard, k, v)?;
    }
    yard.remove("TgtPrompt");
    yard.remove("StackDescription");
    let mut branch = clause(take(&mut yard, "SubAbility")?)?;
    done(&yard)?;
    expect(&mut branch, "DB", "Branch")?;
    expect(&mut branch, "BranchConditionSVarCompare", "GE2")?;
    let check = vars
        .get(take(&mut branch, "BranchConditionSVar")?)
        .ok_or("missing exchange target condition")?;
    let (left, right) = check
        .strip_prefix("SVar$")
        .and_then(|s| s.split_once("/Plus."))
        .ok_or("unsupported exchange target count")?;
    if vars.get(left) != Some(&"Remembered$Valid Artifact.sharesControllerWith Imprinted")
        || vars.get(right) != Some(&"Imprinted$Valid Artifact.sharesControllerWith Remembered")
    {
        return Err("unsupported exchange target condition".into());
    }
    let mut sacrifice = clause(take(&mut branch, "TrueSubAbility")?)?;
    let cleanup = take(&mut branch, "FalseSubAbility")?;
    done(&branch)?;
    expect(&mut sacrifice, "DB", "SacrificeAll")?;
    expect(&mut sacrifice, "ValidCards", "Card.IsRemembered")?;
    let mut ret = clause(take(&mut sacrifice, "SubAbility")?)?;
    done(&sacrifice)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Defined", "Imprinted"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
        ("SubAbility", cleanup),
    ] {
        expect(&mut ret, k, v)?;
    }
    done(&ret)?;
    let mut clear = clause(cleanup)?;
    for (k, v) in [
        ("DB", "Cleanup"),
        ("ClearRemembered", "True"),
        ("ClearImprinted", "True"),
    ] {
        expect(&mut clear, k, v)?;
    }
    done(&clear)
}
