//! Validate the conditional graveyard, hand and library search printed after collecting evidence.
use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(super) fn extraction<'a>(
    mut key: Option<&'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    let mut read = |last: bool| -> Result<_, String> {
        let line = vars
            .get(key.ok_or("missing evidence follow-up")?)
            .ok_or("missing evidence SVar")?;
        let mut f = fields(line)?;
        key = f.remove("SubAbility");
        if last != key.is_none() {
            return Err("invalid evidence ability chain".into());
        }
        f.remove("StackDescription");
        Ok(f)
    };
    let mut first = read(false)?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Mandatory", "True"),
        ("ChangeType", "Card.OppCtrl"),
        ("Hidden", "True"),
        ("Origin", "Graveyard"),
        ("Destination", "Exile"),
        ("RememberChanged", "True"),
        ("ConditionDefined", "Collected"),
        ("ConditionPresent", "Card"),
    ] {
        expect(&mut first, field, value)?;
    }
    done(&first)?;
    for (zone, amount) in [
        ("Graveyard", "CardsInGraveyard"),
        ("Hand", "CardsInHand"),
        ("Library", "CardsInLibrary"),
    ] {
        let mut f = read(false)?;
        for (field, value) in [
            ("DB", "ChangeZone"),
            ("ChangeType", "Remembered.sameName"),
            ("Origin", zone),
            ("DefinedPlayer", "RememberedController"),
            ("Chooser", "You"),
            ("ConditionDefined", "Collected"),
            ("ConditionPresent", "Card"),
            ("Destination", "Exile"),
        ] {
            expect(&mut f, field, value)?;
        }
        match zone {
            "Graveyard" => expect(&mut f, "Hidden", "True")?,
            "Hand" => expect(&mut f, "Imprint", "True")?,
            _ => expect(&mut f, "Shuffle", "True")?,
        }
        if vars
            .get(take(&mut f, "ChangeNum")?)
            .and_then(|v| v.strip_prefix("PlayerCountDefinedRememberedOwner$"))
            != Some(amount)
        {
            return Err("unsupported number of matching cards".into());
        }
        done(&f)?;
    }
    let mut draw = read(false)?;
    for (field, value) in [
        ("DB", "Draw"),
        ("Defined", "RememberedController"),
        ("ConditionDefined", "Collected"),
        ("ConditionPresent", "Card"),
    ] {
        expect(&mut draw, field, value)?;
    }
    if vars.get(take(&mut draw, "NumCards")?).copied() != Some("Imprinted$Amount") {
        return Err("unsupported evidence draw count".into());
    }
    done(&draw)?;
    let mut cleanup = read(true)?;
    for (field, value) in [
        ("DB", "Cleanup"),
        ("ClearRemembered", "True"),
        ("ClearImprinted", "True"),
    ] {
        expect(&mut cleanup, field, value)?;
    }
    done(&cleanup)
}
