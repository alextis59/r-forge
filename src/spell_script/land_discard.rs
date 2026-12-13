use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(crate) fn entry(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Event", "Moved"),
        ("Destination", "Battlefield"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut action = fields(
        vars.get(take(&mut f, "ReplaceWith")?)
            .ok_or("missing discard replacement")?,
    )?;
    f.remove("Description");
    done(&f)?;
    for (k, v) in [
        ("DB", "Discard"),
        ("DiscardValid", "Land"),
        ("Mode", "TgtChoose"),
        ("RememberDiscarded", "True"),
        ("Optional", "True"),
    ] {
        expect(&mut action, k, v)?;
    }
    action.remove("AILogic");
    for (where_to, count) in [("Graveyard", "EQ0"), ("Battlefield", "EQ1")] {
        let next = take(&mut action, "SubAbility")?;
        done(&action)?;
        action = fields(vars.get(next).ok_or("missing conditional entry action")?)?;
        for (k, v) in [
            ("DB", "ChangeZone"),
            ("Origin", "All"),
            ("Destination", where_to),
            ("Defined", "ReplacedCard"),
            ("ConditionSVarCompare", count),
        ] {
            expect(&mut action, k, v)?;
        }
        if vars.get(take(&mut action, "ConditionCheckSVar")?) != Some(&"Remembered$Amount") {
            return Err("unsupported entry discard count".into());
        }
    }
    let next = take(&mut action, "SubAbility")?;
    done(&action)?;
    let mut clear = fields(vars.get(next).ok_or("missing cleanup action")?)?;
    expect(&mut clear, "DB", "Cleanup")?;
    expect(&mut clear, "ClearRemembered", "True")?;
    done(&clear)
}
