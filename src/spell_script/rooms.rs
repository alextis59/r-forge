use super::{done, expect, fields, library_selection, take};
use crate::{
    game::{
        Card, Permanent,
        rooms::{Ability, DoorEffect, Face, Room, View},
    },
    mana::ManaCost,
};
use std::{collections::HashMap, sync::Arc};

fn face(script: &str) -> Result<Face<'_>, String> {
    let mut vars = HashMap::new();
    let mut properties = HashMap::new();
    let mut triggers = Vec::new();
    let mut abilities = Vec::new();
    for line in script
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (key, value) = line.split_once(':').ok_or("invalid Room field")?;
        match key {
            "SVar" => {
                let (name, body) = value.split_once(':').ok_or("invalid Room SVar")?;
                if vars.insert(name, body).is_some() {
                    return Err("duplicate Room SVar".into());
                }
            }
            "T" => triggers.push(value),
            "S" => {
                let mut s = fields(value)?;
                for (key, value) in [
                    ("Mode", "Continuous"),
                    ("Affected", "Permanent.nonLand+YouCtrl"),
                    ("AffectedZone", "Battlefield,Stack"),
                    ("AddType", "Enchantment"),
                ] {
                    expect(&mut s, key, value)?;
                }
                s.remove("Description");
                done(&s)?;
                abilities.push(Ability::EnchantNonlands);
            }
            "Name" | "Types" | "ManaCost" => {
                if properties.insert(key, value).is_some() {
                    return Err("duplicate Room characteristic".into());
                }
            }
            "Oracle" | "DeckHints" | "DeckHas" | "DeckNeeds" | "AI" => {}
            "AlternateMode" if value == "Split" => {}
            _ => return Err(format!("unsupported Room field {key}")),
        }
    }
    expect(&mut properties, "Types", "Enchantment Room")?;
    let name = take(&mut properties, "Name")?;
    let cost: ManaCost = take(&mut properties, "ManaCost")?.parse()?;
    done(&properties)?;
    for trigger in triggers {
        let mut t = fields(trigger)?;
        let mut effect = fields(
            vars.get(take(&mut t, "Execute")?)
                .ok_or("missing Room trigger effect")?,
        )?;
        let ability = match take(&mut t, "Mode")? {
            "UnlockDoor" => {
                expect(&mut t, "ValidPlayer", "You")?;
                expect(&mut t, "ValidCard", "Card.Self")?;
                expect(&mut t, "ThisDoor", "True")?;
                let action = match take(&mut effect, "DB")? {
                    "ChangeZone" => {
                        expect(&mut effect, "ValidTgts", "Creature")?;
                        expect(&mut effect, "Origin", "Battlefield")?;
                        expect(&mut effect, "Destination", "Hand")?;
                        expect(&mut effect, "TargetMin", "0")?;
                        expect(&mut effect, "TargetMax", "1")?;
                        effect.remove("TgtPrompt");
                        DoorEffect::BounceCreature
                    }
                    "Token" => DoorEffect::Tokens(super::token_effect(&mut effect, &vars)?),
                    "DealDamage" => {
                        let targets = crate::game::entry_damage::Targets::parse(take(
                            &mut effect,
                            "ValidTgts",
                        )?)?;
                        effect.remove("TgtPrompt");
                        let amount = take(&mut effect, "NumDmg")?
                            .parse()
                            .map_err(|_| "invalid Room damage")?;
                        DoorEffect::Damage(targets, amount)
                    }
                    "PutCounter" => {
                        expect(&mut effect, "CounterType", "P1P1")?;
                        expect(&mut effect, "ValidTgts", "Creature")?;
                        expect(&mut effect, "TargetMin", "0")?;
                        effect.remove("TgtPrompt");
                        let maximum = take(&mut effect, "TargetMax")?
                            .parse()
                            .map_err(|_| "invalid Room counter target count")?;
                        let count = take(&mut effect, "CounterNum")?
                            .parse()
                            .map_err(|_| "invalid Room counter amount")?;
                        DoorEffect::Counters { maximum, count }
                    }
                    "Draw" => {
                        if effect.remove("Defined").is_some_and(|s| s != "You") {
                            return Err("unsupported Room draw recipient".into());
                        }
                        let cards = effect
                            .remove("NumCards")
                            .unwrap_or("1")
                            .parse()
                            .map_err(|_| "invalid Room draw amount")?;
                        let life = if let Some(sub) = effect.remove("SubAbility") {
                            let mut lose =
                                fields(vars.get(sub).ok_or("missing Room draw subability")?)?;
                            expect(&mut lose, "DB", "LoseLife")?;
                            let n = take(&mut lose, "LifeAmount")?
                                .parse()
                                .map_err(|_| "invalid Room life loss")?;
                            done(&lose)?;
                            n
                        } else {
                            0
                        };
                        DoorEffect::Draw { cards, life }
                    }
                    op @ ("Scry" | "Surveil") => {
                        DoorEffect::Library(library_selection(op, &mut effect)?)
                    }
                    _ => return Err("unsupported unlock effect".into()),
                };
                Ability::Unlock(action)
            }
            "Phase" => {
                expect(&mut t, "Phase", "End of Turn")?;
                expect(&mut t, "TriggerZones", "Battlefield")?;
                expect(&mut t, "ValidPlayer", "You")?;
                expect(&mut effect, "DB", "DamageAll")?;
                expect(&mut effect, "ValidPlayers", "Player.Opponent")?;
                Ability::EndDamage(
                    take(&mut effect, "NumDmg")?
                        .parse()
                        .map_err(|_| "invalid Room end step damage")?,
                )
            }
            "SpellCast" => {
                for (key, value) in [
                    ("ValidCard", "Enchantment"),
                    ("ValidActivatingPlayer", "You"),
                    ("TriggerZones", "Battlefield"),
                ] {
                    expect(&mut t, key, value)?;
                }
                for (key, value) in [
                    ("DB", "PutCounter"),
                    ("ValidTgts", "Creature"),
                    ("TargetMin", "0"),
                    ("TargetMax", "1"),
                    ("CounterType", "P1P1"),
                    ("CounterNum", "X"),
                ] {
                    expect(&mut effect, key, value)?;
                }
                effect.remove("TgtPrompt");
                if vars.get("X") != Some(&"TriggeredSpellAbility$CardManaCostLKI") {
                    return Err("unsupported Room counter amount".into());
                }
                Ability::EnchantmentCastCounters
            }
            "DamageDoneOnce" => {
                for (key, value) in [
                    ("CombatDamage", "True"),
                    ("ValidSource", "Creature.YouCtrl"),
                    ("TriggerZones", "Battlefield"),
                    ("ValidTarget", "Player"),
                ] {
                    expect(&mut t, key, value)?;
                }
                expect(&mut effect, "DB", "Draw")?;
                Ability::CombatDraw
            }
            "Attacks" => {
                expect(&mut t, "ValidCard", "Creature.YouCtrl")?;
                expect(&mut t, "Alone", "True")?;
                expect(&mut t, "TriggerZones", "Battlefield")?;
                expect(&mut effect, "DB", "Pump")?;
                expect(&mut effect, "Defined", "TriggeredAttackerLKICopy")?;
                expect(&mut effect, "KW", "Deathtouch")?;
                let power = take(&mut effect, "NumAtt")?
                    .parse()
                    .map_err(|_| "unsupported Room attack power")?;
                Ability::AttackAlone { power }
            }
            _ => return Err("unsupported Room trigger".into()),
        };
        done(&t)?;
        done(&effect)?;
        abilities.push(ability);
    }
    Ok(Face {
        name,
        cost,
        abilities,
        mana_value: crate::mana::printed_mana_value(script),
    })
}

pub(crate) fn compile<'a>(
    script: &'a str,
    left: &'a str,
    right: &'a str,
) -> Result<Card<'a>, String> {
    let faces = [face(left)?, face(right)?];
    let name = faces[0].name;
    let combined = faces[0]
        .cost
        .combined(faces[1].cost)
        .ok_or("Room cost overflow")?;
    let full_name = format!("{} // {}", name, faces[1].name);
    Ok(Card {
        types: "Enchantment Room",
        script,
        permanent: Permanent::Enchantment,
        cost: combined,
        colors: combined.color_profile(),
        room: Some(Arc::new(Room {
            faces,
            full_name,
            combined,
        })),
        room_view: View::Printed,
        ..Card::plain(name)
    })
}

pub(crate) fn key(script: &str) -> Result<ManaCost, String> {
    let mut a = fields(script)?;
    for (key, value) in [
        ("AB", "UnlockDoor"),
        ("Mode", "LockOrUnlock"),
        ("ValidTgts", "Room.YouCtrl"),
        ("SorcerySpeed", "True"),
    ] {
        expect(&mut a, key, value)?;
    }
    a.remove("TgtPrompt");
    let cost = take(&mut a, "Cost")?
        .strip_suffix(" T Sac<1/CARDNAME>")
        .ok_or("unsupported door activation cost")?
        .parse()?;
    done(&a)?;
    Ok(cost)
}

pub(crate) fn enchantment_trigger<'a>(
    trigger: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::enchantment_triggers::Rule<'a>, String> {
    use crate::game::enchantment_triggers::{Effect, Event, Rule};
    let mut t = fields(trigger)?;
    expect(&mut t, "TriggerZones", "Battlefield")?;
    let event = match take(&mut t, "Mode")? {
        "ChangesZone" => {
            expect(&mut t, "Destination", "Battlefield")?;
            if t.remove("Origin").is_some_and(|s| s != "Any") {
                return Err("unsupported enchantment entry origin".into());
            }
            let other = match take(&mut t, "ValidCard")? {
                "Enchantment.YouCtrl" => false,
                "Enchantment.Other+YouCtrl" | "Enchantment.YouCtrl+Other" => true,
                _ => return Err("unsupported enchantment entry filter".into()),
            };
            Event::Enters { other }
        }
        "FullyUnlock" => {
            expect(&mut t, "ValidCard", "Card.Room")?;
            expect(&mut t, "ValidPlayer", "You")?;
            if t.remove("Secondary").is_some_and(|s| s != "True") {
                return Err("unsupported fully unlock trigger".into());
            }
            Event::FullyUnlock
        }
        _ => return Err("unsupported enchantment event".into()),
    };
    let mut e = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing enchantment event effect")?,
    )?;
    done(&t)?;
    let effect = match take(&mut e, "DB")? {
        "Token" => Effect::Tokens(super::token_effect(&mut e, vars)?),
        "Draw" => {
            if e.remove("Defined").is_some_and(|v| v != "You") {
                return Err("unsupported enchantment draw recipient".into());
            }
            Effect::Draw(
                e.remove("NumCards")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "invalid enchantment draw count")?,
            )
        }
        "LoseLife" => {
            expect(&mut e, "Defined", "Player.Opponent")?;
            Effect::OpponentLoses(
                take(&mut e, "LifeAmount")?
                    .parse()
                    .map_err(|_| "invalid enchantment life loss")?,
            )
        }
        op @ ("Scry" | "Surveil") => Effect::Select(library_selection(op, &mut e)?),
        "Pump" => {
            expect(&mut e, "Defined", "Self")?;
            let lifelink = match e.remove("KW") {
                Some("Lifelink") => true,
                None => false,
                _ => return Err("unsupported enchantment pump keyword".into()),
            };
            let power = e
                .remove("NumAtt")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "invalid enchantment power")?;
            let toughness = e
                .remove("NumDef")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "invalid enchantment toughness")?;
            Effect::PumpSelf {
                power,
                toughness,
                lifelink,
            }
        }
        _ => return Err("unsupported enchantment event effect".into()),
    };
    done(&e)?;
    Ok(Rule { event, effect })
}
