use super::{done, entry_pump_values, expect, fields, take, token_effect};
use crate::game::{
    Destination, Phase, StatCounter,
    batch_entry::TargetPump,
    coin_flip::{Count as CoinCount, Event as CoinEvent, Plan as CoinPlan, Trigger as CoinTrigger},
    phase_trigger::{
        Action, Amount, AmountComparison, Condition, CountCheck, Effect, Gate, LibraryDestination,
        Peek, PermanentAction, PermanentSubject, PlayerFilter, PresenceScope, Recipient, Rule,
        SourceStat, StickerReward, TargetSelection, Timing,
    },
    validity::{battlefield_filter_supported, library_filter_supported},
};
use crate::mana::ManaCost;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub(crate) fn skip_all_untap_steps(line: &str) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (field, value) in [
        ("Event", "BeginPhase"),
        ("ActiveZones", "Battlefield"),
        ("Phase", "Untap"),
        ("Skip", "True"),
    ] {
        expect(&mut rule, field, value)?;
    }
    rule.remove("Description");
    done(&rule)
}

pub(crate) fn compile<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Rule<'a>, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "Phase")?;
    let phase = match (take(&mut trigger, "Phase")?, trigger.remove("PhaseCount")) {
        ("Upkeep", None) => Timing::Step(Phase::Upkeep),
        ("Draw", None) => Timing::Step(Phase::Draw),
        ("Main", None) => Timing::Main,
        ("Main1", None) => Timing::Step(Phase::Main1),
        ("BeginCombat", None) => Timing::Step(Phase::Combat),
        ("Main" | "Main2", Some("2")) | ("Main2", None) => Timing::Step(Phase::Main2),
        ("End of Turn", None) => Timing::Step(Phase::End),
        _ => return Err("unsupported phase trigger step".into()),
    };
    let subject = trigger.remove("ValidPlayer");
    let requires_descent = matches!(subject, Some("You.descended" | "Player.You+descended"));
    let players = match subject {
        None | Some("Player") => PlayerFilter::Any,
        Some("You" | "Player.You") => PlayerFilter::Controller,
        _ if requires_descent => PlayerFilter::Controller,
        Some("Opponent" | "Player.Opponent") => PlayerFilter::Opponent,
        _ => return Err("unsupported phase trigger player".into()),
    };
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    if trigger.contains_key("Secondary") {
        expect(&mut trigger, "Secondary", "True")?;
    }
    let condition = presence(&mut trigger, false)?;
    let gate = gate(&mut trigger, vars)?;
    let optional = match trigger.remove("OptionalDecider") {
        None => false,
        Some("You") => true,
        _ => return Err("unsupported phase trigger decider".into()),
    };
    let check_on_resolution = match trigger.remove("NoResolvingCheck") {
        None => true,
        Some("True") => false,
        _ => return Err("unsupported resolving check flag".into()),
    };
    let first = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let (actions, mana_cost) = if vars
        .get(first)
        .is_some_and(|script| crate::ability::field(script, "DB") == Some("GenericChoice"))
    {
        (sticker_reward(first, vars, condition)?, None)
    } else {
        action_chain(first, vars)?
    };
    if phase != Timing::Step(Phase::Combat)
        && actions.iter().any(|a| {
            matches!(
                a.effect,
                Effect::Tokens {
                    must_attack_this_combat: true,
                    ..
                }
            )
        })
    {
        return Err(
            "a token that must attack this combat requires a beginning of combat trigger".into(),
        );
    }
    Ok(Rule {
        phase,
        players,
        condition,
        gate,
        actions: actions.into(),
        optional: optional || mana_cost.is_some(),
        mana_cost,
        check_on_resolution,
        requires_descent,
    })
}

fn sticker_reward<'a>(
    first: &'a str,
    vars: &HashMap<&str, &'a str>,
    condition: Condition<'a>,
) -> Result<Vec<Action<'a>>, String> {
    let Condition::Presence {
        scope: PresenceScope::Battlefield,
        valid,
        count,
    } = condition
    else {
        return Err("expected a battlefield presence requirement for the sticker reward".into());
    };
    if Some(count) != CountCheck::parse("GE1") {
        return Err("unsupported sticker reward presence comparison".into());
    }
    let lookup = |key| {
        fields(
            vars.get(key)
                .ok_or("missing linked sticker reward effect")?,
        )
    };
    let mut choice = lookup(first)?;
    expect(&mut choice, "DB", "GenericChoice")?;
    let options = take(&mut choice, "Choices")?;
    let mut branch = take(&mut choice, "SubAbility")?;
    done(&choice)?;

    let mut tickets = None;
    let mut token = None;
    let mut neither = false;
    let mut first = None;
    for key in options.split(',') {
        let mut f = lookup(key)?;
        let option = match take(&mut f, "DB")? {
            "PutCounter" if tickets.is_none() => {
                tickets = Some(super::stickers::ticket_amount(&mut f)?);
                StickerReward::Ticket
            }
            "Token" if token.is_none() => {
                let effect = token_effect(&mut f, vars)?;
                if effect.opponent || !matches!(effect.count, crate::game::TokenCount::Fixed(_)) {
                    return Err("unsupported sticker reward token".into());
                }
                token = Some(effect);
                StickerReward::Token
            }
            "Pump" if !neither => {
                neither = true;
                StickerReward::Neither
            }
            _ => return Err("unsupported sticker reward choice".into()),
        };
        first.get_or_insert(option);
        done(&f)?;
    }
    let (Some(tickets), Some(token), Some(first), true) = (tickets, token, first, neither) else {
        return Err("expected a ticket, token, and decline choice".into());
    };

    let mut requirements = valid.split(',').collect::<HashSet<_>>();
    let put = loop {
        let mut f = lookup(branch)?;
        if f.get("DB") == Some(&"PutSticker") {
            if !requirements.is_empty() {
                return Err("missing sticker placement condition".into());
            }
            break super::stickers::placement(f)?;
        }
        expect(&mut f, "DB", "Branch")?;
        let filter = vars
            .get(take(&mut f, "BranchConditionSVar")?)
            .and_then(|amount| amount.strip_prefix("Count$Valid "))
            .ok_or("unsupported sticker placement condition")?;
        if !requirements.remove(filter) {
            return Err("unexpected or repeated sticker placement condition".into());
        }
        branch = take(&mut f, "TrueSubAbility")?;
        done(&f)?;
    };
    Ok(vec![
        Action {
            effect: Effect::TicketOrToken {
                tickets,
                token,
                first,
            },
            condition: Condition::Always,
            gate: Gate::Always,
        },
        Action {
            effect: Effect::PlaceSticker(put),
            condition: Condition::AllPresent(valid),
            gate: Gate::Always,
        },
    ])
}

pub(crate) fn compile_entry<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Rule<'a>, String> {
    let mut trigger = fields(line)?;
    for (field, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let first = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let (actions, mana_cost) = action_chain(first, vars)?;
    if !matches!(actions[0].effect, Effect::Peek(_) | Effect::FlipCoin(_))
        || actions
            .iter()
            .any(|a| matches!(a.effect, Effect::Permanent(PermanentSubject::Choose(_), _)))
    {
        return Err("unsupported entry library look".into());
    }
    Ok(Rule {
        phase: Timing::Entry,
        players: PlayerFilter::Controller,
        condition: Condition::Always,
        gate: Gate::Always,
        actions: actions.into(),
        optional: mana_cost.is_some(),
        mana_cost,
        check_on_resolution: true,
        requires_descent: false,
    })
}

fn dungeon_untap_branch<'a>(
    branch: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Action<'a>, String> {
    expect(branch, "DB", "Branch")?;
    let completed = take(branch, "BranchConditionSVar")?;
    if vars.get(completed) != Some(&"DungeonsCompleted$Amount") {
        return Err("unsupported phase branch condition".into());
    }
    let all = take(branch, "TrueSubAbility")?;
    let one = take(branch, "FalseSubAbility")?;
    done(branch)?;
    let mut all = fields(vars.get(all).ok_or("missing dungeon untap-all effect")?)?;
    expect(&mut all, "DB", "UntapAll")?;
    expect(&mut all, "ValidCards", "Creature.YouCtrl")?;
    done(&all)?;
    let mut one = fields(vars.get(one).ok_or("missing dungeon untap effect")?)?;
    expect(&mut one, "DB", "Untap")?;
    expect(&mut one, "UntapExactly", "True")?;
    expect(&mut one, "UntapType", "Creature.YouCtrl")?;
    expect(&mut one, "Amount", "1")?;
    done(&one)?;
    Ok(Action {
        effect: Effect::UntapCreaturesByDungeon,
        condition: Condition::Always,
        gate: Gate::Always,
    })
}

fn action_chain<'a>(
    first: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<(Vec<Action<'a>>, Option<Arc<ManaCost>>), String> {
    action_chain_with(first, vars, &HashSet::new())
}

fn action_chain_with<'a>(
    first: &'a str,
    vars: &HashMap<&str, &'a str>,
    ancestors: &HashSet<&'a str>,
) -> Result<(Vec<Action<'a>>, Option<Arc<ManaCost>>), String> {
    let mut next = Some(first);
    let mut seen = ancestors.clone();
    let mut actions = Vec::new();
    let mut targeted = false;
    let mut loses_life = false;
    let mut remembers_damage = false;
    let mut remembers_card = false;
    let mut mana_cost = None;
    while let Some(name) = next {
        if !seen.insert(name) {
            return Err("cyclic phase SubAbility".into());
        }
        let mut fields = fields(vars.get(name).ok_or("missing phase trigger effect")?)?;
        if actions.is_empty()
            && let Some(api) = fields.remove("AB")
        {
            let cost: ManaCost = take(&mut fields, "Cost")?.parse()?;
            if cost.x_symbols != 0 || fields.insert("DB", api).is_some() {
                return Err("unsupported paid trigger cost".into());
            }
            mana_cost = (cost != ManaCost::ZERO).then(|| Arc::new(cost));
        }
        if fields.get("DB") == Some(&"Branch") {
            actions.push(dungeon_untap_branch(&mut fields, vars)?);
            break;
        }
        if fields.get("DB") == Some(&"UntapAll") && fields.contains_key("RememberUntapped") {
            actions.push(toggle_battlefield_taps(fields, vars)?);
            break;
        }
        next = if fields.get("DB") == Some(&"RollDice") {
            None
        } else {
            fields.remove("SubAbility")
        };
        let must_attack_this_combat =
            fields.get("DB") == Some(&"Token") && fields.contains_key("RememberTokens");
        if must_attack_this_combat {
            expect(&mut fields, "RememberTokens", "True")?;
            token_attack_requirement(next.take().ok_or("missing token attack effect")?, vars)?;
        }
        let mut action = compile_effect(&mut fields, vars, &seen)?;
        if must_attack_this_combat {
            let Effect::Tokens {
                each_opponent: false,
                must_attack_this_combat,
                ..
            } = &mut action.effect
            else {
                return Err("unsupported recipient for token attack requirement".into());
            };
            *must_attack_this_combat = true;
        }
        if matches!(action.condition, Condition::RememberedCard(..)) && !remembers_card {
            return Err("missing remembered card in phase chain".into());
        }
        match action.effect {
            Effect::Permanent(PermanentSubject::Choose(_), _) if !targeted => targeted = true,
            Effect::Permanent(PermanentSubject::Choose(_), _) => {
                return Err("multiple phase target groups".into());
            }
            Effect::Permanent(PermanentSubject::Chosen, _) if !targeted => {
                return Err("missing source for phase targets".into());
            }
            Effect::ChangeLife(_, _, true) => loses_life = true,
            Effect::GainLostLife(_) if !loses_life => {
                return Err("missing phase life loss before life gain".into());
            }
            Effect::Damage(_, _, true) => remembers_damage = true,
            Effect::GainRememberedDamage(_) if !remembers_damage => {
                return Err("missing remembered damage in phase chain".into());
            }
            Effect::Peek(peek) => {
                if !actions.is_empty()
                    || action.condition != Condition::Always
                    || action.gate != Gate::Always
                {
                    return Err("peek must start the phase chain".into());
                }
                remembers_card = !matches!(peek, Peek::Private { remember: false });
            }
            Effect::PlayLibraryCard { remembered, .. } => {
                if !matches!(
                    actions.first().map(|a: &Action| &a.effect),
                    Some(Effect::Peek(_))
                ) || remembered && !remembers_card
                    || !remembered
                        && !matches!(
                            action.condition,
                            Condition::RememberedCard(..) | Condition::LibraryTop(..)
                        )
                {
                    return Err("missing phase play eligibility after a library look".into());
                }
            }
            Effect::MoveLibraryCard { remembered, .. }
                if !remembers_card
                    || !remembered
                        && !matches!(action.condition, Condition::RememberedCard(..)) =>
            {
                return Err("missing reveal check before moving library card".into());
            }
            Effect::MoveLibraryCard {
                remembered: true,
                optional: false,
                forget: true,
                ..
            } if action.condition == Condition::Always && action.gate == Gate::Always => {
                remembers_card = false;
            }
            Effect::CleanupRemembered => {
                if !remembers_damage && !remembers_card {
                    return Err("missing remembered value in phase chain".into());
                }
                if action.condition != Condition::Always || action.gate != Gate::Always {
                    return Err("unsupported conditional cleanup of remembered values".into());
                }
                remembers_damage = false;
                remembers_card = false;
            }
            _ => {}
        }
        actions.push(action);
    }
    if remembers_damage {
        return Err("remembered phase damage must be cleared in the same chain".into());
    }
    if remembers_card {
        return Err("remembered phase card must be cleared in the same chain".into());
    }
    Ok((actions, mana_cost))
}

fn toggle_battlefield_taps<'a>(
    mut untap: HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Action<'a>, String> {
    expect(&mut untap, "DB", "UntapAll")?;
    expect(&mut untap, "Defined", "TriggeredPlayer")?;
    expect(&mut untap, "RememberUntapped", "True")?;
    expect(
        &mut untap,
        "ValidCards",
        "Artifact.tapped,Creature.tapped,Land.tapped",
    )?;
    let mut tap = fields(
        vars.get(take(&mut untap, "SubAbility")?)
            .ok_or("missing linked tap effect")?,
    )?;
    done(&untap)?;
    expect(&mut tap, "DB", "TapAll")?;
    expect(&mut tap, "Defined", "TriggeredPlayer")?;
    expect(&mut tap, "TapperController", "True")?;
    expect(
        &mut tap,
        "ValidCards",
        "Artifact.untapped+!IsRemembered,Creature.untapped+!IsRemembered,Land.untapped+!IsRemembered",
    )?;
    let mut cleanup = fields(
        vars.get(take(&mut tap, "SubAbility")?)
            .ok_or("missing tap cleanup")?,
    )?;
    done(&tap)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(Action {
        effect: Effect::ToggleBattlefieldTaps,
        condition: Condition::Always,
        gate: Gate::Always,
    })
}

pub(super) fn compile_visit<'a>(
    first: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Rule<'a>, String> {
    let (actions, mana_cost) = action_chain(first, vars)?;
    Ok(Rule {
        phase: Timing::Visit,
        players: PlayerFilter::Controller,
        condition: Condition::Always,
        gate: Gate::Always,
        actions: actions.into(),
        optional: mana_cost.is_some(),
        mana_cost,
        check_on_resolution: true,
        requires_descent: false,
    })
}

fn presence<'a>(
    fields: &mut HashMap<&str, &'a str>,
    resolving: bool,
) -> Result<Condition<'a>, String> {
    let (key, zone, player, defined, comparison) = if resolving {
        (
            "ConditionPresent",
            "ConditionZone",
            "ConditionPlayer",
            "ConditionDefined",
            "ConditionCompare",
        )
    } else {
        (
            "IsPresent",
            "PresentZone",
            "PresentPlayer",
            "PresentDefined",
            "PresentCompare",
        )
    };
    let Some(valid) = fields.remove(key) else {
        return Ok(Condition::Always);
    };
    let zone = fields.remove(zone).unwrap_or("Battlefield");
    let whose = fields.remove(player);
    let defined = fields.remove(defined);
    let check = fields.remove(comparison).unwrap_or("GE1");
    let count = CountCheck::parse(check).ok_or("unsupported phase presence comparison")?;
    Ok(match (valid, zone, whose, defined, check) {
        ("Card.untapped", "Battlefield", None, Some("Self"), "GE1") => Condition::SourceUntapped,
        ("Card.tapped", "Battlefield", None, Some("Self"), "GE1") => Condition::SourceTapped,
        ("Card.Self+dealtDamageToOppThisTurn", "Battlefield", None, None, "GE1") => {
            Condition::SourceHitOpponent
        }
        (
            "Card.Self+attackedThisTurn" | "Card.Self+!attackedThisTurn",
            "Battlefield",
            None,
            None,
            "GE1",
        ) => Condition::SourceAttacked(!valid.contains('!')),
        ("Card.ControlledBy TriggeredPlayer", "Hand", None, None, _) => {
            Condition::ActiveHand(count)
        }
        (_, "Battlefield", None, Some("Remembered"), _) if resolving && peek_filter(valid) => {
            Condition::RememberedCard(valid, count)
        }
        (_, "Battlefield", None, Some("TopOfLibrary"), _) if resolving && peek_filter(valid) => {
            Condition::LibraryTop(valid, count)
        }
        _ => {
            let active_filter = valid
                .strip_suffix("+ControlledBy TriggeredPlayer")
                .or_else(|| valid.strip_suffix(".ControlledBy TriggeredPlayer"))
                .filter(|f| !f.contains(',') && battlefield_filter_supported(f));
            let (scope, valid) = match (zone, whose, defined) {
                ("Battlefield", None, None) if let Some(filter) = active_filter => {
                    (PresenceScope::ActiveBattlefield, filter)
                }
                ("Battlefield", None, None) if battlefield_filter_supported(valid) => {
                    (PresenceScope::Battlefield, valid)
                }
                ("Battlefield", None, Some("Self")) if battlefield_filter_supported(valid) => {
                    (PresenceScope::Source, valid)
                }
                ("Graveyard", Some("You"), None) if library_filter_supported(valid) => {
                    (PresenceScope::ControllerGraveyard, valid)
                }
                _ => return Err("unsupported phase trigger presence check".into()),
            };
            Condition::Presence {
                scope,
                valid,
                count,
            }
        }
    })
}

fn peek_filter(filter: &str) -> bool {
    matches!(
        filter,
        "Card.sharesCreatureTypeWith"
            | "Creature.ChosenType"
            | "Card.ChosenType"
            | "Creature.sharesCreatureTypeWith Valid Creature.YouCtrl"
    ) || library_filter_supported(filter)
}

fn gate<'a>(
    trigger: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Gate<'a>, String> {
    // Keep distinct checks independent. A second unsupported gate remains in the clause.
    if trigger.contains_key("Delirium") {
        expect(trigger, "Delirium", "True")?;
        return Ok(Gate::Delirium);
    }
    if trigger.contains_key("Revolt") {
        expect(trigger, "Revolt", "True")?;
        return Ok(Gate::Revolt);
    }
    if let Some(player) = trigger.remove("CheckDefinedPlayer") {
        return match player {
            "You.isMonarch" => Ok(Gate::Monarch),
            "You.hasInitiative" => Ok(Gate::Initiative),
            _ => Err("unsupported phase trigger player condition".into()),
        };
    }
    let Some(name) = trigger.remove("CheckSVar") else {
        return Ok(Gate::Always);
    };
    let comparison = trigger.remove("SVarCompare").unwrap_or("GE1");
    variable_gate(name, comparison, vars)
}

fn variable_gate<'a>(
    name: &'a str,
    comparison: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Gate<'a>, String> {
    let Some(check) = CountCheck::parse(comparison) else {
        let (op, value) = comparison
            .split_at_checked(2)
            .ok_or("invalid phase comparison")?;
        let op =
            crate::game::validity::Comparison::operator(op).ok_or("invalid phase comparator")?;
        return Ok(Gate::Compare(
            phase_amount(name, vars)?,
            AmountComparison::new(op, phase_amount(value, vars)?),
        ));
    };
    let value = vars.get(name).copied().unwrap_or(name);
    Ok(match value {
        "Count$Morbid.1.0" => Gate::Morbid(check),
        "Count$LifeOppsLostThisTurn" => Gate::OpponentsLostLife(check),
        "Count$Valid Creature.YouCtrl$DifferentCardPower" => Gate::DistinctCreaturePowers(check),
        "Count$ThisTurnEntered_Battlefield_Permanent.nonLand+YouCtrl" => {
            Gate::NonlandEntries(check)
        }
        "TriggeredPlayer$CardsInHand" => Gate::ActiveHand(check),
        _ => Gate::Value(phase_amount(name, vars)?, check),
    })
}

fn compile_effect<'a>(
    action: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
    ancestors: &HashSet<&'a str>,
) -> Result<Action<'a>, String> {
    let condition = presence(action, true)?;
    let gate = if let Some(name) = action.remove("ConditionCheckSVar") {
        variable_gate(
            name,
            action.remove("ConditionSVarCompare").unwrap_or("GE1"),
            vars,
        )?
    } else {
        Gate::Always
    };
    let effect = match take(action, "DB")? {
        "FlipCoin" => Effect::FlipCoin(Arc::new(coin_plan_with(action, vars, ancestors)?)),
        "Draw" => Effect::Draw(
            recipient(action)?,
            phase_amount(action.remove("NumCards").unwrap_or("1"), vars)?,
        ),
        "DealDamage" => {
            let remember = match action.remove("RememberAmount") {
                None => false,
                Some("True") => true,
                _ => return Err("unsupported phase damage memory".into()),
            };
            let amount = phase_amount(take(action, "NumDmg")?, vars)?;
            if !remember && action.get("Defined") == Some(&"Self") {
                expect(action, "Defined", "Self")?;
                Effect::DamageSource(amount)
            } else {
                Effect::Damage(recipient(action)?, amount, remember)
            }
        }
        "AddTurn" => Effect::ExtraTurns(
            recipient(action)?,
            action
                .remove("NumTurns")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "nonliteral extra turn count")?,
        ),
        "DamageAll" => {
            expect(action, "ValidCards", "Creature")?;
            Effect::DamageCreatures(phase_amount(take(action, "NumDmg")?, vars)?)
        }
        "Discard" => match take(action, "Mode")? {
            "Hand" => Effect::DiscardHand(recipient(action)?),
            "TgtChoose" => Effect::Discard(
                recipient(action)?,
                phase_amount(action.remove("NumCards").unwrap_or("1"), vars)?,
            ),
            _ => return Err("unsupported phase discard mode".into()),
        },
        "PeekAndReveal" => {
            for (field, default) in [
                ("PeekAmount", "1"),
                ("Defined", "You"),
                ("SourceZone", "Library"),
            ] {
                if action.contains_key(field) {
                    expect(action, field, default)?;
                }
            }
            if action.contains_key("NoReveal") {
                expect(action, "NoReveal", "True")?;
                Effect::Peek(Peek::Private {
                    remember: optional_action(action, "RememberPeeked")?,
                })
            } else {
                expect(action, "RememberRevealed", "True")?;
                let valid = action.remove("RevealValid").unwrap_or("Card");
                if !peek_filter(valid) {
                    return Err("unsupported phase reveal filter".into());
                }
                Effect::Peek(Peek::Reveal {
                    valid,
                    optional: optional_action(action, "RevealOptional")?,
                })
            }
        }
        "Play" => {
            expect(action, "WithoutManaCost", "True")?;
            expect(action, "Optional", "True")?;
            let remembered = match take(action, "Defined")? {
                "TopOfLibrary" => false,
                "Remembered" => true,
                _ => return Err("unsupported phase play source".into()),
            };
            let spells_only = match action.remove("ValidSA") {
                None => false,
                Some("Spell") => true,
                _ => return Err("unsupported phase play ability filter".into()),
            };
            let forget = optional_action(action, "ForgetRemembered")?;
            Effect::PlayLibraryCard {
                remembered,
                spells_only,
                forget,
            }
        }
        "WinsGame" => {
            expect(action, "Defined", "You")?;
            Effect::Win
        }
        rule @ ("GainLife" | "LoseLife") => {
            let to = recipient(action)?;
            let amount = action.remove("LifeAmount").unwrap_or("1");
            if rule == "GainLife" && amount == "AFLifeLost" {
                Effect::GainLostLife(to)
            } else if rule == "GainLife" && vars.get(amount) == Some(&"Count$RememberedNumber") {
                Effect::GainRememberedDamage(to)
            } else {
                Effect::ChangeLife(to, phase_amount(amount, vars)?, rule == "LoseLife")
            }
        }
        "Cleanup" => {
            expect(action, "ClearRemembered", "True")?;
            Effect::CleanupRemembered
        }
        "RepeatEach" => {
            expect(action, "RepeatPlayers", "Opponent")?;
            let key = take(action, "RepeatSubAbility")?;
            let mut effect = fields(vars.get(key).ok_or("missing repeated phase action")?)?;
            expect(&mut effect, "DB", "LoseLife")?;
            expect(&mut effect, "Defined", "Player.IsRemembered")?;
            let round_up = match vars.get(take(&mut effect, "LifeAmount")?).copied() {
                Some("PlayerCountRemembered$LifeTotal/HalfUp") => true,
                Some("PlayerCountRemembered$LifeTotal/HalfDown") => false,
                _ => return Err("unsupported phase life loss per opponent".into()),
            };
            done(&effect)?;
            Effect::LoseHalfLife { round_up }
        }
        "Mill" => Effect::Mill(
            recipient(action)?,
            phase_amount(take(action, "NumCards")?, vars)?,
        ),
        op @ ("Scry" | "Surveil") => Effect::SelectLibrary(super::library_selection(op, action)?),
        "RollDice" => Effect::RollThenScry(super::dice::scry_plan(action, vars)?),
        "Animate" => {
            let subject = permanent_subject(action)?;
            Effect::Permanent(
                subject,
                PermanentAction::Animate(super::animation::form(action)?),
            )
        }
        op @ ("PutCounter" | "PutCounterAll") => {
            let subject = effect_permanents(action, op.ends_with("All"))?;
            if op.ends_with("All") && action.contains_key("IsCurse") {
                expect(action, "IsCurse", "True")?;
            }
            let count = phase_amount(action.remove("CounterNum").unwrap_or("1"), vars)?;
            let counter = match take(action, "CounterType")? {
                "P1P1" => PermanentAction::Counters(StatCounter::Plus, count),
                "M1M1" => PermanentAction::Counters(StatCounter::Minus, count),
                "SHIELD" => {
                    PermanentAction::RuleCounters(crate::game::rule_counters::Kind::Shield, count)
                }
                "STUN" => {
                    PermanentAction::RuleCounters(crate::game::rule_counters::Kind::Stun, count)
                }
                "FINALITY" => {
                    PermanentAction::RuleCounters(crate::game::rule_counters::Kind::Finality, count)
                }
                name => PermanentAction::Counters(stat_counter(name)?, count),
            };
            Effect::Permanent(subject, counter)
        }
        "ChangeZone"
            if action.get("Origin") == Some(&"Library")
                && action.get("DefinedPlayer") == Some(&"TriggeredPlayer") =>
        {
            for (field, value) in [
                ("DefinedPlayer", "TriggeredPlayer"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ChangeType", "Card"),
                ("ChangeNum", "1"),
                ("Mandatory", "True"),
            ] {
                expect(action, field, value)?;
            }
            Effect::SearchActiveLibrary
        }
        "ChangeZone" if action.get("Origin") == Some(&"Library") => {
            expect(action, "Origin", "Library")?;
            let remembered = match take(action, "Defined")? {
                "TopOfLibrary" => false,
                "Remembered" => true,
                _ => return Err("unsupported phase library card".into()),
            };
            let to = match take(action, "Destination")? {
                "Hand" => LibraryDestination::Hand,
                "Graveyard" => LibraryDestination::Graveyard,
                "Library" => {
                    expect(action, "LibraryPosition", "-1")?;
                    LibraryDestination::Bottom
                }
                "Battlefield"
                    if remembered && matches!(condition, Condition::RememberedCard("Land", _)) =>
                {
                    LibraryDestination::Battlefield
                }
                _ => return Err("unsupported phase library destination".into()),
            };
            Effect::MoveLibraryCard {
                remembered,
                to,
                optional: optional_action(action, "Optional")?,
                forget: optional_action(action, "ForgetChanged")?,
            }
        }
        "ChangeZone" => {
            let subject = permanent_subject(action)?;
            expect(action, "Origin", "Battlefield")?;
            let destination = match take(action, "Destination")? {
                "Hand" => Destination::Hand,
                "Exile" => Destination::Exile,
                "Library" => {
                    expect(action, "Shuffle", "True")?;
                    Destination::ShuffleIntoLibrary
                }
                _ => return Err("unsupported phase destination".into()),
            };
            Effect::Permanent(subject, PermanentAction::Move(destination))
        }
        op @ ("RemoveCounter" | "RemoveCounterAll") => {
            let subject = effect_permanents(action, op.ends_with("All"))?;
            let kind = stat_counter(take(action, "CounterType")?)?;
            let raw_count = action.remove("CounterNum");
            let count = if action.contains_key("AllCounters") && raw_count.is_none() {
                expect(action, "AllCounters", "True")?;
                u16::MAX
            } else {
                match raw_count.unwrap_or("1") {
                    "All" => u16::MAX,
                    n => n
                        .parse()
                        .map_err(|_| "invalid phase counter removal count")?,
                }
            };
            Effect::Permanent(subject, PermanentAction::RemoveCounters(kind, count))
        }
        "CopyPermanent" if action.get("Defined") == Some(&"Enchanted") => {
            expect(action, "Defined", "Enchanted")?;
            Effect::CopyEnchanted(phase_amount(
                action.remove("NumCopies").unwrap_or("1"),
                vars,
            )?)
        }
        "CopyPermanent" => {
            let subject = permanent_subject(action)?;
            if !matches!(
                subject,
                PermanentSubject::Choose(_) | PermanentSubject::Chosen
            ) {
                return Err("expected a target for the phase copy".into());
            }
            expect(action, "PumpKeywords", "Haste")?;
            expect(action, "AtEOT", "Exile")?;
            let amount = phase_amount(action.remove("NumCopies").unwrap_or("1"), vars)?;
            Effect::Permanent(subject, PermanentAction::CopyTokensUntilEndStep(amount))
        }
        event @ ("Tap" | "Untap" | "TapAll" | "UntapAll") => {
            let subject = effect_permanents(action, event.ends_with("All"))?;
            Effect::Permanent(
                subject,
                PermanentAction::SetTapped(event.starts_with("Tap")),
            )
        }
        op @ ("Destroy" | "DestroyAll") => {
            let subject = effect_permanents(action, op.ends_with("All"))?;
            let regenerate = match action.remove("NoRegen") {
                None | Some("False") => true,
                Some("True") => false,
                _ => return Err("unsupported regeneration clause".into()),
            };
            Effect::Permanent(subject, PermanentAction::Destroy { regenerate })
        }
        "Sacrifice" => {
            if action.remove("Defined").is_some_and(|v| v != "You")
                || action.remove("SacValid").is_some_and(|v| v != "Self")
                || action.remove("Amount").is_some_and(|v| v != "1")
            {
                return Err("unsupported phase sacrifice choice".into());
            }
            Effect::Permanent(PermanentSubject::Source, PermanentAction::Sacrifice)
        }
        "PumpAll" if action.contains_key("SharedKeywordsZone") => {
            expect(action, "SharedKeywordsZone", "Battlefield")?;
            let donors = take(action, "SharedRestrictions")?;
            if !battlefield_filter_supported(donors)
                || !action.contains_key("KW")
                || action.contains_key("NumAtt")
                || action.contains_key("NumDef")
            {
                return Err("unsupported phase keyword sharing".into());
            }
            let subject = effect_permanents(action, true)?;
            let mut pump = TargetPump::default();
            entry_pump_values(action, &mut pump)?;
            Effect::Permanent(
                subject,
                PermanentAction::ShareKeywords(donors, pump.keywords),
            )
        }
        op @ ("Pump" | "PumpAll") => {
            let subject = effect_permanents(action, op.ends_with("All"))?;
            if action.contains_key("Duration") {
                expect(action, "Duration", "UntilEndOfTurn")?;
            }
            let curse = match action.remove("IsCurse") {
                None => None,
                Some("True") => Some(true),
                Some("False") => Some(false),
                _ => return Err("unsupported phase pump curse flag".into()),
            };
            let mut pump = TargetPump::default();
            let subtracts = ["NumAtt", "NumDef"]
                .iter()
                .any(|key| action.get(key).is_some_and(|v| v.starts_with('-')));
            let amounts = [
                source_delta(action, "NumAtt", vars)?,
                source_delta(action, "NumDef", vars)?,
            ];
            entry_pump_values(action, &mut pump)?;
            pump.curse = curse.unwrap_or(subtracts || pump.power < 0 || pump.toughness < 0);
            Effect::Permanent(subject, PermanentAction::Pump(pump, amounts))
        }
        "Token" => {
            let each_opponent = action.get("TokenOwner") == Some(&"Player.Opponent");
            if each_opponent {
                action.remove("TokenOwner");
            }
            let amount = action
                .get("TokenAmount")
                .copied()
                .filter(|v| v.parse::<u16>().is_err())
                .and_then(|v| phase_amount(v, vars).ok());
            if amount.is_some() {
                action.remove("TokenAmount");
            }
            let effect = token_effect(action, vars)?;
            if effect.opponent {
                return Err("unsupported phase token recipient".into());
            }
            if each_opponent && !matches!(effect.count, crate::game::TokenCount::Fixed(_)) {
                return Err("unsupported token count per opponent".into());
            }
            Effect::Tokens {
                effect,
                amount,
                each_opponent,
                must_attack_this_combat: false,
            }
        }
        _ => return Err("unsupported phase trigger effect".into()),
    };
    done(action)?;
    Ok(Action {
        effect,
        condition,
        gate,
    })
}

pub(super) fn coin_plan<'a>(
    fields: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<CoinPlan<'a>, String> {
    coin_plan_with(fields, vars, &HashSet::new())
}

pub(crate) fn coin_trigger<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<CoinTrigger<'a>, String> {
    let mut trigger = fields(line)?;
    let event = match take(&mut trigger, "Mode")? {
        "FlippedCoinOnce" => CoinEvent::Batch,
        "FlippedCoin" => CoinEvent::Result(match trigger.remove("ValidResult") {
            None => None,
            Some("Win") => Some(true),
            Some("Lose") => Some(false),
            _ => return Err("unsupported coin trigger result".into()),
        }),
        _ => return Err("unsupported coin trigger mode".into()),
    };
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    if trigger.contains_key("Secondary") {
        expect(&mut trigger, "Secondary", "True")?;
    }
    let players = match trigger.remove("ValidPlayer") {
        None | Some("Player") => PlayerFilter::Any,
        Some("You" | "Player.You") => PlayerFilter::Controller,
        Some("Opponent" | "Player.Opponent") => PlayerFilter::Opponent,
        _ => return Err("unsupported coin trigger player".into()),
    };
    let key = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let (actions, mana_cost) = action_chain(key, vars)?;
    Ok(CoinTrigger {
        event,
        rule: Rule {
            phase: Timing::Event,
            players,
            condition: Condition::Always,
            gate: Gate::Always,
            actions: actions.into(),
            optional: mana_cost.is_some(),
            mana_cost,
            check_on_resolution: true,
            requires_descent: false,
        },
    })
}

fn coin_plan_with<'a>(
    fields: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
    ancestors: &HashSet<&'a str>,
) -> Result<CoinPlan<'a>, String> {
    for field in ["Defined", "Flipper"] {
        if fields.contains_key(field) {
            expect(fields, field, "You")?;
        }
    }
    let called = !optional_action(fields, "NoCall")?;
    let count = match (
        optional_action(fields, "FlipUntilYouLose")?,
        fields.remove("Amount"),
    ) {
        (true, None | Some("1")) if called => CoinCount::UntilLoss,
        (false, raw) => CoinCount::Fixed(
            raw.unwrap_or("1")
                .parse()
                .map_err(|_| "nonliteral coin count")?,
        ),
        _ => return Err("unsupported repeated coin flips".into()),
    };
    let mut branch = |key| -> Result<Arc<[Action<'a>]>, String> {
        let Some(name) = fields.remove(key) else {
            return Ok(Arc::default());
        };
        let (actions, mana_cost) = action_chain_with(name, vars, ancestors)?;
        if mana_cost.is_some()
            || actions.iter().any(|action| {
                matches!(
                    action.effect,
                    Effect::Permanent(PermanentSubject::Choose(_) | PermanentSubject::Chosen, _)
                )
            })
        {
            return Err("unsupported coin outcome cost or targeting".into());
        }
        Ok(actions.into())
    };
    let (positive, negative) = if called {
        (branch("WinSubAbility")?, branch("LoseSubAbility")?)
    } else {
        (branch("HeadsSubAbility")?, branch("TailsSubAbility")?)
    };
    Ok(CoinPlan {
        count,
        called,
        positive,
        negative,
    })
}

fn token_attack_requirement(name: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let lookup = |name| fields(vars.get(name).ok_or("missing linked token attack rule")?);
    let mut effect = lookup(name)?;
    expect(&mut effect, "DB", "Effect")?;
    expect(&mut effect, "RememberObjects", "Remembered")?;
    expect(&mut effect, "Duration", "UntilEndOfCombat")?;
    let mut rule = lookup(take(&mut effect, "StaticAbilities")?)?;
    expect(&mut rule, "Mode", "MustAttack")?;
    expect(&mut rule, "ValidCreature", "Card.IsRemembered")?;
    rule.remove("Description");
    done(&rule)?;
    let mut cleanup = lookup(take(&mut effect, "SubAbility")?)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    done(&effect)
}

fn optional_action(action: &mut HashMap<&str, &str>, field: &str) -> Result<bool, String> {
    match action.remove(field) {
        None => Ok(false),
        Some("True") => Ok(true),
        _ => Err(format!("unsupported {field} value")),
    }
}

fn recipient(action: &mut HashMap<&str, &str>) -> Result<Recipient, String> {
    match action.remove("Defined") {
        None | Some("You") => Ok(Recipient::Controller),
        Some("TriggeredPlayer") => Ok(Recipient::Active),
        Some("Opponent" | "Player.Opponent") => Ok(Recipient::Opponents),
        Some("Player") => Ok(Recipient::Everyone),
        _ => Err("unsupported phase trigger recipient".into()),
    }
}

fn permanent_subject<'a>(
    action: &mut HashMap<&str, &'a str>,
) -> Result<PermanentSubject<'a>, String> {
    let Some(valid) = action.remove("ValidTgts") else {
        return match action.remove("Defined") {
            None | Some("Self") => Ok(PermanentSubject::Source),
            Some("Targeted" | "TargetedCard") => Ok(PermanentSubject::Chosen),
            _ => Err("unsupported phase effect recipient".into()),
        };
    };
    // This selection names battlefield permanents. Other zones and players have their own targets.
    if !battlefield_filter_supported(valid) {
        return Err("unsupported phase permanent target filter".into());
    }
    let minimum: u16 = action
        .remove("TargetMin")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid phase target minimum")?;
    let maximum: u16 = action
        .remove("TargetMax")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid phase target maximum")?;
    if minimum > maximum || maximum == 0 {
        return Err("invalid phase target bounds".into());
    }
    action.remove("TgtPrompt");
    action.remove("ValidTgtsDesc");
    Ok(PermanentSubject::Choose(TargetSelection {
        valid,
        minimum,
        maximum,
    }))
}

fn effect_permanents<'a>(
    action: &mut HashMap<&str, &'a str>,
    all: bool,
) -> Result<PermanentSubject<'a>, String> {
    if !all {
        return permanent_subject(action);
    }
    let valid = take(action, "ValidCards")?;
    if !battlefield_filter_supported(valid) {
        return Err("unsupported phase permanent filter".into());
    }
    Ok(PermanentSubject::Matching(valid))
}

pub(super) fn stat_counter(name: &str) -> Result<StatCounter, String> {
    match name {
        "P1P1" => Ok(StatCounter::Plus),
        "M1M1" => Ok(StatCounter::Minus),
        "TIME" => Ok(StatCounter::Time),
        name => {
            StatCounter::mana_counter(name).ok_or_else(|| "unsupported phase counter kind".into())
        }
    }
}

fn phase_amount<'a>(text: &'a str, vars: &HashMap<&str, &'a str>) -> Result<Amount<'a>, String> {
    if let Ok(n) = text.parse() {
        return Ok(Amount::Fixed(n));
    }
    let name = text.strip_prefix(['+', '-']).unwrap_or(text);
    let variable = vars.get(name).copied().unwrap_or(name);
    if let Some((filter, stat)) = variable
        .strip_prefix("Count$Valid ")
        .and_then(|v| v.rsplit_once('$'))
        && !text.starts_with('-')
        && battlefield_filter_supported(filter)
    {
        match stat {
            "CardPower" => return Ok(Amount::TotalStats(filter, SourceStat::Power)),
            "CardToughness" => return Ok(Amount::TotalStats(filter, SourceStat::Toughness)),
            _ => {}
        }
    }
    if let Some(valid) = variable.strip_prefix("Count$ThisTurnEntered_Graveyard_from_Battlefield_")
        && !text.starts_with('-')
        && battlefield_filter_supported(valid)
    {
        return Ok(Amount::Deaths(valid));
    }
    let stat = match variable {
        "Count$CardPower" => Some(SourceStat::Power),
        "Count$CardToughness" => Some(SourceStat::Toughness),
        _ => None,
    };
    if let Some(stat) = stat {
        return Ok(Amount::Source {
            stat,
            subtract: text.starts_with('-'),
        });
    }
    crate::game::characteristic_amount::Amount::parse(text, vars)
        .map(Amount::Calculated)
        .ok_or_else(|| format!("unsupported phase amount {text}"))
}

fn source_delta<'a>(
    action: &mut HashMap<&str, &'a str>,
    key: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<Amount<'a>>, String> {
    let Some(value) = action
        .get(key)
        .copied()
        .filter(|n| n.parse::<i16>().is_err())
    else {
        return Ok(None);
    };
    let amount = phase_amount(value, vars)?;
    action.remove(key);
    Ok(Some(amount))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_actions_reject_cycles() {
        let vars = HashMap::from([
            ("Start", "DB$ Draw | SubAbility$ Next"),
            ("Next", "DB$ GainLife | SubAbility$ Start"),
        ]);
        assert_eq!(
            compile("Mode$ Phase | Phase$ Upkeep | Execute$ Start", &vars).unwrap_err(),
            "cyclic phase SubAbility",
        );
    }
}
