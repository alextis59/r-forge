//! Identify activated mana abilities from the cost and the linked effects of a single card face.
use super::{field, front, svar};

fn mentions_library(zones: &str) -> bool {
    zones == "All"
        || zones
            .split([',', ' '])
            .any(|z| z.eq_ignore_ascii_case("Library"))
}

/// Forge asks what the effect can do as scripted, independent of replacements on this board.
pub fn effect_moves_library(api: &str, ability: &str) -> bool {
    let zone = |key| field(ability, key).is_some_and(mentions_library);
    match api {
        "Draw" | "Mill" | "Surveil" | "Dig" | "DigUntil" | "Discover" | "Learn" | "Explore"
        | "Seek" | "Heist" | "Connive" => true,
        "Manifest" | "ManifestDread" | "Cloak" => {
            field(ability, "ChoiceZone").is_none_or(mentions_library)
        }
        "ChangeZone" | "ChangeZoneAll" => zone("Origin") || zone("Destination"),
        "Play" => zone("ValidZone"),
        _ => false,
    }
}
pub(crate) fn cost_parts(cost: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0;
    cost.split(move |ch: char| match ch {
        '<' => {
            depth += 1;
            false
        }
        '>' => {
            depth = (depth - 1).max(0);
            false
        }
        _ => depth == 0 && ch.is_whitespace(),
    })
    .filter(|part| !part.is_empty())
}

pub fn cost_moves_library(cost: &str) -> bool {
    cost_parts(cost)
        .filter_map(|part| part.split_once('<'))
        .any(|(op, _)| {
            matches!(
                op,
                "Mill"
                    | "Draw"
                    | "ExileFromTop"
                    | "PutCardToLibFromHand"
                    | "PutCardToLibFromGrave"
                    | "PutCardToLibFromSameGrave"
                    | "PutCardToLibFromBattlefield"
            )
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActivatedMana<'a> {
    /// The printed ability, or the basic land subtype that supplies an intrinsic activation.
    pub source: &'a str,
    pub adds_mana: bool,
    pub is_mana_ability: bool,
}
impl<'a> ActivatedMana<'a> {
    pub(crate) fn read(script: &'a str, root: &'a str) -> Result<Self, &'static str> {
        let mut api = field(root, "AB").ok_or("expected activated ability")?;
        let mut line = root;
        let mut adds_mana = false;
        let mut eligible = field(root, "ValidTgts").is_none()
            && field(root, "Planeswalker").is_none()
            && !field(root, "Cost").is_some_and(cost_moves_library);
        let mut seen = Vec::new();
        loop {
            adds_mana |= matches!(api, "Mana" | "ManaReflected");
            eligible &= !effect_moves_library(api, line);
            let Some(key) = field(line, "SubAbility") else {
                break;
            };
            if seen.contains(&key) {
                return Err("cyclic activated subability");
            }
            seen.push(key);
            line = svar(script, key).ok_or("missing activated subability")?;
            api = field(line, "DB").ok_or("expected a linked effect")?;
        }
        Ok(Self {
            source: root,
            adds_mana,
            is_mana_ability: adds_mana && eligible,
        })
    }
}
/// Inspect all printed activated abilities on the front face, including intrinsic land mana.
pub fn activated_abilities(script: &str) -> Result<Vec<ActivatedMana<'_>>, &'static str> {
    let mut out = Vec::new();
    for line in front(script) {
        if let Some(root) = line.strip_prefix("A:")
            && field(root, "AB").is_some()
        {
            out.push(ActivatedMana::read(script, root)?);
        }
        if let Some(types) = line.strip_prefix("Types:")
            && types.split_whitespace().any(|x| x == "Land")
        {
            for ty in types
                .split_whitespace()
                .filter(|s| matches!(*s, "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"))
            {
                out.push(ActivatedMana {
                    source: ty,
                    adds_mana: true,
                    is_mana_ability: true,
                });
            }
        }
    }
    Ok(out)
}

/// Activations available during mana payment, excluding abilities that must first resolve on the stack.
pub fn mana_abilities(script: &str) -> Result<Vec<ActivatedMana<'_>>, &'static str> {
    let mut abilities = activated_abilities(script)?;
    abilities.retain(|a| a.is_mana_ability);
    Ok(abilities)
}
