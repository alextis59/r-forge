use super::{done, expect, fields, take};

pub(super) fn player_graveyard_exile(
    effect: &mut std::collections::HashMap<&str, &str>,
    next: Option<&str>,
    vars: &std::collections::HashMap<&str, &str>,
) -> Result<crate::game::graveyard_exiler::PlayerGraveyardExile, String> {
    use crate::game::graveyard_exiler::{FollowUp, GraveyardFilter, PlayerGraveyardExile};

    expect(effect, "Origin", "Graveyard")?;
    expect(effect, "Destination", "Exile")?;
    let opponents_only = match take(effect, "ValidTgts")? {
        "Player" => false,
        "Opponent" => true,
        _ => return Err("unsupported graveyard exile player".into()),
    };
    let filter = match effect.remove("ChangeType").unwrap_or("Card") {
        "Card" => GraveyardFilter::All,
        "Creature" => GraveyardFilter::Creature,
        _ => return Err("unsupported graveyard exile filter".into()),
    };
    for (field, value) in [("TargetMin", "1"), ("TargetMax", "1"), ("IsCurse", "True")] {
        if effect.contains_key(field) {
            expect(effect, field, value)?;
        }
    }
    let shuffle = effect.contains_key("Shuffle");
    if shuffle {
        expect(effect, "Shuffle", "True")?;
    }
    effect.remove("TgtPrompt");
    effect.remove("StackDescription");
    let follow_up = if let Some(key) = next {
        let mut action = fields(vars.get(key).ok_or("missing graveyard exile follow-up")?)?;
        let follow = match take(&mut action, "DB")? {
            "Draw" => {
                if action.contains_key("Defined") {
                    expect(&mut action, "Defined", "You")?;
                }
                FollowUp::Draw(
                    action
                        .remove("NumCards")
                        .unwrap_or("1")
                        .parse()
                        .map_err(|_| "unsupported graveyard exile draw count")?,
                )
            }
            "GainLife" => {
                expect(effect, "RememberChanged", "True")?;
                expect(&mut action, "Defined", "You")?;
                let amount = take(&mut action, "LifeAmount")?;
                let amount = match vars.get(amount).copied().unwrap_or(amount) {
                    "Remembered$Amount" => 1,
                    "Remembered$Amount/Twice" => 2,
                    "Remembered$Amount/Thrice" => 3,
                    _ => return Err("unsupported graveyard exile life amount".into()),
                };
                let mut cleanup = fields(
                    vars.get(take(&mut action, "SubAbility")?)
                        .ok_or("missing graveyard exile cleanup")?,
                )?;
                expect(&mut cleanup, "DB", "Cleanup")?;
                expect(&mut cleanup, "ClearRemembered", "True")?;
                done(&cleanup)?;
                FollowUp::GainLifePerCard(amount)
            }
            _ => return Err("unsupported graveyard exile follow-up".into()),
        };
        done(&action)?;
        follow
    } else {
        FollowUp::None
    };
    Ok(PlayerGraveyardExile {
        opponents_only,
        filter,
        shuffle,
        follow_up,
    })
}
use std::collections::HashMap;

pub(super) fn compile<'a>(
    mut rule: HashMap<&'a str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    let linked = |key: &str| fields(vars.get(key).ok_or("missing graveyard permission clause")?);
    let mut permission = linked(take(&mut rule, "StaticAbilities")?)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("Affected", "Card.YouCtrl"),
        ("AffectedZone", "Graveyard"),
        ("MayPlay", "True"),
    ] {
        expect(&mut permission, k, v)?;
    }
    permission.remove("Description");
    done(&permission)?;
    let mut replace = linked(take(&mut rule, "ReplacementEffects")?)?;
    for (k, v) in [
        ("Event", "Moved"),
        ("ActiveZones", "Command"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.!token+YouOwn"),
    ] {
        expect(&mut replace, k, v)?;
    }
    let mut exile = linked(take(&mut replace, "ReplaceWith")?)?;
    replace.remove("Description");
    done(&replace)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Hidden", "True"),
        ("Origin", "All"),
        ("Destination", "Exile"),
        ("Defined", "ReplacedCard"),
    ] {
        expect(&mut exile, k, v)?;
    }
    done(&exile)?;
    expect(&mut rule, "AILogic", "YawgmothsWill")?;
    rule.remove("AINoRecursiveCheck");
    done(&rule)
}

pub(crate) fn lands(line: &str) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("Affected", "Land.YouOwn"),
        ("MayPlay", "True"),
        ("AffectedZone", "Graveyard"),
    ] {
        expect(&mut rule, key, value)?;
    }
    rule.remove("Description");
    done(&rule)
}

pub(super) fn trance<'a>(
    mut rule: HashMap<&'a str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    let mut clauses = [false; 3];
    for key in take(&mut rule, "StaticAbilities")?.split(',') {
        let mut f = fields(vars.get(key).ok_or("missing graveyard rule")?)?;
        let mode = take(&mut f, "Mode")?;
        let index = match mode {
            "CantPlayLand" | "CantBeCast" => {
                let land = mode == "CantPlayLand";
                expect(&mut f, "Origin", "Graveyard")?;
                expect(&mut f, "ValidCard", if land { "Land" } else { "Card" })?;
                expect(
                    &mut f,
                    if land { "Player" } else { "Caster" },
                    "Player.Other",
                )?;
                usize::from(!land)
            }
            "Continuous" => {
                expect(&mut f, "Affected", "You")?;
                expect(&mut f, "AddKeyword", "Shaman's Trance")?;
                2
            }
            _ => return Err("unsupported graveyard permission".into()),
        };
        if clauses[index] {
            return Err("duplicate graveyard permission".into());
        }
        clauses[index] = true;
        f.remove("Description");
        done(&f)?;
    }
    if !clauses.into_iter().all(|b| b) {
        return Err("incomplete graveyard permission".into());
    }
    done(&rule)
}

pub(super) fn replay(mut rule: HashMap<&str, &str>) -> Result<(), String> {
    for (key, value) in [
        ("TgtZone", "Graveyard"),
        ("WithoutManaCost", "True"),
        ("ValidSA", "Spell"),
        ("ValidTgts", "Instant.OppOwn,Sorcery.OppOwn"),
        ("Optional", "True"),
    ] {
        expect(&mut rule, key, value)?;
    }
    rule.remove("TgtPrompt");
    done(&rule)
}

pub(super) fn betrayal<'a>(
    exile: HashMap<&'a str, &'a str>,
    sub: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    let linked = |key: &str| {
        fields(
            vars.get(key)
                .ok_or("missing linked exile permission clause")?,
        )
    };
    let verify = |mut f: HashMap<&str, &str>, expected: &[(&str, &str)]| -> Result<(), String> {
        for (key, value) in expected {
            expect(&mut f, key, value)?;
        }
        f.remove("Description");
        f.remove("TriggerDescription");
        done(&f)
    };
    verify(
        exile,
        &[
            ("Defined", "Player.Opponent"),
            ("Origin", "Graveyard"),
            ("Destination", "Exile"),
            ("ChangeType", "Card"),
            ("RememberChanged", "True"),
        ],
    )?;
    let mut effect = linked(sub)?;
    let play = linked(take(&mut effect, "StaticAbilities")?)?;
    let mut delayed = linked(take(&mut effect, "SubAbility")?)?;
    verify(
        effect,
        &[
            ("DB", "Effect"),
            ("Duration", "Permanent"),
            ("RememberObjects", "Remembered"),
            ("ForgetOnMoved", "Exile"),
        ],
    )?;
    verify(
        play,
        &[
            ("Mode", "Continuous"),
            ("MayPlay", "True"),
            ("MayPlayIgnoreType", "True"),
            ("Affected", "Card.nonLand+IsRemembered"),
            ("AffectedZone", "Exile"),
        ],
    )?;
    let back = linked(take(&mut delayed, "Execute")?)?;
    let self_exile = linked(take(&mut delayed, "SubAbility")?)?;
    verify(
        delayed,
        &[
            ("DB", "DelayedTrigger"),
            ("Mode", "Phase"),
            ("Phase", "End of Turn"),
            ("RememberObjects", "RememberedLKI"),
            ("IsPresent", "Card.IsTriggerRemembered"),
            ("PresentZone", "Exile"),
        ],
    )?;
    verify(
        back,
        &[
            ("DB", "ChangeZone"),
            ("Defined", "DelayTriggerRememberedLKI"),
            ("Origin", "Exile"),
            ("Destination", "Graveyard"),
        ],
    )?;
    verify(
        self_exile,
        &[
            ("DB", "ChangeZone"),
            ("Defined", "Self"),
            ("Origin", "Stack"),
            ("Destination", "Exile"),
        ],
    )
}

pub(crate) fn self_permission(line: &str) -> Result<Option<&str>, String> {
    let mut rule = fields(line)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("Affected", "Card.Self"),
        ("AffectedZone", "Graveyard"),
        ("EffectZone", "Graveyard"),
        ("MayPlay", "True"),
    ] {
        expect(&mut rule, key, value)?;
    }
    rule.remove("Description");
    let ty = rule
        .remove("IsPresent")
        .map(|condition| {
            condition
                .strip_suffix(".YouCtrl")
                .filter(|ty| crate::game::animation::creature_type(ty))
                .ok_or("unsupported graveyard casting condition")
        })
        .transpose()?;
    done(&rule)?;
    Ok(ty)
}

pub(crate) fn departure_counters<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<crate::game::graveyard_departure::Counters<'a>>, String> {
    let field = |key| crate::ability::field(line, key);
    if field("Mode") != Some("ChangesZone")
        || field("Origin") != Some("Graveyard")
        || field("Destination") != Some("Any")
        || field("TriggerZones") != Some("Battlefield")
    {
        return Ok(None);
    }
    let Some(action) = field("Execute").and_then(|key| vars.get(key)) else {
        return Ok(None);
    };
    if crate::ability::field(action, "DB") != Some("PutCounter") {
        return Ok(None);
    }
    let mut trigger = fields(line)?;
    for key in [
        "Mode",
        "Origin",
        "Destination",
        "TriggerZones",
        "Execute",
        "TriggerDescription",
    ] {
        trigger.remove(key);
    }
    let types = take(&mut trigger, "ValidCard")?;
    if !types.split(',').all(|clause| {
        matches!(
            clause.strip_suffix(".YouOwn"),
            Some(
                "Card"
                    | "Creature"
                    | "Artifact"
                    | "Enchantment"
                    | "Instant"
                    | "Sorcery"
                    | "Land"
                    | "Planeswalker"
                    | "Battle"
            )
        )
    }) {
        return Err("unsupported graveyard departure counter filter".into());
    }
    done(&trigger)?;
    let mut effect = fields(action)?;
    effect.remove("DB");
    if effect
        .remove("Defined")
        .is_some_and(|target| target != "Self")
    {
        return Err("unsupported graveyard departure counter recipient".into());
    }
    let counter = super::phase_trigger::stat_counter(take(&mut effect, "CounterType")?)?;
    let amount = effect
        .remove("CounterNum")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "unsupported graveyard departure counter amount")?;
    done(&effect)?;
    Ok(Some(crate::game::graveyard_departure::Counters {
        types,
        counter,
        amount,
    }))
}

pub(crate) fn exiler<'a>(
    line: &'a str,
    vars: &std::collections::HashMap<&str, &'a str>,
) -> Result<crate::game::graveyard_exiler::Ability<'a>, String> {
    use crate::game::graveyard_exiler::{Ability, Cost, Effect, Filter};
    let mut f = super::fields(line)?;
    f.remove("TgtPrompt");
    if f.get("AB") == Some(&"Effect") {
        for (key, value) in [
            ("AB", "Effect"),
            ("Cost", "Exile<1/CARDNAME>"),
            ("ValidTgts", "Card.nonLand+YouOwn"),
            ("TgtZone", "Graveyard"),
            ("RememberObjects", "Targeted"),
            ("ExileOnMoved", "Graveyard"),
        ] {
            super::expect(&mut f, key, value)?;
        }
        let mut grant = super::fields(
            vars.get(super::take(&mut f, "StaticAbilities")?)
                .ok_or("missing graveyard play permission")?,
        )?;
        for (key, value) in [
            ("Mode", "Continuous"),
            ("MayPlay", "True"),
            ("Affected", "Card.IsRemembered"),
            ("AffectedZone", "Graveyard"),
        ] {
            super::expect(&mut grant, key, value)?;
        }
        grant.remove("Description");
        super::done(&grant)?;
        super::done(&f)?;
        return Ok(Ability {
            cost: Cost::ExileSource,
            filter: Filter::OwnedNonland,
            effect: Effect::GrantCast,
            description: crate::ability::field(line, "SpellDescription")
                .unwrap_or("You may cast target nonland card from your graveyard this turn."),
        });
    }
    super::expect(&mut f, "AB", "ChangeZone")?;
    super::expect(&mut f, "Origin", "Graveyard")?;
    super::expect(&mut f, "Destination", "Exile")?;
    let cost = super::take(&mut f, "Cost")?;
    let (fee, tap) = if cost == "T" {
        (crate::mana::ManaCost::ZERO, true)
    } else if let Some(fee) = cost.strip_suffix(" T") {
        (fee.parse()?, true)
    } else {
        (cost.parse()?, false)
    };
    if fee.x_symbols > 0 {
        return Err("unsupported variable graveyard exile fee".into());
    }
    let filter = match super::take(&mut f, "ValidTgts")? {
        "Card" => Filter::Any,
        "Land" => Filter::Land,
        "Instant,Sorcery" | "Sorcery,Instant" => Filter::InstantOrSorcery,
        "Creature" => Filter::Creature,
        "Artifact" => Filter::Artifact,
        _ => return Err("unsupported graveyard ability target".into()),
    };
    if f.contains_key("AITgtOwnCards") {
        super::expect(&mut f, "AITgtOwnCards", "True")?;
    }
    let effect = if let Some(key) = f.remove("SubAbility") {
        let mut action = super::fields(vars.get(key).ok_or("missing graveyard exile payoff")?)?;
        let e = match super::take(&mut action, "DB")? {
            "Mana" => {
                super::expect(&mut action, "Produced", "Any")?;
                super::expect(&mut action, "Amount", "1")?;
                Effect::Mana
            }
            "GainLife" => {
                super::expect(&mut action, "Defined", "You")?;
                Effect::GainLife(
                    super::take(&mut action, "LifeAmount")?
                        .parse()
                        .map_err(|_| "invalid life gain")?,
                )
            }
            "PutCounter" => {
                super::expect(&mut action, "Defined", "Self")?;
                super::expect(&mut action, "CounterType", "P1P1")?;
                let counters = super::take(&mut action, "CounterNum")?
                    .parse()
                    .map_err(|_| "invalid graveyard exile counter count")?;
                let mut gain = super::fields(
                    vars.get(super::take(&mut action, "SubAbility")?)
                        .ok_or("missing graveyard exile life gain")?,
                )?;
                super::expect(&mut gain, "DB", "GainLife")?;
                super::expect(&mut gain, "Defined", "You")?;
                let life = super::take(&mut gain, "LifeAmount")?
                    .parse()
                    .map_err(|_| "invalid life gain")?;
                for condition in [&mut action, &mut gain] {
                    super::expect(condition, "ConditionDefined", "Targeted")?;
                    super::expect(condition, "ConditionPresent", "Creature")?;
                    super::expect(condition, "ConditionCompare", "EQ1")?;
                }
                super::done(&gain)?;
                Effect::GrowOnCreature { counters, life }
            }
            "LoseLife" => {
                super::expect(&mut action, "Defined", "Player.Opponent")?;
                Effect::LoseLife(
                    super::take(&mut action, "LifeAmount")?
                        .parse()
                        .map_err(|_| "invalid life loss")?,
                )
            }
            "Token" => Effect::Tokens(super::token_effect(&mut action, vars)?),
            _ => return Err("unsupported graveyard exile payoff".into()),
        };
        super::done(&action)?;
        e
    } else {
        Effect::None
    };
    super::done(&f)?;
    Ok(Ability {
        cost: if tap { Cost::Tap(fee) } else { Cost::Mana(fee) },
        filter,
        effect,
        description: crate::ability::field(line, "SpellDescription")
            .unwrap_or("Exile target card from a graveyard."),
    })
}
