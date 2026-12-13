use super::{done, expect, fields, take};
use crate::game::draw_exile::{Mode, Permission};
use std::collections::HashMap;

pub(super) fn replacement<'a>(
    api: &str,
    action: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Mode, String> {
    match api {
        "ChangeZone" => {
            for (field, value) in [
                ("Defined", "TopOfLibrary"),
                ("Origin", "Library"),
                ("Destination", "Exile"),
                ("ExileFaceDown", "True"),
            ] {
                expect(action, field, value)?;
            }
            Ok(Mode::Contract)
        }
        "Dig" => {
            expect(action, "ChangeNum", "All")?;
            expect(action, "DestinationZone", "Exile")?;
            match take(action, "Defined")? {
                "You" => {
                    let count = take(action, "DigNum")?
                        .parse()
                        .map_err(|_| "invalid draw exile count")?;
                    expect(action, "RememberChanged", "True")?;
                    let mut effect = tail(action, "SubAbility", vars)?;
                    for (field, value) in [
                        ("DB", "Effect"),
                        ("RememberObjects", "RememberedCard"),
                        ("ForgetOnMoved", "Exile"),
                    ] {
                        expect(&mut effect, field, value)?;
                    }
                    let mut play = tail(&mut effect, "StaticAbilities", vars)?;
                    for (field, value) in [
                        ("Mode", "Continuous"),
                        ("MayPlay", "True"),
                        ("Affected", "Card.IsRemembered"),
                        ("AffectedZone", "Exile"),
                    ] {
                        expect(&mut play, field, value)?;
                    }
                    play.remove("Description");
                    done(&play)?;
                    let mut cleanup = tail(&mut effect, "SubAbility", vars)?;
                    expect(&mut cleanup, "DB", "Cleanup")?;
                    expect(&mut cleanup, "ClearRemembered", "True")?;
                    done(&cleanup)?;
                    done(&effect)?;
                    Ok(Mode::PlayUntilCleanup(count))
                }
                "ReplacedPlayer" => {
                    expect(action, "DigNum", "1")?;
                    expect(action, "NoReveal", "True")?;
                    Ok(Mode::Mask)
                }
                _ => Err("unsupported draw exile recipient".into()),
            }
        }
        "ChoosePlayer" => {
            for (field, value) in [
                ("Defined", "ReplacedPlayer"),
                ("Choices", "Player.OpponentOf ReplacedPlayer"),
                ("AILogic", "Curse"),
                ("DontNotify", "True"),
            ] {
                expect(action, field, value)?;
            }
            action.remove("ChoiceTitle");
            let mut dig = tail(action, "SubAbility", vars)?;
            for (field, value) in [
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("ExileFaceDown", "True"),
                ("Defined", "Player.Chosen"),
                ("DefinedExiler", "ReplacedPlayer"),
            ] {
                expect(&mut dig, field, value)?;
            }
            done(&dig)?;
            Ok(Mode::OpponentsLibrary)
        }
        _ => Err("unsupported draw exile effect".into()),
    }
}

pub(crate) fn permission(line: &str) -> Result<Permission, String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Mode", "Continuous")?;
    expect(&mut rule, "MayPlay", "True")?;
    expect(&mut rule, "AffectedZone", "Exile")?;
    let permission = match take(&mut rule, "Affected")? {
        "Card.ExiledWithSource" => {
            expect(&mut rule, "MayPlayPlayer", "Exiler")?;
            expect(&mut rule, "MayLookAt", "True")?;
            Permission::Exiler
        }
        "Card.ExiledWithSource+ThisTurnEntered" => {
            expect(&mut rule, "MayPlayPlayer", "CardOwner")?;
            Permission::OwnerThisTurn
        }
        _ => return Err("unsupported linked draw-exile permission".into()),
    };
    rule.remove("Description");
    done(&rule)?;
    Ok(permission)
}

pub(super) fn tail<'a>(
    source: &mut HashMap<&str, &'a str>,
    field: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<HashMap<&'a str, &'a str>, String> {
    fields(
        vars.get(take(source, field)?)
            .ok_or("missing linked draw exile action")?,
    )
}
