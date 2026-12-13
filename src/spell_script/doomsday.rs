use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(super) fn compile<'a>(
    mut search: HashMap<&'a str, &'a str>,
    next: Option<&'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    for (key, value) in [
        ("Origin", "Graveyard,Library"),
        ("Destination", "Library"),
        ("ChangeType", "Card"),
        ("ChangeNum", "5"),
        ("Shuffle", "False"),
        ("RememberChanged", "True"),
        ("Mandatory", "True"),
    ] {
        expect(&mut search, key, value)?;
    }
    done(&search)?;
    let sub = |name: Option<&str>| {
        fields(
            vars.get(name.ok_or("missing Doomsday sub-ability")?)
                .ok_or("missing Doomsday effect")?,
        )
    };
    let mut exile = sub(next)?;
    for (key, value) in [
        ("DB", "ChangeZoneAll"),
        ("Defined", "You"),
        ("Origin", "Graveyard,Library"),
        ("Destination", "Exile"),
        ("ChangeType", "Card.!IsRemembered"),
    ] {
        expect(&mut exile, key, value)?;
    }
    let mut order = sub(exile.remove("SubAbility"))?;
    done(&exile)?;
    expect(&mut order, "DB", "RearrangeTopOfLibrary")?;
    expect(&mut order, "Defined", "You")?;
    if vars.get(take(&mut order, "NumCards")?) != Some(&"Count$ValidLibrary Card.YouOwn") {
        return Err("unsupported Doomsday rearrange count".into());
    }
    let mut lose = sub(order.remove("SubAbility"))?;
    done(&order)?;
    expect(&mut lose, "DB", "LoseLife")?;
    if vars.get(take(&mut lose, "LifeAmount")?) != Some(&"Count$YourLifeTotal/HalfUp") {
        return Err("unsupported Doomsday life loss".into());
    }
    let mut cleanup = sub(lose.remove("SubAbility"))?;
    done(&lose)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)
}
