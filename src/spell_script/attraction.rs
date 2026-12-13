use super::{done, expect, fields, take};
use crate::game::attraction::{Attraction, VisitAction, variant_index};
use std::collections::HashMap;

pub(super) fn open(fields: &mut HashMap<&str, &str>) -> Result<u16, String> {
    if let Some(player) = fields.remove("Defined")
        && player != "You"
    {
        return Err("unsupported player opening an Attraction".into());
    }
    amount(fields.remove("Amount").unwrap_or("1"))
}

pub(crate) fn opens_on_death<'a>(
    trigger: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<u16, String> {
    let mut trigger = fields(trigger)?;
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("ValidCard", "Card.Self"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let action = vars
        .get(take(&mut trigger, "Execute")?)
        .ok_or("missing Attraction opening effect")?;
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "OpenAttraction")?;
    let amount = open(&mut action)?;
    done(&action)?;
    Ok(amount)
}

fn amount(raw: &str) -> Result<u16, String> {
    raw.parse()
        .map_err(|_| format!("invalid Attraction amount {raw}"))
}

fn lights(raw: &str) -> Result<u8, String> {
    let mut lights = 0;
    for light in raw.split_whitespace() {
        let n = light
            .parse::<u8>()
            .map_err(|_| "invalid Attraction light")?;
        if !(2..=6).contains(&n) || lights & (1 << n) != 0 {
            return Err("invalid Attraction lights".into());
        }
        lights |= 1 << n;
    }
    if lights & (1 << 6) == 0 {
        return Err("Attraction light 6 must be lit".into());
    }
    Ok(lights)
}

pub(crate) fn variant(raw: &str) -> Result<(usize, u8), String> {
    let (variant, numbers) = raw
        .split_once(":Lights:")
        .ok_or("invalid Attraction variant")?;
    Ok((
        variant_index(variant).ok_or("invalid Attraction variant name")?,
        lights(numbers)?,
    ))
}

pub(crate) fn compile<'a>(
    key: &'a str,
    vars: &HashMap<&str, &'a str>,
    base: Option<&str>,
    variants: [u8; 6],
) -> Result<(Attraction<'a>, u8), String> {
    let base = base
        .map(lights)
        .transpose()?
        .or_else(|| variants.into_iter().find(|&lights| lights != 0))
        .ok_or("missing Attraction lights")?;
    let f = fields(vars.get(key).ok_or("missing Visit effect")?)?;
    let action = if f.get("DB") == Some(&"PutSticker") {
        VisitAction::Sticker(super::stickers::placement(f)?)
    } else {
        VisitAction::Effects(super::phase_trigger::compile_visit(key, vars)?)
    };
    Ok((Attraction { action, variants }, base))
}
