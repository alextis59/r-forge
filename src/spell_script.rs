//! Compile a linked chain of Forge SP/DB script clauses once, before a match.
pub(crate) mod activation_cost;
pub(crate) mod alternate_mana;
pub(crate) mod animation;
pub(crate) mod artifact_attachments;
pub(crate) mod artifact_recursion;
pub(crate) mod board_ability;
pub(crate) mod cast_restriction;
pub(crate) mod cauldron;
pub(crate) mod channel;
mod chosen_type;
pub(crate) mod control;
pub(crate) mod copy_activation;
pub(crate) mod counters;
pub(crate) mod damage;
pub(crate) mod damage_received;
pub(crate) mod death;
pub(crate) mod depths;
pub(crate) mod donation;
mod doomsday;
pub(crate) mod draw_exile;
pub(crate) mod draw_triggers;
mod evidence;
pub(crate) mod explore;
pub(crate) mod graveyard_play;
pub(crate) mod graveyard_recovery;
pub(crate) mod graveyard_recurrence;
pub(crate) mod graveyard_text;
pub(crate) mod guarded;
pub(crate) mod hand_entry;
pub(crate) mod knowledge_pool;
mod land_exchange;
pub(crate) mod library_search;
pub(crate) mod life_gain;
pub(crate) mod madness;
pub(crate) mod mill_repeat;
pub(crate) mod modal;
pub(crate) mod morph;
pub(crate) mod oath;
mod pact;
pub(crate) mod phase_sacrifice;
pub(crate) mod phase_trigger;
mod phasing;
pub(crate) mod raker;
pub(crate) mod reanimate;
pub(crate) mod reveal_upkeep;
pub(crate) mod ring;
pub(crate) mod rooms;
pub(crate) mod seek;
mod source_choice;
pub(crate) mod spell_return;
pub(crate) mod split_damage;
pub(crate) mod target_clauses;
pub(crate) mod target_trigger;
mod tutor;
pub(crate) use tutor::slowtrip;
pub(crate) mod aura;
pub(crate) mod land_discard;
pub(crate) mod vault;
use crate::game::{Card, ConvergeAction, Destination, Effect, LifeAmount, Permanent};
use std::collections::{HashMap, HashSet};

pub(crate) mod attraction;
pub(crate) mod dice;
pub(crate) mod equipment;
pub(crate) mod land_entry_sacrifice;
pub(crate) mod loyalty;
pub(crate) mod saga;
pub(crate) mod stickers;
pub(crate) mod zone_triggers;
pub(crate) fn fields(line: &str) -> Result<HashMap<&str, &str>, String> {
    let mut fields = HashMap::new();
    for part in line.split('|') {
        let (k, v) = part
            .split_once('$')
            .ok_or("missing script field separator")?;
        let (k, v) = (k.trim(), v.trim());
        if !matches!(k, "SpellDescription" | "TriggerDescription") && fields.insert(k, v).is_some()
        {
            return Err(format!("duplicate field {k}"));
        }
    }
    Ok(fields)
}
fn take<'a>(f: &mut HashMap<&str, &'a str>, key: &str) -> Result<&'a str, String> {
    f.remove(key).ok_or_else(|| format!("missing field {key}"))
}
fn expect(f: &mut HashMap<&str, &str>, key: &str, value: &str) -> Result<(), String> {
    if take(f, key)? == value {
        Ok(())
    } else {
        Err(format!("unsupported {key}"))
    }
}

pub(crate) fn coin_flip_doubler(line: &str) -> Result<(), String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Mode", "FlipCoinDoubler")?;
    expect(&mut rule, "ValidPlayer", "You")?;
    if rule.contains_key("EffectZone") {
        expect(&mut rule, "EffectZone", "Battlefield")?;
    }
    rule.remove("Description");
    done(&rule)
}

fn group_discard(fields: &mut HashMap<&str, &str>) -> Result<crate::game::GroupDiscard, String> {
    use crate::game::GroupDiscard;
    expect(fields, "Defined", "Player")?;
    let count = fields
        .remove("NumCards")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "nonliteral group discard count")?;
    match take(fields, "Mode")? {
        "TgtChoose" => Ok(GroupDiscard::Chosen(count)),
        "Random" => Ok(GroupDiscard::Random(count)),
        _ => Err("unsupported group discard mode".into()),
    }
}

pub(crate) fn opening_hand_entry(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Hand"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut f, key, value)?;
    }
    done(&f)
}

pub(crate) fn opening_hand_counter_fee(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<u16, String> {
    let linked = |fields_: &mut HashMap<&str, &str>, link| {
        fields(
            vars.get(take(fields_, link)?)
                .ok_or("missing opening hand effect")?,
        )
    };
    let mut reveal = fields(line)?;
    expect(&mut reveal, "DB", "Reveal")?;
    expect(&mut reveal, "RevealDefined", "Self")?;
    let mut effect = linked(&mut reveal, "SubAbility")?;
    done(&reveal)?;
    expect(&mut effect, "DB", "Effect")?;
    expect(&mut effect, "EffectOwner", "Opponent")?;
    expect(&mut effect, "Duration", "Permanent")?;
    let mut trigger = linked(&mut effect, "Triggers")?;
    done(&effect)?;
    for (field, value) in [
        ("Mode", "SpellCast"),
        ("ValidCard", "Card"),
        ("ValidActivatingPlayer", "You"),
        ("OneOff", "True"),
        ("TriggerZones", "Command"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    let mut counter = linked(&mut trigger, "Execute")?;
    done(&trigger)?;
    expect(&mut counter, "DB", "Counter")?;
    let fee = cast_counter_fee(&mut counter, "You")?;
    done(&counter)?;
    Ok(fee)
}

fn cast_counter_fee(effect: &mut HashMap<&str, &str>, payer: &str) -> Result<u16, String> {
    expect(effect, "Defined", "TriggeredSpellAbility")?;
    expect(effect, "UnlessPayer", payer)?;
    take(effect, "UnlessCost")?
        .parse()
        .map_err(|_| "nonliteral cast counter fee".into())
}

pub(crate) fn werewolf_transform(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<Option<crate::game::WerewolfCondition>, String> {
    use crate::game::WerewolfCondition;
    if !line.contains("WerewolfTransformCondition$")
        && !line.contains("WerewolfUntransformCondition$")
    {
        return Ok(None);
    }
    let mut trigger = fields(line)?;
    let condition = if trigger.contains_key("WerewolfTransformCondition") {
        expect(&mut trigger, "WerewolfTransformCondition", "True")?;
        WerewolfCondition::NoSpells
    } else {
        expect(&mut trigger, "WerewolfUntransformCondition", "True")?;
        WerewolfCondition::TwoSpellsByOnePlayer
    };
    expect(&mut trigger, "Mode", "Phase")?;
    expect(&mut trigger, "Phase", "Upkeep")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing werewolf transform")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "SetState")?;
    expect(&mut action, "Mode", "Transform")?;
    expect(&mut action, "Defined", "Self")?;
    done(&action)?;
    Ok(Some(condition))
}
fn done(f: &HashMap<&str, &str>) -> Result<(), String> {
    if f.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "unsupported fields: {:?}",
            f.keys().collect::<Vec<_>>()
        ))
    }
}
pub(crate) fn library_cut(trigger: &str, vars: &HashMap<&str, &str>) -> Result<u16, String> {
    let mut f = fields(trigger)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("ValidCard", "Card.Self+wasCast"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let lookup = |key: &str| fields(vars.get(key).ok_or("missing library cut effect")?);
    let mut repeat = lookup(take(&mut f, "Execute")?)?;
    done(&f)?;
    expect(&mut repeat, "DB", "RepeatEach")?;
    expect(&mut repeat, "RepeatPlayers", "Player")?;
    let mut dig = lookup(take(&mut repeat, "RepeatSubAbility")?)?;
    done(&repeat)?;
    for (k, v) in [
        ("DB", "Dig"),
        ("ChangeNum", "All"),
        ("Defined", "Player.IsRemembered"),
        ("DestinationZone", "Exile"),
        ("ExileFaceDown", "True"),
        ("NoReveal", "True"),
    ] {
        expect(&mut dig, k, v)?;
    }
    let count = vars
        .get(take(&mut dig, "DigNum")?)
        .ok_or("missing library cut count")?;
    done(&dig)?;
    count
        .strip_prefix("Count$ValidLibrary Card.RememberedPlayerCtrl/Minus.")
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| "unsupported library cut count".into())
}

pub(crate) fn cast_mass_return(trigger: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(trigger)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("ValidCard", "Card.Self+wasCastByYou"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let lookup = |k: &str| fields(vars.get(k).ok_or("missing mass return effect")?);
    let mut sacrifice = lookup(take(&mut f, "Execute")?)?;
    done(&f)?;
    for (k, v) in [
        ("DB", "SacrificeAll"),
        ("ValidCards", "Creature.StrictlyOther"),
        ("RememberSacrificed", "True"),
    ] {
        expect(&mut sacrifice, k, v)?;
    }
    let mut revive = lookup(take(&mut sacrifice, "SubAbility")?)?;
    done(&sacrifice)?;
    for (k, v) in [
        ("DB", "ChangeZoneAll"),
        ("ChangeType", "Creature.!IsRemembered"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut revive, k, v)?;
    }
    let mut cleanup = lookup(take(&mut revive, "SubAbility")?)?;
    done(&revive)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)
}

pub(crate) fn controller_upkeep_draw(trigger: &str, action: &str) -> Option<u16> {
    let mut f = fields(trigger).ok()?;
    for (k, v) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v).ok()?;
    }
    f.remove("Execute")?;
    done(&f).ok()?;
    let mut draw = fields(action).ok()?;
    expect(&mut draw, "DB", "Draw").ok()?;
    expect(&mut draw, "Defined", "You").ok()?;
    let n = draw.remove("NumCards").unwrap_or("1").parse().ok()?;
    done(&draw).ok()?;
    Some(n)
}
pub(crate) fn attack_mill(trigger: &str, action: &str) -> Result<u16, String> {
    let mut f = fields(trigger)?;
    for (k, v) in [
        ("Mode", "Attacks"),
        ("ValidCard", "Card.Self"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    take(&mut f, "Execute")?;
    done(&f)?;
    let mut mill = fields(action)?;
    expect(&mut mill, "DB", "Mill")?;
    expect(&mut mill, "ValidTgts", "Player")?;
    let n = take(&mut mill, "NumCards")?
        .parse()
        .map_err(|_| "unsupported attack mill amount")?;
    done(&mill)?;
    Ok(n)
}

pub(crate) fn draw_for_chosen_type_attack(trigger: &str, action: &str) -> Result<u16, String> {
    let mut trigger = fields(trigger)?;
    for (field, value) in [
        ("Mode", "Attacks"),
        ("ValidCard", "Creature.ChosenType+YouCtrl"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, field, value)?;
    }
    take(&mut trigger, "Execute")?;
    if trigger.contains_key("Secondary") {
        expect(&mut trigger, "Secondary", "True")?;
    }
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "Draw")?;
    if action.remove("Defined").is_some_and(|who| who != "You") {
        return Err("unsupported attack draw recipient".into());
    }
    let count = action
        .remove("NumCards")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "unsupported attack draw amount")?;
    done(&action)?;
    Ok(count)
}
pub(crate) fn sacrifice_scry(
    line: &str,
) -> Result<crate::game::sacrifice_scry::Ability<'_>, String> {
    use crate::game::sacrifice_scry::{Ability, Victim};
    let mut f = fields(line)?;
    expect(&mut f, "AB", "Scry")?;
    let cost = take(&mut f, "Cost")?;
    let (others, sac) = cost
        .split_once("Sac<1/")
        .ok_or("expected a sacrifice cost")?;
    let victim = match sac {
        "Creature>" => Victim::Creature,
        "Creature.Other/another creature>" | "Creature.Other>" => Victim::OtherCreature,
        "CARDNAME>" => Victim::Source,
        _ => return Err("unsupported scry sacrifice".into()),
    };
    let mut tap = false;
    let mut symbols = Vec::new();
    for part in others.split_whitespace() {
        if part == "T" && !tap {
            tap = true;
        } else {
            symbols.push(part);
        }
    }
    let mana = if symbols.is_empty() {
        crate::mana::ManaCost::ZERO
    } else {
        symbols.join(" ").parse()?
    };
    if mana.x_symbols > 0 {
        return Err("unsupported variable scry cost".into());
    }
    let selection = library_selection("Scry", &mut f)?;
    done(&f)?;
    Ok(Ability {
        description: crate::ability::field(line, "SpellDescription").unwrap_or(line),
        mana,
        tap,
        victim,
        selection,
    })
}

pub(crate) fn retaliation_cost(line: &str) -> Result<crate::mana::ManaCost, String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "Destroy")?;
    expect(&mut f, "ValidTgts", "Creature.dealtDamageToYouThisTurn")?;
    let cost = take(&mut f, "Cost")?;
    let mana = match cost {
        "T" => crate::mana::ManaCost::ZERO,
        c => c
            .strip_suffix(" T")
            .ok_or("unsupported destruction cost")?
            .parse()?,
    };
    if mana.x_symbols > 0 {
        return Err("unsupported variable destruction cost".into());
    }
    f.remove("TgtPrompt");
    done(&f)?;
    Ok(mana)
}
pub(crate) fn crown_cost(line: &str) -> Result<crate::game::monarch::CrownCost, String> {
    let mut ability = fields(line)?;
    expect(&mut ability, "AB", "BecomeMonarch")?;
    expect(&mut ability, "Defined", "You")?;
    let cost = take(&mut ability, "Cost")?;
    done(&ability)?;
    let (mana, exile_self) = cost
        .strip_suffix(" T Sac<1/CARDNAME>")
        .map(|c| (c, false))
        .or_else(|| cost.strip_suffix(" T Exile<1/CARDNAME>").map(|c| (c, true)))
        .ok_or("unsupported monarch activation cost")?;
    Ok(crate::game::monarch::CrownCost {
        mana: mana.parse()?,
        exile_self,
    })
}

fn library_selection(
    op: &str,
    f: &mut HashMap<&str, &str>,
) -> Result<crate::game::LibrarySelection, String> {
    use crate::game::LibrarySelection;
    let num = |v: &str| {
        v.parse::<u16>()
            .map_err(|_| format!("expected literal amount, found {v}"))
    };
    if f.remove("Defined").is_some_and(|v| v != "You") {
        return Err("unsupported library selection recipient".into());
    }
    if op == "Scry" && f.get("AILogic") == Some(&"BestOpportunity") {
        f.remove("AILogic");
    }
    let rule = match op {
        "Scry" => LibrarySelection::Scry(num(f.remove("ScryNum").unwrap_or("1"))?),
        "Surveil" => LibrarySelection::Surveil(num(f.remove("Amount").unwrap_or("1"))?),
        _ => {
            if f.remove("DestinationZone").is_some_and(|v| v != "Hand")
                || f.remove("SourceZone").is_some_and(|v| v != "Library")
                || f.remove("LibraryPosition2").is_some_and(|v| v != "-1")
            {
                return Err("unsupported dig zones or library position".into());
            }
            if let Some(v) = f.remove("NoReveal")
                && v != "True"
            {
                return Err("unsupported dig visibility".into());
            }
            let graveyard = match f.remove("DestinationZone2") {
                None | Some("Library") => false,
                Some("Graveyard") => true,
                _ => return Err("unsupported dig destination".into()),
            };
            LibrarySelection::Dig {
                look: usize::from(num(take(f, "DigNum")?)?),
                take: num(f.remove("ChangeNum").unwrap_or("1"))?,
                graveyard,
            }
        }
    };
    Ok(rule)
}

fn dig_by_graveyard_types(
    f: &mut HashMap<&str, &str>,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::LibrarySelection, String> {
    use crate::game::{GraveyardCount, LibrarySelection};
    let (sum, comparison) = vars
        .get(take(f, "ChangeNum")?)
        .and_then(|expr| expr.strip_prefix("Count$Compare "))
        .and_then(|expr| expr.split_once(' '))
        .ok_or("unsupported conditional dig comparison")?;
    let (improved, ordinary) = comparison
        .strip_prefix("GE2.")
        .and_then(|amounts| amounts.split_once('.'))
        .ok_or("unsupported conditional dig threshold")?;
    let (left, right) = vars
        .get(sum)
        .and_then(|expr| expr.strip_prefix("SVar$"))
        .and_then(|expr| expr.split_once("/Plus."))
        .ok_or("unsupported conditional dig total")?;
    let required = |key| {
        vars.get(key)
            .and_then(|expr| expr.strip_prefix("Count$ValidGraveyard "))
            .and_then(|expr| expr.strip_suffix(".YouOwn/LimitMax.1"))
            .and_then(GraveyardCount::core_type_bit)
            .ok_or("unsupported conditional dig card type")
    };
    let LibrarySelection::Dig {
        look, graveyard, ..
    } = library_selection("Dig", f)?
    else {
        unreachable!("compiled a dig")
    };
    Ok(LibrarySelection::DigByGraveyardTypes {
        look,
        take: ordinary.parse().map_err(|_| "invalid ordinary dig count")?,
        improved_take: improved.parse().map_err(|_| "invalid improved dig count")?,
        required_types: required(left)? | required(right)?,
        graveyard,
    })
}

fn optional_filtered_dig<'a>(
    fields: &mut HashMap<&str, &'a str>,
) -> Result<crate::game::FilteredDig<'a>, String> {
    expect(fields, "Optional", "True")?;
    let valid = take(fields, "ChangeValid")?;
    if !crate::game::validity::library_filter_supported(valid) || fields.contains_key("NoReveal") {
        return Err("unsupported filtered dig".into());
    }
    let random_bottom = match fields.remove("RestRandomOrder") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported dig remainder order".into()),
    };
    let destination = if fields.get("DestinationZone") == Some(&"Battlefield") {
        fields.remove("DestinationZone");
        let tapped = match fields.remove("Tapped") {
            None => false,
            Some("True") => true,
            _ => return Err("unsupported tapped dig entry".into()),
        };
        crate::game::DigDestination::Battlefield { tapped }
    } else {
        crate::game::DigDestination::Hand
    };
    fields.remove("ChangeValidDesc");
    fields.remove("PrimaryPrompt");
    // The destination is a hand, so a library position for the selected cards has no effect.
    if fields
        .remove("LibraryPosition")
        .is_some_and(|position| position.parse::<i16>().is_err())
    {
        return Err("invalid dig library position".into());
    }
    let crate::game::LibrarySelection::Dig {
        look,
        take: maximum,
        graveyard: false,
    } = library_selection("Dig", fields)?
    else {
        return Err("unsupported filtered dig destination".into());
    };
    Ok(crate::game::FilteredDig {
        look,
        maximum,
        valid,
        random_bottom,
        destination,
    })
}
/// Compile a Forge DB ability that moves matching cards from graveyards to the battlefield.
pub fn graveyard_return(script: &str) -> Result<crate::game::GraveyardReturn<'_>, String> {
    let mut f = fields(script)?;
    expect(&mut f, "DB", "ChangeZoneAll")?;
    let rule = reanimate::return_all(&mut f)?;
    done(&f)?;
    Ok(rule)
}
fn reveal_discard<'a>(
    f: &mut HashMap<&str, &'a str>,
) -> Result<crate::game::RevealDiscard<'a>, String> {
    use crate::game::RevealDiscard;
    expect(f, "Mode", "RevealYouChoose")?;
    f.remove("DiscardValidDesc");
    f.remove("TgtPrompt");
    if f.remove("NumCards").is_some_and(|v| v != "1") {
        return Err("unsupported revealed discard count".into());
    }
    let opponents_only = match take(f, "ValidTgts")? {
        "Player" => false,
        "Opponent" => true,
        _ => return Err("unsupported revealed discard target".into()),
    };
    Ok(RevealDiscard {
        filter: discard_filter(take(f, "DiscardValid")?)?,
        opponents_only,
        required_mana: None,
    })
}

fn discard_based_on_cast_mana<'a>(
    f: &mut HashMap<&str, &'a str>,
    branch: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::RevealDiscard<'a>, String> {
    expect(f, "ValidTgts", "Opponent")?;
    f.remove("TgtPrompt");
    let mut branch = fields(branch)?;
    expect(&mut branch, "DB", "Branch")?;
    let condition = take(&mut branch, "BranchConditionSVar")?;
    if vars.get(condition).copied() != Some("Count$CastTotalManaSpent Treasure") {
        return Err("unsupported discard payment condition".into());
    }
    let required_mana =
        treasure_spent_condition(branch.remove("BranchConditionSVarCompare").unwrap_or("GE1"))?;
    let mut ordinary = fields(
        vars.get(take(&mut branch, "FalseSubAbility")?)
            .ok_or("missing discard effect")?,
    )?;
    for (field, value) in [
        ("DB", "Discard"),
        ("Defined", "Targeted"),
        ("Mode", "TgtChoose"),
    ] {
        expect(&mut ordinary, field, value)?;
    }
    if ordinary.remove("NumCards").is_some_and(|n| n != "1") {
        return Err("unsupported ordinary discard count".into());
    }
    done(&ordinary)?;
    let mut reveal = fields(
        vars.get(take(&mut branch, "TrueSubAbility")?)
            .ok_or("missing revealed discard effect")?,
    )?;
    expect(&mut reveal, "DB", "Discard")?;
    expect(&mut reveal, "Defined", "Targeted")?;
    if reveal.insert("ValidTgts", "Opponent").is_some() {
        return Err("unsupported second target for revealed discard".into());
    }
    let mut rule = reveal_discard(&mut reveal)?;
    rule.required_mana = Some(required_mana);
    done(&reveal)?;
    done(&branch)?;
    Ok(rule)
}

fn discard_filter(value: &str) -> Result<crate::game::HandFilter<'_>, String> {
    use crate::game::HandFilter;
    Ok(match value {
        "Card.nonLand" => HandFilter::Nonland { max_value: None },
        "Card.nonCreature+nonLand" => HandFilter::NoncreatureNonland,
        v if v.starts_with("Card.nonLand+cmcLE") => HandFilter::Nonland {
            max_value: Some(
                v["Card.nonLand+cmcLE".len()..]
                    .parse()
                    .map_err(|_| "unsupported discard mana value")?,
            ),
        },
        v if v.split(',').all(|t| {
            matches!(
                t,
                "Creature"
                    | "Planeswalker"
                    | "Artifact"
                    | "Enchantment"
                    | "Land"
                    | "Instant"
                    | "Sorcery"
                    | "Battle"
                    | "Pirate"
                    | "Land.Basic"
                    | "Creature.withFlying"
            )
        }) =>
        {
            HandFilter::Types(v)
        }
        _ => return Err("unsupported discard filter".into()),
    })
}

fn recover_milled_permanent<'a>(
    mut mill: HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Effect<'a>, String> {
    let lookup = |key: &str| fields(vars.get(key).ok_or("missing remembered mill ability")?);
    expect(&mut mill, "SP", "Mill")?;
    expect(&mut mill, "RememberMilled", "True")?;
    let amount = take(&mut mill, "NumCards")?
        .parse()
        .map_err(|_| "unsupported mill count")?;
    let mut recover = lookup(take(&mut mill, "SubAbility")?)?;
    done(&mill)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard,Exile"),
        ("Destination", "Hand"),
        ("Hidden", "True"),
        ("ChangeType", "Permanent.IsRemembered"),
        ("ChangeNum", "1"),
        ("RememberChanged", "True"),
        ("ForgetOtherRemembered", "True"),
    ] {
        expect(&mut recover, key, value)?;
    }
    recover.remove("SelectPrompt");
    let mut follow = lookup(take(&mut recover, "SubAbility")?)?;
    done(&recover)?;
    expect(&mut follow, "DB", "Token")?;
    expect(&mut follow, "ConditionSVarCompare", "GT0")?;
    let (subtype, remembered) = vars
        .get(take(&mut follow, "ConditionCheckSVar")?)
        .and_then(|v| v.strip_prefix("Count$Valid "))
        .and_then(|v| v.split_once(".YouCtrl/Plus."))
        .ok_or("unsupported remembered token condition")?;
    if !crate::game::animation::creature_type(subtype)
        || vars
            .get(remembered)
            .and_then(|v| v.strip_prefix("Remembered$Valid "))
            != Some(subtype)
    {
        return Err("unsupported remembered subtype".into());
    }
    let mut cleanup = lookup(take(&mut follow, "SubAbility")?)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    let token = token_effect(&mut follow, vars)?;
    done(&follow)?;
    Ok(Effect::RecoverMilledPermanent {
        amount,
        subtype,
        token,
    })
}

pub(crate) fn optional_cost_amount(line: &str, kind: &str) -> Result<u16, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "OptionalCost"),
        ("EffectZone", "All"),
        ("ValidCard", "Card.Self"),
        ("ValidSA", "Spell"),
    ] {
        expect(&mut f, k, v)?;
    }
    let count = take(&mut f, "Cost")?
        .strip_prefix(kind)
        .and_then(|v| v.strip_prefix('<'))
        .and_then(|v| v.strip_suffix('>'))
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|&n| n > 0)
        .ok_or("unsupported optional cost amount")?;
    f.remove("Description");
    done(&f)?;
    Ok(count)
}

pub(crate) fn self_cast_extra_turns(trigger: &str, action: &str) -> Result<u16, String> {
    let mut t = fields(trigger)?;
    expect(&mut t, "Mode", "SpellCast")?;
    expect(&mut t, "ValidCard", "Card.Self")?;
    take(&mut t, "Execute")?;
    done(&t)?;
    let mut a = fields(action)?;
    expect(&mut a, "DB", "AddTurn")?;
    expect(&mut a, "Defined", "You")?;
    let turns = take(&mut a, "NumTurns")?
        .parse()
        .map_err(|_| "invalid extra turn count")?;
    done(&a)?;
    Ok(turns)
}

pub fn compile_spell<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
    printed_cost: crate::mana::ManaCost,
    rolls: &mut Vec<crate::game::dice::Plan<'a>>,
    flips: &mut Vec<crate::game::coin_flip::Plan<'a>>,
) -> Result<(Vec<Effect<'a>>, u16), String> {
    if crate::ability::field(script, "SP") == Some("Reveal")
        && crate::ability::field(script, "RememberRevealed") == Some("True")
    {
        let mut reveal = fields(script)?;
        expect(&mut reveal, "SP", "Reveal")?;
        expect(&mut reveal, "Defined", "You")?;
        expect(&mut reveal, "RememberRevealed", "True")?;
        let count = take(&mut reveal, "ConditionCheckSVar")?;
        if vars.get(count) != Some(&"Count$ValidHand Card.YouOwn") {
            return Err("unsupported reveal tutor condition".into());
        }
        let linked = |f: &mut HashMap<&str, &'a str>| {
            fields(
                vars.get(take(f, "SubAbility")?)
                    .ok_or("missing reveal tutor effect")?,
            )
        };
        let mut same_name = linked(&mut reveal)?;
        let mut hellbent = linked(&mut same_name)?;
        for search in [&mut same_name, &mut hellbent] {
            for (key, value) in [
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ChangeNum", "1"),
                ("ConditionCheckSVar", count),
            ] {
                expect(search, key, value)?;
            }
        }
        expect(&mut same_name, "ChangeType", "Remembered.sameName")?;
        expect(&mut hellbent, "ChangeType", "Card")?;
        expect(&mut hellbent, "Mandatory", "True")?;
        expect(&mut hellbent, "ConditionSVarCompare", "LT1")?;
        let mut cleanup = linked(&mut hellbent)?;
        expect(&mut cleanup, "DB", "Cleanup")?;
        expect(&mut cleanup, "ClearRemembered", "True")?;
        for part in [&reveal, &same_name, &hellbent, &cleanup] {
            done(part)?;
        }
        return Ok((vec![Effect::RevealMatchTutor], 0));
    }
    if crate::ability::field(script, "SP") == Some("ChooseType")
        && crate::ability::field(script, "Type") == Some("Creature")
    {
        return Ok((
            vec![Effect::ChooseCreatureType(chosen_type::compile(
                script, vars,
            )?)],
            0,
        ));
    }
    if let Some(link) = crate::ability::field(script, "SubAbility").and_then(|key| vars.get(key)) {
        let valid_cards = crate::ability::field(link, "ValidCards");
        let named_effect = match crate::ability::field(script, "SP") {
            Some("Pump") => {
                if let Some(group) = valid_cards
                    .or_else(|| crate::ability::field(link, "ChangeType"))
                    .and_then(|value| value.strip_prefix("TargetedCard.Self,"))
                    .filter(|value| {
                        value
                            .split('+')
                            .any(|term| term == "sharesNameWith Targeted")
                    })
                {
                    Some(named_group_removal(script, link, group, vars)?)
                } else if let Some(group) = valid_cards.filter(|value| {
                    matches!(
                        *value,
                        "Targeted.Creature+Other+sameName" | "Targeted.sameName+Other"
                    )
                }) {
                    Some(named_group_pump(script, link, group)?)
                } else {
                    None
                }
            }
            Some("Destroy")
                if crate::ability::field(script, "ConditionCheckSVar")
                    .and_then(|key| vars.get(key))
                    == Some(&"Count$Valid Permanent.sharesNameWith Targeted") =>
            {
                return named_group_winnow(script, link).map(|effects| (effects, 0));
            }
            _ => None,
        };
        if let Some(rule) = named_effect {
            return Ok((vec![Effect::AffectNamedGroup(rule)], 0));
        }
    }
    if crate::ability::field(script, "SP") == Some("ChooseCard")
        && crate::ability::field(script, "Choices") == Some("Creature.TargetedPlayerCtrl")
    {
        let mut choose = fields(script)?;
        for (k, v) in [
            ("SP", "ChooseCard"),
            ("ValidTgts", "Opponent"),
            ("Mandatory", "True"),
            ("Choices", "Creature.TargetedPlayerCtrl"),
        ] {
            expect(&mut choose, k, v)?;
        }
        let mut exile = fields(
            vars.get(take(&mut choose, "SubAbility")?)
                .ok_or("missing group exile effect")?,
        )?;
        done(&choose)?;
        for (k, v) in [
            ("DB", "ChangeZoneAll"),
            ("Origin", "Battlefield,Graveyard"),
            ("Destination", "Exile"),
            ("DefinedPlayer", "Targeted"),
            (
                "ChangeType",
                "Card.ChosenCard,Card.TargetedPlayerOwn+inZoneGraveyard",
            ),
        ] {
            expect(&mut exile, k, v)?;
        }
        done(&exile)?;
        return Ok((vec![Effect::ExileChosenCreatureAndGraveyard], 0));
    }
    if crate::ability::field(script, "SP") == Some("Mill")
        && crate::ability::field(script, "RememberMilled") == Some("True")
    {
        return Ok((vec![recover_milled_permanent(fields(script)?, vars)?], 0));
    }
    if crate::ability::field(script, "SP") == Some("PutCounter")
        && let Some(key) = crate::ability::field(script, "SubAbility")
        && let Some(link) = vars.get(key)
        && crate::ability::field(link, "DB") == Some("Phases")
    {
        let mut start = fields(script)?;
        expect(&mut start, "SP", "PutCounter")?;
        expect(&mut start, "ValidTgts", "Creature")?;
        expect(&mut start, "CounterType", "P1P1")?;
        start.remove("SubAbility");
        let plus_counters = start
            .remove("CounterNum")
            .unwrap_or("1")
            .parse()
            .map_err(|_| "unsupported counter count")?;
        done(&start)?;
        let mut end = fields(link)?;
        expect(&mut end, "DB", "Phases")?;
        expect(&mut end, "Defined", "Targeted")?;
        done(&end)?;
        return Ok((
            vec![Effect::PhaseOut {
                creature_only: true,
                plus_counters,
            }],
            0,
        ));
    }
    let mut discard_cost = 0;
    let mut effects = Vec::new();
    let mut current = script;
    let mut mode = "SP";
    let mut seen = HashSet::new();
    loop {
        let mut f = fields(current)?;
        let next = f.remove("SubAbility");
        let op = take(&mut f, mode)?;
        f.remove("StackDescription");
        if f.contains_key("ValidTgts")
            && effects
                .iter()
                .any(|effect| matches!(effect, Effect::ReturnSpellOrPermanent(_)))
        {
            return Err(
                "unsupported independent target after returning a spell or permanent".into(),
            );
        }
        if mode == "SP"
            && op == "ChangeZoneAll"
            && f.get("Origin") == Some(&"Graveyard")
            && f.get("Destination") == Some(&"Exile")
            && matches!(f.get("ValidTgts"), Some(&"Player" | &"Opponent"))
            && next.is_none_or(|key| {
                vars.get(key).is_some_and(|action| {
                    matches!(
                        crate::ability::field(action, "DB"),
                        Some("Draw" | "GainLife")
                    )
                })
            })
        {
            let rule = graveyard_play::player_graveyard_exile(&mut f, next, vars)?;
            done(&f)?;
            return Ok((vec![Effect::ExilePlayerGraveyard(rule)], discard_cost));
        }
        if mode == "SP"
            && op == "Sacrifice"
            && f.get("SacValid") == Some(&"Land")
            && let Some(search) = next.and_then(|key| vars.get(key))
            && crate::ability::field(search, "DB") == Some("ChangeZone")
            && crate::ability::field(search, "Origin") == Some("Library")
        {
            let rule = land_exchange::compile(f, search, vars)?;
            return Ok((vec![Effect::ExchangeLands(rule)], discard_cost));
        }
        if mode == "SP"
            && op == "Pump"
            && f.get("ValidTgts") == Some(&"Opponent")
            && let Some(branch) = next.and_then(|key| vars.get(key))
            && crate::ability::field(branch, "BranchConditionSVar")
                .and_then(|key| vars.get(key))
                .copied()
                == Some("Count$CastTotalManaSpent Treasure")
        {
            let rule = discard_based_on_cast_mana(&mut f, branch, vars)?;
            done(&f)?;
            return Ok((vec![Effect::RevealDiscard(rule)], discard_cost));
        }
        if mode == "SP" && op == "Seek" && f.get("RememberFound") == Some(&"True") {
            return Ok((seek::remembered(f, next, vars)?, discard_cost));
        }
        if mode == "SP"
            && op == "PumpAll"
            && f.get("ValidCards") == Some(&"Creature.cmcLEX")
            && f.get("RememberPumped") == Some(&"True")
        {
            expect(&mut f, "ValidCards", "Creature.cmcLEX")?;
            expect(&mut f, "RememberPumped", "True")?;
            done(&f)?;
            if vars.get("X") != Some(&"Count$xPaid") {
                return Err("unsupported creature mana value threshold".into());
            }
            let mut child = next;
            for (api, params) in [
                (
                    "AnimateAll",
                    &[
                        ("ValidCards", "Card.IsRemembered"),
                        ("RemoveAllAbilities", "True"),
                    ][..],
                ),
                ("DestroyAll", &[("ValidCards", "Card.IsRemembered")][..]),
                ("Cleanup", &[("ClearRemembered", "True")][..]),
            ] {
                let mut action = fields(
                    child
                        .and_then(|k| vars.get(k))
                        .ok_or("missing remembered creature action")?,
                )?;
                expect(&mut action, "DB", api)?;
                for &(k, v) in params {
                    expect(&mut action, k, v)?;
                }
                child = action.remove("SubAbility");
                done(&action)?;
            }
            if child.is_some() {
                return Err("unexpected follow-up to creature destruction".into());
            }
            return Ok((vec![Effect::StripAndDestroyUpToX], discard_cost));
        }
        if mode == "SP"
            && op == "DestroyAll"
            && next.and_then(|n| vars.get(n)).is_some_and(|line| {
                crate::ability::field(line, "ConditionDefined") == Some("Collected")
            })
        {
            expect(&mut f, "ValidCards", "Creature")?;
            done(&f)?;
            evidence::extraction(next, vars)?;
            return Ok((
                vec![
                    Effect::DestroyAllCreatures {
                        no_regeneration: false,
                    },
                    Effect::ExtractAfterEvidence,
                ],
                discard_cost,
            ));
        }
        if mode == "SP"
            && op == "ChangeZone"
            && f.get("Origin") == Some(&"Battlefield")
            && f.get("Destination") == Some(&"Library")
            && f.get("Shuffle") == Some(&"True")
            && let Some(dig) = next.and_then(|key| vars.get(key))
            && crate::ability::field(dig, "DB") == Some("Dig")
        {
            for (key, value) in [
                ("Origin", "Battlefield"),
                ("Destination", "Library"),
                ("ValidTgts", "Permanent"),
                ("Shuffle", "True"),
            ] {
                expect(&mut f, key, value)?;
            }
            done(&f)?;
            let mut dig = fields(dig)?;
            for (key, value) in [
                ("DB", "Dig"),
                ("Defined", "TargetedOwner"),
                ("DigNum", "1"),
                ("Reveal", "True"),
                ("DestinationZone", "Battlefield"),
                ("DestinationZone2", "Library"),
                ("LibraryPosition2", "0"),
                ("ChangeNum", "All"),
                ("ChangeValid", "Permanent"),
            ] {
                expect(&mut dig, key, value)?;
            }
            done(&dig)?;
            effects.push(Effect::WarpPermanent);
            return Ok((effects, discard_cost));
        }
        if mode == "SP"
            && op == "Effect"
            && f.get("Abilities")
                .and_then(|k| vars.get(k))
                .is_some_and(|a| {
                    crate::ability::field(a, "Cost") == Some("PayLife<1>")
                        && crate::ability::field(a, "AB") == Some("Mana")
                })
        {
            let mut mana = fields(vars[take(&mut f, "Abilities")?])?;
            for (key, value) in [
                ("AB", "Mana"),
                ("Cost", "PayLife<1>"),
                ("ActivationZone", "Command"),
                ("Produced", "C"),
                ("Amount", "1"),
            ] {
                expect(&mut mana, key, value)?;
            }
            let floor = mana
                .remove("AILifeThreshold")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "invalid Channel life threshold")?;
            done(&mana)?;
            done(&f)?;
            if next.is_some() {
                return Err("unsupported Channel follow-up".into());
            }
            return Ok((vec![Effect::GrantChannelMana(floor)], discard_cost));
        }
        if mode == "SP" && f.contains_key("AIPhyrexianPayment") {
            expect(&mut f, "AIPhyrexianPayment", "Never")?;
        }
        if mode == "SP"
            && op == "PutCounter"
            && f.get("ValidTgts") == Some(&"Land.YouCtrl")
            && let Some(animation) = next.and_then(|key| vars.get(key))
            && crate::ability::field(animation, "DB") == Some("Animate")
        {
            expect(&mut f, "CounterType", "P1P1")?;
            f.remove("ValidTgts");
            f.remove("TgtPrompt");
            let counters = take(&mut f, "CounterNum")?
                .parse()
                .map_err(|_| "unsupported land counter count")?;
            done(&f)?;
            let mut animate = fields(animation)?;
            for (key, value) in [
                ("DB", "Animate"),
                ("Defined", "Targeted"),
                ("Power", "0"),
                ("Toughness", "0"),
                ("Keywords", "Haste"),
                ("Duration", "Permanent"),
            ] {
                expect(&mut animate, key, value)?;
            }
            let name = take(&mut animate, "Name")?;
            let types = take(&mut animate, "Types")?;
            if !types.split(',').any(|t| t == "Creature")
                || !types.split(',').all(|t| {
                    matches!(t, "Legendary" | "Creature" | "Land" | "Artifact")
                        || crate::game::animation::creature_type(t)
                })
            {
                return Err("unsupported land animation types".into());
            }
            done(&animate)?;
            return Ok((
                vec![Effect::AwakenLand {
                    counters,
                    types,
                    name,
                }],
                discard_cost,
            ));
        }
        if mode == "SP"
            && op == "ChangeZone"
            && f.get("Origin") == Some(&"Battlefield")
            && f.get("Destination") == Some(&"Hand")
            && !f.contains_key("TargetMin")
            && !f.contains_key("TargetMax")
            && !f.contains_key("RememberLKI")
            && matches!(
                f.get("ValidTgts"),
                Some(&"Permanent" | &"Permanent.nonLand" | &"Permanent.nonLand+cmcEQX")
            )
        {
            let valid = take(&mut f, "ValidTgts")?;
            let exact_x = valid == "Permanent.nonLand+cmcEQX";
            if exact_x && vars.get("X") != Some(&"Count$xPaid") {
                return Err("unsupported mana value for bounce".into());
            }
            f.remove("Origin");
            f.remove("Destination");
            f.remove("TgtPrompt");
            done(&f)?;
            effects.push(Effect::BouncePermanent {
                nonland: valid != "Permanent",
                exact_x,
            });
            if let Some(key) = next {
                let action = vars.get(key).ok_or("missing bounce follow-up")?;
                if crate::ability::field(action, "DB") == Some("CopySpellAbility") {
                    let mut a = fields(action)?;
                    for (key, value) in [
                        ("DB", "CopySpellAbility"),
                        ("Defined", "Parent"),
                        ("Controller", "TargetedController"),
                        ("UnlessPayer", "TargetedController"),
                        ("UnlessCost", "Sac<1/Land>"),
                        ("UnlessSwitched", "True"),
                        ("UnlessAI", "ChainOfVapor"),
                        ("StackDescription", "None"),
                        ("MayChooseTarget", "True"),
                    ] {
                        expect(&mut a, key, value)?;
                    }
                    done(&a)?;
                    effects.push(Effect::OfferChainCopy);
                } else {
                    if !seen.insert(key) {
                        return Err("cyclic bounce follow-up".into());
                    }
                    current = action;
                    mode = "DB";
                    continue;
                }
            }
            return Ok((effects, discard_cost));
        }
        if mode == "SP"
            && op == "Pump"
            && next.and_then(|k| vars.get(k)).is_some_and(|db| {
                crate::ability::field(db, "NewController") == Some("ParentTarget")
            })
        {
            let recipients = take(&mut f, "ValidTgts")?;
            if !matches!(recipients, "Player" | "Opponent") {
                return Err("unsupported gift recipient".into());
            }
            if f.contains_key("AILogic") {
                expect(&mut f, "AILogic", "DonateTargetPlayer")?;
            }
            done(&f)?;
            let mut gift = fields(vars[next.unwrap()])?;
            expect(&mut gift, "DB", "GainControl")?;
            expect(&mut gift, "ValidTgts", "Permanent.YouCtrl")?;
            expect(&mut gift, "NewController", "ParentTarget")?;
            if gift.contains_key("Defined") {
                expect(&mut gift, "Defined", "Targeted")?;
            }
            if gift.contains_key("AILogic") {
                expect(&mut gift, "AILogic", "DonateTargetPerm")?;
            }
            gift.remove("TgtPrompt");
            done(&gift)?;
            effects.push(Effect::GiveControl {
                opponent_only: recipients == "Opponent",
            });
            return Ok((effects, discard_cost));
        }
        if mode == "SP"
            && op == "GainControl"
            && f.get("ConditionCheckSVar") == Some(&"X")
            && vars.get("X") == Some(&"Targeted$Valid Creature.powerLEY")
            && vars.get("Y") == Some(&"Count$Converge")
        {
            for (key, value) in [
                ("ValidTgts", "Creature"),
                ("ConditionCheckSVar", "X"),
                ("ConditionSVarCompare", "EQ1"),
            ] {
                expect(&mut f, key, value)?;
            }
            f.remove("TgtPrompt");
            done(&f)?;
            if next.is_some() {
                return Err("unsupported converge control follow-up".into());
            }
            effects.push(Effect::Converge(ConvergeAction::GainCreature));
            return Ok((effects, discard_cost));
        }
        if mode == "SP"
            && (op == "GainControl"
                || (op == "Untap"
                    && next
                        .and_then(|k| vars.get(k))
                        .is_some_and(|db| crate::ability::field(db, "DB") == Some("GainControl"))))
        {
            return Ok((control::spell(f, op == "Untap", next, vars)?, discard_cost));
        }
        if mode == "SP"
            && op == "Pump"
            && f.get("ValidTgts") == Some(&"Creature.OppCtrl")
            && f.get("RememberTargets") == Some(&"True")
        {
            damage::brawl(f, next, vars)?;
            return Ok((vec![Effect::CreatureBrawlsWithAllies], discard_cost));
        }
        if matches!(op, "Pump" | "SetState")
            && f.get("AILogic") == Some(&"PowerDmg")
            && mode == "SP"
        {
            let turn_up = op == "SetState";
            if turn_up {
                expect(&mut f, "Mode", "TurnFaceUp")?;
            }
            expect(&mut f, "ValidTgts", "Creature.YouCtrl")?;
            f.remove("AILogic");
            f.remove("TgtPrompt");
            done(&f)?;
            let mut damage = fields(
                next.and_then(|key| vars.get(key))
                    .ok_or("missing creature damage action")?,
            )?;
            for (key, value) in [
                ("DB", "DamageAll"),
                ("ValidCards", "Creature.NotDefinedTargeted"),
                ("DamageSource", "ParentTarget"),
            ] {
                expect(&mut damage, key, value)?;
            }
            if turn_up {
                expect(&mut damage, "ConditionDefined", "Targeted")?;
                expect(&mut damage, "ConditionPresent", "Creature")?;
                expect(&mut damage, "ConditionCompare", "EQ1")?;
            } else {
                expect(&mut damage, "ValidPlayers", "Player.Opponent")?;
            }
            if vars.get(take(&mut damage, "NumDmg")?) != Some(&"ParentTargeted$CardPower") {
                return Err("unsupported creature damage amount".into());
            }
            damage.remove("ValidDescription");
            done(&damage)?;
            return Ok((
                vec![Effect::CreatureDealsPowerToOthers { turn_up }],
                discard_cost,
            ));
        }
        if op == "Manifest" {
            let target_controller = match f.remove("DefinedPlayer") {
                None => false,
                Some("TargetedController")
                    if effects.iter().any(|e| {
                        matches!(e, Effect::MoveCreature(_) | Effect::DestroyCreature)
                    }) =>
                {
                    true
                }
                _ => return Err("unsupported manifest recipient".into()),
            };
            let amount = f
                .remove("Amount")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "unsupported manifest amount")?;
            let counters = if let Some(sub) = next {
                expect(&mut f, "RememberManifested", "True")?;
                let mut put = fields(vars.get(sub).ok_or("missing manifest follow-up")?)?;
                for (key, value) in [
                    ("DB", "PutCounter"),
                    ("Defined", "Remembered"),
                    ("CounterType", "P1P1"),
                ] {
                    expect(&mut put, key, value)?;
                }
                let count = take(&mut put, "CounterNum")?;
                let count = if vars.get(count) == Some(&"Count$xPaid") {
                    None
                } else {
                    Some(count.parse().map_err(|_| "unsupported manifest counters")?)
                };
                let mut cleanup = fields(
                    vars.get(take(&mut put, "SubAbility")?)
                        .ok_or("missing manifest cleanup")?,
                )?;
                expect(&mut cleanup, "DB", "Cleanup")?;
                expect(&mut cleanup, "ClearRemembered", "True")?;
                done(&cleanup)?;
                done(&put)?;
                count
            } else {
                Some(0)
            };
            done(&f)?;
            effects.push(Effect::Manifest {
                amount,
                plus_counters: counters,
                target_controller,
            });
            return Ok((effects, discard_cost));
        }
        let num = |s: &str| {
            s.parse::<u16>()
                .map_err(|_| format!("expected literal amount, found {s}"))
        };
        if mode == "SP"
            && op == "ChangeZoneAll"
            && f.get("RememberChanged") == Some(&"True")
            && f.get("Defined") == Some(&"Player.Opponent")
            && let Some(sub) = next
        {
            graveyard_play::betrayal(f, sub, vars)?;
            return Ok((vec![Effect::MnemonicBetrayal], discard_cost));
        }
        if mode == "SP" && op == "Play" && next.is_none() && f.get("TgtZone") == Some(&"Graveyard")
        {
            graveyard_play::replay(f)?;
            return Ok((vec![Effect::ReplayOpposingSpell], discard_cost));
        }
        if mode == "SP"
            && op == "Effect"
            && next.is_none()
            && f.get("StaticAbilities").is_some_and(|list| {
                list.split(',').any(|key| {
                    vars.get(key).is_some_and(|s| {
                        crate::ability::field(s, "AddKeyword") == Some("Shaman's Trance")
                    })
                })
            })
        {
            graveyard_play::trance(f, vars)?;
            return Ok((vec![Effect::ShamansTrance], discard_cost));
        }
        if mode == "SP"
            && op == "Effect"
            && f.get("StaticAbilities")
                .and_then(|k| vars.get(k))
                .is_some_and(|s| crate::ability::field(s, "Mode") == Some("CantBeCast"))
        {
            return Ok((cast_restriction::temporary(f, next, vars)?, discard_cost));
        }
        if mode == "SP"
            && op == "Effect"
            && f.get("AILogic") == Some(&"YawgmothsWill")
            && next.is_none()
        {
            graveyard_play::compile(f, vars)?;
            return Ok((vec![Effect::PlayFromGraveyard], discard_cost));
        }
        if mode == "SP"
            && op == "ChangeZone"
            && next.is_none()
            && f.get("TargetMin") == Some(&"X")
            && vars.get("X") == Some(&"Count$xPaid")
        {
            for (key, value) in [
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
                ("TargetMin", "X"),
                ("TargetMax", "X"),
                ("ValidTgts", "Permanent.nonLand"),
            ] {
                expect(&mut f, key, value)?;
            }
            f.remove("TgtPrompt");
            done(&f)?;
            return Ok((vec![Effect::ReturnXNonlands], discard_cost));
        }
        if mode == "SP"
            && op == "ChangeZone"
            && f.get("ValidTgts") == Some(&"Permanent.nonLand+!token+YouCtrl")
            && f.contains_key("RememberChanged")
        {
            tutor::return_permanents_and_draw(f, next, vars)?;
            return Ok((vec![Effect::ReturnPermanentsAndDraw], discard_cost));
        }
        if mode == "SP" && op == "ChangeZone" && f.get("ExileFaceDown") == Some(&"True") {
            tutor::beseech(f, next, vars)?;
            return Ok((vec![Effect::Beseech], discard_cost));
        }
        if mode == "SP" && op == "ChangeZone" && f.get("AILogic") == Some(&"Intuition") {
            tutor::intuition(f, next, vars)?;
            return Ok((
                vec![Effect::LibraryTutor(crate::game::LibraryTutor::Intuition)],
                discard_cost,
            ));
        }
        if mode == "SP"
            && op == "ChangeZone"
            && f.get("Origin") == Some(&"Hand")
            && f.get("Destination") == Some(&"Battlefield")
            && f.get("ChangeType") == Some(&"Creature")
            && f.get("RememberChanged") == Some(&"True")
        {
            let placement = hand_entry::placement(&mut f, next, vars)?;
            done(&f)?;
            return Ok((vec![Effect::PlaceFromHand(placement)], discard_cost));
        }
        if mode == "SP" && op == "ChangeZoneAll" && f.get("RememberChanged") == Some(&"True") {
            return Ok((vec![reanimate::living_death(f, next, vars)?], discard_cost));
        }
        if mode == "SP"
            && op == "ChangeZone"
            && f.get("Cost")
                .is_some_and(|v| v.ends_with(" Sac<1/Land>") || v.ends_with(" Sac<1/Artifact>"))
        {
            let (mana, sacrifice) = take(&mut f, "Cost")?.rsplit_once(" Sac<1/").unwrap();
            let ty = sacrifice.strip_suffix('>').unwrap();
            if next.is_some() || mana.parse::<crate::mana::ManaCost>()? != printed_cost {
                return Err("unsupported land tutor cost or follow-up".into());
            }
            for (k, v) in [
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", ty),
                ("ChangeNum", "1"),
            ] {
                expect(&mut f, k, v)?;
            }
            done(&f)?;
            return Ok((
                vec![if ty == "Land" {
                    Effect::SearchLandSacrificingLand
                } else {
                    Effect::SearchArtifactSacrificingArtifact
                }],
                0,
            ));
        }
        if mode == "SP"
            && let Some(cost) = f.remove("Cost")
        {
            let parts: Vec<_> = cost.split_whitespace().collect();
            let [mana @ .., discard] = parts.as_slice() else {
                return Err("missing spell cost".into());
            };
            let spec = discard
                .strip_prefix("Discard<")
                .and_then(|s| s.strip_suffix('>'))
                .ok_or("unsupported explicit spell cost")?;
            let (count, cards) = spec.split_once('/').ok_or("invalid discard cost")?;
            if !matches!(cards, "Card" | "Card/cards")
                || mana.join(" ").parse::<crate::mana::ManaCost>()? != printed_cost
            {
                return Err("unsupported additional spell cost".into());
            }
            discard_cost = count.parse::<u16>().map_err(|_| "invalid discard count")?;
            if discard_cost == 0 {
                return Err("unsupported zero discard cost".into());
            }
            f.remove("CostDesc");
        }
        if mode == "SP"
            && op == "ChangeZone"
            && f.get("Origin") == Some(&"Graveyard")
            && f.get("RememberLKI") == Some(&"True")
        {
            return Ok((
                vec![reanimate::with_life_loss(f, next, vars)?],
                discard_cost,
            ));
        }
        if mode == "SP"
            && op == "ChangeZone"
            && f.get("RememberLKI") == Some(&"True")
            && f.get("Destination") == Some(&"Hand")
        {
            for (key, value) in [
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
                ("Defined", "Targeted"),
                ("ValidTgts", "Permanent.nonLand"),
                ("RememberLKI", "True"),
            ] {
                expect(&mut f, key, value)?;
            }
            f.remove("TgtPrompt");
            done(&f)?;
            let mut draw = fields(
                next.and_then(|key| vars.get(key))
                    .ok_or("missing bounce follow-up")?,
            )?;
            for (key, value) in [
                ("DB", "Draw"),
                ("ConditionDefined", "RememberedLKI"),
                ("ConditionPresent", "Card.YouCtrl"),
                ("NumCards", "1"),
            ] {
                expect(&mut draw, key, value)?;
            }
            draw.remove("StackDescription");
            let mut cleanup = fields(
                vars.get(take(&mut draw, "SubAbility")?)
                    .ok_or("missing bounce cleanup")?,
            )?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&draw)?;
            done(&cleanup)?;
            return Ok((
                vec![
                    Effect::BouncePermanent {
                        nonland: true,
                        exact_x: false,
                    },
                    Effect::DrawIfControlledTarget,
                ],
                discard_cost,
            ));
        }
        if mode == "SP"
            && op == "LoseLife"
            && f.get("Defined") == Some(&"Player.Opponent")
            && f.get("LifeAmount").and_then(|key| vars.get(key)).copied() == Some("SVar$X/Twice")
            && vars.get("X") == Some(&"Count$xPaid")
        {
            expect(&mut f, "Defined", "Player.Opponent")?;
            take(&mut f, "LifeAmount")?;
            done(&f)?;
            let mut gain = fields(
                next.and_then(|key| vars.get(key))
                    .ok_or("missing life gain effect")?,
            )?;
            expect(&mut gain, "DB", "GainLife")?;
            expect(&mut gain, "LifeAmount", "AFLifeLost")?;
            expect(&mut gain, "Defined", "You")?;
            gain.remove("StackDescription");
            done(&gain)?;
            return Ok((vec![Effect::DrainOpponentsForDoubleX], discard_cost));
        }
        if mode == "SP" && op == "ChangeZone" && f.get("Origin") == Some(&"Graveyard,Library") {
            doomsday::compile(f, next, vars)?;
            return Ok((vec![Effect::Doomsday], discard_cost));
        }
        if mode == "SP" && op == "ChooseSource" && f.get("AILogic") == Some(&"NeedsPrevention") {
            let delayed = pact::prevention(f, next, vars)?;
            let following = *vars
                .get(delayed)
                .ok_or("missing delayed prevention follow-up")?;
            if fields(following)?.get("DB") != Some(&"DelayedTrigger") {
                return Err("unsupported prevention follow-up".into());
            }
            effects.push(Effect::PreventNextFromSource);
            seen.insert(delayed);
            current = following;
            mode = "DB";
            continue;
        }
        let effect = match op {
            "UntapAll" if f.get("ValidCards") == Some(&"Permanent.nonLand+YouCtrl") => {
                expect(&mut f, "ValidCards", "Permanent.nonLand+YouCtrl")?;
                Effect::UntapControlledNonlands
            }
            "Seek" => Effect::Seek(seek::rule(&mut f, vars)?, None),
            "Branch" if mode == "SP" => Effect::SeekBranch(seek::branch(&mut f, vars)?),
            "Clone" if f.contains_key("Choices") => {
                expect(&mut f, "Choices", "Creature.nonLegendary")?;
                expect(&mut f, "ValidTgts", "Creature")?;
                expect(&mut f, "Duration", "UntilEndOfTurn")?;
                f.remove("ChoiceTitle");
                f.remove("TgtPrompt");
                Effect::CopyChosenCreatureUntilCleanup
            }
            "SetState" if matches!(f.get("Mode"), Some(&"TurnFaceDown" | &"TurnFaceUp")) => {
                use crate::game::morph::FaceEffect;
                let effect = match (take(&mut f, "Mode")?, take(&mut f, "ValidTgts")?) {
                    ("TurnFaceUp", "Creature.faceDown+OppCtrl") => FaceEffect::UpOpposing,
                    ("TurnFaceDown", "Creature.withMorph,Creature.withMegamorph") => {
                        FaceEffect::DownWithMorph
                    }
                    ("TurnFaceDown", "Creature") => {
                        expect(&mut f, "FaceDownSetType", "Artifact & Creature & Cyberman")?;
                        expect(&mut f, "FaceDownPower", "2")?;
                        expect(&mut f, "FaceDownToughness", "2")?;
                        FaceEffect::DownAsCyberman
                    }
                    _ => return Err("unsupported face change or recipient".into()),
                };
                f.remove("TgtPrompt");
                Effect::SetFace(effect)
            }
            "SetState" if f.get("Mode") == Some(&"Transform") => {
                f.remove("Mode");
                let kind = take(&mut f, "Defined")?
                    .strip_prefix("Valid Creature.")
                    .filter(|kind| crate::game::animation::creature_type(kind))
                    .ok_or("unsupported transform selection")?;
                Effect::TransformCreaturesOfType(kind)
            }
            "Effect" if f.contains_key("Triggers") => {
                let trigger = take(&mut f, "Triggers")?;
                let mut trigger = fields(vars.get(trigger).ok_or("missing effect trigger")?)?;
                expect(&mut trigger, "Mode", "TapsForMana")?;
                let land = crate::game::BasicLandType::parse(take(&mut trigger, "ValidCard")?)
                    .ok_or("unsupported land mana trigger subject")?;
                expect(&mut trigger, "Static", "True")?;
                let mana = take(&mut trigger, "Execute")?;
                done(&trigger)?;
                let mut mana = fields(vars.get(mana).ok_or("missing triggered mana effect")?)?;
                expect(&mut mana, "DB", "Mana")?;
                let color = crate::mana::production_mask(take(&mut mana, "Produced")?)
                    .filter(|mask| mask.is_power_of_two())
                    .ok_or("unsupported triggered mana color")?;
                expect(&mut mana, "Amount", "1")?;
                expect(&mut mana, "Defined", "TriggeredActivator")?;
                done(&mana)?;
                Effect::BonusLandMana(crate::game::LandManaTrigger { land, mana: color })
            }
            "Effect"
                if f.get("Duration") == Some(&"UntilYourNextTurn")
                    && f.contains_key("StaticAbilities") =>
            {
                expect(&mut f, "Duration", "UntilYourNextTurn")?;
                let mut rule = fields(
                    vars.get(take(&mut f, "StaticAbilities")?)
                        .ok_or("missing life restriction")?,
                )?;
                expect(&mut rule, "Mode", "CantChangeLife")?;
                expect(&mut rule, "ValidPlayer", "You")?;
                rule.remove("Description");
                done(&rule)?;
                Effect::FreezeLifeUntilNextTurn
            }
            "Pump" if f.get("KW") == Some(&"Protection from everything") => {
                expect(&mut f, "KW", "Protection from everything")?;
                expect(&mut f, "Defined", "You")?;
                expect(&mut f, "Duration", "UntilYourNextTurn")?;
                Effect::ProtectPlayerUntilNextTurn
            }
            "Phases" if f.get("Defined") == Some(&"Valid Permanent.YouCtrl") => {
                expect(&mut f, "Defined", "Valid Permanent.YouCtrl")?;
                Effect::PhaseControlledPermanents
            }
            "RevealHand" if f.get("Look") == Some(&"True") => {
                expect(&mut f, "Look", "True")?;
                expect(&mut f, "ValidTgts", "Player")?;
                Effect::LookAtHand
            }
            "ControlPlayer" if mode == "SP" => {
                expect(&mut f, "ValidTgts", "Player")?;
                Effect::ControlNextTurn
            }
            "ChangeZone" if mode == "SP" && f.get("Origin") == Some(&"Sideboard") => {
                for (key, value) in [
                    ("Origin", "Sideboard"),
                    ("Destination", "Hand"),
                    ("ChangeNum", "1"),
                    ("Reveal", "True"),
                    ("Hidden", "True"),
                ] {
                    expect(&mut f, key, value)?;
                }
                let kind = match take(&mut f, "ChangeType")? {
                    "Sorcery.YouOwn" => "Sorcery",
                    _ => return Err("unsupported outside-game card type".into()),
                };
                f.remove("ChangeTypeDesc");
                Effect::Wish(kind)
            }
            "Effect"
                if f.get("RememberObjects") == Some(&"Targeted")
                    && effects
                        .iter()
                        .any(|e| matches!(e, Effect::PumpCreature(..))) =>
            {
                expect(&mut f, "RememberObjects", "Targeted")?;
                expect(&mut f, "ExileOnMoved", "Battlefield")?;
                let rule = vars
                    .get(take(&mut f, "StaticAbilities")?)
                    .ok_or("missing blocking restriction")?;
                cannot_be_blocked(rule, "Card.IsRemembered")?;
                Effect::GrantUnblockable
            }
            "Effect"
                if f.get("StaticAbilities")
                    .and_then(|name| vars.get(name))
                    .is_some_and(|rule| {
                        crate::ability::field(rule, "AdjustLandPlays").is_some()
                    }) =>
            {
                if f.contains_key("Duration") {
                    expect(&mut f, "Duration", "UntilEndOfTurn")?;
                }
                if f.contains_key("AILogic") {
                    expect(&mut f, "AILogic", "Always")?;
                }
                f.remove("Name");
                let mut rule = fields(vars[take(&mut f, "StaticAbilities")?])?;
                expect(&mut rule, "Mode", "Continuous")?;
                expect(&mut rule, "Affected", "You")?;
                let plays = num(take(&mut rule, "AdjustLandPlays")?)?;
                rule.remove("Description");
                done(&rule)?;
                Effect::AdditionalLandPlays(plays)
            }
            "Effect"
                if f.contains_key("StaticAbilities") && !f.contains_key("ReplacementEffects") =>
            {
                if f.contains_key("Duration") {
                    expect(&mut f, "Duration", "UntilEndOfTurn")?;
                }
                if f.contains_key("AILogic") {
                    expect(&mut f, "AILogic", "Burn")?;
                }
                let mut no_prevention = false;
                let mut no_life_gain = false;
                for key in take(&mut f, "StaticAbilities")?.split(',').map(str::trim) {
                    let mut rule = fields(vars.get(key).ok_or("missing damage restriction")?)?;
                    match take(&mut rule, "Mode")? {
                        "CantPreventDamage" if !no_prevention => no_prevention = true,
                        "CantGainLife" if !no_life_gain => {
                            expect(&mut rule, "ValidPlayer", "Player")?;
                            no_life_gain = true;
                        }
                        _ => return Err("unsupported temporary damage restriction".into()),
                    }
                    rule.remove("Description");
                    done(&rule)?;
                }
                Effect::RestrictDamageThisTurn {
                    no_prevention,
                    no_life_gain,
                }
            }
            "Effect" if f.get("Duration") == Some(&"UntilTheEndOfYourNextUntap") => {
                land_untap_lock(&mut f, vars)?;
                Effect::SkipControlledLandUntap
            }
            "Effect" if f.contains_key("ReplacementEffects") => {
                let mut rule = fields(
                    vars.get(take(&mut f, "ReplacementEffects")?)
                        .ok_or("missing damage replacement")?,
                )?;
                for (key, value) in [
                    ("Event", "DamageDone"),
                    ("Prevent", "True"),
                    ("IsCombat", "True"),
                    ("ActiveZones", "Command"),
                    ("ValidSource", "Creature.nonWerewolf+nonWolf"),
                ] {
                    expect(&mut rule, key, value)?;
                }
                rule.remove("Description");
                done(&rule)?;
                Effect::PreventNonWolfCombatDamage
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Library")
                    && f.get("Destination") == Some(&"Battlefield")
                    && f.contains_key("AIXMax") =>
            {
                expect(&mut f, "Origin", "Library")?;
                expect(&mut f, "Destination", "Battlefield")?;
                expect(&mut f, "ChangeNum", "1")?;
                let color = match take(&mut f, "ChangeType")? {
                    "Creature.cmcLEX" => None,
                    "Creature.Green+cmcLEX" => Some(crate::mana::Color::Green),
                    _ => return Err("unsupported creature tutor filter".into()),
                };
                if vars.get("X") != Some(&"Count$xPaid") {
                    return Err("unsupported creature tutor mana limit".into());
                }
                let ai_color = match vars.get(take(&mut f, "AIXMax")?).copied() {
                    Some("Count$ValidLibrary Creature.YouOwn+cmcLEX$GreatestCardManaCost") => None,
                    Some(
                        "Count$ValidLibrary Creature.YouOwn+Green+cmcLEX$GreatestCardManaCost",
                    ) => Some(crate::mana::Color::Green),
                    _ => return Err("unsupported creature tutor AI mana limit".into()),
                };
                Effect::SearchCreatureByManaValue(crate::game::CreatureTutor { color, ai_color })
            }
            "ChangeZone"
                if mode == "DB"
                    && f.get("Origin") == Some(&"Stack")
                    && f.get("Destination") == Some(&"Exile") =>
            {
                f.remove("Origin");
                f.remove("Destination");
                Effect::ExileResolvingSpell
            }

            "ChangeZone"
                if mode == "DB"
                    && f.get("DefinedPlayer") == Some(&"TargetedController")
                    && (effects.contains(&Effect::MoveCreature(Destination::Exile))
                        || effects.iter().any(|effect| {
                            matches!(effect, Effect::DestroyMatchingPermanent { .. })
                        })) =>
            {
                for (key, value) in [
                    ("DefinedPlayer", "TargetedController"),
                    ("Optional", "True"),
                    ("Origin", "Library"),
                    ("Destination", "Battlefield"),
                    ("ChangeType", "Land.Basic"),
                    ("ShuffleNonMandatory", "True"),
                ] {
                    expect(&mut f, key, value)?;
                }
                f.remove("ChangeTypeDesc");
                let tapped = match f.remove("Tapped") {
                    Some("True") => true,
                    None => false,
                    _ => return Err("unsupported basic land entry".into()),
                };
                Effect::SearchBasicForTargetController { tapped }
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Library")
                    && f.get("Destination") == Some(&"Battlefield")
                    && f.get("ChangeType") == Some(&"Land.Basic") =>
            {
                expect(&mut f, "Origin", "Library")?;
                expect(&mut f, "Destination", "Battlefield")?;
                expect(&mut f, "ChangeType", "Land.Basic")?;
                expect(&mut f, "ChangeNum", "1")?;
                f.remove("ChangeTypeDesc");
                f.remove("StackDescription");
                let tapped = match f.remove("Tapped") {
                    None => false,
                    Some("True") => true,
                    _ => return Err("unsupported land entry state".into()),
                };
                Effect::FetchBasicLand { tapped }
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Library")
                    && f.get("Destination") == Some(&"Library")
                    && f.get("LibraryPosition") == Some(&"0") =>
            {
                Effect::LibraryTutor(top_library_tutor(&mut f)?)
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Library")
                    && f.get("Destination") == Some(&"Hand")
                    && f.get("ChangeType") == Some(&"Card") =>
            {
                for (k, v) in [
                    ("Origin", "Library"),
                    ("Destination", "Hand"),
                    ("ChangeType", "Card"),
                    ("ChangeNum", "1"),
                    ("Mandatory", "True"),
                ] {
                    expect(&mut f, k, v)?;
                }
                Effect::LibraryTutor(crate::game::LibraryTutor::ToHand)
            }
            "ChangeZoneAll" if f.get("Destination") == Some(&"Library") => {
                for (key, value) in [
                    ("Origin", "Graveyard"),
                    ("Destination", "Library"),
                    ("ValidTgts", "Player"),
                    ("ChangeType", "Creature"),
                    ("Shuffle", "True"),
                ] {
                    expect(&mut f, key, value)?;
                }
                Effect::ShuffleGraveyardCreatures
            }
            "ChangeZoneAll" => Effect::ReturnFromGraveyards(reanimate::return_all(&mut f)?),
            "PumpAll" if f.get("ValidCards") == Some(&"Creature.YouCtrl") => {
                f.remove("ValidCards");
                Effect::PumpControlledCreatures(
                    num(f.remove("NumAtt").unwrap_or("0"))?,
                    num(f.remove("NumDef").unwrap_or("0"))?,
                )
            }
            "Pump" if f.get("KW") == Some(&"HIDDEN CARDNAME can't block.") => {
                expect(&mut f, "ValidTgts", "Creature")?;
                f.remove("KW");
                f.remove("IsCurse");
                f.remove("TgtPrompt");
                Effect::PreventBlocking
            }
            "Pump" if f.get("KW") == Some(&"Hexproof") => {
                f.remove("KW");
                f.remove("TgtPrompt");
                let controlled_only = match take(&mut f, "ValidTgts")? {
                    "Creature" => false,
                    "Creature.YouCtrl" => true,
                    _ => return Err("unsupported hexproof target".into()),
                };
                let power = num(f.remove("NumAtt").unwrap_or("0"))?;
                let toughness = num(f.remove("NumDef").unwrap_or("0"))?;
                if power != 0 || toughness != 0 {
                    effects.push(Effect::PumpCreature(i32::from(power), i32::from(toughness)));
                }
                Effect::GrantHexproof { controlled_only }
            }
            "Pump"
                if matches!(
                    f.get("KW").copied(),
                    Some("Flying" | "Deathtouch" | "Double Strike")
                ) =>
            {
                expect(&mut f, "ValidTgts", "Creature")?;
                let keyword = take(&mut f, "KW")?;
                f.remove("TgtPrompt");
                let power = f
                    .remove("NumAtt")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "variable keyword pump power")?;
                let toughness = f
                    .remove("NumDef")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "variable keyword pump toughness")?;
                if (power, toughness) != (0, 0) {
                    effects.push(Effect::PumpCreature(power, toughness));
                }
                match keyword {
                    "Flying" => Effect::GrantFlying,
                    "Double Strike" => Effect::GrantDoubleStrike,
                    _ => Effect::GrantDeathtouch,
                }
            }
            "Pump"
                if mode == "DB"
                    && f.get("KW")
                        == Some(&"HIDDEN This card doesn't untap during your next untap step.")
                    && effects
                        .iter()
                        .any(|e| matches!(e, Effect::TapPermanent { .. })) =>
            {
                expect(&mut f, "Defined", "Targeted")?;
                expect(
                    &mut f,
                    "KW",
                    "HIDDEN This card doesn't untap during your next untap step.",
                )?;
                expect(&mut f, "Duration", "Permanent")?;
                Effect::SkipTargetUntap
            }
            "Pump" if f.get("KW") == Some(&"Shroud") => {
                expect(&mut f, "ValidTgts", "Creature")?;
                f.remove("KW");
                Effect::GrantShroud
            }
            "Pump" => {
                expect(&mut f, "ValidTgts", "Creature")?;
                f.remove("TgtPrompt");
                if f.contains_key("IsCurse") {
                    expect(&mut f, "IsCurse", "True")?;
                }
                Effect::PumpCreature(
                    f.remove("NumAtt")
                        .unwrap_or("0")
                        .parse()
                        .map_err(|_| "variable creature power change")?,
                    f.remove("NumDef")
                        .unwrap_or("0")
                        .parse()
                        .map_err(|_| "variable creature toughness change")?,
                )
            }
            "Mana" => {
                if let Some(logic) = f.remove("AILogic")
                    && logic != "ManaRitual"
                {
                    return Err("unsupported mana spell AI".into());
                }
                f.remove("AINoRecursiveCheck");
                let color = crate::mana::production_mask(take(&mut f, "Produced")?)
                    .filter(|m| m.count_ones() == 1)
                    .ok_or("expected a fixed mana color")?;
                let amount = f.remove("Amount").unwrap_or("1");
                let (normal, threshold) = if let Some(counts) = vars
                    .get(amount)
                    .and_then(|s| s.strip_prefix("Count$Threshold."))
                {
                    let (high, low) = counts.split_once('.').ok_or("invalid threshold amounts")?;
                    (num(low)?, num(high)?)
                } else {
                    let value = num(amount)?;
                    (value, value)
                };
                Effect::AddMana {
                    color,
                    normal,
                    threshold,
                }
            }
            "Sacrifice" if mode == "SP" && f.get("ValidTgts") == Some(&"Player") => {
                expect(&mut f, "ValidTgts", "Player")?;
                expect(&mut f, "SacValid", "Creature")?;
                Effect::TargetSacrificesCreature
            }
            "PutCounter" if f.contains_key("Bolster") => {
                Effect::Bolster(num(take(&mut f, "Bolster")?)?)
            }
            "PutCounter" => counters::creature_spell(&mut f)?,
            "Animate" if mode == "SP" && f.contains_key("Abilities") => {
                expect(&mut f, "ValidTgts", "Creature")?;
                let key = take(&mut f, "Abilities")?;
                let rule = vars.get(key).ok_or("missing ability granted by spell")?;
                let ability = board_ability::compile(rule)?;
                use crate::game::board_ability::{Effect as Granted, TapCost};
                if ability.effect != Granted::ReturnToHand || ability.tap_cost != TapCost::Tap {
                    return Err("unsupported ability granted by spell".into());
                }
                Effect::GrantBoardAbility(rule)
            }
            "Tap" | "TapOrUntap" if f.contains_key("ValidTgts") => {
                f.remove("TgtPrompt");
                let filter = board_ability::filter(take(&mut f, "ValidTgts")?)?;
                Effect::TapPermanent {
                    filter,
                    may_untap: op == "TapOrUntap",
                }
            }
            "Untap"
                if mode == "DB"
                    && effects
                        .iter()
                        .any(|e| matches!(e, Effect::PlaceCounters(..))) =>
            {
                expect(&mut f, "Defined", "Targeted")?;
                Effect::UntapTarget
            }
            "PutCounterAll" => {
                expect(&mut f, "ValidCards", "Creature.YouCtrl")?;
                expect(&mut f, "CounterType", "P1P1")?;
                Effect::PutCountersOnControlledCreatures(num(f
                    .remove("CounterNum")
                    .unwrap_or("1"))?)
            }
            "DelayedTrigger"
                if effects
                    .iter()
                    .any(|e| matches!(e, Effect::PlaceCounters(..))) =>
            {
                Effect::PoisonOnDeath(counters::delayed_poison(&mut f, vars)?)
            }
            "Amass" => Effect::Amass(amass(&mut f)?),
            "CopyPermanent" if vars.get("X") == Some(&"Count$xPaid") => {
                expect(&mut f, "NumCopies", "X")?;
                expect(&mut f, "ValidTgts", "Artifact.YouCtrl,Creature.YouCtrl")?;
                expect(&mut f, "PumpKeywords", "Haste")?;
                expect(&mut f, "AtEOT", "Sacrifice")?;
                f.remove("TgtPrompt");
                Effect::TemporaryCopiesPaidX
            }
            "Airbend" => {
                expect(&mut f, "ValidTgts", "Permanent.nonLand")?;
                f.remove("TgtPrompt");
                Effect::AirbendNonland
            }
            "OpenAttraction" => Effect::OpenAttractions(attraction::open(&mut f)?),
            "FlipCoin" => {
                let plan = phase_trigger::coin_plan(&mut f, vars)?;
                let effect = Effect::FlipCoin(flips.len());
                flips.push(plan);
                effect
            }
            "RollDice" => {
                let plan = dice::plan(&mut f, next, vars, false)?;
                done(&f)?;
                effects.push(Effect::RollDice(rolls.len()));
                rolls.push(plan);
                return Ok((effects, discard_cost));
            }
            "Token"
                if f.get("TokenAmount").and_then(|amount| vars.get(amount))
                    == Some(&"Count$Converge") =>
            {
                f.remove("TokenAmount");
                Effect::Converge(ConvergeAction::CreateTokens(token_effect(&mut f, vars)?))
            }
            "Token" => Effect::CreateTokens(token_effect(&mut f, vars)?),
            "Investigate" => {
                let target_controller = match f.remove("Defined").unwrap_or("You") {
                    "You" => false,
                    "TargetedController" if mode == "DB" => true,
                    _ => return Err("unsupported investigating players".into()),
                };
                let amount = f
                    .remove("Num")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "variable investigation count")?;
                Effect::Investigate {
                    amount,
                    target_controller,
                }
            }
            "Phases" if f.get("ValidTgts") == Some(&"Permanent.nonLand+YouCtrl") => {
                f.remove("ValidTgts");
                f.remove("TgtPrompt");
                expect(&mut f, "TargetMin", "0")?;
                if vars.get(take(&mut f, "TargetMax")?)
                    != Some(&"Count$Valid Permanent.nonLand+YouCtrl")
                {
                    return Err("unsupported phase target count".into());
                }
                Effect::PhaseControlledNonlands
            }
            "Phases" => {
                let creature_only = match take(&mut f, "ValidTgts")? {
                    "Creature" => true,
                    "Artifact,Creature,Land" => false,
                    _ => return Err("unsupported phase target".into()),
                };
                f.remove("TgtPrompt");
                if f.contains_key("IsCurse") {
                    expect(&mut f, "IsCurse", "True")?;
                }
                Effect::PhaseOut {
                    creature_only,
                    plus_counters: 0,
                }
            }
            "Counter" => {
                use crate::game::CounterFee;
                f.remove("TgtPrompt");
                let targets =
                    counter_targets(take(&mut f, "TargetType")?, take(&mut f, "ValidTgts")?)?;
                let fee = f
                    .remove("UnlessCost")
                    .map(|s| match vars.get(s).copied() {
                        Some("Count$xPaid") => Ok(CounterFee::AnnouncedX),
                        Some("Count$ValidGraveyard Card.YouOwn") => {
                            Ok(CounterFee::CardsInGraveyard)
                        }
                        _ => s
                            .parse::<u16>()
                            .map(CounterFee::Generic)
                            .map_err(|_| "unsupported counter fee"),
                    })
                    .transpose()?;
                match f.remove("UnlessPayer") {
                    None => {}
                    Some("TargetedController") if fee.is_some() => {}
                    _ => return Err("unsupported counter fee payer".into()),
                }
                let destination = match f.remove("Destination").unwrap_or("Graveyard") {
                    "Graveyard" => Destination::Graveyard,
                    "Exile" => Destination::Exile,
                    "Hand" => Destination::Hand,
                    "TopOfLibrary" => Destination::Library(0),
                    "BottomOfLibrary" => Destination::Library(-1),
                    other => return Err(format!("unsupported counter destination: {other}")),
                };
                let ai_minimum_mana_value = f
                    .remove("AITgts")
                    .map(|valid| {
                        valid
                            .strip_prefix("Card.cmcGE")
                            .and_then(|n| n.parse::<u32>().ok())
                            .ok_or("unsupported AI counter target rule")
                    })
                    .transpose()?;
                let min_logic = f
                    .remove("AILogic")
                    .map(|logic| {
                        logic
                            .strip_prefix("MinCMC.")
                            .and_then(|n| n.parse::<u32>().ok())
                            .ok_or("unsupported counter AI logic")
                    })
                    .transpose()?;
                Effect::Counter(crate::game::CounterSpell {
                    targets,
                    fee,
                    destination,
                    ai_minimum_mana_value: ai_minimum_mana_value.max(min_logic),
                })
            }
            "DealDamage" if f.contains_key("DivideEvenly") => {
                damage::evenly_divided_x(&mut f, vars)?;
                Effect::EvenlyDividedX
            }
            "DealDamage"
                if f.get("NumDmg").and_then(|amount| vars.get(amount))
                    == Some(&"Count$Converge") =>
            {
                expect(&mut f, "ValidTgts", "Any")?;
                f.remove("NumDmg");
                f.remove("TgtPrompt");
                Effect::Converge(ConvergeAction::DamageTarget)
            }
            "DealDamage"
                if f.get("NumDmg") == Some(&"X") && vars.get("X") == Some(&"Count$xPaid") =>
            {
                expect(&mut f, "ValidTgts", "Any")?;
                f.remove("NumDmg");
                Effect::DamageX
            }
            "RepeatEach" if f.get("DamageMap") == Some(&"True") => {
                Effect::CountedPlayerDamage(damage::counted_player_damage(&mut f, vars)?)
            }
            "DamageAll"
                if f.get("NumDmg").and_then(|amount| vars.get(amount))
                    == Some(&"Count$Converge") =>
            {
                expect(&mut f, "ValidCards", "Creature")?;
                f.remove("NumDmg");
                f.remove("ValidDescription");
                Effect::Converge(ConvergeAction::DamageCreatures)
            }
            "DamageAll" if vars.get("X") == Some(&"Count$xPaid") => {
                expect(&mut f, "ValidPlayers", "Player")?;
                expect(&mut f, "NumDmg", "X")?;
                let flying = match take(&mut f, "ValidCards")? {
                    "Creature" => None,
                    "Creature.withFlying" => Some(true),
                    "Creature.withoutFlying" => Some(false),
                    _ => return Err("unsupported damage-all creature filter".into()),
                };
                Effect::DamageAllX(flying)
            }
            "DamageAll" => {
                let flying = match take(&mut f, "ValidCards")? {
                    "Creature" => None,
                    "Creature.withFlying" => Some(true),
                    "Creature.withoutFlying" => Some(false),
                    _ => return Err("unsupported creature damage group".into()),
                };
                let players = match f.remove("ValidPlayers") {
                    None => false,
                    Some("Player") => true,
                    _ => return Err("unsupported damage group players".into()),
                };
                f.remove("ValidDescription");
                Effect::DamageGroup {
                    amount: num(take(&mut f, "NumDmg")?)?,
                    flying,
                    players,
                }
            }
            "Discard" if f.get("Defined") == Some(&"Player") && f.get("Mode") == Some(&"Hand") => {
                f.remove("Defined");
                f.remove("Mode");
                Effect::EachDiscardsHand
            }
            "Discard" if f.get("Defined") == Some(&"You") && f.get("Mode") == Some(&"Hand") => {
                f.remove("Defined");
                f.remove("Mode");
                Effect::DiscardOwnHand
            }
            "Discard" if f.get("Defined") == Some(&"Player") => {
                Effect::EachDiscards(group_discard(&mut f)?)
            }
            "Discard" if f.contains_key("UnlessType") && f.get("Mode") == Some(&"TgtChoose") => {
                f.remove("Mode");
                f.remove("TgtPrompt");
                let count = num(take(&mut f, "NumCards")?)?;
                let filter = discard_filter(take(&mut f, "UnlessType")?)?;
                let amount = crate::game::DiscardAmount::UnlessSingle(count, filter);
                match (f.remove("Defined"), f.remove("ValidTgts")) {
                    (Some("You"), None) => Effect::DiscardChosen(amount),
                    (None, Some("Player")) => Effect::TargetDiscards(amount),
                    (Some("Targeted"), None)
                        if matches!(effects.last(), Some(Effect::DrawPlayer(_))) =>
                    {
                        Effect::TargetDiscards(amount)
                    }
                    _ => return Err("unsupported discard recipient".into()),
                }
            }
            "Discard"
                if f.get("Defined") == Some(&"You")
                    && f.get("Mode").is_none_or(|m| *m == "TgtChoose") =>
            {
                use crate::game::DiscardAmount;
                f.remove("Defined");
                f.remove("Mode");
                let n = f.remove("NumCards").unwrap_or("1");
                let amount = if let Ok(n) = n.parse::<u16>() {
                    DiscardAmount::Fixed(n)
                } else {
                    let expression = vars
                        .get(n)
                        .and_then(|v| v.strip_prefix("SVar$"))
                        .and_then(|v| v.split_once("/Minus."));
                    let Some((hand, x)) = expression else {
                        return Err("unsupported discard amount".into());
                    };
                    if vars.get(hand) != Some(&"Count$ValidHand Card.YouOwn")
                        || vars.get(x) != Some(&"Count$xPaid")
                    {
                        return Err("unsupported discard calculation".into());
                    }
                    DiscardAmount::KeepX
                };
                Effect::DiscardChosen(amount)
            }
            "Discard"
                if f.get("ValidTgts") == Some(&"Player")
                    && f.get("Mode").is_none_or(|m| *m == "TgtChoose") =>
            {
                f.remove("ValidTgts");
                f.remove("Mode");
                f.remove("TgtPrompt");
                let amount = f.remove("NumCards").unwrap_or("1");
                let amount = if vars.get(amount) == Some(&"Count$Converge") {
                    crate::game::DiscardAmount::SpentColors
                } else {
                    crate::game::DiscardAmount::Fixed(num(amount)?)
                };
                Effect::TargetDiscards(amount)
            }
            "Discard" if f.get("Mode") == Some(&"Random") => {
                let opponent_only =
                    match (f.remove("ValidTgts"), f.remove("Defined"), effects.last()) {
                        (Some("Player"), None, _) => false,
                        (Some("Opponent"), None, _) => true,
                        (
                            None,
                            Some("Targeted"),
                            Some(Effect::DiscardRandom { opponent_only, .. }),
                        ) => *opponent_only,
                        _ => return Err("unsupported random discard target".into()),
                    };
                let n = f.remove("NumCards").unwrap_or("1");
                let amount = if vars.get(n) == Some(&"Count$xPaid") {
                    crate::game::DiscardAmount::PaidX
                } else if let Some((yes, no)) = vars
                    .get(n)
                    .and_then(|v| v.strip_prefix("Count$Delirium."))
                    .and_then(|v| v.split_once('.'))
                {
                    crate::game::DiscardAmount::Delirium {
                        enabled: num(yes)?,
                        otherwise: num(no)?,
                    }
                } else {
                    crate::game::DiscardAmount::Fixed(num(n)?)
                };
                let fee = if let Some(cost) = f.remove("UnlessCost") {
                    expect(&mut f, "UnlessPayer", "Targeted")?;
                    Some(
                        if let Some(n) = cost
                            .strip_prefix("DamageYou<")
                            .and_then(|s| s.strip_suffix('>'))
                        {
                            crate::game::DiscardFee::Damage(num(n)?)
                        } else {
                            let mana: crate::mana::ManaCost = cost.parse()?;
                            if mana.x_symbols > 0 {
                                return Err("variable discard payment".into());
                            }
                            crate::game::DiscardFee::Mana(mana)
                        },
                    )
                } else {
                    None
                };
                f.remove("Mode");
                Effect::DiscardRandom {
                    amount,
                    opponent_only,
                    fee,
                }
            }
            "Discard"
                if f.get("Defined") == Some(&"Targeted")
                    && matches!(effects.last(), Some(Effect::DiscardRandom { .. })) =>
            {
                f.remove("Defined");
                expect(&mut f, "Mode", "TgtChoose")?;
                Effect::TargetDiscards(crate::game::DiscardAmount::Fixed(num(f
                    .remove("NumCards")
                    .unwrap_or("1"))?))
            }
            "DealDamage" if f.contains_key("DividedAsYouChoose") => {
                let total = take(&mut f, "NumDmg")?;
                expect(&mut f, "DividedAsYouChoose", total)?;
                let min = num(f.remove("TargetMin").unwrap_or("1"))?;
                let max = num(take(&mut f, "TargetMax")?)?;
                expect(&mut f, "ValidTgts", "Any")?;
                f.remove("TgtPrompt");
                let total = num(total)?;
                if max == 0 || max > total || min > max {
                    return Err("unsupported divided damage target count".into());
                }
                Effect::DividedDamage { total, min, max }
            }
            "DealDamage" => {
                let amount = num(take(&mut f, "NumDmg")?)?;
                if f.contains_key("NoPrevention")
                    && effects.iter().any(|effect| {
                        matches!(
                            effect,
                            Effect::RestrictDamageThisTurn {
                                no_prevention: true,
                                ..
                            }
                        )
                    })
                {
                    expect(&mut f, "NoPrevention", "True")?;
                }
                f.remove("TgtPrompt");
                let target = take(&mut f, "ValidTgts")?;
                match target {
                    "Any" => Effect::DamageTarget(amount),
                    "Creature" => Effect::DamageCreature(amount),
                    "Creature.withFlying" | "Creature.withoutFlying" => {
                        Effect::DamageCreatureWithFlying {
                            amount,
                            flying: target == "Creature.withFlying",
                        }
                    }
                    "Player" => Effect::DamagePlayer(amount),
                    "Player,Planeswalker" => Effect::DamagePlayerOrWalker(amount),
                    v => return Err(format!("unsupported target: {v}")),
                }
            }
            "NameCard" => {
                expect(&mut f, "Defined", "You")?;
                if mode == "SP" && !f.contains_key("ValidCards") {
                    let mut exile = fields(
                        next.and_then(|key| vars.get(key))
                            .ok_or("missing consultation exile")?,
                    )?;
                    for (field, value) in [
                        ("DB", "Dig"),
                        ("Defined", "You"),
                        ("ChangeNum", "All"),
                        ("DestinationZone", "Exile"),
                    ] {
                        expect(&mut exile, field, value)?;
                    }
                    let skip = num(take(&mut exile, "DigNum")?)?;
                    let mut find = fields(
                        vars.get(take(&mut exile, "SubAbility")?)
                            .ok_or("missing consultation reveal")?,
                    )?;
                    for (field, value) in [
                        ("DB", "DigUntil"),
                        ("Valid", "Card.NamedCard"),
                        ("FoundDestination", "Hand"),
                        ("RevealedDestination", "Exile"),
                    ] {
                        expect(&mut find, field, value)?;
                    }
                    find.remove("ValidDescription");
                    done(&find)?;
                    done(&exile)?;
                    done(&f)?;
                    effects.push(Effect::ConsultNamedLibrary(skip));
                    return Ok((effects, discard_cost));
                }
                expect(&mut f, "ValidCards", "Card.nonLand")?;
                expect(&mut f, "ValidDescription", "nonland")?;
                if f.contains_key("AILogic") {
                    expect(&mut f, "AILogic", "NamedDiscard")?;
                }
                Effect::NameNonland
            }
            "Discard" if mode == "SP" && f.get("Mode") == Some(&"RevealYouChoose") => {
                Effect::RevealDiscard(reveal_discard(&mut f)?)
            }
            "Discard" if effects.last() == Some(&Effect::NameNonland) => {
                expect(&mut f, "ValidTgts", "Player")?;
                expect(&mut f, "Mode", "RevealDiscardAll")?;
                expect(&mut f, "DiscardValid", "Card.NamedCard")?;
                Effect::DiscardNamed
            }
            "Proliferate" => Effect::Proliferate,
            "Poison" => {
                expect(&mut f, "Defined", "Player.Opponent")?;
                Effect::PoisonOpponent(num(take(&mut f, "Num")?)?)
            }
            "CopySpellAbility"
                if mode == "DB"
                    && f.get("Defined") == Some(&"Parent")
                    && f.get("Optional") == Some(&"True")
                    && !f.contains_key("UnlessCost") =>
            {
                use crate::game::ChainCopy;
                expect(&mut f, "Defined", "Parent")?;
                expect(&mut f, "Optional", "True")?;
                expect(&mut f, "MayChooseTarget", "True")?;
                let rule = match (
                    take(&mut f, "Controller")?,
                    take(&mut f, "AILogic")?,
                    effects.as_slice(),
                ) {
                    ("TargetedPlayer", "ChainOfSmog", [Effect::TargetDiscards(_)]) => {
                        ChainCopy::AfterDiscard
                    }
                    (
                        "TargetedController",
                        "ChainOfAcid",
                        [Effect::DestroyMatchingPermanent { .. }],
                    ) => ChainCopy::AfterDestruction,
                    _ => return Err("unsupported optional copy of parent spell".into()),
                };
                Effect::OfferFreeChainCopy(rule)
            }
            "CopySpellAbility"
                if mode == "DB"
                    && f.get("Defined") == Some(&"Parent")
                    && matches!(effects.as_slice(), [Effect::DamageTarget(_)]) =>
            {
                for (key, value) in [
                    ("Defined", "Parent"),
                    ("Controller", "TargetedOrController"),
                    ("UnlessPayer", "TargetedOrController"),
                    ("UnlessSwitched", "True"),
                    ("MayChooseTarget", "True"),
                ] {
                    expect(&mut f, key, value)?;
                }
                let payment = take(&mut f, "UnlessCost")?;
                if payment == "Discard<1/Card>" {
                    Effect::OfferDiscardToCopy
                } else {
                    expect(&mut f, "AILogic", "Always")?;
                    Effect::OfferPaidCopy(payment.parse()?)
                }
            }
            "CopySpellAbility" => {
                expect(&mut f, "ValidTgts", "Instant,Sorcery")?;
                expect(&mut f, "TargetType", "Spell")?;
                expect(&mut f, "MayChooseTarget", "True")?;
                Effect::CopyInstantOrSorcery
            }
            "LoseLife"
                if f.get("Defined") == Some(&"Targeted")
                    && effects
                        .last()
                        .is_some_and(|e: &Effect| e.target_draw().is_some()) =>
            {
                f.remove("Defined");
                let amount = take(&mut f, "LifeAmount")?;
                if vars.get(amount) == Some(&"TargetedPlayer$LifeTotal/HalfUp") {
                    Effect::LoseHalfTargetLife
                } else {
                    Effect::LoseTargetLife(num(amount)?)
                }
            }
            "SetLife" => {
                expect(&mut f, "Defined", "You")?;
                let amount = take(&mut f, "LifeAmount")?;
                if vars.get(amount) != Some(&"Count$YourStartingLife") {
                    return Err("unsupported life total to set".into());
                }
                Effect::ResetStartingLife
            }
            "LoseLife" if f.get("ValidTgts") == Some(&"Player") => {
                f.remove("ValidTgts");
                f.remove("TgtPrompt");
                Effect::LoseTargetLife(num(take(&mut f, "LifeAmount")?)?)
            }
            "LoseLife" if f.get("Defined") == Some(&"Player") => {
                f.remove("Defined");
                Effect::EachLosesLife(num(take(&mut f, "LifeAmount")?)?)
            }
            "LoseLife" => {
                if f.remove("Defined").is_some_and(|v| v != "You") || f.contains_key("ValidTgts") {
                    return Err("unsupported life loss recipient".into());
                }
                let amount = take(&mut f, "LifeAmount")?;
                if vars.get(amount) == Some(&"Count$Converge") {
                    Effect::Converge(ConvergeAction::LoseLife)
                } else {
                    Effect::LoseLife(num(amount)?)
                }
            }
            "Fog" => Effect::PreventCombatDamage,
            "PreventDamage" => {
                expect(&mut f, "ValidTgts", "Any")?;
                Effect::Prevent(num(take(&mut f, "Amount")?)?)
            }
            "DestroyAll" if f.get("ValidCards") == Some(&"Creature.dealtDamageToYouThisTurn") => {
                f.remove("ValidCards");
                Effect::DestroyDamageDealers
            }
            "DestroyAll" if f.get("ValidCards") == Some(&"Land") => {
                f.remove("ValidCards");
                Effect::DestroyAllLands
            }
            "DestroyAll" => {
                let kinds = take(&mut f, "ValidCards")?;
                let no_regeneration = match f.remove("NoRegen") {
                    None | Some("False") => false,
                    Some("True") => true,
                    _ => return Err("unsupported regeneration condition".into()),
                };
                if kinds == "Creature" {
                    Effect::DestroyAllCreatures { no_regeneration }
                } else if kinds == "Permanent.nonLand"
                    || kinds.split(',').all(|kind| {
                        matches!(
                            kind,
                            "Artifact"
                                | "Battle"
                                | "Creature"
                                | "Enchantment"
                                | "Land"
                                | "Planeswalker"
                        )
                    })
                {
                    Effect::DestroyAllPermanents {
                        kinds,
                        no_regeneration,
                    }
                } else {
                    return Err("unsupported ValidCards".into());
                }
            }
            "Destroy"
                if matches!(
                    f.get("ValidTgts"),
                    Some(&"Creature.nonBlack" | &"Creature.nonArtifact+nonBlack")
                ) && f.get("NoRegen") == Some(&"True") =>
            {
                let nonartifact = take(&mut f, "ValidTgts")? == "Creature.nonArtifact+nonBlack";
                f.remove("NoRegen");
                f.remove("TgtPrompt");
                Effect::DestroyNonblackNoRegeneration { nonartifact }
            }
            "Destroy" if f.contains_key("ConditionDefined") => {
                for (key, value) in [
                    ("ValidTgts", "Creature"),
                    ("AITgts", "Creature.cmcLEX"),
                    ("ConditionDefined", "Targeted"),
                    ("ConditionPresent", "Creature.cmcLEX"),
                    ("ConditionCompare", "EQ1"),
                ] {
                    expect(&mut f, key, value)?;
                }
                let (revolt, normal) = vars
                    .get("X")
                    .and_then(|v| v.strip_prefix("Count$Revolt."))
                    .and_then(|v| v.split_once('.'))
                    .ok_or("unsupported destruction condition")?;
                Effect::DestroyWithRevolt {
                    normal: num(normal)?,
                    revolt: num(revolt)?,
                }
            }
            "Destroy" => {
                f.remove("TgtPrompt");
                let regenerate = f.remove("NoRegen").is_none();
                let restriction = take(&mut f, "ValidTgts")?;
                if restriction == "Permanent.OppCtrl"
                    && f.get("AITgts") == Some(&"Permanent.nonLand,Land.nonBasic")
                {
                    f.remove("AITgts");
                }
                let simple_limit = restriction
                    .strip_prefix("Creature.cmcLE")
                    .and_then(|n| n.parse::<u16>().ok());
                match (restriction, regenerate, simple_limit) {
                    ("Creature", true, _) => Effect::DestroyCreature,
                    ("Creature.nonBlack", true, _) => Effect::DestroyNonblack,
                    (_, true, Some(max)) => Effect::DestroyCreatureUpTo(max),
                    _ if crate::game::validity::battlefield_filter_supported(restriction) => {
                        Effect::DestroyMatchingPermanent {
                            restriction,
                            regenerate,
                        }
                    }
                    _ => return Err("unsupported destruction target".into()),
                }
            }
            "DelayedTrigger" if mode == "DB" && f.get("Phase") == Some(&"Upkeep") => {
                expect(&mut f, "Mode", "Phase")?;
                expect(&mut f, "Phase", "Upkeep")?;
                expect(&mut f, "ValidPlayer", "You")?;
                let mut lose = fields(
                    vars.get(take(&mut f, "Execute")?)
                        .ok_or("missing delayed trigger effect")?,
                )?;
                expect(&mut lose, "DB", "LosesGame")?;
                expect(&mut lose, "UnlessPayer", "You")?;
                expect(&mut lose, "Defined", "You")?;
                let printed = take(&mut lose, "UnlessCost")?;
                done(&lose)?;
                Effect::PactDebt(crate::game::pact::PactCost::parse(printed)?)
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Library")
                    && f.get("Destination") == Some(&"Graveyard") =>
            {
                for (key, value) in [
                    ("Origin", "Library"),
                    ("Destination", "Graveyard"),
                    ("ChangeType", "Card"),
                    ("ChangeNum", "1"),
                    ("Mandatory", "True"),
                ] {
                    expect(&mut f, key, value)?;
                }
                Effect::SearchGraveyardFuel
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Graveyard")
                    && f.get("DefinedPlayer") == Some(&"Player") =>
            {
                for (key, value) in [
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("ChangeType", "Creature"),
                    ("DefinedPlayer", "Player"),
                    ("ChangeNum", "1"),
                    ("Mandatory", "True"),
                    ("Hidden", "True"),
                ] {
                    expect(&mut f, key, value)?;
                }
                Effect::Exhume
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Library")
                    && f.get("ChangeType") == Some(&"Creature.Green+YouOwn") =>
            {
                expect(&mut f, "Origin", "Library")?;
                expect(&mut f, "ChangeType", "Creature.Green+YouOwn")?;
                expect(&mut f, "Destination", "Hand")?;
                expect(&mut f, "ChangeNum", "1")?;
                Effect::SearchGreenCreature
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Graveyard")
                    && f.get("Destination") == Some(&"Exile") =>
            {
                expect(&mut f, "Origin", "Graveyard")?;
                expect(&mut f, "Destination", "Exile")?;
                f.remove("TgtPrompt");
                let creatures_only = match take(&mut f, "ValidTgts")? {
                    "Card" => false,
                    "Creature" => true,
                    _ => return Err("unsupported graveyard exile target".into()),
                };
                Effect::ExileGraveyard { creatures_only }
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Hand")
                    && f.get("Destination") == Some(&"Battlefield")
                    && matches!(
                        f.get("ChangeType"),
                        Some(&"Land" | &"Land.YouOwn" | &"Permanent.cmcLEX")
                    ) =>
            {
                Effect::PlaceFromHand(hand_entry::placement(&mut f, None, vars)?)
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Hand")
                    && f.get("Destination") == Some(&"Battlefield") =>
            {
                for (key, value) in [
                    ("Origin", "Hand"),
                    ("Destination", "Battlefield"),
                    ("DefinedPlayer", "Player"),
                    ("ChangeType", "Creature,Artifact,Enchantment,Land"),
                    ("ChangeNum", "1"),
                ] {
                    expect(&mut f, key, value)?;
                }
                Effect::ShowAndTell
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Hand") && f.get("Destination") == Some(&"Library") =>
            {
                f.remove("Origin");
                f.remove("Destination");
                expect(&mut f, "Mandatory", "True")?;
                if f.remove("Reorder").is_some_and(|v| v != "True") {
                    return Err("unsupported hand return ordering".into());
                }
                let count = num(f.remove("ChangeNum").unwrap_or("1"))?;
                match f.remove("LibraryPosition") {
                    None | Some("0") => Effect::PutHandOnTop(count),
                    Some("-1") => Effect::PutHandOnBottom(count),
                    _ => return Err("unsupported hand return ordering".into()),
                }
            }
            "ChangeZone"
                if f.get("Defined")
                    .is_some_and(|s| s.starts_with("ValidGraveyard "))
                    && f.get("Origin") == Some(&"Graveyard")
                    && f.get("Destination") == Some(&"Battlefield") =>
            {
                Effect::ReturnFromGraveyards(reanimate::return_all(&mut f)?)
            }
            "ChangeZone"
                if mode == "SP"
                    && f.get("Origin") == Some(&"Graveyard")
                    && f.get("Destination") == Some(&"Hand") =>
            {
                f.remove("Origin");
                f.remove("Destination");
                f.remove("TgtPrompt");
                Effect::ReturnGraveyardCard(crate::game::graveyard_recovery::Selection::parse(
                    take(&mut f, "ValidTgts")?,
                )?)
            }
            "ChangeZone" if f.contains_key("TargetsWithDifferentCMC") => {
                reanimate::distinct_mana_values(&mut f, vars)?
            }
            "ChangeZone" if f.get("Origin") == Some(&"Graveyard") => {
                expect(&mut f, "Origin", "Graveyard")?;
                expect(&mut f, "Destination", "Battlefield")?;
                f.remove("TgtPrompt");
                let valid = take(&mut f, "ValidTgts")?;
                let unrestricted = reanimate::target_type(valid);
                let any_graveyard = unrestricted.is_some();
                if any_graveyard {
                    expect(&mut f, "GainControl", "True")?;
                }
                let max_mana_value = match valid {
                    _ if any_graveyard => None,
                    "Creature.YouOwn" | "Creature.YouCtrl" => None,
                    s => Some(
                        s.strip_prefix("Creature.cmcLE")
                            .and_then(|v| v.strip_suffix("+YouCtrl"))
                            .ok_or("unsupported graveyard target")?
                            .parse()
                            .map_err(|_| "invalid graveyard mana value")?,
                    ),
                };
                let (min_targets, max_targets) =
                    match (f.remove("TargetMin"), f.remove("TargetMax")) {
                        (None, None) => (1, 1),
                        (Some("0"), Some("2")) => (0, 2),
                        _ => return Err("unsupported reanimation target count".into()),
                    };
                let black_zombies = if let Some(buff) = f.remove("StaticEffect") {
                    let mut a = fields(vars.get(buff).ok_or("missing reanimation static effect")?)?;
                    for (key, value) in [
                        ("Mode", "Continuous"),
                        ("Affected", "Card.IsRemembered"),
                        ("AddType", "Zombie"),
                        ("AddColor", "Black"),
                    ] {
                        expect(&mut a, key, value)?;
                    }
                    done(&a)?;
                    true
                } else {
                    false
                };
                Effect::Reanimate(crate::game::Reanimation {
                    target_type: unrestricted.unwrap_or(crate::game::ReanimationTarget::Creature),
                    limit: crate::game::ReanimationLimit::Fixed {
                        min_targets,
                        max_targets,
                        max_mana_value,
                    },
                    black_zombies,
                    any_graveyard,
                    lose_mana_value: false,
                })
            }
            "ChangeZone" if f.get("Origin") == Some(&"Stack") && mode == "DB" => {
                for (key, value) in [
                    ("Defined", "Parent"),
                    ("Origin", "Stack"),
                    ("Destination", "Library"),
                ] {
                    expect(&mut f, key, value)?;
                }
                if next.is_some() {
                    return Err("unsupported effect after moving resolving spell".into());
                }
                if f.contains_key("Shuffle") {
                    expect(&mut f, "Shuffle", "True")?;
                    Effect::ShuffleResolvingSpell
                } else {
                    expect(&mut f, "LibraryPosition", "-1")?;
                    Effect::BottomResolvingSpell
                }
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Battlefield,Stack")
                    && f.get("Destination") == Some(&"Hand") =>
            {
                for (key, value) in [
                    ("TgtZone", "Stack,Battlefield"),
                    ("Origin", "Battlefield,Stack"),
                    ("Destination", "Hand"),
                ] {
                    expect(&mut f, key, value)?;
                }
                let (permanents, spells) = take(&mut f, "ValidTgts")?
                    .rsplit_once(',')
                    .ok_or("expected both permanent and spell return targets")?;
                if !crate::game::validity::battlefield_filter_supported(permanents) {
                    return Err("unsupported permanent return targets".into());
                }
                let opponent_spell_only = match spells {
                    "Card.inZoneStack" => false,
                    "Card.inZoneStack+OppCtrl" => true,
                    _ => return Err("unsupported spell return targets".into()),
                };
                f.remove("TgtPrompt");
                Effect::ReturnSpellOrPermanent(crate::game::SpellOrPermanentTargets {
                    permanents,
                    opponent_spell_only,
                })
            }
            "ChangeZone"
                if f.get("ConditionPresent") == Some(&"Permanent.nonLand+cmcLEY")
                    && vars.get("Y") == Some(&"Count$Converge") =>
            {
                for (key, value) in [
                    ("ValidTgts", "Permanent.nonLand"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    ("ConditionDefined", "Targeted"),
                    ("ConditionPresent", "Permanent.nonLand+cmcLEY"),
                    ("ConditionCompare", "EQ1"),
                ] {
                    expect(&mut f, key, value)?;
                }
                f.remove("TgtPrompt");
                Effect::Converge(ConvergeAction::ExileNonland)
            }
            "ChangeZone" if f.get("ValidTgts") == Some(&"Creature.dealtDamageToYouThisTurn") => {
                f.remove("ValidTgts");
                expect(&mut f, "Origin", "Battlefield")?;
                expect(&mut f, "Destination", "Exile")?;
                f.remove("TgtPrompt");
                Effect::ExileDamageDealer
            }
            "ChangeZone"
                if f.get("Origin") == Some(&"Library") && f.get("Destination") == Some(&"Hand") =>
            {
                Effect::LibraryTutor(matching_library_tutor(&mut f)?)
            }
            "ChangeZone" => {
                expect(&mut f, "ValidTgts", "Creature")?;
                expect(&mut f, "Origin", "Battlefield")?;
                if mode == "SP" && f.contains_key("AITgts") {
                    expect(&mut f, "AITgts", "Card.cmcGE3,Card.powerGE3")?;
                }
                f.remove("TgtPrompt");
                let to = match take(&mut f, "Destination")? {
                    "Exile" => Destination::Exile,
                    "Hand" => Destination::Hand,
                    "Graveyard" => Destination::Graveyard,
                    "Library" => {
                        let pos = f
                            .remove("LibraryPosition")
                            .unwrap_or("0")
                            .parse::<i16>()
                            .map_err(|_| "invalid library position")?;
                        if pos < -1 {
                            return Err("unsupported library position".into());
                        }
                        Destination::Library(pos)
                    }
                    _ => return Err("unsupported destination".into()),
                };
                Effect::MoveCreature(to)
            }
            "GainLife"
                if f.get("Defined") == Some(&"TargetedController")
                    && effects.iter().any(|e| {
                        matches!(e, Effect::MoveCreature(_) | Effect::DestroyCreature)
                    }) =>
            {
                f.remove("Defined");
                let amount = take(&mut f, "LifeAmount")?;
                let n = match vars.get(amount) {
                    Some(&"Targeted$CardPower") => LifeAmount::Power,
                    Some(&"Targeted$CardToughness") => LifeAmount::Toughness,
                    _ => LifeAmount::Literal(num(amount)?),
                };
                Effect::GainTargetControllerLife(n)
            }
            "GainLife" if f.contains_key("ConditionCheckSVar") => {
                if vars.get(take(&mut f, "ConditionCheckSVar")?)
                    != Some(&"Count$OptionalGenericCostPaid.1.0")
                {
                    return Err("unsupported conditional life gain".into());
                }
                Effect::GainLifeIfOptionalCostPaid(num(take(&mut f, "LifeAmount")?)?)
            }
            "GainLife" => {
                if f.remove("Defined").is_some_and(|v| v != "You") {
                    return Err("unsupported life gain recipient".into());
                }
                Effect::GainLife(num(take(&mut f, "LifeAmount")?)?)
            }
            "Mill" => {
                let targeted = match (f.remove("ValidTgts"), f.remove("Defined")) {
                    (Some("Player"), None) => true,
                    (None, Some("You")) => false,
                    _ => return Err("unsupported mill recipient".into()),
                };
                if f.remove("Destination")
                    .is_some_and(|zone| zone != "Graveyard")
                {
                    return Err("unsupported mill destination".into());
                }
                Effect::Mill {
                    amount: num(f.remove("NumCards").unwrap_or("1"))?,
                    targeted,
                }
            }
            "Dig"
                if f.get("DestinationZone") == Some(&"Battlefield")
                    && f.get("ChangeNum") == Some(&"Any") =>
            {
                let look = num(take(&mut f, "DigNum")?)?;
                for (key, value) in [
                    ("ChangeNum", "Any"),
                    ("ChangeValid", "Permanent"),
                    ("DestinationZone", "Battlefield"),
                    ("DestinationZone2", "Hand"),
                ] {
                    expect(&mut f, key, value)?;
                }
                Effect::DeployLibraryPermanents(look)
            }
            "RearrangeTopOfLibrary" => {
                expect(&mut f, "Defined", "You")?;
                let look = num(take(&mut f, "NumCards")?)?;
                let may_shuffle = match f.remove("MayShuffle") {
                    None => false,
                    Some("True") => true,
                    _ => return Err("unsupported rearrange shuffle".into()),
                };
                Effect::RearrangeTop { look, may_shuffle }
            }
            "Dig"
                if f.get("Optional") == Some(&"True")
                    && f.contains_key("ChangeValid")
                    && !f.contains_key("NoReveal") =>
            {
                Effect::LookForCard {
                    rule: optional_filtered_dig(&mut f)?,
                }
            }
            "Dig"
                if f.get("ChangeNum")
                    .and_then(|n| vars.get(n))
                    .is_some_and(|expr| expr.starts_with("Count$Compare ")) =>
            {
                Effect::SelectLibrary(dig_by_graveyard_types(&mut f, vars)?)
            }
            "Scry" | "Surveil" | "Dig" => Effect::SelectLibrary(library_selection(op, &mut f)?),
            "Draw" if f.get("Defined") == Some(&"Player") => {
                f.remove("Defined");
                match f.remove("NumCards").unwrap_or("1") {
                    "X" if vars.get("X") == Some(&"Count$xPaid") => Effect::EachDrawsX,
                    n => Effect::EachDraws(num(n)?),
                }
            }
            "Draw" => {
                if f.remove("Defined").is_some_and(|v| v != "You") {
                    return Err("unsupported draw recipient".into());
                }
                let count = f.remove("NumCards").unwrap_or("1");
                let target_filter = f.remove("ValidTgts");
                let targeted = target_filter == Some("Player");
                use crate::game::DrawForDiscards;
                use crate::game::draw::Amount;
                match (target_filter, vars.get(count).copied()) {
                    (Some("Opponent"), Some("TargetedPlayer$CardsDiscardedThisTurn")) => {
                        Effect::DrawForDiscards(DrawForDiscards::TargetOpponent)
                    }
                    (Some(filter), _) if filter != "Player" => {
                        return Err("unsupported draw target filter".into());
                    }
                    (None, Some("PlayerCountPropertyYou$CardsDiscardedThisTurn")) => {
                        Effect::DrawForDiscards(DrawForDiscards::Controller)
                    }
                    (None, _) if count == "1" && f.contains_key("ConditionCheckSVar") => {
                        if vars.get(take(&mut f, "ConditionCheckSVar")?)
                            != Some(&"PlayerCountPropertyYou$CardsDiscardedThisTurn")
                        {
                            return Err("unsupported draw condition".into());
                        }
                        Effect::DrawForDiscards(DrawForDiscards::OneIfControllerDiscarded)
                    }
                    (None, Some("Count$Converge")) => Effect::Converge(ConvergeAction::Draw),
                    (_, Some("Count$xPaid")) => Effect::VariableDraw {
                        targeted,
                        amount: Amount::PaidX,
                    },
                    (Some("Player"), Some("TargetedPlayer$CardsInLibrary/HalfUp")) => {
                        Effect::VariableDraw {
                            targeted,
                            amount: Amount::HalfLibrary,
                        }
                    }
                    _ if targeted => Effect::DrawPlayer(num(count)?),
                    _ => Effect::Draw(num(count)?),
                }
            }
            "AddTurn" if !f.contains_key("ExtraTurnDelayedTrigger") => {
                if f.remove("Defined").is_some_and(|p| p != "You") {
                    return Err("unsupported extra-turn recipient".into());
                }
                Effect::ExtraTurns(num(f.remove("NumTurns").unwrap_or("1"))?)
            }
            "AddTurn" => {
                expect(&mut f, "NumTurns", "1")?;
                let delayed = take(&mut f, "ExtraTurnDelayedTrigger")?;
                let execute = take(&mut f, "ExtraTurnDelayedTriggerExecute")?;
                let mut trigger = fields(vars.get(delayed).ok_or("missing delayed trigger")?)?;
                expect(&mut trigger, "ThisTurn", "True")?;
                expect(&mut trigger, "Mode", "Phase")?;
                expect(&mut trigger, "Phase", "End of Turn")?;
                done(&trigger)?;
                let mut consequence = fields(vars.get(execute).ok_or("missing trigger effect")?)?;
                expect(&mut consequence, "DB", "LosesGame")?;
                expect(&mut consequence, "Defined", "You")?;
                done(&consequence)?;
                Effect::ExtraTurnWithEndLoss
            }
            _ => return Err(format!("unsupported spell effect {op}")),
        };
        effects.push(effect);
        done(&f)?;
        let Some(key) = next else {
            break;
        };
        if !seen.insert(key) {
            return Err("cyclic SubAbility".into());
        }
        current = vars.get(key).ok_or("unknown SubAbility")?;
        mode = "DB";
    }
    Ok((effects, discard_cost))
}

fn land_untap_lock(
    effect: &mut HashMap<&str, &str>,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    expect(effect, "Duration", "UntilTheEndOfYourNextUntap")?;
    let rule = vars
        .get(take(effect, "ReplacementEffects")?)
        .ok_or("missing land untap replacement")?;
    untap_replacement(rule, "Land.YouCtrl")
}

fn untap_replacement(script: &str, subject: &str) -> Result<(), String> {
    let mut rule = fields(script)?;
    expect(&mut rule, "Event", "Untap")?;
    expect(&mut rule, "ValidCard", subject)?;
    expect(&mut rule, "ValidStepTurnToController", "Player.Activator")?;
    expect(&mut rule, "Layer", "CantHappen")?;
    rule.remove("Description");
    done(&rule)
}

fn named_group_removal<'a>(
    spell: &'a str,
    action: &str,
    group: &'a str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::named_group::Rule<'a>, String> {
    use crate::game::{
        Destination,
        named_group::{Action, Rule},
        validity,
    };
    let mut spell = fields(spell)?;
    expect(&mut spell, "SP", "Pump")?;
    let target = take(&mut spell, "ValidTgts")?;
    if !validity::battlefield_filter_supported(target) {
        return Err("unsupported named group target".into());
    }
    spell.remove("TgtPrompt");
    spell.remove("SubAbility");
    spell.remove("StackDescription");
    spell.remove("AILogic");
    done(&spell)?;

    let (group_type, qualifiers) = group
        .split_once('.')
        .ok_or("missing named group restriction")?;
    if !matches!(group_type, "Permanent" | "Card") && validity::type_name(group_type).is_none() {
        return Err("unsupported named group type".into());
    }
    let mut tokens_only = false;
    let mut same_controller = false;
    for property in qualifiers.split('+') {
        match property {
            "NotDefinedTargeted" | "sharesNameWith Targeted" => (),
            "token" => tokens_only = true,
            "ControlledBy TargetedController" => same_controller = true,
            _ => return Err("unsupported named group restriction".into()),
        }
    }
    let mut action = fields(action)?;
    action.remove("StackDescription");
    action.remove("AILogic");
    let effect = match take(&mut action, "DB")? {
        "DestroyAll" => {
            take(&mut action, "ValidCards")?;
            Action::Destroy
        }
        "ChangeZoneAll" => {
            take(&mut action, "ChangeType")?;
            expect(&mut action, "Origin", "Battlefield")?;
            let destination = match take(&mut action, "Destination")? {
                "Hand" => Destination::Hand,
                "Exile" => Destination::Exile,
                _ => return Err("unsupported named group destination".into()),
            };
            if action.contains_key("Defined") {
                expect(&mut action, "Defined", "TargetedController")?;
                same_controller = true;
            }
            if let Some(key) = action.remove("SubAbility") {
                if destination != Destination::Exile || !same_controller {
                    return Err("unsupported follow-up to named group move".into());
                }
                let mut follow = fields(vars.get(key).ok_or("missing named exile follow-up")?)?;
                follow.remove("StackDescription");
                match take(&mut follow, "DB")? {
                    "ChangeZoneAll" => {
                        for (key, value) in [
                            ("Defined", "TargetedController"),
                            ("ChangeType", "Targeted.sameName"),
                            ("Origin", "Graveyard,Hand"),
                            ("Destination", "Exile"),
                        ] {
                            expect(&mut follow, key, value)?;
                        }
                        done(&follow)?;
                        Action::ExileFromBattlefieldHandAndGraveyard
                    }
                    "Investigate" => {
                        expect(&mut action, "Shuffle", "True")?;
                        expect(&mut action, "RememberLKI", "True")?;
                        expect(&mut follow, "Defined", "RememberedController")?;
                        if vars.get(take(&mut follow, "Num")?)
                            != Some(&"RememberedLKI$Valid Card.!token")
                        {
                            return Err("unsupported count of exiled cards".into());
                        }
                        let mut cleanup = fields(
                            vars.get(take(&mut follow, "SubAbility")?)
                                .ok_or("missing named exile cleanup")?,
                        )?;
                        expect(&mut cleanup, "DB", "Cleanup")?;
                        expect(&mut cleanup, "ClearRemembered", "True")?;
                        done(&cleanup)?;
                        done(&follow)?;
                        Action::ExileAndInvestigate
                    }
                    _ => return Err("unsupported named exile follow-up".into()),
                }
            } else {
                Action::Move(destination)
            }
        }
        _ => return Err("unsupported named group effect".into()),
    };
    done(&action)?;
    Ok(Rule {
        target,
        group_type,
        tokens_only,
        same_controller,
        action: effect,
    })
}

fn named_group_pump<'a>(
    spell: &'a str,
    link: &str,
    group: &str,
) -> Result<crate::game::named_group::Rule<'a>, String> {
    use crate::game::named_group::{Action, Rule};
    let mut spell = fields(spell)?;
    expect(&mut spell, "SP", "Pump")?;
    let target = take(&mut spell, "ValidTgts")?;
    if !crate::game::validity::battlefield_filter_supported(target) {
        return Err("unsupported named group target".into());
    }
    spell.remove("SubAbility");
    spell.remove("StackDescription");
    let mut link = fields(link)?;
    expect(&mut link, "DB", "PumpAll")?;
    expect(&mut link, "ValidCards", group)?;
    let stats = |fields: &mut HashMap<&str, &str>| -> Result<(i32, i32), String> {
        Ok((
            fields
                .remove("NumAtt")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "variable named power change")?,
            fields
                .remove("NumDef")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "variable named toughness change")?,
        ))
    };
    let action = Action::Pump {
        target: stats(&mut spell)?,
        group: stats(&mut link)?,
    };
    done(&spell)?;
    done(&link)?;
    Ok(Rule {
        target,
        group_type: if group == "Targeted.Creature+Other+sameName" {
            "Creature"
        } else {
            "Card"
        },
        tokens_only: false,
        same_controller: false,
        action,
    })
}

fn named_group_winnow<'a>(spell: &'a str, draw: &str) -> Result<Vec<Effect<'a>>, String> {
    use crate::game::named_group::{Action, Rule};
    let mut spell = fields(spell)?;
    expect(&mut spell, "SP", "Destroy")?;
    let target = take(&mut spell, "ValidTgts")?;
    if !crate::game::validity::battlefield_filter_supported(target) {
        return Err("unsupported conditional destruction target".into());
    }
    take(&mut spell, "ConditionCheckSVar")?;
    expect(&mut spell, "ConditionSVarCompare", "GE2")?;
    take(&mut spell, "SubAbility")?;
    done(&spell)?;
    let mut draw = fields(draw)?;
    expect(&mut draw, "DB", "Draw")?;
    expect(&mut draw, "Defined", "You")?;
    let amount = take(&mut draw, "NumCards")?
        .parse()
        .map_err(|_| "unsupported draw count")?;
    done(&draw)?;
    Ok(vec![
        Effect::AffectNamedGroup(Rule {
            target,
            group_type: "Permanent",
            tokens_only: false,
            same_controller: false,
            action: Action::DestroyIfShared,
        }),
        Effect::Draw(amount),
    ])
}
pub(crate) fn self_discount<'a>(
    card: &mut Card<'a>,
    script: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    let mut f = fields(script)?;
    for (key, value) in [
        ("Mode", "ReduceCost"),
        ("ValidCard", "Card.Self"),
        ("Type", "Spell"),
        ("EffectZone", "All"),
    ] {
        expect(&mut f, key, value)?;
    }
    let amount = vars
        .get(take(&mut f, "Amount")?)
        .copied()
        .ok_or("missing cost reduction amount")?;
    if let Some((variable, rate)) = amount
        .strip_prefix("SVar$")
        .and_then(|v| v.split_once("/Times."))
        && vars.get(variable) == Some(&"Count$xPaid")
    {
        expect(&mut f, "Relative", "True")?;
        let rate = rate
            .parse::<u16>()
            .map_err(|_| "nonliteral sacrifice discount")?;
        if rate == 0 || std::mem::replace(&mut card.sacrifice_cost_reduction, rate) != 0 {
            return Err("invalid sacrifice discount".into());
        }
    } else if let Some(rate) = amount
        .strip_prefix("PlayerCountPropertyYou$CardsDiscardedThisTurn")
        .and_then(|modifier| match modifier {
            "" => Some(1),
            "/Twice" => Some(2),
            _ => None,
        })
    {
        expect(&mut f, "Relative", "True")?;
        if card.discard_discount != 0 {
            return Err("multiple discard discounts".into());
        }
        card.discard_discount = rate;
    } else if amount == "Count$Domain" {
        if std::mem::replace(&mut card.domain_discount, true) {
            return Err("multiple domain discounts".into());
        }
    } else {
        let rule = crate::game::spell_cost::GraveyardDiscount::parse(amount)?;
        if card.graveyard_discount.replace(rule).is_some() {
            return Err("multiple graveyard discounts".into());
        }
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn sacrifice_discount_cost(
    action: &str,
    printed: crate::mana::ManaCost,
) -> Result<(), String> {
    let mut action = fields(action)?;
    expect(&mut action, "SP", "PermanentCreature")?;
    let mana = take(&mut action, "Cost")?
        .strip_suffix(" Sac<X/Creature>")
        .ok_or("unsupported variable casting sacrifice")?;
    if mana.parse::<crate::mana::ManaCost>()? != printed {
        return Err("casting sacrifice has a different mana cost".into());
    }
    expect(&mut action, "AILogic", "SacToReduceCost")?;
    action.remove("AdditionalDesc");
    done(&action)
}
pub fn compile_upkeep_win(script: &str, vars: &HashMap<&str, &str>) -> Result<Permanent, String> {
    let mut f = fields(script)?;
    expect(&mut f, "Mode", "Phase")?;
    expect(&mut f, "Phase", "Upkeep")?;
    expect(&mut f, "TriggerZones", "Battlefield")?;
    expect(&mut f, "ValidPlayer", "You")?;
    expect(&mut f, "LifeTotal", "You")?;
    let life = take(&mut f, "LifeAmount")?
        .strip_prefix("EQ")
        .ok_or("unsupported life condition")?
        .parse()
        .map_err(|_| "nonliteral life threshold")?;
    let mut effect = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing upkeep effect")?,
    )?;
    expect(&mut effect, "DB", "WinsGame")?;
    expect(&mut effect, "Defined", "You")?;
    done(&effect)?;
    done(&f)?;
    Ok(Permanent::WinAtUpkeepAtLife(life))
}

pub fn cant_happen(script: &str) -> Result<(&str, bool), String> {
    let mut f = fields(script)?;
    let event = take(&mut f, "Event")?;
    expect(&mut f, "ActiveZones", "Battlefield")?;
    expect(&mut f, "Layer", "CantHappen")?;
    if f.contains_key("Secondary") {
        expect(&mut f, "Secondary", "True")?;
    }
    f.remove("Description");
    if !matches!(event, "GameWin" | "GameLoss") {
        return Err(format!("unsupported replacement event {event}"));
    }
    let own = match take(&mut f, "ValidPlayer")? {
        "You" => true,
        "Opponent" => false,
        _ => return Err("unsupported game-end replacement player".into()),
    };
    done(&f)?;
    Ok((event, own))
}

pub(crate) fn cycling_discard(script: &str, vars: &HashMap<&str, &str>) -> Result<u16, String> {
    let mut trigger = fields(script)?;
    expect(&mut trigger, "Mode", "Cycled")?;
    expect(&mut trigger, "ValidCard", "Card.Self")?;
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing cycling trigger effect")?,
    )?;
    done(&trigger)?;
    for (field, expected) in [
        ("DB", "Discard"),
        ("ValidTgts", "Player"),
        ("Mode", "Random"),
    ] {
        expect(&mut action, field, expected)?;
    }
    let number = take(&mut action, "NumCards")?
        .parse()
        .map_err(|_| "invalid cycling discard count")?;
    done(&action)?;
    Ok(number)
}

pub(crate) fn cycling_counter(
    script: &str,
    action: &str,
) -> Result<crate::game::CyclingCounter, String> {
    let mut trigger = fields(script)?;
    expect(&mut trigger, "Mode", "Cycled")?;
    expect(&mut trigger, "ValidCard", "Card.Self")?;
    take(&mut trigger, "Execute")?;
    let optional_trigger = match trigger.remove("OptionalDecider") {
        Some("You") => true,
        None => false,
        _ => return Err("unsupported optional cycling trigger decider".into()),
    };
    done(&trigger)?;

    let mut effect = fields(action)?;
    expect(&mut effect, "DB", "Counter")?;
    let (target_types, other_controller) = match take(&mut effect, "TargetType")? {
        "Activated.YouDontCtrl,Triggered.YouDontCtrl" => ("Activated,Triggered", true),
        target_types => (target_types, false),
    };
    let targets = counter_targets(target_types, take(&mut effect, "ValidTgts")?)?;
    let optional_effect = match effect.remove("Optional") {
        Some("True") => true,
        None => false,
        _ => return Err("unsupported optional cycling counter effect".into()),
    };
    let fee = effect
        .remove("UnlessCost")
        .map(|cost| cost.parse().map_err(|_| "nonliteral cycling counter fee"))
        .transpose()?;
    effect.remove("TgtPrompt");
    done(&effect)?;
    Ok(crate::game::CyclingCounter {
        targets,
        other_controller,
        optional: optional_trigger || optional_effect,
        fee,
    })
}

/// Recognize a block trigger which destroys the other creature and reads its last known toughness.
pub fn compile_block_trigger(script: &str, vars: &HashMap<&str, &str>) -> Result<bool, String> {
    let mut trigger = fields(script)?;
    expect(&mut trigger, "Mode", "AttackerBlockedByCreature")?;
    let as_attacker = match (
        take(&mut trigger, "ValidCard")?,
        take(&mut trigger, "ValidBlocker")?,
    ) {
        ("Card.Self", "Creature") => true,
        ("Creature", "Card.Self") => false,
        _ => return Err("unsupported block trigger participants".into()),
    };
    if trigger.contains_key("Secondary") {
        expect(&mut trigger, "Secondary", "True")?;
    }
    let ability = |name: &str| {
        vars.get(name)
            .copied()
            .ok_or_else(|| format!("missing trigger clause {name}"))
    };
    let mut destroy = fields(ability(take(&mut trigger, "Execute")?)?)?;
    done(&trigger)?;
    expect(&mut destroy, "DB", "Destroy")?;
    expect(
        &mut destroy,
        "Defined",
        if as_attacker {
            "TriggeredBlockerLKICopy"
        } else {
            "TriggeredAttackerLKICopy"
        },
    )?;
    let mut gain = fields(ability(take(&mut destroy, "SubAbility")?)?)?;
    done(&destroy)?;
    expect(&mut gain, "DB", "GainLife")?;
    expect(&mut gain, "Defined", "You")?;
    let amount = ability(take(&mut gain, "LifeAmount")?)?;
    done(&gain)?;
    if amount
        != if as_attacker {
            "TriggeredBlocker$CardToughness"
        } else {
            "TriggeredAttacker$CardToughness"
        }
    {
        return Err("unsupported block trigger life amount".into());
    }
    Ok(as_attacker)
}

pub(crate) fn is_artifact_reveal_mana(line: &str) -> bool {
    crate::ability::field(line, "AB") == Some("Reveal")
        && crate::ability::field(line, "RevealValid") == Some("Card.Artifact+YouCtrl")
        && crate::ability::field(line, "AnyNumber") == Some("True")
}

pub(crate) fn dynamic_mana<'a>(
    script: &'a str,
    variable: impl Fn(&str) -> Option<&'a str>,
) -> Result<crate::mana::DynamicMana, String> {
    use crate::mana::{DynamicMana, production_mask};
    let mut a = fields(script)?;
    expect(&mut a, "Cost", "T")?;
    let ability = match take(&mut a, "AB")? {
        "Reveal" => {
            expect(&mut a, "RevealValid", "Card.Artifact+YouCtrl")?;
            expect(&mut a, "AnyNumber", "True")?;
            expect(&mut a, "RememberRevealed", "True")?;
            let mut mana = fields(
                variable(take(&mut a, "SubAbility")?).ok_or("missing reveal mana ability")?,
            )?;
            expect(&mut mana, "DB", "Mana")?;
            expect(&mut mana, "Produced", "C")?;
            if variable(take(&mut mana, "Amount")?) != Some("Remembered$Amount/Twice") {
                return Err("expected two mana per revealed artifact".into());
            }
            let mut cleanup =
                fields(variable(take(&mut mana, "SubAbility")?).ok_or("missing reveal cleanup")?)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&mana)?;
            done(&cleanup)?;
            DynamicMana::RevealHandArtifacts
        }
        "ManaReflected" => {
            match (
                take(&mut a, "ReflectProperty")?,
                take(&mut a, "ColorOrType")?,
                take(&mut a, "Valid")?,
            ) {
                ("Produce", "Color", "Land.OppCtrl") => DynamicMana::OpposingLandColors,
                ("Produce", "Type", "Land.YouCtrl") => DynamicMana::ControlledLandManaTypes,
                ("Is", "Color", "Defined.Imprinted") => DynamicMana::ImprintedColors,
                _ => return Err("unsupported reflected mana source".into()),
            }
        }
        "Mana" if a.contains_key("IsPresent") => {
            use crate::game::land_types::BasicLandType;
            let mut required = 0;
            for ty in take(&mut a, "IsPresent")?.split(',') {
                let ty = ty
                    .strip_suffix(".YouCtrl")
                    .and_then(BasicLandType::parse)
                    .ok_or("unsupported mana activation condition")?;
                required |= ty.mask();
            }
            let colors = production_mask(take(&mut a, "Produced")?)
                .filter(|n| n.count_ones() == 1)
                .ok_or("unsupported conditional mana output")?;
            DynamicMana::ControlledLandTypes { required, colors }
        }
        "Mana" if a.get("Produced") == Some(&"Combo ColorIdentity") => {
            a.remove("Produced");
            DynamicMana::CommanderIdentity
        }
        "Mana" if a.contains_key("Amount") => {
            expect(&mut a, "Produced", "C")?;
            let (complete, incomplete) = variable(take(&mut a, "Amount")?)
                .and_then(|s| s.strip_prefix("Count$UrzaLands."))
                .and_then(|s| s.split_once('.'))
                .ok_or("unsupported variable mana amount")?;
            DynamicMana::UrzaLands {
                complete: complete.parse().map_err(|_| "invalid Urza land output")?,
                incomplete: incomplete.parse().map_err(|_| "invalid Urza land output")?,
            }
        }
        "Mana" => {
            let var = take(&mut a, "ConditionCheckSVar")?;
            if variable(var) != Some("PlayerCountPropertyYou$LandsPlayed") {
                return Err("unsupported mana condition".into());
            }
            expect(&mut a, "ConditionSVarCompare", "EQ0")?;
            let mut alternate = fields(
                variable(take(&mut a, "SubAbility")?).ok_or("missing alternate mana ability")?,
            )?;
            expect(&mut alternate, "DB", "Mana")?;
            expect(&mut alternate, "ConditionCheckSVar", var)?;
            expect(&mut alternate, "ConditionSVarCompare", "GE1")?;
            let before =
                production_mask(take(&mut a, "Produced")?).ok_or("unsupported mana production")?;
            let after = production_mask(take(&mut alternate, "Produced")?)
                .ok_or("unsupported mana production")?;
            done(&alternate)?;
            DynamicMana::LandDrop { before, after }
        }
        _ => return Err("unsupported dynamic mana ability".into()),
    };
    done(&a)?;
    Ok(ability)
}

/// Decode a mana batch sized by the same controlled permanents in manual and planned payments.
pub(crate) fn counted_mana(
    line: &str,
    script: &str,
) -> Result<Option<crate::mana::ManaFilter>, String> {
    compile_mana_batch(line, |key| crate::ability::svar(script, key), false)
}

pub(crate) fn max_speed_mana<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::mana::ManaFilter, String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Mode", "Continuous")?;
    expect(&mut rule, "AffectedDefined", "Self")?;
    expect(&mut rule, "Condition", "MaxSpeed")?;
    let ability = vars
        .get(take(&mut rule, "AddAbility")?)
        .ok_or("missing ability granted at max speed")?;
    rule.remove("Description");
    done(&rule)?;
    compile_mana_batch(ability, |key| vars.get(key).copied(), true)?
        .ok_or_else(|| "unsupported max speed mana amount".into())
}

fn compile_mana_batch<'a>(
    line: &'a str,
    svar: impl FnOnce(&str) -> Option<&'a str>,
    requires_max_speed: bool,
) -> Result<Option<crate::mana::ManaFilter>, String> {
    use crate::mana::{ManaFilter, ManaOutput, PermanentCount, production_mask};
    let amount = crate::ability::field(line, "Amount");
    let count = amount
        .map(|amount| svar(amount).unwrap_or(amount))
        .and_then(PermanentCount::parse);
    if count.is_none() && !requires_max_speed {
        return Ok(None);
    }
    let mut ability = fields(line)?;
    expect(&mut ability, "AB", "Mana")?;
    if requires_max_speed {
        if ability.contains_key("PrecostDesc") {
            expect(&mut ability, "PrecostDesc", "Max speed —")?;
        }
        if ability.contains_key("Secondary") {
            expect(&mut ability, "Secondary", "True")?;
        }
    }
    let cost = take(&mut ability, "Cost")?;
    let fee = if cost == "T" {
        crate::mana::ManaCost::ZERO
    } else {
        let mana = cost
            .strip_suffix(" T")
            .ok_or("expected a tap mana ability")?;
        if !mana
            .split_whitespace()
            .all(|s| s.parse::<u16>().is_ok() || s.chars().all(|c| "WUBRGCS/".contains(c)))
        {
            return Err("unsupported mana activation shard".into());
        }
        mana.parse()?
    };
    let produced = take(&mut ability, "Produced")?;
    let output = if count.is_none() {
        let amount = amount
            .map(str::parse::<u16>)
            .transpose()
            .map_err(|_| "unsupported max speed mana amount")?;
        mana_output(produced, amount.unwrap_or(1))?
    } else if produced == "Combo Any" {
        ManaOutput::Combination {
            colors: crate::mana::COLORS,
            amount: 0,
        }
    } else {
        let colors = production_mask(produced).ok_or("unsupported counted mana output")?;
        if produced.starts_with("Combo ") {
            ManaOutput::Combination { colors, amount: 0 }
        } else {
            ManaOutput::OneColor { colors, amount: 0 }
        }
    };
    ability.remove("Amount");
    done(&ability)?;
    Ok(Some(ManaFilter {
        sacrifice_source: false,
        untaps_source: false,
        exerts_source: false,
        grant: None,
        requires_max_speed,
        fee,
        output,
        counted: count,
        storage: None,
    }))
}

pub(crate) fn storage_mana(
    line: &str,
    script: &str,
) -> Result<Option<crate::mana::ManaFilter>, String> {
    use crate::mana::{
        ManaCost, ManaFilter, ManaOutput, SpellRestriction, SpendingRule, StorageMana,
    };
    let Some(cost) = crate::ability::field(line, "Cost") else {
        return Ok(None);
    };
    let Some(cost_prefix) = cost.strip_suffix(" SubCounter<X/STORAGE>") else {
        return Ok(None);
    };
    let mut rule = fields(line)?;
    expect(&mut rule, "AB", "Mana")?;
    take(&mut rule, "Cost")?;
    expect(&mut rule, "Amount", "X")?;
    if crate::ability::svar(script, "X") != Some("Count$xPaid") {
        return Err("unsupported storage counter amount".into());
    }
    let (taps, fee) = match cost_prefix {
        "T" => (true, ManaCost::ZERO),
        "1" => (false, ManaCost::generic(1)),
        _ => return Err("unsupported storage activation cost".into()),
    };
    let produced = take(&mut rule, "Produced")?;
    let colors = if produced == "Combo Any" {
        crate::mana::COLORS
    } else {
        crate::mana::production_mask(produced).ok_or("unsupported storage mana colors")?
    };
    let output = if produced.starts_with("Combo ") {
        ManaOutput::Combination { colors, amount: 0 }
    } else {
        ManaOutput::OneColor { colors, amount: 0 }
    };
    let spending = if let Some(valid) = rule.remove("RestrictValid") {
        let subtype = valid
            .strip_prefix("Spell.")
            .and_then(|v| v.split_once(",Activated."))
            .and_then(|(spell, ability)| {
                (ability.strip_suffix("+inZoneBattlefield") == Some(spell)).then_some(spell)
            })
            .and_then(crate::game::animation::canonical_creature_type)
            .ok_or("unsupported storage mana restriction")?;
        Some(SpendingRule {
            spells: SpellRestriction::SubtypeSpellOrBattlefieldAbility(subtype),
            prevents_countering: false,
        })
    } else {
        None
    };
    if rule.contains_key("AILogic") {
        expect(&mut rule, "AILogic", "ManaRitualBattery")?;
        expect(&mut rule, "AINoRecursiveCheck", "True")?;
    }
    rule.remove("CostDesc");
    done(&rule)?;
    Ok(Some(ManaFilter {
        sacrifice_source: false,
        untaps_source: false,
        exerts_source: false,
        grant: None,
        requires_max_speed: false,
        fee,
        output,
        counted: None,
        storage: Some(StorageMana { taps, spending }),
    }))
}

pub(crate) fn storage_upkeep(trigger: &str, linked: &str) -> Result<(), String> {
    let mut trigger = fields(trigger)?;
    for (key, value) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("PresentDefined", "Self"),
        ("IsPresent", "Card.tapped"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut ability = fields(linked)?;
    for (key, value) in [
        ("DB", "PutCounter"),
        ("Defined", "Self"),
        ("CounterType", "STORAGE"),
        ("CounterNum", "1"),
    ] {
        expect(&mut ability, key, value)?;
    }
    done(&ability)
}

pub(crate) enum CompiledMana {
    ExileFromHand(u8),
    BlackLotus(crate::mana::PermanentMana),
    Simple(crate::mana::PermanentMana),
    DiscardHand(crate::mana::PermanentMana),
    Filter(crate::mana::ManaFilter),
}
pub(crate) fn mana_counter_cost(token: &str) -> Option<crate::mana::CounterCost> {
    let (amount, kind) = token
        .strip_prefix("SubCounter<")?
        .strip_suffix('>')?
        .split_once('/')?;
    Some(crate::mana::CounterCost {
        kind: if kind == "P1P1" {
            crate::game::StatCounter::Plus
        } else {
            crate::game::StatCounter::mana_counter(kind)?
        },
        amount: amount.parse::<u16>().ok().filter(|&n| n > 0)?,
        sacrifice_when_empty: false,
    })
}

fn mana_life_change(
    effect: &mut HashMap<&str, &str>,
    script: &str,
    gain: bool,
) -> Result<crate::mana::ManaEffect, String> {
    use crate::mana::{ManaEffect, ManaLifeCondition, ManaLifeRecipient};
    let recipient = match effect.remove("Defined") {
        None | Some("You") => ManaLifeRecipient::Controller,
        Some("Player.Opponent") => ManaLifeRecipient::Opponents,
        Some("Player") => ManaLifeRecipient::EachPlayer,
        _ => return Err("unsupported mana life recipient".into()),
    };
    let amount = effect.remove("LifeAmount").unwrap_or("1");
    let (amount, condition) = if crate::ability::svar(script, amount) == Some("Count$Blessing.0.1")
    {
        ("1", ManaLifeCondition::NoCityBlessing)
    } else if let Some(filter) = effect.remove("ConditionPresent") {
        if effect.contains_key("ConditionCompare") {
            expect(effect, "ConditionCompare", "GE1")?;
        }
        let compiled = [
            "Mutant.Other+YouCtrl",
            "Planeswalker.Nissa+YouCtrl",
            "God.YouCtrl,Demigod.YouCtrl,Enchantment.YouCtrl+Legendary",
        ]
        .into_iter()
        .find(|&candidate| candidate == filter)
        .ok_or("unsupported mana life condition")?;
        (amount, ManaLifeCondition::Controls(compiled))
    } else {
        (amount, ManaLifeCondition::Always)
    };
    let amount = amount
        .parse::<u16>()
        .map_err(|_| "invalid mana life amount")?;
    Ok(ManaEffect::ChangeLife {
        delta: i32::from(amount) * if gain { 1 } else { -1 },
        recipient,
        condition,
    })
}

pub(crate) fn mana_exert_cost(cost: &str) -> Option<&str> {
    cost.strip_suffix(" Exert<1/CARDNAME/this land>")
}

pub(crate) fn mana_ability(script: &str, card: &str) -> Result<CompiledMana, String> {
    use crate::mana::{
        ManaCost, ManaEffect, ManaFilter, ManaGrant, PermanentMana, SacrificeCost, production_mask,
    };
    let mut ability = fields(script)?;
    expect(&mut ability, "AB", "Mana")?;
    let raw_cost = take(&mut ability, "Cost")?;
    let produced = take(&mut ability, "Produced")?;
    let amount: u16 = ability
        .remove("Amount")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "unsupported mana amount")?;
    if ability.get("AILogic") == Some(&"BlackLotus") {
        expect(&mut ability, "AILogic", "BlackLotus")?;
        done(&ability)?;
        if raw_cost != "T Sac<1/CARDNAME>" || produced != "Any" || amount != 3 {
            return Err("unsupported Black Lotus mana rules".into());
        }
        return Ok(CompiledMana::BlackLotus(PermanentMana {
            spending: None,
            grant: None,
            tap_helper: None,
            effect: None,
            life: 0,
            required_artifacts: 0,
            counter_cost: None,
            colors: 31,
            adds_chosen_color: false,
            taps: true,
            sacrifice: SacrificeCost::Source,
            amount,
        }));
    }
    if raw_cost == "ExileFromHand<1/CARDNAME>" {
        expect(&mut ability, "ActivationZone", "Hand")?;
        done(&ability)?;
        let mask = production_mask(produced)
            .filter(|mask| mask.count_ones() == 1 && amount == 1)
            .ok_or("unsupported hand-exile mana output")?;
        return Ok(CompiledMana::ExileFromHand(mask));
    }
    if raw_cost == "Sac<1/CARDNAME> Discard<0/Hand>" {
        expect(&mut ability, "InstantSpeed", "True")?;
        done(&ability)?;
        let colors = production_mask(produced)
            .filter(|_| !produced.starts_with("Combo "))
            .ok_or("unsupported hand-discard mana output")?;
        if amount == 0 {
            return Err("empty mana batch".into());
        }
        return Ok(CompiledMana::DiscardHand(PermanentMana {
            spending: None,
            grant: None,
            tap_helper: None,
            effect: None,
            life: 0,
            required_artifacts: 0,
            counter_cost: None,
            colors,
            adds_chosen_color: false,
            taps: false,
            sacrifice: SacrificeCost::Source,
            amount,
        }));
    }
    let required_artifacts = match (ability.remove("IsPresent"), ability.remove("Activation")) {
        (None, None) => 0,
        (Some("Artifact.YouCtrl"), None) => 1,
        (None, Some("Metalcraft")) => {
            if ability.contains_key("PrecostDesc") {
                expect(&mut ability, "PrecostDesc", "Metalcraft —")?;
            }
            3
        }
        _ => return Err("unsupported artifact mana activation condition".into()),
    };
    let spending = if let Some(valid) = ability.remove("RestrictValid") {
        use crate::mana::{SpellRestriction, SpendingRule};
        let spells = match valid {
            "Spell.Creature" => SpellRestriction::Creature,
            "Spell.Creature+ChosenType" => SpellRestriction::ChosenCreatureType,
            "Spell.Creature+ChosenType,Activated.Creature+ChosenType" => {
                SpellRestriction::ChosenCreatureSpellOrAbility
            }
            "Spell.nonCreature" => SpellRestriction::Noncreature,
            "Spell.Artifact" => SpellRestriction::Artifact,
            "CantCastNonArtifactSpells" => SpellRestriction::ArtifactSpellOrOtherPayment,
            "Spell.Artifact,Activated.Artifact+inZoneBattlefield" => {
                SpellRestriction::ArtifactSpellOrBattlefieldAbility
            }
            "Spell.Legendary" => SpellRestriction::Legendary,
            "Spell.Planeswalker" => SpellRestriction::Planeswalker,
            "Spell.Instant,Spell.Sorcery" => SpellRestriction::InstantOrSorcery,
            "Activated.Land" => SpellRestriction::LandAbility,
            _ => {
                let subtype = valid
                    .strip_prefix("Spell.")
                    .and_then(|v| v.split_once(",Activated."))
                    .and_then(|(spell, ability)| {
                        (ability.strip_suffix("+inZoneBattlefield") == Some(spell)).then_some(spell)
                    })
                    .ok_or_else(|| format!("unsupported mana spending restriction {valid}"))?;
                let (subtype, colorless) = subtype
                    .strip_suffix("+Colorless")
                    .map_or((subtype, false), |ty| (ty, true));
                let subtype = crate::game::animation::canonical_creature_type(subtype)
                    .ok_or_else(|| format!("unsupported mana spending restriction {valid}"))?;
                if colorless {
                    SpellRestriction::ColorlessSubtypeSpellOrBattlefieldAbility(subtype)
                } else {
                    SpellRestriction::SubtypeSpellOrBattlefieldAbility(subtype)
                }
            }
        };
        let prevents_countering = match ability.remove("AddsNoCounter") {
            Some("True") => true,
            None => false,
            _ => return Err("unsupported mana counter protection".into()),
        };
        Some(SpendingRule {
            spells,
            prevents_countering,
        })
    } else {
        None
    };
    let grant = match (
        ability.remove("AddsKeywords"),
        ability.remove("AddsKeywordsValid"),
        ability.remove("AddsKeywordsUntil"),
    ) {
        (None, None, None) => None,
        (Some("Haste"), Some("Spell.Creature"), Some("UntilEOT")) => Some(ManaGrant::CreatureHaste),
        (Some("Haste"), Some("Spell.Dragon+Creature"), Some("UntilEOT")) => {
            Some(ManaGrant::DragonHaste)
        }
        (Some("Haste"), Some("Spell.Creature"), None) => Some(ManaGrant::LastingHaste),
        _ => return Err("unsupported keyword granted by spent mana".into()),
    };
    let mut counter_cost = mana_counter_cost(raw_cost.strip_prefix("T ").unwrap_or(raw_cost));
    let effect = if let Some(key) = ability.remove("SubAbility") {
        let mut sub = fields(crate::ability::svar(card, key).ok_or("missing linked mana effect")?)?;
        let effect = match take(&mut sub, "DB")? {
            "Sacrifice" => {
                let cost = counter_cost.as_mut().ok_or("expected mana counter cost")?;
                expect(&mut sub, "SacValid", "Self")?;
                let empty = take(&mut sub, "ConditionPresent")?;
                if empty.strip_prefix("Card.Self+counters_EQ0_") != Some(cost.kind.name()) {
                    return Err("unsupported mana sacrifice condition".into());
                }
                cost.sacrifice_when_empty = true;
                None
            }
            "DealDamage" => {
                expect(&mut sub, "Defined", "You")?;
                let amount = take(&mut sub, "NumDmg")?
                    .parse()
                    .map_err(|_| "invalid mana damage amount")?;
                (amount != 0).then_some(ManaEffect::DamageController(amount))
            }
            "Poison" => {
                expect(&mut sub, "Defined", "You")?;
                let amount = take(&mut sub, "Num")?
                    .parse()
                    .map_err(|_| "invalid mana poison amount")?;
                (amount != 0).then_some(ManaEffect::PoisonController(amount))
            }
            "Effect" => {
                expect(&mut sub, "RememberObjects", "Self")?;
                expect(&mut sub, "ExileOnMoved", "Battlefield")?;
                expect(&mut sub, "Duration", "UntilTheEndOfYourNextUntap")?;
                let key = take(&mut sub, "ReplacementEffects")?;
                untap_replacement(
                    crate::ability::svar(card, key).ok_or("missing mana untap replacement")?,
                    "Card.IsRemembered",
                )?;
                Some(ManaEffect::SkipUntap)
            }
            "Pump" => {
                expect(&mut sub, "Defined", "Self")?;
                expect(
                    &mut sub,
                    "KW",
                    "HIDDEN During your next untap step, as you untap your permanents, return CARDNAME to its owner's hand.",
                )?;
                expect(&mut sub, "Duration", "Permanent")?;
                Some(ManaEffect::ReturnOnUntap)
            }
            op @ ("GainLife" | "LoseLife") => {
                Some(mana_life_change(&mut sub, card, op == "GainLife")?)
            }
            _ => return Err("unsupported linked mana effect".into()),
        };
        done(&sub)?;
        effect
    } else {
        None
    };
    if matches!(
        effect,
        Some(ManaEffect::ChangeLife {
            delta: 1..,
            recipient: crate::mana::ManaLifeRecipient::Controller,
            ..
        })
    ) && ability.contains_key("AILogic")
    {
        expect(&mut ability, "AILogic", "AtOppEOT")?;
    }
    done(&ability)?;
    if amount == 0 {
        return Err("empty mana batch".into());
    }
    let exert_cost = mana_exert_cost(raw_cost);
    let exerts_source = exert_cost.is_some();
    let raw_cost = exert_cost.unwrap_or(raw_cost);
    let (raw_cost, life) = if let Some(value) = raw_cost
        .strip_prefix("T PayLife<")
        .and_then(|v| v.strip_suffix('>'))
    {
        (
            "T",
            value
                .parse::<u16>()
                .map_err(|_| "invalid life cost for mana")?,
        )
    } else {
        (raw_cost, 0)
    };
    let raw_cost = if counter_cost.is_some() {
        if raw_cost.starts_with("T ") { "T" } else { "" }
    } else {
        raw_cost
    };
    use crate::mana::ManaTapHelper;
    let tap_helper = match raw_cost {
        "T tapXType<1/Creature>" | "tapXType<1/Creature>" => {
            Some(ManaTapHelper::Creature { colors: 0 })
        }
        "tapXType<1/Creature.Blue>" => Some(ManaTapHelper::Creature {
            colors: 1 << crate::mana::Color::Blue as u8,
        }),
        "tapXType<1/Artifact>" => Some(ManaTapHelper::Artifact),
        _ => None,
    };
    let untaps_source = raw_cost.ends_with(" Q");
    let (taps, sacrifice, fee) = match raw_cost {
        "" if counter_cost.is_some() => (false, SacrificeCost::None, ManaCost::ZERO),
        "T" | "T tapXType<1/Creature>" => (true, SacrificeCost::None, ManaCost::ZERO),
        _ if tap_helper.is_some() => (false, SacrificeCost::None, ManaCost::ZERO),
        "Sac<1/CARDNAME>" => (false, SacrificeCost::Source, ManaCost::ZERO),
        "T Sac<1/CARDNAME>"
        | "T Sac<1/CARDNAME/this token>"
        | "T Sac<1/CARDNAME/this creature>" => (true, SacrificeCost::Source, ManaCost::ZERO),
        "Sac<1/Creature>" => (false, SacrificeCost::Creature, ManaCost::ZERO),
        "T Sac<1/Creature>" => (true, SacrificeCost::Creature, ManaCost::ZERO),
        "Sac<1/Artifact>" => (false, SacrificeCost::Artifact, ManaCost::ZERO),
        "T Sac<1/Artifact>" => (true, SacrificeCost::Artifact, ManaCost::ZERO),
        _ => {
            let (mana, sacrifice) = if let Some(mana) = raw_cost.strip_suffix(" T Sac<1/CARDNAME>")
            {
                (mana, SacrificeCost::Source)
            } else {
                (
                    raw_cost
                        .strip_suffix(if untaps_source { " Q" } else { " T" })
                        .ok_or("unsupported mana ability cost")?,
                    SacrificeCost::None,
                )
            };
            // Each activation shard must consume a fixed number of units.
            if !mana
                .split_whitespace()
                .all(|s| s.parse::<u16>().is_ok() || s.chars().all(|c| "WUBRGCS/".contains(c)))
            {
                return Err("unsupported mana activation shard".into());
            }
            (true, sacrifice, mana.parse()?)
        }
    };
    let chosen = crate::mana::chosen_color_production(produced);
    if let Some(colors) = production_mask(produced).or(chosen)
        && fee.remaining() == 0
        && !untaps_source
        && !exerts_source
        && !(amount > 1 && produced.starts_with("Combo "))
    {
        return Ok(CompiledMana::Simple(PermanentMana {
            spending,
            grant,
            tap_helper,
            effect,
            life,
            required_artifacts,
            counter_cost,
            colors,
            adds_chosen_color: chosen.is_some(),
            taps,
            sacrifice,
            amount,
        }));
    }
    if spending.is_some() {
        return Err("unsupported restricted mana filter".into());
    }
    if life != 0 || required_artifacts != 0 || counter_cost.is_some() || effect.is_some() {
        return Err("unsupported mixed mana output with an additional cost or effect".into());
    }
    let output = if produced == "Special EachColorAmong_Valid Permanent.YouCtrl"
        && raw_cost == "T"
        && amount == 1
    {
        crate::mana::ManaOutput::EachControlledColor(0)
    } else {
        mana_output(produced, amount)?
    };
    if !taps || tap_helper.is_some() || sacrifice.chooses_permanent() {
        return Err("unsupported cost for mixed mana production".into());
    }
    Ok(CompiledMana::Filter(ManaFilter {
        sacrifice_source: sacrifice == SacrificeCost::Source,
        untaps_source,
        exerts_source,
        grant,
        requires_max_speed: false,
        fee,
        output,
        counted: None,
        storage: None,
    }))
}

pub(crate) fn library_mana(
    card: &str,
    root: &str,
) -> Result<crate::game::library_mana::LibraryMana, String> {
    use crate::game::library_mana::{LibraryMana, Production};
    let mut f = fields(root)?;
    expect(&mut f, "AB", "Mana")?;
    let cost = take(&mut f, "Cost")?;
    let (fee, mill, sacrifice) = if let Some(n) = cost
        .strip_prefix("T Mill<")
        .and_then(|c| c.strip_suffix('>'))
    {
        (
            crate::mana::ManaCost::ZERO,
            n.parse().map_err(|_| "unsupported mill cost")?,
            false,
        )
    } else if let Some(fee) = cost.strip_suffix(" T Sac<1/CARDNAME>") {
        (fee.parse()?, 0, true)
    } else {
        return Err("unsupported library-moving activation cost".into());
    };
    let produced = take(&mut f, "Produced")?;
    let output = if produced == "Special EachColoredManaSymbol_Milled" && mill > 0 {
        expect(&mut f, "InstantSpeed", "True")?;
        Production::MilledSymbols
    } else {
        Production::Printed(mana_output(
            produced,
            f.remove("Amount")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "variable stack mana amount")?,
        )?)
    };
    let mut draw = 0;
    if let Some(key) = f.remove("SubAbility") {
        let mut sub = fields(crate::ability::svar(card, key).ok_or("missing mana subability")?)?;
        expect(&mut sub, "DB", "Draw")?;
        draw = sub
            .remove("NumCards")
            .unwrap_or("1")
            .parse()
            .map_err(|_| "variable draw amount")?;
        done(&sub)?;
    }
    done(&f)?;
    Ok(LibraryMana {
        fee,
        output,
        mill,
        draw,
        sacrifice,
    })
}
pub(crate) fn parley_mana(
    card: &str,
    root: &str,
) -> Result<crate::game::library_mana::LibraryMana, String> {
    use crate::game::library_mana::{LibraryMana, Production};
    fn next<'a>(
        card: &'a str,
        mut f: HashMap<&'a str, &'a str>,
    ) -> Result<HashMap<&'a str, &'a str>, String> {
        let key = take(&mut f, "SubAbility")?;
        done(&f)?;
        fields(crate::ability::svar(card, key).ok_or("missing parley subability")?)
    }
    let mut f = fields(root)?;
    expect(&mut f, "AB", "PeekAndReveal")?;
    expect(&mut f, "Cost", "T")?;
    expect(&mut f, "Defined", "Player")?;
    expect(&mut f, "RememberRevealed", "True")?;
    f.remove("PrecostDesc");
    let mut f = next(card, f)?;
    expect(&mut f, "DB", "Mana")?;
    expect(&mut f, "Produced", "G")?;
    let variable = take(&mut f, "Amount")?;
    if crate::ability::svar(card, variable) != Some("Remembered$Valid Card.nonLand") {
        return Err("unsupported parley mana count".into());
    }
    let mut f = next(card, f)?;
    expect(&mut f, "DB", "GainLife")?;
    expect(&mut f, "LifeAmount", variable)?;
    let mut f = next(card, f)?;
    expect(&mut f, "DB", "Draw")?;
    expect(&mut f, "Defined", "Player")?;
    let mut f = next(card, f)?;
    expect(&mut f, "DB", "Cleanup")?;
    expect(&mut f, "ClearRemembered", "True")?;
    done(&f)?;
    Ok(LibraryMana {
        fee: crate::mana::ManaCost::ZERO,
        output: Production::Parley,
        mill: 0,
        draw: 0,
        sacrifice: false,
    })
}
fn mana_output(produced: &str, amount: u16) -> Result<crate::mana::ManaOutput, String> {
    use crate::mana::{ManaOutput, production_mask};
    if amount == 0 {
        return Err("empty mana batch".into());
    }
    Ok(if let Some(colors) = production_mask(produced) {
        if produced.starts_with("Combo ") {
            ManaOutput::Combination { colors, amount }
        } else {
            ManaOutput::OneColor { colors, amount }
        }
    } else {
        let units = produced
            .split_whitespace()
            .map(|s| {
                production_mask(s)
                    .filter(|c| c.count_ones() == 1)
                    .ok_or("unsupported mana production")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if units.is_empty() {
            return Err("empty mana production".into());
        }
        ManaOutput::Fixed(units.repeat(usize::from(amount)))
    })
}

fn entry_mana_output(
    action: &mut HashMap<&str, &str>,
    life_loss: u16,
) -> Result<crate::game::EntryMana, String> {
    use crate::mana::{SpellRestriction, SpendingRule};
    let output = mana_output(
        take(action, "Produced")?,
        action
            .remove("Amount")
            .unwrap_or("1")
            .parse()
            .map_err(|_| "invalid entry mana amount")?,
    )?;
    if action
        .remove("Defined")
        .is_some_and(|recipient| recipient != "You")
    {
        return Err("unsupported entry mana recipient".into());
    }
    let spending = match action.remove("RestrictValid") {
        None => None,
        Some("Spell.Creature") => Some(SpendingRule {
            spells: SpellRestriction::Creature,
            prevents_countering: false,
        }),
        _ => return Err("unsupported entry mana spending restriction".into()),
    };
    Ok(crate::game::EntryMana {
        output,
        spending,
        life_loss,
    })
}

pub(crate) fn life_cost(token: &str) -> Option<u16> {
    token
        .strip_prefix("PayLife<")?
        .strip_suffix('>')?
        .parse::<u16>()
        .ok()
        .filter(|&n| n > 0)
}

pub(crate) fn upkeep_life_tutor(line: &str, action: &str) -> Result<u16, String> {
    let mut trigger = fields(line)?;
    for (key, value) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
        ("OptionalDecider", "You"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut tutor = fields(action)?;
    for (key, value) in [
        ("AB", "ChangeZone"),
        ("Origin", "Library"),
        ("Destination", "Library"),
        ("LibraryPosition", "0"),
        ("ChangeType", "Card"),
        ("ChangeNum", "1"),
    ] {
        expect(&mut tutor, key, value)?;
    }
    let life = life_cost(take(&mut tutor, "Cost")?).ok_or("invalid optional tutor life payment")?;
    done(&tutor)?;
    Ok(life)
}

pub fn draw_ability(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::DrawAbility, String> {
    use crate::game::{DrawAbility, DrawCount};
    let mut f = fields(script)?;
    expect(&mut f, "AB", "Draw")?;
    let raw = take(&mut f, "Cost")?;
    let mut life = 0;
    let mut tap = false;
    let mut sacrifice = false;
    let mut mana = Vec::new();
    for token in raw.split_whitespace() {
        if let Some(n) = life_cost(token) {
            life = u16::checked_add(life, n).ok_or("life cost overflow")?;
        } else {
            match token {
                "T" if !tap => tap = true,
                "Sac<1/CARDNAME>" if !sacrifice => sacrifice = true,
                _ => mana.push(token),
            }
        }
    }
    let cost = if mana.is_empty() {
        crate::mana::ManaCost::ZERO
    } else {
        mana.join(" ").parse()?
    };
    if cost.x_symbols != 0 {
        return Err("unsupported variable draw cost".into());
    }
    if !tap && !sacrifice && life == 0 && cost == crate::mana::ManaCost::ZERO {
        return Err("unsupported draw cost".into());
    }
    let cards = match f.remove("NumCards").unwrap_or("1") {
        "X" if vars.get("X") == Some(&"Count$Valid Permanent.YouCtrl$Colors") => {
            DrawCount::ControlledColors
        }
        n => DrawCount::Fixed(n.parse().map_err(|_| "unsupported card count")?),
    };
    let targeted = if f.contains_key("ValidTgts") {
        expect(&mut f, "ValidTgts", "Player")?;
        f.remove("TgtPrompt");
        if !matches!(cards, DrawCount::Fixed(_)) {
            return Err("unsupported targeted draw count".into());
        }
        true
    } else {
        false
    };
    if f.remove("Defined")
        .is_some_and(|player| targeted || player != "You")
    {
        return Err("unsupported activated draw recipient".into());
    }
    let threshold = if f.contains_key("Activation") {
        expect(&mut f, "Activation", "Threshold")?;
        f.remove("PrecostDesc");
        true
    } else {
        false
    };
    let mut placement = None;
    let mut discard_after = 0;
    if let Some(link) = f.remove("SubAbility") {
        let mut action = fields(vars.get(link).ok_or("missing effect after draw")?)?;
        if !matches!(cards, DrawCount::Fixed(_)) {
            return Err("unsupported variable draw with a follow-up effect".into());
        }
        match take(&mut action, "DB")? {
            "ChangeZone" if !targeted => {
                let rule = hand_entry::placement(&mut action, None, vars)?;
                if rule.kicked
                    || !matches!(
                        rule.filter,
                        crate::game::hand_entry::PlacementFilter::Land { .. }
                    )
                {
                    return Err("unsupported hand placement after activated draw".into());
                }
                placement = Some(rule);
            }
            "Discard" => {
                expect(
                    &mut action,
                    "Defined",
                    if targeted { "Targeted" } else { "You" },
                )?;
                expect(&mut action, "Mode", "TgtChoose")?;
                discard_after = action
                    .remove("NumCards")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "unsupported discard count")?;
            }
            _ => return Err("unsupported effect after draw".into()),
        }
        done(&action)?;
    }
    done(&f)?;
    Ok(DrawAbility {
        targeted,
        threshold,
        discard_after,
        placement,
        life,
        tap,
        cost,
        cards,
        sacrifice,
    })
}
pub(crate) fn combat_graveyard_return(
    raw: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::mana::ManaCost, String> {
    let mut f = fields(raw)?;
    for (key, value) in [
        ("Mode", "DamageDoneOnce"),
        ("CombatDamage", "True"),
        ("ValidSource", "Creature.YouCtrl"),
        ("TriggerZones", "Graveyard"),
        ("ValidTarget", "Player"),
        ("IsPresent", "Card.StrictlySelf"),
        ("PresentZone", "Graveyard"),
        ("PresentPlayer", "You"),
    ] {
        expect(&mut f, key, value)?;
    }
    let mut effect = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing combat graveyard return ability")?,
    )?;
    done(&f)?;
    expect(&mut effect, "AB", "ChangeZone")?;
    expect(&mut effect, "Origin", "Graveyard")?;
    expect(&mut effect, "Destination", "Hand")?;
    let cost: crate::mana::ManaCost = take(&mut effect, "Cost")?.parse()?;
    if cost.x_symbols != 0 {
        return Err("unsupported variable graveyard return cost".into());
    }
    done(&effect)?;
    Ok(cost)
}

pub(crate) fn graveyard_entry_attachment(
    raw: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::EntryReturn, String> {
    let mut trigger = fields(raw)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
        ("TriggerZones", "Graveyard"),
        ("OptionalDecider", "You"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let (power, toughness) = take(&mut trigger, "ValidCard")?
        .strip_prefix("Creature.powerEQ")
        .and_then(|v| v.strip_suffix("+YouCtrl"))
        .and_then(|v| v.split_once("+toughnessEQ"))
        .ok_or("unsupported creature for graveyard entry return")?;
    let action = |key| {
        fields(
            vars.get(key)
                .ok_or("missing graveyard entry return clause")?,
        )
    };
    let mut returning = action(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut returning, key, value)?;
    }
    let mut attach = action(take(&mut returning, "SubAbility")?)?;
    done(&returning)?;
    expect(&mut attach, "DB", "Attach")?;
    expect(&mut attach, "Defined", "TriggeredCardLKICopy")?;
    done(&attach)?;
    Ok(crate::game::EntryReturn {
        power: power.parse().map_err(|_| "invalid entering power")?,
        toughness: toughness
            .parse()
            .map_err(|_| "invalid entering toughness")?,
    })
}

pub(crate) fn bloodrush(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::bloodrush::Bloodrush, String> {
    use crate::game::bloodrush::{Bloodrush, Bonus, Granted};
    let mut f = fields(script)?;
    expect(&mut f, "AB", "Pump")?;
    expect(&mut f, "ActivationZone", "Hand")?;
    expect(&mut f, "PrecostDesc", "Bloodrush —")?;
    expect(&mut f, "ValidTgts", "Creature.attacking")?;
    f.remove("TgtPrompt");
    let cost: crate::mana::ManaCost = take(&mut f, "Cost")?
        .strip_suffix(" Discard<1/CARDNAME>")
        .ok_or("unsupported bloodrush cost")?
        .parse()?;
    if cost.x_symbols != 0 {
        return Err("variable bloodrush cost".into());
    }
    let bonus = match (take(&mut f, "NumAtt")?, take(&mut f, "NumDef")?) {
        ("+X", "+X") if vars.get("X") == Some(&"Count$Valid Land.YouCtrl") => {
            Bonus::ControlledLands
        }
        (p, t) => Bonus::Fixed(
            p.parse().map_err(|_| "unsupported bloodrush power")?,
            t.parse().map_err(|_| "unsupported bloodrush toughness")?,
        ),
    };
    let keyword = match f.remove("KW") {
        None => None,
        Some("Trample") => Some(Granted::Trample),
        Some("First Strike") => Some(Granted::FirstStrike),
        Some("Double Strike") => Some(Granted::DoubleStrike),
        Some("Deathtouch") => Some(Granted::Deathtouch),
        _ => return Err("unsupported bloodrush keyword".into()),
    };
    done(&f)?;
    Ok(Bloodrush {
        cost,
        bonus,
        keyword,
    })
}
pub(crate) fn self_pump(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::SelfPump, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "Pump")?;
    let skip_turns = if let Some(sub) = f.remove("SubAbility") {
        let mut action = fields(vars.get(sub).ok_or("missing self-pump subability")?)?;
        expect(&mut action, "DB", "SkipTurn")?;
        expect(&mut action, "Defined", "You")?;
        let count = take(&mut action, "NumTurns")?
            .parse()
            .map_err(|_| "invalid number of skipped turns")?;
        done(&action)?;
        count
    } else {
        0
    };
    let printed_cost = take(&mut f, "Cost")?;
    let sacrifice_artifact = printed_cost == "Sac<1/Artifact>";
    let cost: crate::mana::ManaCost = if sacrifice_artifact {
        crate::mana::ManaCost::ZERO
    } else {
        printed_cost.parse()?
    };
    if cost.x_symbols != 0 || cost.remaining() == 0 && skip_turns == 0 && !sacrifice_artifact {
        return Err("unsupported pump cost".into());
    }
    let power = f
        .remove("NumAtt")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "unsupported pump power")?;
    let toughness = f
        .remove("NumDef")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "unsupported pump toughness")?;
    if power == 0 && toughness == 0 {
        return Err("empty pump".into());
    }
    if f.remove("Defined").is_some_and(|v| v != "Self") {
        return Err("unsupported pump subject".into());
    }
    let activation_limit = f
        .remove("ActivationLimit")
        .map(str::parse)
        .transpose()
        .map_err(|_| "unsupported pump activation limit")?;
    done(&f)?;
    Ok(crate::game::SelfPump {
        activation_limit,
        cost,
        sacrifice_artifact,
        power,
        toughness,
        skip_turns,
    })
}

pub enum CombatStatic<'a> {
    LandType(crate::game::LandTypeEffect),
    DevotionBonus(u16),
    CreatureAbilityLoss(Option<(u16, u16)>),
    PreventPlayerCounters,
    PreventPermanentCounters,
    FreeHandSpells,
    IgnoreLegendRule,
    UnlimitedHand,
    UnlimitedLandPlays,
    ExtraLandPlays(u16),
    HasteForTeam,
    SpendAsAnyColor,
    RestrictNamedActivations,
    RestrictBattlefieldActivations(crate::game::activation_restriction::BattlefieldRule<'a>),
    ProhibitOwnCreatureSpells,
    CastRestriction(crate::game::cast_restriction::Rule),
    MustAttack,
    PlayerMustAttack,
    NoWalls,
    NoSmallerPowerBlockers,
    ExcludeBlockersThroughPower(i32),
    CantBlock,
    BlocksOnlyFlying,
    AttackTax(u16),
    MaxAttackers(u16),
    MaxBlockers(u16),
    CantAttackControllerByType(&'a str),
    AttackRequiresDefenderLand(u16),
}
pub fn combat_static<'a>(
    script: &'a str,
    vars: &HashMap<&str, &str>,
) -> Result<CombatStatic<'a>, String> {
    let mut f = fields(script)?;
    f.remove("Description");
    let effect = match take(&mut f, "Mode")? {
        "CantPutCounter" if f.contains_key("ValidPlayer") => {
            expect(&mut f, "ValidPlayer", "Player")?;
            CombatStatic::PreventPlayerCounters
        }
        "CantPutCounter" => {
            expect(&mut f, "AffectedZone", "Battlefield")?;
            expect(
                &mut f,
                "ValidCard",
                "Creature.inZoneBattlefield,Artifact.inZoneBattlefield,Enchantment.inZoneBattlefield,Land.inZoneBattlefield",
            )?;
            CombatStatic::PreventPermanentCounters
        }
        "CantBeActivated" => {
            let valid = take(&mut f, "ValidCard")?;
            if valid == "Card.NamedCard" {
                expect(&mut f, "ValidSA", "Activated.!ManaAbility")?;
                CombatStatic::RestrictNamedActivations
            } else {
                use crate::game::activation_restriction::{BattlefieldRule, Blocked};
                let blocks = match f.remove("ValidSA") {
                    None | Some("Activated") => Blocked::ALL,
                    Some("Activated.!ManaAbility") => Blocked::NONMANA,
                    Some("Activated.Loyalty") => Blocked::LOYALTY,
                    _ => return Err("unsupported activation restriction".into()),
                };
                let (valid, enchanted_only) = valid
                    .strip_suffix(".EnchantedBy")
                    .map_or((valid, false), |valid| (valid, true));
                match f.remove("AffectedZone") {
                    Some("Battlefield") => {}
                    None if blocks == Blocked::LOYALTY || enchanted_only => {}
                    _ => return Err("unsupported activation restriction zone".into()),
                }
                if !crate::game::validity::battlefield_filter_supported(valid) {
                    return Err("unsupported source for an activation restriction".into());
                }
                let opponents_only = match f.remove("Activator") {
                    None | Some("Player") => false,
                    Some("Opponent") => true,
                    _ => return Err("unsupported activator for an activation restriction".into()),
                };
                let controller_turn = match f.remove("Condition") {
                    None => false,
                    Some("PlayerTurn") => true,
                    _ => return Err("unsupported condition for an activation restriction".into()),
                };
                if f.contains_key("Secondary") {
                    expect(&mut f, "Secondary", "True")?;
                }
                CombatStatic::RestrictBattlefieldActivations(BattlefieldRule {
                    valid,
                    enchanted_only,
                    blocks,
                    opponents_only,
                    controller_turn,
                })
            }
        }
        "IgnoreLegendRule" => CombatStatic::IgnoreLegendRule,
        "Devotion" => {
            expect(&mut f, "ValidPlayer", "You")?;
            CombatStatic::DevotionBonus(
                f.remove("Value")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "invalid devotion modifier")?,
            )
        }
        "Continuous" if f.contains_key("RemoveAllAbilities") => {
            expect(&mut f, "Affected", "Creature")?;
            expect(&mut f, "RemoveAllAbilities", "True")?;
            let base = match (f.remove("SetPower"), f.remove("SetToughness")) {
                (Some(p), Some(t)) => Some((
                    p.parse().map_err(|_| "invalid base power")?,
                    t.parse().map_err(|_| "invalid base toughness")?,
                )),
                (None, None) => None,
                _ => return Err("unpaired base power and toughness".into()),
            };
            CombatStatic::CreatureAbilityLoss(base)
        }
        "Continuous" if f.contains_key("AdjustLandPlays") => {
            expect(&mut f, "Affected", "You")?;
            match take(&mut f, "AdjustLandPlays")? {
                "Unlimited" => CombatStatic::UnlimitedLandPlays,
                count => CombatStatic::ExtraLandPlays(
                    count.parse().map_err(|_| "invalid additional land count")?,
                ),
            }
        }
        "Continuous" if f.contains_key("SetMaxHandSize") => {
            expect(&mut f, "Affected", "You")?;
            expect(&mut f, "SetMaxHandSize", "Unlimited")?;
            CombatStatic::UnlimitedHand
        }
        "Continuous" if f.get("Affected") == Some(&"Forest,Saproling") => {
            for (k, v) in [
                ("Affected", "Forest,Saproling"),
                ("SetPower", "1"),
                ("SetToughness", "1"),
                ("AddType", "Land & Creature & Forest & Saproling"),
                ("SetColor", "Green"),
            ] {
                expect(&mut f, k, v)?;
            }
            CombatStatic::LandType(crate::game::LandTypeEffect::ForestSaprolings)
        }
        "Continuous"
            if f.get("Affected") == Some(&"Swamp") && f.get("AddType") == Some(&"Creature") =>
        {
            for (key, value) in [
                ("Affected", "Swamp"),
                ("SetPower", "1"),
                ("SetToughness", "1"),
                ("AddType", "Creature"),
                ("SetColor", "Black"),
            ] {
                expect(&mut f, key, value)?;
            }
            CombatStatic::LandType(crate::game::LandTypeEffect::SwampCreatures)
        }
        "Continuous" if f.get("Affected") == Some(&"Land") && f.contains_key("AddType") => {
            expect(&mut f, "Affected", "Land")?;
            let ty = crate::game::BasicLandType::parse(take(&mut f, "AddType")?)
                .ok_or("unsupported added land type")?;
            CombatStatic::LandType(crate::game::LandTypeEffect::AllLandsGain(ty))
        }
        "Continuous" if f.contains_key("RemoveLandTypes") => {
            expect(&mut f, "Affected", "Land.nonBasic")?;
            expect(&mut f, "AddType", "Mountain")?;
            expect(&mut f, "RemoveLandTypes", "True")?;
            CombatStatic::LandType(crate::game::LandTypeEffect::NonbasicMountains)
        }
        "Continuous" if f.contains_key("MayPlayWithoutManaCost") => {
            for (key, value) in [
                ("Affected", "Card.nonLand+YouOwn"),
                ("AffectedZone", "Hand"),
                ("MayPlay", "True"),
                ("MayPlayWithoutManaCost", "True"),
            ] {
                expect(&mut f, key, value)?;
            }
            CombatStatic::FreeHandSpells
        }
        "Continuous" => {
            expect(&mut f, "Affected", "Creature.YouCtrl")?;
            expect(&mut f, "AddKeyword", "Haste")?;
            CombatStatic::HasteForTeam
        }
        "ManaConvert" => {
            expect(&mut f, "ValidPlayer", "You")?;
            expect(&mut f, "ManaConversion", "AnyType->AnyColor")?;
            CombatStatic::SpendAsAnyColor
        }
        "CantBeCast"
            if f.get("ValidCard") == Some(&"Creature")
                && f.get("Caster") == Some(&"You")
                && f.len() == 2 =>
        {
            f.clear();
            CombatStatic::ProhibitOwnCreatureSpells
        }
        "CantBeCast" => return Ok(CombatStatic::CastRestriction(cast_restriction::rule(f)?)),
        "MustAttack" => {
            expect(&mut f, "ValidCreature", "Card.Self")?;
            CombatStatic::MustAttack
        }
        "PlayerMustAttack" => {
            expect(&mut f, "ValidPlayer", "Opponent")?;
            expect(&mut f, "MustAttack", "You,Planeswalker.YouCtrl")?;
            CombatStatic::PlayerMustAttack
        }
        "CantBlock" => {
            if !matches!(take(&mut f, "ValidCard")?, "Card.Self" | "Creature.Self") {
                return Err("unsupported blocking restriction".into());
            }
            CombatStatic::CantBlock
        }
        "CantBlockBy" => match (
            take(&mut f, "ValidAttacker")?,
            take(&mut f, "ValidBlocker")?,
        ) {
            ("Creature.Self", "Creature.Wall") => CombatStatic::NoWalls,
            ("Creature.Self", blocker) if blocker.starts_with("Creature.powerLE") => {
                CombatStatic::ExcludeBlockersThroughPower(
                    blocker["Creature.powerLE".len()..]
                        .parse()
                        .map_err(|_| "nonliteral blocker power limit")?,
                )
            }
            ("Creature.Self", blocker)
                if blocker
                    .strip_prefix("Creature.powerLT")
                    .and_then(|key| vars.get(key))
                    == Some(&"Count$CardPower") =>
            {
                CombatStatic::NoSmallerPowerBlockers
            }
            ("Creature.withoutFlying", "Creature.Self") => CombatStatic::BlocksOnlyFlying,
            _ => return Err("unsupported attacker and blocker requirements".into()),
        },
        "CantAttackUnless" => {
            expect(&mut f, "ValidCard", "Creature")?;
            expect(&mut f, "Target", "You")?;
            CombatStatic::AttackTax(
                take(&mut f, "Cost")?
                    .parse()
                    .map_err(|_| "nonliteral attack tax")?,
            )
        }
        "CantAttack" if f.contains_key("UnlessDefender") => {
            expect(&mut f, "ValidCard", "Card.Self")?;
            let land = take(&mut f, "UnlessDefender")?
                .strip_prefix("controls")
                .and_then(crate::game::landwalk::condition)
                .filter(|&mask| mask & 31 != 0)
                .ok_or("unsupported defending player's land type")?;
            CombatStatic::AttackRequiresDefenderLand(land)
        }
        "CantAttack" => {
            expect(&mut f, "Target", "You,Planeswalker.YouCtrl")?;
            let subtype = take(&mut f, "ValidCard")?
                .strip_prefix("Creature.")
                .filter(|ty| crate::game::animation::creature_type(ty))
                .ok_or("unsupported prohibited attacking subtype")?;
            CombatStatic::CantAttackControllerByType(subtype)
        }
        "AttackRestrict" => CombatStatic::MaxAttackers(
            take(&mut f, "MaxAttackers")?
                .parse()
                .map_err(|_| "invalid attacker limit")?,
        ),
        "BlockRestrict" => CombatStatic::MaxBlockers(
            take(&mut f, "MaxBlockers")?
                .parse()
                .map_err(|_| "invalid blocker limit")?,
        ),
        mode => return Err(format!("unsupported static ability {mode}")),
    };
    done(&f)?;
    Ok(effect)
}

pub(crate) fn sacrifice_without_permanent<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::board_ability::Filter<'a>, String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Mode", "Always")?;
    expect(&mut rule, "TriggerZones", "Battlefield")?;
    expect(&mut rule, "PresentCompare", "EQ0")?;
    let required = board_ability::filter(take(&mut rule, "IsPresent")?)?;
    if required.own != Some(true) {
        return Err("unsupported state trigger presence filter".into());
    }
    let mut effect = fields(
        vars.get(take(&mut rule, "Execute")?)
            .ok_or("missing state trigger effect")?,
    )?;
    done(&rule)?;
    expect(&mut effect, "DB", "Sacrifice")?;
    if effect.contains_key("SacValid") {
        expect(&mut effect, "SacValid", "Self")?;
    }
    done(&effect)?;
    Ok(required)
}

fn token_effect<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::TokenEffect<'a>, String> {
    use crate::game::{TokenCount, TokenEffect};
    let script = take(f, "TokenScript")?;
    let count = match f.remove("TokenAmount").unwrap_or("1") {
        raw if raw.parse::<u16>().is_ok() => TokenCount::Fixed(raw.parse().unwrap()),
        raw => match vars.get(raw).copied() {
            Some("Count$xPaid") => TokenCount::PaidX,
            Some("Count$YourLifeTotal") => TokenCount::ControllerLife,
            Some("Count$YourCountersExperience") => TokenCount::ControllerExperience,
            Some(var) => TokenCount::Controlled(
                var.strip_prefix("Count$Valid ")
                    .and_then(|s| s.strip_suffix(".YouCtrl"))
                    .filter(|s| !s.is_empty() && s.chars().all(char::is_alphabetic))
                    .ok_or("unsupported token count")?,
            ),
            _ => return Err("unsupported token count".into()),
        },
    };
    let opponent = match f.remove("TokenOwner").unwrap_or("You") {
        "You" => false,
        "Opponent" => true,
        _ => return Err("unsupported token owner".into()),
    };
    let tapped = match f.remove("TokenTapped") {
        None | Some("False") => false,
        Some("True") => true,
        _ => return Err("unsupported token tapped condition".into()),
    };
    Ok(TokenEffect {
        script,
        count,
        opponent,
        tapped,
    })
}
pub(crate) fn discard_batch_tokens<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::TokenEffect<'a>, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "DiscardedAll")?;
    expect(&mut trigger, "ValidPlayer", "You")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing discard trigger effect")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "Token")?;
    let amount = take(&mut action, "TokenAmount")?;
    if vars.get(amount) != Some(&"TriggerCount$Amount") {
        return Err("expected one token per discarded card".into());
    }
    let effect = token_effect(&mut action, vars)?;
    done(&action)?;
    Ok(effect)
}

pub(crate) fn phase_tokens<'a>(
    line: &'a str,
    action: &'a str,
    phase: &str,
    vars: &HashMap<&'a str, &'a str>,
) -> Result<crate::game::UpkeepTokens<'a>, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "Phase")?;
    expect(&mut trigger, "Phase", phase)?;
    expect(&mut trigger, "ValidPlayer", "You")?;
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    let optional = match trigger.remove("OptionalDecider") {
        None => false,
        Some("You") => true,
        _ => return Err("unsupported phase token decider".into()),
    };
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut f = fields(action)?;
    expect(&mut f, "DB", "Token")?;
    let effect = token_effect(&mut f, vars)?;
    done(&f)?;
    Ok(crate::game::UpkeepTokens { effect, optional })
}

pub(crate) fn outlast_token<'a>(
    line: &'a str,
    vars: &HashMap<&'a str, &'a str>,
) -> Result<crate::game::TokenEffect<'a>, String> {
    let mut trigger = fields(line)?;
    for (k, v) in [
        ("Mode", "AbilityCast"),
        ("ValidCard", "Card.Self"),
        ("ValidActivatingPlayer", "You"),
        ("ValidSA", "Activated.Outlast"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut trigger, k, v)?;
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing outlast trigger")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "Token")?;
    let token = token_effect(&mut action, vars)?;
    done(&action)?;
    Ok(token)
}

pub(crate) fn typed_attack_tokens<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::AttackTokens<'a>, String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "Attacks")?;
    let subtype = take(&mut trigger, "ValidCard")?;
    if !crate::game::animation::creature_type(subtype) {
        return Err("unsupported attacking creature type".into());
    }
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    expect(&mut trigger, "OptionalDecider", "You")?;
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing attack token effect")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "Token")?;
    expect(&mut action, "TokenOwner", "TriggeredAttackerController")?;
    expect(&mut action, "TokenAttacking", "True")?;
    expect(&mut action, "AILogic", "OnlyOnAlliedAttack")?;
    let effect = token_effect(&mut action, vars)?;
    done(&action)?;
    if !matches!(effect.count, crate::game::TokenCount::Fixed(_)) || effect.script.contains(',') {
        return Err("unsupported attacking token group".into());
    }
    Ok(crate::game::AttackTokens { subtype, effect })
}

pub(crate) fn declared_attack_tokens<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::DeclarationTokens<'a>, String> {
    use crate::game::{DeclarationTokens, TokenCount};
    let mut trigger = fields(line)?;
    let mode = take(&mut trigger, "Mode")?;
    let name = take(&mut trigger, "Execute")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let mut action = fields(vars.get(name).ok_or("missing attack-declaration action")?)?;
    let each_opponent = match mode {
        "AttackersDeclared" => {
            expect(&mut trigger, "AttackingPlayer", "You")?;
            expect(&mut action, "DB", "RepeatEach")?;
            expect(&mut action, "RepeatPlayers", "Opponent")?;
            expect(&mut action, "ChangeZoneTable", "True")?;
            let token = take(&mut action, "RepeatSubAbility")?;
            done(&action)?;
            action = fields(vars.get(token).ok_or("missing repeated attack token")?)?;
            expect(&mut action, "TokenOwner", "You")?;
            expect(
                &mut action,
                "TokenAttacking",
                "RememberedPlayer & Valid Planeswalker.ControlledBy Remembered",
            )?;
            true
        }
        "AttackersDeclaredOneTarget" => {
            expect(&mut trigger, "AttackedTarget", "Opponent")?;
            expect(&mut action, "TokenOwner", "TriggeredAttackingPlayer")?;
            expect(&mut action, "TokenAttacking", "TriggeredAttackedTarget")?;
            false
        }
        _ => return Err("unsupported attack-declaration token trigger".into()),
    };
    done(&trigger)?;
    expect(&mut action, "DB", "Token")?;
    let token = token_effect(&mut action, vars)?;
    done(&action)?;
    if !matches!(token.count, TokenCount::Fixed(_)) || token.opponent || token.script.contains(',')
    {
        return Err("unsupported attacking token group".into());
    }
    Ok(if each_opponent {
        DeclarationTokens::ForEachOpponent(token)
    } else {
        DeclarationTokens::AtAttackedOpponent(token)
    })
}

pub(crate) fn attack_tokens<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<(crate::game::TokenEffect<'a>, bool)>, String> {
    let mut trigger = fields(line)?;
    let Some(action) = trigger.get("Execute").and_then(|name| vars.get(name)) else {
        return Ok(None);
    };
    if crate::ability::field(action, "DB") != Some("Token") {
        return Ok(None);
    }
    expect(&mut trigger, "Mode", "Attacks")?;
    expect(&mut trigger, "ValidCard", "Card.Self")?;
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "Token")?;
    let attacking = match action.remove("TokenAttacking") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported attacking token condition".into()),
    };
    let effect = token_effect(&mut action, vars)?;
    if attacking
        && (!matches!(effect.count, crate::game::TokenCount::Fixed(_))
            || effect.opponent
            || effect.script.contains(','))
    {
        return Err("unsupported attacking token group".into());
    }
    done(&action)?;
    if effect.count == crate::game::TokenCount::PaidX {
        return Err("unsupported paid X for attack token trigger".into());
    }
    Ok(Some((effect, attacking)))
}

pub(crate) fn combat_tokens<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::CombatTokens<'a>, String> {
    let mut trigger = fields(line)?;
    for (key, value) in [
        ("Mode", "DamageDone"),
        ("ValidTarget", "Player"),
        ("CombatDamage", "True"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    if trigger
        .remove("TriggerZones")
        .is_some_and(|zone| zone != "Battlefield")
    {
        return Err("unsupported combat token trigger zone".into());
    }
    let sources = take(&mut trigger, "ValidSource")?;
    if !sources.split(',').all(|s| {
        s == "Card.Self"
            || s.strip_suffix(".YouCtrl")
                .is_some_and(|k| k == "Creature" || crate::game::animation::creature_type(k))
    }) {
        return Err("unsupported combat token damage source".into());
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing combat token ability")?,
    )?;
    done(&trigger)?;
    expect(&mut action, "DB", "Token")?;
    let counts_damage =
        action.get("TokenAmount").and_then(|v| vars.get(v)) == Some(&"TriggerCount$DamageAmount");
    if counts_damage {
        action.remove("TokenAmount");
    }
    let mut effect = token_effect(&mut action, vars)?;
    if counts_damage {
        effect.count = crate::game::TokenCount::CombatDamage;
    } else if effect.count == crate::game::TokenCount::PaidX {
        return Err("unsupported paid X for combat token trigger".into());
    }
    let cast_victims_top_card = if let Some(sub) = action.remove("SubAbility") {
        draw_triggers::exile_victims_top_card(sub, vars)?;
        true
    } else {
        false
    };
    done(&action)?;
    Ok(crate::game::CombatTokens {
        sources,
        effect,
        cast_victims_top_card,
    })
}
pub fn tokens<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::TokenAbility<'a>, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "Token")?;
    let mut mana = Vec::new();
    let mut tap = false;
    let mut sacrifice = false;
    let mut parts = take(&mut f, "Cost")?.split_whitespace();
    while let Some(part) = parts.next() {
        match part {
            "T" if !tap => tap = true,
            "Sac<1/CARDNAME>" | "Sac<1/NICKNAME>" | "Sac<1/Card.Self>" if !sacrifice => {
                sacrifice = true;
            }
            "Sac<1/CARDNAME/this" if !sacrifice => {
                if !matches!(
                    parts.next(),
                    Some(
                        "artifact>"
                            | "creature>"
                            | "enchantment>"
                            | "land>"
                            | "permanent>"
                            | "token>"
                    )
                ) {
                    return Err("unsupported token ability self-sacrifice cost".into());
                }
                sacrifice = true;
            }
            _ => mana.push(part),
        }
    }
    let cost = if mana.is_empty() {
        crate::mana::ManaCost::ZERO
    } else {
        mana.join(" ").parse()?
    };
    let effect = token_effect(&mut f, vars)?;
    let paid_x = effect.count == crate::game::TokenCount::PaidX;
    if paid_x != (cost.x_symbols > 0) {
        return Err("unsupported token ability X".into());
    }
    let ai_never = match f.remove("AILogic") {
        Some("Never") => true,
        None => false,
        _ => return Err("unsupported token ability AI logic".into()),
    };
    let attach_named_equipment = if f.get("RememberTokens") == Some(&"True") {
        Some(equipment::attach_created(&mut f, vars)?)
    } else {
        None
    };
    let sorcery_speed = if f.contains_key("SorcerySpeed") {
        expect(&mut f, "SorcerySpeed", "True")?;
        true
    } else {
        false
    };
    let mill = if let Some(key) = f.remove("SubAbility") {
        let mut sub = fields(vars.get(key).ok_or("missing token subability")?)?;
        expect(&mut sub, "DB", "Mill")?;
        expect(&mut sub, "Defined", "You")?;
        let n = take(&mut sub, "NumCards")?
            .parse()
            .map_err(|_| "invalid mill after token creation")?;
        done(&sub)?;
        n
    } else {
        0
    };
    if paid_x && (attach_named_equipment.is_some() || mill > 0) {
        return Err("unsupported token ability subeffect with X".into());
    }
    done(&f)?;
    Ok(crate::game::TokenAbility {
        sorcery_speed,
        mill,
        cost,
        tap,
        sacrifice,
        effect,
        attach_named_equipment,
        ai_never,
    })
}
pub(crate) fn life_on_death(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<Option<crate::game::LifeAmount>, String> {
    use crate::game::LifeAmount;
    let mut trigger = fields(script)?;
    if trigger.get("Destination") != Some(&"Graveyard") {
        return Ok(None);
    }
    let Some(action) = trigger.get("Execute").and_then(|key| vars.get(key)) else {
        return Ok(None);
    };
    if crate::ability::field(action, "DB") != Some("GainLife") {
        return Ok(None);
    }
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, k, v)?;
    }
    take(&mut trigger, "Execute")?;
    if trigger.contains_key("TriggerZones") {
        expect(&mut trigger, "TriggerZones", "Battlefield")?;
    }
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "GainLife")?;
    if action.contains_key("Defined") {
        expect(&mut action, "Defined", "TriggeredCardController")?;
    }
    let amount = take(&mut action, "LifeAmount")?;
    let amount = match vars.get(amount).copied() {
        Some("TriggeredCard$CardPower") => LifeAmount::Power,
        Some("TriggeredCard$CardToughness") => LifeAmount::Toughness,
        _ => LifeAmount::Literal(
            amount
                .parse()
                .map_err(|_| "unsupported death life amount")?,
        ),
    };
    done(&action)?;
    Ok(Some(amount))
}
pub(crate) fn paid_draw_on_death(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<Option<(crate::mana::ManaCost, u16)>, String> {
    let mut trigger = fields(script)?;
    let Some(action) = trigger.get("Execute").and_then(|key| vars.get(key)) else {
        return Ok(None);
    };
    if crate::ability::field(action, "AB") != Some("Draw") {
        return Ok(None);
    }
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
        ("OptionalDecider", "TriggeredCardController"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "AB", "Draw")?;
    let mana = take(&mut action, "Cost")?.parse()?;
    let cards = take(&mut action, "NumCards")?
        .parse()
        .map_err(|_| "nonliteral death draw amount")?;
    done(&action)?;
    Ok(Some((mana, cards)))
}

pub fn never_cast_permanent(script: &str, cost: crate::mana::ManaCost) -> Result<(), String> {
    let mut f = fields(script)?;
    expect(&mut f, "SP", "PermanentNoncreature")?;
    expect(&mut f, "AILogic", "Never")?;
    if take(&mut f, "Cost")?.parse::<crate::mana::ManaCost>()? != cost {
        return Err("unsupported permanent cast cost".into());
    }
    done(&f)
}
pub fn graveyard_death<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<crate::game::GraveyardDeathAction<'a>>, String> {
    if !script
        .split('|')
        .any(|part| part.trim() == "TriggerZones$ Graveyard")
    {
        return Ok(None);
    }
    let mut f = fields(script)?;
    if f.get("Origin") != Some(&"Battlefield") || f.get("Destination") != Some(&"Graveyard") {
        return Ok(None);
    }
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Graveyard"),
        ("TriggerZones", "Graveyard"),
        ("IsPresent", "Card.StrictlySelf"),
        ("PresentZone", "Graveyard"),
    ] {
        expect(&mut f, k, v)?;
    }
    let subject = take(&mut f, "ValidCard")?;
    let mut action = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing graveyard death action")?,
    )?;
    done(&f)?;
    let effect = match (subject, take(&mut action, "DB")?) {
        ("Creature.!token+YouOwn", "Token") => {
            crate::game::GraveyardDeathAction::Tokens(token_effect(&mut action, vars)?)
        }
        ("Creature.OppOwn", "ChangeZone") => {
            expect(&mut action, "Origin", "Graveyard")?;
            expect(&mut action, "Destination", "Exile")?;
            crate::game::GraveyardDeathAction::ExileSelf
        }
        _ => return Err("unsupported graveyard death action".into()),
    };
    done(&action)?;
    Ok(Some(effect))
}
fn mill_through_land(f: &mut HashMap<&str, &str>) -> Result<(), String> {
    for (k, v) in [
        ("ValidTgts", "Player"),
        ("Amount", "1"),
        ("Valid", "Land"),
        ("RevealedDestination", "Graveyard"),
    ] {
        expect(f, k, v)?;
    }
    f.remove("ValidDescription");
    if let Some(curse) = f.remove("IsCurse")
        && curse != "True"
    {
        return Err("unsupported dig-until target preference".into());
    }
    Ok(())
}
pub(crate) fn self_count_bonus(
    script: &str,
    vars: &HashMap<&str, &str>,
    expected: &str,
) -> Result<(), String> {
    let mut f = fields(script)?;
    expect(&mut f, "Mode", "Continuous")?;
    if f.contains_key("AffectedDefined") {
        expect(&mut f, "AffectedDefined", "Self")?;
    } else {
        expect(&mut f, "Affected", "Card.Self")?;
    }
    let count = take(&mut f, "AddPower")?;
    expect(&mut f, "AddToughness", count)?;
    if vars.get(count) != Some(&expected) {
        return Err("unsupported variable self bonus".into());
    }
    f.remove("Description");
    done(&f)
}
pub(crate) fn sacrifice_creature_for_land(script: &str) -> Result<(), String> {
    let mut f = fields(script)?;
    for (field, value) in [
        ("AB", "ChangeZone"),
        ("Cost", "T Sac<1/Creature.Other/another creature>"),
        ("Origin", "Library"),
        ("Destination", "Battlefield"),
        ("Tapped", "True"),
        ("ChangeType", "Land"),
        ("ChangeNum", "1"),
    ] {
        expect(&mut f, field, value)?;
    }
    done(&f)
}
fn matching_library_tutor<'a>(
    fields: &mut HashMap<&str, &'a str>,
) -> Result<crate::game::LibraryTutor<'a>, String> {
    expect(fields, "Origin", "Library")?;
    expect(fields, "Destination", "Hand")?;
    expect(fields, "ChangeNum", "1")?;
    fields.remove("ChangeTypeDesc");
    let types = take(fields, "ChangeType")?;
    if !crate::game::validity::library_filter_supported(types) || types == "Card" {
        return Err("unsupported search to hand filter".into());
    }
    Ok(crate::game::LibraryTutor::MatchingToHand(types))
}

fn top_library_tutor<'a>(
    f: &mut HashMap<&str, &'a str>,
) -> Result<crate::game::LibraryTutor<'a>, String> {
    expect(f, "Origin", "Library")?;
    expect(f, "Destination", "Library")?;
    if f.remove("LibraryPosition")
        .is_some_and(|position| position != "0")
    {
        return Err("unsupported library position".into());
    }
    let types = take(f, "ChangeType")?;
    if !crate::game::validity::library_filter_supported(types) {
        return Err("unsupported top of library tutor filter".into());
    }
    let consider_ramp = f.get("AILogic") == Some(&"ConsiderRamp");
    if consider_ramp {
        f.remove("AILogic");
    }
    let raw_count = f.remove("ChangeNum").unwrap_or("1");
    let count = raw_count
        .parse::<u16>()
        .map_err(|_| format!("expected literal amount, found {raw_count}"))?;
    if count > 1 {
        expect(f, "Reorder", "True")?;
    }
    let mandatory = match f.remove("Mandatory") {
        None => false,
        Some("True") if types == "Card" => true,
        _ => return Err("unsupported mandatory tutor".into()),
    };
    Ok(crate::game::LibraryTutor::ToTop {
        types,
        count,
        mandatory,
        consider_ramp,
    })
}

pub(crate) fn sacrifice_tutor(line: &str) -> Result<crate::game::SacrificeTutor<'_>, String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "ChangeZone")?;
    let raw = take(&mut f, "Cost")?;
    let mana = raw
        .strip_suffix("Sac<1/CARDNAME>")
        .ok_or("expected self sacrifice")?
        .trim_end();
    let cost: crate::mana::ManaCost = if mana.is_empty() {
        crate::mana::ManaCost::ZERO
    } else {
        mana.parse()?
    };
    if cost.x_symbols != 0 {
        return Err("unsupported variable sacrifice cost".into());
    }
    let rule = top_library_tutor(&mut f)?;
    done(&f)?;
    Ok(crate::game::SacrificeTutor { cost, rule })
}

fn land_search_filter(raw: &str) -> Option<crate::game::LandSearchFilter> {
    use crate::game::{BasicLandType, LandSearchFilter};
    if matches!(raw, "Land" | "Land.Basic") {
        return Some(LandSearchFilter::One {
            basic_only: raw == "Land.Basic",
            types: 0,
        });
    }
    if let Some(each) = raw.strip_prefix("EACH ") {
        let (a, b) = each.split_once(" & ")?;
        return Some(LandSearchFilter::Each([
            BasicLandType::parse(a)?,
            BasicLandType::parse(b)?,
        ]));
    }
    let basic_only = raw.split(',').next()?.ends_with(".Basic");
    let mut types = 0;
    for part in raw.split(',') {
        let part = if basic_only {
            part.strip_suffix(".Basic")?
        } else {
            part
        };
        types |= BasicLandType::parse(part)?.mask();
    }
    Some(LandSearchFilter::One { basic_only, types })
}

pub(crate) fn is_basic_land_search(script: &str) -> bool {
    crate::ability::field(script, "AB") == Some("ChangeZone")
        && crate::ability::field(script, "Origin") == Some("Library")
        && matches!(
            crate::ability::field(script, "Destination"),
            Some("Hand" | "Battlefield")
        )
        && crate::ability::field(script, "Cost").is_some_and(|cost| {
            cost.ends_with(" Sac<1/CARDNAME>") && cost.split_whitespace().any(|part| part == "T")
        })
        && crate::ability::field(script, "ChangeType")
            .and_then(land_search_filter)
            .is_some()
}

pub fn basic_land_search(script: &str) -> Result<crate::game::BasicLandSearch, String> {
    use crate::game::LandSearchFilter;
    let mut f = fields(script)?;
    for (k, v) in [("AB", "ChangeZone"), ("Origin", "Library")] {
        expect(&mut f, k, v)?;
    }
    let raw = take(&mut f, "ChangeType")?;
    let filter = land_search_filter(raw).ok_or("unsupported land filter")?;
    let filter = match (f.remove("ChangeNum"), f.remove("ShareLandType")) {
        (None | Some("1"), None) => filter,
        (Some("2"), Some("True")) if raw == "Land.Basic" => LandSearchFilter::SharedBasicType,
        _ => return Err("unsupported land search selection".into()),
    };
    let (to_hand, tapped) = match take(&mut f, "Destination")? {
        "Hand" if matches!(filter, LandSearchFilter::One { types: 0, .. }) => (true, false),
        "Battlefield" => (
            false,
            match f.remove("Tapped") {
                None => false,
                Some("True") => true,
                _ => return Err("invalid tapped search result".into()),
            },
        ),
        _ => return Err("unsupported basic land destination".into()),
    };
    f.remove("ChangeTypeDesc");
    let cost = take(&mut f, "Cost")?;
    let (price, life) = if cost == "T Sac<1/CARDNAME>" {
        (0, 0)
    } else if let Some(life) = cost
        .strip_prefix("T PayLife<")
        .and_then(|s| s.strip_suffix("> Sac<1/CARDNAME>"))
    {
        (
            0,
            life.parse().map_err(|_| "invalid land search life cost")?,
        )
    } else {
        (
            cost.strip_suffix(" T Sac<1/CARDNAME>")
                .ok_or("unsupported basic land search cost")?
                .parse()
                .map_err(|_| "unsupported basic land search cost")?,
            0,
        )
    };
    done(&f)?;
    Ok(crate::game::BasicLandSearch {
        generic: price,
        filter,
        tapped,
        life,
        to_hand,
    })
}
pub fn sacrifice_to_mill(script: &str) -> Result<crate::mana::ManaCost, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "DigUntil")?;
    let raw = take(&mut f, "Cost")?
        .strip_suffix(" Sac<1/Creature>")
        .ok_or("unsupported dig-until cost")?;
    let cost: crate::mana::ManaCost = raw.parse()?;
    if cost.x_symbols != 0 {
        return Err("variable dig-until cost".into());
    }
    mill_through_land(&mut f)?;
    done(&f)?;
    Ok(cost)
}
pub(crate) fn departure_experience(line: &str, vars: &HashMap<&str, &str>) -> Result<u16, String> {
    let mut t = fields(line)?;
    for (k, v) in [
        ("Mode", "ChangesZoneAll"),
        ("ValidCards", "Creature.YouCtrl"),
        ("Origin", "Battlefield"),
        ("Destination", "Ante,Command,Exile,Hand,Library"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut t, k, v)?;
    }
    let mut a = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing departure effect")?,
    )?;
    done(&t)?;
    for (k, v) in [
        ("DB", "PutCounter"),
        ("Defined", "You"),
        ("CounterType", "Experience"),
    ] {
        expect(&mut a, k, v)?;
    }
    let amount = take(&mut a, "CounterNum")?
        .parse()
        .map_err(|_| "invalid experience amount")?;
    done(&a)?;
    Ok(amount)
}

pub(crate) fn imprint_cleanup(trigger: &str, action: &str) -> Result<bool, String> {
    let mut t = fields(trigger)?;
    let mut a = fields(action)?;
    let conditions = match (a.get("DB"), t.get("Origin")) {
        (Some(&"Cleanup"), Some(&"Battlefield")) => {
            expect(&mut a, "ClearImprinted", "True")?;
            [("ValidCard", "Card.Self"), ("Destination", "Any")]
        }
        (Some(&"Pump"), Some(&"Exile")) => {
            expect(&mut a, "ForgetImprinted", "TriggeredCard")?;
            let valid = match t.get("ValidCard") {
                Some(&"Card.IsImprinted") => {
                    expect(&mut a, "Defined", "TriggeredCard")?;
                    "Card.IsImprinted"
                }
                Some(
                    &("Card.IsImprinted+ExiledWithSource" | "Card.IsImprinted+ExiledWithSourceLKI"),
                ) => t["ValidCard"],
                _ => return Err("unsupported imprint cleanup card".into()),
            };
            [("ValidCard", valid), ("Destination", "Any")]
        }
        _ => return Ok(false),
    };
    for (k, v) in conditions {
        expect(&mut t, k, v)?;
    }
    expect(&mut t, "Static", "True")?;
    for k in ["Mode", "Origin", "Execute"] {
        take(&mut t, k)?;
    }
    take(&mut a, "DB")?;
    done(&a)?;
    done(&t)?;
    Ok(true)
}

/// The default CheckSVar comparison is GE1. A positive true result and zero
/// false result turn the Adamant expression into a threshold on the original cast.
fn adamant_condition(value: &str) -> Option<crate::mana::ManaSpentCondition> {
    use crate::game::validity::Comparison;
    use crate::mana::{Color, ManaSpentCondition, SpentManaKind};
    let mut parts = value.strip_prefix("CastSA>Count$")?.split('.');
    let amount: u32 = match parts.next()? {
        "Adamant" => 3,
        name => name.strip_prefix("Adamant_")?.parse().ok()?,
    };
    let color = match parts.next()? {
        "White" => Color::White,
        "Blue" => Color::Blue,
        "Black" => Color::Black,
        "Red" => Color::Red,
        "Green" => Color::Green,
        _ => return None,
    };
    let positive: i32 = parts.next()?.parse().ok()?;
    (amount > 0 && positive > 0 && parts.next() == Some("0") && parts.next().is_none()).then_some(
        ManaSpentCondition {
            kind: SpentManaKind::Color(color),
            comparison: Comparison::Ge,
            amount: i64::from(amount),
        },
    )
}

fn treasure_spent_condition(comparator: &str) -> Result<crate::mana::ManaSpentCondition, String> {
    let (comparison, amount) = crate::game::validity::Comparison::parse(comparator)
        .ok_or("invalid mana spent comparison")?;
    Ok(crate::mana::ManaSpentCondition {
        kind: crate::mana::SpentManaKind::Treasure,
        comparison,
        amount,
    })
}

pub(crate) fn phase_meld<'a>(
    script: &str,
    vars: &HashMap<&str, &'a str>,
    primary: &'a str,
    partner: &'a str,
    back: &str,
) -> Result<(crate::game::Phase, crate::game::meld::Pair<'a>), String> {
    let mut trigger = fields(script)?;
    let phase = match take(&mut trigger, "Phase")? {
        "BeginCombat" => crate::game::Phase::Combat,
        "Upkeep" => crate::game::Phase::Upkeep,
        "End of Turn" => crate::game::Phase::End,
        _ => return Err("unsupported meld phase".into()),
    };
    let mut effect = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing meld effect")?,
    )?;
    let partner_type = effect.remove("SecondaryType").unwrap_or("Creature");
    if !matches!(partner_type, "Creature" | "Land" | "Artifact") {
        return Err("unsupported meld partner type".into());
    }
    let named = format!(
        "{partner_type}.YouCtrl+YouOwn+named{}",
        partner.replace(',', ";")
    );
    for (key, value) in [
        ("Mode", "Phase"),
        ("TriggerZones", "Battlefield"),
        ("ValidPlayer", "You"),
        ("IsPresent", "Card.Self+YouCtrl+YouOwn"),
        ("IsPresent2", named.as_str()),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let minimum_graveyard_lands = if let Some(var) = trigger.remove("CheckSVar") {
        if vars.get(var) != Some(&"Count$ValidGraveyard Land.YouOwn") {
            return Err("unsupported meld graveyard condition".into());
        }
        take(&mut trigger, "SVarCompare")?
            .strip_prefix("GE")
            .and_then(|n| n.parse().ok())
            .ok_or("unsupported meld threshold")?
    } else {
        0
    };
    done(&trigger)?;
    for (key, value) in [
        ("DB", "Meld"),
        ("Primary", primary),
        ("Secondary", partner),
        ("Name", back),
    ] {
        expect(&mut effect, key, value)?;
    }
    done(&effect)?;
    Ok((
        phase,
        crate::game::meld::Pair {
            primary,
            partner,
            partner_type,
            minimum_graveyard_lands,
        },
    ))
}

fn entry_pump_values(
    action: &mut HashMap<&str, &str>,
    pump: &mut crate::game::batch_entry::TargetPump,
) -> Result<(), String> {
    for (key, value) in [("NumAtt", &mut pump.power), ("NumDef", &mut pump.toughness)] {
        if let Some(n) = action.remove(key) {
            *value = n.parse().map_err(|_| "nonliteral entry pump amount")?;
        }
    }
    if let Some(grants) = action.remove("KW") {
        pump.keywords = temporary_pump_keywords(grants)?;
    }
    Ok(())
}

fn temporary_pump_keywords(grants: &str) -> Result<crate::game::Keywords, String> {
    let mut keywords = crate::game::Keywords::default();
    for grant in grants.split(" & ") {
        let flag = match grant {
            "Deathtouch" => &mut keywords.deathtouch,
            "First Strike" | "First strike" => &mut keywords.first_strike,
            "Double Strike" | "Double strike" => &mut keywords.double_strike,
            "Flying" => &mut keywords.flying,
            "Haste" => &mut keywords.haste,
            "Hexproof" => &mut keywords.hexproof,
            "Indestructible" => &mut keywords.indestructible,
            "Menace" => &mut keywords.menace,
            "Lifelink" => &mut keywords.lifelink,
            "Reach" => &mut keywords.reach,
            "Shroud" => &mut keywords.shroud,
            "Skulk" => &mut keywords.skulk,
            "Trample" => &mut keywords.trample,
            "Vigilance" => &mut keywords.vigilance,
            "Wither" => &mut keywords.wither,
            "Shadow" => &mut keywords.shadow,
            "Fear" => &mut keywords.fear,
            "Intimidate" => &mut keywords.intimidate,
            "Horsemanship" => &mut keywords.horsemanship,
            "HIDDEN CARDNAME can't block." => &mut keywords.cant_block,
            "HIDDEN CARDNAME can't be blocked." => &mut keywords.unblockable,
            _ => return Err("unsupported keyword for temporary pump".into()),
        };
        *flag = true;
    }
    Ok(keywords)
}

fn reveal_and_goad<'a>(
    action: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<(), String> {
    if vars.get(take(action, "Amount")?) != Some(&"PlayerCountOpponents$Amount") {
        return Err("unsupported creature reveal count".into());
    }
    for (key, value) in [
        ("Valid", "Creature.YouOwn"),
        ("RevealedDestination", "Library"),
        ("RevealedLibraryPosition", "-1"),
        ("FoundDestination", "Battlefield"),
        ("ImprintFound", "True"),
        ("Shuffle", "True"),
    ] {
        expect(action, key, value)?;
    }
    action.remove("ValidDescription");
    let lookup = |name| fields(vars.get(name).ok_or("missing reveal and goad subability")?);
    let mut goad = lookup(take(action, "SubAbility")?)?;
    for (key, value) in [
        ("DB", "Goad"),
        ("Defined", "Imprinted"),
        ("Duration", "Permanent"),
    ] {
        expect(&mut goad, key, value)?;
    }
    let mut repeat = lookup(take(&mut goad, "SubAbility")?)?;
    done(&goad)?;
    expect(&mut repeat, "DB", "RepeatEach")?;
    expect(&mut repeat, "RepeatCards", "Card.IsImprinted")?;
    let mut choose = lookup(take(&mut repeat, "RepeatSubAbility")?)?;
    let mut cleanup = lookup(take(&mut repeat, "SubAbility")?)?;
    done(&repeat)?;
    for (key, value) in [
        ("DB", "ChoosePlayer"),
        ("Defined", "You"),
        ("Choices", "Opponent.!IsRemembered"),
        ("RememberChosen", "True"),
    ] {
        expect(&mut choose, key, value)?;
    }
    let mut give = lookup(take(&mut choose, "SubAbility")?)?;
    done(&choose)?;
    for (key, value) in [
        ("DB", "GainControl"),
        ("Defined", "Remembered"),
        ("NewController", "ChosenPlayer"),
    ] {
        expect(&mut give, key, value)?;
    }
    done(&give)?;
    for (key, value) in [
        ("DB", "Cleanup"),
        ("ClearRemembered", "True"),
        ("ClearImprinted", "True"),
    ] {
        expect(&mut cleanup, key, value)?;
    }
    done(&cleanup)
}

pub fn entry_trigger<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::EntryTrigger<'a>, String> {
    use crate::game::{EntryAction, EntryPermanentEffect, EntrySubject, EntryTrigger};
    let mut trigger = fields(script)?;
    let group = match take(&mut trigger, "Mode")? {
        "ChangesZone" => false,
        "ChangesZoneAll" => true,
        _ => return Err("unsupported Mode".into()),
    };
    expect(&mut trigger, "Destination", "Battlefield")?;
    let valid = take(&mut trigger, if group { "ValidCards" } else { "ValidCard" })?;
    let subject = match valid {
        valid if group && crate::game::validity::battlefield_filter_supported(valid) => {
            EntrySubject::Matching(valid)
        }
        _ if group => return Err("unsupported group entry subject".into()),
        "Card.Self" => EntrySubject::This,
        "Card.Self+kicked" => EntrySubject::ThisKicked,
        "Card.Self+kicked 1" => EntrySubject::ThisKickedWith(crate::game::KickerKind::First),
        "Card.Self+kicked 2" => EntrySubject::ThisKickedWith(crate::game::KickerKind::Second),
        "Card.Self+wasCastByYou" => EntrySubject::ThisCastByController,
        "Land" => EntrySubject::Land,
        "Land.YouCtrl" => EntrySubject::ControlledLand,
        s if let Some(kind) = s
            .strip_suffix(".YouCtrl")
            .and_then(crate::game::BasicLandType::parse) =>
        {
            EntrySubject::ControlledLandType(kind)
        }
        "Permanent.YouCtrl+Other" => EntrySubject::OtherControlledPermanent,
        "Creature.YouCtrl" => EntrySubject::ControlledCreature,
        "Card.Equipment+YouCtrl" | "Equipment.YouCtrl" => EntrySubject::ControlledEquipment,
        "Card.Self,Card.Equipment+Other+YouCtrl" => {
            EntrySubject::ThisOrOtherControlled("Equipment")
        }
        "Creature.Other" => EntrySubject::OtherCreature,
        "Creature.Other+!token+!wasCast+YouCtrl" => {
            EntrySubject::OtherControlledUncastNontokenCreature
        }
        s if let Some(ty) = s
            .strip_prefix("Card.Self,")
            .and_then(|v| v.strip_suffix(".Other+YouCtrl"))
            && crate::game::animation::creature_type(ty) =>
        {
            EntrySubject::ThisOrOtherControlled(ty)
        }
        s if s
            .strip_suffix(".Other+YouCtrl")
            .is_some_and(|ty| !ty.is_empty() && ty.bytes().all(|v| v.is_ascii_alphabetic())) =>
        {
            EntrySubject::OtherControlled(s.strip_suffix(".Other+YouCtrl").unwrap())
        }
        c if c.starts_with("Creature.powerGE") && c.ends_with("+Other+YouCtrl") => {
            let power = c
                .trim_start_matches("Creature.powerGE")
                .trim_end_matches("+Other+YouCtrl");
            EntrySubject::OtherControlledPowerAtLeast(
                power.parse().map_err(|_| "invalid entry power threshold")?,
            )
        }
        "Creature.OppCtrl" => EntrySubject::OpposingCreature,
        "Creature.YouCtrl+Other" => EntrySubject::OtherControlled("Creature"),
        "Creature.Other+Colorless+YouCtrl" => EntrySubject::OtherControlledColorlessCreature,
        "Creature.Other+YouCtrl+withFlying" => EntrySubject::OtherControlledFlyingCreature,
        valid if crate::game::validity::battlefield_filter_supported(valid) => {
            EntrySubject::Matching(valid)
        }
        _ => return Err("unsupported entry subject".into()),
    };
    let from_graveyard = match trigger.remove("Origin") {
        None | Some("Any") => false,
        Some("Graveyard") if !group => true,
        _ => return Err("unsupported entry origin".into()),
    };
    let entering_controller_land_count = if let Some(check) = trigger.remove("CheckOnTriggeredCard")
    {
        let (key, compare) = check.split_once(' ').unwrap_or((check, "GE1"));
        if group
            || vars.get(key)
                != Some(&"Count$ThisTurnEntered_Battlefield_Land.ControlledBy CardController")
        {
            return Err("unsupported condition on entering card".into());
        }
        Some(
            crate::game::validity::Comparison::parse(compare)
                .ok_or("invalid land entry comparison")?,
        )
    } else {
        None
    };
    if trigger
        .remove("TriggerZones")
        .is_some_and(|v| v != "Battlefield")
    {
        return Err("unsupported entry zone".into());
    }
    let required_cast_mana = if subject == EntrySubject::This
        && let Some(check) = trigger.remove("CheckSVar")
    {
        let comparison = trigger.remove("SVarCompare").unwrap_or("GE1");
        if vars.get(check).copied().unwrap_or(check) == "Count$CastTotalManaSpent Treasure" {
            Some(treasure_spent_condition(comparison)?)
        } else if comparison == "GE1" {
            Some(adamant_condition(check).ok_or("unsupported entry cast-mana condition")?)
        } else {
            return Err("unsupported entry cast-mana comparison".into());
        }
    } else {
        None
    };
    let mut land_threshold = None;
    let excludes_own_entry = match trigger.remove("NotThisAbility") {
        None => false,
        Some("True") if subject == EntrySubject::OtherControlledPermanent => true,
        _ => return Err("unsupported entry cause".into()),
    };
    let needs_no_tapped_lands = match trigger.remove("IsPresent") {
        Some(s) if s == valid && matches!(subject, EntrySubject::ControlledLandType(_)) => {
            let EntrySubject::ControlledLandType(kind) = subject else {
                unreachable!()
            };
            expect(&mut trigger, "NoResolvingCheck", "True")?;
            let minimum = take(&mut trigger, "PresentCompare")?
                .strip_prefix("GE")
                .and_then(|s| s.parse::<u16>().ok())
                .ok_or("invalid land type count")?;
            land_threshold = Some(crate::game::entry_damage::LandThreshold {
                kind,
                other_lands: minimum
                    .checked_sub(1)
                    .ok_or("expected a positive land type count")?,
            });
            false
        }
        Some("Land.tapped+YouCtrl") => {
            expect(&mut trigger, "PresentCompare", "EQ0")?;
            true
        }
        Some(_) => return Err("unsupported entry condition".into()),
        None => false,
    };
    let ability = take(&mut trigger, "Execute")?;
    let activation_limit = trigger
        .remove("ActivationLimit")
        .map(|count| {
            count
                .parse()
                .map(|per_turn| crate::game::EntryActivationLimit { ability, per_turn })
                .map_err(|_| "unsupported entry activation limit")
        })
        .transpose()?;
    let action_script = *vars.get(ability).ok_or("missing entry effect")?;
    let mut action = fields(action_script)?;
    let transform_land_count = if subject == EntrySubject::ControlledLand
        && action.get("DB") == Some(&"SetState")
        && let Some(check) = trigger.remove("CheckSVar")
    {
        if vars.get(check).copied().unwrap_or(check) != "Count$Valid Land.YouCtrl" {
            return Err("unsupported transformation land count".into());
        }
        let comparison = trigger.remove("SVarCompare").unwrap_or("GE1");
        Some(
            crate::game::phase_trigger::CountCheck::parse(comparison)
                .ok_or("invalid transformation land count")?,
        )
    } else {
        None
    };
    let artifact_search = subject == EntrySubject::This
        && action.get("DB") == Some(&"ChangeZone")
        && action.get("Origin") == Some(&"Library")
        && action.get("Destination") == Some(&"Graveyard")
        && action.get("ChangeType") == Some(&"Artifact");
    let basic_search = subject == EntrySubject::This
        && action.get("DB") == Some(&"ChangeZone")
        && action.get("Origin") == Some(&"Library")
        && action.get("Destination") == Some(&"Hand")
        && action.get("ChangeType") == Some(&"Land.Basic");
    let imprint = subject == EntrySubject::This
        && action.get("DB") == Some(&"ChangeZone")
        && action.get("Imprint") == Some(&"True");
    let top_search = subject == EntrySubject::This
        && action.get("DB") == Some(&"ChangeZone")
        && action.get("Origin") == Some(&"Library")
        && action.get("Destination") == Some(&"Library");
    let optional_top = top_search && trigger.contains_key("OptionalDecider");
    if optional_top {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    if artifact_search || basic_search || imprint {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    let optional_life = matches!(action.get("DB"), Some(&"GainLife" | &"LoseLife"))
        && trigger.contains_key("OptionalDecider");
    if optional_life {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    let move_graveyard_cards = action.get("DB") == Some(&"ChangeZone")
        && action.get("Origin") == Some(&"Graveyard")
        && action.contains_key("ValidTgts");
    let blink = subject == EntrySubject::This
        && action.get("DB") == Some(&"ChangeZone")
        && action.get("Origin") == Some(&"Battlefield")
        && action.get("Destination") == Some(&"Exile")
        && action.contains_key("RememberTargets")
        && action.contains_key("SubAbility");
    if blink {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    let optional_return = move_graveyard_cards && trigger.contains_key("OptionalDecider");
    if optional_return {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    let optional_counter =
        if action.get("DB") == Some(&"Counter") && trigger.contains_key("OptionalDecider") {
            expect(&mut trigger, "OptionalDecider", "You")?;
            true
        } else {
            false
        };
    let optional_attachment =
        action.get("DB") == Some(&"Attach") && trigger.contains_key("OptionalDecider");
    let transfer = action.get("DB") == Some(&"Attach") && !action.contains_key("ValidTgts");
    if optional_attachment {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    let optional_draw =
        action.get("DB") == Some(&"Draw") && trigger.contains_key("OptionalDecider");
    if optional_draw {
        expect(&mut trigger, "OptionalDecider", "You")?;
    }
    let mut optional = match trigger.remove("OptionalDecider") {
        None => false,
        Some("You") => true,
        _ => return Err("unsupported entry trigger decision maker".into()),
    };
    done(&trigger)?;
    let paid_search = subject == EntrySubject::This && action.get("AB") == Some(&"ChangeZone");
    let paid_entrant_counters = action.get("AB") == Some(&"PutCounter")
        && action.get("Defined") == Some(&"TriggeredCardLKICopy");
    let paid_entrant_copy = action.get("AB") == Some(&"CopyPermanent")
        && action.get("Defined") == Some(&"TriggeredCardLKICopy");
    let db = take(
        &mut action,
        if paid_search || paid_entrant_counters || paid_entrant_copy {
            "AB"
        } else {
            "DB"
        },
    )?;
    let forest_minimum = land_threshold
        .filter(|_| valid == "Forest.YouCtrl")
        .map(|rule| rule.other_lands);
    if land_threshold.is_some()
        && !(db == "DealDamage" && action.contains_key("ValidTgts")
            || db == "Pump" && forest_minimum.is_some())
        || excludes_own_entry && db != "ChangeZone"
    {
        return Err("unsupported conditional entry effect".into());
    }
    let action_kind = match db {
        "SetState" if let Some(count) = transform_land_count => {
            expect(&mut action, "Mode", "Transform")?;
            if action.contains_key("Defined") {
                expect(&mut action, "Defined", "Self")?;
            }
            EntryAction::TransformOnLandCount(count)
        }
        "Explore" => explore::entry(&mut action, subject, vars)?,
        "SetLife" => {
            expect(&mut action, "ValidTgts", "Player")?;
            expect(&mut action, "TargetMin", "0")?;
            expect(&mut action, "TargetMax", "1")?;
            if vars.get(take(&mut action, "LifeAmount")?)
                != Some(&"TargetedPlayer$StartingLife/HalfDown")
            {
                return Err("unsupported entry life total".into());
            }
            action.remove("TgtPrompt");
            EntryAction::HalfStartingLife
        }
        "Attach" if transfer => EntryAction::AttachmentTransfer(equipment::entry_transfer(
            &mut action,
            optional_attachment,
        )?),
        "Attach" => EntryAction::Attach(equipment::attach_trigger(
            &mut action,
            vars,
            optional_attachment,
        )?),
        "Sacrifice" if subject == EntrySubject::This => {
            EntryAction::LandEntrySacrifice(land_entry_sacrifice::compile(&mut action, vars)?)
        }
        "CopyPermanent" if paid_entrant_copy => {
            expect(&mut action, "Defined", "TriggeredCardLKICopy")?;
            expect(&mut action, "RememberTokens", "True")?;
            let cost: crate::mana::ManaCost = take(&mut action, "Cost")?.parse()?;
            if cost.x_symbols != 0 {
                return Err("unsupported variable entry copy cost".into());
            }
            let mut animate = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing entry copy animation")?,
            )?;
            expect(&mut animate, "DB", "AnimateAll")?;
            expect(&mut animate, "ValidCards", "Card.IsRemembered+nonCreature")?;
            expect(&mut animate, "Duration", "Permanent")?;
            let mut cleanup = fields(
                vars.get(take(&mut animate, "SubAbility")?)
                    .ok_or("missing entry copy cleanup")?,
            )?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&cleanup)?;
            let mut animation = animation::form(&mut animate)?;
            done(&animate)?;
            animation.permanent = true;
            EntryAction::CopyEnteringPermanent(crate::game::copy_tokens::PaidEntryCopy {
                cost,
                animation: animation.into(),
            })
        }
        "CopyPermanent" if subject == EntrySubject::OtherControlledUncastNontokenCreature => {
            expect(&mut action, "Defined", "TriggeredCardLKICopy")?;
            let subtype = take(&mut action, "SetCreatureTypes")?;
            if !crate::game::animation::creature_type(subtype) {
                return Err("unsupported creature type for entry copy".into());
            }
            let colors = match take(&mut action, "SetColor")? {
                "White" => 1,
                "Blue" => 2,
                "Black" => 4,
                "Red" => 8,
                "Green" => 16,
                _ => return Err("unsupported color for entry copy".into()),
            };
            EntryAction::CopyCreature(crate::game::copy_tokens::Characteristics {
                subtype,
                colors,
                power: take(&mut action, "SetPower")?
                    .parse()
                    .map_err(|_| "invalid entry copy power")?,
                toughness: take(&mut action, "SetToughness")?
                    .parse()
                    .map_err(|_| "invalid entry copy toughness")?,
                nonlegendary: false,
                replace_creature_types: true,
                replace_colors: true,
            })
        }
        "PutCounter"
            if matches!(
                action.get("ValidTgts"),
                Some(&"Creature" | &"Creature.YouCtrl")
            ) =>
        {
            let own = take(&mut action, "ValidTgts")? == "Creature.YouCtrl";
            EntryAction::TargetCounters(counters::creature_counter_amount(&mut action)?, own)
        }
        "PutCounter" if paid_entrant_counters => {
            expect(&mut action, "Defined", "TriggeredCardLKICopy")?;
            expect(&mut action, "CounterType", "P1P1")?;
            let cost: crate::mana::ManaCost = take(&mut action, "Cost")?.parse()?;
            let expression = vars
                .get(take(&mut action, "CounterNum")?)
                .ok_or("missing conditional counter count")?;
            let (test, counts) = expression
                .strip_prefix("Count$Compare ")
                .and_then(|v| v.split_once(" GE1."))
                .ok_or("unsupported conditional counter count")?;
            let (matching, otherwise) = counts
                .split_once('.')
                .ok_or("missing conditional counter counts")?;
            let kind = vars
                .get(test)
                .and_then(|v| v.strip_prefix("TriggeredCard$Valid Card."))
                .filter(|kind| crate::game::animation::creature_type(kind))
                .ok_or("unsupported conditional counter filter")?;
            if cost.x_symbols != 0 {
                return Err("unsupported variable entry counter cost".into());
            }
            EntryAction::PayForCountersOnEntering {
                cost,
                kind,
                matching: matching
                    .parse()
                    .map_err(|_| "nonliteral matching counter count")?,
                otherwise: otherwise.parse().map_err(|_| "nonliteral counter count")?,
            }
        }
        "PutCounter" if action.contains_key("Bolster") => EntryAction::Bolster(
            take(&mut action, "Bolster")?
                .parse()
                .map_err(|_| "invalid bolster amount")?,
        ),
        "Animate" if action.get("Defined") == Some(&"Self") => {
            EntryAction::AnimateSource(animation::characteristics(&mut action)?)
        }
        "ChangeZoneAll" if action.get("ChangeType") == Some(&"Land.YouCtrl") => {
            for (key, value) in [
                ("ChangeType", "Land.YouCtrl"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("Tapped", "True"),
            ] {
                expect(&mut action, key, value)?;
            }
            EntryAction::ReturnGraveyardLandsTapped
        }
        "ChoosePlayer" if subject == EntrySubject::This => {
            expect(&mut action, "Defined", "You")?;
            expect(&mut action, "Choices", "Player.Opponent")?;
            expect(&mut action, "AILogic", "Curse")?;
            action.remove("ChoiceTitle");
            let mut effect = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing control-change effect")?,
            )?;
            expect(&mut effect, "DB", "GainControl")?;
            expect(&mut effect, "Defined", "Self")?;
            expect(&mut effect, "NewController", "Player.Chosen")?;
            done(&effect)?;
            EntryAction::GiveToOpponent
        }
        "Charm" if subject == EntrySubject::This => {
            let modes = modal::compile_entry(action_script, vars)?;
            action.clear();
            EntryAction::Modes(std::sync::Arc::new(modes))
        }
        "PumpAll"
            if matches!(
                action.get("ValidCards"),
                Some(&"Creature.YouCtrl" | &"Creature.YouCtrl+StrictlyOther")
            ) =>
        {
            let exclude_source =
                take(&mut action, "ValidCards")? == "Creature.YouCtrl+StrictlyOther";
            let mut pump = crate::game::batch_entry::TargetPump::default();
            entry_pump_values(&mut action, &mut pump)?;
            EntryAction::PumpControlledCreatures {
                pump,
                exclude_source,
            }
        }
        "ChangeZone" if top_search => {
            let may_skip_search = action.remove("ShuffleNonMandatory").is_some();
            action.remove("ChangeTypeDesc");
            EntryAction::TutorToTop {
                rule: top_library_tutor(&mut action)?,
                optional: optional_top || may_skip_search,
            }
        }
        "ChangeZoneAll" if action.get("RandomOrder") == Some(&"True") => {
            for (key, value) in [
                ("Origin", "Graveyard"),
                ("Destination", "Library"),
                ("ChangeType", "Card"),
                ("LibraryPosition", "-1"),
                ("RandomOrder", "True"),
                ("ValidTgts", "Player"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
            ] {
                expect(&mut action, key, value)?;
            }
            action.remove("TgtPrompt");
            EntryAction::BottomTargetGraveyard
        }
        "ChangeZone" if paid_search => {
            for (key, value) in [
                ("Cost", "Discard<1/Card>"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ChangeType", "Creature"),
                ("ChangeNum", "1"),
            ] {
                expect(&mut action, key, value)?;
            }
            EntryAction::DiscardToSearch(crate::game::hand_search::Filter::Type("Creature"))
        }
        "Airbend" if subject == EntrySubject::This => {
            use crate::game::airbend::Targets;
            let targets = match take(&mut action, "ValidTgts")? {
                "Creature.Other" => Targets::AnotherCreature,
                "Creature.Other,Card.inZoneStack" => {
                    expect(&mut action, "TgtZone", "Battlefield,Stack")?;
                    expect(&mut action, "TargetMin", "0")?;
                    Targets::CreatureOrSpell
                }
                "Permanent.nonLand+Other+YouCtrl" => {
                    expect(&mut action, "TargetMin", "0")?;
                    if vars.get(take(&mut action, "TargetMax")?)
                        != Some(&"Count$Valid Permanent.nonLand+Other+YouCtrl")
                    {
                        return Err("unsupported airbend target count".into());
                    }
                    Targets::OwnNonlands
                }
                _ => return Err("unsupported airbend targets".into()),
            };
            action.remove("TgtPrompt");
            EntryAction::Airbend(targets)
        }
        "ChangeZone" if imprint => {
            for (key, value) in [
                ("Imprint", "True"),
                ("Origin", "Hand"),
                ("Destination", "Exile"),
                ("ChangeNum", "1"),
            ] {
                expect(&mut action, key, value)?;
            }
            let filter = match take(&mut action, "ChangeType")? {
                "Card.nonLand" => crate::game::imprint::Filter::Nonland,
                "Card.nonArtifact+nonLand" => crate::game::imprint::Filter::NonartifactNonland,
                s if let Some(max) = s.strip_prefix("Instant.cmcLE") => {
                    crate::game::imprint::Filter::InstantUpTo(
                        max.parse().map_err(|_| "invalid imprint mana value")?,
                    )
                }
                _ => return Err("unsupported imprint hand filter".into()),
            };
            EntryAction::ImprintFromHand(filter)
        }
        "Effect" if action.contains_key("ReplacementEffects") => {
            let mut rule = fields(
                vars.get(take(&mut action, "ReplacementEffects")?)
                    .ok_or("missing entry damage prevention")?,
            )?;
            for (key, value) in [
                ("Event", "DamageDone"),
                ("Prevent", "True"),
                ("ActiveZones", "Command"),
                ("ValidTarget", "You"),
            ] {
                expect(&mut rule, key, value)?;
            }
            rule.remove("Description");
            done(&rule)?;
            EntryAction::PreventDamageToController
        }
        "Reveal" if action.contains_key("RevealAllValid") => {
            EntryAction::PerpetualHandReplacement(perpetual_hand_replacement(&mut action, vars)?)
        }
        "Discard" if action.get("Mode") == Some(&"RevealYouChoose") => {
            EntryAction::RevealDiscard(reveal_discard(&mut action)?)
        }
        "RevealHand" if action.get("ValidTgts") == Some(&"Opponent") => {
            expect(&mut action, "ValidTgts", "Opponent")?;
            let mut exile = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing exile effect after revealing hand")?,
            )?;
            for (field, value) in [
                ("DB", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Exile"),
                ("DefinedPlayer", "Targeted"),
                ("Chooser", "You"),
            ] {
                expect(&mut exile, field, value)?;
            }
            if exile.remove("ChangeNum").is_some_and(|count| count != "1") {
                return Err("unsupported revealed exile count".into());
            }
            let filter = discard_filter(take(&mut exile, "ChangeType")?)?;
            done(&exile)?;
            EntryAction::TargetOpponent(crate::game::targeted_opponent::Effect::RevealExile(filter))
        }
        "Discard" if action.get("Mode") == Some(&"Hand") => {
            action.remove("Mode");
            expect(&mut action, "Defined", "You")?;
            let mut draw = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing draw after discarding hand")?,
            )?;
            expect(&mut draw, "DB", "Draw")?;
            expect(&mut draw, "Defined", "You")?;
            let count = take(&mut draw, "NumCards")?
                .parse()
                .map_err(|_| "invalid draw count after discarding hand")?;
            done(&draw)?;
            EntryAction::DiscardHandThenDraw(count)
        }
        "ChangeZone"
            if action.get("ValidTgts") == Some(&"Permanent")
                && action.get("Destination") == Some(&"Exile")
                && !blink =>
        {
            death::take_permanent_exile(&mut action)?;
            EntryAction::ExilePermanent
        }
        "ChangeZone"
            if matches!(
                action.get("ValidTgts").copied(),
                Some("Permanent.nonLand+Other" | "Permanent.Other+nonLand")
            ) && action.get("Destination") == Some(&"Hand") =>
        {
            action.remove("ValidTgts");
            action.remove("TgtPrompt");
            expect(&mut action, "Origin", "Battlefield")?;
            expect(&mut action, "Destination", "Hand")?;
            expect(&mut action, "TargetMin", "0")?;
            EntryAction::ReturnOtherNonlands(
                take(&mut action, "TargetMax")?
                    .parse()
                    .map_err(|_| "invalid return target count")?,
            )
        }
        "ChangeZone" if blink => {
            use crate::game::blink::Restriction;
            let restriction = match take(&mut action, "ValidTgts")? {
                "Permanent.Other+YouCtrl" => Restriction::OtherPermanent,
                "Creature.nonAngel+YouCtrl" => Restriction::NonAngelCreature,
                _ => return Err("unsupported blink target".into()),
            };
            for (key, value) in [
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberTargets", "True"),
                ("ForgetOtherTargets", "True"),
            ] {
                expect(&mut action, key, value)?;
            }
            let bounce_once = action.contains_key("AILogic");
            if bounce_once {
                expect(&mut action, "AILogic", "BounceOnce")?;
            }
            action.remove("TgtPrompt");
            let mut returning = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing blink return")?,
            )?;
            for (key, value) in [
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
            ] {
                expect(&mut returning, key, value)?;
            }
            done(&returning)?;
            EntryAction::Blink(crate::game::blink::Rule {
                restriction,
                bounce_once,
                optional: true,
                return_under_owner: false,
            })
        }
        "ChangeZone"
            if action.get("Origin") == Some(&"Battlefield")
                && matches!(action.get("Destination"), Some(&"Hand" | &"Exile"))
                && !action.contains_key("Duration")
                && action.contains_key("ValidTgts") =>
        {
            action.remove("Origin");
            let destination = if take(&mut action, "Destination")? == "Hand" {
                crate::game::Destination::Hand
            } else {
                crate::game::Destination::Exile
            };
            targeted_entry_permanent(&mut action, EntryPermanentEffect::Move(destination))?
        }
        "ChangeZone"
            if action.get("Origin") == Some(&"Hand")
                && action.get("ValidTgts") == Some(&"Player") =>
        {
            for (key, value) in [
                ("Origin", "Hand"),
                ("ValidTgts", "Player"),
                ("Destination", "Library"),
                ("LibraryPosition", "-1"),
                ("ChangeType", "Card.nonLand"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("RememberChanged", "True"),
                ("Chooser", "You"),
                ("Optional", "True"),
            ] {
                expect(&mut action, key, value)?;
            }
            action.remove("IsCurse");
            let mut draw = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing conditional draw")?,
            )?;
            for (key, value) in [
                ("DB", "Draw"),
                ("Defined", "Targeted"),
                ("NumCards", "1"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ1"),
            ] {
                expect(&mut draw, key, value)?;
            }
            let mut cleanup = fields(
                vars.get(take(&mut draw, "SubAbility")?)
                    .ok_or("missing cleanup")?,
            )?;
            done(&draw)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&cleanup)?;
            EntryAction::ReplaceHandCard
        }
        "Pump" if action.get("Defined") == Some(&"Self") && land_threshold.is_none() => {
            expect(&mut action, "Defined", "Self")?;
            EntryAction::PumpSource(
                action
                    .remove("NumAtt")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "invalid pump power")?,
                action
                    .remove("NumDef")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "invalid pump toughness")?,
                action
                    .remove("KW")
                    .map(temporary_pump_keywords)
                    .transpose()?
                    .unwrap_or_default(),
            )
        }
        "Pump" if forest_minimum.is_some() => {
            let other_forests = forest_minimum.unwrap();
            expect(&mut action, "ValidTgts", "Creature.YouCtrl")?;
            action.remove("ValidTgtsDesc");
            expect(
                &mut action,
                "ConditionPresent",
                "Forest.YouCtrl+!TriggeredCard",
            )?;
            expect(
                &mut action,
                "ConditionCompare",
                &format!("GE{other_forests}"),
            )?;
            EntryAction::ForestPump(crate::game::batch_entry::ForestPump {
                other_forests,
                power: take(&mut action, "NumAtt")?
                    .parse()
                    .map_err(|_| "invalid pump power")?,
                toughness: take(&mut action, "NumDef")?
                    .parse()
                    .map_err(|_| "invalid pump toughness")?,
            })
        }
        "Pump" if action.contains_key("ValidTgts") => {
            use crate::game::batch_entry::TargetPump;
            let (beneficiary, other) = match take(&mut action, "ValidTgts")? {
                "Creature" => (None, false),
                "Creature.Other" => (None, true),
                "Creature.YouCtrl" => (Some(true), false),
                "Creature.OppCtrl" => (Some(false), false),
                "Creature.Other+YouCtrl" | "Creature.YouCtrl+Other" => (Some(true), true),
                _ => return Err("unsupported creature for entry pump".into()),
            };
            let mut pump = TargetPump {
                beneficiary,
                other,
                ..Default::default()
            };
            if action.contains_key("IsCurse") {
                expect(&mut action, "IsCurse", "True")?;
                pump.curse = true;
            }
            entry_pump_values(&mut action, &mut pump)?;
            action.remove("TgtPrompt");
            action.remove("ValidTgtsDesc");
            EntryAction::TargetPump(pump)
        }
        "ChangeZone" if excludes_own_entry => {
            for (k, v) in [
                ("Origin", "Hand"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Permanent.YouCtrl+cmcLEX"),
                ("ChangeNum", "1"),
            ] {
                expect(&mut action, k, v)?;
            }
            if vars.get("X") != Some(&"TriggeredCard$CardManaCost") {
                return Err("unsupported hand permanent limit".into());
            }
            EntryAction::HandPermanentUpToManaValue
        }
        "UntapAll" => {
            expect(&mut action, "ValidCards", "Creature.YouCtrl")?;
            EntryAction::UntapControlledCreatures
        }
        "Tap" if action.contains_key("ValidTgts") => {
            targeted_entry_permanent(&mut action, EntryPermanentEffect::Tap)?
        }
        "TapOrUntap" if action.contains_key("ValidTgts") => {
            targeted_entry_permanent(&mut action, EntryPermanentEffect::TapOrUntap)?
        }
        "Untap" if action.contains_key("ValidTgts") && !action.contains_key("UntapUpTo") => {
            targeted_entry_permanent(&mut action, EntryPermanentEffect::Untap)?
        }
        "Untap" if action.get("Defined") == Some(&"Self") => {
            action.remove("Defined");
            EntryAction::UntapSource
        }
        "Untap" if action.get("UntapUpTo") == Some(&"True") => {
            expect(&mut action, "UntapUpTo", "True")?;
            expect(&mut action, "UntapType", "Land")?;
            EntryAction::UntapLandsUpTo(
                take(&mut action, "Amount")?
                    .parse()
                    .map_err(|_| "variable number of lands to untap")?,
            )
        }
        "Phases" if subject == EntrySubject::This && action.contains_key("WontPhaseInNormal") => {
            phasing::until_source_leaves(&mut action, vars)?;
            EntryAction::PhaseUntilLeaves
        }
        "BecomeMonarch" if action.get("Defined").is_none_or(|s| *s == "You") => {
            action.remove("Defined");
            EntryAction::BecomeMonarch
        }
        "TakeInitiative" if action.get("Defined").is_none_or(|s| *s == "You") => {
            action.remove("Defined");
            EntryAction::TakeInitiative
        }
        "Dig" if subject == EntrySubject::This && action.get("Imprint") == Some(&"True") => {
            EntryAction::ImprintLibraries(knowledge_pool::entry(&mut action)?)
        }
        "Dig"
            if subject == EntrySubject::This && action.get("DestinationZone") == Some(&"Exile") =>
        {
            draw_triggers::exile_top_permission(&mut action, vars, true)?;
            EntryAction::PlayTopFromExile
        }
        "Dig" if action.get("Defined") == Some(&"TriggeredCardController") => {
            for (key, value) in [
                ("Defined", "TriggeredCardController"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
            ] {
                expect(&mut action, key, value)?;
            }
            let exile = take(&mut action, "DigNum")?
                .parse()
                .map_err(|_| "unsupported library exile count")?;
            let mut draw = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing draw after entry exile")?,
            )?;
            expect(&mut draw, "DB", "Draw")?;
            if draw.remove("Defined").is_some_and(|target| target != "You") {
                return Err("unsupported entry draw recipient".into());
            }
            let cards = draw
                .remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "unsupported entry draw count")?;
            done(&draw)?;
            EntryAction::ExileFromEnteringControllerThenDraw { exile, draw: cards }
        }
        "RepeatEach" if action.get("DamageMap") == Some(&"True") => {
            EntryAction::CountedPlayerDamage(damage::counted_player_damage(&mut action, vars)?)
        }
        op @ ("Scry" | "Surveil" | "Dig") if op != "Dig" || action.get("DigNum") != Some(&"X") => {
            EntryAction::SelectLibrary(library_selection(op, &mut action)?)
        }
        "PeekAndReveal"
            if subject == EntrySubject::This && action.contains_key("ImprintRevealed") =>
        {
            EntryAction::RevealByType(oath::reveal_types(std::mem::take(&mut action), vars)?)
        }
        "DealDamage"
            if land_threshold.is_none() && action.get("DamageSource") == Some(&"TriggeredCard") =>
        {
            expect(&mut action, "DamageSource", "TriggeredCard")?;
            expect(&mut action, "Defined", "Opponent")?;
            if vars.get(take(&mut action, "NumDmg")?) != Some(&"TriggeredCard$CardPower") {
                return Err("unsupported entering creature damage amount".into());
            }
            EntryAction::EnteringPowerDamage
        }
        "DealDamage" if action.contains_key("ValidTgts") && !needs_no_tapped_lands => {
            let damage = targeted_trigger_damage(&mut action, vars)?;
            if let Some(rule) = land_threshold {
                expect(
                    &mut action,
                    "ConditionPresent",
                    &format!("{valid}+!TriggeredCard"),
                )?;
                expect(
                    &mut action,
                    "ConditionCompare",
                    &format!("GE{}", rule.other_lands),
                )?;
                if action.contains_key("OptionalDecider") {
                    expect(&mut action, "OptionalDecider", "You")?;
                    optional = true;
                }
            }
            EntryAction::TargetedDamage(damage, land_threshold)
        }
        "DealDamage" if action.get("Defined") == Some(&"TriggeredCardController") => {
            action.remove("Defined");
            EntryAction::DamageEnteringController(
                take(&mut action, "NumDmg")?
                    .parse()
                    .map_err(|_| "unsupported entry damage")?,
            )
        }
        "DealDamage" if action.get("Defined") == Some(&"Player.Opponent") => {
            expect(&mut action, "Defined", "Player.Opponent")?;
            EntryAction::DamageOpponents(
                take(&mut action, "NumDmg")?
                    .parse()
                    .map_err(|_| "unsupported entry damage")?,
            )
        }
        "ChangeZone"
            if action.get("ChangeType") == Some(&"Land.ControlledBy TriggeredCardController") =>
        {
            for (key, value) in [
                ("Chooser", "TriggeredCardController"),
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
                ("Hidden", "True"),
                ("Mandatory", "True"),
                ("ChangeType", "Land.ControlledBy TriggeredCardController"),
                ("ChangeNum", "1"),
            ] {
                expect(&mut action, key, value)?;
            }
            EntryAction::ReturnEnteringControllerLand
        }
        "ChangeZone"
            if subject == EntrySubject::This
                && action.get("ChangeType") == Some(&"Land.YouCtrl") =>
        {
            for (key, value) in [
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
                ("Hidden", "True"),
                ("Mandatory", "True"),
                ("ChangeType", "Land.YouCtrl"),
                ("AILogic", "NeverBounceItself"),
            ] {
                expect(&mut action, key, value)?;
            }
            EntryAction::ReturnControlledLand
        }
        "ChangeZone"
            if subject == EntrySubject::This
                && action.get("Origin") == Some(&"Library")
                && action.get("Destination") == Some(&"Battlefield")
                && action.get("ChangeType") == Some(&"Land.Basic")
                && action.get("ChangeNum") == Some(&"2") =>
        {
            for (key, value) in [
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land.Basic"),
                ("ChangeNum", "2"),
                ("Tapped", "True"),
            ] {
                expect(&mut action, key, value)?;
            }
            action.remove("ChangeTypeDesc");
            EntryAction::SearchTwoBasicsTapped
        }
        "ChangeZone" if basic_search => {
            for (key, value) in [
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ChangeType", "Land.Basic"),
                ("ShuffleNonMandatory", "True"),
            ] {
                expect(&mut action, key, value)?;
            }
            action.remove("ChangeTypeDesc");
            if action.contains_key("ChangeNum") {
                expect(&mut action, "ChangeNum", "1")?;
            }
            EntryAction::SearchBasicToHand
        }
        "ChangeZone"
            if subject == EntrySubject::This
                && action
                    .get("ChangeType")
                    .is_some_and(|s| s.starts_with("Plains.Basic,Creature.cmcLE")) =>
        {
            expect(&mut action, "Origin", "Library")?;
            expect(&mut action, "Destination", "Hand")?;
            expect(&mut action, "ChangeNum", "1")?;
            let limit = take(&mut action, "ChangeType")?
                .strip_prefix("Plains.Basic,Creature.cmcLE")
                .and_then(|n| n.parse().ok())
                .ok_or("invalid creature mana value for library search")?;
            EntryAction::SearchToHand(
                crate::game::hand_search::Filter::BasicPlainsOrSmallCreature(limit),
            )
        }
        "ChangeZone" if artifact_search => {
            for (k, v) in [
                ("Origin", "Library"),
                ("Destination", "Graveyard"),
                ("ChangeType", "Artifact"),
                ("ChangeNum", "1"),
                ("ShuffleNonMandatory", "True"),
            ] {
                expect(&mut action, k, v)?;
            }
            EntryAction::SearchArtifactToGraveyard
        }
        "RemoveFromCombat" if !needs_no_tapped_lands => {
            expect(
                &mut action,
                "ValidTgts",
                "Creature.attacking,Creature.blocking",
            )?;
            action.remove("TgtPrompt");
            EntryAction::RemoveCombatant
        }
        "Destroy" => {
            let rule = board_ability::filter(take(&mut action, "ValidTgts")?)?;
            let regenerate = match action.remove("NoRegen") {
                None | Some("False") => true,
                Some("True") => false,
                _ => return Err("unsupported regeneration flag for entry destruction".into()),
            };
            action.remove("TgtPrompt");
            action.remove("ValidTgtsDesc");
            EntryAction::DestroyTarget(rule, regenerate)
        }
        "Counter" if subject == EntrySubject::This => {
            let kinds = action.remove("TargetType").unwrap_or("Spell");
            let targets = counter_targets(kinds, take(&mut action, "ValidTgts")?)?;
            action.remove("TgtPrompt");
            EntryAction::CounterStack {
                targets,
                optional: optional_counter,
            }
        }
        "ChangeZone"
            if subject == EntrySubject::This
                && action.get("Duration") == Some(&"UntilHostLeavesPlay") =>
        {
            for (key, value) in [
                ("Duration", "UntilHostLeavesPlay"),
                ("ValidTgts", "Permanent.nonLand+OppCtrl"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
            ] {
                expect(&mut action, key, value)?;
            }
            if action.contains_key("TargetMin") {
                expect(&mut action, "TargetMin", "1")?;
            }
            if action.contains_key("IsCurse") {
                expect(&mut action, "IsCurse", "True")?;
            }
            action.remove("TgtPrompt");
            EntryAction::ExileOpposingNonland
        }
        "ChangeZone" if move_graveyard_cards => EntryAction::MoveGraveyardCards(
            targeted_entry_graveyard(&mut action, vars, optional_return)?,
        ),
        "ChangeZoneAll"
            if subject == EntrySubject::This
                && action.get("ChangeType") == Some(&"Permanent.YouCtrl+StrictlyOther") =>
        {
            expect(&mut action, "ChangeType", "Permanent.YouCtrl+StrictlyOther")?;
            expect(&mut action, "Origin", "Battlefield")?;
            expect(&mut action, "Destination", "Exile")?;
            EntryAction::ExileOtherControlledPermanents
        }
        "ChangeZoneAll"
            if action.get("Origin") == Some(&"Graveyard")
                && action.get("Destination") == Some(&"Exile")
                && action.contains_key("ValidTgts") =>
        {
            let next = action.remove("SubAbility");
            EntryAction::ExilePlayerGraveyard(graveyard_play::player_graveyard_exile(
                &mut action,
                next,
                vars,
            )?)
        }
        "ChangeZoneAll"
            if subject == EntrySubject::This && action.get("Destination") == Some(&"Exile") =>
        {
            expect(&mut action, "ChangeType", "Card")?;
            expect(&mut action, "Origin", "Graveyard")?;
            expect(&mut action, "Destination", "Exile")?;
            EntryAction::ExileGraveyards
        }
        "ChooseCard" if subject == EntrySubject::This => {
            for (key, value) in [
                ("Defined", "You"),
                ("MinAmount", "0"),
                ("Choices", "Creature.YouCtrl"),
                ("ChoiceZone", "Battlefield"),
                ("Reveal", "True"),
            ] {
                expect(&mut action, key, value)?;
            }
            if vars.get(take(&mut action, "Amount")?) != Some(&"Count$Valid Creature.YouCtrl") {
                return Err("unsupported sacrifice selection".into());
            }
            action.remove("ChoiceTitle");
            let lookup = |key: &str| fields(vars.get(key).ok_or("missing sacrifice effect")?);
            let mut fail = lookup(take(&mut action, "SubAbility")?)?;
            expect(&mut fail, "DB", "Sacrifice")?;
            let power = take(&mut fail, "ConditionCheckSVar")?;
            if vars.get(power) != Some(&"ChosenCard$CardPower") {
                return Err("unsupported sacrifice power".into());
            }
            let minimum: u16 = take(&mut fail, "ConditionSVarCompare")?
                .strip_prefix("LT")
                .ok_or("expected power minimum")?
                .parse()
                .map_err(|_| "invalid power minimum")?;
            let mut pay = lookup(take(&mut fail, "SubAbility")?)?;
            done(&fail)?;
            expect(&mut pay, "DB", "SacrificeAll")?;
            expect(&mut pay, "Defined", "ChosenCard")?;
            expect(&mut pay, "ConditionCheckSVar", power)?;
            expect(&mut pay, "ConditionSVarCompare", &format!("GE{minimum}"))?;
            let mut cleanup = lookup(take(&mut pay, "SubAbility")?)?;
            done(&pay)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearChosenCard", "True")?;
            done(&cleanup)?;
            EntryAction::SacrificeUnlessPower(minimum)
        }
        "DigUntil"
            if subject == EntrySubject::This && action.get("ImprintFound") == Some(&"True") =>
        {
            reveal_and_goad(&mut action, vars)?;
            EntryAction::RevealCreaturesAndGiveToOpponents
        }
        "DigUntil" => {
            mill_through_land(&mut action)?;
            EntryAction::MillThroughLand
        }
        "Dig" => {
            for (key, value) in [
                ("DigNum", "X"),
                ("ChangeNum", "1"),
                ("DestinationZone", "Library"),
                ("LibraryPosition", "0"),
                ("RestRandomOrder", "True"),
                ("Optional", "True"),
            ] {
                expect(&mut action, key, value)?;
            }
            let mut win = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing devotion victory effect")?,
            )?;
            for (key, value) in [
                ("DB", "WinsGame"),
                ("Defined", "You"),
                ("ConditionCheckSVar", "Y"),
                ("ConditionSVarCompare", "LEX"),
            ] {
                expect(&mut win, key, value)?;
            }
            done(&win)?;
            if vars.get("X") != Some(&"Count$Devotion.Blue")
                || vars.get("Y") != Some(&"Count$ValidLibrary Card.YouOwn")
            {
                return Err("unsupported devotion victory condition".into());
            }
            EntryAction::DigForDevotionWin(crate::mana::Color::Blue)
        }
        "Token"
            if subject == EntrySubject::This
                && action.get("TokenAmount").and_then(|s| vars.get(s))
                    == Some(&"Count$TimesKicked") =>
        {
            action.remove("TokenAmount");
            EntryAction::TokensPerKick(token_effect(&mut action, vars)?)
        }
        "Mana"
            if action.get("Amount").and_then(|amount| vars.get(amount))
                == Some(&"Count$Valid Creature.YouCtrl+sharesCreatureTypeWith TriggeredCard") =>
        {
            expect(&mut action, "Produced", "C")?;
            expect(&mut action, "Defined", "You")?;
            action.remove("Amount");
            EntryAction::ManaForSharedCreatureTypes
        }
        "Mana" => EntryAction::Mana(std::sync::Arc::new(entry_mana_output(&mut action, 0)?)),
        "Amass" => EntryAction::Amass(amass(&mut action)?),
        "OpenAttraction" => EntryAction::OpenAttractions(attraction::open(&mut action)?),
        "RollDice" => {
            let follow_up = action.remove("SubAbility");
            EntryAction::RollDice(std::sync::Arc::new(dice::plan(
                &mut action,
                follow_up,
                vars,
                subject == EntrySubject::This,
            )?))
        }
        "Token"
            if subject == EntrySubject::This
                && action.get("TokenAmount").and_then(|key| vars.get(key))
                    == Some(&"Count$CastTotalManaSpent Treasure") =>
        {
            action.remove("TokenAmount");
            EntryAction::TokensForCastMana(token_effect(&mut action, vars)?)
        }
        "Token" => EntryAction::Tokens(token_effect(&mut action, vars)?),
        "Draw" => {
            let recipient = action.remove("Defined").unwrap_or("You");
            let cards = action
                .remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "unsupported entry draw count")?;
            if optional_draw {
                if recipient != "You" {
                    return Err("unsupported optional entry draw recipient".into());
                }
                EntryAction::OptionalDraw(cards)
            } else if recipient == "TriggeredCardController" && !group {
                EntryAction::DrawEnteringController(cards)
            } else if recipient == "Player" {
                let discard = action
                    .remove("SubAbility")
                    .map(|key| {
                        let mut discard = fields(
                            vars.get(key)
                                .ok_or("missing group discard after entry draw")?,
                        )?;
                        expect(&mut discard, "DB", "Discard")?;
                        let rule = group_discard(&mut discard)?;
                        done(&discard)?;
                        Ok::<_, String>(rule)
                    })
                    .transpose()?;
                EntryAction::DrawForEveryone { cards, discard }
            } else if recipient != "You" {
                return Err("unsupported entry draw recipient".into());
            } else if let Some(check) = action.remove("ConditionCheckSVar") {
                let valid = vars
                    .get(check)
                    .and_then(|s| s.strip_prefix("TriggeredCard$Valid "))
                    .filter(|s| crate::game::validity::battlefield_filter_supported(s))
                    .ok_or("unsupported condition on entry draw")?;
                let count = crate::game::validity::Comparison::parse(
                    action.remove("ConditionSVarCompare").unwrap_or("GE1"),
                )
                .ok_or("invalid entry draw comparison")?;
                EntryAction::DrawIfEntrantMatches(
                    cards,
                    crate::game::EntryDrawCondition { valid, count },
                )
            } else if let Some(next) = action.remove("SubAbility") {
                let mut loss = fields(vars.get(next).ok_or("missing effect after drawing")?)?;
                expect(&mut loss, "DB", "LoseLife")?;
                if loss.remove("Defined").is_some_and(|who| who != "You") {
                    return Err("unsupported life loss recipient".into());
                }
                let life = take(&mut loss, "LifeAmount")?
                    .parse()
                    .map_err(|_| "invalid life loss after drawing")?;
                done(&loss)?;
                EntryAction::DrawThenLoseLife { cards, life }
            } else {
                EntryAction::Draw(cards)
            }
        }
        "GainLife" | "LoseLife" if action.get("Defined") == Some(&"TriggeredCardController") => {
            action.remove("Defined");
            let amount: u16 = take(&mut action, "LifeAmount")?
                .parse()
                .map_err(|_| "invalid entry life amount")?;
            EntryAction::EnteringControllerChangesLife(if db == "LoseLife" {
                -i32::from(amount)
            } else {
                i32::from(amount)
            })
        }
        "GainLife" => {
            if action.remove("Defined").is_some_and(|v| v != "You") {
                return Err("unsupported life recipient".into());
            }
            let life = take(&mut action, "LifeAmount")?
                .parse()
                .map_err(|_| "unsupported life amount")?;
            if let Some(next) = action.remove("SubAbility") {
                let mut draw = fields(vars.get(next).ok_or("missing draw after life gain")?)?;
                if draw.get("DB") == Some(&"PutCounter") {
                    EntryAction::GainLifeAndEnergy {
                        life,
                        energy: counters::player_energy(draw)?,
                    }
                } else {
                    expect(&mut draw, "DB", "Draw")?;
                    if draw.remove("Defined").is_some_and(|who| who != "You") {
                        return Err("unsupported draw recipient".into());
                    }
                    let cards = draw
                        .remove("NumCards")
                        .unwrap_or("1")
                        .parse()
                        .map_err(|_| "unsupported draw count")?;
                    done(&draw)?;
                    EntryAction::GainLifeAndDraw { life, cards }
                }
            } else {
                EntryAction::GainLife(life)
            }
        }
        "LoseLife" if action.get("Defined") == Some(&"You") && !optional_life => {
            action.remove("Defined");
            let amount = take(&mut action, "LifeAmount")?
                .parse::<u16>()
                .map_err(|_| "invalid life loss")?;
            if let Some(script) = action.get("SubAbility").and_then(|key| vars.get(key))
                && crate::ability::field(script, "DB") == Some("Mana")
            {
                action.remove("SubAbility");
                let mut mana = fields(script)?;
                expect(&mut mana, "DB", "Mana")?;
                let rule = entry_mana_output(&mut mana, amount)?;
                done(&mana)?;
                EntryAction::Mana(std::sync::Arc::new(rule))
            } else {
                let unless_controls = zone_triggers::life_condition(&mut action)?;
                EntryAction::ControllerLife(crate::game::zone_triggers::LifeChange {
                    amount: -i32::from(amount),
                    unless_controls,
                })
            }
        }
        "LoseLife" => {
            expect(&mut action, "Defined", "Player.Opponent")?;
            let loss = take(&mut action, "LifeAmount")?;
            let mut gain = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing life gain after drain")?,
            )?;
            expect(&mut gain, "DB", "GainLife")?;
            expect(&mut gain, "Defined", "You")?;
            let amount = take(&mut gain, "LifeAmount")?;
            done(&gain)?;
            if amount == "AFLifeLost" && vars.get("AFLifeLost") == Some(&"Number$0") {
                use crate::mana::Color;
                let color = match vars
                    .get(loss)
                    .and_then(|v| v.strip_prefix("Count$Devotion."))
                {
                    Some("White") => Color::White,
                    Some("Blue") => Color::Blue,
                    Some("Black") => Color::Black,
                    Some("Red") => Color::Red,
                    Some("Green") => Color::Green,
                    _ => return Err("unsupported devotion drain amount".into()),
                };
                EntryAction::DrainForDevotion(color)
            } else {
                EntryAction::DrainOpponents {
                    loss: loss.parse().map_err(|_| "invalid drain amount")?,
                    gain: amount.parse().map_err(|_| "invalid drain gain")?,
                }
            }
        }
        "PutCounter"
            if subject == EntrySubject::This
                && action.get("Defined") == Some(&"Self")
                && action
                    .get("CounterNum")
                    .is_some_and(|key| vars.get(key) == Some(&"Count$xPaid")) =>
        {
            expect(&mut action, "Defined", "Self")?;
            expect(&mut action, "CounterType", "P1P1")?;
            let x = take(&mut action, "CounterNum")?;
            let mut follow = fields(
                vars.get(take(&mut action, "SubAbility")?)
                    .ok_or("missing mill after entry counters")?,
            )?;
            expect(&mut follow, "DB", "Mill")?;
            let amount = take(&mut follow, "NumCards")?;
            if vars
                .get(amount)
                .and_then(|value| value.strip_prefix("SVar$"))
                .and_then(|value| value.strip_suffix("/Twice"))
                != Some(x)
            {
                return Err("unsupported entry mill count expression".into());
            }
            done(&follow)?;
            EntryAction::CountersThenMillForX
        }
        "PutCounter" if action.get("Defined").is_none_or(|&target| target == "Self") => {
            action.remove("Defined");
            expect(&mut action, "CounterType", "P1P1")?;
            let amount = action
                .remove("CounterNum")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "unsupported source counter amount")?;
            let draw = if let Some(key) = action.remove("SubAbility") {
                let mut follow =
                    fields(vars.get(key).ok_or("missing effect after entry counters")?)?;
                expect(&mut follow, "DB", "Draw")?;
                if follow.remove("Defined").is_some_and(|v| v != "You") {
                    return Err("unsupported entry draw recipient".into());
                }
                let count = follow
                    .remove("NumCards")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "unsupported entry draw count")?;
                done(&follow)?;
                count
            } else {
                0
            };
            EntryAction::CountersOnSource { amount, draw }
        }
        "PutCounter" => {
            let n = take(&mut action, "CounterNum")?
                .parse()
                .map_err(|_| "unsupported counter amount")?;
            match (
                take(&mut action, "Defined")?,
                take(&mut action, "CounterType")?,
            ) {
                ("You", "ENERGY") => EntryAction::GainEnergy(n),
                ("You", "TICKET") => EntryAction::GainTickets(n),
                ("You", "EXPERIENCE") => EntryAction::GainExperience(n),
                ("TriggeredCardLKICopy", "P1P1") => EntryAction::CountersOnEntering(n),
                ("Enchanted", "P1P1") => EntryAction::CountersOnEnchanted(n),
                _ => return Err("unsupported entry counter recipient or type".into()),
            }
        }
        other => return Err(format!("unsupported entry effect {other}")),
    };
    done(&action)?;
    if optional
        && !matches!(
            action_kind,
            EntryAction::DestroyTarget(..)
                | EntryAction::TargetPermanent { .. }
                | EntryAction::ReturnOtherNonlands(_)
                | EntryAction::ExilePermanent
                | EntryAction::TargetCounters(..)
                | EntryAction::CountersOnSource { .. }
                | EntryAction::TargetPump(_)
                | EntryAction::ForestPump(_)
                | EntryAction::TargetedDamage(..)
                | EntryAction::UntapSource
                | EntryAction::Mana(_)
                | EntryAction::ManaForSharedCreatureTypes
        )
    {
        return Err("unsupported optional entry effect".into());
    }
    if group
        && !matches!(
            action_kind,
            EntryAction::Draw(_)
                | EntryAction::OptionalDraw(_)
                | EntryAction::DrawForEveryone { .. }
                | EntryAction::CountersOnSource { .. }
                | EntryAction::Tokens(_)
        )
    {
        return Err("unsupported group entry effect".into());
    }
    Ok(EntryTrigger {
        subject,
        required_cast_mana,
        needs_no_tapped_lands,
        action: action_kind,
        optional_life,
        optional,
        group,
        activation_limit,
        from_graveyard,
        entering_controller_land_count,
    })
}

pub(crate) fn self_cast_zone_trigger<'a>(
    line: &str,
    action: &'a str,
) -> Result<crate::game::SelfCastZoneTrigger<'a>, String> {
    use crate::game::{
        BasicLandSearch, CastKickerCondition, Destination, EntryAction, EntryPermanentEffect,
        KickerKind, LandSearchFilter, SelfCastZoneAction, SelfCastZoneTrigger,
    };
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "SpellCast")?;
    let kicker = match take(&mut trigger, "ValidCard")? {
        "Card.Self" => CastKickerCondition::None,
        "Card.Self+kicked" => CastKickerCondition::Any,
        "Card.Self+kicked 1" => CastKickerCondition::Specific(KickerKind::First),
        "Card.Self+kicked 2" => CastKickerCondition::Specific(KickerKind::Second),
        _ => return Err("unsupported cast zone-change trigger subject".into()),
    };
    take(&mut trigger, "Execute")?;
    if let Some(zone) = trigger.remove("TriggerZones")
        && zone != "Stack"
    {
        return Err("unsupported cast zone-change trigger zone".into());
    }
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "ChangeZone")?;
    let effect = match (
        take(&mut action, "Origin")?,
        take(&mut action, "Destination")?,
    ) {
        ("Library", "Battlefield") => {
            if action.remove("ChangeNum").is_some_and(|count| count != "1") {
                return Err("unsupported cast land search count".into());
            }
            let filter = land_search_filter(take(&mut action, "ChangeType")?)
                .filter(|rule| matches!(rule, LandSearchFilter::One { .. }))
                .ok_or("unsupported cast land search filter")?;
            let tapped = match action.remove("Tapped") {
                None => false,
                Some("True") => true,
                _ => return Err("unsupported cast land entry status".into()),
            };
            action.remove("ChangeTypeDesc");
            SelfCastZoneAction::FetchLand(BasicLandSearch {
                generic: 0,
                to_hand: false,
                filter,
                tapped,
                life: 0,
            })
        }
        ("Battlefield", destination @ ("Exile" | "Hand")) => {
            let destination = if destination == "Exile" {
                Destination::Exile
            } else {
                Destination::Hand
            };
            let EntryAction::TargetPermanent {
                valid,
                effect,
                minimum,
                maximum,
            } = targeted_entry_permanent(&mut action, EntryPermanentEffect::Move(destination))?
            else {
                unreachable!("compiled permanent target")
            };
            SelfCastZoneAction::TargetPermanent {
                valid,
                effect,
                minimum,
                maximum,
            }
        }
        _ => return Err("unsupported zone change on spell cast".into()),
    };
    done(&action)?;
    Ok(SelfCastZoneTrigger {
        kicker,
        action: effect,
    })
}

fn targeted_entry_permanent<'a>(
    action: &mut HashMap<&str, &'a str>,
    effect: crate::game::EntryPermanentEffect,
) -> Result<crate::game::EntryAction<'a>, String> {
    let valid = take(action, "ValidTgts")?;
    if !crate::game::validity::battlefield_filter_supported(valid) {
        return Err("unsupported targeted entry permanent filter".into());
    }
    let minimum = action
        .remove("TargetMin")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid minimum targets for entry effect")?;
    let maximum = action
        .remove("TargetMax")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid maximum targets for entry effect")?;
    if minimum > maximum || maximum == 0 {
        return Err("invalid permanent target range for entry effect".into());
    }
    action.remove("TgtPrompt");
    action.remove("ValidTgtsDesc");
    if action.contains_key("IsCurse") {
        expect(action, "IsCurse", "True")?;
    }
    Ok(crate::game::EntryAction::TargetPermanent {
        valid,
        effect,
        minimum,
        maximum,
    })
}

fn targeted_entry_graveyard<'a>(
    action: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
    optional: bool,
) -> Result<crate::game::entry_card_choice::GraveyardMove<'a>, String> {
    use crate::game::{
        Destination,
        entry_card_choice::{GraveyardDestination, GraveyardHolder, GraveyardMove},
        validity::graveyard_filter_supported,
    };
    expect(action, "Origin", "Graveyard")?;
    let destination = match take(action, "Destination")? {
        "Hand" => GraveyardDestination::Zone(Destination::Hand),
        "Exile" => GraveyardDestination::Zone(Destination::Exile),
        "Library" => {
            let position = action
                .remove("LibraryPosition")
                .unwrap_or("0")
                .parse()
                .map_err(|_| "invalid graveyard return library position")?;
            if position < -1 {
                return Err("unsupported graveyard return library position".into());
            }
            let destination = match action.remove("Shuffle") {
                None | Some("False") => Destination::Library(position),
                Some("True") => Destination::ShuffleIntoLibrary,
                _ => return Err("unsupported graveyard shuffle flag".into()),
            };
            GraveyardDestination::Zone(destination)
        }
        "Battlefield" => {
            let mut yes = |key| match action.remove(key) {
                None => Ok(false),
                Some("True") => Ok(true),
                _ => Err("unsupported graveyard entry flag"),
            };
            GraveyardDestination::Battlefield {
                gain_control: yes("GainControl")?,
                tapped: yes("Tapped")?,
            }
        }
        _ => return Err("unsupported entry graveyard destination".into()),
    };
    let valid = take(action, "ValidTgts")?;
    let preferred = action.remove("AITgts");
    if !graveyard_filter_supported(valid)
        || preferred.is_some_and(|filter| !graveyard_filter_supported(filter))
    {
        return Err("unsupported entry graveyard targets".into());
    }
    let minimum = action
        .remove("TargetMin")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid minimum targets for entry graveyard move")?;
    let per_opponent = match action.remove("TargetsForEachPlayer") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported graveyard target per-player flag".into()),
    };
    let count = action.remove("TargetMax").unwrap_or("1");
    let maximum = if per_opponent {
        if minimum != 0 || vars.get(count) != Some(&"PlayerCountOpponents$Amount") {
            return Err("unsupported per-opponent graveyard target count".into());
        }
        crate::game::Seat::MAX - 1
    } else {
        count
            .parse()
            .map_err(|_| "invalid maximum targets for entry graveyard move")?
    };
    if minimum > maximum || maximum == 0 {
        return Err("invalid graveyard target range for entry effect".into());
    }
    let holder = match action.remove("TargetsWithDefinedController") {
        None => GraveyardHolder::Any,
        Some("You") => GraveyardHolder::Controller,
        Some("TriggeredCardController") => GraveyardHolder::EnteringController,
        _ => return Err("unsupported graveyard target holder".into()),
    };
    let same_holder = match action.remove("TargetsWithSameController") {
        None => false,
        Some("True") if !per_opponent => true,
        _ => return Err("unsupported shared graveyard target holder".into()),
    };
    let linked_exile_tokens = if destination == GraveyardDestination::Zone(Destination::Exile)
        && let Some(key) = action.remove("SubAbility")
    {
        let mut token = fields(vars.get(key).ok_or("missing token after linked exile")?)?;
        expect(&mut token, "DB", "Token")?;
        let tokens = token_effect(&mut token, vars)?;
        done(&token)?;
        Some(tokens)
    } else {
        None
    };
    if action.contains_key("TgtZone") {
        expect(action, "TgtZone", "Graveyard")?;
    }
    if action.contains_key("ChangeNum") {
        expect(action, "ChangeNum", "1")?;
    }
    if action.contains_key("Mandatory") {
        expect(action, "Mandatory", "True")?;
    }
    for key in ["TgtPrompt", "ValidTgtsDesc", "SelectPrompt"] {
        action.remove(key);
    }
    Ok(GraveyardMove {
        valid,
        preferred,
        destination,
        minimum,
        maximum,
        optional,
        holder,
        same_holder,
        per_opponent,
        linked_exile_tokens,
    })
}

pub(crate) fn attack_graveyard_tokens<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Option<crate::game::entry_card_choice::GraveyardMove<'a>>, String> {
    let Some(action) = crate::ability::field(line, "Execute").and_then(|key| vars.get(key)) else {
        return Ok(None);
    };
    if crate::ability::field(action, "DB") != Some("ChangeZone")
        || crate::ability::field(action, "Origin") != Some("Graveyard")
        || crate::ability::field(action, "Destination") != Some("Exile")
        || crate::ability::field(action, "SubAbility")
            .and_then(|key| vars.get(key))
            .is_none_or(|next| crate::ability::field(next, "DB") != Some("Token"))
    {
        return Ok(None);
    }
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "Attacks")?;
    expect(&mut trigger, "ValidCard", "Card.Self")?;
    trigger.remove("Secondary");
    take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(action)?;
    expect(&mut action, "DB", "ChangeZone")?;
    let rule = targeted_entry_graveyard(&mut action, vars, false)?;
    done(&action)?;
    Ok(Some(rule))
}
pub(crate) fn loot_stun_entry(
    trigger: &str,
    vars: &HashMap<&str, &str>,
) -> Result<Option<crate::game::stun::Loot>, String> {
    let linked =
        |line: &str, key: &str| crate::ability::field(line, key).and_then(|k| vars.get(k).copied());
    let Some(draw) = linked(trigger, "Execute") else {
        return Ok(None);
    };
    if crate::ability::field(draw, "DB") != Some("Draw") {
        return Ok(None);
    }
    let Some(discard) = linked(draw, "SubAbility") else {
        return Ok(None);
    };
    let Some(reflexive) = linked(discard, "SubAbility") else {
        return Ok(None);
    };
    if crate::ability::field(discard, "DB") != Some("Discard")
        || crate::ability::field(reflexive, "ConditionPresent") != Some("Card.nonLand")
    {
        return Ok(None);
    }
    let mut f = fields(trigger)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut f, k, v)?;
    }
    take(&mut f, "Execute")?;
    done(&f)?;
    let mut f = fields(draw)?;
    expect(&mut f, "DB", "Draw")?;
    let draw = take(&mut f, "NumCards")?
        .parse()
        .map_err(|_| "invalid loot draw count")?;
    take(&mut f, "SubAbility")?;
    done(&f)?;
    let mut f = fields(discard)?;
    for (k, v) in [
        ("DB", "Discard"),
        ("Mode", "TgtChoose"),
        ("RememberDiscarded", "True"),
    ] {
        expect(&mut f, k, v)?;
    }
    let discard = take(&mut f, "NumCards")?
        .parse()
        .map_err(|_| "invalid loot discard count")?;
    take(&mut f, "SubAbility")?;
    done(&f)?;
    let mut f = fields(reflexive)?;
    for (k, v) in [
        ("DB", "ImmediateTrigger"),
        ("ConditionDefined", "Remembered"),
        ("RememberObjects", "RememberedCard"),
        ("ConditionPresent", "Card.nonLand"),
    ] {
        expect(&mut f, k, v)?;
    }
    let lookup = |k: &str| fields(vars.get(k).ok_or("missing stun trigger action")?);
    let mut tap = lookup(take(&mut f, "Execute")?)?;
    let mut clean = lookup(take(&mut f, "SubAbility")?)?;
    done(&f)?;
    expect(&mut clean, "DB", "Cleanup")?;
    expect(&mut clean, "ClearRemembered", "True")?;
    done(&clean)?;
    for (k, v) in [("DB", "Tap"), ("ValidTgts", "Creature"), ("TargetMin", "0")] {
        expect(&mut tap, k, v)?;
    }
    if vars.get(take(&mut tap, "TargetMax")?) != Some(&"TriggerRemembered$Valid Card.nonLand") {
        return Err("unsupported stun target count".into());
    }
    let mut counter = lookup(take(&mut tap, "SubAbility")?)?;
    done(&tap)?;
    for (k, v) in [
        ("DB", "PutCounter"),
        ("Defined", "Targeted"),
        ("CounterType", "STUN"),
    ] {
        expect(&mut counter, k, v)?;
    }
    let stun = take(&mut counter, "CounterNum")?
        .parse()
        .map_err(|_| "invalid stun amount")?;
    done(&counter)?;
    Ok(Some(crate::game::stun::Loot {
        draw,
        discard,
        stun,
    }))
}
pub(crate) fn exile_for_draw(
    script: &str,
) -> Result<crate::game::graveyard_ability::Ability, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "Draw")?;
    expect(&mut f, "ActivationZone", "Graveyard")?;
    let cost_text = take(&mut f, "Cost")?;
    let mana = cost_text
        .strip_suffix("ExileFromGrave<1/CARDNAME>")
        .ok_or("unsupported graveyard draw cost")?
        .trim();
    let cost: crate::mana::ManaCost = if mana.is_empty() {
        crate::mana::ManaCost::ZERO
    } else {
        mana.parse()?
    };
    if cost.x_symbols != 0 {
        return Err("variable graveyard draw cost".into());
    }
    let n = f
        .remove("NumCards")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "variable graveyard draw")?;
    done(&f)?;
    Ok(crate::game::graveyard_ability::Ability {
        cost,
        kind: crate::game::graveyard_ability::Kind::ExileToDraw(n),
    })
}

pub(crate) fn return_after_opponent_damage(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::graveyard_ability::Ability, String> {
    use crate::game::graveyard_ability::{Ability, Kind};
    let mut f = fields(script)?;
    for (field, value) in [
        ("AB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Hand"),
        ("ActivationZone", "Graveyard"),
    ] {
        expect(&mut f, field, value)?;
    }
    let check = take(&mut f, "CheckSVar")?;
    if vars.get(check) != Some(&"PlayerCountRegisteredOpponents$HasPropertywasDealtDamageThisTurn")
    {
        return Err("unsupported damaged-opponent condition for graveyard return".into());
    }
    let cost: crate::mana::ManaCost = take(&mut f, "Cost")?.parse()?;
    if cost.x_symbols != 0 {
        return Err("variable graveyard return cost".into());
    }
    done(&f)?;
    Ok(Ability {
        cost,
        kind: Kind::ReturnAfterOpponentDamage,
    })
}

pub(crate) fn permanent_copy<'a>(
    script: &'a str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::CopyEntryRule<'a>, String> {
    use crate::game::CopyEntryRule;
    let mut f = fields(script)?;
    expect(&mut f, "DB", "Clone")?;
    let choices = take(&mut f, "Choices")?;
    if choices == "Creature.Other"
        && let Some(key) = f.remove("SubAbility")
    {
        let mut action = fields(vars.get(key).ok_or("missing copy counter action")?)?;
        for (field, value) in [
            ("DB", "PutCounter"),
            ("Defined", "Self"),
            ("CounterType", "P1P1"),
            ("ETB", "True"),
        ] {
            expect(&mut action, field, value)?;
        }
        if vars.get(take(&mut action, "CounterNum")?) != Some(&"Count$xPaid") {
            return Err("unsupported copy counter count".into());
        }
        done(&action)?;
        done(&f)?;
        return Ok(CopyEntryRule::CreatureWithPaidXCounters);
    }
    if choices != "Creature.Other+YouCtrl,Planeswalker.Other+YouCtrl" {
        if !crate::game::validity::battlefield_filter_supported(choices) {
            return Err("unsupported copy choices".into());
        }
        if f.contains_key("ChoiceZone") {
            expect(&mut f, "ChoiceZone", "Battlefield")?;
        }
        f.remove("ChoiceTitle");
        let added_types = f.remove("AddTypes");
        if added_types.is_some_and(|types| {
            types.split(" & ").any(|ty| {
                !matches!(ty, "Artifact" | "Enchantment")
                    && !crate::game::animation::creature_type(ty)
            })
        }) {
            return Err("unsupported additive copy types".into());
        }
        done(&f)?;
        return Ok(if choices == "Creature.Other" && added_types.is_none() {
            CopyEntryRule::Creature
        } else {
            CopyEntryRule::Battlefield {
                choices,
                added_types,
            }
        });
    }
    expect(&mut f, "NonLegendary", "True")?;
    let linked = |key: &str| fields(vars.get(key).ok_or("missing copy entry effect")?);
    let mut sub = linked(take(&mut f, "SubAbility")?)?;
    done(&f)?;
    expect(&mut sub, "DB", "Effect")?;
    expect(&mut sub, "RememberObjects", "Self")?;
    let mut replacement = linked(take(&mut sub, "ReplacementEffects")?)?;
    done(&sub)?;
    for (k, v) in [
        ("Event", "Moved"),
        (
            "ValidCard",
            "Creature.IsRemembered,Planeswalker.IsRemembered",
        ),
        ("Destination", "Battlefield"),
        ("ReplacementResult", "Updated"),
    ] {
        expect(&mut replacement, k, v)?;
    }
    replacement.remove("Description");
    let mut next = linked(take(&mut replacement, "ReplaceWith")?)?;
    done(&replacement)?;
    for (kind, counter) in [
        ("ReplacedNewCard.Creature", "P1P1"),
        ("ReplacedNewCard.Planeswalker", "LOYALTY"),
    ] {
        for (k, v) in [
            ("DB", "PutCounter"),
            ("Defined", kind),
            ("CounterType", counter),
            ("CounterNum", "1"),
            ("ETB", "True"),
        ] {
            expect(&mut next, k, v)?;
        }
        let following = linked(take(&mut next, "SubAbility")?)?;
        done(&next)?;
        next = following;
    }
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Defined", "Self"),
        ("Origin", "Command"),
        ("Destination", "Exile"),
    ] {
        expect(&mut next, k, v)?;
    }
    done(&next)?;
    Ok(CopyEntryRule::NonlegendaryControlledCreatureOrWalker)
}

pub(crate) fn graveyard_copy<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::GraveyardCopy<'a>, String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("DB", "Clone"),
        ("Choices", "Creature.Other"),
        ("ChoiceZone", "Graveyard"),
        ("RememberCloneOrigin", "True"),
    ] {
        expect(&mut f, k, v)?;
    }
    let rule = crate::game::GraveyardCopy {
        name: take(&mut f, "NewName")?,
        types: take(&mut f, "AddTypes")?,
        power: take(&mut f, "SetPower")?
            .parse()
            .map_err(|_| "unsupported graveyard copy power")?,
        toughness: take(&mut f, "SetToughness")?
            .parse()
            .map_err(|_| "unsupported graveyard copy toughness")?,
    };
    let lookup = |k: &str| fields(vars.get(k).ok_or("missing graveyard copy effect")?);
    let mut reflexive = lookup(take(&mut f, "SubAbility")?)?;
    done(&f)?;
    for (k, v) in [
        ("DB", "ImmediateTrigger"),
        ("ConditionDefined", "Remembered"),
        ("ConditionPresent", "Card"),
        ("ConditionCompare", "GE1"),
        ("RememberObjects", "RememberedCard"),
    ] {
        expect(&mut reflexive, k, v)?;
    }
    let mut exile = lookup(take(&mut reflexive, "Execute")?)?;
    let mut cleanup = lookup(take(&mut reflexive, "SubAbility")?)?;
    done(&reflexive)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Defined", "DelayTriggerRememberedLKI"),
        ("Origin", "Graveyard"),
        ("Destination", "Exile"),
    ] {
        expect(&mut exile, k, v)?;
    }
    done(&exile)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(rule)
}
fn perpetual_hand_replacement<'a>(
    reveal: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::perpetual::Replacement, String> {
    let linked = |key: &str| fields(vars.get(key).ok_or("missing perpetual hand effect")?);
    expect(reveal, "ValidTgts", "Opponent")?;
    expect(
        reveal,
        "RevealAllValid",
        "Creature.TargetedPlayerOwn,Land.TargetedPlayerOwn",
    )?;
    expect(reveal, "RememberRevealed", "True")?;
    let mut choose = linked(take(reveal, "SubAbility")?)?;
    for (k, v) in [
        ("DB", "ChooseCard"),
        ("Mandatory", "True"),
        ("ChoiceZone", "Hand"),
        ("Choices", "Card.IsRemembered"),
    ] {
        expect(&mut choose, k, v)?;
    }
    let mut animate = linked(take(&mut choose, "SubAbility")?)?;
    done(&choose)?;
    for (k, v) in [
        ("DB", "Animate"),
        ("Duration", "Perpetual"),
        ("Defined", "ChosenCard"),
    ] {
        expect(&mut animate, k, v)?;
    }
    let replacement = vars
        .get(take(&mut animate, "Replacements")?)
        .ok_or("missing perpetual replacement")?;
    let mut cleanup = linked(take(&mut animate, "SubAbility")?)?;
    done(&animate)?;
    for (k, v) in [
        ("DB", "Cleanup"),
        ("ClearRemembered", "True"),
        ("ClearChosenCard", "True"),
    ] {
        expect(&mut cleanup, k, v)?;
    }
    done(&cleanup)?;
    crate::game::perpetual::Replacement::parse(replacement, vars)
}

pub fn tap_on_entry<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::TapOnEntry<'a>, String> {
    use crate::game::TapOnEntry;
    let mut replacement = fields(script)?;
    for (k, v) in [
        ("Event", "Moved"),
        ("Destination", "Battlefield"),
        ("ReplacementResult", "Updated"),
    ] {
        expect(&mut replacement, k, v)?;
    }
    replacement.remove("Description");
    let mut effect = fields(
        vars.get(take(&mut replacement, "ReplaceWith")?)
            .ok_or("missing land entry replacement")?,
    )?;
    let valid = take(&mut replacement, "ValidCard")?;
    if valid != "Card.Self" {
        expect(&mut replacement, "ActiveZones", "Battlefield")?;
        done(&replacement)?;
        for (key, value) in [("DB", "Tap"), ("ETB", "True"), ("Defined", "ReplacedCard")] {
            expect(&mut effect, key, value)?;
        }
        done(&effect)?;
        let (mut artifacts, mut creatures, mut lands, mut nonbasic_lands) =
            (false, false, false, false);
        for kind in valid.split(',') {
            match kind {
                "Artifact.OppCtrl" => artifacts = true,
                "Creature.OppCtrl" => creatures = true,
                "Land.OppCtrl" => lands = true,
                "Land.nonBasic+OppCtrl" | "Land.OppCtrl+nonBasic" => nonbasic_lands = true,
                _ => return Err("unsupported tapped opponent permanent".into()),
            }
        }
        return Ok(TapOnEntry::Opponents {
            artifacts,
            creatures,
            lands,
            nonbasic_lands,
        });
    }
    done(&replacement)?;
    if effect.get("DB") == Some(&"Reveal") {
        return reveal_or_control_entry(effect, vars);
    }
    if !matches!(take(&mut effect, "Defined")?, "Self" | "ReplacedCard") {
        return Err("unsupported tapped entry subject".into());
    }
    for (k, v) in [("DB", "Tap"), ("ETB", "True")] {
        expect(&mut effect, k, v)?;
    }
    let condition = if let Some(key) = effect.remove("SubAbility") {
        let mut counters = fields(vars.get(key).ok_or("missing tapped entry subability")?)?;
        for (k, v) in [("DB", "PutCounter"), ("Defined", "Self"), ("ETB", "True")] {
            expect(&mut counters, k, v)?;
        }
        let kind = crate::game::StatCounter::mana_counter(take(&mut counters, "CounterType")?)
            .ok_or("unsupported tapped entry counter type")?;
        let count = take(&mut counters, "CounterNum")?
            .parse()
            .map_err(|_| "invalid tapped entry counter count")?;
        done(&counters)?;
        TapOnEntry::TappedWithCounters(kind, count)
    } else if let Some(cost) = effect.remove("UnlessCost") {
        expect(&mut effect, "UnlessPayer", "You")?;
        effect.remove("StackDescription");
        if let Some(types) = cost
            .strip_prefix("Reveal<1/")
            .and_then(|v| v.strip_suffix('>'))
        {
            // The optional third component is the cost's display text.
            let types = types.split_once('/').map_or(types, |(filter, _)| filter);
            if !types.split(';').all(|ty| {
                crate::game::BasicLandType::parse(ty).is_some()
                    || crate::game::animation::creature_type(ty)
            }) {
                return Err("unsupported entry reveal selector".into());
            }
            TapOnEntry::UnlessReveal(types)
        } else {
            let life = cost
                .strip_prefix("PayLife<")
                .and_then(|v| v.strip_suffix('>'))
                .and_then(|v| v.parse().ok())
                .ok_or("unsupported entry payment")?;
            TapOnEntry::UnlessPayLife(life)
        }
    } else if let Some(valid) = effect.remove("ConditionPresent") {
        let opposing_lands = valid == "Land.OppCtrl";
        if !opposing_lands
            && !valid.split(',').all(|filter| {
                filter.split_once('.').is_some_and(|(ty, qualifiers)| {
                    !ty.is_empty()
                        && ty.bytes().all(|c| c.is_ascii_alphabetic())
                        && qualifiers.split('+').any(|q| q == "YouCtrl")
                        && qualifiers.split('+').all(|q| {
                            matches!(
                                q,
                                "YouCtrl"
                                    | "Other"
                                    | "Basic"
                                    | "Legendary"
                                    | "White"
                                    | "Blue"
                                    | "Black"
                                    | "Red"
                                    | "Green"
                            )
                        })
                })
            })
        {
            return Err("unsupported tapped land condition".into());
        }
        let compare = take(&mut effect, "ConditionCompare")?;
        if !opposing_lands && compare == "EQ0" {
            TapOnEntry::UnlessControls {
                alternatives: valid,
            }
        } else {
            let (op, n) = compare.split_at_checked(2).ok_or("invalid entry count")?;
            let n = usize::from(n.parse::<u16>().map_err(|_| "invalid entry count")?);
            let (min, max) = match op {
                "EQ" => (n, n),
                "LT" if n > 0 => (0, n - 1),
                "LE" => (0, n),
                "GT" => (n + 1, usize::MAX),
                "GE" => (n, usize::MAX),
                _ => return Err("unsupported entry count comparison".into()),
            };
            if opposing_lands {
                TapOnEntry::OpposingLandCount { min, max }
            } else {
                TapOnEntry::ControlledCount {
                    alternatives: valid,
                    min,
                    max,
                }
            }
        }
    } else if let Some(key) = effect.remove("ConditionCheckSVar") {
        let compare = take(&mut effect, "ConditionSVarCompare")?;
        let (op, bound) = compare
            .split_at_checked(2)
            .ok_or("invalid entry comparison")?;
        match (vars.get(key).copied(), op) {
            (Some("PlayerCountOpponents$Amount"), "LT") => {
                TapOnEntry::FewerOpponents(bound.parse().map_err(|_| "invalid opponent count")?)
            }
            (Some("PlayerCountPlayers$LowestLifeTotal"), "GT") => {
                TapOnEntry::LowestLifeAbove(bound.parse().map_err(|_| "invalid life total")?)
            }
            (Some("Count$YourTurns/Plus.X"), "LT")
                if vars.get("X") == Some(&"Count$StartingPlayer.0.3") =>
            {
                // The script adds three to non-starters' turns before comparing.
                let turns = bound.parse::<u16>().map_err(|_| "invalid turn count")?;
                if turns > 3 {
                    return Err("unsupported starting turn comparison".into());
                }
                TapOnEntry::StartingPlayerBeforeTurn(turns)
            }
            _ => return Err("unsupported computed entry condition".into()),
        }
    } else {
        TapOnEntry::Always
    };
    done(&effect)?;
    Ok(condition)
}

fn reveal_or_control_entry<'a>(
    mut reveal: HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::TapOnEntry<'a>, String> {
    for (key, value) in [
        ("DB", "Reveal"),
        ("Optional", "True"),
        ("RememberRevealed", "True"),
    ] {
        expect(&mut reveal, key, value)?;
    }
    let ty = take(&mut reveal, "RevealValid")?;
    if !crate::game::animation::creature_type(ty) {
        return Err("unsupported reveal-or-control type".into());
    }
    let mut tap = fields(
        vars.get(take(&mut reveal, "SubAbility")?)
            .ok_or("missing reveal entry tap")?,
    )?;
    done(&reveal)?;
    for (key, value) in [
        ("DB", "Tap"),
        ("ETB", "True"),
        ("Defined", "Self"),
        ("ConditionSVarCompare", "EQ0"),
    ] {
        expect(&mut tap, key, value)?;
    }
    let controlled = vars
        .get(take(&mut tap, "ConditionCheckSVar")?)
        .and_then(|count| count.strip_prefix("Count$RememberedSize/Plus."))
        .and_then(|count| vars.get(count))
        .and_then(|count| count.strip_prefix("Count$Valid "))
        .and_then(|count| count.strip_suffix(".inZoneBattlefield+YouCtrl"));
    if controlled != Some(ty) {
        return Err("reveal and control types differ".into());
    }
    let mut cleanup = fields(
        vars.get(take(&mut tap, "SubAbility")?)
            .ok_or("missing reveal entry cleanup")?,
    )?;
    done(&tap)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(crate::game::TapOnEntry::UnlessRevealOrControls(ty))
}
fn cast_counter_action<'a>(
    effect: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::CastTriggerAction<'a>, String> {
    use crate::game::{
        CastCounterFollowUp, CastTokenAmount, CastTriggerAction, StatCounter, TokenCount,
        TokenEffect,
    };
    expect(effect, "Defined", "TriggeredSpellAbility")?;
    let Some(next) = effect.remove("SubAbility") else {
        return Ok(CastTriggerAction::Counter(CastCounterFollowUp::None));
    };
    let mut action = fields(vars.get(next).ok_or("missing cast counter follow-up")?)?;
    let follow_up = match take(&mut action, "DB")? {
        "Sacrifice" => CastCounterFollowUp::Sacrifice,
        "Token" => {
            let script = take(&mut action, "TokenScript")?;
            let amount = match vars.get(take(&mut action, "TokenAmount")?).copied() {
                Some("TriggeredSpellAbility$CardManaCostLKI") => CastTokenAmount::ManaValue,
                Some("TriggeredCard$CastTotalManaSpent") => CastTokenAmount::ManaSpent,
                _ => return Err("unsupported cast counter token amount".into()),
            };
            let for_caster = match take(&mut action, "TokenOwner")? {
                "TriggeredActivator" => true,
                "You" => false,
                _ => return Err("unsupported cast counter token recipient".into()),
            };
            done(&action)?;
            return Ok(CastTriggerAction::CounterThenTokens {
                effect: TokenEffect {
                    script,
                    count: TokenCount::Fixed(0),
                    opponent: false,
                    tapped: false,
                },
                amount,
                for_caster,
            });
        }
        "PutCounter" => {
            expect(&mut action, "Defined", "Self")?;
            let kind = match take(&mut action, "CounterType")? {
                "P1P1" => Some(StatCounter::Plus),
                "M1M1" => Some(StatCounter::Minus),
                counter => StatCounter::mana_counter(counter),
            }
            .ok_or("unsupported cast counter follow-up counter type")?;
            let count = take(&mut action, "CounterNum")?
                .parse()
                .map_err(|_| "nonliteral cast counter follow-up count")?;
            let sacrifice_at = if let Some(next) = action.remove("SubAbility") {
                let mut sacrifice = fields(vars.get(next).ok_or("missing sacrifice effect")?)?;
                expect(&mut sacrifice, "DB", "Sacrifice")?;
                expect(&mut sacrifice, "ConditionSVarCompare", "GE1")?;
                let condition = vars
                    .get(take(&mut sacrifice, "ConditionCheckSVar")?)
                    .ok_or("missing sacrifice condition")?;
                let minimum = condition
                    .strip_prefix("Count$Valid Card.Self+counters_GE")
                    .and_then(|condition| condition.split_once('_'))
                    .filter(|&(_, counter)| counter == kind.name())
                    .and_then(|(minimum, _)| minimum.parse().ok())
                    .ok_or("unsupported counter threshold for sacrifice")?;
                done(&sacrifice)?;
                Some(minimum)
            } else {
                None
            };
            CastCounterFollowUp::PlaceCounters {
                kind,
                count,
                sacrifice_at,
            }
        }
        _ => return Err("unsupported cast counter follow-up effect".into()),
    };
    done(&action)?;
    Ok(CastTriggerAction::Counter(follow_up))
}

fn reveal_for_spell_counter(
    effect: &mut HashMap<&str, &str>,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    for (field, value) in [
        ("DigNum", "1"),
        ("Reveal", "True"),
        ("DestinationZone", "Library"),
        ("LibraryPosition", "0"),
        ("LibraryPosition2", "0"),
    ] {
        expect(effect, field, value)?;
    }
    let mut counter = fields(
        vars.get(take(effect, "SubAbility")?)
            .ok_or("missing reveal counter effect")?,
    )?;
    for (field, value) in [
        ("DB", "Counter"),
        ("Defined", "TriggeredSpellAbility"),
        ("ConditionDefined", "TriggeredCard"),
        ("ConditionCompare", "GE1"),
    ] {
        expect(&mut counter, field, value)?;
    }
    let amount = take(&mut counter, "ConditionPresent")?
        .strip_prefix("Card.cmcEQ")
        .ok_or("unsupported revealed-counter mana value comparison")?;
    if vars.get(amount) != Some(&"Count$TopOfLibraryCMC") {
        return Err("unsupported revealed-counter mana value source".into());
    }
    done(&counter)
}

pub fn battlefield_cast_trigger<'a>(
    script: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::CastTrigger<'a>, String> {
    let mut t = fields(script)?;
    use crate::game::{CastTriggerPlayer, SpellTriggerEvent};
    let event = match take(&mut t, "Mode")? {
        "SpellCast" => SpellTriggerEvent::Cast,
        "SpellCopy" => SpellTriggerEvent::Copy,
        "SpellCastOrCopy" => SpellTriggerEvent::CastOrCopy,
        _ => return Err("unsupported spell trigger event".into()),
    };
    let caster = match t.remove("ValidActivatingPlayer") {
        Some("You") => CastTriggerPlayer::Controller,
        Some("Opponent") => CastTriggerPlayer::Opponent,
        None | Some("Player") => CastTriggerPlayer::Any,
        _ => return Err("unsupported activating player for spell cast trigger".into()),
    };
    if t.remove("TriggerZones")
        .is_some_and(|zone| zone != "Battlefield")
    {
        return Err("unsupported spell cast trigger zone".into());
    }
    let valid_types = t.remove("ValidCard").unwrap_or("Card");
    if !valid_types.split(',').all(|s| {
        matches!(
            s,
            "Card.nonCreature" | "Card.wasCastFromGraveyard" | "Card.ChosenType" | "Card.OppCtrl"
        ) || (!s.is_empty() && s.chars().all(char::is_alphabetic))
            || crate::game::validity::library_filter_supported(s)
    }) {
        return Err("unsupported spell cast filter".into());
    }
    let mut effect = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing cast trigger effect")?,
    )?;
    let opponent_turn = match t.remove("OpponentTurn") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported cast trigger turn".into()),
    };
    let api = if effect.get("AB") == Some(&"Discard") {
        take(&mut effect, "AB")?
    } else {
        take(&mut effect, "DB")?
    };
    let action = match api {
        "Animate" if event == SpellTriggerEvent::Cast => {
            expect(&mut effect, "Defined", "TriggeredCardLKICopy")?;
            expect(&mut effect, "Duration", "Permanent")?;
            let amount = take(&mut effect, "Keywords")?
                .strip_prefix("Bloodthirst:")
                .ok_or("unsupported keyword granted to a cast spell")?
                .parse::<u16>()
                .map_err(|_| "nonliteral bloodthirst granted to a cast spell")?;
            crate::game::CastTriggerAction::GrantBloodthirst(amount)
        }
        "Discard" if event == SpellTriggerEvent::Cast => {
            for (key, value) in [
                ("Defined", "You"),
                ("Mode", "TgtChoose"),
                ("Cost", "Draw<1/You>"),
            ] {
                expect(&mut effect, key, value)?;
            }
            let discard = take(&mut effect, "NumCards")?
                .parse()
                .map_err(|_| "variable cast loot discard")?;
            crate::game::CastTriggerAction::OptionalLoot { draw: 1, discard }
        }
        "PumpAll" => {
            expect(&mut effect, "ValidCards", "Creature.YouCtrl")?;
            let power = take(&mut effect, "NumAtt")?
                .parse()
                .map_err(|_| "variable cast team power")?;
            let toughness = take(&mut effect, "NumDef")?
                .parse()
                .map_err(|_| "variable cast team toughness")?;
            let mut untap = fields(
                vars.get(take(&mut effect, "SubAbility")?)
                    .ok_or("missing cast creature untap")?,
            )?;
            expect(&mut untap, "DB", "UntapAll")?;
            expect(&mut untap, "ValidCards", "Creature.YouCtrl")?;
            done(&untap)?;
            crate::game::CastTriggerAction::PumpAndUntap { power, toughness }
        }
        "Counter" if event == SpellTriggerEvent::Cast && effect.contains_key("UnlessCost") => {
            crate::game::CastTriggerAction::CounterUnlessPaid(cast_counter_fee(
                &mut effect,
                "TriggeredActivator",
            )?)
        }
        "Counter" if event == SpellTriggerEvent::Cast => cast_counter_action(&mut effect, vars)?,
        "Dig" if event == SpellTriggerEvent::Cast => {
            reveal_for_spell_counter(&mut effect, vars)?;
            let optional = match t.remove("OptionalDecider") {
                Some("You") => true,
                None => false,
                _ => return Err("unsupported reveal counter decider".into()),
            };
            crate::game::CastTriggerAction::RevealForCounter { optional }
        }
        "Mana" => {
            expect(&mut effect, "PersistentMana", "True")?;
            let color = crate::mana::production_mask(take(&mut effect, "Produced")?)
                .filter(|color| color.count_ones() == 1)
                .ok_or("unsupported persistent mana color")?;
            crate::game::CastTriggerAction::PersistentMana(color)
        }
        "DealDamage" => {
            expect(&mut effect, "Defined", "Player.Opponent")?;
            crate::game::CastTriggerAction::DamageOpponent(
                take(&mut effect, "NumDmg")?
                    .parse()
                    .map_err(|_| "unsupported cast trigger damage")?,
            )
        }
        "LoseLife" if effect.get("Defined") == Some(&"TriggeredActivator") => {
            expect(&mut effect, "Defined", "TriggeredActivator")?;
            crate::game::CastTriggerAction::CasterLosesLife(
                take(&mut effect, "LifeAmount")?
                    .parse()
                    .map_err(|_| "invalid spell cast life loss")?,
            )
        }
        "LoseLife" => {
            expect(&mut effect, "Defined", "Player.Opponent")?;
            let loss = take(&mut effect, "LifeAmount")?
                .parse()
                .map_err(|_| "invalid drain amount")?;
            let mut gain = fields(
                vars.get(take(&mut effect, "SubAbility")?)
                    .ok_or("missing life gain after drain")?,
            )?;
            expect(&mut gain, "DB", "GainLife")?;
            expect(&mut gain, "Defined", "You")?;
            let amount = take(&mut gain, "LifeAmount")?
                .parse()
                .map_err(|_| "invalid drain gain")?;
            done(&gain)?;
            crate::game::CastTriggerAction::Drain { loss, gain: amount }
        }
        op @ ("Scry" | "Surveil") => {
            crate::game::CastTriggerAction::Select(library_selection(op, &mut effect)?)
        }
        "Draw" => {
            if effect
                .remove("Defined")
                .is_some_and(|target| target != "You")
            {
                return Err("unsupported cast trigger draw recipient".into());
            }
            crate::game::CastTriggerAction::Draw(
                effect
                    .remove("NumCards")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "unsupported draw count")?,
            )
        }
        "Pump" => {
            if effect
                .remove("Defined")
                .is_some_and(|target| target != "Self")
            {
                return Err("unsupported cast trigger pump recipient".into());
            }
            let power = effect.remove("NumAtt").unwrap_or("0");
            let toughness = effect.remove("NumDef").unwrap_or("0");
            if power == toughness
                && vars.get(power.strip_prefix('+').unwrap_or(power))
                    == Some(&"Count$TriggeredManaCostGeneric")
            {
                crate::game::CastTriggerAction::PumpForGenericCost
            } else {
                crate::game::CastTriggerAction::Pump(
                    power
                        .parse()
                        .map_err(|_| "unsupported cast trigger power amount")?,
                    toughness
                        .parse()
                        .map_err(|_| "unsupported cast trigger toughness amount")?,
                )
            }
        }
        "GainLife" => {
            expect(&mut effect, "Defined", "You")?;
            crate::game::CastTriggerAction::GainLife(
                take(&mut effect, "LifeAmount")?
                    .parse()
                    .map_err(|_| "unsupported spell trigger life gain")?,
            )
        }
        "Token" => {
            let tokens = token_effect(&mut effect, vars)?;
            if tokens.count == crate::game::TokenCount::PaidX {
                return Err("unsupported cast trigger token count from paid X".into());
            }
            crate::game::CastTriggerAction::Tokens(tokens)
        }
        "Investigate" => {
            if effect.remove("Defined").is_some_and(|who| who != "You") {
                return Err("unsupported spell trigger investigation".into());
            }
            let count = effect
                .remove("Num")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "variable investigation count")?;
            crate::game::CastTriggerAction::Investigate(count)
        }
        "PutCounter" => {
            if effect
                .remove("Defined")
                .is_some_and(|target| target != "Self")
            {
                return Err("unsupported cast trigger counter recipient".into());
            }
            let counter = match take(&mut effect, "CounterType")? {
                "P1P1" => crate::game::StatCounter::Plus,
                "CHARGE" => crate::game::StatCounter::Charge,
                _ => return Err("unsupported cast trigger counter type".into()),
            };
            crate::game::CastTriggerAction::Counters(
                counter,
                take(&mut effect, "CounterNum")?
                    .parse()
                    .map_err(|_| "unsupported counter amount")?,
            )
        }
        "ChooseType" if valid_types == "Creature" => {
            expect(&mut effect, "Type", "Creature")?;
            expect(&mut effect, "TypesFromDefined", "TriggeredCard")?;
            expect(&mut effect, "Note", "True")?;
            crate::game::CastTriggerAction::NoteCreatureType
        }
        _ => return Err("unsupported battlefield cast trigger".into()),
    };
    done(&t)?;
    done(&effect)?;
    Ok(crate::game::CastTrigger {
        event,
        valid_types,
        caster,
        opponent_turn,
        action,
    })
}
pub(crate) fn equipment_bonus(
    script: &str,
) -> Result<(u16, u16, crate::game::EquipmentKeywords, bool), String> {
    let mut f = fields(script)?;
    expect(&mut f, "Mode", "Continuous")?;
    if f.get("Affected") == Some(&"Creature.EquippedBy") {
        f.remove("Affected");
    } else {
        expect(&mut f, "AffectedDefined", "Equipped")?;
        expect(&mut f, "Affected", "Creature")?;
    }
    let grants_stickers = f.contains_key("GainsStickerAbilitiesOfDefined");
    if grants_stickers {
        expect(&mut f, "GainsStickerAbilitiesOfDefined", "Self")?;
    }
    let power = f
        .remove("AddPower")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "nonliteral equipment power")?;
    let toughness = f
        .remove("AddToughness")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "nonliteral equipment toughness")?;
    f.remove("Description");
    let mut grants = crate::game::EquipmentKeywords::default();
    if let Some(keywords) = f.remove("AddKeyword") {
        for keyword in keywords.split(" & ") {
            match keyword {
                "Shroud" => grants.shroud += 1,
                "Haste" => grants.haste = true,
                "First Strike" => grants.first_strike = true,
                "Flying" => grants.flying = true,
                "Double Strike" => grants.double_strike = true,
                "Trample" => grants.trample = true,
                "Vigilance" => grants.vigilance = true,
                "Reach" => grants.reach = true,
                "Menace" => grants.menace = true,
                "Deathtouch" => grants.deathtouch = true,
                "Lifelink" => grants.lifelink = true,
                "Indestructible" => grants.indestructible = true,
                "Hexproof" => grants.hexproof = grants.hexproof.saturating_add(1),
                _ => return Err(format!("unsupported equipment keyword {keyword}")),
            }
        }
    }
    done(&f)?;
    Ok((power, toughness, grants, grants_stickers))
}

pub(crate) fn cannot_be_blocked(script: &str, attacker: &str) -> Result<(), String> {
    let mut f = fields(script)?;
    expect(&mut f, "Mode", "CantBlockBy")?;
    expect(&mut f, "ValidAttacker", attacker)?;
    f.remove("Description");
    done(&f)
}

pub fn sacrifice_damage_x(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::mana::ManaCost, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "DealDamage")?;
    expect(&mut f, "ValidTgts", "Any")?;
    expect(&mut f, "NumDmg", "X")?;
    if vars.get("X") != Some(&"Count$xPaid") {
        return Err("unsupported damage X".into());
    }
    if f.contains_key("AITgts") {
        expect(&mut f, "AITgts", "BetterThanSource")?;
    }
    let payments: Vec<_> = take(&mut f, "Cost")?.split_whitespace().collect();
    let [mana @ .., "T", "Sac<1/CARDNAME>"] = payments.as_slice() else {
        return Err("expected tap and sacrifice damage cost".into());
    };
    let cost: crate::mana::ManaCost = mana.join(" ").parse()?;
    if cost.x_symbols == 0 {
        return Err("expected X mana cost".into());
    }
    done(&f)?;
    Ok(cost)
}

pub fn targeted_player_activation(
    raw: &str,
) -> Result<crate::game::player_ability::Ability, String> {
    use crate::game::player_ability::{Ability, Effect};
    let mut f = fields(raw)?;
    let cost = take(&mut f, "Cost")?;
    let mana = if cost == "T" {
        crate::mana::ManaCost::ZERO
    } else {
        cost.strip_suffix(" T")
            .ok_or("expected mana and tap cost")?
            .parse()?
    };
    if mana.x_symbols > 0 {
        return Err("variable player ability payment".into());
    }
    let opponent_only = match take(&mut f, "ValidTgts")? {
        "Opponent" => true,
        "Player" => false,
        _ => return Err("unsupported player ability target".into()),
    };
    f.remove("TgtPrompt");
    let own_turn = match f.remove("PlayerTurn") {
        None => false,
        Some("True") => true,
        _ => return Err("unsupported player turn restriction".into()),
    };
    let effect = match take(&mut f, "AB")? {
        "LoseLife" => Effect::LoseLife(
            take(&mut f, "LifeAmount")?
                .parse()
                .map_err(|_| "nonliteral life loss")?,
        ),
        "Discard" => {
            expect(&mut f, "Mode", "TgtChoose")?;
            Effect::Discard(
                take(&mut f, "NumCards")?
                    .parse()
                    .map_err(|_| "nonliteral discard count")?,
            )
        }
        "Mill" => Effect::Mill(
            f.remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "nonliteral mill count")?,
        ),
        _ => return Err("unsupported player activation".into()),
    };
    done(&f)?;
    Ok(Ability {
        mana,
        effect,
        blight_cost: None,
        own_turn,
        opponent_only,
    })
}

pub(crate) fn mill_on_cast(
    trigger: &str,
    action: &str,
) -> Result<crate::game::player_ability::CastMill, String> {
    use crate::{game::player_ability::CastMill, mana::Color};
    let mut t = fields(trigger)?;
    expect(&mut t, "Mode", "SpellCast")?;
    expect(&mut t, "TriggerZones", "Battlefield")?;
    expect(&mut t, "OptionalDecider", "You")?;
    take(&mut t, "Execute")?;
    let own_casts = match t.remove("ValidActivatingPlayer") {
        Some("You") => true,
        None => false,
        _ => return Err("unsupported mill trigger caster".into()),
    };
    let color = match take(&mut t, "ValidCard")? {
        "Card.White" => Color::White,
        "Card.Blue" => Color::Blue,
        "Card.Black" => Color::Black,
        "Card.Red" => Color::Red,
        "Card.Green" => Color::Green,
        _ => return Err("unsupported mill trigger spell filter".into()),
    };
    done(&t)?;
    let mut a = fields(action)?;
    expect(&mut a, "AB", "Mill")?;
    expect(&mut a, "ValidTgts", "Player")?;
    a.remove("TgtPrompt");
    let mana = take(&mut a, "Cost")?.parse::<crate::mana::ManaCost>()?;
    if mana.x_symbols > 0 {
        return Err("unsupported variable mill payment".into());
    }
    let cards = a
        .remove("NumCards")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "nonliteral mill count")?;
    done(&a)?;
    Ok(CastMill {
        color: 1 << color as u8,
        mana,
        cards,
        own_casts,
    })
}
pub fn discard_to_copy(script: &str) -> Result<crate::mana::ManaCost, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "CopyPermanent")?;
    expect(&mut f, "Defined", "Self")?;
    let mana = take(&mut f, "Cost")?
        .strip_suffix(" Discard<1/Card>")
        .ok_or("unsupported token copy cost")?
        .parse::<crate::mana::ManaCost>()?;
    if mana.x_symbols > 0 {
        return Err("variable token copy cost".into());
    }
    done(&f)?;
    Ok(mana)
}

pub(crate) fn upkeep_copy(trigger: &str, action: &str) -> Result<(), String> {
    let mut t = fields(trigger)?;
    for (key, value) in [
        ("Mode", "Phase"),
        ("Phase", "Upkeep"),
        ("ValidPlayer", "You"),
        ("TriggerZones", "Battlefield"),
        ("OptionalDecider", "You"),
    ] {
        expect(&mut t, key, value)?;
    }
    let link = take(&mut t, "Execute")?;
    done(&t)?;
    let mut f = fields(action)?;
    for (key, value) in [
        ("DB", "Clone"),
        ("ValidTgts", "Creature.Other"),
        ("Optional", "True"),
        ("GainThisAbility", "True"),
        ("AddSVars", link),
        ("AILogic", "CloneBestCreature"),
    ] {
        expect(&mut f, key, value)?;
    }
    f.remove("TgtPrompt");
    done(&f)
}

pub fn defined_stats<'a>(
    raw: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::DefinedStats<'a>, String> {
    if let Ok(rule) = compact_defined_stats(raw, vars) {
        return Ok(rule);
    }
    use crate::game::{DefinedStats, characteristic_amount::Amount, characteristics::Formula};
    let mut f = fields(raw)?;
    expect(&mut f, "Mode", "Continuous")?;
    expect(&mut f, "CharacteristicDefining", "True")?;
    if f.contains_key("Affected") {
        expect(&mut f, "Affected", "Card.Self")?;
    }
    if f.contains_key("AffectedDefined") {
        expect(&mut f, "AffectedDefined", "Self")?;
    }
    let battlefield_only = if f.contains_key("EffectZone") {
        expect(&mut f, "EffectZone", "Battlefield")?;
        true
    } else {
        false
    };
    let mut stat = |key| -> Result<Option<Amount>, String> {
        f.remove(key)
            .map(|name| {
                Amount::parse(name, vars)
                    .ok_or_else(|| format!("unsupported characteristic {key} calculation"))
            })
            .transpose()
    };
    let power = stat("SetPower")?;
    let toughness = stat("SetToughness")?;
    if power.is_none() && toughness.is_none() {
        return Err("missing characteristic-defining stat".into());
    }
    f.remove("Description");
    done(&f)?;
    Ok(DefinedStats::Formula(std::sync::Arc::new(Formula {
        power,
        toughness,
        battlefield_only,
    })))
}

fn compact_defined_stats<'a>(
    raw: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::DefinedStats<'a>, String> {
    let mut f = fields(raw)?;
    expect(&mut f, "Mode", "Continuous")?;
    expect(&mut f, "CharacteristicDefining", "True")?;
    let name = take(&mut f, "SetPower")?;
    let toughness = f.remove("SetToughness");
    f.remove("Description");
    done(&f)?;
    let power = *vars
        .get(name)
        .ok_or("missing characteristic-defining power")?;
    if let Some(filter) = power.strip_prefix("Count$ValidGraveyard ") {
        use crate::game::{DefinedStats, GraveyardCount, Graveyards};
        let toughness = *vars
            .get(toughness.ok_or("missing characteristic-defining toughness")?)
            .ok_or("missing characteristic-defining toughness")?;
        let toughness_bonus = if toughness == power {
            0
        } else {
            let (base, n) = toughness
                .rsplit_once("/Plus.")
                .ok_or("unsupported toughness calculation")?;
            if base != power && base.strip_prefix("SVar$") != Some(name) {
                return Err("unsupported toughness base".into());
            }
            n.parse().map_err(|_| "unsupported toughness bonus")?
        };
        let (filter, distinct) = filter
            .strip_suffix("$CardTypes")
            .map_or((filter, false), |f| (f, true));
        let (kind, scope) = filter.split_once('.').unwrap_or((filter, ""));
        let zones = match scope {
            "" => Graveyards::All,
            "YouOwn" => Graveyards::Yours,
            "OppOwn" => Graveyards::Opponents,
            _ => return Err("unsupported graveyard characteristic scope".into()),
        };
        let count = match (kind, distinct) {
            ("Card", true) => GraveyardCount::DistinctTypes,
            ("Card", false) => GraveyardCount::Cards,
            ("Permanent", false) => GraveyardCount::PermanentCards,
            (ty, false) if GraveyardCount::core_type(ty) => GraveyardCount::CardsOfType(ty),
            _ => return Err("unsupported graveyard characteristic filter".into()),
        };
        return Ok(DefinedStats::Graveyard {
            zones,
            count,
            toughness_bonus,
        });
    }
    if toughness.is_some_and(|toughness| toughness != name) {
        return Err("unsupported toughness calculation".into());
    }
    if toughness.is_some() && power == "Count$YourLifeTotal" {
        return Ok(crate::game::DefinedStats::ControllerLife);
    }
    if toughness.is_some() && power == "Count$Valid Creature.faceDown" {
        return Ok(crate::game::DefinedStats::FaceDownCreatures);
    }
    vars.get(name)
        .and_then(|v| v.strip_prefix("Count$Valid "))
        .and_then(|v| v.strip_suffix(".YouCtrl"))
        .filter(|v| {
            matches!(*v, "Land" | "Creature")
                || crate::game::land_types::land_subtype(v)
                || crate::game::animation::creature_type(v)
        })
        .map(|ty| {
            if toughness.is_some() {
                crate::game::DefinedStats::ControlledType(ty)
            } else {
                crate::game::DefinedStats::ControlledPower(ty)
            }
        })
        .ok_or_else(|| "unsupported characteristic-defining count".into())
}

pub fn single_target_damage(script: &str, cost: &str) -> Result<u16, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "DealDamage")?;
    expect(&mut f, "Cost", cost)?;
    if cost == "SubCounter<1/P1P1>" && f.contains_key("AILogic") {
        expect(&mut f, "AILogic", "Triskelion")?;
    }
    expect(&mut f, "ValidTgts", "Any")?;
    let amount = take(&mut f, "NumDmg")?
        .parse()
        .map_err(|_| "nonliteral damage")?;
    done(&f)?;
    Ok(amount)
}

pub fn black_sweep(script: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("AB", "DamageAll"),
        ("Cost", "X"),
        ("XColor", "Black"),
        ("NumDmg", "X"),
        ("ValidCards", "Creature"),
        ("ValidPlayers", "Player"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("ValidDescription");
    if vars.get("X") != Some(&"Count$xPaid") {
        return Err("unsupported X amount".into());
    }
    done(&f)
}

fn threshold(f: &mut HashMap<&str, &str>) -> Result<u16, String> {
    expect(f, "CheckSVar", "X")?;
    f.remove("Description");
    let n = take(f, "SVarCompare")?
        .strip_prefix("GE")
        .ok_or("unsupported X comparison")?
        .parse()
        .map_err(|_| "invalid X threshold")?;
    done(f)?;
    Ok(n)
}
pub(crate) fn grant_riot(line: &str) -> Result<crate::game::riot::Grant, String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "Continuous")?;
    let grant = match take(&mut f, "Affected")? {
        "Creature.!token+YouCtrl" => crate::game::riot::Grant::NontokenCreatures,
        "Spider.Other+YouCtrl" => crate::game::riot::Grant::OtherSpiders,
        _ => return Err("unsupported riot recipient".into()),
    };
    expect(&mut f, "AddKeyword", "Riot")?;
    f.remove("Description");
    done(&f)?;
    Ok(grant)
}
pub(crate) fn counter_protection(
    line: &str,
) -> Result<Option<crate::game::CounterProtection>, String> {
    use crate::game::CounterProtection;
    let mut f = fields(line)?;
    expect(&mut f, "Event", "Counter")?;
    expect(&mut f, "Layer", "CantHappen")?;
    let scope = match take(&mut f, "ValidSA")? {
        "Spell" => {
            expect(&mut f, "ValidCard", "Card.Self")?;
            None
        }
        "Spell,Activated,Triggered" => {
            expect(&mut f, "ActiveZones", "Battlefield")?;
            Some(CounterProtection::AllStackObjects)
        }
        "Spell.YouCtrl" => {
            expect(&mut f, "ActiveZones", "Battlefield")?;
            Some(CounterProtection::ControlledSpells)
        }
        filter @ ("Spell.Creature" | "Spell.Creature+YouCtrl") => {
            expect(&mut f, "ActiveZones", "Battlefield")?;
            Some(if filter == "Spell.Creature" {
                CounterProtection::AllCreatures
            } else {
                CounterProtection::ControlledCreatures
            })
        }
        _ => return Err("unsupported counter protection".into()),
    };
    f.remove("Description");
    done(&f)?;
    Ok(scope)
}
pub fn counter_threshold(line: &str) -> Result<u16, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Event", "Counter"),
        ("ValidCard", "Card.Self"),
        ("ValidSA", "Spell"),
        ("Layer", "CantHappen"),
        ("Secondary", "True"),
    ] {
        expect(&mut f, k, v)?;
    }
    threshold(&mut f)
}
pub fn prevention_threshold(line: &str) -> Result<u16, String> {
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "CantPreventDamage"),
        ("ValidSource", "Spell.Self"),
        ("EffectZone", "Stack"),
    ] {
        expect(&mut f, k, v)?;
    }
    threshold(&mut f)
}
fn counter_targets(kinds: &str, valid: &str) -> Result<crate::game::CounterTargets, String> {
    use crate::game::{CounterManaValue, CounterTargets, SpellFilter::*, validity::Comparison};
    let mut targets = CounterTargets {
        spells: None,
        mana_value: None,
        activated: false,
        triggered: false,
    };
    let mut valid = valid;
    if kinds == "Spell"
        && let Some((filter, condition)) = valid.split_once(".cmc")
    {
        if !matches!(filter, "Card" | "Creature" | "Instant" | "Sorcery") {
            return Err("unsupported counterspell mana-value filter".into());
        }
        let (comparison, amount) = Comparison::parse(condition)
            .ok_or("unsupported counterspell mana-value restriction")?;
        targets.mana_value = Some(CounterManaValue {
            comparison,
            amount: u32::try_from(amount).map_err(|_| "invalid counterspell mana value")?,
        });
        valid = filter;
    }
    for kind in kinds.split(',') {
        let filter = match kind {
            "Activated" if matches!(valid, "Card" | "Card,Emblem") => {
                targets.activated = true;
                continue;
            }
            "Triggered" if matches!(valid, "Card" | "Card,Emblem") => {
                targets.triggered = true;
                continue;
            }
            "Spell.Colorless" if matches!(valid, "Card" | "Card,Emblem") => Colorless,
            "Spell.Legendary" if matches!(valid, "Card" | "Card,Emblem") => Legendary,
            "Spell.Instant" if matches!(valid, "Card" | "Card,Emblem") => Instant,
            "Spell.Sorcery" if matches!(valid, "Card" | "Card,Emblem") => Sorcery,
            "Spell" => match valid {
                "Card" | "Card,Emblem" => Any,
                "Creature" => Creature,
                "Card.nonCreature" => Noncreature,
                "Artifact,Enchantment" => ArtifactOrEnchantment,
                "Instant" => Instant,
                "Sorcery" => Sorcery,
                "Instant,Sorcery" | "Sorcery,Instant" => InstantOrSorcery,
                _ => return Err("unsupported counterspell target".into()),
            },
            _ => return Err("unsupported counter target type".into()),
        };
        targets.spells = Some(match (targets.spells, filter) {
            (None, f) => f,
            (Some(a), b) if a == b => a,
            (Some(Any), _) | (_, Any) => Any,
            (Some(Instant), Sorcery)
            | (Some(Sorcery), Instant)
            | (Some(InstantOrSorcery), Instant | Sorcery) => InstantOrSorcery,
            _ => return Err("unsupported combination of spell filters".into()),
        });
    }
    Ok(targets)
}

pub fn cast_counter(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::CastCounter, String> {
    use crate::game::CastCounter;
    let mut f = fields(line)?;
    for (k, v) in [
        ("Mode", "SpellCast"),
        ("ValidActivatingPlayer", "Player"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut f, k, v)?;
    }
    let mut db = fields(
        vars.get(take(&mut f, "Execute")?)
            .ok_or("missing trigger effect")?,
    )?;
    expect(&mut db, "DB", "Counter")?;
    expect(&mut db, "Defined", "TriggeredSpellAbility")?;
    let condition = match take(&mut f, "ValidCard")? {
        "Card.cmcEQY" if vars.get("Y") == Some(&"Count$CardCounters.CHARGE") => {
            CastCounter::MatchingCharge
        }
        "Card" if f.contains_key("NoColoredMana") => {
            expect(&mut f, "NoColoredMana", "True")?;
            CastCounter::NoColoredMana
        }
        "Card" if f.contains_key("ValidSA") => {
            expect(&mut f, "ValidSA", "Spell.ManaSpent EQ0")?;
            CastCounter::NoMana
        }
        _ => return Err("unsupported spell-cast counter condition".into()),
    };
    done(&db)?;
    done(&f)?;
    Ok(condition)
}

pub fn tap_protection(line: &str) -> Result<crate::game::ProtectionChoices, String> {
    let mut f = fields(line)?;
    for (k, v) in [("AB", "Protection"), ("Cost", "T"), ("Gains", "Choice")] {
        expect(&mut f, k, v)?;
    }
    f.remove("TgtPrompt");
    let other_only = match take(&mut f, "ValidTgts")? {
        "Creature.YouCtrl" => false,
        "Creature.Other+YouCtrl" => true,
        _ => return Err("unsupported protection targets".into()),
    };
    let colors = match take(&mut f, "Choices")? {
        "AnyColor" => 31,
        "AnyColor,colorless" => 63,
        _ => return Err("unsupported protection choices".into()),
    };
    done(&f)?;
    Ok(crate::game::ProtectionChoices { other_only, colors })
}

pub fn tap_prevent(line: &str) -> Result<u16, String> {
    let mut f = fields(line)?;
    for (k, v) in [("AB", "PreventDamage"), ("Cost", "T"), ("ValidTgts", "Any")] {
        expect(&mut f, k, v)?;
    }
    let n = take(&mut f, "Amount")?
        .parse()
        .map_err(|_| "invalid prevention amount")?;
    done(&f)?;
    Ok(n)
}

pub(crate) fn self_life_penalty(script: &str) -> Result<(), String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Self"),
        ("AddPower", "-X"),
        ("AddToughness", "-X"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    done(&f)
}
pub(crate) fn opponent_life_haste(script: &str, vars: &HashMap<&str, &str>) -> Result<i32, String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Self"),
        ("AddKeyword", "Haste"),
    ] {
        expect(&mut f, k, v)?;
    }
    if vars.get(take(&mut f, "CheckSVar")?) != Some(&"PlayerCountOpponents$LowestLifeTotal") {
        return Err("unsupported haste condition".into());
    }
    let limit = take(&mut f, "SVarCompare")?
        .strip_prefix("LE")
        .ok_or("unsupported life comparison")?
        .parse()
        .map_err(|_| "variable haste threshold")?;
    f.remove("Description");
    done(&f)?;
    Ok(limit)
}
pub(crate) fn return_on_land_entry(script: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
        ("ValidCard", "Land.YouCtrl"),
        ("OptionalDecider", "You"),
        ("TriggerZones", "Graveyard"),
    ] {
        expect(&mut f, k, v)?;
    }
    let key = take(&mut f, "Execute")?;
    done(&f)?;
    let mut sub = fields(vars.get(key).ok_or("missing graveyard landfall effect")?)?;
    for (k, v) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
    ] {
        expect(&mut sub, k, v)?;
    }
    done(&sub)
}
pub fn same_name_bonus(
    script: &str,
    vars: &HashMap<&str, &str>,
    name: &str,
) -> Result<crate::game::CopyBonus, String> {
    let mut f = fields(script)?;
    for (k, v) in [
        ("Mode", "Continuous"),
        ("AffectedDefined", "Self"),
        ("AddPower", "X"),
        ("AddToughness", "X"),
    ] {
        expect(&mut f, k, v)?;
    }
    f.remove("Description");
    done(&f)?;
    let count = vars
        .get("X")
        .and_then(|s| s.strip_prefix("Count$Valid Creature.named"))
        .ok_or("unsupported continuous count")?;
    let (counted, restrictions) = count
        .split_once('+')
        .ok_or("unsupported counted creature")?;
    if counted != name {
        return Err("unsupported continuous count name".into());
    }
    match restrictions {
        "Other" => Ok(crate::game::CopyBonus::Battlefield),
        "Other+YouCtrl" => Ok(crate::game::CopyBonus::Controlled),
        _ => Err("unsupported continuous count restriction".into()),
    }
}

/// A milled card may move itself out of its owner's graveyard on resolution.
pub(super) fn return_on_cast_from_outside_hand(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut trigger = fields(line)?;
    for (key, value) in [
        ("Mode", "SpellCast"),
        ("ValidCard", "Card.!wasCastFromYourHand"),
        ("ValidActivatingPlayer", "You"),
        ("TriggerZones", "Graveyard"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let action = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut action = fields(
        vars.get(action)
            .ok_or("missing graveyard cast trigger effect")?,
    )?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
        ("Tapped", "True"),
    ] {
        expect(&mut action, key, value)?;
    }
    done(&action)
}
pub(super) fn returns_when_milled(line: &str, vars: &HashMap<&str, &str>) -> Result<bool, String> {
    let mut trigger = fields(line)?;
    if trigger.get("Origin") != Some(&"Library") || trigger.get("Destination") != Some(&"Graveyard")
    {
        return Ok(false);
    }
    for (name, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Library"),
        ("Destination", "Graveyard"),
        ("ValidCard", "Card.Self"),
        ("OptionalDecider", "You"),
    ] {
        expect(&mut trigger, name, value)?;
    }
    let effect = take(&mut trigger, "Execute")?;
    done(&trigger)?;
    let mut effect = fields(vars.get(effect).ok_or("missing milling trigger effect")?)?;
    for (name, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Battlefield"),
        ("Defined", "TriggeredCardLKICopy"),
    ] {
        expect(&mut effect, name, value)?;
    }
    done(&effect)?;
    Ok(true)
}

pub(super) fn regeneration(line: &str) -> Result<crate::game::RegenerationCost, String> {
    let mut f = fields(line)?;
    expect(&mut f, "AB", "Regenerate")?;
    let raw = take(&mut f, "Cost")?;
    if let Some(defined) = f.remove("Defined")
        && defined != "Self"
    {
        return Err("unsupported regeneration recipient".into());
    }
    done(&f)?;
    let (mana, counters) = match raw.split_once("SubCounter<") {
        None => (raw, 0),
        Some((mana, tail)) => (
            mana,
            tail.strip_suffix("/P1P1>")
                .ok_or("unsupported regeneration counter")?
                .parse()
                .map_err(|_| "invalid regeneration counter amount")?,
        ),
    };
    Ok(crate::game::RegenerationCost {
        mana: mana.trim().parse()?,
        counters,
    })
}
pub(super) fn destroys_combat_victim(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<bool, String> {
    let mut t = fields(line)?;
    if t.get("Mode") != Some(&"DamageDone") {
        return Ok(false);
    }
    for (name, value) in [
        ("Mode", "DamageDone"),
        ("ValidSource", "Card.Self"),
        ("ValidTarget", "Creature"),
        ("CombatDamage", "True"),
        ("TriggerZones", "Battlefield"),
    ] {
        expect(&mut t, name, value)?;
    }
    let link = take(&mut t, "Execute")?;
    done(&t)?;
    let mut effect = fields(
        vars.get(link)
            .ok_or("missing combat damage trigger effect")?,
    )?;
    expect(&mut effect, "DB", "Destroy")?;
    expect(&mut effect, "Defined", "TriggeredTargetLKICopy")?;
    done(&effect)?;
    Ok(true)
}

pub(crate) fn spell_cost_rule<'a>(
    line: &'a str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::spell_cost::Rule<'a>, String> {
    use crate::game::spell_cost::{Amount, Caster, Rule, Spells};
    let mut f = fields(line)?;
    let increase = match take(&mut f, "Mode")? {
        "RaiseCost" => true,
        "ReduceCost" => false,
        _ => return Err("unsupported spell cost change".into()),
    };
    let alternative = match f.get("ValidSpell").copied() {
        Some("Static.Plotting") => {
            expect(&mut f, "AffectedZone", "Hand")?;
            Some(Spells::Plotting)
        }
        Some("Spell.Dash") => Some(Spells::Dash),
        Some("Spell.Blitz") => Some(Spells::Blitz),
        _ => None,
    };
    if alternative.is_some() {
        f.remove("ValidSpell");
        if f.contains_key("Type") {
            expect(&mut f, "Type", "Spell")?;
        }
    } else {
        expect(&mut f, "Type", "Spell")?;
    }
    let caster = match f.remove("Activator") {
        None => Caster::Any,
        Some("You") => Caster::Controller,
        Some("Opponent") => Caster::Opponent,
        _ => return Err("unsupported spell cost controller".into()),
    };
    let spells = match f.remove("ValidCard").unwrap_or("Card") {
        "Card" => alternative.unwrap_or(Spells::Any),
        _ if alternative.is_some() => return Err("unsupported alternative cost filter".into()),
        "Card.nonCreature" => Spells::Noncreature,
        "Card.nonArtifact" => Spells::Nonartifact,
        "Card.sharesCardTypeWith Imprinted" => Spells::SharesImprintedTypes,
        "Card.wasCastFromYourGraveyard,Card.wasCastFromExile" if caster == Caster::Controller => {
            Spells::OwnGraveyardOrExile
        }
        "Card.!wasCastFromYourHand" if caster == Caster::Controller => Spells::OutsideHand,
        "Creature.nonLemur+withFlying+YouCtrl" if caster == Caster::Controller => {
            if f.get("Condition") != Some(&"PlayerTurn")
                || vars.get(take(&mut f, "CheckSVar")?)
                    != Some(&"Count$ThisTurnCast_Creature.nonLemur+withFlying+YouCtrl")
            {
                return Err("unsupported flying spell cost condition".into());
            }
            expect(&mut f, "SVarCompare", "EQ0")?;
            Spells::FirstNonlemurFlier
        }
        filter @ ("Creature.ChosenType" | "Card.ChosenType") => Spells::ChosenType {
            subtype: None,
            creature_only: filter == "Creature.ChosenType",
        },
        t if t.starts_with("Creature.") => Spells::ColoredCreature(match &t[9..] {
            "White" => 1,
            "Blue" => 2,
            "Black" => 4,
            "Red" => 8,
            "Green" => 16,
            _ => return Err("unsupported creature spell cost filter".into()),
        }),
        "Instant,Sorcery" | "Sorcery,Instant" => Spells::InstantOrSorcery,
        t @ ("Instant" | "Sorcery" | "Artifact" | "Creature" | "Enchantment" | "Planeswalker") => {
            Spells::CardType(t)
        }
        "Card.White" => Spells::Color(1),
        "Card.Blue" => Spells::Color(2),
        "Card.Black" => Spells::Color(4),
        "Card.Red" => Spells::Color(8),
        "Card.Green" => Spells::Color(16),
        filter if filter.ends_with(".Colorless") => {
            let subtype = filter
                .strip_suffix(".Colorless")
                .and_then(crate::game::animation::canonical_creature_type)
                .ok_or("unsupported colorless spell subtype")?;
            Spells::ColorlessSubtype(subtype)
        }
        names if names.contains(',') => Spells::SharesTypes(
            crate::game::spell_cost::card_type_mask(names)
                .ok_or("unsupported spell cost filter")?,
        ),
        _ => return Err("unsupported spell cost filter".into()),
    };
    if f.contains_key("EffectZone") {
        expect(&mut f, "EffectZone", "Battlefield")?;
    }
    let controller_turn = if f.contains_key("Condition") {
        expect(&mut f, "Condition", "PlayerTurn")?;
        if caster != Caster::Controller {
            return Err("unsupported controller for turn-dependent cost".into());
        }
        true
    } else {
        false
    };
    let raw = take(&mut f, "Amount")?;
    let amount = if let Some(power) = vars
        .get(raw)
        .and_then(|v| v.strip_prefix("Count$Valid Creature.YouCtrl+powerGE"))
        && caster == Caster::Controller
    {
        Amount::ControlledPowerAtLeast(power.parse().map_err(|_| "invalid power threshold")?)
    } else if vars.get(raw) == Some(&"Count$TotalCommanderCastFromCommandZone")
        && caster == Caster::Controller
    {
        Amount::CommanderCasts
    } else if vars.get(raw) == Some(&"PlayerCountOpponents$CardsDrawn")
        && caster == Caster::Controller
    {
        Amount::OpponentsCardsDrawn(0)
    } else {
        Amount::Fixed(
            raw.parse::<u16>()
                .map_err(|_| "unsupported spell cost amount")?,
        )
    };
    f.remove("Description");
    done(&f)?;
    if spells == Spells::Plotting
        && (increase
            || caster != Caster::Controller
            || !matches!(amount, Amount::Fixed(_))
            || controller_turn)
    {
        return Err("unsupported plot cost change".into());
    }
    Ok(Rule {
        caster,
        spells,
        increase,
        amount,
        controller_turn,
        minimum_class_level: 1,
    })
}

pub(crate) fn mana_prohibited_for_cast(line: &str) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (field, value) in [
        ("Mode", "ManaRestriction"),
        ("ValidSource", "Card,Emblem"),
        ("InvertValidSource", "True"),
        ("EffectZone", "All"),
    ] {
        expect(&mut rule, field, value)?;
    }
    rule.remove("Description");
    done(&rule)
}

pub(crate) fn named_cost_increase(
    line: &str,
    costs: &mut crate::game::spell_cost::NamedCosts,
) -> Result<(), String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Mode", "RaiseCost")?;
    expect(&mut rule, "EffectZone", "Battlefield")?;
    expect(&mut rule, "ValidCard", "Card.NamedCard")?;
    let amount = take(&mut rule, "Amount")?
        .parse::<u16>()
        .map_err(|_| "nonliteral named cost increase")?;
    let slot = if rule.contains_key("ValidSpell") {
        expect(&mut rule, "ValidSpell", "Activated.!ManaAbility")?;
        &mut costs.nonmana_abilities
    } else {
        expect(&mut rule, "Type", "Spell")?;
        expect(&mut rule, "Activator", "Opponent")?;
        &mut costs.opponent_spells
    };
    rule.remove("Description");
    done(&rule)?;
    *slot = slot
        .checked_add(amount)
        .ok_or("named cost increase overflow")?;
    Ok(())
}

fn named_color(name: &str) -> Option<u8> {
    Some(match name {
        "White" => 1,
        "Blue" => 2,
        "Black" => 4,
        "Red" => 8,
        "Green" => 16,
        "Colorless" => 0,
        _ => return None,
    })
}
pub(crate) fn devotion_creature(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(u8, u16), String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "Continuous")?;
    expect(&mut f, "AffectedDefined", "Self")?;
    expect(&mut f, "RemoveType", "Creature")?;
    let amount = vars
        .get(take(&mut f, "CheckSVar")?)
        .ok_or("missing creature devotion variable")?;
    let threshold = take(&mut f, "SVarCompare")?
        .strip_prefix("LT")
        .ok_or("unsupported devotion comparison")?
        .parse()
        .map_err(|_| "invalid devotion threshold")?;
    f.remove("Description");
    done(&f)?;
    let color = |name| {
        named_color(name)
            .filter(|mask| *mask != 0)
            .ok_or("invalid devotion color")
    };
    let colors = if let Some(name) = amount.strip_prefix("Count$Devotion.") {
        color(name)?
    } else if let Some((a, b)) = amount
        .strip_prefix("Count$DevotionDual.")
        .and_then(|names| names.split_once('.'))
    {
        color(a)? | color(b)?
    } else {
        return Err("unsupported creature devotion".into());
    };
    Ok((colors, threshold))
}
fn targeted_trigger_damage(
    effect: &mut HashMap<&str, &str>,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::entry_damage::Rule, String> {
    use crate::game::entry_damage::{Amount, Rule, Targets};

    let targets = Targets::parse(take(effect, "ValidTgts")?)?;
    let amount = take(effect, "NumDmg")?;
    let amount = if vars.get(amount) == Some(&"Count$CardPower") {
        Amount::SourcePower
    } else {
        Amount::Fixed(
            amount
                .parse()
                .map_err(|_| "unsupported trigger damage amount")?,
        )
    };
    effect.remove("TgtPrompt");
    let amass = if let Some(key) = effect.remove("SubAbility") {
        let mut linked = fields(vars.get(key).ok_or("missing linked damage effect")?)?;
        expect(&mut linked, "DB", "Amass")?;
        let rule = amass(&mut linked)?;
        done(&linked)?;
        Some(rule)
    } else {
        None
    };
    Ok(Rule {
        targets,
        amount,
        amass,
    })
}

fn amass(f: &mut HashMap<&str, &str>) -> Result<crate::game::amass::Amass, String> {
    use crate::game::amass::{Amass, ArmyType};
    let kind = match take(f, "Type")? {
        "Sliver" => ArmyType::Sliver,
        "Goblin" => ArmyType::Goblin,
        "Orc" => ArmyType::Orc,
        "Zombie" => ArmyType::Zombie,
        _ => return Err("unsupported amass subtype".into()),
    };
    let number = f
        .remove("Num")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "unsupported amass amount")?;
    Ok(Amass { kind, number })
}

/// A continuous boost to its source while a matching permanent is present.
pub(crate) fn presence_pump(line: &str) -> Option<crate::game::anthem::PresencePump<'_>> {
    if !line.contains("IsPresent$") {
        return None;
    }
    let mut f = fields(line).ok()?;
    expect(&mut f, "Mode", "Continuous").ok()?;
    expect(&mut f, "AffectedDefined", "Self").ok()?;
    let (kind, flags) = take(&mut f, "IsPresent").ok()?.split_once('.')?;
    if !matches!(
        kind,
        "Artifact"
            | "Creature"
            | "Enchantment"
            | "Land"
            | "Planeswalker"
            | "Battle"
            | "Plains"
            | "Island"
            | "Swamp"
            | "Mountain"
            | "Forest"
    ) && !crate::game::animation::creature_type(kind)
    {
        return None;
    }
    let (opposing, other) = match flags {
        "YouCtrl" => (false, false),
        "OppCtrl" => (true, false),
        "Other+YouCtrl" | "YouCtrl+Other" => (false, true),
        _ => return None,
    };
    let power = take(&mut f, "AddPower").ok()?.parse().ok()?;
    let toughness = take(&mut f, "AddToughness").ok()?.parse().ok()?;
    f.remove("Description");
    done(&f).ok()?;
    Some(crate::game::anthem::PresencePump {
        kind,
        opposing,
        other,
        power,
        toughness,
    })
}

pub(crate) fn anthem<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Option<crate::game::anthem::Anthem<'a>> {
    use crate::game::{
        anthem::{
            ActiveZones, AffectedColor, AffectedType, AttachmentKind, CalculatedBonus, Check,
            Computation, Condition, Grant, Grants, Presence, PresenceZone,
        },
        characteristic_amount::Amount,
        validity::{Comparison, characteristic_filter_supported},
    };
    let requires_attack = crate::ability::field(line, "Mode") == Some("MustAttack");
    if !requires_attack
        && !line.contains("AddPower$")
        && !line.contains("AddToughness$")
        && !line.contains("AddKeyword$")
        && !line.contains("AddType$")
    {
        return None;
    }
    let mut f = fields(line).ok()?;
    let (subject, defined) = match f.remove("Mode") {
        Some("Continuous") => (f.remove("Affected"), f.remove("AffectedDefined")),
        Some("MustAttack") => {
            if f.remove("Secondary")
                .is_some_and(|v| !matches!(v, "True" | "False"))
            {
                return None;
            }
            match f.remove("ValidCreature")? {
                "Card.Self" => (Some("Creature"), Some("Self")),
                "Creature.EnchantedBy" => (Some("Creature"), Some("Enchanted")),
                "Card.EquippedBy" => (Some("Creature"), Some("Equipped")),
                filter => (Some(filter), None),
            }
        }
        _ => return None,
    };
    let affected = subject.unwrap_or("");
    let mut zones = ActiveZones {
        battlefield: false,
        graveyard: false,
        command: false,
    };
    for zone in f
        .remove("EffectZone")
        .unwrap_or("Battlefield,Command")
        .split(',')
    {
        match zone {
            "Battlefield" => zones.battlefield = true,
            "Graveyard" => zones.graveyard = true,
            "Command" => zones.command = true,
            _ => return None,
        }
    }
    if f.remove("AffectedZone")
        .is_some_and(|zone| zone != "Battlefield")
    {
        return None;
    }
    let requires_flanking = affected == "Creature.Other+withFlanking+YouCtrl";
    let compact = || {
        let controlled_union = affected.contains(',')
            && affected.split(',').all(|term| {
                matches!(
                    term.strip_suffix(".YouCtrl"),
                    Some(
                        "Artifact"
                            | "Creature"
                            | "Enchantment"
                            | "Land"
                            | "Planeswalker"
                            | "Battle"
                    )
                )
            });
        if equipment::named_filter(affected, "Equipment.named") {
            return Some((
                AffectedType::NamedEquipment(affected),
                AffectedColor::Any,
                None,
                false,
                false,
                false,
            ));
        }
        if controlled_union {
            return Some((
                AffectedType::ControlledUnion(affected),
                AffectedColor::Any,
                Some(true),
                false,
                false,
                false,
            ));
        }
        if affected.contains(',') {
            return None;
        }
        let (base, properties) = affected.split_once('.').unwrap_or((affected, ""));
        let creatures_only = base == "Creature";
        if !matches!(
            base,
            "Card" | "Artifact" | "Creature" | "Enchantment" | "Land" | "Planeswalker" | "Battle"
        ) && !crate::game::animation::creature_type(base)
        {
            return None;
        }
        let mut color = AffectedColor::Any;
        let mut controller = None;
        let mut others_only = false;
        let mut tokens_only = false;
        let mut kind = (base != "Card").then_some(AffectedType::Single(base));
        let mut subtype_filter = false;
        for prop in properties.split('+').filter(|prop| !prop.is_empty()) {
            match prop {
                "YouCtrl" | "OppCtrl" if controller.is_none() => {
                    controller = Some(prop == "YouCtrl")
                }
                "Other" | "StrictlyOther" => others_only = true,
                "token" => tokens_only = true,
                "withFlanking" if requires_flanking => (),
                "faceDown" if affected == "Creature.faceDown" => {
                    kind = Some(AffectedType::FaceDownCreature)
                }
                "ChosenColor" if color == AffectedColor::Any => color = AffectedColor::Chosen,
                c if color == AffectedColor::Any && named_color(c).is_some() => {
                    color = AffectedColor::Fixed(named_color(c)?)
                }
                ty if matches!(base, "Creature" | "Card") && !subtype_filter => {
                    let matched = if let Some(excluded) = ty.strip_prefix("non")
                        && creatures_only
                        && crate::game::animation::creature_type(excluded)
                    {
                        AffectedType::ExceptCreatureType(excluded)
                    } else if crate::game::animation::creature_type(ty) {
                        AffectedType::Single(ty)
                    } else {
                        return None;
                    };
                    kind = Some(matched);
                    subtype_filter = true;
                }
                _ => return None,
            }
        }
        Some((
            kind?,
            color,
            controller,
            others_only,
            tokens_only,
            creatures_only,
        ))
    };
    let (kind, color, controller, others_only, tokens_only, creatures_only) =
        if let Some(defined) = defined {
            if subject.is_some_and(|filter| !characteristic_filter_supported(filter)) {
                return None;
            }
            (
                match defined {
                    "Self" => AffectedType::Source(subject),
                    "Enchanted" => AffectedType::Attachment(AttachmentKind::Enchanted, subject),
                    "Equipped" => AffectedType::Attachment(AttachmentKind::Equipped, subject),
                    _ => return None,
                },
                AffectedColor::Any,
                None,
                false,
                false,
                false,
            )
        } else {
            compact().or_else(|| {
                let filter = subject.filter(|filter| characteristic_filter_supported(filter))?;
                Some((
                    AffectedType::Filtered(filter),
                    AffectedColor::Any,
                    None,
                    false,
                    false,
                    false,
                ))
            })?
        };
    let equipped_subtype = if let Some(subtype) = f.remove("AddType") {
        if !matches!(
            kind,
            AffectedType::Attachment(AttachmentKind::Equipped, None | Some("Creature"))
        ) || !zones.battlefield
            || zones.graveyard
        {
            return None;
        }
        Some(crate::game::animation::canonical_creature_type(subtype)?)
    } else {
        None
    };
    let stats = (f.remove("AddPower"), f.remove("AddToughness"));
    let has_stats = stats.0.is_some() || stats.1.is_some();
    let amount = |value: Option<&'a str>| {
        let value = value.unwrap_or("0");
        if let Ok(fixed) = value.parse::<i32>() {
            Some((fixed, None))
        } else {
            Some((
                0,
                Some(CalculatedBonus {
                    amount: Amount::parse(value, vars)?,
                    per_recipient: value.contains("Affected"),
                }),
            ))
        }
    };
    let (power, dynamic_power) = amount(stats.0)?;
    let (toughness, dynamic_toughness) = amount(stats.1)?;
    let mut keywords = Grants::default();
    let raw = f.remove("AddKeyword");
    if requires_attack {
        if raw.is_some() || has_stats || equipped_subtype.is_some() {
            return None;
        }
        keywords.insert(Grant::MustAttack);
    }
    if requires_flanking && (raw != Some("Flanking") || has_stats)
        || !requires_attack && raw.is_none() && !has_stats && equipped_subtype.is_none()
    {
        return None;
    }
    for word in raw.into_iter().flat_map(|words| words.split(" & ")) {
        let keyword = match word {
            "Ward:1" => Grant::WardOne,
            "Ward:PayLife<2>" => Grant::WardLifeTwo,
            "Flanking" if requires_flanking => Grant::ExtraFlanking,
            "Flanking" => Grant::Flanking,
            "Exalted" => Grant::Exalted,
            "Haste" => Grant::Haste,
            "Vigilance" => Grant::Vigilance,
            "Lifelink" => Grant::Lifelink,
            "First Strike" => Grant::FirstStrike,
            "Double Strike" => Grant::DoubleStrike,
            "Indestructible" => Grant::Indestructible,
            "Trample" => Grant::Trample,
            "Flying" => Grant::Flying,
            "Reach" => Grant::Reach,
            "Deathtouch" => Grant::Deathtouch,
            "Hexproof" => Grant::Hexproof,
            "Shroud" => Grant::Shroud,
            "Menace" => Grant::Menace,
            "Fear" => Grant::Fear,
            "Intimidate" => Grant::Intimidate,
            "Horsemanship" => Grant::Horsemanship,
            "Skulk" => Grant::Skulk,
            "Shadow" => Grant::Shadow,
            "Defender" => Grant::Defender,
            "HIDDEN CARDNAME can't be blocked." => Grant::Unblockable,
            "Undying" => Grant::Undying,
            word if word.starts_with("Protection:") => {
                keywords.protection_qualities |= crate::game::protection::quality(word)?;
                continue;
            }
            word if word.starts_with("Protection from ") => {
                keywords.protection |= match word.strip_prefix("Protection from ")? {
                    "white" => 1,
                    "blue" => 2,
                    "black" => 4,
                    "red" => 8,
                    "green" => 16,
                    "colorless" => 32,
                    _ => return None,
                };
                continue;
            }
            word => {
                keywords.landwalk |=
                    crate::game::landwalk::condition(word.strip_prefix("Landwalk:")?)?;
                continue;
            }
        };
        if !keywords.insert(keyword) {
            return None;
        }
    }
    let condition = match f.remove("Condition") {
        None => Condition::Always,
        Some("EnduringStory") => Condition::EnduringStory,
        Some("PlayerTurn") => Condition::PlayerTurn,
        Some("NotPlayerTurn") => Condition::NotPlayerTurn,
        Some("Threshold") => Condition::Threshold,
        Some("Metalcraft") => Condition::Metalcraft,
        Some("Hellbent") => Condition::Hellbent,
        Some("Delirium") => Condition::Delirium,
        Some("Blessing") => Condition::CityBlessing,
        Some("FatefulHour") => Condition::FatefulHour,
        Some("Monarch") => Condition::Monarch,
        _ => return None,
    };
    let presence = if let Some(filter) = f.remove("IsPresent") {
        if !characteristic_filter_supported(filter) {
            return None;
        }
        let zone = match f.remove("PresentZone").unwrap_or("Battlefield") {
            "Battlefield" => PresenceZone::Battlefield,
            "Graveyard" => PresenceZone::Graveyard,
            "Hand" => PresenceZone::Hand,
            "Exile" => PresenceZone::Exile,
            _ => return None,
        };
        let compare = Comparison::parse(f.remove("PresentCompare").unwrap_or("GE1"))?;
        Some(Presence {
            zones: zone,
            filter,
            compare,
        })
    } else {
        None
    };
    let mut checks = Vec::new();
    for (variable, compare) in [
        ("CheckSVar", "SVarCompare"),
        ("CheckSecondSVar", "SecondSVarCompare"),
        ("CheckThirdSVar", "ThirdSVarCompare"),
        ("CheckFourthSVar", "FourthSVarCompare"),
    ] {
        let Some(value) = f.remove(variable) else {
            break;
        };
        let (comparison, threshold) = f.remove(compare).unwrap_or("GE1").split_at_checked(2)?;
        checks.push(Check {
            value: Amount::parse(value, vars)?,
            comparison: Comparison::operator(comparison)?,
            threshold: Amount::parse(threshold, vars)?,
        });
    }
    if equipped_subtype.is_some()
        && (condition != Condition::Always || presence.is_some() || !checks.is_empty())
    {
        return None;
    }
    let computation =
        (dynamic_power.is_some() || dynamic_toughness.is_some() || !checks.is_empty()).then(|| {
            std::sync::Arc::new(Computation {
                power: dynamic_power,
                toughness: dynamic_toughness,
                checks,
            })
        });
    f.remove("Description");
    if !f.is_empty() {
        return None;
    }
    Some(crate::game::anthem::Anthem {
        zones,
        condition,
        presence,
        kind,
        color,
        controller,
        others_only,
        tokens_only,
        creatures_only,
        keywords,
        power,
        toughness,
        equipped_subtype,
        computation,
    })
}

pub(crate) fn noncreature_spell_pump(
    trigger: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(u16, u16), String> {
    let mut rule = fields(trigger)?;
    expect(&mut rule, "Mode", "SpellCast")?;
    expect(&mut rule, "ValidCard", "Card.nonCreature")?;
    expect(&mut rule, "ValidActivatingPlayer", "You")?;
    expect(&mut rule, "TriggerZones", "Battlefield")?;
    let mut effect = fields(
        vars.get(take(&mut rule, "Execute")?)
            .ok_or("missing triggered pump effect")?,
    )?;
    done(&rule)?;
    expect(&mut effect, "DB", "Pump")?;
    expect(&mut effect, "Defined", "Self")?;
    let power = effect
        .remove("NumAtt")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "unsupported triggered power bonus")?;
    let toughness = effect
        .remove("NumDef")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "unsupported triggered toughness bonus")?;
    done(&effect)?;
    Ok((power, toughness))
}

pub(crate) fn forecast_draw(script: &str) -> Result<crate::game::forecast::Forecast, String> {
    let mut f = fields(script)?;
    expect(&mut f, "AB", "Draw")?;
    expect(&mut f, "Forecast", "True")?;
    let draws = take(&mut f, "NumCards")?
        .parse()
        .map_err(|_| "unsupported forecast draw amount")?;
    let each_player = match f.remove("Defined") {
        Some("Player") => true,
        None | Some("You") => false,
        _ => return Err("unsupported forecast recipient".into()),
    };
    let cost = take(&mut f, "Cost")?
        .strip_suffix("Reveal<1/CARDNAME>")
        .ok_or("forecast must reveal its host")?
        .trim();
    let (mana, tap_count, tap_colors) = if let Some((mana, rest)) = cost.split_once("tapXType<") {
        let mut parts = rest
            .strip_suffix('>')
            .ok_or("unterminated forecast tap cost")?
            .splitn(3, '/');
        let count: u16 = parts
            .next()
            .unwrap()
            .parse()
            .map_err(|_| "invalid forecast tap count")?;
        if count == 0 {
            return Err("empty forecast tap cost".into());
        }
        let mut mask = 0;
        for term in parts
            .next()
            .ok_or("missing forecast tap filter")?
            .split(';')
        {
            mask |= match term.trim() {
                "Creature.White" => 1,
                "Creature.Blue" => 2,
                "Creature.Black" => 4,
                "Creature.Red" => 8,
                "Creature.Green" => 16,
                _ => return Err("unsupported forecast tap filter".into()),
            };
        }
        (mana.trim(), count, mask)
    } else {
        (cost, 0, 0)
    };
    let mana: crate::mana::ManaCost = if mana.is_empty() {
        crate::mana::ManaCost::ZERO
    } else {
        mana.parse()?
    };
    if mana.x_symbols != 0 {
        return Err("unsupported variable forecast mana".into());
    }
    done(&f)?;
    Ok(crate::game::forecast::Forecast {
        mana,
        tap_count,
        tap_colors,
        draws,
        each_player,
    })
}

pub(crate) fn gain_damage_dealt(
    line: &str,
    source: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "DamageDealtOnce")?;
    expect(&mut trigger, "ValidSource", source)?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let mut effect = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing damage trigger effect")?,
    )?;
    done(&trigger)?;
    expect(&mut effect, "DB", "GainLife")?;
    expect(&mut effect, "Defined", "You")?;
    let variable = take(&mut effect, "LifeAmount")?;
    if vars.get(variable).copied() != Some("TriggerCount$DamageAmount") {
        return Err("unsupported damage gain amount".into());
    }
    done(&effect)
}

pub(crate) fn lose_life_and_transform_on_damage(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut trigger = fields(line)?;
    expect(&mut trigger, "Mode", "DamageDealtOnce")?;
    expect(&mut trigger, "ValidSource", "Card.Self")?;
    expect(&mut trigger, "TriggerZones", "Battlefield")?;
    let linked = |key| {
        fields(
            vars.get(key)
                .ok_or("missing damage transformation clause")?,
        )
    };
    let mut loss = linked(take(&mut trigger, "Execute")?)?;
    done(&trigger)?;
    expect(&mut loss, "DB", "LoseLife")?;
    expect(&mut loss, "Defined", "You")?;
    if vars.get(take(&mut loss, "LifeAmount")?) != Some(&"TriggerCount$DamageAmount") {
        return Err("unsupported transformation damage amount".into());
    }
    let mut action = linked(take(&mut loss, "SubAbility")?)?;
    done(&loss)?;
    for api in ["Untap", "SetState"] {
        expect(&mut action, "DB", api)?;
        expect(&mut action, "Defined", "Self")?;
        if vars.get(take(&mut action, "ConditionCheckSVar")?) != Some(&"Count$YourLifeTotal") {
            return Err("unsupported transformation life condition".into());
        }
        let half = take(&mut action, "ConditionSVarCompare")?
            .strip_prefix("LE")
            .and_then(|key| vars.get(key));
        if half != Some(&"Count$YourStartingLife/HalfDown") {
            return Err("unsupported transformation life threshold".into());
        }
        if api == "Untap" {
            let next = linked(take(&mut action, "SubAbility")?)?;
            done(&action)?;
            action = next;
        }
    }
    expect(&mut action, "Mode", "Transform")?;
    done(&action)
}

pub(crate) fn damage_multiplier(
    script: &str,
    vars: &HashMap<&str, &str>,
) -> Result<crate::game::DamageMultiplier, String> {
    let mut rule = fields(script)?;
    expect(&mut rule, "Event", "DamageDone")?;
    expect(&mut rule, "ActiveZones", "Battlefield")?;
    let (controller_only, requires_plus_counter) = match take(&mut rule, "ValidSource")? {
        "Card,Emblem" => (false, false),
        "Card.YouCtrl,Emblem.YouCtrl" => (true, false),
        "Creature.YouCtrl+counters_GE1_P1P1" => (true, true),
        _ => return Err("unsupported damage replacement source".into()),
    };
    let opposing_target = match take(&mut rule, "ValidTarget")? {
        "Player,Permanent" | "Permanent,Player" => false,
        "Opponent,Permanent.OppCtrl" => true,
        _ => return Err("unsupported damage replacement recipient".into()),
    };
    let mut change = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing damage replacement action")?,
    )?;
    rule.remove("Description");
    done(&rule)?;
    expect(&mut change, "DB", "ReplaceEffect")?;
    expect(&mut change, "VarName", "DamageAmount")?;
    let factor = match vars.get(take(&mut change, "VarValue")?).copied() {
        Some("ReplaceCount$DamageAmount/Twice") => 2,
        Some("ReplaceCount$DamageAmount/Thrice") => 3,
        _ => return Err("unsupported damage replacement amount".into()),
    };
    done(&change)?;
    Ok(crate::game::DamageMultiplier {
        opposing_target,
        controller_only,
        requires_plus_counter,
        factor,
    })
}

pub(crate) fn halve_controlled_damage(
    line: &str,
    vars: &HashMap<&str, &str>,
) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (key, value) in [
        ("Event", "DamageDone"),
        ("ActiveZones", "Battlefield"),
        ("ValidTarget", "You,Permanent.YouCtrl"),
        ("PreventionEffect", "True"),
    ] {
        expect(&mut rule, key, value)?;
    }
    rule.remove("Description");
    let mut action = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing damage prevention effect")?,
    )?;
    done(&rule)?;
    expect(&mut action, "DB", "ReplaceDamage")?;
    if vars.get(take(&mut action, "Amount")?) != Some(&"ReplaceCount$DamageAmount/HalfUp") {
        return Err("unsupported prevention amount".into());
    }
    done(&action)
}

pub(crate) fn redirect_to_self(line: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut rule = fields(line)?;
    for (key, value) in [
        ("Event", "DamageDone"),
        ("ActiveZones", "Battlefield"),
        ("ValidTarget", "You,Permanent.Other+YouCtrl"),
        ("DamageTarget", "Self"),
    ] {
        expect(&mut rule, key, value)?;
    }
    rule.remove("Description");
    let mut action = fields(
        vars.get(take(&mut rule, "ReplaceWith")?)
            .ok_or("missing damage redirection")?,
    )?;
    done(&rule)?;
    for (key, value) in [
        ("DB", "ReplaceEffect"),
        ("VarName", "Affected"),
        ("VarValue", "Self"),
        ("VarType", "Card"),
    ] {
        expect(&mut action, key, value)?;
    }
    done(&action)
}

pub(crate) fn entry_restriction(line: &str) -> Result<crate::game::EntryRestriction, String> {
    use crate::game::EntryRestriction;
    let mut rule = fields(line)?;
    for (field, value) in [
        ("Event", "Moved"),
        ("ActiveZones", "Battlefield"),
        ("Origin", "Graveyard,Library"),
        ("Destination", "Battlefield"),
        ("Prevent", "True"),
        ("Layer", "CantHappen"),
    ] {
        expect(&mut rule, field, value)?;
    }
    let restriction = match take(&mut rule, "ValidLKI")? {
        "Creature.Other" => EntryRestriction::Creatures,
        "Permanent.nonLand" => EntryRestriction::NonlandPermanents,
        _ => return Err("unsupported card filter for entry prohibition".into()),
    };
    rule.remove("Description");
    done(&rule)?;
    Ok(restriction)
}

pub(crate) fn grant_escape(line: &str) -> Result<crate::game::EscapeGrant<'_>, String> {
    let mut rule = fields(line)?;
    expect(&mut rule, "Mode", "Continuous")?;
    expect(&mut rule, "AffectedZone", "Graveyard")?;
    let kind = match take(&mut rule, "Affected")? {
        "Card.YouOwn+nonLand" => "Card",
        affected => affected
            .strip_suffix(".YouOwn")
            .filter(|kind| !kind.is_empty() && kind.chars().all(char::is_alphabetic))
            .ok_or("unsupported recipient for escape grant")?,
    };
    let exiles = take(&mut rule, "AddKeyword")?
        .strip_prefix("Escape:CardManaCost ExileFromGrave<")
        .and_then(|value| value.strip_suffix("/Card.Other/other>"))
        .and_then(|count| count.parse().ok())
        .ok_or("unsupported granted escape cost")?;
    let command_zone = match rule.remove("EffectZone") {
        None | Some("Battlefield") => false,
        Some("Command") => true,
        _ => return Err("unsupported escape grant zone".into()),
    };
    rule.remove("Description");
    done(&rule)?;
    Ok(crate::game::EscapeGrant {
        kind,
        exiles,
        command_zone,
    })
}

pub(crate) fn grant_blitz(line: &str) -> Result<u32, String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "Continuous")?;
    expect(&mut f, "Affected", "Creature.YouCtrl+wasCast")?;
    expect(&mut f, "AffectedZone", "Stack")?;
    let min = take(&mut f, "AddKeyword")?
        .strip_prefix("Blitz:CardManaCost:Spell.Creature+cmcGE")
        .ok_or("unsupported granted blitz cost")?
        .parse()
        .map_err(|_| "invalid blitz threshold")?;
    f.remove("Description");
    done(&f)?;
    Ok(min)
}
pub(crate) fn graveyard_blitz(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("Affected", "Card.Self"),
        ("MayPlay", "True"),
        ("ValidSA", "Spell.Blitz"),
        ("AffectedZone", "Graveyard"),
        ("EffectZone", "Graveyard"),
    ] {
        expect(&mut f, key, value)?;
    }
    f.remove("Description");
    done(&f)
}

pub(crate) fn prepared_entry(action: &str) -> Result<(), String> {
    let mut a = fields(action)?;
    expect(&mut a, "DB", "AlterAttribute")?;
    expect(&mut a, "Attributes", "Prepared")?;
    a.remove("SpellDescription");
    done(&a)
}

pub(crate) fn prepare_attack(
    trigger: &str,
    action: &str,
) -> Result<crate::game::prepared::Attack, String> {
    use crate::game::prepared::Attack;
    let mut t = fields(trigger)?;
    expect(&mut t, "Mode", "Attacks")?;
    expect(&mut t, "ValidCard", "Card.Self")?;
    if t.contains_key("TriggerZones") {
        expect(&mut t, "TriggerZones", "Battlefield")?;
    }
    take(&mut t, "Execute")?;
    t.remove("TriggerDescription");
    let rule = if t.contains_key("IsPresent") {
        expect(&mut t, "IsPresent", "Land.YouCtrl")?;
        let count = take(&mut t, "PresentCompare")?
            .strip_prefix("GE")
            .ok_or("unsupported prepare condition")?
            .parse()
            .map_err(|_| "invalid prepare land count")?;
        prepared_entry(action)?;
        Attack::Lands(count)
    } else if crate::ability::field(action, "AB").is_some() {
        let mut a = fields(action)?;
        expect(&mut a, "AB", "AlterAttribute")?;
        expect(&mut a, "Attributes", "Prepared")?;
        let count = take(&mut a, "Cost")?
            .strip_prefix("ExileFromGrave<")
            .and_then(|s| s.strip_suffix("/Card>"))
            .ok_or("unsupported prepare cost")?
            .parse()
            .map_err(|_| "invalid prepare graveyard count")?;
        done(&a)?;
        Attack::ExileGraveyard(count)
    } else {
        prepared_entry(action)?;
        Attack::Always
    };
    done(&t)?;
    Ok(rule)
}

pub(crate) fn graveyard_spell_copies(
    trigger: &str,
    vars: &HashMap<&str, &str>,
) -> Result<u16, String> {
    let mut clause = fields(trigger)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Any"),
        ("Destination", "Battlefield"),
        ("ValidCard", "Card.Self+wasCastByYou"),
    ] {
        expect(&mut clause, key, value)?;
    }
    let linked = |key: &str| fields(vars.get(key).ok_or("missing graveyard spell copy clause")?);
    let mut next = take(&mut clause, "Execute")?;
    done(&clause)?;
    for (i, kind) in crate::game::graveyard_spell_copies::CARD_TYPES
        .into_iter()
        .enumerate()
    {
        let mut action = linked(next)?;
        let filter = if matches!(kind, "Instant" | "Sorcery") {
            format!("{kind}.YouOwn")
        } else {
            format!("{kind}.nonLand+YouOwn")
        };
        for (key, value) in [
            ("DB", "Pump"),
            ("TargetMin", "0"),
            ("TargetMax", "1"),
            ("TgtZone", "Graveyard"),
            ("ValidTgts", filter.as_str()),
        ] {
            expect(&mut action, key, value)?;
        }
        if i > 0 {
            expect(&mut action, "TargetUnique", "True")?;
        }
        action.remove("ValidTgtsDesc");
        next = take(&mut action, "SubAbility")?;
        done(&action)?;
    }
    let mut exile = linked(next)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Exile"),
        ("Defined", "Targeted"),
        ("RememberChanged", "True"),
    ] {
        expect(&mut exile, key, value)?;
    }
    let mut play = linked(take(&mut exile, "SubAbility")?)?;
    done(&exile)?;
    for (key, value) in [
        ("DB", "Play"),
        ("Valid", "Card.nonLand+IsRemembered"),
        ("ValidZone", "Exile"),
        ("Amount", "All"),
        ("WithoutManaCost", "True"),
        ("ValidSA", "Spell"),
        ("Optional", "True"),
        ("CopyCard", "True"),
    ] {
        expect(&mut play, key, value)?;
    }
    let limit = take(&mut play, "WithTotalCMC")?
        .parse()
        .map_err(|_| "invalid spell copy mana value limit")?;
    let mut cleanup = linked(take(&mut play, "SubAbility")?)?;
    done(&play)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    Ok(limit)
}

pub(crate) fn behold_exile(script: &str) -> Result<&str, String> {
    let mut clause = fields(script)?;
    for (key, value) in [
        ("Mode", "RaiseCost"),
        ("ValidCard", "Card.Self"),
        ("Activator", "You"),
        ("Type", "Spell"),
        ("EffectZone", "All"),
    ] {
        expect(&mut clause, key, value)?;
    }
    let kind = take(&mut clause, "Cost")?
        .strip_prefix("BeholdExile<1/")
        .and_then(|v| v.strip_suffix('>'))
        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphabetic()))
        .ok_or("unsupported behold cost")?;
    clause.remove("Description");
    done(&clause)?;
    Ok(kind)
}

pub(crate) fn behold_return(script: &str, vars: &HashMap<&str, &str>) -> Result<(), String> {
    let mut trigger = fields(script)?;
    for (key, value) in [
        ("Mode", "ChangesZone"),
        ("Origin", "Battlefield"),
        ("Destination", "Any"),
        ("ValidCard", "Card.Self"),
    ] {
        expect(&mut trigger, key, value)?;
    }
    let mut action = fields(
        vars.get(take(&mut trigger, "Execute")?)
            .ok_or("missing exile return")?,
    )?;
    done(&trigger)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Defined", "ExiledWith"),
        ("Origin", "Exile"),
        ("Destination", "Hand"),
    ] {
        expect(&mut action, key, value)?;
    }
    done(&action)
}

pub(crate) fn blight_activation(
    script: &str,
) -> Result<crate::game::player_ability::Ability, String> {
    use crate::game::player_ability::{Ability, Effect};
    let mut f = fields(script)?;
    for (key, value) in [
        ("AB", "Blight"),
        ("SorcerySpeed", "True"),
        ("ValidTgts", "Opponent"),
    ] {
        expect(&mut f, key, value)?;
    }
    let cost = take(&mut f, "Cost")?
        .strip_prefix("PayLife<")
        .and_then(|v| v.strip_suffix('>'))
        .ok_or("unsupported blight cost")?;
    let (life, counters) = cost
        .split_once("> Blight<")
        .ok_or("missing blight payment")?;
    let life = life.parse().map_err(|_| "invalid life cost")?;
    let counters = counters.parse().map_err(|_| "invalid blight cost")?;
    let amount = take(&mut f, "Num")?
        .parse()
        .map_err(|_| "invalid blight amount")?;
    done(&f)?;
    Ok(Ability {
        mana: crate::mana::ManaCost::ZERO,
        effect: Effect::Blight(amount),
        own_turn: true,
        opponent_only: true,
        blight_cost: Some((life, counters)),
    })
}

pub(crate) fn mutate_trigger<'a>(
    trigger: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<crate::game::mutate::Trigger<'a>, String> {
    use crate::game::mutate::Trigger;
    let mut t = fields(trigger)?;
    expect(&mut t, "Mode", "Mutates")?;
    expect(&mut t, "ValidCard", "Card.Self")?;
    let mut a = fields(
        vars.get(take(&mut t, "Execute")?)
            .ok_or("missing mutate action")?,
    )?;
    if t.contains_key("TriggerZones") {
        expect(&mut t, "TriggerZones", "Battlefield")?;
    }
    done(&t)?;
    let rule = match take(&mut a, "DB")? {
        "Destroy" => {
            a.remove("TgtPrompt");
            Trigger::Destroy(board_ability::filter(take(&mut a, "ValidTgts")?)?)
        }
        "Token" => Trigger::Tokens(token_effect(&mut a, vars)?),
        "ChangeZone" if a.get("Origin") == Some(&"Library") => {
            for (key, value) in [
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land.Basic"),
                ("Tapped", "True"),
            ] {
                expect(&mut a, key, value)?;
            }
            a.remove("ChangeTypeDesc");
            Trigger::FetchBasicTapped
        }
        "LoseLife" if a.get("Defined") == Some(&"Opponent") => {
            expect(&mut a, "Defined", "Opponent")?;
            let n = take(&mut a, "LifeAmount")?;
            if vars.get(n) != Some(&"Count$TimesMutated") {
                return Err("unsupported mutate life amount".into());
            }
            let mut gain = fields(
                vars.get(take(&mut a, "SubAbility")?)
                    .ok_or("missing mutate life gain")?,
            )?;
            expect(&mut gain, "DB", "GainLife")?;
            expect(&mut gain, "Defined", "You")?;
            expect(&mut gain, "LifeAmount", n)?;
            done(&gain)?;
            Trigger::DrainForMutations
        }
        "Draw" => {
            if a.contains_key("Defined") {
                expect(&mut a, "Defined", "You")?;
            }
            Trigger::Draw(
                a.remove("NumCards")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "invalid mutate draw count")?,
            )
        }
        "GainLife" => {
            expect(&mut a, "Defined", "You")?;
            Trigger::GainLife(
                take(&mut a, "LifeAmount")?
                    .parse()
                    .map_err(|_| "invalid mutate life gain")?,
            )
        }
        "PutCounter" => {
            expect(&mut a, "Defined", "TriggeredCardLKICopy")?;
            expect(&mut a, "CounterType", "P1P1")?;
            Trigger::PutCounters(
                take(&mut a, "CounterNum")?
                    .parse()
                    .map_err(|_| "invalid mutate counter count")?,
            )
        }
        "Sacrifice" => {
            expect(&mut a, "Defined", "Opponent")?;
            expect(&mut a, "SacValid", "Creature")?;
            Trigger::SacrificeCreature
        }
        op => return Err(format!("unsupported mutation effect {op}")),
    };
    done(&a)?;
    Ok(rule)
}
