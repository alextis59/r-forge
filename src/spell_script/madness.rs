use super::{done, expect, fields, take};
use crate::game::madness::DiscardPump;
use std::collections::HashMap;

pub(crate) fn graveyard_pump(line: &str) -> Result<crate::game::atog::GraveyardPump, String> {
    use crate::game::atog::{Bonus, GraveyardCost, GraveyardPump};
    let mut f = fields(line)?;
    expect(&mut f, "AB", "Pump")?;
    if f.contains_key("Defined") {
        expect(&mut f, "Defined", "Self")?;
    }
    f.remove("CostDesc");
    let cost = take(&mut f, "Cost")?
        .strip_prefix("ExileFromGrave<")
        .and_then(|s| s.strip_suffix('>'))
        .and_then(|s| s.split_once('/'))
        .ok_or("expected an exile cost from the controller's graveyard")?;
    let cost = match cost {
        ("1", "Card.TopGraveyardCreature") => GraveyardCost::TopCreature,
        (n, kind) if kind.eq_ignore_ascii_case("Card") => GraveyardCost::Any(
            n.parse()
                .map_err(|_| "expected a positive graveyard cost")?,
        ),
        _ => return Err("unsupported graveyard pump cost".into()),
    };
    let bonus = if f.get("KW") == Some(&"Flying") {
        f.remove("KW");
        Bonus::Flying
    } else {
        Bonus::Stats {
            power: take(&mut f, "NumAtt")?
                .parse()
                .map_err(|_| "expected a fixed power adjustment")?,
            toughness: take(&mut f, "NumDef")?
                .parse()
                .map_err(|_| "expected a fixed toughness adjustment")?,
        }
    };
    done(&f)?;
    Ok(GraveyardPump { cost, bonus })
}

pub(crate) fn discard_pump(line: &str, vars: &HashMap<&str, &str>) -> Result<DiscardPump, String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "Pump")?;
    expect(&mut f, "Cost", "Discard<1/Card>")?;
    expect(&mut f, "Defined", "Self")?;
    if f.get("AILogic") == Some(&"SwitchPT") {
        f.remove("AILogic");
        expect(
            &mut f,
            "KW",
            "HIDDEN CARDNAME's power and toughness are switched",
        )?;
        done(&f)?;
        return Ok(DiscardPump::Switch);
    }
    let power = take(&mut f, "NumAtt")?
        .parse()
        .map_err(|_| "unsupported discard pump power")?;
    let toughness = take(&mut f, "NumDef")?
        .parse()
        .map_err(|_| "unsupported discard pump toughness")?;
    let color_choice = if let Some(sub) = f.remove("SubAbility") {
        let mut choose = fields(vars.get(sub).ok_or("missing color choice")?)?;
        expect(&mut choose, "DB", "ChooseColor")?;
        expect(&mut choose, "Defined", "You")?;
        let mut animate = fields(
            vars.get(take(&mut choose, "SubAbility")?)
                .ok_or("missing color change")?,
        )?;
        done(&choose)?;
        for (k, v) in [
            ("DB", "Animate"),
            ("Defined", "Self"),
            ("Colors", "ChosenColor"),
            ("OverwriteColors", "True"),
        ] {
            expect(&mut animate, k, v)?;
        }
        done(&animate)?;
        true
    } else {
        false
    };
    done(&f)?;
    Ok(DiscardPump::Boost {
        power,
        toughness,
        color_choice,
    })
}
