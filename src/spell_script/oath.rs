use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(crate) fn oath(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut choose = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing upkeep choice")?,
    )?;
    done(&f)?;
    for (k, v) in [
        ("DB", "Pump"),
        ("TargetingPlayer", "TriggeredPlayer"),
        (
            "ValidTgts",
            "Player.OpponentOf TriggeredPlayer+withMoreCreaturesThanTriggeredPlayer",
        ),
        ("IsCurse", "True"),
    ] {
        expect(&mut choose, k, v)?;
    }
    choose.remove("TgtPrompt");
    let mut dig = fields(
        vars.get(take(&mut choose, "SubAbility")?)
            .ok_or("missing upkeep dig")?,
    )?;
    done(&choose)?;
    for (k, v) in [
        ("DB", "DigUntil"),
        ("Defined", "TriggeredPlayer"),
        ("Valid", "Creature"),
        ("FoundDestination", "Battlefield"),
        ("RevealedDestination", "Graveyard"),
        ("Optional", "True"),
    ] {
        expect(&mut dig, k, v)?;
    }
    dig.remove("ValidDescription");
    dig.remove("AILogic");
    done(&dig)
}

pub(super) fn reveal_types(
    mut f: HashMap<&str, &str>,
    vars: &HashMap<&str, &str>,
) -> Result<u16, String> {
    let n = take(&mut f, "PeekAmount")?
        .parse()
        .map_err(|_| "unsupported reveal count")?;
    expect(&mut f, "ImprintRevealed", "True")?;
    let clause = |s: &str| fields(vars.get(s).ok_or("missing type-selection clause")?);
    let mut repeat = clause(take(&mut f, "SubAbility")?)?;
    done(&f)?;
    expect(&mut repeat, "DB", "RepeatEach")?;
    expect(
        &mut repeat,
        "RepeatTypesFrom",
        "ValidLibrary Card.IsImprinted",
    )?;
    let mut choose = clause(take(&mut repeat, "RepeatSubAbility")?)?;
    let mut move_cards = clause(take(&mut repeat, "SubAbility")?)?;
    done(&repeat)?;
    for (k, v) in [
        ("DB", "ChooseCard"),
        ("Choices", "Card.ChosenType+YouOwn+IsImprinted"),
        ("ChoiceZone", "Library"),
        ("RememberChosen", "True"),
    ] {
        expect(&mut choose, k, v)?;
    }
    done(&choose)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Origin", "Library"),
        ("Destination", "Hand"),
        ("Defined", "Remembered"),
    ] {
        expect(&mut move_cards, k, v)?;
    }
    let mut rest = clause(take(&mut move_cards, "SubAbility")?)?;
    done(&move_cards)?;
    for (k, v) in [
        ("DB", "ChangeZoneAll"),
        ("Origin", "Library"),
        ("Destination", "Library"),
        ("LibraryPosition", "-1"),
        ("RandomOrder", "True"),
        ("ChangeType", "Card.IsImprinted+!IsRemembered"),
    ] {
        expect(&mut rest, k, v)?;
    }
    let mut cleanup = clause(take(&mut rest, "SubAbility")?)?;
    done(&rest)?;
    for (k, v) in [
        ("DB", "Cleanup"),
        ("ClearRemembered", "True"),
        ("ClearImprinted", "True"),
    ] {
        expect(&mut cleanup, k, v)?;
    }
    done(&cleanup)?;
    Ok(n)
}
