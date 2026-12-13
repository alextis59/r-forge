use super::{done, expect, fields, take};
use crate::game::{Effect, cast_restriction::ChoiceKind};
use std::collections::HashMap;

pub(super) fn choice(line: &str) -> Result<Option<ChoiceKind>, String> {
    let mut f = fields(line)?;
    let kind = match f.get("DB").copied() {
        Some("ChooseColor") => match f.remove("AILogic") {
            None | Some("MostProminentInHumanDeck") => ChoiceKind::Color,
            Some("MostProminentInComputerDeck") => ChoiceKind::ControllerDeckColor,
            _ => return Err("unsupported color choice policy".into()),
        },
        Some("NameCard") if f.get("AILogic") == Some(&"PithingNeedle") => {
            f.remove("AILogic");
            ChoiceKind::ActivationName
        }
        Some("NameCard") => {
            expect(&mut f, "ValidCards", "Card.nonLand")?;
            f.remove("ValidDescription");
            ChoiceKind::NonlandName
        }
        Some("ChooseType") if f.get("Type") == Some(&"Creature") => {
            let kind = creature_type_policy(f.remove("AILogic"))?;
            f.remove("Type");
            f.entry("Defined").or_insert("You");
            kind
        }
        _ => return Ok(None),
    };
    f.remove("DB");
    expect(&mut f, "Defined", "You")?;
    done(&f)?;
    Ok(Some(kind))
}

pub(super) fn creature_type_policy(policy: Option<&str>) -> Result<ChoiceKind, String> {
    Ok(match policy {
        None | Some("MostProminentInComputerDeckNonToken") => ChoiceKind::ControllerCreatureType,
        Some("MostProminentInComputerDeck") => ChoiceKind::ControllerCreatureTypeWithTokens,
        Some("MostProminentComputerControls") => ChoiceKind::ControllerBattlefieldCreatureType,
        Some("MostProminentOppControls") => ChoiceKind::OpponentBattlefieldCreatureType,
        Some("MostProminentInComputerGraveyard") => ChoiceKind::ControllerGraveyardCreatureType,
        _ => return Err("unsupported creature type choice policy".into()),
    })
}

pub(crate) fn add_chosen_creature_type(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "Continuous")?;
    expect(&mut f, "AffectedDefined", "Self")?;
    expect(&mut f, "AddType", "ChosenType")?;
    f.remove("Description");
    done(&f)
}

pub(crate) fn entry(rule: &str, vars: &HashMap<&str, &str>) -> Result<Option<ChoiceKind>, String> {
    let Some(key) = rule.strip_prefix("ETBReplacement:Other:") else {
        return Ok(None);
    };
    match vars.get(key) {
        Some(line)
            if crate::ability::field(line, "DB") == Some("ChoosePlayer")
                && crate::ability::field(line, "SubAbility")
                    .and_then(|next| vars.get(next))
                    .is_some_and(|next| {
                        crate::ability::field(next, "DB") == Some("RevealHand")
                    }) =>
        {
            look_and_name(line, vars).map(Some)
        }
        Some(line) => choice(line),
        None => Ok(None),
    }
}

pub(crate) fn mana_color_entry(line: &str) -> Result<Option<ChoiceKind>, String> {
    if crate::ability::field(line, "DB") != Some("ChooseColor") {
        return Ok(None);
    }
    let mut f = fields(line)?;
    expect(&mut f, "DB", "ChooseColor")?;
    expect(&mut f, "Defined", "You")?;
    if let Some(policy) = f.remove("AILogic")
        && policy != "MostProminentInComputerDeck"
    {
        return Err("unsupported mana color choice policy".into());
    }
    let mut allowed = crate::mana::COLORS;
    if let Some(excluded) = f.remove("Exclude") {
        for color in excluded.split(',') {
            let bit = match color {
                "white" => 1,
                "blue" => 2,
                "black" => 4,
                "red" => 8,
                "green" => 16,
                _ => return Err("unsupported excluded mana color".into()),
            };
            allowed &= !bit;
        }
    }
    done(&f)?;
    if allowed == 0 {
        return Err("no mana color can be chosen".into());
    }
    Ok(Some(ChoiceKind::ManaColor { allowed }))
}

fn look_and_name(line: &str, vars: &HashMap<&str, &str>) -> Result<ChoiceKind, String> {
    let next = |f: &mut HashMap<&str, &str>| -> Result<_, String> {
        let key = take(f, "SubAbility")?;
        done(f)?;
        fields(vars.get(key).ok_or("missing hand lookup action")?)
    };
    let mut choose = fields(line)?;
    expect(&mut choose, "DB", "ChoosePlayer")?;
    expect(&mut choose, "Defined", "You")?;
    expect(&mut choose, "Choices", "Player.Opponent")?;
    choose.remove("ChoiceTitle");
    let mut reveal = next(&mut choose)?;
    expect(&mut reveal, "DB", "RevealHand")?;
    expect(&mut reveal, "Defined", "ChosenPlayer")?;
    expect(&mut reveal, "Look", "True")?;
    let mut name = next(&mut reveal)?;
    expect(&mut name, "DB", "NameCard")?;
    expect(&mut name, "Defined", "You")?;
    let kind = match name.remove("AILogic") {
        Some("SorcerousSpyglass") => ChoiceKind::LookAndName,
        None => ChoiceKind::LookAndNameDefault,
        _ => return Err("unsupported name choice policy after looking at a hand".into()),
    };
    let mut cleanup = next(&mut name)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearChosenPlayer", "True")?;
    done(&cleanup)?;
    Ok(kind)
}

pub(crate) fn flash_for_owned_creatures(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    for (key, value) in [
        ("Mode", "Continuous"),
        ("Affected", "Creature.YouOwn+!token"),
        ("AffectedZone", "Hand,Graveyard,Exile,Library,Command,Stack"),
        ("AddKeyword", "Flash"),
    ] {
        expect(&mut f, key, value)?;
    }
    f.remove("Description");
    done(&f)
}

pub(super) fn rule(
    mut f: HashMap<&str, &str>,
) -> Result<crate::game::cast_restriction::Rule, String> {
    use crate::game::cast_restriction::{Caster, Origin, Rule, Spells};
    let mut origin = match f.remove("Origin") {
        None => Origin::Any,
        Some("Hand") => Origin::Hand,
        Some("Graveyard") => Origin::Graveyard,
        Some("Graveyard,Library") => Origin::GraveyardOrLibrary,
        _ => return Err("unsupported cast origin".into()),
    };
    let spells = match f.remove("ValidCard").unwrap_or("Card") {
        "Card" => Spells::All,
        "Creature" => Spells::Creatures,
        "Instant" => Spells::Instant,
        "Card.nonCreature" => Spells::Noncreature,
        "Card.nonArtifact" => Spells::Nonartifact,
        "Card.NamedCard" | "Card.NamedCard+nonLand" => Spells::ChosenName,
        "Card.ChosenColor" => Spells::ChosenColor,
        "Card.!wasCastFromTheirHand" if origin == Origin::Any => {
            origin = Origin::OutsideHand;
            Spells::All
        }
        s if let Some(maximum) = s.strip_prefix("Card.cmcLE") => Spells::AtMost(
            maximum
                .parse()
                .map_err(|_| "invalid mana value restriction")?,
        ),
        "Card.nonCreature+hasXCost" => Spells::NoncreatureWithX,
        s if s.starts_with("Card.nonCreature+cmcGE") => Spells::NoncreatureAtLeast(
            s["Card.nonCreature+cmcGE".len()..]
                .parse()
                .map_err(|_| "invalid mana value restriction")?,
        ),
        _ => return Err("unsupported restricted spell".into()),
    };
    let caster = match f.remove("Caster").unwrap_or("Player") {
        "Player" => Caster::Anyone,
        "Opponent" | "Player.Opponent" => Caster::Opponent,
        "You" => Caster::You,
        "Player.!Active" => Caster::Nonactive,
        "You.!Active" => Caster::YouOutsideYourTurn,
        _ => return Err("unsupported caster requirement".into()),
    };
    let turn_limit = f
        .remove("NumLimitEachTurn")
        .map(str::parse::<u16>)
        .transpose()
        .map_err(|_| "invalid spell count limit")?;
    if turn_limit.is_some()
        && !matches!(
            spells,
            Spells::All | Spells::Noncreature | Spells::Nonartifact
        )
    {
        return Err("unsupported spell count filter".into());
    }
    let mut flag = |key, expected| -> Result<bool, String> {
        match f.remove(key) {
            None => Ok(false),
            Some(v) if v == expected => Ok(true),
            _ => Err(format!("unsupported {key} in casting restriction")),
        }
    };
    let controller_turn = flag("Condition", "PlayerTurn")?;
    let combat = flag("Phases", "BeginCombat->EndCombat")?;
    let outside_sorcery_timing = flag("OnlySorcerySpeed", "True")?;
    flag("Secondary", "True")?;
    flag("EffectZone", "Battlefield")?;
    done(&f)?;
    Ok(Rule {
        spells,
        caster,
        origin,
        controller_turn,
        combat,
        outside_sorcery_timing,
        turn_limit,
    })
}

pub(super) fn temporary<'a>(
    mut f: HashMap<&str, &str>,
    next: Option<&str>,
    vars: &HashMap<&str, &str>,
) -> Result<Vec<Effect<'a>>, String> {
    let key = take(&mut f, "StaticAbilities")?;
    let mut rule = fields(vars.get(key).ok_or("missing cast restriction")?)?;
    expect(&mut rule, "Mode", "CantBeCast")?;
    expect(&mut rule, "ValidCard", "Card")?;
    let targeted = match take(&mut rule, "Caster")? {
        "Player.IsRemembered" => {
            expect(&mut f, "ValidTgts", "Player")?;
            expect(&mut f, "RememberObjects", "Targeted")?;
            true
        }
        "Opponent" => false,
        _ => return Err("unsupported restricted player".into()),
    };
    rule.remove("Description");
    done(&rule)?;
    f.remove("Name");
    f.remove("IsCurse");
    f.remove("AILogic");
    done(&f)?;
    let mut effects = vec![Effect::PreventCasting { targeted }];
    if let Some(key) = next {
        let mut linked = fields(vars.get(key).ok_or("missing kicked effect")?)?;
        expect(&mut linked, "DB", "Effect")?;
        expect(&mut linked, "Condition", "Kicked")?;
        let key = take(&mut linked, "StaticAbilities")?;
        linked.remove("Name");
        linked.remove("IsCurse");
        done(&linked)?;
        let mut rule = fields(vars.get(key).ok_or("missing attack restriction")?)?;
        expect(&mut rule, "Mode", "CantAttack")?;
        expect(&mut rule, "ValidCard", "Creature")?;
        rule.remove("Description");
        done(&rule)?;
        effects.push(Effect::PreventAttacksIfKicked);
    }
    Ok(effects)
}
