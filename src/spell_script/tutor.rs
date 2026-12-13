use super::{done, expect, fields, take};
use std::collections::HashMap;

pub(super) fn intuition(
    mut f: HashMap<&str, &str>,
    next: Option<&str>,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    for (k, v) in [
        ("Origin", "Library"),
        ("Destination", "Library"),
        ("ChangeType", "Card"),
        ("ChangeNum", "3"),
        ("Mandatory", "True"),
        ("RememberChanged", "True"),
        ("Reveal", "True"),
        ("Shuffle", "False"),
        ("AILogic", "Intuition"),
    ] {
        expect(&mut f, k, v)?;
    }
    done(&f)?;
    let linked = |key: &str| fields(vars.get(key).ok_or("missing Intuition subability")?);
    let mut choose = linked(next.ok_or("missing opponent choice")?)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("ValidTgts", "Opponent"),
        ("DefinedPlayer", "You"),
        ("Chooser", "Targeted"),
        ("ChangeType", "Card.IsRemembered"),
        ("Hidden", "True"),
        ("Origin", "Library"),
        ("Destination", "Hand"),
        ("ChangeNum", "1"),
        ("Mandatory", "True"),
        ("Shuffle", "False"),
        ("NoLooking", "True"),
    ] {
        expect(&mut choose, k, v)?;
    }
    choose.remove("SelectPrompt");
    choose.remove("StackDescription");
    let mut yard = linked(take(&mut choose, "SubAbility")?)?;
    done(&choose)?;
    for (k, v) in [
        ("DB", "ChangeZoneAll"),
        ("Origin", "Library"),
        ("Destination", "Graveyard"),
        ("ChangeType", "Card.IsRemembered"),
        ("Shuffle", "True"),
    ] {
        expect(&mut yard, k, v)?;
    }
    yard.remove("StackDescription");
    let mut cleanup = linked(take(&mut yard, "SubAbility")?)?;
    done(&yard)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)
}

pub(super) fn beseech<'a>(
    mut root: HashMap<&'a str, &'a str>,
    next: Option<&'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    let linked = |key: Option<&str>| {
        fields(
            vars.get(key.ok_or("missing Beseech subability")?)
                .ok_or("missing Beseech clause")?,
        )
    };
    for (k, v) in [
        ("ChangeNum", "1"),
        ("ChangeType", "Card"),
        ("Mandatory", "True"),
        ("Origin", "Library"),
        ("Destination", "Exile"),
        ("ExileFaceDown", "True"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut root, k, v)?;
    }
    done(&root)?;
    let mut play = linked(next)?;
    for (k, v) in [
        ("DB", "Play"),
        ("Defined", "Remembered"),
        ("ValidSA", "Spell.cmcLE4"),
        ("Condition", "Bargain"),
        ("ImprintPlayed", "True"),
        ("Controller", "You"),
        ("WithoutManaCost", "True"),
        ("Optional", "True"),
        ("Amount", "All"),
    ] {
        expect(&mut play, k, v)?;
    }
    let mut hand = linked(play.remove("SubAbility"))?;
    done(&play)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Origin", "Exile"),
        ("Destination", "Hand"),
        ("Defined", "Remembered"),
        ("Hidden", "True"),
        ("ConditionDefined", "Imprinted"),
        ("ConditionPresent", "Card"),
        ("ConditionCompare", "EQ0"),
    ] {
        expect(&mut hand, k, v)?;
    }
    let mut cleanup = linked(hand.remove("SubAbility"))?;
    done(&hand)?;
    for (k, v) in [
        ("DB", "Cleanup"),
        ("ClearRemembered", "True"),
        ("ClearImprinted", "True"),
    ] {
        expect(&mut cleanup, k, v)?;
    }
    done(&cleanup)
}

pub(super) fn return_permanents_and_draw<'a>(
    mut root: HashMap<&'a str, &'a str>,
    next: Option<&'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    for (k, v) in [
        ("ValidTgts", "Permanent.nonLand+!token+YouCtrl"),
        ("TargetMin", "0"),
        ("Origin", "Battlefield"),
        ("Destination", "Hand"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut root, k, v)?;
    }
    if vars.get(take(&mut root, "TargetMax")?)
        != Some(&"Count$Valid Permanent.nonLand+!token+YouCtrl")
    {
        return Err("unsupported permanent return limit".into());
    }
    root.remove("TgtPrompt");
    done(&root)?;
    let mut draw = fields(
        vars.get(next.ok_or("missing return followup")?)
            .ok_or("missing draw action")?,
    )?;
    expect(&mut draw, "DB", "Draw")?;
    if vars.get(take(&mut draw, "NumCards")?) != Some(&"Remembered$Valid Card.YouOwn") {
        return Err("unsupported returned card count".into());
    }
    let mut cleanup = fields(
        vars.get(take(&mut draw, "SubAbility")?)
            .ok_or("missing cleanup")?,
    )?;
    done(&draw)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)
}

pub(crate) fn slowtrip(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("AB", "PeekAndReveal"),
        ("Cost", "T Sac<1/CARDNAME>"),
        ("ValidTgts", "Player"),
        ("NoReveal", "True"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut delayed = fields(
        vars.get(take(&mut f, "SubAbility")?)
            .ok_or("missing delayed draw")?,
    )?;
    done(&f)?;
    for (k, v) in [
        ("DB", "DelayedTrigger"),
        ("NextTurn", "True"),
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "Player"),
    ] {
        expect(&mut delayed, k, v)?;
    }
    let mut draw = fields(
        vars.get(take(&mut delayed, "Execute")?)
            .ok_or("missing next upkeep effect")?,
    )?;
    delayed.remove("StackDescription");
    done(&delayed)?;
    expect(&mut draw, "DB", "Draw")?;
    expect(&mut draw, "Defined", "You")?;
    done(&draw)
}
