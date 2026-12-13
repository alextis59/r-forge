//! Mandatory, independently targeted effects on a nonmodal spell, in printed order.
use super::{done, expect, fields, take};
use crate::game::modal::{
    DamageChoice, EffectCondition, FightSetup, Mode, ModeAction, ModeTarget, SpellChoiceSpec,
};
use std::collections::{HashMap, HashSet};

pub(crate) fn compile<'a>(
    root: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<SpellChoiceSpec<'a>, String> {
    if crate::ability::field(root, "SP") == Some("ChangeZone")
        && !is_graveyard_return(&fields(root)?)
    {
        return blink(root, vars);
    }
    let fight = crate::ability::field(root, "SubAbility")
        .and_then(|next| vars.get(next))
        .is_some_and(|s| crate::ability::field(s, "DB") == Some("Fight"));
    if fight || crate::ability::field(root, "AILogic") == Some("PowerDmg") {
        return creature_damage(root, vars, fight);
    }
    let mut current = Some(root);
    let mut seen = HashSet::new();
    let mut clauses: Vec<Mode<'a>> = Vec::new();
    let mut mapping_damage = false;
    while let Some(line) = current {
        if !seen.insert(line) {
            return Err("cyclic targeted subability".into());
        }
        let mut f = fields(line)?;
        let action = take(&mut f, if clauses.is_empty() { "SP" } else { "DB" })?;
        current = f
            .remove("SubAbility")
            .map(|k| vars.get(k).copied().ok_or("missing targeted subability"))
            .transpose()?;
        if action == "DamageResolve" && mapping_damage && current.is_none() {
            done(&f)?;
            mapping_damage = false;
            break;
        }
        let unique_from_previous = match f.remove("TargetUnique") {
            None | Some("False") => false,
            Some("True") => true,
            _ => return Err("unsupported target uniqueness".into()),
        };
        for key in ["TgtPrompt", "ValidTgtsDesc", "StackDescription"] {
            f.remove(key);
        }
        if let Some(curse) = f.remove("IsCurse")
            && curse != "True"
            && curse != "False"
        {
            return Err("unsupported curse flag".into());
        }
        if action == "LoseLife"
            && current.is_none()
            && let [clause] = clauses.as_mut_slice()
            && matches!(clause.actions.as_slice(), [ModeAction::Destroy { .. }])
        {
            let amount = take(&mut f, "LifeAmount")?
                .parse()
                .map_err(|_| "variable life loss")?;
            done(&f)?;
            clause.actions.push(ModeAction::LoseLife(amount));
            break;
        }
        if action == "Draw"
            && current.is_none()
            && let Some(clause) = clauses.last_mut()
            && matches!(
                clause.actions.as_slice(),
                [ModeAction::ReturnGraveyardTargets]
            )
        {
            let amount = f
                .remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "variable graveyard return draw count")?;
            done(&f)?;
            clause.actions.push(ModeAction::Draw(amount));
            break;
        }
        let subject = take(&mut f, "ValidTgts")?;
        let target = if action == "ChangeZone" && is_graveyard_return(&f) {
            graveyard_return_target(&mut f, subject)?
        } else {
            match (subject, f.remove("TargetMin"), f.remove("TargetMax")) {
                (valid, min, max)
                    if action == "Destroy"
                        && crate::game::validity::battlefield_filter_supported(valid) =>
                {
                    let (minimum, maximum) = fixed_target_range(min, max)?;
                    ModeTarget::PermanentRange {
                        valid,
                        minimum,
                        maximum,
                    }
                }
                ("Creature", None, None) => ModeTarget::Creature { minimum_power: 0 },
                ("Creature", min, Some(max)) => {
                    let (minimum, maximum) = fixed_target_range(min, Some(max))?;
                    ModeTarget::CreatureRange {
                        minimum,
                        maximum,
                        opposing_only: false,
                    }
                }
                ("Any", None, None) => ModeTarget::AnyDamageTarget,
                ("Permanent", None, None) if action == "TapOrUntap" => ModeTarget::Permanent,
                _ => return Err("unsupported target group".into()),
            }
        };
        let effect = match (action, subject) {
            ("ChangeZone", _) if matches!(target, ModeTarget::GraveyardRange { .. }) => {
                ModeAction::ReturnGraveyardTargets
            }
            ("Destroy", _) if matches!(target, ModeTarget::PermanentRange { .. }) => {
                ModeAction::Destroy {
                    regenerate: match f.remove("NoRegen") {
                        None => true,
                        Some("True") => false,
                        _ => return Err("unsupported regeneration rule".into()),
                    },
                }
            }
            ("TapOrUntap", "Permanent" | "Creature") => ModeAction::TapOrUntap,
            ("PutCounter", "Creature") if !mapping_damage => {
                expect(&mut f, "CounterType", "P1P1")?;
                ModeAction::PutCounters(
                    take(&mut f, "CounterNum")?
                        .parse()
                        .map_err(|_| "variable counters")?,
                )
            }
            ("Pump", "Creature") if !mapping_damage => {
                let power = f
                    .remove("NumAtt")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "variable pump power")?;
                let toughness = f
                    .remove("NumDef")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "variable pump toughness")?;
                ModeAction::Pump(power, toughness)
            }
            ("DealDamage", "Any") => {
                if clauses.is_empty() {
                    expect(&mut f, "DamageMap", "True")?;
                    mapping_damage = true;
                }
                if !mapping_damage {
                    return Err("unmapped damage clause".into());
                }
                ModeAction::MappedDamage(
                    take(&mut f, "NumDmg")?
                        .parse()
                        .map_err(|_| "variable damage")?,
                )
            }
            _ => return Err("unsupported targeted clause".into()),
        };
        done(&f)?;
        clauses.push(Mode {
            condition: EffectCondition::Always,
            cost: None,
            description: crate::ability::field(line, "SpellDescription").unwrap_or(""),
            target,
            actions: vec![effect],
            unique_from_previous,
        });
    }
    if mapping_damage {
        return Err("missing damage resolution".into());
    }
    Ok(SpellChoiceSpec {
        entry_ability: false,
        damage_choice: None,
        costs: crate::game::modal::Costs::None,
        minimum: clauses.len(),
        count: clauses.len(),
        modes: clauses,
        repeat: false,
        fixed_order: true,
    })
}

pub(super) fn is_graveyard_return(fields: &HashMap<&str, &str>) -> bool {
    fields.get("Origin") == Some(&"Graveyard") && fields.get("Destination") == Some(&"Hand")
}

pub(super) fn graveyard_return_target<'a>(
    fields: &mut HashMap<&str, &'a str>,
    valid: &'a str,
) -> Result<ModeTarget<'a>, String> {
    if !crate::game::validity::graveyard_filter_supported(valid) {
        return Err("unsupported graveyard return filter".into());
    }
    expect(fields, "Origin", "Graveyard")?;
    expect(fields, "Destination", "Hand")?;
    if fields.contains_key("TgtZone") {
        expect(fields, "TgtZone", "Graveyard")?;
    }
    if fields.contains_key("Mandatory") {
        expect(fields, "Mandatory", "True")?;
    }
    let (minimum, maximum) =
        fixed_target_range(fields.remove("TargetMin"), fields.remove("TargetMax"))?;
    Ok(ModeTarget::GraveyardRange {
        valid,
        minimum,
        maximum,
    })
}

fn fixed_target_range(min: Option<&str>, max: Option<&str>) -> Result<(usize, usize), String> {
    let minimum = min
        .unwrap_or("1")
        .parse()
        .map_err(|_| "variable minimum target count")?;
    let maximum = max
        .unwrap_or("1")
        .parse()
        .map_err(|_| "variable maximum target count")?;
    if minimum > maximum || maximum == 0 {
        return Err("invalid target range".into());
    }
    Ok((minimum, maximum))
}

fn blink<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<SpellChoiceSpec<'a>, String> {
    use crate::game::{
        blink::{FollowUp, Return},
        validity::battlefield_filter_supported,
    };

    let next = |clause: &mut HashMap<&str, &'a str>| {
        clause
            .remove("SubAbility")
            .map(|name| fields(vars.get(name).ok_or("missing blink subability")?))
            .transpose()
    };
    let mut root = fields(script)?;
    expect(&mut root, "SP", "ChangeZone")?;
    expect(&mut root, "Origin", "Battlefield")?;
    expect(&mut root, "Destination", "Exile")?;
    match (
        root.remove("RememberTargets"),
        root.remove("RememberChanged"),
    ) {
        (Some("True"), None) | (None, Some("True")) => {}
        _ => return Err("unsupported blink memory".into()),
    }
    let valid = take(&mut root, "ValidTgts")?;
    if !battlefield_filter_supported(valid) {
        return Err("unsupported blink target".into());
    }
    root.remove("TgtPrompt");
    root.remove("ValidTgtsDesc");
    root.remove("StackDescription");
    let minimum = root
        .remove("TargetMin")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid minimum blink targets")?;
    let maximum = root
        .remove("TargetMax")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid maximum blink targets")?;
    if minimum > maximum || maximum == 0 {
        return Err("invalid blink target range".into());
    }
    let mut returning = next(&mut root)?.ok_or("missing blink return")?;
    done(&root)?;
    expect(&mut returning, "DB", "ChangeZone")?;
    expect(&mut returning, "Defined", "Remembered")?;
    expect(&mut returning, "Destination", "Battlefield")?;
    if !matches!(take(&mut returning, "Origin")?, "All" | "Exile") {
        return Err("unsupported blink return origin".into());
    }
    returning.remove("StackDescription");
    let flag = |value| match value {
        None | Some("False") => Ok(false),
        Some("True") => Ok(true),
        _ => Err("unsupported blink return flag"),
    };
    let under_caster = flag(returning.remove("GainControl"))?;
    let tapped = flag(returning.remove("Tapped"))?;
    let entry_counters = match returning.remove("WithCountersType") {
        Some("P1P1") => returning
            .remove("WithCountersAmount")
            .unwrap_or("1")
            .parse()
            .map_err(|_| "invalid blink entry counters")?,
        None => 0,
        _ => return Err("unsupported blink entry counter type".into()),
    };
    let remembers_returned = match (
        returning.remove("RememberChanged"),
        returning.remove("ForgetOtherRemembered"),
    ) {
        (None, None) => false,
        (Some("True"), Some("True")) => true,
        _ => return Err("unsupported blink return memory".into()),
    };
    let mut following = next(&mut returning)?;
    done(&returning)?;
    let mut cleanup = false;
    let mut follow_up = FollowUp::None;
    let mut draw = None;
    while let Some(mut action) = following {
        action.remove("StackDescription");
        let op = take(&mut action, "DB")?;
        following = next(&mut action)?;
        match op {
            "Cleanup" if !cleanup => {
                expect(&mut action, "ClearRemembered", "True")?;
                cleanup = true;
            }
            "Draw" if draw.is_none() && follow_up == FollowUp::None => {
                let amount = action
                    .remove("NumCards")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "variable blink draw count")?;
                match action.remove("Defined") {
                    None | Some("You") => {}
                    _ => return Err("unsupported blink draw player".into()),
                }
                if let Some(valid) = action.remove("ConditionPresent") {
                    expect(&mut action, "ConditionDefined", "Remembered")?;
                    if cleanup || !remembers_returned || !battlefield_filter_supported(valid) {
                        return Err("unsupported blink draw condition".into());
                    }
                    follow_up = FollowUp::DrawIfReturned { valid, amount };
                } else {
                    draw = Some(ModeAction::Draw(amount));
                }
            }
            "PutCounter" if !cleanup && draw.is_none() && follow_up == FollowUp::None => {
                expect(&mut action, "Defined", "Remembered")?;
                expect(&mut action, "CounterType", "P1P1")?;
                let amount = take(&mut action, "CounterNum")?
                    .parse()
                    .map_err(|_| "variable blink counter count")?;
                let valid = vars
                    .get(take(&mut action, "ConditionCheckSVar")?)
                    .and_then(|text| text.strip_prefix("Remembered$Valid "))
                    .filter(|valid| battlefield_filter_supported(valid))
                    .ok_or("unsupported blink counter condition")?;
                if maximum != 1 {
                    return Err("unsupported group counter condition".into());
                }
                follow_up = FollowUp::ConditionalCounters { valid, amount };
            }
            "Pump" if !cleanup && draw.is_none() && follow_up == FollowUp::None => {
                expect(&mut action, "Defined", "Remembered")?;
                expect(&mut action, "KW", "First Strike")?;
                follow_up = FollowUp::FirstStrike;
            }
            "Branch" if !cleanup && draw.is_none() && follow_up == FollowUp::None => {
                if maximum != 1
                    || following.is_some()
                    || vars.get(take(&mut action, "BranchConditionSVar")?)
                        != Some(&"Remembered$Valid Creature.YouCtrl")
                {
                    return Err("unsupported blink branch condition".into());
                }
                let mut counters = fields(
                    vars.get(take(&mut action, "TrueSubAbility")?)
                        .ok_or("missing blink counter branch")?,
                )?;
                let mut tap = fields(
                    vars.get(take(&mut action, "FalseSubAbility")?)
                        .ok_or("missing blink tap branch")?,
                )?;
                expect(&mut counters, "DB", "PutCounter")?;
                expect(&mut counters, "Defined", "Remembered")?;
                expect(&mut counters, "CounterType", "P1P1")?;
                let amount = take(&mut counters, "CounterNum")?
                    .parse()
                    .map_err(|_| "variable blink counter count")?;
                expect(&mut tap, "DB", "Tap")?;
                expect(&mut tap, "Defined", "Remembered")?;
                following = next(&mut counters)?;
                if following != next(&mut tap)? {
                    return Err("blink branches have different continuations".into());
                }
                done(&counters)?;
                done(&tap)?;
                follow_up = FollowUp::CountersOrTap(amount);
            }
            _ => return Err("unsupported blink follow-up".into()),
        }
        done(&action)?;
    }
    if !cleanup {
        return Err("missing blink cleanup".into());
    }
    let actions = std::iter::once(ModeAction::Blink(Return {
        under_caster,
        tapped,
        entry_counters,
        follow_up,
    }))
    .chain(draw)
    .collect();
    Ok(SpellChoiceSpec {
        entry_ability: false,
        damage_choice: None,
        costs: crate::game::modal::Costs::None,
        minimum: 1,
        count: 1,
        modes: vec![Mode {
            condition: EffectCondition::Always,
            cost: None,
            description: crate::ability::field(script, "SpellDescription").unwrap_or(""),
            target: ModeTarget::PermanentRange {
                valid,
                minimum,
                maximum,
            },
            actions,
            unique_from_previous: false,
        }],
        repeat: false,
        fixed_order: true,
    })
}

/// Both creatures are announced with the spell. Effects between the target clauses resolve in order.
fn creature_damage<'a>(
    root: &'a str,
    vars: &HashMap<&str, &'a str>,
    fight: bool,
) -> Result<SpellChoiceSpec<'a>, String> {
    let next = |f: &mut HashMap<&str, &'a str>| {
        fields(
            vars.get(take(f, "SubAbility")?)
                .ok_or("missing power damage subability")?,
        )
    };
    let mut source = fields(root)?;
    let op = take(&mut source, "SP")?;
    let has_logic = source.contains_key("AILogic");
    if !fight || has_logic {
        expect(
            &mut source,
            "AILogic",
            if fight { "Fight" } else { "PowerDmg" },
        )?;
    }
    let allied_target = match take(&mut source, "ValidTgts")? {
        "Creature.YouCtrl" => ModeTarget::OwnCreature,
        "Creature.YouCtrl+Green" if fight => ModeTarget::ColoredCreature {
            own: true,
            colors: 1 << crate::mana::Color::Green as u8,
        },
        _ => return Err("unsupported creature damage source target".into()),
    };
    let condition = match source.remove("ConditionPresent") {
        None => EffectCondition::Always,
        Some(kind)
            if fight
                && source.get("ConditionDefined") == Some(&"ThisTargetedCard")
                && (kind == "Legendary" || crate::game::animation::creature_type(kind)) =>
        {
            source.remove("ConditionDefined");
            EffectCondition::TargetType(kind)
        }
        Some(filter) if fight && filter.starts_with("Creature.YouCtrl+powerGE") => {
            expect(&mut source, "ConditionCompare", "GE1")?;
            let minimum = filter
                .trim_start_matches("Creature.YouCtrl+powerGE")
                .parse()
                .map_err(|_| "invalid minimum creature power")?;
            EffectCondition::ControlsPowerAtLeast(minimum)
        }
        _ => return Err("unsupported creature damage condition".into()),
    };
    source.remove("TgtPrompt");
    source.remove("ValidTgtsDesc");
    let source_description = source
        .remove("StackDescription")
        .or_else(|| crate::ability::field(root, "SpellDescription"))
        .unwrap_or("");
    let mut effects = Vec::new();
    match op {
        "Pump" => {
            let mut amount = |k| {
                source
                    .remove(k)
                    .unwrap_or("0")
                    .parse::<i16>()
                    .map_err(|_| "variable power damage pump")
            };
            let (p, t) = (amount("NumAtt")?, amount("NumDef")?);
            if p != 0 || t != 0 {
                effects.push(ModeAction::Pump(p, t));
            }
        }
        "PutCounter" => {
            expect(&mut source, "CounterType", "P1P1")?;
            effects.push(ModeAction::PutCounters(
                source
                    .remove("CounterNum")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "variable power damage counters")?,
            ));
        }
        _ => return Err("unsupported power damage source".into()),
    }
    let mut damage = next(&mut source)?;
    done(&source)?;
    if damage.get("CounterType") == Some(&"TICKET") {
        expect(&mut damage, "DB", "PutCounter")?;
        expect(&mut damage, "Defined", "You")?;
        expect(&mut damage, "CounterType", "TICKET")?;
        let amount = take(&mut damage, "CounterNum")?
            .parse()
            .map_err(|_| "invalid ticket count")?;
        let mut sticker = next(&mut damage)?;
        done(&damage)?;
        damage = next(&mut sticker)?;
        let put = super::stickers::placement(sticker)?;
        if put.choices == crate::game::stickers::Choices::Source {
            return Err("sticker spell requires a permanent recipient".into());
        }
        effects.push(ModeAction::TicketSticker(amount, put));
    }
    let damage_effect = if fight {
        expect(&mut damage, "DB", "Fight")?;
        expect(&mut damage, "Defined", "ParentTarget")?;
        ModeAction::FightFirstTarget
    } else {
        expect(&mut damage, "DB", "DealDamage")?;
        expect(&mut damage, "AILogic", "PowerDmg")?;
        expect(&mut damage, "DamageSource", "ParentTarget")?;
        let amount = take(&mut damage, "NumDmg")?;
        if amount != "ParentTargeted$CardPower"
            && vars.get(amount) != Some(&"ParentTargeted$CardPower")
        {
            return Err("unsupported source power".into());
        }
        ModeAction::DamageFromFirstTarget
    };
    damage.remove("TgtPrompt");
    damage.remove("ValidTgtsDesc");
    let recheck = if fight && damage.contains_key("AILogic") {
        expect(&mut damage, "AILogic", "Always")?;
        false
    } else {
        true
    };
    let damage_description = damage.remove("StackDescription").unwrap_or("");
    let distinct = match damage.remove("TargetUnique") {
        Some("True") => true,
        None | Some("False") => false,
        _ => return Err("invalid creature damage target uniqueness".into()),
    };
    let victim = match take(&mut damage, "ValidTgts")? {
        "Creature.YouDontCtrl" | "Creature.OppCtrl"
            if fight && damage.get("TargetMin") == Some(&"0") =>
        {
            expect(&mut damage, "TargetMin", "0")?;
            expect(&mut damage, "TargetMax", "1")?;
            ModeTarget::CreatureRange {
                minimum: 0,
                maximum: 1,
                opposing_only: true,
            }
        }
        "Creature.YouDontCtrl" | "Creature.OppCtrl" => ModeTarget::OpposingCreature,
        "Creature" if fight => ModeTarget::Creature { minimum_power: 0 },
        "Creature.OppCtrl+Green" if fight => ModeTarget::ColoredCreature {
            own: false,
            colors: 1 << crate::mana::Color::Green as u8,
        },
        "Creature.YouDontCtrl,Planeswalker.YouDontCtrl"
        | "Creature.OppCtrl,Planeswalker.OppCtrl"
            if !fight =>
        {
            ModeTarget::OpposingCreatureOrWalker
        }
        _ => return Err("unsupported power damage recipient".into()),
    };
    done(&damage)?;
    let (power, toughness) =
        effects
            .iter()
            .fold((0, 0), |(power, toughness), effect| match effect {
                ModeAction::Pump(p, t) => (power + i32::from(*p), toughness + i32::from(*t)),
                ModeAction::PutCounters(n) => (power + i32::from(*n), toughness + i32::from(*n)),
                _ => (power, toughness),
            });
    let damage_choice = if !fight {
        Some(DamageChoice::Power(power))
    } else {
        let setup = if has_logic {
            FightSetup::EvaluateFight { power, toughness }
        } else if op == "Pump" {
            FightSetup::CombatPump { power, toughness }
        } else {
            FightSetup::PutCounter
        };
        Some(DamageChoice::Fight { setup, recheck })
    };
    Ok(SpellChoiceSpec {
        entry_ability: false,
        damage_choice,
        costs: crate::game::modal::Costs::None,
        minimum: 2,
        count: 2,
        repeat: false,
        fixed_order: true,
        modes: vec![
            Mode {
                cost: None,
                description: source_description,
                target: allied_target,
                unique_from_previous: false,
                condition,
                actions: effects,
            },
            Mode {
                cost: None,
                description: damage_description,
                target: victim,
                unique_from_previous: distinct,
                condition: EffectCondition::Always,
                actions: vec![damage_effect],
            },
        ],
    })
}
