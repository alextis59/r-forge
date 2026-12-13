use super::{done, expect, fields, land_search_filter, take};
use crate::{
    game::{
        BasicLandType, LandSearchFilter,
        land_entry_sacrifice::{LandEntryCost, LandEntrySacrifice, Replacement},
        validity::battlefield_filter_supported,
    },
    mana::ManaCost,
};
use std::collections::HashMap;

pub(crate) fn replacement<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Replacement<'a>, String> {
    let mut rule = fields(script)?;
    expect(&mut rule, "Event", "Moved")?;
    expect(&mut rule, "Destination", "Battlefield")?;
    expect(&mut rule, "ValidCard", "Card.Self")?;
    let mut sacrifice = linked(&mut rule, "ReplaceWith", vars)?;
    rule.remove("Description");
    done(&rule)?;

    let action = take(&mut sacrifice, "DB")?;
    if action == "SacrificeAll" {
        let valid = take(&mut sacrifice, "ValidCards")?;
        if !valid.starts_with("Permanent.YouCtrl+named") || !battlefield_filter_supported(valid) {
            return Err("unsupported entry sacrifice-all filter".into());
        }
        let mut enter = linked(&mut sacrifice, "SubAbility", vars)?;
        done(&sacrifice)?;
        moved_card(&mut enter, "Battlefield")?;
        done(&enter)?;
        return Ok(Replacement::AllNamed(valid));
    }
    if action != "Sacrifice" {
        return Err("unsupported land entry replacement action".into());
    }
    let valid = take(&mut sacrifice, "SacValid")?;
    if !battlefield_filter_supported(valid) {
        return Err("unsupported entry sacrifice filter".into());
    }
    expect(&mut sacrifice, "Defined", "You")?;
    expect(&mut sacrifice, "RememberSacrificed", "True")?;
    let amount = sacrifice
        .remove("Amount")
        .unwrap_or("1")
        .parse::<u16>()
        .map_err(|_| "invalid replacement sacrifice amount")?;
    match (amount, sacrifice.remove("StrictAmount")) {
        (1, None | Some("True")) | (2.., Some("True")) => {}
        _ => return Err("unsupported replacement sacrifice amount".into()),
    }
    let (failure, success) = if amount == 1 {
        ("EQ0".into(), "EQ1".into())
    } else {
        (format!("LT{amount}"), format!("GE{amount}"))
    };
    let mut action = sacrifice;
    for (destination, comparison) in [("Graveyard", failure), ("Battlefield", success)] {
        let next = linked(&mut action, "SubAbility", vars)?;
        done(&action)?;
        action = next;
        moved_card(&mut action, destination)?;
        expect(&mut action, "ConditionSVarCompare", &comparison)?;
        if vars.get(take(&mut action, "ConditionCheckSVar")?) != Some(&"Remembered$Amount") {
            return Err("unsupported replacement sacrifice count".into());
        }
    }
    let mut cleanup = linked(&mut action, "SubAbility", vars)?;
    done(&action)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(Replacement::Pay { valid, amount })
}

fn moved_card(action: &mut HashMap<&str, &str>, destination: &str) -> Result<(), String> {
    expect(action, "DB", "ChangeZone")?;
    expect(action, "Origin", "All")?;
    expect(action, "Destination", destination)?;
    expect(action, "Defined", "ReplacedCard")
}

pub(super) fn compile<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<LandEntrySacrifice, String> {
    if let Some(cost) = f.remove("UnlessCost") {
        expect(f, "UnlessPayer", "You")?;
        return Ok(LandEntrySacrifice::Unless(payment(cost)?));
    }
    if let Some(valid) = f.remove("SacValid") {
        if valid != "Land" {
            return Err("unsupported land entry sacrifice filter".into());
        }
        expect(f, "Defined", "You")?;
        expect(f, "AILogic", "ExceptSelf")?;
        let amount = take(f, "Amount")?
            .parse()
            .map_err(|_| "invalid land sacrifice count")?;
        let ai_minimum_basics = match vars.get("NeedsToPlayVar") {
            None => 0,
            Some(condition) => {
                let (key, minimum) = condition
                    .split_once(" GT")
                    .ok_or("unsupported land play condition")?;
                if vars.get(key) != Some(&"Count$Valid Land.Basic+YouCtrl") {
                    return Err("unsupported land play count".into());
                }
                usize::from(
                    minimum
                        .parse::<u16>()
                        .map_err(|_| "invalid land play count")?,
                ) + 1
            }
        };
        return Ok(LandEntrySacrifice::SacrificeLands {
            amount,
            ai_minimum_basics,
        });
    }
    if let Some(defined) = f.remove("Defined")
        && defined != "Self"
    {
        return Err("unsupported land to sacrifice".into());
    }
    expect(f, "RememberSacrificed", "True")?;
    let mut reflexive = linked(f, "SubAbility", vars)?;
    for (key, value) in [
        ("DB", "ImmediateTrigger"),
        ("ConditionDefined", "Remembered"),
        ("ConditionPresent", "Card"),
    ] {
        expect(&mut reflexive, key, value)?;
    }
    let mut search = linked(&mut reflexive, "Execute", vars)?;
    let mut cleanup = linked(&mut reflexive, "SubAbility", vars)?;
    done(&reflexive)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Library"),
        ("Destination", "Battlefield"),
        ("Tapped", "True"),
    ] {
        expect(&mut search, key, value)?;
    }
    let filter = land_search_filter(take(&mut search, "ChangeType")?)
        .filter(|f| matches!(f, LandSearchFilter::One { .. }))
        .ok_or("unsupported reflexive land search filter")?;
    search.remove("ChangeTypeDesc");
    let mut life = linked(&mut search, "SubAbility", vars)?;
    done(&search)?;
    expect(&mut life, "DB", "GainLife")?;
    expect(&mut life, "Defined", "You")?;
    let gain_life = take(&mut life, "LifeAmount")?
        .parse()
        .map_err(|_| "invalid life after land search")?;
    done(&life)?;
    Ok(LandEntrySacrifice::FetchAfterSacrificing { filter, gain_life })
}

fn linked<'a>(
    f: &mut HashMap<&str, &'a str>,
    key: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<HashMap<&'a str, &'a str>, String> {
    fields(
        vars.get(take(f, key)?)
            .ok_or("missing linked land sacrifice effect")?,
    )
}

fn payment(raw: &str) -> Result<LandEntryCost, String> {
    if let Some(filter) = raw
        .strip_prefix("Return<1/")
        .and_then(|s| s.strip_suffix('>'))
    {
        let filter = filter.split('/').next().unwrap();
        return if filter == "Land.nonLair" {
            Ok(LandEntryCost::ReturnNonLair)
        } else {
            filter
                .strip_suffix(".untapped")
                .and_then(BasicLandType::parse)
                .map(LandEntryCost::ReturnUntappedLand)
                .ok_or_else(|| "unsupported land entry return".into())
        };
    }
    if let Some(filter) = raw
        .strip_prefix("tapXType<1/")
        .and_then(|s| s.strip_suffix('>'))
    {
        let artifact_or_land = match filter.split('/').next().unwrap() {
            "Permanent" => false,
            "Artifact;Land" | "Land;Artifact" => true,
            _ => return Err("unsupported land entry tap cost".into()),
        };
        return Ok(LandEntryCost::UntappedPermanent { artifact_or_land });
    }
    let cost: ManaCost = raw.parse()?;
    if cost.x_symbols > 0 {
        return Err("unsupported variable land entry payment".into());
    }
    Ok(LandEntryCost::Mana(cost))
}
