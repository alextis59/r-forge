use super::{done, expect, fields, take};
use crate::game::{
    Destination,
    modal::{Costs, ModalSpell, Mode, ModeAction, ModeTarget},
};
use std::collections::{HashMap, HashSet};

pub(crate) fn compile<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
    costs: Costs,
) -> Result<ModalSpell<'a>, String> {
    compile_modes(script, vars, costs, false)
}

pub(crate) fn compile_entry<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<ModalSpell<'a>, String> {
    compile_modes(script, vars, Costs::None, true)
}

pub(crate) fn compile_death<'a>(
    trigger: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<ModalSpell<'a>, String> {
    let mut trigger = fields(trigger)?;
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let charm = vars
        .get(take(&mut trigger, "Execute")?)
        .ok_or("missing modal death effect")?;
    done(&trigger)?;
    compile_entry(charm, vars)
}

fn compile_modes<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
    costs: Costs,
    entry_ability: bool,
) -> Result<ModalSpell<'a>, String> {
    let mut root = fields(script)?;
    expect(&mut root, if entry_ability { "DB" } else { "SP" }, "Charm")?;
    let keys = take(&mut root, "Choices")?;
    let paid_x = match root.remove("Announce") {
        None => false,
        Some("X") if !entry_ability && vars.get("X") == Some(&"Count$xPaid") => true,
        _ => return Err("unsupported modal announcement".into()),
    };
    let count = root
        .remove("CharmNum")
        .unwrap_or("1")
        .parse::<usize>()
        .map_err(|_| "variable mode count")?;
    let repeat = match root.remove("CanRepeatModes") {
        None | Some("False") => false,
        Some("True") => true,
        _ => return Err("unsupported mode repetition".into()),
    };
    let minimum = root
        .remove("MinCharmNum")
        .map(str::parse::<usize>)
        .transpose()
        .map_err(|_| "variable minimum mode count")?
        .unwrap_or(count);
    done(&root)?;
    let modes = keys
        .split(',')
        .map(|key| mode(key, vars, costs == Costs::Spree, paid_x))
        .collect::<Result<Vec<_>, _>>()?;
    let count = if matches!(costs, Costs::Entwine(_)) {
        if count != 1 || minimum != 1 || repeat || modes.len() < 2 {
            return Err("unsupported entwine mode count".into());
        }
        modes.len()
    } else {
        count
    };
    if count == 0 || minimum > count || modes.is_empty() || !repeat && count > modes.len() {
        return Err("invalid modal spell count".into());
    }
    Ok(ModalSpell {
        entry_ability,
        modes,
        minimum,
        costs,
        count,
        repeat,
        fixed_order: false,
        damage_choice: None,
    })
}

fn mode<'a>(
    key: &str,
    vars: &HashMap<&str, &'a str>,
    spree: bool,
    paid_x: bool,
) -> Result<Mode<'a>, String> {
    let first = *vars.get(key).ok_or("missing mode")?;
    let description =
        crate::ability::field(first, "SpellDescription").ok_or("missing mode description")?;
    let mut actions = Vec::new();
    let mut target = ModeTarget::None;
    let mut seen = HashSet::new();
    let mut current = Some(first);
    let mut cost = None;
    while let Some(line) = current {
        if !seen.insert(line) {
            return Err("cyclic modal subability".into());
        }
        let mut f = fields(line)?;
        if spree && actions.is_empty() {
            let fee: crate::mana::ManaCost = take(&mut f, "ModeCost")?.parse()?;
            if fee.x_symbols > 0 {
                return Err("variable spree cost".into());
            }
            cost = Some(fee);
        }
        current = f
            .remove("SubAbility")
            .map(|key| vars.get(key).copied().ok_or("missing modal subability"))
            .transpose()?;
        for k in ["StackDescription", "TgtPrompt", "ValidTgtsDesc", "AILogic"] {
            f.remove(k);
        }
        let op = take(&mut f, "DB")?;
        let mut needs_target = match f.remove("ValidTgts") {
            None => ModeTarget::None,
            Some(valid) if op == "ChangeZone" && super::target_clauses::is_graveyard_return(&f) => {
                super::target_clauses::graveyard_return_target(&mut f, valid)?
            }
            Some("Card") if op == "Counter" => ModeTarget::Spell,
            Some("Card.nonCreature") if op == "Counter" => ModeTarget::NoncreatureSpell,
            Some("Card")
                if paid_x && op == "ChangeZone" && f.get("Origin") == Some(&"Graveyard") =>
            {
                expect(&mut f, "TargetMin", "0")?;
                expect(&mut f, "TargetMax", "X")?;
                ModeTarget::GraveyardCardsUpToX
            }
            Some("Creature.cmcLEX") if paid_x && op == "ChangeZone" => ModeTarget::CreatureAtMostX,
            Some("Creature.YouCtrl") => ModeTarget::OwnCreature,
            Some("Creature.attacking") => ModeTarget::AttackingCreature,
            Some("Creature.YouDontCtrl") => ModeTarget::OpposingCreature,
            Some("Creature") if op == "PutCounter" && f.contains_key("DividedAsYouChoose") => {
                let n = amount(take(&mut f, "DividedAsYouChoose")?)?;
                expect(&mut f, "TargetMin", "1")?;
                let maximum = usize::from(amount(take(&mut f, "TargetMax")?)?);
                if n == 0 || maximum == 0 {
                    return Err("empty counter allocation".into());
                }
                ModeTarget::DivideAmongCreatures { total: n, maximum }
            }
            Some("Creature") => ModeTarget::Creature { minimum_power: 0 },
            Some(s) if s.starts_with("Creature.powerGE") => ModeTarget::Creature {
                minimum_power: amount(&s["Creature.powerGE".len()..])?,
            },
            Some("Permanent") => ModeTarget::Permanent,
            Some(valid)
                if op == "Destroy"
                    && valid.starts_with("Permanent.")
                    && crate::game::validity::battlefield_filter_supported(valid) =>
            {
                ModeTarget::PermanentRange {
                    valid,
                    minimum: 1,
                    maximum: 1,
                }
            }
            Some(valid @ ("Permanent.YouCtrl" | "Permanent.OppCtrl"))
                if matches!(op, "Tap" | "Untap") =>
            {
                ModeTarget::PermanentRange {
                    valid,
                    minimum: 1,
                    maximum: 1,
                }
            }
            Some("Artifact") => ModeTarget::Artifact,
            Some("Player")
                if matches!(
                    op,
                    "PutCounterAll" | "GainLife" | "Draw" | "Scry" | "Token" | "Mill"
                ) =>
            {
                ModeTarget::Player
            }
            Some("Opponent" | "Player.Opponent") if op == "LoseLife" => ModeTarget::Opponent,
            Some("Any") if op == "PreventDamage" => ModeTarget::AnyDamageTarget,
            Some("Enchantment") => ModeTarget::Enchantment,
            _ => return Err("unsupported modal target".into()),
        };
        if let Some(property) = f.remove("TargetsWithControllerProperty") {
            needs_target = match (property, needs_target) {
                ("cmcLECardsInGraveyard", ModeTarget::Spell) => ModeTarget::SpellInGraveyardRange,
                ("cmcLECardsInGraveyard", ModeTarget::Creature { minimum_power: 0 }) => {
                    ModeTarget::CreatureInGraveyardRange
                }
                _ => return Err("unsupported modal controller property".into()),
            };
        }
        if needs_target != ModeTarget::None {
            target = match (target, op, needs_target) {
                (ModeTarget::None, _, _) => needs_target,
                (ModeTarget::OwnCreature, "Fight", ModeTarget::OpposingCreature) => {
                    ModeTarget::FightPair
                }
                _ => return Err("unsupported independently targeted modal subability".into()),
            };
        }
        let action = match (op, needs_target) {
            ("Tap" | "Untap", ModeTarget::Permanent | ModeTarget::PermanentRange { .. }) => {
                ModeAction::SetTapped(op == "Tap")
            }
            ("OpenAttraction", ModeTarget::None) => {
                ModeAction::OpenAttractions(super::attraction::open(&mut f)?)
            }
            ("RollDice", ModeTarget::None) => {
                expect(&mut f, "Sides", "6")?;
                expect(&mut f, "ToVisitYourAttractions", "True")?;
                ModeAction::RollToVisitAttractions
            }
            ("PutCounter", ModeTarget::None) if f.get("CounterType") == Some(&"TICKET") => {
                ModeAction::GainTickets(super::stickers::ticket_amount(&mut f)?)
            }
            ("PutSticker", ModeTarget::None) => {
                f.insert("DB", "PutSticker");
                ModeAction::TicketSticker(0, super::stickers::placement(std::mem::take(&mut f))?)
            }
            ("Draw", ModeTarget::Player) => {
                ModeAction::DrawTarget(amount(f.remove("NumCards").unwrap_or("1"))?)
            }
            ("Draw", ModeTarget::None)
                if target == ModeTarget::Player && f.get("Defined") == Some(&"ParentTarget") =>
            {
                expect(&mut f, "Defined", "ParentTarget")?;
                ModeAction::DrawTarget(amount(f.remove("NumCards").unwrap_or("1"))?)
            }
            ("Scry", ModeTarget::Player) if paid_x => {
                expect(&mut f, "ScryNum", "X")?;
                ModeAction::ScryTargetPaidX
            }
            ("Token", ModeTarget::Player) if paid_x => {
                expect(&mut f, "TokenOwner", "TargetedPlayer")?;
                ModeAction::TokensForTargetedPlayers(super::token_effect(&mut f, vars)?)
            }
            ("ChangeZone", ModeTarget::GraveyardCardsUpToX) => {
                expect(&mut f, "Origin", "Graveyard")?;
                expect(&mut f, "Destination", "Exile")?;
                ModeAction::ExileGraveyardTargets
            }
            ("ChangeZone", ModeTarget::GraveyardRange { .. }) => ModeAction::ReturnGraveyardTargets,
            ("LoseLife", ModeTarget::None)
                if target == ModeTarget::Player && f.get("Defined") == Some(&"Targeted") =>
            {
                expect(&mut f, "Defined", "Targeted")?;
                ModeAction::LoseTargetLife(amount(take(&mut f, "LifeAmount")?)?)
            }
            ("LoseLife", ModeTarget::Opponent) => {
                ModeAction::LoseTargetLife(amount(take(&mut f, "LifeAmount")?)?)
            }
            ("ChangeZone", ModeTarget::None) if f.get("Destination") == Some(&"Library") => {
                for (k, v) in [
                    ("Origin", "Library"),
                    ("Destination", "Library"),
                    ("LibraryPosition", "0"),
                    ("ChangeType", "Card"),
                    ("ChangeNum", "1"),
                    ("Mandatory", "True"),
                ] {
                    expect(&mut f, k, v)?;
                }
                ModeAction::TutorTop
            }
            ("GainLife", ModeTarget::Player) => {
                ModeAction::GainTargetLife(amount(take(&mut f, "LifeAmount")?)?)
            }
            ("PreventDamage", ModeTarget::AnyDamageTarget) => {
                ModeAction::PreventDamage(amount(take(&mut f, "Amount")?)?)
            }
            ("DealDamage", ModeTarget::None) => {
                expect(&mut f, "Defined", "Player.Opponent")?;
                ModeAction::DamageOpponents(amount(take(&mut f, "NumDmg")?)?)
            }
            ("DamageAll", ModeTarget::None) => {
                expect(&mut f, "ValidCards", "Creature")?;
                ModeAction::DamageCreatures(amount(take(&mut f, "NumDmg")?)?)
            }
            (
                "Destroy",
                ModeTarget::Artifact
                | ModeTarget::Enchantment
                | ModeTarget::PermanentRange { .. }
                | ModeTarget::CreatureInGraveyardRange
                | ModeTarget::AttackingCreature
                | ModeTarget::Creature { .. },
            ) => ModeAction::Destroy { regenerate: true },
            ("Airbend", ModeTarget::OwnCreature) => ModeAction::Airbend,
            ("Fight", ModeTarget::OpposingCreature) if target == ModeTarget::FightPair => {
                expect(&mut f, "Defined", "ParentTarget")?;
                ModeAction::Fight
            }
            ("ChangeZone", ModeTarget::None) if f.get("ChangeType") == Some(&"Land.Basic") => {
                expect(&mut f, "Origin", "Library")?;
                expect(&mut f, "Destination", "Hand")?;
                expect(&mut f, "ChangeType", "Land.Basic")?;
                f.remove("ChangeTypeDesc");
                ModeAction::BasicLandsToHand(amount(take(&mut f, "ChangeNum")?)?)
            }
            ("ChangeZone", ModeTarget::None) if f.get("ChangeType") == Some(&"Land.YouOwn") => {
                for (field, value) in [
                    ("Origin", "Graveyard"),
                    ("Destination", "Hand"),
                    ("ChangeType", "Land.YouOwn"),
                    ("Hidden", "True"),
                    ("Mandatory", "True"),
                ] {
                    expect(&mut f, field, value)?;
                }
                ModeAction::ReturnOwnLand
            }
            ("Effect", ModeTarget::None) => {
                let rule = take(&mut f, "StaticAbilities")?;
                let mut rule = fields(vars.get(rule).ok_or("missing continuous mode")?)?;
                expect(&mut rule, "Mode", "Continuous")?;
                let action = if let Some(n) = rule.remove("AdjustLandPlays") {
                    expect(&mut rule, "Affected", "You")?;
                    ModeAction::AdditionalLandPlays(amount(n)?)
                } else {
                    expect(&mut rule, "AddHiddenKeyword", "CARDNAME can't block.")?;
                    let maximum = take(&mut rule, "Affected")?
                        .strip_prefix("Creature.powerLE")
                        .ok_or("unsupported blocker restriction")?;
                    ModeAction::PreventBlocking(amount(maximum)?)
                };
                rule.remove("Description");
                done(&rule)?;
                action
            }
            ("Mill", ModeTarget::None) => {
                expect(&mut f, "Defined", "You")?;
                ModeAction::MillSelf(amount(f.remove("NumCards").unwrap_or("1"))?)
            }
            ("Mill", ModeTarget::Player) => {
                ModeAction::MillTarget(amount(f.remove("NumCards").unwrap_or("1"))?)
            }
            ("Draw" | "GainLife" | "LoseLife", ModeTarget::None) => {
                if let Some(other) = f.remove("Defined")
                    && other != "You"
                {
                    return Err("unsupported modal player".into());
                }
                match op {
                    "Draw" => ModeAction::Draw(amount(f.remove("NumCards").unwrap_or("1"))?),
                    "GainLife" => ModeAction::GainLife(amount(take(&mut f, "LifeAmount")?)?),
                    _ => ModeAction::LoseLife(amount(take(&mut f, "LifeAmount")?)?),
                }
            }
            (
                "ChangeZone",
                ModeTarget::Creature { .. }
                | ModeTarget::CreatureAtMostX
                | ModeTarget::Permanent
                | ModeTarget::Artifact
                | ModeTarget::Enchantment,
            ) => {
                expect(&mut f, "Origin", "Battlefield")?;
                ModeAction::MoveTarget(match take(&mut f, "Destination")? {
                    "Hand" => Destination::Hand,
                    "Exile" => Destination::Exile,
                    _ => return Err("unsupported modal destination".into()),
                })
            }
            ("PutCounter", ModeTarget::DivideAmongCreatures { total, .. }) => {
                expect(&mut f, "CounterType", "P1P1")?;
                if amount(take(&mut f, "CounterNum")?)? != total {
                    return Err("counter and allocation totals differ".into());
                }
                ModeAction::PutAllocatedCounters
            }
            (
                "Counter",
                ModeTarget::Spell
                | ModeTarget::NoncreatureSpell
                | ModeTarget::SpellInGraveyardRange,
            ) => {
                expect(&mut f, "TargetType", "Spell")?;
                ModeAction::Counter(
                    f.remove("UnlessCost")
                        .map(amount)
                        .transpose()?
                        .map(crate::game::CounterFee::Generic),
                )
            }
            ("TapAll", ModeTarget::None) => {
                expect(&mut f, "ValidCards", "Creature.OppCtrl")?;
                ModeAction::TapOpposingCreatures
            }
            ("Pump", ModeTarget::Creature { .. })
                if f.get("KW") == Some(&"Hexproof & Indestructible") =>
            {
                f.remove("KW");
                ModeAction::ProtectCreature
            }
            ("PutCounterAll", ModeTarget::Player) => {
                expect(&mut f, "ValidCards", "Creature")?;
                expect(&mut f, "CounterType", "P1P1")?;
                ModeAction::CountersOnControlledCreatures(amount(
                    f.remove("CounterNum").unwrap_or("1"),
                )?)
            }
            ("Pump", ModeTarget::Creature { .. } | ModeTarget::OwnCreature) => {
                if f.contains_key("IsCurse") {
                    expect(&mut f, "IsCurse", "True")?;
                }
                ModeAction::Pump(
                    f.remove("NumAtt")
                        .unwrap_or("0")
                        .parse()
                        .map_err(|_| "variable modal pump")?,
                    f.remove("NumDef")
                        .unwrap_or("0")
                        .parse()
                        .map_err(|_| "variable modal pump")?,
                )
            }
            _ => return Err(format!("unsupported modal action {op}")),
        };
        done(&f)?;
        actions.push(action);
    }
    Ok(Mode {
        cost,
        condition: Default::default(),
        unique_from_previous: false,
        description,
        target,
        actions,
    })
}

fn amount(s: &str) -> Result<u16, String> {
    s.parse()
        .map_err(|_| format!("unsupported modal amount {s}"))
}
