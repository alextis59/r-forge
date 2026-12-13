use super::{done, fields, take};
use crate::{
    game::{
        LibrarySelection, StatCounter,
        animation::creature_type,
        batch_entry::TargetPump,
        board_ability::{
            Ability, AbilityId, ActivationKind, ActivationLimit, ControlledGrant, DiscardCost,
            DrawMode, Effect, Filter, Requirement, SacrificeAmount, SacrificeMeasure, TapCost,
        },
    },
    mana::{Color, ManaCost},
};
use std::collections::HashMap;

pub(crate) fn filter(valid: &str) -> Result<Filter<'_>, String> {
    if matches!(
        valid,
        "Artifact.Other;Creature.Other" | "Creature.Other;Artifact.Other"
    ) {
        return Ok(Filter {
            kind: "Artifact,Creature",
            other: true,
            ..Default::default()
        });
    }
    if matches!(
        valid,
        "Enchantment.nonCreature,Artifact.nonCreature"
            | "Artifact.nonCreature,Enchantment.nonCreature"
    ) {
        return Ok(Filter {
            kind: "Artifact,Enchantment",
            excluded_type: Some("Creature"),
            ..Default::default()
        });
    }
    let opposing_types = match valid {
        "Artifact.OppCtrl,Enchantment.OppCtrl" => Some("Artifact,Enchantment"),
        "Creature.OppCtrl,Planeswalker.OppCtrl" => Some("Creature,Planeswalker"),
        _ => None,
    };
    if let Some(kind) = opposing_types {
        return Ok(Filter {
            kind,
            own: Some(false),
            ..Default::default()
        });
    }
    if matches!(
        valid,
        "Creature.attacking,Creature.blocking" | "Creature.blocking,Creature.attacking"
    ) {
        return Ok(Filter {
            kind: "Creature",
            attacking: true,
            blocking: true,
            ..Default::default()
        });
    }
    let (kind, qualifiers) = valid.split_once('.').unwrap_or((valid, ""));
    let kind = if kind == "Card" { "Permanent" } else { kind };
    if kind.contains(',') && !qualifiers.is_empty()
        || !kind.split(',').all(|t| {
            matches!(
                t,
                "Permanent"
                    | "Creature"
                    | "Artifact"
                    | "Land"
                    | "Enchantment"
                    | "Planeswalker"
                    | "Aura"
                    | "Equipment"
                    | "Desert"
            ) || creature_type(t)
                || crate::game::landwalk::condition(t).is_some_and(|mask| mask & 31 != 0)
        })
    {
        return Err(format!("unsupported permanent type {kind}"));
    }
    let mut f = Filter {
        kind,
        ..Default::default()
    };
    for q in qualifiers.split('+').filter(|s| !s.is_empty()) {
        match q {
            "YouCtrl" if f.own.is_none() => f.own = Some(true),
            "OppCtrl" | "YouDontCtrl" if f.own.is_none() => f.own = Some(false),
            q if f.name.is_none() && q.starts_with("named") && q.len() > "named".len() => {
                f.name = q.strip_prefix("named");
            }
            "nonBlack" => f.excluded_colors |= 1 << Color::Black as u8,
            "nonArtifact" | "nonCreature" | "nonLand" | "nonBasic" if f.excluded_type.is_none() => {
                f.excluded_type = Some(&q[3..])
            }
            "nonLegendary" => f.nonlegendary = true,
            "token" if f.token.is_none() => f.token = Some(true),
            "nonToken" | "!token" if f.token.is_none() => f.token = Some(false),
            "Legendary" if f.subtype.is_none() => f.subtype = Some(q),
            "StrictlyOther" | "Other" => f.other = true,
            "ThisTurnEntered" => f.entered = true,
            q if let Some(kind) = q
                .strip_prefix("stickeredWith ")
                .and_then(crate::sticker::Kind::parse)
                && f.sticker_kind.is_none() =>
            {
                f.sticker_kind = Some(kind)
            }
            "faceDown" => f.face_down = true,
            "attacking" => f.attacking = true,
            "blocking" => f.blocking = true,
            "Colorless" if f.color.is_none() => f.color = Some(0),
            "tapped" => f.tapped = Some(true),
            "untapped" => f.tapped = Some(false),
            "withFlying" => f.flying = Some(true),
            "withoutFlying" => f.flying = Some(false),
            "counters_GE1_P1P1" => f.has_plus_counter = true,
            q if q.starts_with("toughnessLE") => {
                f.max_toughness = Some(
                    q["toughnessLE".len()..]
                        .parse()
                        .map_err(|_| "variable toughness")?,
                )
            }
            q if q.starts_with("powerGE") => {
                f.min_power = Some(q["powerGE".len()..].parse().map_err(|_| "variable power")?);
            }
            q if q.starts_with("toughnessGE") => {
                f.min_toughness = Some(
                    q["toughnessGE".len()..]
                        .parse()
                        .map_err(|_| "variable toughness")?,
                );
            }
            q if let Some(maximum) = q.strip_prefix("cmcLE") => {
                f.max_mana_value = Some(
                    maximum
                        .parse()
                        .map_err(|_| "nonliteral maximum mana value")?,
                );
            }
            "White" | "Blue" | "Black" | "Red" | "Green" if f.color.is_none() => {
                let c = match q {
                    "White" => Color::White,
                    "Blue" => Color::Blue,
                    "Black" => Color::Black,
                    "Red" => Color::Red,
                    _ => Color::Green,
                };
                f.color = Some(1 << c as u8);
            }
            q if f.excluded_type.is_none()
                && let Some(kind) = q.strip_prefix("non").filter(|kind| creature_type(kind)) =>
            {
                f.excluded_type = Some(kind);
            }
            q if f.subtype.is_none() && (q == "Artifact" || creature_type(q)) => {
                f.subtype = Some(q)
            }
            _ => return Err(format!("unsupported group qualifier {q}")),
        }
    }
    Ok(f)
}

pub(crate) fn counter_animation<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    super::expect(&mut f, "CounterType", "P1P1")?;
    let amount = take(&mut f, "CounterNum")?
        .parse()
        .map_err(|_| "invalid land counter count")?;
    let mut animation = fields(
        vars.get(take(&mut f, "SubAbility")?)
            .ok_or("missing land animation")?,
    )?;
    for (key, value) in [
        ("DB", "Animate"),
        ("Defined", "ParentTarget"),
        ("Power", "0"),
        ("Toughness", "0"),
        ("Keywords", "Haste"),
        ("Duration", "Permanent"),
    ] {
        super::expect(&mut animation, key, value)?;
    }
    let types = take(&mut animation, "Types")?;
    if !types
        .strip_prefix("Creature,")
        .is_some_and(crate::game::animation::creature_type)
    {
        return Err("unsupported land creature type".into());
    }
    done(&animation)?;
    compile_fields(
        line,
        f,
        Some(Effect::AnimateLandWithCounters { amount, types }),
    )
}

pub(crate) fn compile(line: &str) -> Result<Ability<'_>, String> {
    compile_fields(line, fields(line)?, None)
}

pub(crate) fn equipment_grant<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut rule = fields(line)?;
    super::expect(&mut rule, "Mode", "Continuous")?;
    super::expect(&mut rule, "AffectedDefined", "Equipped")?;
    let ability = vars
        .get(take(&mut rule, "AddAbility")?)
        .ok_or("missing ability granted by Equipment")?;
    rule.remove("Description");
    super::done(&rule)?;
    compile(ability)
}

pub(crate) fn controlled_grant<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<ControlledGrant<'a>, String> {
    let mut f = fields(line)?;
    super::expect(&mut f, "Mode", "Continuous")?;
    let filter = filter(take(&mut f, "Affected")?)?;
    if filter.own != Some(true) {
        return Err("unsupported granted ability recipient".into());
    }
    let key = take(&mut f, "AddAbility")?;
    let action = vars.get(key).ok_or("missing granted ability")?;
    f.remove("Description");
    done(&f)?;
    Ok(ControlledGrant {
        filter,
        ability: special_activation(action, vars)
            .or_else(|_| compile(action))?
            .into(),
    })
}

pub(crate) fn blink<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut action = fields(line)?;
    super::expect(&mut action, "RememberTargets", "True")?;
    let mut returning = fields(
        vars.get(take(&mut action, "SubAbility")?)
            .ok_or("missing blink return")?,
    )?;
    for (field, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "Remembered"),
        ("Destination", "Battlefield"),
    ] {
        super::expect(&mut returning, field, value)?;
    }
    if !matches!(take(&mut returning, "Origin")?, "All" | "Exile") {
        return Err("unsupported blink return origin".into());
    }
    let mut cleanup = fields(
        vars.get(take(&mut returning, "SubAbility")?)
            .ok_or("missing blink cleanup")?,
    )?;
    done(&returning)?;
    super::expect(&mut cleanup, "DB", "Cleanup")?;
    super::expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    compile_fields(line, action, Some(Effect::Blink))
}

pub(crate) enum ClassGrant<'a> {
    PlayTopAfterSpell,
    SpellCost(crate::game::spell_cost::Rule<'a>),
}

pub(crate) fn class_level<'a>(
    keyword: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<(u8, Ability<'a>, ClassGrant<'a>), String> {
    let mut parts = keyword.splitn(4, ':');
    parts.next();
    let level: u8 = parts
        .next()
        .and_then(|n| n.parse().ok())
        .filter(|&n| n > 1)
        .ok_or("invalid Class level")?;
    let cost = parts.next().ok_or("missing Class level cost")?;
    cost.parse::<ManaCost>()?;
    let mut grant = fields(parts.next().ok_or("missing Class level grant")?)?;
    let reference = take(&mut grant, "AddStaticAbility")?;
    done(&grant)?;
    let line = vars.get(reference).ok_or("missing Class static ability")?;
    let grant = if crate::ability::field(line, "Mode") == Some("ReduceCost") {
        let mut rule = super::spell_cost_rule(line, vars)?;
        rule.minimum_class_level = level;
        ClassGrant::SpellCost(rule)
    } else {
        let mut effect = fields(line)?;
        for (key, value) in [
            ("Mode", "Continuous"),
            ("Affected", "Card.TopLibrary+YouCtrl"),
            ("AffectedZone", "Library"),
            ("MayPlay", "True"),
        ] {
            super::expect(&mut effect, key, value)?;
        }
        let check = take(&mut effect, "CheckSVar")?;
        if vars.get(check) != Some(&"Count$ThisTurnCast_Card.YouCtrl") {
            return Err("unsupported Class top play condition".into());
        }
        effect.remove("Description");
        done(&effect)?;
        ClassGrant::PlayTopAfterSpell
    };
    let mut activation = compile_fields(
        "",
        std::collections::HashMap::from([
            ("AB", "ClassLevelUp"),
            ("Cost", cost),
            ("SorcerySpeed", "True"),
        ]),
        Some(Effect::ClassLevelUp(level)),
    )?;
    activation.description = match level {
        2 => "Level 2",
        3 => "Level 3",
        _ => "Gain the next Class level",
    };
    Ok((level, activation, grant))
}

fn sacrifice_amount(expression: &str) -> Result<SacrificeAmount, String> {
    let (expression, bonus) = match expression.split_once("/Plus.") {
        Some((measure, bonus)) => (
            measure,
            bonus
                .parse()
                .map_err(|_| "invalid sacrificed characteristic bonus")?,
        ),
        None => (expression, 0),
    };
    let measure = match expression {
        "Sacrificed$CardPower" => SacrificeMeasure::Power,
        "Sacrificed$CardToughness" => SacrificeMeasure::Toughness,
        "Sacrificed$CardManaCost" => SacrificeMeasure::ManaValue,
        _ => return Err("unsupported sacrificed characteristic".into()),
    };
    Ok(SacrificeAmount {
        measure,
        bonus,
        paid: None,
    })
}

pub(crate) fn special_activation<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    let sticker_timing = f.get("AILogic") == Some(&"AtOppEOT");
    let effect = match f.get("AB").copied() {
        Some("ChooseCard") if f.get("ChoiceZone") == Some(&"Exile") => {
            play_chosen_exile(&mut f, vars)?
        }
        Some("MustBlock") => Effect::MustBlockSource,
        Some("PumpAll") if f.get("ValidCards") == Some(&"Creature.attacking") => {
            let amount = take(&mut f, "NumAtt")?.trim_start_matches('+');
            if vars.get(amount) != Some(&"Count$CardPower")
                || f.remove("NumDef").is_some_and(|n| n != "0")
            {
                return Err("unsupported source-power boost to attackers".into());
            }
            Effect::PumpAttackersForSourcePower
        }
        Some("DealDamage")
            if f.get("NumDmg")
                .and_then(|key| vars.get(key))
                .is_some_and(|expr| expr.starts_with("Sacrificed$")) =>
        {
            let amount = sacrifice_amount(vars[take(&mut f, "NumDmg")?])?;
            f.remove("PrecostDesc");
            Effect::DamageFromSacrifice {
                amount,
                any_target: f.get("ValidTgts") == Some(&"Any"),
            }
        }
        Some("DealDamage") if f.get("ValidTgts") == Some(&"Creature.attacking+withoutFlying") => {
            let mut pump = fields(
                vars.get(take(&mut f, "SubAbility")?)
                    .ok_or("missing source pump after damage")?,
            )?;
            super::expect(&mut pump, "DB", "Pump")?;
            super::expect(&mut pump, "Defined", "Self")?;
            let power = pump
                .remove("NumAtt")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "nonliteral source power")?;
            let toughness = pump
                .remove("NumDef")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "nonliteral source toughness")?;
            done(&pump)?;
            let damage = take(&mut f, "NumDmg")?
                .parse()
                .map_err(|_| "nonliteral damage amount")?;
            Effect::DamageThenPumpSource {
                damage,
                power,
                toughness,
            }
        }
        Some("PeekAndReveal") if f.get("RememberPeeked") == Some(&"True") => {
            cast_from_library_window(&mut f, vars)?
        }
        Some(api @ ("GainLife" | "LoseLife"))
            if f.get("LifeAmount")
                .and_then(|key| vars.get(key))
                .is_some_and(|expr| expr.starts_with("Sacrificed$")) =>
        {
            let amount = sacrifice_amount(vars[take(&mut f, "LifeAmount")?])?;
            if api == "LoseLife" {
                Effect::LoseLifeFromSacrifice(amount)
            } else {
                let draw = if let Some(key) = f.remove("SubAbility") {
                    let mut draw = fields(vars.get(key).ok_or("missing draw after life gain")?)?;
                    super::expect(&mut draw, "DB", "Draw")?;
                    if draw
                        .remove("Defined")
                        .is_some_and(|recipient| recipient != "You")
                    {
                        return Err("unsupported draw recipient after life gain".into());
                    }
                    let count = draw
                        .remove("NumCards")
                        .unwrap_or("1")
                        .parse()
                        .map_err(|_| "nonliteral draw count after life gain")?;
                    done(&draw)?;
                    count
                } else {
                    0
                };
                Effect::GainLifeFromSacrifice { amount, draw }
            }
        }
        Some("GainLife") if f.contains_key("SubAbility") => {
            let next = take(&mut f, "SubAbility")?;
            let energy = super::counters::player_energy(fields(
                vars.get(next)
                    .ok_or("missing energy effect after life gain")?,
            )?)?;
            let life = take(&mut f, "LifeAmount")?
                .parse()
                .map_err(|_| "invalid life gain amount")?;
            Effect::GainLifeAndEnergy { life, energy }
        }
        Some("Play") if f.get("ValidZone") == Some(&"Sideboard") => {
            for (key, value) in [
                ("ValidZone", "Sideboard"),
                ("WithoutManaCost", "True"),
                ("Amount", "All"),
                ("Controller", "You"),
                ("Optional", "True"),
            ] {
                super::expect(&mut f, key, value)?;
            }
            let valid = take(&mut f, "Valid")?
                .strip_suffix("+YouOwn")
                .filter(|v| !v.contains(',') && crate::game::validity::library_filter_supported(v))
                .ok_or("unsupported sideboard spell filter")?;
            Effect::CastSideboardSpells(valid)
        }
        Some("Play") => {
            for (key, value) in [
                ("Valid", "Card.IsImprinted+ExiledWithSource"),
                ("ValidZone", "Exile"),
                ("Amount", "All"),
                ("WithoutManaCost", "True"),
                ("ValidSA", "Spell"),
                ("Optional", "True"),
                ("CopyCard", "True"),
            ] {
                super::expect(&mut f, key, value)?;
            }
            Effect::CopyImprinted
        }
        Some("Effect") if f.get("ValidTgts") == Some(&"Player") => {
            super::dice::choose_extra_die(&mut f, vars)?;
            Effect::ChooseIgnoredDie
        }
        Some("Effect") => {
            for (field, value) in [
                ("RememberObjects", "ThisTargetedCard"),
                ("ForgetOnMoved", "Battlefield"),
                ("Duration", "UntilHostLeavesPlayOrEOT"),
            ] {
                super::expect(&mut f, field, value)?;
            }
            if f.get("ValidTgts") != Some(&"Creature") {
                return Err("unsupported cannot-block target".into());
            }
            let key = take(&mut f, "StaticAbilities")?;
            let mut effect = fields(vars.get(key).ok_or("missing blocking restriction")?)?;
            for (field, value) in [
                ("Mode", "CantBlockBy"),
                ("ValidAttacker", "Creature.EffectSource"),
                ("ValidBlocker", "Creature.IsRemembered"),
            ] {
                super::expect(&mut effect, field, value)?;
            }
            effect.remove("Description");
            done(&effect)?;
            Effect::CannotBlockSource
        }
        Some("Seek") => {
            let rule = super::seek::rule(&mut f, vars)?;
            if rule.count == crate::game::seek::Count::PaidX {
                return Err("unsupported variable seek activation".into());
            }
            Effect::Seek(rule)
        }
        Some("ChangeZone") if f.get("PlayerTurn") == Some(&"True") => {
            for (key, value) in [
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ChangeType", "Card"),
                ("ChangeNum", "1"),
                ("PlayerTurn", "True"),
            ] {
                super::expect(&mut f, key, value)?;
            }
            let mut child = take(&mut f, "SubAbility")?;
            for (params, has_child) in [
                (
                    &[("DB", "ChoosePlayer"), ("Choices", "Player.Opponent")][..],
                    true,
                ),
                (
                    &[
                        ("DB", "GainControl"),
                        ("Defined", "Self"),
                        ("NewController", "ChosenPlayer"),
                    ][..],
                    true,
                ),
                (
                    &[("DB", "Cleanup"), ("ClearChosenPlayer", "True")][..],
                    false,
                ),
            ] {
                let mut action = fields(vars.get(child).ok_or("missing ability follow-up")?)?;
                for &(key, value) in params {
                    super::expect(&mut action, key, value)?;
                }
                if has_child {
                    child = take(&mut action, "SubAbility")?;
                }
                done(&action)?;
            }
            Effect::TutorThenGiveSource
        }
        Some("ChangeZoneAll") if matches!(f.get("ValidTgts"), Some(&"Player" | &"Opponent")) => {
            let next = f.remove("SubAbility");
            Effect::ExilePlayerGraveyard(super::graveyard_play::player_graveyard_exile(
                &mut f, next, vars,
            )?)
        }
        Some("ChangeZoneAll") if f.get("ChangeType") == Some(&"Card.OppOwn") => {
            super::expect(&mut f, "ChangeType", "Card.OppOwn")?;
            super::expect(&mut f, "Origin", "Graveyard")?;
            super::expect(&mut f, "Destination", "Exile")?;
            if f.contains_key("AILogic") {
                super::expect(&mut f, "AILogic", "Curse")?;
            }
            Effect::ExileOpponentsGraveyards
        }
        Some("RollDice") => {
            f.remove("PrecostDesc");
            let follow_up = f.remove("SubAbility");
            let plan = super::dice::plan(&mut f, follow_up, vars, true)?;
            if plan.count == crate::game::dice::RollCount::PaidX {
                return Err("unsupported variable dice activation".into());
            }
            Effect::RollDice(plan.into())
        }
        Some("FlipCoin") => Effect::FlipCoin(super::phase_trigger::coin_plan(&mut f, vars)?.into()),
        Some("Branch") => {
            if f.contains_key("Defined") {
                super::expect(&mut f, "Defined", "Self")?;
            }
            let check = take(&mut f, "BranchConditionSVar")?;
            if vars.get(check).copied() != Some("Count$TotalManaSpent Treasure") {
                return Err("unsupported mana branch condition".into());
            }
            let condition = super::treasure_spent_condition(
                f.remove("BranchConditionSVarCompare").unwrap_or("GE1"),
            )?;
            let mut yes = fields(
                vars.get(take(&mut f, "TrueSubAbility")?)
                    .ok_or("missing mana branch effect")?,
            )?;
            for (key, value) in [
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", "P1P1"),
            ] {
                super::expect(&mut yes, key, value)?;
            }
            let amount = yes
                .remove("CounterNum")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "invalid mana branch counter amount")?;
            done(&yes)?;
            let mut no = fields(
                vars.get(take(&mut f, "FalseSubAbility")?)
                    .ok_or("missing mana branch alternate effect")?,
            )?;
            super::expect(&mut no, "DB", "Pump")?;
            super::expect(&mut no, "Defined", "Self")?;
            let mut pump = crate::game::batch_entry::TargetPump::default();
            super::entry_pump_values(&mut no, &mut pump)?;
            done(&no)?;
            Effect::ManaBranch(
                crate::game::board_ability::ManaBranch {
                    condition,
                    when_true: Effect::Counters(StatCounter::Plus, amount),
                    when_false: Effect::PumpWithKeywords(pump),
                }
                .into(),
            )
        }
        Some("Pump")
            if f.get("AIManaPref") == Some(&"Treasure") && f.contains_key("SubAbility") =>
        {
            f.remove("AIManaPref");
            let mut bonus = fields(
                vars.get(take(&mut f, "SubAbility")?)
                    .ok_or("missing mana pump bonus")?,
            )?;
            super::expect(&mut bonus, "DB", "Pump")?;
            super::expect(&mut bonus, "Defined", "ParentTarget")?;
            let check = take(&mut bonus, "ConditionCheckSVar")?;
            if vars.get(check).copied() != Some("Count$TotalManaSpent Treasure") {
                return Err("unsupported activated pump condition".into());
            }
            let condition = super::treasure_spent_condition(
                bonus.remove("ConditionSVarCompare").unwrap_or("GE1"),
            )?;
            let mut pump = crate::game::batch_entry::TargetPump::default();
            super::entry_pump_values(&mut bonus, &mut pump)?;
            done(&bonus)?;
            let mut rule = compile_fields(line, f, None)?;
            let Effect::Pump(power, toughness) = rule.effect else {
                return Err("unsupported pump before mana bonus".into());
            };
            if rule.target_count != 1 {
                return Err("mana pump bonus requires a single target".into());
            }
            pump.power = i16::try_from(i32::from(pump.power).saturating_add(power))
                .map_err(|_| "mana pump power out of range")?;
            pump.toughness = i16::try_from(i32::from(pump.toughness).saturating_add(toughness))
                .map_err(|_| "mana pump toughness out of range")?;
            rule.effect = Effect::ManaBranch(
                crate::game::board_ability::ManaBranch {
                    condition,
                    when_true: Effect::PumpWithKeywords(pump),
                    when_false: Effect::Pump(power, toughness),
                }
                .into(),
            );
            return Ok(rule);
        }
        Some("Pump") if f.get("ValidTgts") == Some(&"Creature.YouCtrl+stickeredWith PT+Other") => {
            let key = take(&mut f, "SubAbility")?;
            let mut action = fields(vars.get(key).ok_or("missing blocking requirement")?)?;
            super::expect(&mut action, "DB", "MustBlock")?;
            super::expect(&mut action, "DefinedAttacker", "ParentTarget")?;
            let target = take(&mut action, "ValidTgts")?;
            super::expect(
                &mut action,
                "TgtPrompt",
                "Select target creature you don't control",
            )?;
            done(&action)?;
            Effect::MustBlock(filter(target)?)
        }
        Some("PutSticker") => {
            let cost = take(&mut f, "Cost")?;
            f.remove("AILogic");
            f.remove("AB");
            let mut action = std::mem::replace(
                &mut f,
                HashMap::from([("AB", "PutSticker"), ("Cost", cost)]),
            );
            action.insert("DB", "PutSticker");
            Effect::Sticker(super::stickers::placement(action)?, 0)
        }
        Some("PutCounter") if f.get("CounterType") == Some(&"TICKET") => {
            super::expect(&mut f, "Defined", "You")?;
            super::expect(&mut f, "CounterType", "TICKET")?;
            let n = take(&mut f, "CounterNum")?
                .parse()
                .map_err(|_| "invalid activated ticket count")?;
            let key = take(&mut f, "SubAbility")?;
            let follow_up = fields(vars.get(key).ok_or("missing activated sticker effect")?)?;
            Effect::Sticker(super::stickers::placement(follow_up)?, n)
        }
        Some("Token") => {
            let tokens = super::token_effect(&mut f, vars)?;
            if tokens.opponent || !matches!(tokens.count, crate::game::TokenCount::Fixed(_)) {
                return Err("unsupported activated token creation".into());
            }
            let life = if let Some(key) = f.remove("SubAbility") {
                let mut follow = fields(vars.get(key).ok_or("missing token follow-up")?)?;
                super::expect(&mut follow, "DB", "GainLife")?;
                super::expect(&mut follow, "Defined", "You")?;
                let life = take(&mut follow, "LifeAmount")?
                    .parse()
                    .map_err(|_| "variable life gain after token creation")?;
                done(&follow)?;
                life
            } else {
                0
            };
            Effect::CreateTokens { tokens, life }
        }
        Some("Untap") => {
            super::expect(&mut f, "Defined", "Self")?;
            let key = take(&mut f, "SubAbility")?;
            let mut action = fields(vars.get(key).ok_or("missing counters after untapping")?)?;
            for (field, value) in [
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", "P1P1"),
            ] {
                super::expect(&mut action, field, value)?;
            }
            let amount = take(&mut action, "CounterNum")?
                .parse()
                .map_err(|_| "variable untap counter count")?;
            done(&action)?;
            Effect::UntapAndCounters(amount)
        }
        Some("Shuffle") => {
            super::expect(&mut f, "Defined", "You")?;
            let get = |key| fields(vars.get(key).ok_or("missing shuffle and exile clause")?);
            let mut dig = get(take(&mut f, "SubAbility")?)?;
            for (field, value) in [
                ("DB", "Dig"),
                ("Defined", "You"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
            ] {
                super::expect(&mut dig, field, value)?;
            }
            let mut effect = get(take(&mut dig, "SubAbility")?)?;
            done(&dig)?;
            for (field, value) in [
                ("DB", "Effect"),
                ("RememberObjects", "RememberedCard"),
                ("ExileOnMoved", "Exile"),
            ] {
                super::expect(&mut effect, field, value)?;
            }
            let mut permission = get(take(&mut effect, "StaticAbilities")?)?;
            for (field, value) in [
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
                ("MayPlayWithoutManaCost", "True"),
            ] {
                super::expect(&mut permission, field, value)?;
            }
            permission.remove("Description");
            done(&permission)?;
            let mut cleanup = get(take(&mut effect, "SubAbility")?)?;
            done(&effect)?;
            super::expect(&mut cleanup, "DB", "Cleanup")?;
            super::expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&cleanup)?;
            Effect::ShuffleExileFree
        }
        Some("Dig") => {
            for (field, value) in [
                ("Defined", "You"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
            ] {
                super::expect(&mut f, field, value)?;
            }
            let count = take(&mut f, "DigNum")?
                .parse()
                .map_err(|_| "variable activated top exile count")?;
            let get = |key| fields(vars.get(key).ok_or("missing activated exile subability")?);
            let mut effect = get(take(&mut f, "SubAbility")?)?;
            for (field, value) in [("DB", "Effect"), ("RememberObjects", "Remembered")] {
                super::expect(&mut effect, field, value)?;
            }
            match (
                effect.remove("ForgetOnMoved"),
                effect.remove("ExileOnMoved"),
            ) {
                (Some("Exile"), None) | (None, Some("Exile")) => {}
                _ => return Err("unsupported activated exile permission cleanup".into()),
            }
            if effect
                .remove("Duration")
                .is_some_and(|duration| duration != "EndOfTurn")
            {
                return Err("unsupported activated exile duration".into());
            }
            let mut permission = get(take(&mut effect, "StaticAbilities")?)?;
            for (field, value) in [
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
            ] {
                super::expect(&mut permission, field, value)?;
            }
            permission.remove("Description");
            done(&permission)?;
            let mut cleanup = get(take(&mut effect, "SubAbility")?)?;
            done(&effect)?;
            super::expect(&mut cleanup, "DB", "Cleanup")?;
            super::expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&cleanup)?;
            Effect::PlayTopFromExile(count)
        }
        _ => return compile_fields(line, f, None),
    };
    let opponent_end_step =
        sticker_timing && matches!(effect, Effect::Sticker(..) | Effect::RollDice(_));
    let mut rule = compile_fields(line, f, Some(effect))?;
    rule.opponent_end_step = opponent_end_step;
    if rule.effect == Effect::TutorThenGiveSource {
        rule.requirement = Requirement::OwnTurn;
    }
    Ok(rule)
}

fn play_chosen_exile<'a>(
    fields: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Effect<'a>, String> {
    use super::expect;
    for (key, value) in [
        ("Defined", "You"),
        ("ChoiceZone", "Exile"),
        ("Mandatory", "True"),
        ("Amount", "1"),
        ("AILogic", "AtLeast1"),
    ] {
        expect(fields, key, value)?;
    }
    fields.remove("ChoiceTitle");
    let minimum = take(fields, "Choices")?
        .strip_prefix("Card.OppOwn+counters_GE")
        .and_then(|v| v.strip_suffix("_VOID"))
        .and_then(|n| n.parse().ok())
        .filter(|&n| n > 0)
        .ok_or("unsupported choice of an exiled card with counters")?;
    let mut effect = fields_for_var(take(fields, "SubAbility")?, vars)?;
    for (key, value) in [
        ("DB", "Effect"),
        ("RememberObjects", "ChosenCard"),
        ("ForgetOnMoved", "Exile"),
    ] {
        expect(&mut effect, key, value)?;
    }
    let mut permission = fields_for_var(take(&mut effect, "StaticAbilities")?, vars)?;
    done(&effect)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("MayPlay", "True"),
        ("MayPlayWithoutManaCost", "True"),
        ("Affected", "Card.IsRemembered"),
        ("AffectedZone", "Exile"),
    ] {
        expect(&mut permission, key, value)?;
    }
    permission.remove("Description");
    done(&permission)?;
    Ok(Effect::PlayVoidExile(minimum))
}

fn fields_for_var<'a>(
    key: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<HashMap<&'a str, &'a str>, String> {
    fields(vars.get(key).ok_or("missing exile choice follow-up")?)
}

fn cast_from_library_window<'a>(
    fields: &mut std::collections::HashMap<&str, &'a str>,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Effect<'a>, String> {
    use super::{expect, fields as parse};
    for (key, value) in [
        ("Defined", "You"),
        ("NoReveal", "True"),
        ("RememberPeeked", "True"),
    ] {
        expect(fields, key, value)?;
    }
    let look = take(fields, "PeekAmount")?
        .parse()
        .map_err(|_| "invalid library window size")?;
    let get = |key| parse(vars.get(key).ok_or("missing library cast subability")?);
    let mut play = get(take(fields, "SubAbility")?)?;
    for (key, value) in [
        ("DB", "Play"),
        ("ValidZone", "Library"),
        ("Valid", "Card.IsRemembered"),
        ("ValidSA", "Spell"),
        ("Controller", "You"),
        ("WithoutManaCost", "True"),
        ("Optional", "True"),
        ("Amount", "1"),
        ("ForgetPlayed", "True"),
    ] {
        expect(&mut play, key, value)?;
    }
    let mut bottom = get(take(&mut play, "SubAbility")?)?;
    done(&play)?;
    for (key, value) in [
        ("DB", "ChangeZoneAll"),
        ("ChangeType", "Card.IsRemembered"),
        ("Origin", "Library"),
        ("Destination", "Library"),
        ("LibraryPosition", "-1"),
        ("RandomOrder", "True"),
    ] {
        expect(&mut bottom, key, value)?;
    }
    let mut cleanup = get(take(&mut bottom, "SubAbility")?)?;
    done(&bottom)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(Effect::CastFromLibraryWindow(look))
}

pub(crate) fn return_draw_exile<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    for (field, value) in [
        ("ChangeType", "Card.ExiledWithSource"),
        ("Origin", "Exile"),
        ("Destination", "Hand"),
        ("RememberChanged", "True"),
    ] {
        super::expect(&mut f, field, value)?;
    }
    let mut loss = super::draw_exile::tail(&mut f, "SubAbility", vars)?;
    super::expect(&mut loss, "DB", "LoseLife")?;
    super::expect(&mut loss, "Defined", "You")?;
    if vars.get(take(&mut loss, "LifeAmount")?) != Some(&"Remembered$Amount") {
        return Err("unsupported life loss after returning linked exile".into());
    }
    let mut cleanup = super::draw_exile::tail(&mut loss, "SubAbility", vars)?;
    super::expect(&mut cleanup, "DB", "Cleanup")?;
    super::expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    done(&loss)?;
    compile_fields(line, f, Some(Effect::ReturnDrawExile))
}

pub(crate) fn indestructible_then_tap<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    super::expect(&mut f, "KW", "Indestructible")?;
    let mut tap = fields(
        vars.get(take(&mut f, "SubAbility")?)
            .ok_or("missing tap effect")?,
    )?;
    super::expect(&mut tap, "DB", "Tap")?;
    super::expect(&mut tap, "Defined", "Self")?;
    done(&tap)?;
    compile_fields(line, f, Some(Effect::IndestructibleThenTap))
}

pub(crate) fn library_activation<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    let api = *f.get("AB").ok_or("missing library activation API")?;
    let defined = f.remove("Defined").unwrap_or("You");
    let effect = match api {
        "Dig" if defined == "You" => Effect::LookForCard(super::optional_filtered_dig(&mut f)?),
        "ChangeZone" if defined == "You" => {
            Effect::LibraryTutor(super::matching_library_tutor(&mut f)?)
        }
        "Scry" | "Surveil" if defined == "You" => {
            let count = f
                .remove(if api == "Scry" { "ScryNum" } else { "Amount" })
                .unwrap_or("1")
                .parse::<u16>()
                .map_err(|_| "variable library selection")?;
            let selection = if api == "Scry" {
                LibrarySelection::Scry(count)
            } else {
                LibrarySelection::Surveil(count)
            };
            let damage_to_creatures = if let Some(key) = f.remove("SubAbility") {
                let mut damage = fields(vars.get(key).ok_or("missing linked selection damage")?)?;
                super::expect(&mut damage, "DB", "DamageAll")?;
                super::expect(&mut damage, "ValidCards", "Creature")?;
                let count = take(&mut damage, "NumDmg")?
                    .parse()
                    .map_err(|_| "variable damage after selection")?;
                done(&damage)?;
                Some(count)
            } else {
                None
            };
            Effect::SelectLibrary {
                selection,
                damage_to_creatures,
            }
        }
        "Draw" => {
            let amount = f.remove("NumCards").unwrap_or("1");
            let mode = match (defined, f.remove("SubAbility")) {
                ("You", None) => DrawMode::Controller,
                ("Player", None) => DrawMode::Everyone,
                ("You" | "Player", Some(key)) => {
                    let mut follow = fields(vars.get(key).ok_or("missing linked draw effect")?)?;
                    let mode = match take(&mut follow, "DB")? {
                        "Discard" => {
                            if defined == "Player" {
                                DrawMode::EveryoneDiscards(super::group_discard(&mut follow)?)
                            } else {
                                if follow.remove("Defined").is_some_and(|who| who != "You") {
                                    return Err(
                                        "unsupported discard recipient after drawing".into()
                                    );
                                }
                                super::expect(&mut follow, "Mode", "TgtChoose")?;
                                let discard = follow
                                    .remove("NumCards")
                                    .unwrap_or("1")
                                    .parse()
                                    .map_err(|_| "variable discard after drawing")?;
                                DrawMode::Discard(discard)
                            }
                        }
                        "LoseLife" if defined == "You" => {
                            if vars.get(take(&mut follow, "LifeAmount")?)
                                != Some(&"Count$ValidHand Card.YouOwn")
                            {
                                return Err("unsupported life loss after drawing".into());
                            }
                            follow.remove("StackDescription");
                            DrawMode::LoseLifeForHand
                        }
                        _ => return Err("unsupported linked draw effect".into()),
                    };
                    done(&follow)?;
                    mode
                }
                _ => return Err("unsupported activated draw recipient".into()),
            };
            if vars.get(amount) == Some(&"Sacrificed$CardPower") {
                let DrawMode::Discard(discard) = mode else {
                    return Err("expected discard after the sacrifice draw".into());
                };
                if f.get("Cost") != Some(&"Sac<1/Creature>") {
                    return Err("expected a single creature sacrifice cost".into());
                }
                Effect::DrawForSacrificedPower {
                    discard,
                    sacrificed: None,
                }
            } else {
                let count = amount
                    .parse::<u16>()
                    .map_err(|_| "variable activated draw")?;
                Effect::Draw { count, mode }
            }
        }
        _ => return Err("unsupported library activation".into()),
    };
    let requirement = match (
        f.remove("Activation"),
        f.remove("IsPresent"),
        f.remove("PresentZone"),
        f.remove("PresentCompare"),
    ) {
        (None, None, None, None) => Requirement::None,
        (Some("Blessing"), None, None, None) => Requirement::CityBlessing,
        (Some("Hellbent"), None, None, None) => Requirement::HandSize(0),
        (None, Some("Card.YouOwn"), Some("Hand"), Some(compare)) => Requirement::HandSize(
            compare
                .strip_prefix("EQ")
                .ok_or("expected an exact hand size")?
                .parse()
                .map_err(|_| "invalid required hand size")?,
        ),
        (None, Some(valid), None | Some("Battlefield"), compare) => {
            let filter = filter(valid)?;
            if filter.own != Some(true) {
                return Err("expected a controller's permanent condition".into());
            }
            let minimum = compare
                .unwrap_or("GE1")
                .strip_prefix("GE")
                .ok_or("unsupported controlled count comparison")?
                .parse()
                .map_err(|_| "invalid required permanent count")?;
            Requirement::Controls { filter, minimum }
        }
        _ => return Err("unsupported library activation requirement".into()),
    };
    let opponent_end_step = match f.remove("AILogic") {
        None => false,
        Some("AtOppEOT") => true,
        _ => return Err("unsupported library activation AI timing".into()),
    };
    let mut ability = compile_fields(line, f, Some(effect))?;
    ability.requirement = requirement;
    ability.opponent_end_step = opponent_end_step;
    Ok(ability)
}

pub(crate) fn sticker_outlast<'a>(keyword: &str, description: &'a str) -> Option<Ability<'a>> {
    let mana: ManaCost = keyword.strip_prefix("Outlast:")?.parse().ok()?;
    (mana.x_symbols == 0).then_some(Ability {
        target_count: 0,
        filter: Filter {
            self_only: true,
            ..Filter::default()
        },
        effect: Effect::Outlast,
        mana,
        life: 0,
        energy: 0,
        tap_cost: TapCost::Tap,
        tap_group: None,
        sorcery: true,
        opponent_end_step: false,
        requirement: Requirement::None,
        activation_limit: None,
        waterbend: false,
        sacrifice: false,
        sacrifice_group: None,
        discard: DiscardCost::None,
        remove_counters: None,
        add_counters: None,
        counter_transfer_margin: None,
        curse: false,
        description,
    })
}

pub(crate) fn choose_source<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    let rule = super::source_choice::compile(&mut f, vars)?;
    compile_fields(line, f, Some(Effect::ChooseSource(rule)))
}

pub(crate) fn draw_for_noted_types<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    let mut draw = fields(
        vars.get(take(&mut f, "SubAbility")?)
            .ok_or("missing linked draw")?,
    )?;
    super::expect(&mut draw, "DB", "Draw")?;
    if vars.get(take(&mut draw, "NumCards")?) != Some(&"Targeted$CardNumNotedTypes") {
        return Err("unsupported noted type count".into());
    }
    done(&draw)?;
    compile_fields(line, f, Some(Effect::DrawForNotedTypes))
}

pub(crate) fn draw_to_withdraw(
    trigger: &str,
    action: &str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<(), String> {
    let mut t = fields(trigger)?;
    super::expect(&mut t, "Mode", "Attacks")?;
    super::expect(&mut t, "ValidCard", "Card.Self")?;
    take(&mut t, "Execute")?;
    done(&t)?;
    let mut a = fields(action)?;
    for (key, value) in [
        ("DB", "Untap"),
        ("Defined", "Self"),
        ("UnlessCost", "Draw<1/Player.Activator>"),
        ("UnlessPayer", "DefendingPlayer"),
        ("UnlessSwitched", "True"),
        ("UnlessResolveSubs", "WhenPaid"),
    ] {
        super::expect(&mut a, key, value)?;
    }
    let mut next = fields(
        vars.get(take(&mut a, "SubAbility")?)
            .ok_or("missing combat removal")?,
    )?;
    done(&a)?;
    super::expect(&mut next, "DB", "RemoveFromCombat")?;
    super::expect(&mut next, "Defined", "Self")?;
    done(&next)
}

pub(crate) fn optional_attack_tap(trigger: &str, action: &str) -> Result<(), String> {
    let mut t = fields(trigger)?;
    super::expect(&mut t, "Mode", "Attacks")?;
    super::expect(&mut t, "ValidCard", "Card.Self")?;
    super::expect(&mut t, "OptionalDecider", "You")?;
    take(&mut t, "Execute")?;
    done(&t)?;
    let mut a = fields(action)?;
    super::expect(&mut a, "DB", "Tap")?;
    super::expect(&mut a, "ValidTgts", "Creature")?;
    a.remove("TgtPrompt");
    done(&a)
}

pub(crate) fn exert_extra_combat(
    line: &str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (key, value) in [
        ("Mode", "OptionalAttackCost"),
        ("ValidCard", "Card.Self"),
        ("IsPresent", "Creature.Self+notExertedThisTurn"),
        ("Cost", "Exert<1/CARDNAME>"),
    ] {
        super::expect(&mut rule, key, value)?;
    }
    rule.remove("Description");
    let trigger = take(&mut rule, "Trigger")?;
    done(&rule)?;
    let mut untap = fields(vars.get(trigger).ok_or("missing exert trigger")?)?;
    super::expect(&mut untap, "DB", "UntapAll")?;
    super::expect(&mut untap, "ValidCards", "Creature.YouCtrl+StrictlyOther")?;
    let extra = take(&mut untap, "SubAbility")?;
    done(&untap)?;
    let mut phase = fields(vars.get(extra).ok_or("missing additional combat effect")?)?;
    super::expect(&mut phase, "DB", "AddPhase")?;
    super::expect(&mut phase, "ExtraPhase", "Combat")?;
    super::expect(&mut phase, "AfterPhase", "EndCombat")?;
    done(&phase)
}

pub(crate) fn withdrawal(
    line: &str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<crate::game::Withdrawal, String> {
    use crate::game::Withdrawal;
    let mut trigger = fields(line)?;
    super::expect(&mut trigger, "Mode", "AttackerBlocked")?;
    super::expect(&mut trigger, "OptionalDecider", "You")?;
    if trigger
        .remove("TriggerZones")
        .is_some_and(|z| z != "Battlefield")
    {
        return Err("unsupported blocked trigger zone".into());
    }
    let scope = match take(&mut trigger, "ValidCard")? {
        "Card.Self" => Withdrawal::SelfOnly,
        "Creature.YouCtrl" => Withdrawal::ControlledAttackers,
        _ => return Err("unsupported blocked attacker".into()),
    };
    let mut untap = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing blocked untap")?,
    )?;
    done(&trigger)?;
    let mut remove = fields(
        vars.get(take(&mut untap, "SubAbility")?)
            .ok_or("missing combat removal")?,
    )?;
    super::expect(&mut untap, "DB", "Untap")?;
    super::expect(&mut remove, "DB", "RemoveFromCombat")?;
    for mut action in [untap, remove] {
        let who = action.remove("Defined").unwrap_or("Self");
        if who != "TriggeredAttackerLKICopy" && !(scope == Withdrawal::SelfOnly && who == "Self") {
            return Err("unsupported combat withdrawal recipient".into());
        }
        done(&action)?;
    }
    Ok(scope)
}

pub(crate) fn remove_from_combat<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    let untap = if let Some(key) = f.remove("SubAbility") {
        let mut next = fields(vars.get(key).ok_or("missing combat removal follow-up")?)?;
        super::expect(&mut next, "DB", "Untap")?;
        super::expect(&mut next, "Defined", "Targeted")?;
        done(&next)?;
        true
    } else {
        false
    };
    compile_fields(line, f, Some(Effect::RemoveFromCombat { untap }))
}

pub(crate) fn extra_combat<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    super::expect(&mut f, "ActivationPhases", "BeginCombat->EndCombat")?;
    let mut extra = fields(
        vars.get(take(&mut f, "SubAbility")?)
            .ok_or("missing extra phase")?,
    )?;
    super::expect(&mut extra, "DB", "AddPhase")?;
    super::expect(&mut extra, "ExtraPhase", "Combat")?;
    super::expect(&mut extra, "AfterPhase", "EndCombat")?;
    let mut pump = fields(
        vars.get(take(&mut extra, "SubAbility")?)
            .ok_or("missing attacker pump")?,
    )?;
    done(&extra)?;
    super::expect(&mut pump, "DB", "PumpAll")?;
    super::expect(&mut pump, "ValidCards", "Creature.attacking")?;
    super::expect(&mut pump, "KW", "Trample & Lifelink & Haste")?;
    done(&pump)?;
    if f.get("AB") != Some(&"UntapAll") || f.get("ValidCards") != Some(&"Creature.attacking") {
        return Err("unsupported extra combat activation".into());
    }
    compile_fields(line, f, Some(Effect::UntapAttackersExtraCombat))
}

pub(crate) fn meld<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
    primary: &'a str,
    partner: &'a str,
    back: &str,
) -> Result<(Ability<'a>, crate::game::meld::Pair<'a>), String> {
    let mut f = fields(line)?;
    for (key, value) in [
        ("Name", back),
        ("Primary", primary),
        ("Secondary", partner),
        ("ConditionPresent", "Card.Self+YouCtrl+YouOwn"),
    ] {
        super::expect(&mut f, key, value)?;
    }
    let kind = f.remove("SecondaryType").unwrap_or("Creature");
    if !matches!(kind, "Artifact" | "Creature" | "Land") {
        return Err("unsupported meld partner type".into());
    }
    let expected = format!(
        "Count$Valid {kind}.YouCtrl+YouOwn+named{}",
        partner.replace(',', ";")
    );
    if vars.get(take(&mut f, "ConditionCheckSVar")?) != Some(&expected.as_str()) {
        return Err("unsupported meld partner condition".into());
    }
    let sorcery = match f.remove("SorcerySpeed") {
        None => false,
        Some("True") => true,
        _ => return Err("invalid meld timing".into()),
    };
    let pair = crate::game::meld::Pair {
        primary,
        partner,
        partner_type: kind,
        minimum_graveyard_lands: 0,
    };
    Ok((
        compile_fields(line, f, Some(Effect::Meld { sorcery, pair }))?,
        pair,
    ))
}

fn counter_cost(raw: &str) -> Result<(StatCounter, u16), String> {
    let mut parts = raw.split('/');
    let count = parts
        .next()
        .and_then(|n| n.parse::<u16>().ok())
        .filter(|&n| n > 0)
        .ok_or("unsupported counter cost quantity")?;
    let kind = match parts.next() {
        Some("P1P1") => Some(StatCounter::Plus),
        Some("M1M1") => Some(StatCounter::Minus),
        Some("WISH") => Some(StatCounter::Wish),
        Some(name) => StatCounter::mana_counter(name),
        None => None,
    }
    .ok_or("unsupported counter cost type")?;
    if !matches!(parts.next(), None | Some("CARDNAME" | "NICKNAME")) || parts.next().is_some() {
        return Err("unsupported source of counter cost".into());
    }
    Ok((kind, count))
}

fn compile_fields<'a>(
    line: &'a str,
    mut f: std::collections::HashMap<&str, &'a str>,
    linked_effect: Option<Effect<'a>>,
) -> Result<Ability<'a>, String> {
    let api = take(&mut f, "AB")?;
    let activation_limit = activation_limit(line, &mut f)?;
    let enchanted = matches!(api, "Tap" | "Untap") && f.get("Defined") == Some(&"Enchanted");
    let gain_life = api == "GainLife" && f.get("Defined").is_none_or(|&who| who == "You");
    let sacrifice_life_loss = matches!(linked_effect, Some(Effect::LoseLifeFromSacrifice(_)));
    let meld = matches!(linked_effect, Some(Effect::Meld { .. }));
    let source_choice = matches!(linked_effect, Some(Effect::ChooseSource(_)));
    let linked_exile = linked_effect == Some(Effect::ReturnDrawExile);
    let player_graveyard_exile = matches!(linked_effect, Some(Effect::ExilePlayerGraveyard(_)));
    let sweep_players = api == "DamageAll" && f.get("ValidPlayers") == Some(&"Player");
    let sweep_opponents = api == "DealDamage" && f.get("Defined") == Some(&"Player.Opponent");
    let players_only = sweep_opponents || sweep_players && !f.contains_key("ValidCards");
    let untap_and_counters = matches!(linked_effect, Some(Effect::UntapAndCounters(_)));
    let damage_any = api == "DealDamage" && f.get("ValidTgts") == Some(&"Any");
    let choose_ignored_die = linked_effect == Some(Effect::ChooseIgnoredDie);
    let divide_power = api == "DealDamage"
        && f.get("DividedAsYouChoose") == Some(&"Count$CardPower")
        && f.get("ValidTgts") == Some(&"Creature");
    let self_mana_branch = api == "Branch" && matches!(linked_effect, Some(Effect::ManaBranch(_)));
    let library = matches!(
        linked_effect,
        Some(
            Effect::SelectLibrary { .. }
                | Effect::LookForCard(_)
                | Effect::LibraryTutor(_)
                | Effect::Draw { .. }
                | Effect::DrawForSacrificedPower { .. }
        )
    );
    let untargeted = matches!(
        linked_effect,
        Some(
            Effect::CreateTokens { .. }
                | Effect::PlayTopFromExile(_)
                | Effect::PlayVoidExile(_)
                | Effect::CastFromLibraryWindow(_)
                | Effect::CastSideboardSpells(_)
                | Effect::ClassLevelUp(_)
                | Effect::ShuffleExileFree
                | Effect::CopyImprinted
                | Effect::Sticker(..)
                | Effect::RollDice(_)
                | Effect::FlipCoin(_)
                | Effect::Seek(_)
                | Effect::TutorThenGiveSource
                | Effect::ExileOpponentsGraveyards
        )
    );
    let (filter, target_count) = if api == "CopySpellAbility" {
        super::expect(&mut f, "TargetType", "Activated.YouCtrl,Triggered.YouCtrl")?;
        super::expect(&mut f, "ValidTgts", "Artifact")?;
        super::expect(&mut f, "MayChooseTarget", "True")?;
        (Filter::default(), 1)
    } else if meld || source_choice || library || linked_exile || players_only || untargeted {
        (Filter::default(), 0)
    } else if api == "MultiplyCounter" {
        let defined = take(&mut f, "Defined")?
            .strip_prefix("Valid ")
            .ok_or("unsupported counter multiplier recipients")?;
        (filter(defined)?, 0)
    } else if api == "AddTurn" {
        if f.remove("Defined").is_some_and(|defined| defined != "You") {
            return Err("unsupported extra turn recipient".into());
        }
        (Filter::default(), 0)
    } else if gain_life || enchanted {
        f.remove("Defined");
        (Filter::default(), 0)
    } else if api == "SetState" && !f.contains_key("ValidTgts") {
        super::expect(&mut f, "Defined", "Self")?;
        (Filter::default(), 0)
    } else if (matches!(api, "PutCounter" | "ChangeZone" | "Untap" | "Explore")
        && f.get("Defined").is_none_or(|&who| who == "Self")
        || api == "Pump" && f.get("Defined").is_none_or(|&who| who == "Self")
        || api == "CopyPermanent" && f.get("Defined") == Some(&"Self")
        || untap_and_counters
        || self_mana_branch)
        && !f.contains_key("ValidTgts")
        && !f.contains_key("ValidCards")
    {
        f.remove("Defined");
        (
            Filter {
                self_only: true,
                ..Filter::default()
            },
            0,
        )
    } else if player_graveyard_exile {
        (Filter::default(), 1)
    } else if choose_ignored_die || matches!(api, "ControlPlayer" | "Mill") || sacrifice_life_loss {
        super::expect(&mut f, "ValidTgts", "Player")?;
        (Filter::default(), 1)
    } else if divide_power {
        super::expect(&mut f, "ValidTgts", "Creature")?;
        super::expect(&mut f, "TargetMin", "0")?;
        super::expect(&mut f, "TargetMax", "Count$CardPower")?;
        (filter("Creature")?, 1)
    } else if let Some(valid) = f.remove("ValidTgts") {
        let min = f.remove("TargetMin").unwrap_or("1");
        let max = f.remove("TargetMax").unwrap_or("1");
        if min != max || !matches!(min, "1" | "2") {
            return Err("unsupported target count".into());
        }
        let filter = if damage_any && min == "1" {
            Filter::default()
        } else {
            filter(valid)?
        };
        (filter, if min == "1" { 1 } else { 2 })
    } else {
        (filter(take(&mut f, "ValidCards")?)?, 0)
    };

    let cost = take(&mut f, "Cost")?;
    let waterbend = cost
        .strip_prefix("Waterbend<")
        .and_then(|v| v.strip_suffix('>'))
        .map(|v| v.parse::<u16>().map_err(|_| "invalid waterbend amount"))
        .transpose()?;
    let mut mana = Vec::new();
    let mut life = 0;
    let mut energy = 0u16;
    let mut tap_cost = TapCost::None;
    let mut tap_group = None;
    let mut sacrifice = false;
    let mut sacrifice_group = None;
    let mut discard = DiscardCost::None;
    let mut remove_counters = None;
    let mut add_counters = None;
    let mut parts = cost.split_whitespace();
    while let Some(part) = parts.next() {
        if let Some(amount) = super::life_cost(part) {
            life = u16::checked_add(life, amount).ok_or("life cost overflow")?;
            continue;
        }
        if let Some(amount) = part
            .strip_prefix("PayEnergy<")
            .and_then(|v| v.strip_suffix('>'))
        {
            let amount = amount.parse::<u16>().map_err(|_| "invalid energy cost")?;
            energy = energy.checked_add(amount).ok_or("energy cost overflow")?;
            continue;
        }
        match part {
            "T" if tap_cost == TapCost::None => tap_cost = TapCost::Tap,
            "Q" if tap_cost == TapCost::None => tap_cost = TapCost::Untap,
            p if tap_group.is_none() && p.starts_with("tapXType<") => {
                let (count, valid) = p
                    .strip_prefix("tapXType<")
                    .and_then(|inner| inner.strip_suffix('>'))
                    .and_then(|inner| inner.split_once('/'))
                    .ok_or("invalid group tap cost")?;
                let count = count
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n > 0)
                    .ok_or("unsupported group tap count")?;
                tap_group = Some((count, self::filter(valid)?));
            }
            "Sac<1/CARDNAME>" | "Sac<1/NICKNAME>" if !sacrifice => sacrifice = true,
            "Sac<1/CARDNAME/this" if !sacrifice => {
                if !matches!(
                    parts.next(),
                    Some("token>" | "land>" | "permanent>" | "creature>" | "artifact>")
                ) {
                    return Err("unsupported self-sacrifice cost".into());
                }
                sacrifice = true;
            }
            p if sacrifice_group.is_none() && p.starts_with("Sac<") => {
                let (count, selection) = p[4..]
                    .split_once('/')
                    .ok_or("invalid group sacrifice cost")?;
                let valid = if let Some((valid, description)) = selection.split_once('/') {
                    if !description.ends_with('>')
                        && !parts.by_ref().any(|part| part.ends_with('>'))
                    {
                        return Err("unterminated sacrifice cost".into());
                    }
                    valid
                } else {
                    selection
                        .strip_suffix('>')
                        .ok_or("unterminated sacrifice cost")?
                };
                let count = count
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| {
                        n > 1
                            || n == 1
                                && (matches!(
                                    api,
                                    "Pump" | "PumpAll" | "Untap" | "GainLife" | "DealDamage"
                                ) || api == "Token" && untargeted
                                    || api == "FlipCoin" && untargeted
                                    || api == "Draw" && library
                                    || sacrifice_life_loss
                                    || api == "Mill" && valid == "Desert"
                                    || activation_limit.is_some())
                    })
                    .ok_or("unsupported sacrifice count")?;
                sacrifice_group = Some((count, self::filter(valid)?));
            }
            "Discard<1/Card>" if discard == DiscardCost::None => discard = DiscardCost::One,
            p if discard == DiscardCost::None
                && p.starts_with("Discard<")
                && p.ends_with("/Card+WithDifferentNames>") =>
            {
                let count = p
                    .trim_start_matches("Discard<")
                    .trim_end_matches("/Card+WithDifferentNames>")
                    .parse::<usize>()
                    .ok()
                    .filter(|&count| count > 0)
                    .ok_or("invalid different-name discard count")?;
                discard = DiscardCost::DifferentNames(count);
            }
            p if remove_counters.is_none() && p.starts_with("SubCounter<") && p.ends_with('>') => {
                remove_counters = Some(counter_cost(&p["SubCounter<".len()..p.len() - 1])?);
            }
            p if add_counters.is_none() && p.starts_with("AddCounter<") && p.ends_with('>') => {
                add_counters = Some(counter_cost(&p["AddCounter<".len()..p.len() - 1])?);
            }
            p => mana.push(p),
        }
    }
    let mana = if let Some(n) = waterbend {
        ManaCost::generic(n)
    } else if mana.is_empty() {
        ManaCost::ZERO
    } else {
        mana.join(" ").parse()?
    };
    if mana.x_symbols > 0
        || mana == ManaCost::ZERO
            && api != "RemoveFromCombat"
            && !matches!(linked_effect, Some(Effect::ClassLevelUp(_)))
            && !source_choice
            && activation_limit.is_none()
            && tap_cost == TapCost::None
            && tap_group.is_none()
            && !sacrifice
            && sacrifice_group.is_none()
            && discard == DiscardCost::None
            && remove_counters.is_none()
            && add_counters.is_none()
            && life == 0
            && energy == 0
    {
        return Err("unsupported variable or free group activation".into());
    }
    if !matches!(api, "SetState" | "AddTurn" | "MultiplyCounter")
        && !meld
        && !source_choice
        && !library
        && !untargeted
        && !enchanted
        && !gain_life
        && !sweep_opponents
        && !filter.self_only
        && !player_graveyard_exile
        && api.ends_with("All") != (target_count == 0)
    {
        return Err("unsupported mix of targets and group effect".into());
    }
    if matches!(
        linked_effect,
        Some(
            Effect::GainLifeFromSacrifice { .. }
                | Effect::LoseLifeFromSacrifice(_)
                | Effect::DamageFromSacrifice { .. }
        )
    ) && !matches!(
        (sacrifice, sacrifice_group),
        (true, None) | (false, Some((1, _)))
    ) {
        return Err("expected a single sacrifice cost for a sacrificed characteristic".into());
    }
    let effect = match api {
        "Explore" if filter.self_only || target_count == 1 => {
            f.remove("ValidTgtsDesc");
            Effect::Explore(
                f.remove("Num")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "invalid activated explore count")?,
            )
        }
        "CopySpellAbility" => Effect::CopyArtifactAbility,
        "AddTurn" => Effect::ExtraTurns(
            f.remove("NumTurns")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "nonliteral extra turn amount")?,
        ),
        "MultiplyCounter" => {
            let kind = match take(&mut f, "CounterType")? {
                "P1P1" => StatCounter::Plus,
                "M1M1" => StatCounter::Minus,
                kind => {
                    StatCounter::mana_counter(kind).ok_or("unsupported counter multiplier type")?
                }
            };
            Effect::DoubleCounters(kind)
        }
        "PeekAndReveal" if matches!(linked_effect, Some(Effect::CastFromLibraryWindow(_))) => {
            linked_effect.unwrap()
        }
        "Play"
            if matches!(
                linked_effect,
                Some(Effect::CopyImprinted | Effect::CastSideboardSpells(_))
            ) =>
        {
            linked_effect.unwrap()
        }
        "ClassLevelUp" if matches!(linked_effect, Some(Effect::ClassLevelUp(_))) => {
            linked_effect.unwrap()
        }
        "Effect" if choose_ignored_die => Effect::ChooseIgnoredDie,
        "ControlPlayer" => Effect::ControlNextTurn,
        "Mill" => Effect::Mill(
            f.remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "nonliteral mill amount")?,
        ),
        "DealDamage" if sweep_opponents => {
            super::expect(&mut f, "Defined", "Player.Opponent")?;
            Effect::DamageSweep {
                amount: take(&mut f, "NumDmg")?
                    .parse()
                    .map_err(|_| "nonliteral opponent damage sweep")?,
                creatures: false,
                flying: None,
                opponents_only: true,
            }
        }
        "DealDamage" if divide_power && sacrifice && sacrifice_group.is_none() => {
            super::expect(&mut f, "NumDmg", "Count$CardPower")?;
            super::expect(&mut f, "DividedAsYouChoose", "Count$CardPower")?;
            Effect::DividePower
        }
        "DealDamage"
            if target_count == 1
                && matches!(linked_effect, Some(Effect::DamageFromSacrifice { .. })) =>
        {
            linked_effect.unwrap()
        }
        "DealDamage" if damage_any => Effect::DamageAny(
            take(&mut f, "NumDmg")?
                .parse()
                .map_err(|_| "nonliteral single-target damage")?,
        ),
        "DealDamage"
            if target_count == 1
                && matches!(linked_effect, Some(Effect::DamageThenPumpSource { .. })) =>
        {
            linked_effect.unwrap()
        }
        "DealDamage" if target_count == 1 && filter.kind == "Creature" => Effect::Damage(
            take(&mut f, "NumDmg")?
                .parse()
                .map_err(|_| "nonliteral single-target damage")?,
        ),
        "Effect" if linked_effect == Some(Effect::CannotBlockSource) && target_count == 1 => {
            Effect::CannotBlockSource
        }
        "MustBlock" if target_count == 1 && filter.kind == "Creature" => Effect::MustBlockSource,
        "PumpAll" if linked_effect == Some(Effect::PumpAttackersForSourcePower) => {
            linked_effect.unwrap()
        }
        "Pump" if matches!(linked_effect, Some(Effect::MustBlock(_))) => linked_effect.unwrap(),
        "Untap" if untap_and_counters => linked_effect.unwrap(),
        "Token" | "Dig" | "Shuffle" if untargeted => linked_effect.unwrap(),
        "ChangeZone" if linked_effect == Some(Effect::TutorThenGiveSource) => {
            Effect::TutorThenGiveSource
        }
        "ChangeZone" if matches!(linked_effect, Some(Effect::LibraryTutor(_))) => {
            linked_effect.unwrap()
        }
        "ChangeZone" if linked_effect == Some(Effect::Blink) && target_count == 1 => {
            super::expect(&mut f, "Origin", "Battlefield")?;
            super::expect(&mut f, "Destination", "Exile")?;
            Effect::Blink
        }
        "RollDice" | "FlipCoin" | "Seek" if untargeted => linked_effect.unwrap(),
        "Branch" if self_mana_branch && filter.self_only => linked_effect.unwrap(),
        "PutSticker" | "PutCounter" if matches!(linked_effect, Some(Effect::Sticker(..))) => {
            linked_effect.unwrap()
        }
        "Meld" if meld => linked_effect.unwrap(),
        "ChooseSource" if source_choice => linked_effect.unwrap(),
        "ChooseCard" if matches!(linked_effect, Some(Effect::PlayVoidExile(_))) => {
            linked_effect.unwrap()
        }
        "ChangeZoneAll" if linked_exile => Effect::ReturnDrawExile,
        "ChangeZoneAll" if player_graveyard_exile => linked_effect.unwrap(),
        "ChangeZoneAll" if linked_effect == Some(Effect::ExileOpponentsGraveyards) => {
            Effect::ExileOpponentsGraveyards
        }
        "Pump" if filter.self_only && linked_effect == Some(Effect::IndestructibleThenTap) => {
            if life == 0
                || mana != ManaCost::ZERO
                || tap_cost != TapCost::None
                || tap_group.is_some()
                || sacrifice
                || sacrifice_group.is_some()
                || discard != DiscardCost::None
                || remove_counters.is_some()
            {
                return Err("unsupported cost for indestructible and tap".into());
            }
            Effect::IndestructibleThenTap
        }
        "Dig" | "Scry" | "Surveil" | "Draw" if library => linked_effect.unwrap(),
        "CopyPermanent" if target_count == 1 => {
            use crate::game::copy_tokens::CopyEffect;
            let effect = match (f.remove("AddKeywords"), f.remove("AtEOT")) {
                (Some("Haste"), Some("Sacrifice")) => CopyEffect::CopiableHasteSacrifice,
                (None, None) => CopyEffect::Plain,
                _ => return Err("unsupported activated copy effect".into()),
            };
            Effect::CopyToken(effect)
        }
        "CopyPermanent" if filter.self_only => {
            super::expect(&mut f, "AddKeywords", "Haste")?;
            super::expect(&mut f, "AtEOT", "Exile")?;
            Effect::CopySourceUntilEndStep
        }
        "Clone" if target_count == 1 => {
            super::expect(&mut f, "Duration", "UntilEndOfTurn")?;
            Effect::CopyUntilCleanup
        }
        "SetState" if target_count == 1 && filter.face_down => {
            super::expect(&mut f, "Mode", "TurnFaceUp")?;
            Effect::TurnFaceUp
        }
        "SetState" if target_count == 0 => {
            super::expect(&mut f, "Mode", "Transform")?;
            let sorcery = match f.remove("SorcerySpeed") {
                None => false,
                Some("True") => true,
                _ => return Err("unsupported transformation timing".into()),
            };
            Effect::Transform { sorcery }
        }
        "GainLife"
            if gain_life && matches!(linked_effect, Some(Effect::GainLifeAndEnergy { .. })) =>
        {
            linked_effect.unwrap()
        }
        "GainLife" | "LoseLife"
            if (gain_life || sacrifice_life_loss)
                && matches!(
                    linked_effect,
                    Some(Effect::GainLifeFromSacrifice { .. } | Effect::LoseLifeFromSacrifice(_))
                ) =>
        {
            linked_effect.unwrap()
        }
        "GainLife" if gain_life => Effect::GainLife(
            take(&mut f, "LifeAmount")?
                .parse()
                .map_err(|_| "invalid life gain amount")?,
        ),
        "PutCounter" if matches!(linked_effect, Some(Effect::AnimateLandWithCounters { .. })) => {
            linked_effect.unwrap()
        }
        "PutCounter" if filter.self_only && f.contains_key("Monstrosity") => Effect::Monstrosity(
            take(&mut f, "Monstrosity")?
                .parse()
                .map_err(|_| "variable monstrosity count")?,
        ),
        "PutCounter" | "PutCounterAll" => {
            let kind = match take(&mut f, "CounterType")? {
                "P1P1" => StatCounter::Plus,
                "M1M1" => StatCounter::Minus,
                kind => StatCounter::mana_counter(kind).ok_or("unsupported group counter")?,
            };
            Effect::Counters(
                kind,
                f.remove("CounterNum")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "variable counter count")?,
            )
        }
        "DamageAll" if sweep_players => {
            take(&mut f, "ValidPlayers")?;
            if !players_only
                && filter
                    != (Filter {
                        kind: "Creature",
                        flying: filter.flying,
                        ..Default::default()
                    })
            {
                return Err("unsupported creature filter for player damage sweep".into());
            }
            Effect::DamageSweep {
                amount: take(&mut f, "NumDmg")?
                    .parse()
                    .map_err(|_| "variable player damage sweep")?,
                creatures: !players_only,
                flying: filter.flying,
                opponents_only: false,
            }
        }
        "DamageAll" if filter.kind == "Creature" => Effect::Damage(
            take(&mut f, "NumDmg")?
                .parse()
                .map_err(|_| "variable group damage")?,
        ),
        "Pump" if target_count == 1 && linked_effect == Some(Effect::DrawForNotedTypes) => {
            Effect::DrawForNotedTypes
        }
        "Pump"
            if filter.self_only
                && f.get("KW") == Some(&"HIDDEN CARDNAME's power and toughness are switched") =>
        {
            f.remove("KW");
            Effect::SwitchPowerToughness
        }
        "Pump" | "PumpAll" if f.contains_key("KW") => {
            if f.remove("Duration")
                .is_some_and(|duration| duration != "UntilEndOfTurn")
            {
                return Err("unsupported duration for activated keyword grant".into());
            }
            let grants = take(&mut f, "KW")?;
            let power = f
                .remove("NumAtt")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "variable power")?;
            let toughness = f
                .remove("NumDef")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "variable toughness")?;
            match (target_count, power, toughness, grants) {
                (1, 0, 0, "Lifelink") => Effect::GrantLifelink,
                (1, 0, 0, "Haste") => Effect::GrantHaste,
                (1, 0, 0, "Flying") => Effect::GrantFlying,
                _ => Effect::PumpWithKeywords(TargetPump {
                    power,
                    toughness,
                    keywords: super::temporary_pump_keywords(grants)?,
                    ..Default::default()
                }),
            }
        }
        "Pump" | "PumpAll" if filter.self_only || filter.kind == "Creature" => Effect::Pump(
            f.remove("NumAtt")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "variable power")?,
            f.remove("NumDef")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "variable toughness")?,
        ),
        "Animate" if target_count == 1 && f.contains_key("Colors") => {
            super::expect(&mut f, "OverwriteColors", "True")?;
            let color =
                super::named_color(take(&mut f, "Colors")?).ok_or("unsupported color change")?;
            Effect::SetColor(color)
        }
        "Animate" if target_count == 1 && filter.kind == "Creature" => {
            super::expect(&mut f, "AddAllCreatureTypes", "True")?;
            Effect::GrantAllCreatureTypes
        }
        "AnimateAll" if take(&mut f, "RemoveKeywords")? == "Flying" => Effect::LoseFlying,
        "Tap" | "Untap" if enchanted => Effect::TapEnchanted {
            tapped: api == "Tap",
        },
        "Tap" | "TapAll" => Effect::Tap,
        "UntapAll" if linked_effect == Some(Effect::UntapAttackersExtraCombat) => {
            Effect::UntapAttackersExtraCombat
        }
        "RemoveFromCombat" if target_count == 1 => {
            linked_effect.unwrap_or(Effect::RemoveFromCombat { untap: false })
        }
        "Untap" | "UntapAll" => Effect::Untap,
        "TapOrUntap" if target_count == 1 => Effect::TapOrUntap,
        "Fight" if target_count == 1 && filter.kind == "Creature" => {
            super::expect(&mut f, "Defined", "Self")?;
            Effect::Fight
        }
        "Destroy" if target_count > 0 => Effect::Destroy,
        "ChangeZone" if target_count == 1 || filter.self_only => {
            super::expect(&mut f, "Origin", "Battlefield")?;
            match take(&mut f, "Destination")? {
                "Hand" => Effect::ReturnToHand,
                "Exile" => Effect::Exile,
                _ => return Err("unsupported board ability destination".into()),
            }
        }
        _ => return Err("unsupported group effect".into()),
    };
    let counter_transfer_margin = match f.get("AILogic") {
        Some(&"MoveCounter") => Some(1),
        Some(&"MoveCounter.IsCounterUser") => Some(450),
        _ => None,
    };
    if counter_transfer_margin.is_some()
        && (target_count != 1
            || !matches!(effect, Effect::Counters(StatCounter::Plus, _))
            || !matches!(remove_counters, Some((StatCounter::Plus, _))))
    {
        return Err("unsupported counter transfer".into());
    }
    let curse = f.remove("IsCurse").is_some();
    if matches!(api, "Pump" | "PumpAll") {
        f.remove("PrecostDesc");
        f.remove("CostDesc");
        f.remove("ValidTgtsDesc");
        if f.contains_key("ActivationZone") {
            super::expect(&mut f, "ActivationZone", "Battlefield")?;
        }
    }
    let sorcery = match f.remove("SorcerySpeed") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported board ability timing".into()),
    };
    let requirement = match (f.remove("ActivationPhases"), f.remove("Activation")) {
        (None, None) => Requirement::None,
        (Some("Upkeep"), None) => {
            super::expect(&mut f, "PlayerTurn", "True")?;
            Requirement::OwnUpkeep
        }
        (Some("EndCombat"), None) => Requirement::EndOfCombat,
        (None, Some("Hellbent")) => {
            f.remove("PrecostDesc");
            Requirement::HandSize(0)
        }
        (None, Some("Threshold")) => {
            f.remove("PrecostDesc");
            Requirement::Threshold
        }
        _ => return Err("unsupported board ability phase restriction".into()),
    };
    let opponent_end_step =
        effect == Effect::Untap && filter.self_only && f.get("AILogic") == Some(&"AtOppEOT");
    if opponent_end_step && f.contains_key("AIManaPref") {
        super::expect(&mut f, "AIManaPref", "NotSameCard")?;
    }
    for annotation in [
        "TgtPrompt",
        "AILogic",
        "ValidDescription",
        "ValidCardsDesc",
        "StackDescription",
    ] {
        f.remove(annotation);
    }
    done(&f)?;
    Ok(Ability {
        target_count: if matches!(effect, Effect::MustBlock(_)) {
            2
        } else {
            target_count
        },
        filter,
        effect,
        activation_limit,
        waterbend: waterbend.is_some(),
        mana,
        life,
        energy,
        tap_cost,
        tap_group,
        sorcery,
        opponent_end_step,
        requirement,
        sacrifice,
        sacrifice_group,
        discard,
        remove_counters,
        add_counters,
        counter_transfer_margin,
        curse,
        description: crate::ability::field(line, "SpellDescription").unwrap_or(""),
    })
}

fn activation_limit<'a>(
    line: &'a str,
    fields: &mut std::collections::HashMap<&str, &'a str>,
) -> Result<Option<ActivationLimit<'a>>, String> {
    let kind = match (
        fields.remove("Boast"),
        fields.remove("Exhaust"),
        fields.remove("PowerUp"),
    ) {
        (None, None, None) => ActivationKind::Ordinary,
        (Some("True"), None, None) => ActivationKind::Boast,
        (None, Some("True"), None) => ActivationKind::Exhaust,
        (None, None, Some("True")) => ActivationKind::PowerUp,
        _ => return Err("unsupported limited activation kind".into()),
    };
    let per_turn = fields
        .remove("ActivationLimit")
        .map(str::parse)
        .transpose()
        .map_err(|_| "variable per-turn activation limit")?;
    let per_object = fields
        .remove("GameActivationLimit")
        .map(str::parse)
        .transpose()
        .map_err(|_| "variable per-permanent activation limit")?;
    Ok(
        (kind != ActivationKind::Ordinary || per_turn.is_some() || per_object.is_some()).then_some(
            ActivationLimit {
                ability: AbilityId::printed(line, 0),
                per_turn,
                per_object,
                kind,
            },
        ),
    )
}

pub(crate) fn boasts_twice(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (field, value) in [
        ("Mode", "Activations"),
        ("ValidCard", "Creature.YouCtrl"),
        ("ValidSA", "Activated.Boast"),
        ("ValidPlayer", "You"),
        ("MinLimit", "2"),
        ("PlayerTurn", "You"),
    ] {
        super::expect(&mut f, field, value)?;
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn discount_boast_per_dragon(
    line: &str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<(), String> {
    let mut f = fields(line)?;
    for (field, value) in [
        ("Mode", "ReduceCost"),
        ("ValidCard", "Card"),
        ("ValidSpell", "Activated.Boast"),
        ("Activator", "You"),
        ("EffectZone", "Battlefield"),
    ] {
        super::expect(&mut f, field, value)?;
    }
    if vars.get(take(&mut f, "Amount")?) != Some(&"Count$Valid Dragon.YouCtrl") {
        return Err("unsupported boast cost reduction".into());
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn exhaust_refueler(
    line: &str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<(), String> {
    let mut f = fields(line)?;
    for (field, value) in [
        ("Mode", "Activations"),
        ("ValidSA", "Activated.Exhaust"),
        ("ValidPlayer", "You"),
        ("MinLimit", "-1"),
        ("PlayerTurn", "You"),
        ("SVarCompare", "LT1"),
    ] {
        super::expect(&mut f, field, value)?;
    }
    if vars.get(take(&mut f, "CheckSVar")?)
        != Some(&"Count$ThisTurnActivated_Activated.Exhaust+YouCtrl")
    {
        return Err("unsupported exhaust refueling condition".into());
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn power_up_modifier(
    line: &str,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<crate::game::power_up::Modifier, String> {
    use crate::game::power_up::Modifier;
    let mut f = fields(line)?;
    f.remove("Description");
    let rule = match take(&mut f, "Mode")? {
        "Activations" => {
            super::expect(&mut f, "ValidCard", "Permanent.YouCtrl")?;
            super::expect(&mut f, "ValidSA", "Activated.PowerUp")?;
            Modifier::Minimum(
                take(&mut f, "MinLimit")?
                    .parse()
                    .map_err(|_| "invalid power-up activation limit")?,
            )
        }
        "ReduceCost" => {
            super::expect(&mut f, "ValidCard", "Creature.Other+YouCtrl")?;
            super::expect(&mut f, "ValidSpell", "Activated.PowerUp")?;
            super::expect(&mut f, "AffectedZone", "Battlefield")?;
            Modifier::OtherCreatureDiscount(
                take(&mut f, "Amount")?
                    .parse()
                    .map_err(|_| "invalid power-up discount")?,
            )
        }
        "AlternativeCost" => {
            for (k, v) in [
                ("ValidSA", "Activated.PowerUp"),
                ("ValidPlayer", "You"),
                ("Condition", "PlayerTurn"),
                ("Cost", "0"),
                ("SVarCompare", "LT1"),
            ] {
                super::expect(&mut f, k, v)?;
            }
            if vars.get(take(&mut f, "CheckSVar")?)
                != Some(&"Count$ThisTurnActivated_Activated.PowerUp+YouCtrl")
            {
                return Err("unsupported power-up turn condition".into());
            }
            Modifier::FreeFirstOnOwnTurn
        }
        _ => return Err("unsupported power-up modifier".into()),
    };
    done(&f)?;
    Ok(rule)
}
