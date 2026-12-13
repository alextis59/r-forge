//! Counter removal, land copying and the zero-ice state trigger.
use super::{done, expect, fields, take};
use crate::game::{Card, TokenCount, TokenEffect};
use std::collections::HashMap;

pub(crate) fn activation(
    card: &mut Card,
    ability: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut a = fields(ability)?;
    match take(&mut a, "AB")? {
        "RemoveCounter" => match take(&mut a, "CounterType")? {
            "ICE" => {
                expect(&mut a, "CounterNum", "1")?;
                card.remove_ice_cost = Some(
                    take(&mut a, "Cost")?
                        .parse()
                        .map_err(|_| "expected generic ice removal cost")?,
                );
            }
            "All" => {
                expect(&mut a, "Cost", "Sac<1/CARDNAME>")?;
                expect(&mut a, "ValidTgts", "Permanent")?;
                expect(&mut a, "CounterNum", "All")?;
                card.sacrifice_wipes_counters = true;
            }
            _ => return Err("unsupported counter removal".into()),
        },
        "Destroy" => {
            use crate::game::depths::LandDestruction;
            let cost = take(&mut a, "Cost")?;
            a.remove("TgtPrompt");
            let targets = take(&mut a, "ValidTgts")?;
            card.destroy_land = Some(match (targets, cost, a.remove("SubAbility")) {
                ("Land.nonBasic", "T Sac<1/CARDNAME>", None) => LandDestruction::Nonbasic,
                ("Land.nonBasic", cost, None) if cost.ends_with(" T Sac<1/Land>") => {
                    LandDestruction::SacrificeLand(
                        cost.strip_suffix(" T Sac<1/Land>")
                            .unwrap()
                            .parse()
                            .map_err(|_| "expected generic land destruction cost")?,
                    )
                }
                ("Land.nonBasic", cost, None) if cost.ends_with(" T Sac<1/CARDNAME>") => {
                    let key = take(&mut a, "CheckSVar")?;
                    if vars.get(key) != Some(&"PlayerCountOpponents$HighestValid Land.YouCtrl") {
                        return Err("unsupported land destruction restriction".into());
                    }
                    let opposing_lands = take(&mut a, "SVarCompare")?
                        .strip_prefix("GE")
                        .ok_or("expected opposing land minimum")?
                        .parse()
                        .map_err(|_| "invalid opposing land count")?;
                    let mana = cost
                        .strip_suffix(" T Sac<1/CARDNAME>")
                        .unwrap()
                        .parse()
                        .map_err(|_| "expected generic land destruction cost")?;
                    LandDestruction::Restricted {
                        mana,
                        opposing_lands,
                    }
                }
                ("Land", "T Sac<1/CARDNAME>", None) => LandDestruction::Any,
                ("Land", "T Sac<1/CARDNAME>", Some(sub)) => {
                    expect(&mut a, "AILogic", "GhostQuarter")?;
                    expect(&mut a, "AITgts", "Land.nonBasic")?;
                    let mut search =
                        fields(vars.get(sub).ok_or("missing replacement land search")?)?;
                    for (k, v) in [
                        ("DB", "ChangeZone"),
                        ("Optional", "True"),
                        ("Origin", "Library"),
                        ("Destination", "Battlefield"),
                        ("ChangeType", "Land.Basic"),
                        ("DefinedPlayer", "TargetedController"),
                        ("ShuffleNonMandatory", "True"),
                    ] {
                        expect(&mut search, k, v)?;
                    }
                    search.remove("ChangeTypeDesc");
                    done(&search)?;
                    LandDestruction::OfferBasic
                }
                _ => return Err("unsupported land destruction".into()),
            });
        }
        "Clone" => {
            expect(&mut a, "GainThisAbility", "True")?;
            expect(&mut a, "ValidTgts", "Land")?;
            let generic = take(&mut a, "Cost")?
                .strip_suffix(" T")
                .ok_or("expected mana and tap copy cost")?;
            card.copy_land_cost = Some(generic.parse().map_err(|_| "expected generic copy cost")?);
            a.remove("TgtPrompt");
        }
        _ => return Err("unsupported activation".into()),
    }
    done(&a)
}

pub(crate) fn zero_ice<'a>(
    trigger: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<TokenEffect<'a>, String> {
    let mut t = fields(trigger)?;
    expect(&mut t, "Mode", "Always")?;
    expect(&mut t, "TriggerZones", "Battlefield")?;
    expect(&mut t, "IsPresent", "Card.Self+counters_EQ0_ICE")?;
    let mut e = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing state trigger effect")?,
    )?;
    done(&t)?;
    expect(&mut e, "AB", "Token")?;
    expect(&mut e, "Cost", "Mandatory Sac<1/CARDNAME>")?;
    expect(&mut e, "TokenOwner", "You")?;
    let script = take(&mut e, "TokenScript")?;
    done(&e)?;
    Ok(TokenEffect {
        script,
        count: TokenCount::Fixed(1),
        opponent: false,
        tapped: false,
    })
}
