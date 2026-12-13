//! Forge's AI mana projection for tap sources, including Signets and filter lands.
//! Colors here describe alternatives across activations, not a simultaneous payment.
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct ManaAbility {
    taps: bool,
    cost: u16,
    required: Vec<u8>,
    output: u16,
    units: Vec<u8>,
    colors: u8,
}
impl ManaAbility {
    pub fn is_converter(&self) -> bool {
        self.cost > 0
    }
}
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub tapped: bool,
    pub hand_exile_mana: Option<u8>,
    pub abilities: Vec<ManaAbility>,
}

fn color(symbol: char) -> Result<u8, String> {
    match symbol {
        'W' => Ok(1),
        'U' => Ok(2),
        'B' => Ok(4),
        'R' => Ok(8),
        'G' => Ok(16),
        'C' => Ok(0),
        _ => Err(format!("unknown mana symbol {symbol}")),
    }
}
fn colors(s: &str) -> Result<u8, String> {
    s.chars().try_fold(0, |mask, c| Ok(mask | color(c)?))
}

impl Source {
    pub fn colors(&self) -> u8 {
        self.abilities.iter().fold(0, |mask, a| mask | a.colors)
    }
    /// A dual offers one choice, while a simultaneous W U output supplies two distinct units.
    pub fn free_units(&self, summoning_sick: bool) -> Vec<crate::land_planner::Source> {
        let free = self
            .abilities
            .iter()
            .filter(|a| !a.is_converter())
            .collect::<Vec<_>>();
        let from = u8::from((self.tapped || summoning_sick) && free.iter().all(|a| a.taps));
        let masks = match free.as_slice() {
            [] => vec![],
            [single] => single.units.clone(),
            _ => vec![
                free.iter()
                    .flat_map(|a| &a.units)
                    .fold(0, |acc, mask| acc | mask),
            ],
        };
        masks
            .into_iter()
            .map(|colors| crate::land_planner::Source { colors, from })
            .collect()
    }
    /// Read only the mana-source projection of a Forge card script.
    pub fn parse(script: &str) -> Result<Self, String> {
        Self::parse_with_commander_identity(script, 0)
    }

    pub fn parse_with_commander_identity(
        script: &str,
        commander_identity: u8,
    ) -> Result<Self, String> {
        Self::parse_on_board(script, commander_identity, None)
    }

    pub(crate) fn parse_on_board(
        script: &str,
        commander_identity: u8,
        host: Option<(&crate::game::Player, &crate::game::Card)>,
    ) -> Result<Self, String> {
        let board = host.map(|(p, _)| p);
        let mut source = Self::default();
        for line in crate::ability::front(script) {
            if let Some(types) = line.strip_prefix("Types:") {
                for subtype in types.split_whitespace() {
                    let mask = match subtype {
                        "Plains" => 1,
                        "Island" => 2,
                        "Swamp" => 4,
                        "Mountain" => 8,
                        "Forest" => 16,
                        _ => continue,
                    };
                    source.abilities.push(ManaAbility {
                        taps: true,
                        cost: 0,
                        required: vec![],
                        output: 1,
                        units: vec![mask],
                        colors: mask,
                    });
                }
            }
            let Some(ability) = line.strip_prefix("A:") else {
                continue;
            };
            let mut fields = BTreeMap::new();
            for chunk in ability.split('|') {
                let (k, v) = chunk
                    .trim()
                    .split_once('$')
                    .ok_or("malformed ability field")?;
                fields.insert(k.trim(), v.trim());
            }
            if matches!(fields.get("AB"), Some(&"Mana" | &"ManaReflected"))
                && !crate::ability::mana::ActivatedMana::read(script, ability)?.is_mana_ability
            {
                continue;
            }
            if fields.get("AB") == Some(&"Mana")
                && let Some(filter) = crate::spell_script::storage_mana(ability, script)?
            {
                let amount = host
                    .and_then(|(p, card)| {
                        let id = card.game_id?;
                        p.battlefield.iter().find(|b| b.card.game_id == Some(id))
                    })
                    .map_or(0, |b| b.storage_counters);
                if amount != 0 {
                    let colors = filter.output.colors() & 31;
                    source.abilities.push(ManaAbility {
                        taps: filter.taps(),
                        cost: filter.fee.remaining() as u16,
                        required: Vec::new(),
                        output: amount,
                        units: vec![colors; usize::from(amount)],
                        colors,
                    });
                }
                continue;
            }
            if fields.get("AB") == Some(&"ManaReflected")
                || crate::spell_script::is_artifact_reveal_mana(ability)
                || fields.get("AB") == Some(&"Mana")
                    && (fields
                        .get("IsPresent")
                        .is_some_and(|present| *present != "Artifact.YouCtrl")
                        || fields.contains_key("ConditionCheckSVar")
                        || fields
                            .get("Amount")
                            .is_some_and(|v| v.parse::<u16>().is_err())
                            && script.contains(":Count$UrzaLands.")
                        || fields.get("Produced") == Some(&"Combo ColorIdentity"))
            {
                let mode = crate::spell_script::dynamic_mana(ability, |key| {
                    script
                        .lines()
                        .filter_map(|line| line.strip_prefix("SVar:")?.split_once(':'))
                        .find_map(|(k, v)| (k == key).then_some(v))
                })?;
                // A hand has no opposing battlefield. Count only known output in the projection.
                let (mask, amount) = match mode {
                    crate::mana::DynamicMana::RevealHandArtifacts => {
                        (0, board.map_or(0, |p| p.artifact_reveal_mana(None).amount))
                    }
                    crate::mana::DynamicMana::ImprintedColors => {
                        let mask = host
                            .and_then(|(p, card)| p.effective_mana(card))
                            .map_or(0, |a| a.colors);
                        (mask, u16::from(mask != 0))
                    }
                    crate::mana::DynamicMana::ControlledLandTypes { required, colors } => {
                        if board.is_some_and(|p| !p.controls_land_type(required)) {
                            continue;
                        }
                        (colors, 1)
                    }
                    crate::mana::DynamicMana::CommanderIdentity => (
                        commander_identity & 31,
                        u16::from(commander_identity & 31 != 0),
                    ),
                    crate::mana::DynamicMana::OpposingLandColors
                    | crate::mana::DynamicMana::ControlledLandManaTypes => {
                        let mask = board.map_or(0, |p| {
                            if mode == crate::mana::DynamicMana::OpposingLandColors {
                                p.opposing_land_colors
                            } else {
                                p.controlled_land_mana_types
                            }
                        });
                        (mask & 31, u16::from(mask != 0))
                    }
                    crate::mana::DynamicMana::LandDrop { before, after } => (before | after, 1),
                    crate::mana::DynamicMana::UrzaLands { incomplete, .. } => (0, incomplete),
                };
                source.abilities.push(ManaAbility {
                    taps: true,
                    cost: 0,
                    required: vec![],
                    output: amount,
                    units: vec![mask; usize::from(amount)],
                    colors: mask & 31,
                });
                continue;
            }
            match fields.get("AB").copied() {
                Some("Mana") => {}
                _ => continue,
            }
            if fields
                .get("Cost")
                .is_some_and(|cost| cost.ends_with(" Q") || cost.starts_with("tapXType<"))
            {
                // These sources need a tapped host or an eligible permanent to pay their cost.
                crate::spell_script::mana_ability(ability, script)?;
                continue;
            }
            if fields.get("AILogic") == Some(&"BlackLotus") {
                crate::spell_script::mana_ability(ability, script)?;
                fields.remove("AILogic");
            }
            if fields.get("Cost") == Some(&"ExileFromHand<1/CARDNAME>") {
                let crate::spell_script::CompiledMana::ExileFromHand(color) =
                    crate::spell_script::mana_ability(ability, script)?
                else {
                    return Err("invalid hand-exile mana ability".into());
                };
                if source.hand_exile_mana.replace(color).is_some() {
                    return Err("multiple hand-exile mana abilities".into());
                }
                continue;
            }
            // The opening-hand projection records production. The game enforces priority and hand costs.
            let hand_cost = fields.get("Cost") == Some(&"Sac<1/CARDNAME> Discard<0/Hand>")
                && fields.get("InstantSpeed") == Some(&"True");
            if hand_cost {
                fields.remove("InstantSpeed");
            }
            // The profile describes production across uses. Actual payments validate
            // the spending rule and the chosen type against the spell on the stack.
            if fields.contains_key("RestrictValid") {
                crate::spell_script::mana_ability(ability, script)?;
                fields.remove("RestrictValid");
                fields.remove("AddsNoCounter");
            }
            // Validate linked effects before projecting only the mana they produce.
            if fields.contains_key("SubAbility") {
                crate::spell_script::mana_ability(ability, script)?;
                fields.remove("SubAbility");
                fields.remove("AILogic");
            }
            let exert_cost = fields
                .get("Cost")
                .and_then(|cost| crate::spell_script::mana_exert_cost(cost));
            if fields.contains_key("AddsKeywords") || exert_cost.is_some() {
                crate::spell_script::mana_ability(ability, script)?;
                fields.remove("AddsKeywords");
                fields.remove("AddsKeywordsValid");
                fields.remove("AddsKeywordsUntil");
                if let Some(cost) = exert_cost {
                    fields.insert("Cost", cost);
                }
            }
            if fields.get("IsPresent") == Some(&"Artifact.YouCtrl")
                || fields.get("Activation") == Some(&"Metalcraft")
            {
                let crate::spell_script::CompiledMana::Simple(mana) =
                    crate::spell_script::mana_ability(ability, script)?
                else {
                    return Err("invalid artifact-dependent mana ability".into());
                };
                if board.is_none_or(|player| {
                    player
                        .battlefield
                        .iter()
                        .filter(|body| body.card.has_type("Artifact"))
                        .take(usize::from(mana.required_artifacts))
                        .count()
                        < usize::from(mana.required_artifacts)
                }) {
                    continue;
                }
                fields.remove("IsPresent");
                fields.remove("Activation");
                fields.remove("PrecostDesc");
            }
            for key in fields.keys() {
                if !["AB", "Cost", "Produced", "Amount", "SpellDescription"].contains(key) {
                    return Err(format!("unsupported mana ability field {key}"));
                }
            }
            let mut total = 0u16;
            let mut required = Vec::new();
            let mut taps = false;
            let mut sacrifice = false;
            let mut counter_cost = None;
            let cost = fields.get("Cost").ok_or("missing activation cost")?;
            for token in crate::ability::mana::cost_parts(cost) {
                // The color-production projection records the mana fee alone. The spell
                // compiler validates additional costs separately before a card can enter a duel.
                if token
                    .strip_prefix("PayLife<")
                    .and_then(|v| v.strip_suffix('>'))
                    .is_some_and(|v| v.parse::<u16>().is_ok())
                {
                    continue;
                }
                if token == "Discard<0/Hand>" && hand_cost || token == "tapXType<1/Creature>" {
                    continue;
                }
                if matches!(token, "Sac<1/Creature>" | "Sac<1/Artifact>") {
                    // Its output depends on the permanents on the battlefield.
                    sacrifice = true;
                    continue;
                }
                if matches!(
                    token,
                    "Sac<1/CARDNAME>"
                        | "Sac<1/CARDNAME/this token>"
                        | "Sac<1/CARDNAME/this creature>"
                ) {
                    sacrifice = true;
                    continue;
                }
                if token == "T" {
                    taps = true;
                    continue;
                }
                if let Some(cost) = crate::spell_script::mana_counter_cost(token) {
                    if counter_cost.replace(cost).is_some() {
                        return Err("multiple mana counter costs".into());
                    }
                    continue;
                }
                let count = if let Ok(amount) = token.parse::<u16>() {
                    amount
                } else {
                    let mask = colors(token)?;
                    if token.contains('C') {
                        return Err(
                            "colorless activation costs require a separate colorless pool".into(),
                        );
                    }
                    required.push(mask);
                    1
                };
                total = total.checked_add(count).ok_or("activation cost overflow")?;
            }
            if !taps && !sacrifice && counter_cost.is_none() {
                return Err("expected tap, sacrifice, or counter cost".into());
            }
            if let Some(cost) = counter_cost
                && let Some((player, card)) = host
                && let Some(id) = card.game_id
                && player
                    .battlefield
                    .iter()
                    .any(|b| b.card.game_id == Some(id) && b.counter_count(cost.kind) < cost.amount)
            {
                continue;
            }
            if fields
                .get("Amount")
                .is_some_and(|s| s.parse::<u16>().is_err())
                && let Some(filter) = crate::spell_script::counted_mana(ability, script)?
            {
                let counted = filter.counted.as_ref().unwrap();
                // Only the source itself is guaranteed in the opening-hand projection.
                let amount = board
                    .map_or_else(
                        || usize::from(counted.counts_printed_host(script)),
                        |p| {
                            let host = p.battlefield.iter().find(|b| b.card.script == script);
                            p.battlefield
                                .iter()
                                .filter(|b| {
                                    counted.counts_body(b, host.is_some_and(|h| h.id == b.id))
                                })
                                .count()
                        },
                    )
                    .min(usize::from(u16::MAX)) as u16;
                let mask = filter.output.colors();
                source.abilities.push(ManaAbility {
                    taps,
                    cost: total,
                    required,
                    colors: if amount == 0 { 0 } else { mask & 31 },
                    output: amount,
                    units: vec![mask; usize::from(amount)],
                });
                continue;
            }
            let production = fields.get("Produced").ok_or("missing production")?;
            if let Some(fixed) = crate::mana::chosen_color_production(production) {
                use crate::game::cast_restriction::ChoiceKind;
                let action = crate::ability::front(script)
                    .filter_map(|line| line.strip_prefix("K:ETBReplacement:Other:"))
                    .find_map(|key| crate::ability::svar(script, key))
                    .ok_or("missing mana color choice")?;
                let Some(ChoiceKind::ManaColor { allowed }) =
                    crate::spell_script::cast_restriction::mana_color_entry(action)?
                else {
                    return Err("unsupported mana color entry".into());
                };
                let amount = fields
                    .get("Amount")
                    .map_or(Ok(1), |n| n.parse::<u16>())
                    .map_err(|_| "unsupported chosen mana amount")?;
                let mask = fixed | host.map_or(allowed, |(_, card)| card.chosen_mana_colors);
                let amount = if mask == 0 { 0 } else { amount };
                source.abilities.push(ManaAbility {
                    taps,
                    cost: total,
                    required,
                    colors: mask & 31,
                    output: amount,
                    units: vec![mask; usize::from(amount)],
                });
                continue;
            }
            if *production == "Special EachColorAmong_Valid Permanent.YouCtrl" {
                if fields["Cost"] != "T" || fields.get("Amount").is_some_and(|&a| a != "1") {
                    return Err("unsupported each-color mana cost or amount".into());
                }
                // In an opening hand only this permanent's own colors are guaranteed.
                let mask = match board {
                    Some(p) => p.permanent_colors(),
                    None => crate::deck::front_colors(
                        crate::ability::front(script)
                            .find_map(|s| s.strip_prefix("ManaCost:"))
                            .unwrap_or("no cost"),
                        crate::ability::front(script).find_map(|s| s.strip_prefix("Colors:")),
                        crate::ability::front(script).any(|s| s == "K:Devoid"),
                    )?,
                };
                let units: Vec<_> = [1, 2, 4, 8, 16]
                    .into_iter()
                    .filter(|bit| bit & mask != 0)
                    .collect();
                source.abilities.push(ManaAbility {
                    taps,
                    cost: total,
                    required,
                    colors: mask,
                    output: units.len() as u16,
                    units,
                });
                continue;
            }
            let production = if *production == "Any" {
                "Combo W U B R G"
            } else {
                *production
            };
            let (choice, symbols) = production
                .strip_prefix("Combo ")
                .map_or((false, production), |s| (true, s));
            let mut mask = 0;
            let mut count = 0u16;
            for symbol in symbols.split_whitespace() {
                if symbol.len() != 1 {
                    return Err(format!("unsupported production {symbol}"));
                }
                mask |= colors(symbol)?;
                count = count.checked_add(1).ok_or("production overflow")?;
            }
            if count == 0 {
                return Err("empty production".into());
            }
            let amount = fields
                .get("Amount")
                .map_or(Ok(1), |n| n.parse::<u16>())
                .map_err(|_| "unsupported production amount")?;
            let output = if choice {
                amount
            } else {
                amount.checked_mul(count).ok_or("production overflow")?
            };
            let masks = symbols
                .split_whitespace()
                .map(|s| if s == "C" { Ok(32) } else { colors(s) })
                .collect::<Result<Vec<_>, _>>()?;
            let units = if choice {
                vec![masks.iter().fold(0, |acc, mask| acc | mask); usize::from(amount)]
            } else {
                masks.repeat(usize::from(amount))
            };
            if fields["Cost"].contains("Sac<1/Creature>")
                || fields["Cost"].contains("Sac<1/Artifact>")
            {
                continue;
            }
            source.abilities.push(ManaAbility {
                taps,
                units,
                cost: total,
                required,
                colors: mask,
                output,
            });
        }
        Ok(source)
    }
}

#[derive(Default, Debug)]
pub struct Profile {
    pub mana: u32,
    pub colors: u8,
    pub usable: Vec<(usize, usize)>,
    pub locked: Vec<(usize, usize)>,
    pub dead: Vec<usize>,
}
pub fn usable_mana(sources: &[Source]) -> u32 {
    analyze(sources, true).mana
}

pub fn analyze(sources: &[Source], include_tapped: bool) -> Profile {
    let mut profile = Profile::default();
    let mut free = vec![None; sources.len()];
    let mut output_colors = vec![0u8; sources.len()];
    let mut converters = Vec::new();
    for (host, source) in sources.iter().enumerate() {
        for (id, ability) in source.abilities.iter().enumerate() {
            if ability.taps && source.tapped && !include_tapped {
                continue;
            }
            if ability.is_converter() {
                converters.push((host, id, ability));
            } else {
                let max = free[host].get_or_insert(0u16);
                *max = (*max).max(ability.output);
                output_colors[host] |= ability.colors;
            }
        }
        profile.mana += u32::from(free[host].unwrap_or(0));
    }
    converters.sort_by_key(|(_, _, a)| i32::from(a.cost) - i32::from(a.output));
    let mut used = vec![false; sources.len()];
    for (host, id, ability) in converters {
        let own = free[host].unwrap_or(0);
        let other_colors = output_colors
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != host)
            .fold(0, |mask, (_, c)| mask | c);
        if used[host]
            || profile.mana - u32::from(own) < u32::from(ability.cost)
            || ability.required.iter().any(|mask| mask & other_colors == 0)
        {
            profile.locked.push((host, id));
        } else {
            profile.usable.push((host, id));
            used[host] = true;
            profile.mana += u32::from(
                ability
                    .output
                    .saturating_sub(ability.cost)
                    .saturating_sub(own),
            );
            output_colors[host] |= ability.colors;
        }
    }
    profile.colors = output_colors.iter().fold(0, |mask, c| mask | c);
    for &(host, _) in &profile.locked {
        if free[host].is_none() && !used[host] && !profile.dead.contains(&host) {
            profile.dead.push(host);
        }
    }
    profile
}
