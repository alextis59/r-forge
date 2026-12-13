use crate::game::land_exchange::{Rule, Sacrifices, SearchCount};

use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(super) fn compile<'a>(
    mut sacrifice: HashMap<&'a str, &'a str>,
    search: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Rule, String> {
    expect(&mut sacrifice, "Defined", "You")?;
    expect(&mut sacrifice, "SacValid", "Land")?;
    let amount = sacrifice.remove("Amount").unwrap_or("1");
    let sacrifices = if vars.get(amount) == Some(&"Count$Valid Land.YouCtrl") {
        expect(&mut sacrifice, "Optional", "True")?;
        expect(&mut sacrifice, "RememberSacrificed", "True")?;
        Sacrifices::Any
    } else {
        Sacrifices::Fixed(amount.parse().map_err(|_| "invalid land sacrifice count")?)
    };
    done(&sacrifice)?;

    let mut search = fields(search)?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Library"),
        ("Destination", "Battlefield"),
        ("Tapped", "True"),
    ] {
        expect(&mut search, field, value)?;
    }
    let basic_only = match take(&mut search, "ChangeType")? {
        "Land.Basic" => true,
        "Land" => false,
        _ => return Err("unsupported land search filter".into()),
    };
    let count = take(&mut search, "ChangeNum")?;
    let count = match vars.get(count) {
        Some(&"Remembered$Amount") if sacrifices == Sacrifices::Any => {
            let mut cleanup = fields(
                vars.get(take(&mut search, "SubAbility")?)
                    .ok_or("missing land sacrifice cleanup")?,
            )?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&cleanup)?;
            SearchCount::Sacrificed
        }
        Some(compare)
            if let Some(check) = compare
                .strip_prefix("Count$Compare ")
                .and_then(|expr| expr.strip_suffix(" GE1.3.2"))
                && vars.get(check) == Some(&"Count$Valid Creature.YouCtrl+powerGE4") =>
        {
            SearchCount::PowerFour
        }
        _ => SearchCount::Fixed(count.parse().map_err(|_| "invalid land search count")?),
    };
    search.remove("ChangeTypeDesc");
    search.remove("StackDescription");
    done(&search)?;
    Ok(Rule {
        sacrifices,
        basic_only,
        count,
    })
}
