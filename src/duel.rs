//! Batch harness for a restricted two-player Limited card pool.
use crate::{
    game::*,
    mana::{Color, ManaCost},
};
use std::collections::HashMap;
mod attack_search;
mod cast_order;
use cast_order::CastRank;
mod forecast;
mod simulation_picker;
mod spell_search;
pub(crate) use attack_search::position_with_weight;
pub use attack_search::{
    AttackChoice, PositionScore, position_scores, position_value, risk_adjustment, search_attacks,
};
pub use forecast::{next_combat_danger, predict_next_combats_remaining_life};
pub(crate) use simulation_picker::apply as apply_planned_play;
pub(crate) use simulation_picker::apply as apply_priority_play;
pub use simulation_picker::{
    PlannedPlay, SimulationPlan, evaluate_simulation_candidate, simulation_candidates,
    simulation_plan,
};
pub(crate) use spell_search::choose_alternative_cast;
pub use spell_search::{
    SpellChoice, SpellSearchReason, dedupe_rollout_plays, main_cast_candidates, search_main_cast,
    search_main_plays,
};

fn intrinsic_land_mana_text(script: &str, text: &str) -> bool {
    let subtype = match text {
        "{T}: Add {W}." => "Plains",
        "{T}: Add {U}." => "Island",
        "{T}: Add {B}." => "Swamp",
        "{T}: Add {R}." => "Mountain",
        "{T}: Add {G}." => "Forest",
        _ => return false,
    };
    script
        .lines()
        .find_map(|line| line.trim().strip_prefix("Types:"))
        .is_some_and(|types| {
            types.split_whitespace().any(|ty| ty == "Land")
                && types.split_whitespace().any(|ty| ty == subtype)
        })
}

pub fn parse_card(script: &str) -> Result<Card<'_>, String> {
    let card = parse_rules(script)?;
    let mut pending = card
        .token_effects()
        .flat_map(|e| e.scripts())
        .collect::<Vec<_>>();
    if let Some(crate::game::meld::Face::Primary { back, .. }) = card.meld.as_deref() {
        pending.extend(back.token_effects().flat_map(|e| e.scripts()));
    }
    if !pending.is_empty() {
        let db = crate::token::TokenDb::for_game()?;
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = pending.pop() {
            if seen.insert(id) {
                let token = db.compiled(id)?;
                pending.extend(token.token_effects().flat_map(|e| e.scripts()));
            }
        }
    }
    Ok(card)
}
pub(crate) fn parse_rules(script: &str) -> Result<Card<'_>, String> {
    if script.contains("Types:Stickers") {
        return crate::sticker::Sheet::parse(script)?.playable_card();
    }
    if script.contains("ALTERNATE") {
        let mut offset = 0;
        for line in script.split_inclusive('\n') {
            if line.trim() == "ALTERNATE" {
                let front = &script[..offset];
                let back = &script[offset + line.len()..];
                if front.lines().any(|l| l.trim() == "AlternateMode:Meld") {
                    let combined = parse_face(back, None)?;
                    return parse_face_with_meld(front, Some("Meld"), Some(combined));
                }
                if front.lines().any(|l| l.trim() == "AlternateMode:Prepare") {
                    let mut main = parse_face(front, Some("Prepare"))?;
                    let spell = parse_face(back, None)?;
                    if !main.has_type("Creature")
                        || !(spell.has_type("Instant") || spell.has_type("Sorcery"))
                    {
                        return Err("invalid prepared spell layout".into());
                    }
                    main.prepared_face = Some(std::sync::Arc::new(spell));
                    return Ok(main);
                }
                if front.lines().any(|l| l.trim() == "Types:Enchantment Room")
                    && front.lines().any(|l| l.trim() == "AlternateMode:Split")
                {
                    return crate::spell_script::rooms::compile(script, front, back);
                }
                if front.lines().any(|l| l.trim() == "AlternateMode:Split") {
                    return Card::split_card(
                        script,
                        parse_face(front, Some("Split"))?,
                        parse_face(back, None)?,
                    );
                }
                if let Some(layout) = front.lines().map(str::trim).find_map(|line| match line {
                    "AlternateMode:Omen" => Some("Omen"),
                    "AlternateMode:Adventure" => Some("Adventure"),
                    _ => None,
                }) {
                    let mut main = parse_face(front, Some(layout))?;
                    let spell = parse_face(back, None)?;
                    if !spell.has_type(layout)
                        || !(spell.has_type("Instant") || spell.has_type("Sorcery"))
                    {
                        return Err(format!("invalid {layout} spell face"));
                    }
                    let spell = std::sync::Arc::new(spell);
                    main.omen = Some(if layout == "Adventure" {
                        crate::game::omen::Face::AdventureMain(spell)
                    } else {
                        crate::game::omen::Face::Main(spell)
                    });
                    return Ok(main);
                }
                let modal = front
                    .lines()
                    .any(|line| line.trim() == "AlternateMode:Modal");
                if !modal
                    && !front
                        .lines()
                        .any(|line| line.trim() == "AlternateMode:DoubleFaced")
                {
                    return Err("unsupported alternate card layout".into());
                }
                let main = parse_face(front, Some(if modal { "Modal" } else { "DoubleFaced" }))?;
                let other = parse_face(back, None)?;
                return Ok(Card::double_faced(main, other, modal));
            }
            offset += line.len();
        }
    }
    let secondary_meld = script.lines().any(|l| l.trim() == "AlternateMode:Meld");
    parse_face(script, secondary_meld.then_some("Meld"))
}

fn parse_face<'a>(script: &'a str, layout: Option<&str>) -> Result<Card<'a>, String> {
    parse_face_with_meld(script, layout, None)
}

fn parse_face_with_meld<'a>(
    script: &'a str,
    layout: Option<&str>,
    mut combined: Option<Card<'a>>,
) -> Result<Card<'a>, String> {
    let mut fields = HashMap::new();
    let mut statics = Vec::new();
    let mut artifact_control = artifact_control::Abilities::default();
    let mut mana_abilities = Vec::new();
    let mut library_mana = None;
    let mut library_activations = Vec::new();
    let mut special_board_activations = Vec::new();
    let mut blink_activations = Vec::new();
    let mut return_draw_exile = None;
    let mut indestructible_then_tap = None;
    let mut draw_activation = None;
    let mut graveyard_exilers = Vec::new();
    let mut loyalty_lines = Vec::new();
    let mut chapters = None;
    let mut monstrosity = None;
    let mut dynamic_mana = None;
    let mut equip_cost = None;
    let mut equipment_entry_triggers = Vec::new();
    let mut fortify_cost = None;
    let mut flashback_sacrifice = false;
    let mut flashback_three_creatures = false;
    let mut flashback_mana = None;
    let mut flashback_life = 0;
    let mut creature_cast = None;
    let mut enchant = None;
    let mut aura = crate::game::aura::Aura::default();
    let mut graveyard_aura_cleanup = false;
    let mut sticker_aura_cleanup = false;
    let mut replicate = None;
    let mut kicker = None;
    let mut second_kicker = None;
    let mut additional_costs = None;
    let mut modal_costs = None;
    let mut charge_x = false;
    let mut entry_charge = 0u16;
    let mut entry_depletion = 0u16;
    let mut entry_mining = 0u16;
    let mut entry_storage = 0u16;
    let mut entry_wish = 0u16;
    let mut storage_untap = false;
    let mut sunburst = false;
    let mut ice = 0u16;
    let mut split_damage = None;
    let mut outlast = None;
    let mut graveyard_pump = None;
    let mut counter_damage = None;
    let mut retaliation_cost = None;
    let mut spell_return = None;
    let mut cumulative_upkeep = None;
    let mut fading = None;
    let mut proliferate_cost = None;
    let mut uncounterable_x = None;
    let mut always_uncounterable = false;
    let mut counter_protection = None;
    let mut ward = Vec::new();
    let mut enters_with_counters = 0u16;
    let mut entry_rule_counters = crate::game::rule_counters::Amounts::default();
    let mut modular = Vec::new();
    let mut enters_with_minus_counters = 0u16;
    let mut groups = Vec::new();
    let mut recovery_lines = Vec::new();
    let mut grave_creature_counters = false;
    let mut entry_color_counters_y = false;
    let mut escape = None;
    let mut escape_entry_counters = None;
    let mut counters_unless_cast_from_hand = None;
    let mut opening_action = None;
    let mut triggers = Vec::new();
    let mut rolled_die_triggers = Vec::new();
    let mut coin_triggers = Vec::new();
    let mut seek_triggers = Vec::new();
    let mut extra_die = None;
    let mut land_entry = None;
    let mut entry_restriction = None;
    let mut replace_graveyard = None;
    let mut vault = crate::game::vault::Abilities::default();
    let mut prevents_nonland_untap = false;
    let mut skips_all_untap_steps = false;
    let mut vault_skip = None;
    let mut crown_cost = None;
    let mut top_rules = crate::game::raker::Abilities::default();
    let mut class_keywords = Vec::new();
    let mut top_draw = None;
    let mut evade = None;
    let mut prevent_attacker = None;
    let mut counter_rules = Vec::new();
    let mut token_rule = None;
    let mut counter_animations = Vec::new();
    let mut self_damage_prevention = Vec::new();
    let mut damage_multiplier = None;
    let mut exile_graveyard_for_damage = None;
    let mut halve_damage = None;
    let mut counter_prevention = None;
    let mut redirect_damage = None;
    let mut entry_rule = None;
    let mut creature_copy = None;
    let mut vars = HashMap::new();
    let mut visit = None;
    let mut attraction_lights = None;
    let mut attraction_variants = [0; 6];
    let mut keywords = Keywords::default();
    let mut afflict = Vec::new();
    let mut bushido = Vec::new();
    let mut cant_win = false;
    let mut cant_lose = false;
    let mut single_draw = None;
    let mut group_draw = None;
    let mut life_floor = None;
    let mut life_loss_multiplier = None;
    let mut prevent_monarch_damage_life_loss = false;
    let mut life_gain_replacement = None;
    let mut explore_replacement = None;
    let mut opponents_cant_win = false;
    let mut opponents_cant_lose = false;
    let mut cycling = None;
    let mut cascade = 0u16;
    let mut annihilator = Vec::new();
    let mut suspend = None;
    let mut rebound = false;
    let mut morph = None;
    let mut dash = None;
    let mut warp = None;
    let mut mutate = None;
    let mut evoke = None;
    let mut blitz = None;
    let mut deferral = None;
    let mut forecast = None;
    let mut animation = None;
    let mut tap_keyword = None;
    let mut discard_to_copy = None;
    let mut player_ability = None;
    let mut repeated_mill = None;
    let mut sacrifice_creature_damage = None;
    let mut channel = None;
    let mut ninjutsu = None;
    let mut reinforce = None;
    let mut scavenge = None;
    let mut graveyard_ability = None;
    let mut hand_searches = Vec::new();
    let mut room_key = None;
    let mut combat_activations = Vec::new();
    let mut source_choices = Vec::new();
    let mut meld_activation = None;
    let mut cycling_life = 0;
    let mut dredge = None;
    let mut madness_cost = None;
    let mut convoke = false;
    let mut delve = false;
    let mut assist = false;
    let mut improvise = false;
    let mut affinities = Vec::new();
    let mut devoid = false;
    let mut lifelink = false;
    let mut changeling = false;
    let mut deathtouch = false;
    let mut search_exile = None;
    for line in script
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let (k, v) = line.split_once(':').ok_or("missing card field separator")?;
        match k {
            "A" if crate::ability::field(v, "AB") == Some("CopySpellAbility")
                && crate::ability::field(v, "TargetType")
                    == Some("Activated.YouCtrl,Triggered.YouCtrl") =>
            {
                groups.push(crate::spell_script::board_ability::compile(v)?);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("RemoveFromCombat")
                || crate::ability::field(v, "AB") == Some("UntapAll")
                    && crate::ability::field(v, "ActivationPhases")
                        == Some("BeginCombat->EndCombat")
                    && crate::ability::field(v, "SubAbility").is_some() =>
            {
                combat_activations.push(v);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("UnlockDoor") => {
                if room_key
                    .replace(std::sync::Arc::new(crate::spell_script::rooms::key(v)?))
                    .is_some()
                {
                    return Err("duplicate door ability".into());
                }
                continue;
            }
            "A" if crate::ability::field(v, "Planeswalker") == Some("True") => {
                loyalty_lines.push(v);
                continue;
            }
            "A" if crate::ability::field(v, "Boast") == Some("True")
                || crate::ability::field(v, "AB") == Some("Pump")
                    && crate::ability::field(v, "ValidTgts")
                        == Some("Creature.YouCtrl+stickeredWith PT+Other")
                    && crate::ability::field(v, "SubAbility").is_some()
                || matches!(
                    crate::ability::field(v, "AB"),
                    Some("PutSticker" | "RollDice" | "FlipCoin" | "Branch" | "Seek" | "MustBlock")
                )
                || matches!(
                    crate::ability::field(v, "AB"),
                    Some("GainLife" | "PeekAndReveal")
                ) && crate::ability::field(v, "SubAbility").is_some()
                    && (crate::ability::field(v, "AB") == Some("GainLife")
                        || crate::ability::field(v, "RememberPeeked") == Some("True"))
                || crate::ability::field(v, "AB") == Some("Play")
                    && (crate::ability::field(v, "Valid")
                        == Some("Card.IsImprinted+ExiledWithSource")
                        || crate::ability::field(v, "ValidZone") == Some("Sideboard"))
                || crate::ability::field(v, "AB") == Some("Effect")
                    && crate::ability::field(v, "Duration") == Some("UntilHostLeavesPlayOrEOT")
                    && crate::ability::field(v, "RememberObjects") == Some("ThisTargetedCard")
                    && crate::ability::field(v, "StaticAbilities").is_some()
                || crate::ability::field(v, "AB") == Some("Effect")
                    && crate::ability::field(v, "ValidTgts") == Some("Player")
                    && crate::ability::field(v, "ReplacementEffects").is_some()
                || crate::ability::field(v, "AB") == Some("Pump")
                    && crate::ability::field(v, "AIManaPref") == Some("Treasure")
                    && crate::ability::field(v, "SubAbility").is_some()
                || crate::ability::field(v, "AB") == Some("PumpAll")
                    && crate::ability::field(v, "ValidCards") == Some("Creature.attacking")
                    && crate::ability::field(v, "NumAtt").and_then(|amount| {
                        crate::ability::svar(script, amount.trim_start_matches('+'))
                    }) == Some("Count$CardPower")
                || crate::ability::field(v, "AB") == Some("Token")
                    && (crate::ability::field(v, "SubAbility").is_some()
                        || crate::ability::field(v, "Cost").is_some_and(|cost| {
                            cost.split_whitespace()
                                .any(|part| part.starts_with("PayLife<"))
                        }))
                || crate::ability::field(v, "AB") == Some("PutCounter")
                    && crate::ability::field(v, "CounterType") == Some("TICKET")
                    && crate::ability::field(v, "SubAbility").is_some()
                || crate::ability::field(v, "AB") == Some("Dig")
                    && crate::ability::field(v, "Defined") == Some("You")
                    && crate::ability::field(v, "DestinationZone") == Some("Exile")
                    && crate::ability::field(v, "RememberChanged") == Some("True")
                || crate::ability::field(v, "AB") == Some("Shuffle")
                    && crate::ability::field(v, "Defined") == Some("You")
                    && crate::ability::field(v, "SubAbility").is_some()
                || crate::ability::field(v, "AB") == Some("ChooseCard")
                    && crate::ability::field(v, "ChoiceZone") == Some("Exile")
                    && crate::ability::field(v, "Choices").is_some_and(|filter| {
                        filter.starts_with("Card.OppOwn+counters_GE") && filter.ends_with("_VOID")
                    })
                || crate::ability::field(v, "AB") == Some("ChangeZone")
                    && crate::ability::field(v, "Origin") == Some("Library")
                    && crate::ability::field(v, "PlayerTurn") == Some("True")
                    && crate::ability::field(v, "SubAbility").is_some()
                || crate::ability::field(v, "AB") == Some("ChangeZoneAll")
                    && crate::ability::field(v, "Origin") == Some("Graveyard")
                    && (matches!(
                        crate::ability::field(v, "ValidTgts"),
                        Some("Player" | "Opponent")
                    ) || crate::ability::field(v, "ChangeType") == Some("Card.OppOwn"))
                || matches!(
                    crate::ability::field(v, "AB"),
                    Some("GainLife" | "LoseLife")
                ) && crate::ability::field(v, "LifeAmount")
                    .and_then(|key| crate::ability::svar(script, key))
                    .is_some_and(|expr| expr.starts_with("Sacrificed$"))
                || crate::ability::field(v, "AB") == Some("DealDamage")
                    && crate::ability::field(v, "NumDmg")
                        .and_then(|key| crate::ability::svar(script, key))
                        .is_some_and(|expr| expr.starts_with("Sacrificed$"))
                || crate::ability::field(v, "AB") == Some("DealDamage")
                    && crate::ability::field(v, "ValidTgts")
                        == Some("Creature.attacking+withoutFlying")
                    && crate::ability::field(v, "SubAbility").is_some() =>
            {
                special_board_activations.push(v);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("ChangeZone")
                && crate::ability::field(v, "Origin") == Some("Battlefield")
                && matches!(
                    crate::ability::field(v, "Destination"),
                    Some("Hand" | "Exile")
                )
                && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "K" if let Some(cost) = v.strip_prefix("Ward:") => {
                ward.push(crate::game::ward::Cost::parse(cost)?);
                continue;
            }
            "K" if v.starts_with("Chapter:") => {
                if chapters.replace(v).is_some() {
                    return Err("multiple chapter definitions".into());
                }
                continue;
            }
            "K" if v.starts_with("Class:") => {
                class_keywords.push(v);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("PutCounter")
                && crate::ability::field(v, "ValidTgts") == Some("Land.YouCtrl")
                && crate::ability::field(v, "SubAbility").is_some() =>
            {
                counter_animations.push(v);
                continue;
            }
            "A" if layout == Some("Meld") && crate::ability::field(v, "AB") == Some("Meld") => {
                if meld_activation.replace(v).is_some() {
                    return Err("duplicate meld activation".into());
                }
                continue;
            }
            "MeldPair" if layout == Some("Meld") && !v.is_empty() => {}
            "AlternateMode" if Some(v) == layout => continue,
            "A" if crate::ability::field(v, "AB") == Some("ChooseSource") => {
                source_choices.push(v);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("Clone")
                && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("Tap")
                && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "A" if matches!(
                crate::ability::field(v, "AB"),
                Some("SetState" | "TapOrUntap" | "ControlPlayer")
            ) || crate::ability::field(v, "AB") == Some("Destroy")
                && crate::ability::field(v, "ValidTgts") == Some("Permanent")
                || crate::ability::field(v, "AB") == Some("ChangeZone")
                    && crate::ability::field(v, "ValidTgts")
                        == Some("Enchantment.nonCreature,Artifact.nonCreature")
                    && crate::ability::field(v, "Origin") == Some("Battlefield")
                || crate::ability::field(v, "AB") == Some("CopyPermanent")
                    && crate::ability::field(v, "ValidTgts").is_some()
                || crate::ability::field(v, "AB") == Some("ChangeZone")
                    && crate::ability::field(v, "Origin") == Some("Battlefield")
                    && crate::ability::field(v, "ValidTgts") == Some("Permanent.nonLand")
                    && crate::ability::field(v, "Cost")
                        .is_some_and(|cost| cost.contains(" Sac<")) =>
            {
                groups.push(crate::spell_script::board_ability::compile(v)?);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("ChangeZone")
                && crate::ability::field(v, "Origin") == Some("Battlefield")
                && crate::ability::field(v, "Destination") == Some("Hand")
                && crate::ability::field(v, "Cost")
                    .is_some_and(|cost| cost.contains("tapXType<"))
                && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "Oracle" | "AI" | "DeckHints" | "DeckNeeds" | "DeckHas" => continue,
            "Variant" if v.contains(":Lights:") => {
                let (index, lights) = crate::spell_script::attraction::variant(v)?;
                if std::mem::replace(&mut attraction_variants[index], lights) != 0 {
                    return Err("duplicate Attraction variant".into());
                }
                continue;
            }
            "Lights" => {
                if attraction_lights.replace(v).is_some() {
                    return Err("duplicate Attraction lights".into());
                }
                continue;
            }
            "K" if let Some(key) = v.strip_prefix("Visit:") => {
                if visit.replace(key).is_some() {
                    return Err("duplicate Visit effect".into());
                }
                continue;
            }
            "Variant"
                if v.strip_prefix("UniversesWithin:FlavorName:")
                    .is_some_and(|n| !n.is_empty()) =>
            {
                continue;
            }
            "K" if v.starts_with("Blitz:") => {
                if blitz
                    .replace(crate::game::BlitzCost::parse(&v["Blitz:".len()..])?)
                    .is_some()
                {
                    return Err("multiple printed blitz costs".into());
                }
                continue;
            }
            "K" if let Some(cost) = v.strip_prefix("Mutate:") => {
                if mutate
                    .replace(cost.parse::<crate::mana::ManaCost>()?)
                    .is_some()
                {
                    return Err("multiple mutate costs".into());
                }
                continue;
            }
            "K" if v.starts_with("Evoke:") => {
                if evoke
                    .replace(crate::game::EvokeCost::parse(&v["Evoke:".len()..])?)
                    .is_some()
                {
                    return Err("multiple evoke costs".into());
                }
                continue;
            }
            "K" if v.starts_with("Warp:") => {
                let cost = crate::game::PermanentCastCost::parse(&v["Warp:".len()..])?;
                if warp.replace(cost).is_some() {
                    return Err("multiple warp costs".into());
                }
                continue;
            }
            "K" if v.starts_with("Dash:") => {
                let cost = v["Dash:".len()..].parse::<crate::mana::ManaCost>()?;
                if cost.x_symbols != 0 || dash.replace(cost).is_some() {
                    return Err("unsupported dash cost".into());
                }
                continue;
            }
            "K" if v.starts_with("Outlast:") => {
                let cost = v["Outlast:".len()..].parse::<crate::mana::ManaCost>()?;
                if cost.x_symbols > 0 || outlast.replace(cost).is_some() {
                    return Err("unsupported outlast cost".into());
                }
                continue;
            }
            "K" if v.starts_with("Madness:") => {
                let cost: crate::mana::ManaCost = v["Madness:".len()..].parse()?;
                if cost.x_symbols != 0 || madness_cost.replace(cost).is_some() {
                    return Err("unsupported madness cost".into());
                }
                continue;
            }
            "K" if v.starts_with("Cumulative upkeep:") => {
                if cumulative_upkeep
                    .replace(crate::game::cumulative_upkeep::Cost::parse(
                        &v["Cumulative upkeep:".len()..],
                    )?)
                    .is_some()
                {
                    return Err("multiple cumulative upkeeps".into());
                }
                continue;
            }
            "K" if v.starts_with("Fading:") => {
                let n = v["Fading:".len()..]
                    .parse()
                    .map_err(|_| "unsupported fading amount")?;
                if fading.replace(n).is_some() {
                    return Err("multiple fading keywords".into());
                }
                continue;
            }
            "K" if v.starts_with("etbCounter:ICE:") => {
                ice = ice
                    .checked_add(
                        v["etbCounter:ICE:".len()..]
                            .parse()
                            .map_err(|_| "expected literal ice counter count")?,
                    )
                    .ok_or("ice count overflow")?;
                continue;
            }
            "K" if v == "etbCounter:CHARGE:X" => {
                charge_x = true;
                continue;
            }
            "K" if let Some(amount) = v.strip_prefix("etbCounter:WISH:") => {
                entry_wish = entry_wish
                    .checked_add(amount.parse().map_err(|_| "expected wish counter count")?)
                    .ok_or("wish counter count overflow")?;
                continue;
            }
            "K" if let Some((kind, amount)) = v
                .strip_prefix("etbCounter:")
                .and_then(|rule| rule.split_once(':'))
                && let Some(kind) = StatCounter::mana_counter(kind) =>
            {
                let count = match kind {
                    StatCounter::Charge => &mut entry_charge,
                    StatCounter::Depletion => &mut entry_depletion,
                    StatCounter::Mining => &mut entry_mining,
                    StatCounter::Storage => &mut entry_storage,
                    _ => unreachable!("expected a mana counter"),
                };
                *count = count
                    .checked_add(
                        amount
                            .parse()
                            .map_err(|_| "expected literal counter count")?,
                    )
                    .ok_or("counter count overflow")?;
                continue;
            }
            "K" if v == "Sunburst" => {
                sunburst = true;
                continue;
            }
            "K" if v == "You may choose not to untap CARDNAME during your untap step." => {
                storage_untap = true;
                continue;
            }
            "K" if v.starts_with("ETBReplacement:Copy:") => {
                let key = v
                    .strip_prefix("ETBReplacement:Copy:")
                    .unwrap()
                    .strip_suffix(":Optional")
                    .ok_or("unsupported copy entry replacement")?;
                if creature_copy.replace(key).is_some() {
                    return Err("multiple creature copy replacements".into());
                }
                continue;
            }
            "K" if v.starts_with("ETBReplacement:") => {
                if entry_rule.replace(v).is_some() {
                    return Err("multiple entry counter grants".into());
                }
                continue;
            }
            "K" if v == "etbCounter:P1P1:X" || v.starts_with("etbCounter:P1P1:X:no Condition:") => {
                if grave_creature_counters {
                    return Err("multiple variable entry grants".into());
                }
                grave_creature_counters = true;
                continue;
            }
            "K" if v.starts_with("etbCounter:P1P1:Y:no Condition:") => {
                if std::mem::replace(&mut entry_color_counters_y, true) {
                    return Err("multiple variable entry grants".into());
                }
                continue;
            }
            "K" if v.starts_with("MayEffectFromOpeningHand:") => {
                let key = &v["MayEffectFromOpeningHand:".len()..];
                if key.contains(':') || opening_action.replace(key).is_some() {
                    return Err("unsupported opening hand action".into());
                }
                continue;
            }
            "K" if v.starts_with("Escape:") => {
                let (mana, cost) = v["Escape:".len()..]
                    .split_once(" ExileFromGrave<")
                    .ok_or("missing escape payment")?;
                let fields: Vec<_> = cost
                    .strip_suffix('>')
                    .ok_or("unsupported escape payment")?
                    .split('/')
                    .collect();
                let count = match fields.as_slice() {
                    [n, "Card.Other"] | [n, "Card.Other", _] => {
                        n.parse::<u16>().map_err(|_| "invalid escape exile count")?
                    }
                    _ => return Err("unsupported escape card selection".into()),
                };
                let mana: crate::mana::ManaCost = mana.parse()?;
                if mana.x_symbols != 0
                    || escape.replace(std::sync::Arc::new((mana, count))).is_some()
                {
                    return Err("unsupported escape cost".into());
                }
                continue;
            }
            "K" if v.starts_with("Modular:") => {
                modular.push(v["Modular:".len()..].parse()?);
            }
            "K" if v.starts_with("etbCounter:P1P1:")
                && v.contains(":ValidCard$ Card.Self+!wasCastFromYourHandByYou:") =>
            {
                let rest = v.strip_prefix("etbCounter:P1P1:").unwrap();
                let (n, _) = rest
                    .split_once(":ValidCard$ Card.Self+!wasCastFromYourHandByYou:")
                    .unwrap();
                if counters_unless_cast_from_hand
                    .replace(
                        n.parse()
                            .map_err(|_| "invalid conditional entry counters")?,
                    )
                    .is_some()
                {
                    return Err("duplicate conditional entry counters".into());
                }
                continue;
            }
            "K" if v.starts_with("etbCounter:P1P1:")
                && v.contains(":ValidCard$ Card.Self+escaped:") =>
            {
                let (_, rest) = v.split_once("P1P1:").unwrap();
                let (count, _) = rest.split_once(":ValidCard$ Card.Self+escaped:").unwrap();
                if escape_entry_counters
                    .replace((
                        0,
                        count
                            .parse::<u16>()
                            .map_err(|_| "invalid escaped entry counters")?,
                    ))
                    .is_some()
                {
                    return Err("duplicate escaped entry counters".into());
                }
                continue;
            }
            "K" if v.starts_with("etbCounter:SHIELD:")
                || v.starts_with("etbCounter:STUN:")
                || v.starts_with("etbCounter:FINALITY:") =>
            {
                let (kind, amount) = v["etbCounter:".len()..].split_once(':').unwrap();
                let n: u16 = amount.parse().map_err(|_| "nonliteral entry counters")?;
                let count = match kind {
                    "SHIELD" => &mut entry_rule_counters.shield,
                    "STUN" => &mut entry_rule_counters.stun,
                    _ => &mut entry_rule_counters.finality,
                };
                *count = count.checked_add(n).ok_or("entry counter overflow")?;
                continue;
            }
            "K" if v.starts_with("etbCounter:P1P1:") || v.starts_with("etbCounter:M1M1:") => {
                let (_, count) = v.rsplit_once(':').unwrap();
                if v.matches(':').count() != 2 {
                    return Err("unsupported entry counter condition".into());
                }
                let n = count
                    .parse::<u16>()
                    .map_err(|_| "nonliteral entry counters")?;
                let total = if v.starts_with("etbCounter:P1P1:") {
                    &mut enters_with_counters
                } else {
                    &mut enters_with_minus_counters
                };
                *total = total.checked_add(n).ok_or("entry counter overflow")?;
                continue;
            }
            "K" if v.starts_with("Morph:") || v.starts_with("Megamorph:") => {
                let (name, raw) = v.split_once(':').unwrap();
                let rule = crate::spell_script::morph::keyword(raw, name == "Megamorph")?;
                if morph.replace(rule).is_some() {
                    return Err("multiple morph abilities".into());
                }
                continue;
            }
            "K" if v.starts_with("Foretell:") || v.starts_with("Plot:") => {
                use crate::game::deferral::Deferral;
                let (name, raw) = v.split_once(':').unwrap();
                let cost: crate::mana::ManaCost = raw.parse()?;
                if name == "Plot" && cost.x_symbols > 0 {
                    return Err("unsupported variable plot cost".into());
                }
                let rule = if name == "Foretell" {
                    Deferral::Foretell(cost)
                } else {
                    Deferral::Plot(cost)
                };
                if deferral.replace(rule).is_some() {
                    return Err("multiple deferral abilities".into());
                }
                continue;
            }
            "K" if v.starts_with("Ninjutsu:") => {
                let raw = &v["Ninjutsu:".len()..];
                let (raw, command) = raw
                    .strip_suffix(":Commander")
                    .map_or((raw, false), |s| (s, true));
                let cost: crate::mana::ManaCost = raw.parse()?;
                if cost.x_symbols != 0
                    || ninjutsu
                        .replace(crate::game::ninjutsu::Ninjutsu { cost, command })
                        .is_some()
                {
                    return Err("variable or multiple ninjutsu abilities".into());
                }
                continue;
            }
            "K" if v.starts_with("Reinforce:") => {
                let (amount, raw) = v["Reinforce:".len()..]
                    .split_once(':')
                    .ok_or("missing reinforce cost")?;
                let cost: crate::mana::ManaCost = raw.parse()?;
                let counters = match amount {
                    "X" if cost.x_symbols > 0 => None,
                    n => Some(n.parse().map_err(|_| "unsupported reinforce amount")?),
                };
                if reinforce
                    .replace(crate::game::zone_counter::Reinforce { cost, counters })
                    .is_some()
                {
                    return Err("multiple reinforce abilities".into());
                }
                continue;
            }
            "K" if v.starts_with("Unearth:")
                || v.starts_with("Embalm:")
                || v.starts_with("Eternalize:") =>
            {
                use crate::game::graveyard_ability::{Ability, Kind};
                let (name, raw) = v.split_once(':').unwrap();
                let kind = match name {
                    "Unearth" => Kind::Unearth,
                    "Embalm" => Kind::Embalm,
                    _ => Kind::Eternalize,
                };
                let cost: crate::mana::ManaCost = raw.parse()?;
                if cost.x_symbols > 0 || graveyard_ability.replace(Ability { kind, cost }).is_some()
                {
                    return Err("unsupported graveyard activation cost or repeated keyword".into());
                }
                continue;
            }
            "K" if v.starts_with("Scavenge:") => {
                let cost: crate::mana::ManaCost = v["Scavenge:".len()..].parse()?;
                if cost.x_symbols > 0 || scavenge.replace(cost).is_some() {
                    return Err("unsupported scavenge cost or multiple abilities".into());
                }
                continue;
            }
            "K" if v.starts_with("Enchant:") => {
                use crate::game::aura::Subject;
                let subject = match v {
                    "Enchant:Artifact,Creature:artifact or creature" => Subject::ArtifactOrCreature,
                    "Enchant:Creature" => Subject::Creature,
                    "Enchant:Creature.YouCtrl" => Subject::ControlledCreature,
                    keyword if keyword.starts_with("Enchant:Creature.YouCtrl:") => {
                        Subject::ControlledCreature
                    }
                    crate::spell_script::aura::GRAVEYARD_ENCHANT => Subject::GraveyardCreature,
                    "Enchant:Artifact" => Subject::Artifact,
                    "Enchant:Artifact.YouCtrl" => Subject::ControlledArtifact,
                    keyword if keyword.starts_with("Enchant:Artifact.YouCtrl:") => {
                        Subject::ControlledArtifact
                    }
                    "Enchant:Land" => Subject::Land,
                    "Enchant:Permanent" => Subject::Permanent,
                    "Enchant:Player" => Subject::Player,
                    _ => return Err(format!("unsupported keyword {v}")),
                };
                if enchant.replace(subject).is_some() {
                    return Err("multiple enchant abilities".into());
                }
                continue;
            }
            "K" if v.starts_with("Beam me up:") || v.starts_with("Harmonize:") => {
                use crate::game::GraveyardKeyword;
                let (name, raw) = v.split_once(':').unwrap();
                let keyword = if name == "Harmonize" {
                    GraveyardKeyword::Harmonize
                } else {
                    GraveyardKeyword::BeamMeUp
                };
                let cost: crate::mana::ManaCost = raw.parse()?;
                if (cost.x_symbols > 0 && keyword != GraveyardKeyword::Harmonize)
                    || creature_cast
                        .replace(std::sync::Arc::new((keyword, cost)))
                        .is_some()
                {
                    return Err("unsupported graveyard casting cost".into());
                }
                continue;
            }
            "K" if v.starts_with("Flashback:") => {
                if flashback_sacrifice || flashback_three_creatures || flashback_mana.is_some() {
                    return Err("multiple flashback abilities".into());
                }
                let raw = &v["Flashback:".len()..];
                if raw == "Sac<1/Creature>" {
                    flashback_sacrifice = true;
                } else if raw == "Sac<3/Creature>" {
                    flashback_three_creatures = true;
                } else {
                    let mana = if let Some((mana, life)) = raw.split_once(" PayLife<") {
                        flashback_life = life
                            .strip_suffix('>')
                            .and_then(|v| v.parse().ok())
                            .ok_or("unsupported flashback life cost")?;
                        mana
                    } else {
                        raw
                    };
                    let cost: crate::mana::ManaCost = mana.parse()?;
                    if cost.x_symbols > 0 {
                        return Err("variable flashback mana cost".into());
                    }
                    flashback_mana = Some(cost);
                }
                continue;
            }
            "K" if v == "Partner" => {
                keywords.partner = true;
                continue;
            }
            // Commander deck rules are applied by deck::Printed.
            "K" if matches!(
                v,
                "Choose a Background" | "A deck can have any number of cards named CARDNAME."
            ) =>
            {
                continue;
            }
            "K" if v.starts_with("DeckLimit:") => {
                if v.split(':')
                    .nth(1)
                    .and_then(|n| n.parse::<usize>().ok())
                    .is_none()
                {
                    return Err("invalid deck copy limit".into());
                }
                continue;
            }
            "K" if v.starts_with("Equip:") => {
                let raw = &v[6..];
                let cost = raw.split_once(":Flavor ").map_or(raw, |(cost, _)| cost);
                if equip_cost.replace(cost.parse()?).is_some() {
                    return Err("multiple equip costs".into());
                }
                continue;
            }
            "K" if let Some(trigger) = crate::spell_script::equipment::token_attachment(v) => {
                equipment_entry_triggers.push(trigger);
                continue;
            }
            "K" if v.starts_with("Fortify:") => {
                if fortify_cost
                    .replace(v["Fortify:".len()..].parse()?)
                    .is_some()
                {
                    return Err("multiple fortify costs".into());
                }
                continue;
            }
            "K" if v.starts_with("Dredge:") => {
                let amount = v[7..].parse::<u16>().map_err(|_| "invalid dredge amount")?;
                if amount == 0 || dredge.replace(amount).is_some() {
                    return Err("unsupported dredge amount or multiple dredge abilities".into());
                }
                continue;
            }
            "K" if v.starts_with("Landwalk:") => {
                keywords.landwalk |= crate::game::landwalk::condition(&v[9..])
                    .ok_or("unsupported landwalk predicate")?;
                continue;
            }
            "K" if v.starts_with("Annihilator:") => {
                annihilator.push(
                    v["Annihilator:".len()..]
                        .parse()
                        .map_err(|_| "invalid annihilator count")?,
                );
                continue;
            }
            "K" if v == "Protection:Spell.nonColorless:colored spells" => {
                keywords.protection_from_colored_spells = true;
                continue;
            }
            "K" if v == "Cascade" => {
                cascade = cascade.checked_add(1).ok_or("too many cascade abilities")?;
                continue;
            }
            "K" if v.starts_with("AlternateAdditionalCost:") => {
                let raw = &v["AlternateAdditionalCost:".len()..];
                if additional_costs
                    .replace(crate::game::AdditionalCost::parse_options(raw)?)
                    .is_some()
                {
                    return Err("multiple alternate additional cost keywords".into());
                }
                continue;
            }
            "K" if v.starts_with("Suspend:") => {
                let (counters, cost) = v[8..].split_once(':').ok_or("missing suspend cost")?;
                let counters: u16 = counters
                    .parse()
                    .map_err(|_| "unsupported suspend counter count")?;
                let cost: crate::mana::ManaCost = cost.parse()?;
                if counters == 0
                    || cost.x_symbols > 0
                    || suspend.replace((counters, cost)).is_some()
                {
                    return Err("unsupported suspend cost or multiple suspend abilities".into());
                }
                continue;
            }
            "K" if v.starts_with("Transmute:") || v.starts_with("TypeCycling:") => {
                use crate::game::hand_search::{Filter, HandSearch};
                let (filter, raw) = if let Some(cost) = v.strip_prefix("Transmute:") {
                    (
                        Filter::ManaValue(crate::mana::printed_mana_value(script)),
                        cost,
                    )
                } else {
                    let (kind, cost) = v["TypeCycling:".len()..]
                        .split_once(':')
                        .ok_or("missing typecycling cost")?;
                    if !crate::game::validity::library_filter_supported(kind) {
                        return Err(format!("unsupported typecycling filter {kind}"));
                    }
                    (Filter::Type(kind), cost)
                };
                let cost: crate::mana::ManaCost = raw.parse()?;
                if cost.x_symbols != 0 {
                    return Err("unsupported variable hand search cost".into());
                }
                hand_searches.push(HandSearch { filter, cost });
                continue;
            }
            "K" if v.starts_with("Cycling:") => {
                let cost = if let Some(life) = crate::spell_script::life_cost(&v[8..]) {
                    cycling_life = life;
                    crate::mana::ManaCost::ZERO
                } else {
                    v[8..].parse()?
                };
                if cost.x_symbols > 0 || cycling.replace(cost).is_some() {
                    return Err("unsupported cycling cost".into());
                }
                continue;
            }
            "K" if v.starts_with("Affinity:") => {
                affinities.push(crate::game::spell_cost::Affinity::parse(
                    &v["Affinity:".len()..],
                )?);
                continue;
            }
            "K" if v == "Improvise" => {
                improvise = true;
                continue;
            }
            "K" if v == "Convoke" => {
                convoke = true;
                continue;
            }
            "K" if v == "Delve" => {
                delve = true;
                continue;
            }
            "K" if v == "Assist" => {
                assist = true;
                continue;
            }
            "K" if v == "Phasing" => {
                keywords.phasing = true;
                continue;
            }
            "K" if v == "Storied" || v == "Ascend" => {
                keywords.storied |= v == "Storied";
                keywords.ascend |= v == "Ascend";
                continue;
            }
            "K" if v == "Start your engines" => {
                keywords.starts_engines = true;
                continue;
            }
            "K" if v == "Devoid" => {
                devoid = true;
                continue;
            }
            "K" if v == "Deathtouch" => {
                deathtouch = true;
                continue;
            }
            "K" if v.starts_with("Crew:")
                || v.starts_with("Saddle:")
                || v.starts_with("Station:") =>
            {
                use crate::game::tap_creatures::Kind;
                let (word, n) = v.split_once(':').unwrap();
                let kind = match word {
                    "Crew" => Kind::Crew,
                    "Saddle" => Kind::Saddle,
                    _ => Kind::Station,
                };
                if tap_keyword
                    .replace((kind, n.parse().map_err(|_| "variable tap creature cost")?))
                    .is_some()
                {
                    return Err("several tap creature keywords".into());
                }
                continue;
            }
            "K" if v == "Changeling" => {
                changeling = true;
                continue;
            }
            "K" if v == "Lifelink" => {
                lifelink = true;
                continue;
            }
            "K" if v.starts_with("Toxic:") => {
                keywords.toxic = keywords
                    .toxic
                    .checked_add(v[6..].parse().map_err(|_| "invalid toxic value")?)
                    .ok_or("total toxic value overflow")?;
                continue;
            }
            "K" if v.starts_with("Protection from ") => {
                keywords.protection_colors |= match &v["Protection from ".len()..] {
                    "white" => 1,
                    "blue" => 2,
                    "black" => 4,
                    "red" => 8,
                    "green" => 16,
                    "colorless" => 32,
                    _ => return Err("unsupported protection quality".into()),
                };
                continue;
            }
            "K" if v.starts_with("Protection:") => {
                if let Some(quality) = crate::game::protection::quality(v) {
                    keywords.protection_qualities |= quality;
                    continue;
                }
                return Err("unsupported protection quality".into());
            }
            "K" => {
                match v {
                    "Spree" => {
                        if modal_costs.replace(modal::Costs::Spree).is_some() {
                            return Err("multiple modal costs".into());
                        }
                    }
                    k if k.starts_with("Escalate:") || k.starts_with("Entwine:") => {
                        let (keyword, raw) = k.split_once(':').unwrap();
                        let fee: crate::mana::ManaCost = raw.parse()?;
                        let rule = if keyword == "Entwine" {
                            modal::Costs::Entwine(fee)
                        } else {
                            modal::Costs::Escalate(fee)
                        };
                        if fee.x_symbols > 0 || modal_costs.replace(rule).is_some() {
                            return Err("unsupported modal cost".into());
                        }
                    }
                    "Flash" => keywords.flash = true,
                    "Storm" => keywords.storm = true,
                    "Bargain" => keywords.bargain = true,
                    k if k.starts_with("Kicker:") || k.starts_with("Multikicker:") => {
                        let (name, costs) = k.split_once(':').unwrap();
                        let (cost, second) = costs
                            .split_once(':')
                            .map_or((costs, None), |(first, second)| (first, Some(second)));
                        let multiple = name == "Multikicker";
                        let parsed: crate::mana::ManaCost = cost.parse()?;
                        if parsed.x_symbols != 0
                            || kicker.replace(Kicker { cost, multiple }).is_some()
                        {
                            return Err("unsupported kicker cost".into());
                        }
                        if let Some(second) = second {
                            let parsed: crate::mana::ManaCost = second.parse()?;
                            if multiple || parsed.x_symbols != 0 {
                                return Err("unsupported second kicker cost".into());
                            }
                            second_kicker = Some(second);
                        }
                    }
                    k if k.starts_with("Replicate:") => {
                        let cost = &k["Replicate:".len()..];
                        let parsed: crate::mana::ManaCost = cost.parse()?;
                        if replicate.replace(cost).is_some() || parsed.x_symbols > 0 {
                            return Err("unsupported replicate cost".into());
                        }
                    }
                    "Infect" => keywords.infect = true,
                    "Wither" => keywords.wither = true,
                    "Compleated" => keywords.compleated = true,
                    "Persist" => keywords.persist = true,
                    "Undying" => keywords.undying = true,
                    "Rebound" => rebound = true,
                    "Shroud" => keywords.shroud = true,
                    "Hexproof" => keywords.hexproof = true,
                    "Flying" => keywords.flying = true,
                    "Shadow" => keywords.shadow = true,
                    "Fear" => keywords.fear = true,
                    "Intimidate" => keywords.intimidate = true,
                    "Horsemanship" => keywords.horsemanship = true,
                    "Skulk" => keywords.skulk = true,
                    "Reach" => keywords.reach = true,
                    "Trample" => keywords.trample = true,
                    "Vigilance" => keywords.vigilance = true,
                    "Haste" => keywords.haste = true,
                    "All creatures able to block CARDNAME do so." => keywords.lure = true,
                    "Menace" => keywords.menace = true,
                    "Riot" => {
                        keywords.riot = keywords
                            .riot
                            .checked_add(1)
                            .ok_or("too many riot abilities")?
                    }
                    k if let Some(n) = k.strip_prefix("Bloodthirst:") => {
                        if n == "X" {
                            keywords.bloodthirst_x = keywords
                                .bloodthirst_x
                                .checked_add(1)
                                .ok_or("too many variable bloodthirst abilities")?;
                        } else {
                            let count = n.parse().map_err(|_| "invalid bloodthirst number")?;
                            keywords.bloodthirst = keywords
                                .bloodthirst
                                .checked_add(count)
                                .ok_or("bloodthirst count overflow")?;
                        }
                    }
                    "Prowess" => {
                        keywords.prowess = keywords
                            .prowess
                            .checked_add(1)
                            .ok_or("too many prowess abilities")?;
                    }
                    "Exalted" => {
                        keywords.exalted = keywords
                            .exalted
                            .checked_add(1)
                            .ok_or("too many exalted abilities")?
                    }
                    "Training" => {
                        keywords.training = keywords
                            .training
                            .checked_add(1)
                            .ok_or("too many training abilities")?
                    }
                    k if k.starts_with("Afflict:") => {
                        afflict.push(
                            crate::sticker::afflict_value(k).ok_or("invalid afflict amount")?,
                        );
                    }
                    k if let Some(value) = k.strip_prefix("Bushido:") => {
                        bushido.push(value.parse().map_err(|_| "invalid bushido amount")?);
                    }
                    "Battle cry" => keywords.battle_cry = keywords.battle_cry.saturating_add(1),
                    "Mentor" => keywords.mentor = keywords.mentor.saturating_add(1),
                    "Provoke" => keywords.provoke = keywords.provoke.saturating_add(1),
                    "CARDNAME must be blocked if able." => {
                        keywords.must_be_blocked = keywords.must_be_blocked.saturating_add(1);
                    }
                    "Flanking" => {
                        keywords.flanking = keywords
                            .flanking
                            .checked_add(1)
                            .ok_or("too many flanking abilities")?
                    }
                    "First Strike" => keywords.first_strike = true,
                    "Double Strike" => keywords.double_strike = true,
                    "Indestructible" => keywords.indestructible = true,
                    "Defender" => keywords.defender = true,
                    "CARDNAME can't block." => keywords.cant_block = true,
                    _ => return Err(format!("unsupported keyword {v}")),
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("LifeReduced") => {
                if crate::ability::field(v, "PlayerTurn").is_some() {
                    if life_loss_multiplier.replace(v).is_some() {
                        return Err("multiple life loss multipliers".into());
                    }
                } else if crate::ability::field(v, "Monarch").is_some() {
                    crate::spell_script::damage::prevent_monarch_damage_life_loss(v)?;
                    prevent_monarch_damage_life_loss = true;
                } else if life_floor.replace(v).is_some() {
                    return Err("multiple damage life floors".into());
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("Explore") => {
                if explore_replacement.replace(v).is_some() {
                    return Err("multiple explore replacements".into());
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("GainLife") => {
                if life_gain_replacement.replace(v).is_some() {
                    return Err("multiple life-gain replacements".into());
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("Draw") => {
                if single_draw.replace(v).is_some() {
                    return Err("multiple draw replacements".into());
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("DrawCards") => {
                if group_draw.replace(v).is_some() {
                    return Err("multiple group draw replacements".into());
                }
                continue;
            }
            "R" if v.starts_with("Event$ AddCounter ") => {
                counter_rules.push(v);
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("DamageDone")
                && crate::ability::field(v, "Prevent") == Some("True")
                && crate::ability::field(v, "ValidTarget") == Some("Card.Self")
                && crate::ability::field(v, "ValidSource").is_none() =>
            {
                self_damage_prevention.push(crate::spell_script::damage::self_prevention(v)?);
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("DamageDone") => {
                let slot = if crate::ability::field(v, "PreventionEffect") == Some("True") {
                    if crate::ability::field(v, "ValidTarget")
                        .is_some_and(|t| t.starts_with("Card.Self"))
                    {
                        &mut counter_prevention
                    } else {
                        &mut halve_damage
                    }
                } else if crate::ability::field(v, "DamageTarget").is_some() {
                    &mut redirect_damage
                } else if crate::ability::field(v, "ValidTarget") == Some("You")
                    && crate::ability::field(v, "ValidSource").is_none()
                {
                    &mut exile_graveyard_for_damage
                } else {
                    &mut damage_multiplier
                };
                if slot.replace(v).is_some() {
                    return Err("multiple damage replacements".into());
                }
                continue;
            }
            "R" if v.starts_with("Event$ CreateToken ") => {
                if token_rule.replace(v).is_some() {
                    return Err("multiple token replacements".into());
                }
                continue;
            }
            "R" if v.starts_with("Event$ Counter") => {
                if crate::ability::field(v, "CheckSVar").is_some() {
                    uncounterable_x = Some(crate::spell_script::counter_threshold(v)?);
                } else if let Some(scope) = crate::spell_script::counter_protection(v)? {
                    if counter_protection.replace(scope).is_some() {
                        return Err("multiple creature counter protections".into());
                    }
                } else {
                    always_uncounterable = true;
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("BeginPhase")
                && crate::ability::field(v, "Phase") == Some("Untap") =>
            {
                crate::spell_script::phase_trigger::skip_all_untap_steps(v)?;
                skips_all_untap_steps = true;
                continue;
            }
            "R" if v.starts_with("Event$ Untap ") => {
                if crate::ability::field(v, "ValidCard") == Some("Permanent.nonLand") {
                    crate::spell_script::zone_triggers::nonland_untap_lock(v)?;
                    prevents_nonland_untap = true;
                    continue;
                }
                if crate::ability::field(v, "ValidCard") == Some("Permanent.EnchantedBy") {
                    crate::spell_script::aura::prevent_untap(v)?;
                    aura.prevents_untap = true;
                    continue;
                }
                crate::spell_script::vault::no_untap(v)?;
                vault.stays_tapped = true;
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("Pump")
                && crate::ability::field(v, "Cost")
                    .is_some_and(|s| s.starts_with("ExileFromGrave<"))
                && (crate::ability::field(v, "NumAtt").is_some()
                    || crate::ability::field(v, "KW") == Some("Flying"))
                && crate::ability::field(v, "ValidTgts").is_none() =>
            {
                if graveyard_pump
                    .replace(crate::spell_script::madness::graveyard_pump(v)?)
                    .is_some()
                {
                    return Err("multiple graveyard pump abilities".into());
                }
                continue;
            }
            "R" if v.starts_with("Event$ BeginTurn ") => {
                if vault_skip.replace(v).is_some() {
                    return Err("multiple turn replacements".into());
                }
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("GainControl")
                && crate::ability::field(v, "ValidTgts") == Some("Artifact")
                || crate::ability::field(v, "AB") == Some("Animate")
                    && crate::ability::field(v, "Types") == Some("Artifact") =>
            {
                crate::spell_script::zone_triggers::artifact_ability(v, &mut artifact_control)?;
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("Animate")
                && crate::ability::field(v, "ValidTgts").is_some()
                && crate::ability::field(v, "Colors").is_some()
                && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "A" if crate::ability::field(v, "PrecostDesc") == Some("Channel —") => {
                if channel.replace(v).is_some() {
                    return Err("multiple channel abilities".into());
                }
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("Destroy")
                && crate::ability::field(v, "ValidTgts")
                    == Some("Creature.dealtDamageToYouThisTurn") =>
            {
                if retaliation_cost
                    .replace(crate::spell_script::retaliation_cost(v)?)
                    .is_some()
                {
                    return Err("multiple destruction abilities".into());
                }
                continue;
            }
            "A" if matches!(
                crate::ability::field(v, "AB"),
                Some(
                    "MultiplyCounter"
                        | "PutCounterAll"
                        | "TapAll"
                        | "UntapAll"
                        | "PumpAll"
                        | "DamageAll"
                        | "AnimateAll"
                )
            ) && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "A" if matches!(
                crate::ability::field(v, "AB"),
                Some("Tap" | "Untap" | "Destroy" | "PutCounter" | "Fight" | "Pump" | "GainLife")
            ) && !crate::ability::field(v, "ValidTgts")
                .is_some_and(|v| v.starts_with("Artifact"))
                && !(crate::ability::field(v, "AB") == Some("Pump")
                    && crate::ability::field(v, "ValidTgts").is_none()
                    && crate::ability::field(v, "KW").is_none()
                    && (crate::ability::field(v, "ActivationLimit").is_none()
                        || crate::spell_script::self_pump(v, &vars).is_ok())
                    && crate::ability::field(v, "GameActivationLimit").is_none()
                    && crate::ability::field(v, "Exhaust").is_none()
                    && crate::ability::field(v, "Cost").is_none_or(|cost| {
                        !cost
                            .split_ascii_whitespace()
                            .any(|part| matches!(part, "T" | "Q"))
                    }))
                && crate::ability::field(v, "Monstrosity").is_none()
                && !(crate::ability::field(v, "AB") == Some("Destroy")
                    && crate::ability::field(v, "ValidTgts")
                        .is_some_and(|s| s.starts_with("Land"))
                    && crate::ability::field(v, "Cost") == Some("T Sac<1/CARDNAME>"))
                && matches!(
                    crate::ability::field(v, "AILogic"),
                    None | Some("MoveCounter" | "MoveCounter.IsCounterUser")
                )
                && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("DealDamage")
                && crate::ability::field(v, "Cost") == Some("SubCounter<1/P1P1>") =>
            {
                if counter_damage
                    .replace(crate::spell_script::single_target_damage(
                        v,
                        "SubCounter<1/P1P1>",
                    )?)
                    .is_some()
                {
                    return Err("multiple damage abilities costing a +1/+1 counter".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ BecomeMonarch ") => {
                if crown_cost
                    .replace(crate::spell_script::crown_cost(v)?)
                    .is_some()
                {
                    return Err("multiple monarch activations".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ RearrangeTopOfLibrary ") => {
                if top_rules
                    .rearrange
                    .replace(crate::spell_script::raker::rearrange(v)?)
                    .is_some()
                {
                    return Err("duplicate top rearrangement".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Draw ")
                && crate::ability::field(v, "AILogic") == Some("RespondToOwnActivation") =>
            {
                if top_draw.replace(v).is_some() {
                    return Err("duplicate draw and return".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Dig ")
                && crate::ability::field(v, "DestinationZone") == Some("Exile")
                && crate::ability::field(v, "Cost") == Some("T PayLife<1>") =>
            {
                crate::spell_script::raker::exile(v)?;
                top_rules.exile = true;
                continue;
            }
            "A" if v.starts_with("AB$ Dig ")
                && let Ok(rule) =
                    crate::spell_script::board_ability::library_activation(v, &vars) =>
            {
                groups.push(rule);
                continue;
            }
            "A" if v.starts_with("AB$ Blight ") => {
                if player_ability
                    .replace(crate::spell_script::blight_activation(v)?)
                    .is_some()
                {
                    return Err("multiple targeted player abilities".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Repeat ")
                && crate::ability::field(v, "AILogic") == Some("MaxXAtOppEOT") =>
            {
                if repeated_mill.replace(v).is_some() {
                    return Err("multiple repeated mill abilities".into());
                }
                continue;
            }
            "A" if (v.starts_with("AB$ LoseLife ") || v.starts_with("AB$ Discard "))
                && crate::ability::field(v, "Cost")
                    .is_some_and(|cost| cost == "T" || cost.ends_with(" T"))
                || crate::ability::field(v, "AB") == Some("Mill")
                    && crate::ability::field(v, "ValidTgts") == Some("Player")
                    && crate::ability::field(v, "Cost")
                        .is_some_and(|cost| cost == "T" || cost.ends_with(" T")) =>
            {
                if player_ability
                    .replace(crate::spell_script::targeted_player_activation(v)?)
                    .is_some()
                {
                    return Err("multiple targeted player abilities".into());
                }
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("Mill")
                && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "A" if v.starts_with("AB$ Explore ") => {
                groups.push(crate::spell_script::board_ability::compile(v)?);
                continue;
            }
            "A" if v.starts_with("AB$ AddTurn ") => {
                if crate::spell_script::vault::extra(v).is_ok() {
                    vault.extra_turn = true;
                } else {
                    groups.push(crate::spell_script::board_ability::compile(v)?);
                }
                continue;
            }
            "A" if v.starts_with("AB$ Untap ")
                && crate::ability::field(v, "ValidTgts")
                    .is_some_and(|v| v.starts_with("Artifact")) =>
            {
                if vault
                    .untap
                    .replace(crate::spell_script::vault::untap(v)?)
                    .is_some()
                {
                    return Err("multiple artifact untaps".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Untap ")
                && crate::ability::field(v, "AILogic") == Some("PreventCombatDamage") =>
            {
                if prevent_attacker.replace(v).is_some() {
                    return Err("multiple attacker untap abilities".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Untap ")
                && crate::ability::field(v, "AILogic") == Some("AtOppEOT")
                && crate::ability::field(v, "ValidTgts").is_none()
                && crate::ability::field(v, "Defined").is_none_or(|value| value == "Self") =>
            {
                groups.push(crate::spell_script::board_ability::compile(v)?);
                continue;
            }
            "A" if v.starts_with("AB$ Effect ")
                && (crate::ability::field(v, "Duration") == Some("UntilHostLeavesPlayOrEOT")
                    || crate::ability::field(v, "ValidTgts") == Some("Any"))
                && crate::ability::field(v, "ReplacementEffects").is_some()
                && crate::ability::field(v, "RememberObjects") == Some("Targeted") =>
            {
                if split_damage.replace(v).is_some() {
                    return Err("multiple damage redirection abilities".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Effect ")
                && crate::ability::field(v, "AILogic") == Some("MakeUnblockable") =>
            {
                if evade.replace(v).is_some() {
                    return Err("multiple evasion abilities".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Effect ")
                && crate::ability::field(v, "Triggers").is_some()
                && crate::ability::field(v, "ValidTgts").is_none() =>
            {
                if spell_return.replace(v).is_some() {
                    return Err("duplicate next-spell return ability".into());
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("Moved")
                && crate::ability::field(v, "Origin") == Some("Graveyard,Library")
                && crate::ability::field(v, "Destination") == Some("Battlefield")
                && crate::ability::field(v, "Prevent") == Some("True") =>
            {
                let rule = crate::spell_script::entry_restriction(v)?;
                if entry_restriction.replace(rule).is_some() {
                    return Err("duplicate graveyard and library entry restriction".into());
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("Moved")
                && crate::ability::field(v, "Destination") == Some("Graveyard") =>
            {
                if replace_graveyard.replace(v).is_some() {
                    return Err("multiple graveyard replacements".into());
                }
                continue;
            }
            "R" if crate::ability::field(v, "FoundSearchingLibrary").is_some() => {
                if search_exile.replace(v).is_some() {
                    return Err("multiple library search replacements".into());
                }
                continue;
            }
            "R" if v.starts_with("Event$ Moved") => {
                if land_entry.replace(v).is_some() {
                    return Err("multiple entry replacements".into());
                }
                continue;
            }
            "R" if crate::ability::field(v, "Event") == Some("RollDice") => {
                if extra_die.replace(v).is_some() {
                    return Err("multiple printed extra die replacements".into());
                }
                continue;
            }
            "R" => {
                match crate::spell_script::cant_happen(v)? {
                    ("GameWin", true) => cant_win = true,
                    ("GameWin", false) => opponents_cant_win = true,
                    ("GameLoss", true) => cant_lose = true,
                    ("GameLoss", false) => opponents_cant_lose = true,
                    _ => unreachable!(),
                }
                continue;
            }
            "A" if v.starts_with("AB$ PutCounter ")
                && crate::ability::field(v, "Monstrosity").is_some() =>
            {
                if monstrosity.replace(v).is_some() {
                    return Err("multiple monstrosity abilities".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Draw ")
                && crate::ability::field(v, "Forecast") == Some("True") =>
            {
                if forecast
                    .replace(crate::spell_script::forecast_draw(v)?)
                    .is_some()
                {
                    return Err("multiple forecast abilities".into());
                }
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("DealDamage")
                && (crate::ability::field(v, "ValidTgts") == Some("Any")
                    && crate::ability::field(v, "Cost") != Some("T")
                    && crate::ability::field(v, "Cost") != Some("Sac<1/Creature>")
                    || crate::ability::field(v, "ValidTgts") == Some("Creature.attacking")
                    || crate::ability::field(v, "ValidTgts") == Some("Creature")
                        && crate::ability::field(v, "Cost")
                            .is_some_and(|cost| cost.ends_with(" Sac<1/CARDNAME>"))
                    || crate::ability::field(v, "Defined") == Some("Player.Opponent")
                    || crate::ability::field(v, "DividedAsYouChoose")
                        == Some("Count$CardPower"))
                && let Ok(rule) = crate::spell_script::board_ability::compile(v) =>
            {
                groups.push(rule);
                continue;
            }
            "A" if v.starts_with("AB$ DealDamage ")
                && crate::ability::field(v, "Cost") == Some("Sac<1/Creature>") =>
            {
                if sacrifice_creature_damage
                    .replace(crate::spell_script::single_target_damage(
                        v,
                        "Sac<1/Creature>",
                    )?)
                    .is_some()
                {
                    return Err("multiple sacrifice damage abilities".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Animate ")
                && crate::ability::field(v, "Defined") == Some("Self") =>
            {
                if animation.replace(v).is_some() {
                    return Err("multiple self animations".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ CopyPermanent ")
                && crate::ability::field(v, "Defined") == Some("Self") =>
            {
                if discard_to_copy
                    .replace(crate::spell_script::discard_to_copy(v)?)
                    .is_some()
                {
                    return Err("multiple discard copy abilities".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Proliferate ") => {
                if proliferate_cost
                    .replace(crate::spell_script::counters::proliferate_cost(v)?)
                    .is_some()
                {
                    return Err("multiple proliferate activations".into());
                }
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("ChangeZone")
                && crate::ability::field(v, "Origin") == Some("Battlefield")
                && crate::ability::field(v, "Destination") == Some("Exile")
                && crate::ability::field(v, "RememberTargets") == Some("True")
                && crate::ability::field(v, "SubAbility").is_some() =>
            {
                blink_activations.push(v);
                continue;
            }
            "A" if v.starts_with("AB$ PeekAndReveal ")
                && crate::ability::mana::ActivatedMana::read(script, v)?.adds_mana =>
            {
                if library_mana
                    .replace(crate::spell_script::parley_mana(script, v)?)
                    .is_some()
                {
                    return Err("multiple library-moving activations".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ ChangeZone ")
                && crate::ability::field(v, "Origin") == Some("Graveyard")
                && crate::ability::field(v, "Destination") == Some("Exile")
                && crate::ability::field(v, "ValidTgts").is_some()
                && crate::ability::field(v, "Cost").is_some_and(|cost| {
                    cost.split_whitespace().any(|part| part == "T")
                        || cost.parse::<ManaCost>().is_ok()
                }) =>
            {
                graveyard_exilers.push(v);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("Effect")
                && crate::ability::field(v, "Cost") == Some("Exile<1/CARDNAME>")
                && crate::ability::field(v, "TgtZone") == Some("Graveyard") =>
            {
                graveyard_exilers.push(v);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("ChangeZone")
                && crate::ability::field(v, "Origin") == Some("Graveyard")
                && matches!(
                    crate::ability::field(v, "Destination"),
                    Some("Hand" | "Library")
                )
                && crate::ability::field(v, "ValidTgts").is_some()
                && crate::ability::field(v, "ActivationZone").is_none()
                && crate::ability::field(v, "Planeswalker").is_none() =>
            {
                recovery_lines.push(v);
                continue;
            }
            "A" if v.starts_with("AB$ Mana ")
                && !crate::ability::mana::ActivatedMana::read(script, v)?.is_mana_ability =>
            {
                if library_mana
                    .replace(crate::spell_script::library_mana(script, v)?)
                    .is_some()
                {
                    return Err("multiple library-moving activations".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Mana ")
                && let Some(filter) = crate::spell_script::storage_mana(v, script)? =>
            {
                mana_abilities.push(crate::spell_script::CompiledMana::Filter(filter));
                continue;
            }
            "A" if v.starts_with("AB$ ManaReflected ")
                || crate::spell_script::is_artifact_reveal_mana(v)
                || v.starts_with("AB$ Mana ")
                    && (crate::ability::field(v, "IsPresent")
                        .is_some_and(|present| present != "Artifact.YouCtrl")
                        || v.contains("ConditionCheckSVar$")
                        || crate::ability::field(v, "Amount")
                            .is_some_and(|s| s.parse::<u16>().is_err())
                        || crate::ability::field(v, "Produced") == Some("Combo ColorIdentity")) =>
            {
                if let Some(filter) = crate::spell_script::counted_mana(v, script)? {
                    mana_abilities.push(crate::spell_script::CompiledMana::Filter(filter));
                    continue;
                }
                if dynamic_mana.replace(v).is_some() {
                    return Err("multiple conditional mana abilities".into());
                }
                continue;
            }
            "A" if v.starts_with("AB$ Mana ") => {
                mana_abilities.push(crate::spell_script::mana_ability(v, script)?);
                continue;
            }
            "A" if matches!(
                crate::ability::field(v, "AB"),
                Some("Scry" | "Surveil" | "Draw")
            ) || crate::ability::field(v, "AB") == Some("ChangeZone")
                && crate::ability::field(v, "Origin") == Some("Library")
                && crate::ability::field(v, "Destination") == Some("Hand")
                && !crate::spell_script::is_basic_land_search(v) =>
            {
                library_activations.push(v);
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("ChangeZoneAll")
                && crate::ability::field(v, "ChangeType") == Some("Card.ExiledWithSource")
                && crate::ability::field(v, "Origin") == Some("Exile")
                && crate::ability::field(v, "Destination") == Some("Hand") =>
            {
                if return_draw_exile.replace(v).is_some() {
                    return Err("duplicate linked draw exile activation".into());
                }
                continue;
            }
            "A" if crate::ability::field(v, "AB") == Some("Pump")
                && crate::ability::field(v, "Defined") == Some("Self")
                && crate::ability::field(v, "KW") == Some("Indestructible")
                && crate::ability::field(v, "Cost")
                    .is_some_and(|cost| cost.starts_with("PayLife<"))
                && crate::ability::field(v, "SubAbility").is_some() =>
            {
                if indestructible_then_tap.replace(v).is_some() {
                    return Err("duplicate self-indestructible activation".into());
                }
                continue;
            }
            "SVar" => {
                let (key, value) = v.split_once(':').ok_or("malformed SVar")?;
                if vars
                    .insert(key, value)
                    .is_some_and(|earlier| earlier != value)
                {
                    return Err(format!("duplicate SVar {key}"));
                }
                continue;
            }
            "S" => {
                statics.push(v);
                continue;
            }
            "T" if matches!(
                crate::ability::field(v, "Mode"),
                Some("RolledDie" | "RolledDieOnce")
            ) =>
            {
                rolled_die_triggers.push(v);
                continue;
            }
            "T" if matches!(
                crate::ability::field(v, "Mode"),
                Some("FlippedCoin" | "FlippedCoinOnce")
            ) =>
            {
                coin_triggers.push(v);
                continue;
            }
            "T" if crate::ability::field(v, "Mode") == Some("SeekAll") => {
                seek_triggers.push(v);
                continue;
            }
            "T" => {
                triggers.push(v);
                continue;
            }
            "Name" | "ManaCost" | "Types" | "PT" | "A" | "Colors" | "Loyalty" | "Defense" => {}
            // Commander eligibility is read from the matching Oracle text by Printed::can_lead.
            "Text" if v == "CARDNAME can be your commander." => continue,
            "Text" if intrinsic_land_mana_text(script, v) => continue,
            _ => return Err(format!("unsupported card field {line}")),
        }
        if fields.insert(k, v).is_some() {
            return Err(format!("duplicate field {k}"));
        }
    }
    for line in special_board_activations {
        match crate::spell_script::board_ability::special_activation(line, &vars) {
            Ok(rule) => groups.push(rule),
            Err(_) if fields.insert("A", line).is_none() => (),
            Err(e) => return Err(e),
        }
    }
    for line in blink_activations {
        groups.push(crate::spell_script::board_ability::blink(line, &vars)?);
    }
    for line in source_choices {
        groups.push(crate::spell_script::board_ability::choose_source(
            line, &vars,
        )?);
    }
    for line in counter_animations {
        groups.push(crate::spell_script::board_ability::counter_animation(
            line, &vars,
        )?);
    }
    for line in combat_activations {
        let ability = if crate::ability::field(line, "AB") == Some("RemoveFromCombat") {
            crate::spell_script::board_ability::remove_from_combat(line, &vars)?
        } else {
            crate::spell_script::board_ability::extra_combat(line, &vars)?
        };
        groups.push(ability);
    }
    for line in library_activations {
        if draw_activation.is_none()
            && crate::ability::field(line, "AB") == Some("Draw")
            && let Ok(rule) = crate::spell_script::draw_ability(line, &vars)
        {
            draw_activation = Some(rule);
            continue;
        }
        match crate::spell_script::board_ability::library_activation(line, &vars) {
            Ok(rule) => groups.push(rule),
            Err(_) if fields.insert("A", line).is_none() => (),
            Err(e) => return Err(e),
        }
    }
    if let Some(line) = return_draw_exile {
        groups.push(crate::spell_script::board_ability::return_draw_exile(
            line, &vars,
        )?);
    }
    if let Some(line) = indestructible_then_tap {
        groups.push(crate::spell_script::board_ability::indestructible_then_tap(
            line, &vars,
        )?);
    }
    let mut recovery = Vec::new();
    for line in recovery_lines {
        match crate::spell_script::graveyard_recovery::compile(line, &vars) {
            Ok(abilities) => recovery.extend(abilities),
            Err(_) if fields.insert("A", line).is_none() => (),
            Err(e) => return Err(e),
        }
    }
    let mut exile_abilities = Vec::new();
    for line in graveyard_exilers {
        match crate::spell_script::graveyard_play::exiler(line, &vars) {
            Ok(ability) => exile_abilities.push(ability),
            Err(_) if fields.insert("A", line).is_none() => (),
            Err(e) => return Err(e),
        }
    }
    let name = *fields.get("Name").ok_or("missing card name")?;
    let types = *fields.get("Types").ok_or("missing types")?;
    let raw_cost = *fields.get("ManaCost").ok_or("missing mana cost")?;
    let mut card = Card::plain(name);
    card.entry_restriction = entry_restriction;
    if let Some(line) = extra_die {
        crate::spell_script::dice::extra_die(line, &vars)?;
        card.extra_die_ignore_lowest = true;
    }
    card.dice_triggers = rolled_die_triggers
        .into_iter()
        .map(|trigger| crate::spell_script::dice::trigger(trigger, &vars))
        .collect::<Result<_, _>>()?;
    card.coin_triggers = coin_triggers
        .into_iter()
        .map(|trigger| crate::spell_script::phase_trigger::coin_trigger(trigger, &vars))
        .collect::<Result<_, _>>()?;
    card.seek_token_triggers = seek_triggers
        .into_iter()
        .map(|trigger| crate::spell_script::seek::token_trigger(trigger, &vars))
        .collect::<Result<_, _>>()?;
    if types.split_whitespace().any(|ty| ty == "Attraction") {
        let key = visit.ok_or("missing Attraction Visit effect")?;
        let (attraction, lights) = crate::spell_script::attraction::compile(
            key,
            &vars,
            attraction_lights,
            attraction_variants,
        )?;
        card.attraction = Some(std::sync::Arc::new(attraction));
        card.attraction_lights = lights;
    } else if visit.is_some() || attraction_lights.is_some() || attraction_variants != [0; 6] {
        return Err("Visit and Attraction lights require an Attraction".into());
    }
    card.ai_avoids_phyrexian_life = fields
        .get("A")
        .is_some_and(|a| crate::ability::field(a, "AIPhyrexianPayment") == Some("Never"));
    if layout == Some("Meld") {
        let partner = *fields.get("MeldPair").ok_or("missing meld partner")?;
        let face = if let Some(line) = meld_activation {
            let back = combined.take().ok_or("missing combined meld face")?;
            let (ability, pair) =
                crate::spell_script::board_ability::meld(line, &vars, name, partner, back.name)?;
            groups.push(ability);
            crate::game::meld::Face::Primary {
                pair,
                phase: None,
                back: Box::new(back),
            }
        } else {
            crate::game::meld::Face::Partner(partner)
        };
        card.meld = Some(std::sync::Arc::new(face));
    }
    card.graveyard_recovery = recovery.into();
    card.graveyard_exilers = exile_abilities.into();
    card.script = script;
    card.partner_cast_preference = vars
        .get("AICastPreference")
        .copied()
        .filter(|s| crate::ability::field(s, "MustHaveInHand").is_some());
    if let Some(chapters) = chapters {
        card.chapters = crate::spell_script::saga::compile(chapters, &vars)?;
    }
    card.loyalty_abilities = loyalty_lines
        .into_iter()
        .map(|line| crate::spell_script::loyalty::compile(line, &vars))
        .collect::<Result<Vec<_>, _>>()?
        .into();
    card.discard_to_copy = discard_to_copy.map(std::sync::Arc::new);
    card.enters_with_ice = ice;
    card.cascade = cascade;
    card.annihilator = annihilator.into_boxed_slice();
    card.suspend = suspend;
    card.rebound = rebound;
    card.blitz_cost = blitz.map(std::sync::Arc::new);
    card.mutate_cost = mutate.map(std::sync::Arc::new);
    card.evoke_cost = evoke.map(std::sync::Arc::new);
    card.dash_cost = dash.map(std::sync::Arc::new);
    card.warp_cost = warp.map(std::sync::Arc::new);
    card.morph = morph.map(std::sync::Arc::new);
    card.hand_searches = hand_searches;
    card.room_key = room_key;
    card.deferral = deferral.map(std::sync::Arc::new);
    card.sacrifice_creature_damage = sacrifice_creature_damage;
    card.self_animation = animation
        .map(|raw| crate::spell_script::animation::compile(raw, &vars).map(std::sync::Arc::new))
        .transpose()?;
    card.forecast = forecast.map(std::sync::Arc::new);
    card.channel = channel
        .map(|raw| crate::spell_script::channel::compile(raw, &vars).map(std::sync::Arc::new))
        .transpose()?;
    card.ninjutsu = ninjutsu.map(std::sync::Arc::new);
    card.reinforce = reinforce.map(std::sync::Arc::new);
    if let Some(raw) = repeated_mill
        && player_ability
            .replace(crate::spell_script::mill_repeat::compile(raw, &vars)?)
            .is_some()
    {
        return Err("multiple targeted player abilities".into());
    }
    card.player_ability = player_ability.map(std::sync::Arc::new);
    if fields.get("A").is_some_and(|script| {
        crate::ability::field(script, "AB") == Some("ChangeZone")
            && crate::ability::field(script, "ActivationZone") == Some("Graveyard")
            && crate::ability::field(script, "Destination") == Some("Hand")
            && crate::ability::field(script, "CheckSVar").is_some()
    }) {
        let ability =
            crate::spell_script::return_after_opponent_damage(fields.remove("A").unwrap(), &vars)?;
        if graveyard_ability.replace(ability).is_some() {
            return Err("multiple graveyard activations".into());
        }
    }
    card.graveyard_ability = graveyard_ability.map(std::sync::Arc::new);
    card.scavenge = scavenge.map(std::sync::Arc::new);
    card.cycling = cycling;
    if let Some(i) = triggers
        .iter()
        .position(|t| crate::ability::field(t, "Mode") == Some("Cycled"))
    {
        if card.cycling.is_none() {
            return Err("unsupported cycling trigger without cycling cost".into());
        }
        let trigger = triggers.remove(i);
        if let Some(action) = crate::ability::field(trigger, "Execute")
            .and_then(|name| vars.get(name))
            .filter(|action| crate::ability::field(action, "DB") == Some("Counter"))
        {
            card.cycling_counter = Some(crate::spell_script::cycling_counter(trigger, action)?);
        } else {
            card.cycling_random_discard =
                Some(crate::spell_script::cycling_discard(trigger, &vars)?);
        }
    }
    card.cycling_life = cycling_life;
    card.dredge = dredge;
    card.madness_cost = madness_cost;
    card.convoke = convoke;
    card.delve = delve;
    card.assist = assist;
    card.improvise = improvise;
    if !affinities.is_empty() {
        card.affinities = affinities.into();
    }
    card.marked_for_sacrifice = vars.contains_key("SacMe");
    card.creature_trigger_score = if vars.contains_key("EndOfTurnLeavePlay") {
        -50
    } else {
        10 * triggers
            .iter()
            .filter(|t| {
                crate::ability::field(t, "TriggerDescription")
                    .is_some_and(|s| s.starts_with("Landfall"))
            })
            .count() as i32
    };
    card.enters_with_x_charge = charge_x;
    card.enters_with_charge = entry_charge;
    card.enters_with_depletion = entry_depletion;
    card.enters_with_mining = entry_mining;
    card.enters_with_storage = entry_storage;
    card.enters_with_wish = entry_wish;
    card.sunburst = sunburst.then(|| {
        if types.split_whitespace().any(|ty| ty == "Creature") {
            (StatCounter::Plus, 1)
        } else {
            (StatCounter::Charge, 1)
        }
    });
    if entry_color_counters_y {
        let multiplier = match vars.get("Y").copied() {
            Some("Count$Converge") => 1,
            Some("SVar$X/Twice") if vars.get("X") == Some(&"Count$Converge") => 2,
            _ => return Err("unsupported converge counter amount".into()),
        };
        if card
            .sunburst
            .replace((StatCounter::Plus, multiplier))
            .is_some()
        {
            return Err("multiple converge counter grants".into());
        }
    }
    if grave_creature_counters {
        if vars.get("X") == Some(&"Count$xPaid")
            && script.lines().any(|s| s == "K:etbCounter:P1P1:X")
        {
            card.enters_with_x_plus = true;
        } else if vars.get("X") == Some(&"Count$Converge") && card.sunburst.is_none() {
            card.sunburst = Some((StatCounter::Plus, 1));
        } else if vars.get("X") == Some(&"Count$ValidGraveyard Creature.YouCtrl") {
            card.graveyard_creature_counters = true;
        } else if card.delve
            && vars.get("X")
                == Some(&"Count$ValidExile Instant.ExiledWithSource,Sorcery.ExiledWithSource")
        {
            card.counters_for_delved_spells = true;
        } else if let Some((escaped, normal)) = vars
            .get("X")
            .and_then(|x| x.strip_prefix("Count$Escaped."))
            .and_then(|c| c.split_once('.'))
        {
            if escape_entry_counters
                .replace((
                    normal.parse().map_err(|_| "invalid entry counters")?,
                    escaped
                        .parse()
                        .map_err(|_| "invalid escaped entry counters")?,
                ))
                .is_some()
            {
                return Err("duplicate escaped entry counters".into());
            }
        } else {
            return Err("unsupported variable entry counters".into());
        }
    }

    card.uncounterable_from_x = uncounterable_x;
    card.uncounterable = always_uncounterable;
    card.counter_protection = counter_protection;
    card.flashback_sacrifice = flashback_sacrifice;
    card.flashback_three_creatures = flashback_three_creatures;
    card.flashback_mana = flashback_mana;
    card.flashback_life = flashback_life;
    card.creature_cast = creature_cast;
    card.escape = escape;
    card.escape_entry_counters = escape_entry_counters;
    card.counters_unless_cast_from_hand = counters_unless_cast_from_hand.unwrap_or(0);
    if let Some(key) = opening_action {
        let line = vars.get(key).ok_or("missing opening hand action")?;
        if crate::ability::field(line, "DB") == Some("Reveal") {
            card.opening_counter_fee =
                Some(crate::spell_script::opening_hand_counter_fee(line, &vars)?);
        } else {
            crate::spell_script::opening_hand_entry(line)?;
            card.may_begin_on_battlefield = true;
        }
    }
    card.replicate = replicate;
    card.kicker = kicker;
    card.second_kicker = second_kicker;
    card.additional_costs = additional_costs.unwrap_or_default();
    card.no_mana_cost = raw_cost == "no cost";
    if !card.no_mana_cost {
        card.cost = raw_cost.parse()?;
    }
    card.colors = crate::deck::front_colors(raw_cost, fields.get("Colors").copied(), devoid)?;
    card.enters_with_counters = enters_with_counters;
    card.entry_rule_counters = entry_rule_counters;
    card.modular = modular.into();
    card.enters_with_minus_counters = enters_with_minus_counters;
    if let Some(&line) = fields.get("A")
        && crate::ability::field(line, "AB") == Some("Pump")
        && crate::ability::field(line, "SubAbility")
            .and_then(|v| vars.get(v))
            .and_then(|draw| crate::ability::field(draw, "NumCards"))
            .and_then(|value| vars.get(value))
            == Some(&"Targeted$CardNumNotedTypes")
    {
        groups.push(crate::spell_script::board_ability::draw_for_noted_types(
            line, &vars,
        )?);
        fields.remove("A");
    }
    if !class_keywords.is_empty() {
        use crate::spell_script::board_ability::{ClassGrant, class_level};
        if !types.split_whitespace().any(|ty| ty == "Class") {
            return Err("Class levels require a Class permanent".into());
        }
        let mut levels = class_keywords
            .into_iter()
            .map(|line| class_level(line, &vars))
            .collect::<Result<Vec<_>, _>>()?;
        levels.sort_unstable_by_key(|(level, ..)| *level);
        for (index, (level, activation, grant)) in levels.into_iter().enumerate() {
            if usize::from(level) != index + 2 {
                return Err("Class levels must be consecutive".into());
            }
            groups.push(activation);
            match grant {
                ClassGrant::PlayTopAfterSpell => {
                    top_rules.cast_after_spell_at_level.get_or_insert(level);
                }
                ClassGrant::SpellCost(rule) => card.spell_cost_rules.push(rule),
            }
        }
    }
    for (index, group) in groups.iter_mut().enumerate() {
        if let Some(limit) = &mut group.activation_limit {
            limit.ability = crate::game::board_ability::AbilityId::printed(script, index);
        }
    }
    card.board_abilities = groups.into();
    let mut cast_triggers = Vec::new();
    let mut self_cast_zone_triggers = Vec::new();
    for trigger in triggers.extract_if(.., |trigger| {
        let mode = crate::ability::field(trigger, "Mode");
        if matches!(mode, Some("SpellCopy" | "SpellCastOrCopy")) {
            return true;
        }
        mode == Some("SpellCast")
            && crate::ability::field(trigger, "Execute")
                .and_then(|effect| vars.get(effect))
                .filter(|effect| crate::ability::field(effect, "DB") == Some("Pump"))
                .and_then(|effect| crate::ability::field(effect, "NumAtt"))
                .and_then(|amount| vars.get(amount.trim_start_matches('+')))
                == Some(&"Count$TriggeredManaCostGeneric")
    }) {
        cast_triggers.push(crate::spell_script::battlefield_cast_trigger(
            trigger, &vars,
        )?);
    }
    card.cumulative_upkeep = cumulative_upkeep.map(std::sync::Arc::new);
    card.split_damage = split_damage
        .map(|line| crate::spell_script::split_damage::ability(line, &vars))
        .transpose()?
        .map(std::sync::Arc::new);
    card.retaliation_cost = retaliation_cost.map(std::sync::Arc::new);
    card.counter_damage = counter_damage;
    card.outlast_cost = outlast.map(std::sync::Arc::new);
    card.graveyard_pump = graveyard_pump;
    card.spell_return_cost = spell_return
        .map(|line| crate::spell_script::spell_return::activation(line, &vars))
        .transpose()?
        .map(std::sync::Arc::new);
    card.fading = fading;
    card.types = types;
    card.landwalk_qualities = crate::game::landwalk::land_qualities(types);
    if proliferate_cost.is_some()
        && !["Land", "Creature", "Artifact", "Enchantment"]
            .iter()
            .any(|ty| card.has_type(ty))
    {
        return Err("unsupported proliferate source".into());
    }
    if let Some((cost, taps)) = proliferate_cost {
        card.proliferate_cost = Some(cost);
        card.proliferate_taps = taps;
    }
    use crate::spell_script::counters;
    if let Some(rule) = counter_prevention {
        card.counter_prevention = Some(crate::spell_script::damage::counter_prevention(
            rule, &vars,
        )?);
    }
    if let Some(rule) = halve_damage {
        crate::spell_script::halve_controlled_damage(rule, &vars)?;
        card.halves_incoming_damage = true;
    }
    if let Some(rule) = redirect_damage {
        crate::spell_script::redirect_to_self(rule, &vars)?;
        card.redirects_incoming_damage = true;
    }
    card.self_damage_prevention = self_damage_prevention.into();
    card.damage_multiplier = damage_multiplier
        .map(|rule| crate::spell_script::damage_multiplier(rule, &vars))
        .transpose()?;
    if let Some(rule) = exile_graveyard_for_damage {
        crate::spell_script::damage::exile_graveyard_for_damage(rule, &vars)?;
        card.damage_rules.exile_graveyard_for_damage = true;
    }
    card.counter_replacements = counter_rules
        .into_iter()
        .map(|r| counters::add_counter(r, &vars))
        .collect::<Result<_, _>>()?;
    card.token_multiplier = token_rule
        .map(|r| counters::token_multiplier(r, &vars))
        .transpose()?;
    if let Some(key) = creature_copy {
        let action = vars.get(key).ok_or("missing creature copy ability")?;
        if crate::ability::field(action, "ChoiceZone") == Some("Graveyard") {
            card.graveyard_copy = Some(crate::spell_script::graveyard_copy(action, &vars)?);
        } else {
            card.copy_entry_rule = crate::spell_script::permanent_copy(action, &vars)?;
            card.copy_creature_on_entry = true;
        }
    }
    if let Some(action) = entry_rule
        .and_then(|r| r.strip_prefix("ETBReplacement:Other:"))
        .and_then(|k| vars.get(k))
        && layout == Some("Prepare")
        && crate::ability::field(action, "Attributes") == Some("Prepared")
    {
        crate::spell_script::prepared_entry(action)?;
        card.enters_prepared = true;
        entry_rule = None;
    }
    if !ward.is_empty() {
        card.printed_ward = Some(ward.into());
    }
    if card.is_land()
        && let Some(action) = entry_rule
            .and_then(|r| r.strip_prefix("ETBReplacement:Other:"))
            .and_then(|k| vars.get(k))
        && let Some(choice) = crate::spell_script::cast_restriction::mana_color_entry(action)?
    {
        card.entry_choice = Some(choice);
        entry_rule = None;
    }
    if let Some(rule) = entry_rule
        && let Some(choice) = crate::spell_script::cast_restriction::entry(rule, &vars)?
    {
        card.entry_choice = Some(choice);
        entry_rule = None;
    }
    if let Some(action) = entry_rule
        .and_then(|r| r.strip_prefix("ETBReplacement:Other:"))
        .and_then(|k| vars.get(k))
        && crate::ability::field(action, "Mode") == Some("TurnFaceDown")
    {
        crate::spell_script::morph::turn_down_others(action)?;
        card.turn_down_others_on_entry = true;
        entry_rule = None;
    }
    card.grant_entry_counters = entry_rule
        .map(|r| counters::entry_counters(r, &vars))
        .transpose()?;
    if let Some(r) = replace_graveyard {
        if crate::ability::field(r, "ValidLKI").is_some_and(|rule| rule != "Creature.OppCtrl") {
            card.exile_death_token = Some(crate::spell_script::death::exile_for_token(r, &vars)?);
        } else if crate::ability::field(r, "ReplaceWith")
            .and_then(|k| vars.get(k))
            .is_some_and(|action| crate::ability::field(action, "Destination") == Some("Exile"))
        {
            card.graveyard_exile_rule = Some(crate::spell_script::death::exile_instead(r, &vars)?);
        } else {
            crate::spell_script::death::shuffle_instead(r, &vars)?;
            card.shuffle_instead_of_graveyard = true;
        }
    }
    if let Some(replacement) = land_entry {
        if !["Land", "Creature", "Artifact", "Enchantment"]
            .iter()
            .any(|ty| card.has_type(ty))
        {
            return Err("unsupported entry replacement host".into());
        }
        let action = crate::ability::field(replacement, "ReplaceWith")
            .and_then(|s| vars.get(s))
            .and_then(|s| crate::ability::field(s, "DB"));
        match action {
            Some("Discard") => {
                crate::spell_script::land_discard::entry(replacement, &vars)?;
                card.discard_land_to_enter = true;
            }
            Some("Sacrifice" | "SacrificeAll") if card.is_land() => {
                card.land_entry_replacement = Some(
                    crate::spell_script::land_entry_sacrifice::replacement(replacement, &vars)?,
                );
            }
            _ => card.tap_on_entry = Some(crate::spell_script::tap_on_entry(replacement, &vars)?),
        }
    }
    if let Some(r) = vault_skip {
        crate::spell_script::vault::skip(r, &vars)?;
        vault.skip_to_untap = true;
    }
    vault.unblockable = evade
        .map(|r| crate::spell_script::vault::unblockable(r, &vars))
        .transpose()?;
    if let Some(r) = prevent_attacker {
        vault.prevent_attacker_damage = Some(crate::spell_script::vault::prevent_attacker_damage(
            r, &vars,
        )?);
    }
    card.vault = vault;
    card.prevents_nonland_untap = prevents_nonland_untap;
    card.skips_all_untap_steps = skips_all_untap_steps;
    if let Some(cost) = equip_cost {
        if !types.split_whitespace().any(|t| t == "Equipment") {
            return Err("unsupported equip host".into());
        }
        card.equipment = Some(Equipment {
            equip_cost: cost,
            ..Default::default()
        });
    }
    for trigger in equipment_entry_triggers {
        if !card.has_type("Equipment") {
            return Err("unsupported equipment token attachment host".into());
        }
        card.push_entry_trigger(trigger);
    }
    if let Some(cost) = fortify_cost {
        if !card.has_type("Fortification") {
            return Err("unsupported fortify host".into());
        }
        let mut rule = crate::game::artifact_attachments::Fortification {
            cost,
            ..Default::default()
        };
        if let Some(index) = triggers.iter().position(|&line| {
            crate::ability::field(line, "Mode") == Some("Taps")
                && crate::ability::field(line, "ValidCard") == Some("Land.FortifiedBy")
        }) {
            rule.when_land_taps = Some(crate::spell_script::artifact_attachments::fortified_tap(
                triggers.remove(index),
                &vars,
            )?);
        }
        card.fortification = Some(rule);
    }
    if (keywords.storm || replicate.is_some())
        && !card.has_type("Instant")
        && !card.has_type("Sorcery")
    {
        return Err("unsupported permanent spell with a copy trigger".into());
    }
    if (keywords.ascend || keywords.storied)
        && !types.split_whitespace().any(|t| {
            matches!(
                t,
                "Artifact" | "Enchantment" | "Creature" | "Land" | "Planeswalker" | "Battle"
            )
        })
    {
        return Err("unsupported spell designation condition".into());
    }
    if let Some((kind, power)) = tap_keyword {
        let mut ability = crate::spell_script::animation::compile_tap_ability(
            kind,
            power,
            fields.get("PT").copied(),
            &mut statics,
            &mut triggers,
            &vars,
        )?;
        if let Some(form) = &mut ability.form {
            let form = std::sync::Arc::make_mut(form);
            form.lifelink = lifelink;
            form.deathtouch = deathtouch;
        }
        card.tap_creatures = Some(std::sync::Arc::new(ability));
    }
    card.keywords = keywords;
    if !afflict.is_empty() {
        card.printed_afflict = Some(afflict.into());
    }
    card.bushido = bushido.into();
    card.all_creature_types = changeling;
    card.wall = card.has_type("Wall");
    if let Some(draw) = top_draw {
        crate::spell_script::raker::draw(draw, &vars)?;
        top_rules.return_after_draw = true;
    }
    if artifact_control != Default::default() {
        card.artifact_control = Some(std::sync::Arc::new(artifact_control));
    }
    card.library_top = top_rules;
    card.crown_cost = crown_cost;
    let mut cast_restrictions = Vec::new();
    let mut alternative_costs = Vec::new();
    let mut anthems = Vec::new();
    let mut presence_pumps = Vec::new();
    let mut trigger_rules = Vec::new();
    let mut source_trigger_rules = Vec::new();
    let mut activation_cost_reductions = Vec::new();
    for ability in statics {
        if crate::ability::field(ability, "Mode") == Some("FlipCoinDoubler") {
            crate::spell_script::coin_flip_doubler(ability)?;
            if std::mem::replace(&mut card.doubles_coin_flips, true) {
                return Err("duplicate coin flip doubler".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Condition") == Some("MaxSpeed")
            && crate::ability::field(ability, "AddAbility").is_some()
        {
            card.mana_filters
                .push(crate::spell_script::max_speed_mana(ability, &vars)?);
            continue;
        }
        if crate::ability::field(ability, "AffectedDefined") == Some("Equipped")
            && crate::ability::field(ability, "AddAbility").is_some()
        {
            let grant = crate::spell_script::board_ability::equipment_grant(ability, &vars)?;
            if card.equipment_board_ability.replace(grant.into()).is_some() {
                return Err("multiple activated abilities granted by Equipment".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("OptionalAttackCost")
            && crate::ability::field(ability, "Cost") == Some("Exert<1/CARDNAME>")
            && let Ok(()) = crate::spell_script::board_ability::exert_extra_combat(ability, &vars)
        {
            if std::mem::replace(&mut card.exert_for_extra_combat, true) {
                return Err("duplicate exert ability for additional combat".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("Continuous")
            && crate::ability::field(ability, "Affected").is_some_and(|s| s.contains("YouCtrl"))
            && crate::ability::field(ability, "AddAbility").is_some()
        {
            let grant = crate::spell_script::board_ability::controlled_grant(ability, &vars)?;
            if card.controlled_board_grant.replace(grant.into()).is_some() {
                return Err("duplicate controlled activated ability grant".into());
            }
            continue;
        }
        if crate::ability::field(ability, "ControlOpponentsSearchingLibrary").is_some() {
            crate::spell_script::library_search::controller(ability)?;
            let replacement = search_exile
                .take()
                .ok_or("missing opposing search replacement")?;
            crate::spell_script::library_search::exile(replacement, &vars)?;
            card.controls_opposing_searches = true;
            continue;
        }
        if crate::ability::field(ability, "MayPlay") == Some("True")
            && matches!(
                crate::ability::field(ability, "Affected"),
                Some("Card.ExiledWithSource" | "Card.ExiledWithSource+ThisTurnEntered")
            )
            && matches!(
                crate::ability::field(ability, "MayPlayPlayer"),
                Some("Exiler" | "CardOwner")
            )
        {
            let permission = crate::spell_script::draw_exile::permission(ability)?;
            if card.draw_exile_permission.replace(permission).is_some() {
                return Err("duplicate linked draw exile permission".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("Continuous")
            && crate::ability::field(ability, "AffectedDefined") == Some("Self")
            && crate::ability::field(ability, "AddType") == Some("Land")
        {
            let mut fields = crate::spell_script::fields(ability)?;
            for key in ["Mode", "AffectedDefined", "AddType", "Description"] {
                fields.remove(key);
            }
            if !fields.is_empty() || card.land_on_battlefield {
                return Err("unsupported self land type effect".into());
            }
            card.land_on_battlefield = true;
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("TapPowerValue") {
            let rule = crate::spell_script::animation::tap_power(ability, &vars)?;
            if card.tap_power.replace(rule).is_some() {
                return Err("duplicate tap power modifier".into());
            }
            continue;
        }
        if crate::ability::field(ability, "AddType") == Some("ChosenType")
            && crate::ability::field(ability, "AffectedDefined") == Some("Self")
            && card
                .entry_choice
                .is_some_and(crate::game::cast_restriction::ChoiceKind::is_creature_type)
        {
            crate::spell_script::cast_restriction::add_chosen_creature_type(ability)?;
            if std::mem::replace(&mut card.adds_chosen_creature_type, true) {
                return Err("duplicate chosen creature type effect".into());
            }
            continue;
        }
        if crate::ability::field(ability, "GainTextOf") == Some("TopOfGraveyard.Creature") {
            let printed = fields.remove("A").ok_or("missing discard activation")?;
            let rule = crate::spell_script::graveyard_text::compile(ability, printed, &vars)?;
            if card
                .graveyard_text_discard
                .replace(std::sync::Arc::new(rule))
                .is_some()
            {
                return Err("duplicate graveyard text effect".into());
            }
            continue;
        }
        if crate::ability::field(ability, "ValidSA") == Some("Activated.PowerUp")
            || crate::ability::field(ability, "ValidSpell") == Some("Activated.PowerUp")
        {
            if card
                .power_up_modifier
                .replace(crate::spell_script::board_ability::power_up_modifier(
                    ability, &vars,
                )?)
                .is_some()
            {
                return Err("duplicate power-up modifier".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("Activations")
            && crate::ability::field(ability, "ValidSA") == Some("Activated.Exhaust")
        {
            crate::spell_script::board_ability::exhaust_refueler(ability, &vars)?;
            card.refuels_exhaust = true;
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("Activations")
            && crate::ability::field(ability, "ValidSA") == Some("Activated.Boast")
        {
            crate::spell_script::board_ability::boasts_twice(ability)?;
            card.boasts_twice = true;
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("ReduceCost")
            && crate::ability::field(ability, "ValidSpell") == Some("Activated.Boast")
        {
            crate::spell_script::board_ability::discount_boast_per_dragon(ability, &vars)?;
            card.discount_boast_per_dragon = true;
            continue;
        }
        if let Some(rule) =
            crate::spell_script::activation_cost::reduction(ability, &vars, enchant.is_some())?
        {
            activation_cost_reductions.push(rule);
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("RaiseCost")
            && crate::ability::field(ability, "Cost").is_some_and(|c| c.starts_with("BeholdExile<"))
        {
            if card
                .behold_exile
                .replace(crate::spell_script::behold_exile(ability)?)
                .is_some()
            {
                return Err("duplicate behold exile cost".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("OptionalCost")
            && let Some((kind, _)) =
                crate::ability::field(ability, "Cost").and_then(|cost| cost.split_once('<'))
            && matches!(kind, "Blight" | "CollectEvidence")
        {
            let slot = if kind == "Blight" {
                &mut card.optional_blight
            } else {
                &mut card.optional_evidence
            };
            if slot
                .replace(crate::spell_script::optional_cost_amount(ability, kind)?)
                .is_some()
            {
                return Err("duplicate optional cost".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("RaiseCost")
            && crate::ability::field(ability, "Relative") == Some("True")
        {
            crate::spell_script::damage::cost_per_extra_target(ability, &vars)?;
            if std::mem::replace(&mut card.cost_per_extra_target, true) {
                return Err("duplicate per-target cost".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("AlternativeCost") {
            if crate::ability::field(ability, "ValidSA") == Some("Activated.Equip") {
                let rule = crate::spell_script::equipment::first_equip_free(ability, &vars)?;
                if card.first_equip_free.replace(rule).is_some() {
                    return Err("duplicate first equip alternative cost".into());
                }
                continue;
            }
            alternative_costs.push(crate::spell_script::alternate_mana::printed_cost(
                ability, &vars,
            )?);
            continue;
        }
        if crate::ability::field(ability, "RemoveType") == Some("Creature")
            && crate::ability::field(ability, "CheckSVar").is_some()
            && card.has_type("Enchantment")
            && card.has_type("Creature")
        {
            if card
                .devotion_creature
                .replace(crate::spell_script::devotion_creature(ability, &vars)?)
                .is_some()
            {
                return Err("multiple creature devotion requirements".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("CantDraw") {
            if card
                .draw_limit
                .replace(crate::spell_script::draw_triggers::limit(ability)?)
                .is_some()
            {
                return Err("multiple draw limits".into());
            }
            continue;
        }
        if matches!(
            crate::ability::field(ability, "Mode"),
            Some("Panharmonicon" | "DisableTriggers")
        ) {
            if crate::ability::field(ability, "Mode") == Some("Panharmonicon")
                && crate::ability::field(ability, "ValidMode").is_none()
            {
                source_trigger_rules.push(crate::spell_script::zone_triggers::source_modifier(
                    ability,
                )?);
            } else {
                trigger_rules.push(crate::spell_script::zone_triggers::modifier(ability)?);
            }
            continue;
        }
        if matches!(
            crate::ability::field(ability, "Mode"),
            Some(
                "Continuous"
                    | "CantChangeLife"
                    | "CantGainLife"
                    | "CantPreventDamage"
                    | "WitherDamage"
                    | "CantPutCounter"
            )
        ) && crate::spell_script::damage::continuous(ability, &vars, &mut card.damage_rules)?
        {
            continue;
        }
        if crate::ability::field(ability, "AddKeyword") == Some("Lifelink")
            && crate::ability::field(ability, "AffectedZone") == Some("Stack")
        {
            crate::spell_script::spell_return::grants_lifelink(ability)?;
            card.grants_spell_lifelink = true;
            continue;
        }
        if crate::ability::field(ability, "ValidSA") == Some("Spell.Blitz") {
            crate::spell_script::graveyard_blitz(ability)?;
            card.blitz_from_graveyard = true;
            continue;
        }
        if crate::ability::field(ability, "MayPlay") == Some("True")
            && crate::ability::field(ability, "EffectZone") == Some("Graveyard")
        {
            if card.self_graveyard_cast || card.grave_cast_with_type.is_some() {
                return Err("duplicate graveyard permission".into());
            }
            card.grave_cast_with_type =
                crate::spell_script::graveyard_play::self_permission(ability)?;
            card.self_graveyard_cast = card.grave_cast_with_type.is_none();
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("Continuous")
            && crate::ability::field(ability, "AffectedDefined") == Some("Self")
            && crate::ability::field(ability, "Condition") == Some("PlayerTurn")
            && crate::ability::field(ability, "AddType").is_some()
        {
            let form = crate::spell_script::damage::own_turn_creature(ability)?;
            if card
                .controller_turn_form
                .replace(std::sync::Arc::new(form))
                .is_some()
            {
                return Err("duplicate own-turn creature form".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("Continuous")
            && crate::ability::field(ability, "AffectedDefined") == Some("Self")
            && crate::ability::field(ability, "PresentZone") == Some("Library")
            && crate::ability::field(ability, "SetPower").is_some()
            && card.has_type("Creature")
        {
            let form = crate::spell_script::damage::empty_library_form(ability)?;
            if card
                .empty_library_form
                .replace(std::sync::Arc::new(form))
                .is_some()
            {
                return Err("duplicate empty-library form".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("CastWithFlash") {
            use crate::spell_script::control::FlashPermission;
            match crate::spell_script::control::flash(ability)? {
                FlashPermission::All => card.grants_spells_flash = true,
                FlashPermission::Attachments => card.grants_attachment_spells_flash = true,
                FlashPermission::Equip(timing) => {
                    if card.equip_timing.replace(timing).is_some() {
                        return Err("duplicate equip timing permission".into());
                    }
                }
            }
            continue;
        }
        if crate::ability::field(ability, "GainControl") == Some("You") {
            crate::spell_script::control::aura(ability)?;
            aura.controls_enchanted = true;
            continue;
        }
        if let Some(rule) = crate::spell_script::presence_pump(ability) {
            presence_pumps.push(rule);
            continue;
        }
        if let Some(bonus) = crate::spell_script::aura::combat_restriction(ability) {
            aura.bonuses.push((true, bonus));
            continue;
        }
        if crate::ability::field(ability, "AffectedDefined") == Some("Enchanted") {
            if crate::ability::field(ability, "AddAbility").is_some() {
                let rule = crate::spell_script::aura::granted_board_ability(ability, &vars)?;
                if card
                    .aura_board_ability
                    .replace(std::sync::Arc::new(rule))
                    .is_some()
                {
                    return Err("multiple activated abilities granted by Aura".into());
                }
                continue;
            }
            if let Ok(rule) = crate::spell_script::aura::name_sticker_bonus(ability, &vars) {
                if aura.name_sticker_bonus.replace(rule).is_some() {
                    return Err("multiple enchanted name sticker bonuses".into());
                }
                continue;
            }
            match crate::spell_script::aura::bonus(ability) {
                Ok(bonus) => aura.bonuses.push(bonus),
                Err(error) => {
                    anthems.push(crate::spell_script::anthem(ability, &vars).ok_or(error)?)
                }
            }
            continue;
        }
        if (crate::ability::field(ability, "AffectedDefined") == Some("Self")
            || crate::ability::field(ability, "Affected") == Some("Card.Self"))
            && let Some(&count) =
                crate::ability::field(ability, "AddPower").and_then(|v| vars.get(v))
            && let Some(ty) = count
                .strip_prefix("Count$Valid ")
                .and_then(|s| s.strip_suffix(".YouCtrl"))
            && matches!(
                ty,
                "Land"
                    | "Artifact"
                    | "Forest"
                    | "Treasure"
                    | "Mountain"
                    | "Desert"
                    | "Hamster"
                    | "Creature"
                    | "Enchantment"
            )
        {
            crate::spell_script::self_count_bonus(ability, &vars, count)?;
            if card.grows_by_controlled_type.replace(ty).is_some() {
                return Err("duplicate variable self bonus".into());
            }
            continue;
        }
        if crate::ability::field(ability, "AffectedDefined") == Some("Self")
            && let Some(&count) =
                crate::ability::field(ability, "AddPower").and_then(|v| vars.get(v))
            && matches!(
                count,
                "Count$ValidGraveyard Creature.YouOwn"
                    | "Count$Valid Permanent.YouCtrl$Colors"
                    | "Count$Valid Equipment.YouCtrl"
            )
        {
            crate::spell_script::self_count_bonus(ability, &vars, count)?;
            let flag = match count {
                "Count$ValidGraveyard Creature.YouOwn" => &mut card.grows_by_graveyard_creatures,
                "Count$Valid Equipment.YouCtrl" => &mut card.grows_by_equipment,
                _ => &mut card.grows_by_controlled_colors,
            };
            if std::mem::replace(flag, true) {
                return Err("duplicate variable self bonus".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("CantBeBeamedUp") {
            crate::spell_script::aura::prevent_beam(ability)?;
            aura.prevents_beam = true;
            continue;
        }
        if crate::ability::field(ability, "CharacteristicDefining") == Some("True")
            && let Ok(stats) = crate::spell_script::defined_stats(ability, &vars)
        {
            if card.defined_stats.replace(stats).is_some() {
                return Err("multiple characteristic-defining stats".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("CantBlockBy")
            && crate::ability::field(ability, "ValidAttacker") == Some("Creature.Self")
            && crate::ability::field(ability, "ValidBlocker").is_none()
        {
            crate::spell_script::cannot_be_blocked(ability, "Creature.Self")?;
            card.keywords.unblockable = true;
            continue;
        }
        if crate::ability::field(ability, "Affected") == Some("Land.YouOwn")
            && crate::ability::field(ability, "AffectedZone") == Some("Graveyard")
        {
            crate::spell_script::graveyard_play::lands(ability)?;
            card.grants_graveyard_lands = true;
            continue;
        }
        if crate::ability::field(ability, "AddKeyword")
            .is_some_and(|keyword| keyword.starts_with("Escape:"))
        {
            let grant = crate::spell_script::grant_escape(ability)?;
            if card.escape_grant.replace(grant).is_some() {
                return Err("duplicate escape grant".into());
            }
            continue;
        }
        if crate::ability::field(ability, "Affected") == Some("Creature.YouOwn+!token")
            && crate::ability::field(ability, "AddKeyword") == Some("Flash")
        {
            crate::spell_script::cast_restriction::flash_for_owned_creatures(ability)?;
            card.grants_owned_creatures_flash = true;
            continue;
        }
        if crate::ability::field(ability, "AddKeyword").is_some_and(|k| k.starts_with("Blitz:")) {
            if card
                .grant_blitz_minimum
                .replace(crate::spell_script::grant_blitz(ability)?)
                .is_some()
            {
                return Err("duplicate blitz grant".into());
            }
            continue;
        }
        if crate::ability::field(ability, "AddKeyword") == Some("Riot") {
            if card
                .riot_grant
                .replace(crate::spell_script::grant_riot(ability)?)
                .is_some()
            {
                return Err("duplicate riot grant".into());
            }
            continue;
        }
        if crate::ability::field(ability, "AffectedDefined") != Some("Equipped")
            && let Some(rule) = crate::spell_script::anthem(ability, &vars)
        {
            anthems.push(rule);
            continue;
        }
        use crate::spell_script::CombatStatic::*;
        if crate::ability::field(ability, "Mode") == Some("ManaConvert")
            && crate::ability::field(ability, "ValidSA") == Some("Activated")
        {
            crate::spell_script::cauldron::conversion(ability)?;
            card.cauldron.convert = true;
            continue;
        }
        if crate::ability::field(ability, "GainsStickerAbilitiesOf").is_some() {
            crate::spell_script::stickers::owned_grant(ability)?;
            if card
                .sticker_grant
                .replace(crate::game::stickers::Grant::OtherOwned)
                .is_some()
            {
                return Err("multiple sticker ability grants".into());
            }
            continue;
        }
        if crate::ability::field(ability, "GainsAbilitiesOfZones") == Some("Graveyard") {
            crate::spell_script::cauldron::graveyard_grant(ability)?;
            card.gains_graveyard_abilities = true;
            continue;
        }
        if crate::ability::field(ability, "GainsAbilitiesOf") == Some("Creature.ExiledWithSource") {
            let recipient = crate::spell_script::cauldron::grants(ability)?;
            if card.cauldron.grant.replace(recipient).is_some() {
                return Err("multiple grants of exiled abilities".into());
            }
            continue;
        }
        if crate::ability::field(ability, "GainsAbilitiesOf") == Some("Creature.OppCtrl") {
            crate::spell_script::cauldron::opposing_creature_grant(ability)?;
            if std::mem::replace(&mut card.gains_opposing_creature_abilities, true) {
                return Err("duplicate opposing creature ability grant".into());
            }
            continue;
        }
        if crate::ability::field(ability, "MayPlayDontGrantZonePermissions").is_some() {
            let grant = crate::spell_script::alternate_mana::grant(ability, &vars)?;
            if card.alternate_mana.replace(grant).is_some() {
                return Err("duplicate alternate mana grant".into());
            }
            continue;
        }
        if crate::ability::field(ability, "MayLookAt") == Some("You") {
            crate::spell_script::raker::look(ability)?;
            card.library_top.look = true;
            continue;
        }
        if crate::ability::field(ability, "MayPlay") == Some("True")
            && crate::ability::field(ability, "AffectedZone") == Some("Library")
        {
            crate::spell_script::raker::play(ability)?;
            card.library_top.cast = true;
            continue;
        }
        if crate::ability::field(ability, "Mode") == Some("ManaRestriction") {
            crate::spell_script::mana_prohibited_for_cast(ability)?;
            card.prohibits_mana_for_cast = true;
            continue;
        }
        if (ability.starts_with("Mode$ ReduceCost ") || ability.starts_with("Mode$ RaiseCost "))
            && crate::ability::field(ability, "EffectZone") != Some("All")
        {
            if crate::ability::field(ability, "ValidCard") == Some("Card.NamedCard") {
                crate::spell_script::named_cost_increase(ability, &mut card.named_costs)?;
                continue;
            }
            card.spell_cost_rules
                .push(crate::spell_script::spell_cost_rule(ability, &vars)?);
            continue;
        }
        if ability.starts_with("Mode$ ReduceCost ") {
            let had_sacrifice_discount = card.sacrifice_cost_reduction != 0;
            crate::spell_script::self_discount(&mut card, ability, &vars)?;
            if !had_sacrifice_discount && card.sacrifice_cost_reduction != 0 {
                let action = fields
                    .remove("A")
                    .ok_or("missing variable casting sacrifice")?;
                crate::spell_script::sacrifice_discount_cost(action, card.cost)?;
            }
            continue;
        }
        if ability.starts_with("Mode$ NumLoyaltyAct ") {
            crate::spell_script::loyalty::twice(ability)?;
            card.twice_loyalty = true;
            continue;
        }
        if ability.starts_with("Mode$ CantPreventDamage") {
            card.unpreventable_from_x = Some(crate::spell_script::prevention_threshold(ability)?);
            continue;
        }
        if crate::spell_script::artifact_attachments::lattice_rule(
            ability,
            &mut card.lattice_rules,
        )? {
            continue;
        }
        if crate::ability::field(ability, "Affected") == Some("Artifact.nonCreature+nonEquipment")
            && crate::ability::field(ability, "AddType") == Some("Equipment")
        {
            crate::spell_script::artifact_attachments::convert_artifacts(ability, &vars)?;
            card.artifacts_become_equipment = true;
            continue;
        }
        if let Some(fort) = &mut card.fortification
            && crate::ability::field(ability, "Affected") == Some("Land.FortifiedBy")
        {
            crate::spell_script::artifact_attachments::fortified_indestructible(ability)?;
            fort.indestructible = true;
            continue;
        }
        if let Some(eq) = &mut card.equipment
            && crate::ability::field(ability, "Mode") == Some("CantBlockBy")
            && crate::ability::field(ability, "ValidAttacker") == Some("Creature.EquippedBy")
        {
            crate::spell_script::cannot_be_blocked(ability, "Creature.EquippedBy")?;
            eq.grants.unblockable = true;
            continue;
        }
        if let Some(eq) = &mut card.equipment
            && ability.starts_with("Mode$ Continuous")
        {
            let (power, toughness, grants, sticker_grant) =
                match crate::spell_script::equipment_bonus(ability) {
                    Ok(bonus) => bonus,
                    Err(error) => {
                        anthems.push(crate::spell_script::anthem(ability, &vars).ok_or(error)?);
                        continue;
                    }
                };
            if sticker_grant
                && card
                    .sticker_grant
                    .replace(crate::game::stickers::Grant::EquippedCreature)
                    .is_some()
            {
                return Err("multiple sticker ability grants".into());
            }
            eq.grants.add(grants);
            eq.power = eq
                .power
                .checked_add(power)
                .ok_or("equipment bonus overflow")?;
            eq.toughness = eq
                .toughness
                .checked_add(toughness)
                .ok_or("equipment bonus overflow")?;
            continue;
        }
        if ability.starts_with("Mode$ Continuous")
            && !ability.contains("RemoveLandTypes$")
            && crate::ability::field(ability, "AdjustLandPlays").is_none()
            && crate::ability::field(ability, "SetMaxHandSize").is_none()
            && types.split_whitespace().any(|t| t == "Creature")
        {
            if crate::ability::field(ability, "Affected") == Some("Card.IsMonstrous") {
                if card.monstrous_keywords != Default::default() {
                    return Err("multiple monstrous keyword effects".into());
                }
                card.monstrous_keywords =
                    crate::spell_script::counters::monstrous_keywords(ability)?;
                continue;
            }
            if crate::ability::field(ability, "AddKeyword") == Some("Haste")
                && crate::ability::field(ability, "CheckSVar").is_some()
            {
                let life = crate::spell_script::opponent_life_haste(ability, &vars)?;
                if card.haste_if_opponent_life_at_most.replace(life).is_some() {
                    return Err("multiple conditional haste effects".into());
                }
                continue;
            }
            if crate::ability::field(ability, "AddPower") == Some("-X")
                && vars.get("X") == Some(&"Count$YourLifeTotal")
            {
                crate::spell_script::self_life_penalty(ability)?;
                if card.shrinks_by_controller_life {
                    return Err("multiple controller life penalties".into());
                }
                card.shrinks_by_controller_life = true;
                continue;
            }
            let scope = crate::spell_script::same_name_bonus(ability, &vars, name)?;
            if card.copy_bonus.replace(scope).is_some() {
                return Err("multiple same-name bonuses".into());
            }
            continue;
        }
        match crate::spell_script::combat_static(ability, &vars)? {
            PreventPlayerCounters => card.prevent_player_counters = true,
            PreventPermanentCounters => card.prevent_permanent_counters = true,
            LandType(rule) => card.land_type_effect = Some(rule),
            CreatureAbilityLoss(base) => {
                card.creature_ability_loss = Some(crate::game::ability_loss::Rule { base })
            }
            FreeHandSpells => card.free_hand_spells = true,
            ExtraLandPlays(n) => card.extra_land_plays = card.extra_land_plays.saturating_add(n),
            DevotionBonus(n) => card.devotion_bonus = card.devotion_bonus.saturating_add(n),
            UnlimitedLandPlays => card.unlimited_land_plays = true,
            UnlimitedHand => card.unlimited_hand = true,
            IgnoreLegendRule => card.ignore_legend_rule = true,
            HasteForTeam => card.grants_haste = true,
            SpendAsAnyColor => card.spend_as_any_color = true,
            RestrictNamedActivations => card.restrict_named_activations = true,
            RestrictBattlefieldActivations(rule) => {
                if card
                    .battlefield_activation_restriction
                    .replace(rule)
                    .is_some()
                {
                    return Err("multiple battlefield activation restrictions".into());
                }
            }
            CastRestriction(rule) => cast_restrictions.push(rule),
            ProhibitOwnCreatureSpells => card.prohibits_own_creature_spells = true,
            MustAttack => card.must_attack = true,
            PlayerMustAttack => card.opponent_must_attack = true,
            NoWalls => card.no_wall_blockers = true,
            NoSmallerPowerBlockers => card.no_smaller_power_blockers = true,
            ExcludeBlockersThroughPower(limit) => {
                card.excludes_blockers_through_power = Some(limit);
            }
            CantBlock => card.keywords.cant_block = true,
            BlocksOnlyFlying => card.keywords.blocks_only_flying = true,
            AttackTax(n) => {
                card.attack_tax = card
                    .attack_tax
                    .checked_add(n)
                    .ok_or("attack tax overflow")?
            }
            MaxAttackers(limit) => {
                card.max_attackers = Some(card.max_attackers.map_or(limit, |n| n.min(limit)));
            }
            MaxBlockers(limit) => {
                card.max_blockers = Some(card.max_blockers.map_or(limit, |n| n.min(limit)));
            }
            CantAttackControllerByType(ty) => {
                if card.cant_attack_controller_by_type.replace(ty).is_some() {
                    return Err("multiple attacking type restrictions".into());
                }
            }
            AttackRequiresDefenderLand(mask) => card.attack_requires_defender_land |= mask,
        }
    }
    card.cant_win = cant_win;
    if let Some(line) = life_floor {
        card.damage_rules.life_floor = Some(crate::spell_script::damage::life_floor(line, &vars)?);
    }
    if let Some(line) = life_loss_multiplier {
        crate::spell_script::damage::double_life_loss_on_own_turn(line, &vars)?;
        card.damage_rules.double_opponent_life_loss_during_turn = true;
    }
    card.damage_rules.prevent_damage_life_loss_as_monarch = prevent_monarch_damage_life_loss;
    if let Some(line) = life_gain_replacement {
        card.life_gain_replacement =
            Some(crate::spell_script::life_gain::replacement(line, &vars)?);
    }
    if let Some(line) = explore_replacement {
        card.explore_replacement = Some(crate::spell_script::explore::replacement(line, &vars)?);
    }
    if let Some(line) = single_draw {
        let rule = crate::spell_script::draw_triggers::single_replacement(line, &vars)?;
        card.win_on_empty_draw = rule.change == crate::game::draw::Change::Win;
        card.single_draw_replacement = Some(rule);
    }
    if let Some(line) = group_draw {
        card.draw_replacement = Some(crate::spell_script::draw_triggers::group_replacement(
            line, &vars,
        )?);
    }
    card.cant_lose = cant_lose;
    card.zone_trigger_rules = trigger_rules.into();
    card.source_trigger_rules = source_trigger_rules.into();
    card.anthems = anthems.into();
    card.presence_pumps = presence_pumps.into();
    card.alternative_costs = alternative_costs.into();
    card.activation_cost_reductions = activation_cost_reductions.into();
    card.opponents_cant_win = opponents_cant_win;
    card.opponents_cant_lose = opponents_cant_lose;
    card.legendary = types.split_whitespace().any(|ty| ty == "Legendary");
    let kind = if card.has_type("Instant") {
        "Instant"
    } else if card.has_type("Sorcery") {
        "Sorcery"
    } else {
        types.strip_prefix("Legendary ").unwrap_or(types)
    };
    if (charge_x || uncounterable_x.is_some() || card.unpreventable_from_x.is_some())
        && vars.get("X") != Some(&"Count$xPaid")
    {
        return Err("unsupported X definition".into());
    }
    let creature = card.has_type("Creature");
    if kind != "Battle Siege" && fields.contains_key("Defense") {
        return Err("unsupported defense counter host".into());
    }
    if keywords.toxic != 0 && !creature {
        return Err("unsupported noncreature toxic host".into());
    }
    card.monstrosity = monstrosity
        .map(|line| {
            crate::spell_script::counters::monstrosity(line, &vars).map(std::sync::Arc::new)
        })
        .transpose()?;
    if fields.get("A").is_some_and(|a| {
        crate::ability::field(a, "AB") == Some("PutCounter")
            && crate::ability::field(a, "Cost").is_some_and(|c| c.contains("Sac<1/"))
    }) {
        card.sacrifice_counters = Some(std::sync::Arc::new(
            crate::spell_script::death::sacrifice_for_counters(fields.remove("A").unwrap(), &vars)?,
        ));
    }
    if fields.get("A").is_some_and(|a| {
        crate::ability::field(a, "AB") == Some("Scry")
            && crate::ability::field(a, "Cost").is_some_and(|c| c.contains("Sac<1/"))
    }) {
        card.sacrifice_scry = Some(std::sync::Arc::new(crate::spell_script::sacrifice_scry(
            fields.remove("A").unwrap(),
        )?));
    }
    card.library_mana = library_mana.map(std::sync::Arc::new);

    if let Some(ability) = dynamic_mana {
        let mode = crate::spell_script::dynamic_mana(ability, |v| vars.get(v).copied())?;
        let combines_tap_colors = matches!(mode, crate::mana::DynamicMana::ControlledLandTypes { .. })
            && mana_abilities.iter().all(|a| matches!(a, crate::spell_script::CompiledMana::Simple(m) if *m == crate::mana::PermanentMana::tap(m.colors)));
        if !(card.has_type("Land")
            || card.has_type("Artifact")
            || card.has_type("Enchantment")
            || creature)
            || !combines_tap_colors
                && (!mana_abilities.is_empty()
                    || ["Plains", "Island", "Swamp", "Mountain", "Forest"]
                        .iter()
                        .any(|ty| card.has_type(ty)))
        {
            return Err("unsupported conditional mana host".into());
        }
        card.dynamic_mana = Some(mode);
    }
    if !cast_restrictions.is_empty() {
        card.cast_restrictions = Some(cast_restrictions.into());
    }
    if !mana_abilities.is_empty() {
        if !(card.has_type("Artifact")
            || card.has_type("Land")
            || card.has_type("Enchantment")
            || creature)
        {
            return Err("unsupported mana ability host".into());
        }
        // Merge identical activation costs and outputs only when the mana choice is equivalent.
        let mut normalized: Vec<crate::mana::PermanentMana> = Vec::new();
        for ability in mana_abilities {
            let a = match ability {
                crate::spell_script::CompiledMana::Simple(a) => a,
                crate::spell_script::CompiledMana::BlackLotus(a) => {
                    card.black_lotus_ai = true;
                    a
                }
                crate::spell_script::CompiledMana::ExileFromHand(mask) => {
                    if card.hand_exile_mana.replace(mask).is_some() {
                        return Err("multiple hand-exile mana abilities".into());
                    }
                    continue;
                }
                crate::spell_script::CompiledMana::DiscardHand(a) => {
                    if card.hand_discard_mana.replace(a).is_some() {
                        return Err("multiple hand-discard mana abilities".into());
                    }
                    continue;
                }
                crate::spell_script::CompiledMana::Filter(f) => {
                    if f.storage.is_some() && card.mana_filters.iter().any(|a| a.storage.is_some())
                    {
                        return Err("multiple storage mana abilities".into());
                    }
                    card.mana_filters.push(f);
                    continue;
                }
            };
            if a.adds_chosen_color
                && !matches!(
                    card.entry_choice,
                    Some(crate::game::cast_restriction::ChoiceKind::ManaColor { .. })
                )
            {
                return Err("mana production needs a supported color choice".into());
            }
            if let Some(existing) = normalized.iter_mut().find(|m| {
                m.spending == a.spending
                    && m.adds_chosen_color == a.adds_chosen_color
                    && m.tap_helper == a.tap_helper
                    && m.amount == a.amount
                    && m.taps == a.taps
                    && m.sacrifice == a.sacrifice
                    && m.life == a.life
                    && m.required_artifacts == a.required_artifacts
                    && m.counter_cost == a.counter_cost
                    && m.effect == a.effect
            }) {
                existing.colors |= a.colors;
            } else {
                normalized.push(a);
            }
        }
        // Use the simple renewable tap ability on the single-unit payment path when possible.
        normalized.sort_by_key(|a| {
            (
                a.needs_activation_plan(),
                a.sacrifice != crate::mana::SacrificeCost::None,
            )
        });
        let mut iter = normalized.into_iter();
        card.mana_ability = iter.next();
        card.additional_mana.extend(iter);
    }
    if storage_untap {
        let index = triggers
            .iter()
            .position(|trigger| {
                crate::ability::field(trigger, "Execute")
                    .and_then(|key| vars.get(key).copied())
                    .is_some_and(|action| {
                        crate::ability::field(action, "CounterType") == Some("STORAGE")
                    })
            })
            .ok_or("unsupported optional untap rule")?;
        let trigger = triggers.remove(index);
        let linked = vars[crate::ability::field(trigger, "Execute").unwrap()];
        crate::spell_script::storage_upkeep(trigger, linked)?;
        card.storage_upkeep = true;
    }
    if (creature || card.has_type("Artifact") || card.has_type("Enchantment"))
        && fields.get("A").is_some_and(|a| {
            a.starts_with("AB$ ChangeZone ") && crate::ability::field(a, "Origin") == Some("Hand")
        })
    {
        card.hand_entry = Some(crate::spell_script::hand_entry::activation(
            fields.remove("A").unwrap(),
            &vars,
        )?);
    }
    if fields.get("A").is_some_and(|a| {
        crate::ability::field(a, "AB") == Some("ChangeZone")
            && crate::ability::field(a, "Cost") == Some("T Sac<1/Creature.Other/another creature>")
    }) {
        crate::spell_script::sacrifice_creature_for_land(fields.remove("A").unwrap())?;
        card.sacrifice_creature_for_land = true;
    }
    if fields.get("A").is_some_and(|a| {
        crate::ability::field(a, "AB") == Some("ChangeZone")
            && crate::ability::field(a, "Origin") == Some("Library")
            && crate::ability::field(a, "Destination") == Some("Library")
            && crate::ability::field(a, "Cost")
                .is_some_and(|cost| cost.ends_with("Sac<1/CARDNAME>"))
    }) {
        card.sacrifice_tutor = Some(std::sync::Arc::new(crate::spell_script::sacrifice_tutor(
            fields.remove("A").unwrap(),
        )?));
    }
    if (card.has_type("Artifact") || card.has_type("Land"))
        && fields
            .get("A")
            .is_some_and(|a| crate::spell_script::is_basic_land_search(a))
    {
        card.basic_land_search = Some(crate::spell_script::basic_land_search(
            fields.remove("A").unwrap(),
        )?);
    }
    if fields.get("A").is_some_and(|a| {
        a.starts_with("AB$ Draw ")
            && crate::ability::field(a, "ActivationZone") == Some("Graveyard")
    }) {
        let ability = crate::spell_script::exile_for_draw(fields.remove("A").unwrap())?;
        if card
            .graveyard_ability
            .replace(std::sync::Arc::new(ability))
            .is_some()
        {
            return Err("multiple graveyard activations".into());
        }
    }
    if let Some(draw) = draw_activation {
        if !(creature
            || card.has_type("Artifact")
            || card.has_type("Land")
            || card.has_type("Enchantment"))
        {
            return Err("unsupported draw ability host".into());
        }
        card.draw_ability = Some(draw);
    }
    if fields.get("A").is_some_and(|a| a.starts_with("AB$ Draw "))
        && (creature
            || card.has_type("Artifact")
            || card.has_type("Land")
            || card.has_type("Enchantment"))
    {
        let draw = crate::spell_script::draw_ability(fields.remove("A").unwrap(), &vars)?;
        if card.draw_ability.replace(draw).is_some() {
            return Err("multiple draw abilities".into());
        }
    }
    if fields
        .get("A")
        .is_some_and(|a| a.starts_with("AB$ Regenerate "))
        && card.has_type("Creature")
    {
        card.regeneration = Some(crate::spell_script::regeneration(
            fields.remove("A").unwrap(),
        )?);
    }
    if (creature
        || card.has_type("Land")
        || card.has_type("Artifact")
        || card.has_type("Enchantment"))
        && fields.get("A").is_some_and(|a| {
            a.starts_with("AB$ RemoveCounter ")
                || a.starts_with("AB$ Clone ")
                || a.starts_with("AB$ Destroy ")
        })
    {
        crate::spell_script::depths::activation(&mut card, fields.remove("A").unwrap(), &vars)?;
    }
    if fields
        .get("A")
        .is_some_and(|a| a.starts_with("AB$ ChangeZone ") && a.contains("Cost$ SubCounter<1/FADE>"))
    {
        card.fade_exile = Some(crate::spell_script::reanimate::fade_exile(
            fields.remove("A").unwrap(),
        )?);
        let index = triggers
            .iter()
            .position(|t| t.contains("Origin$ Battlefield") && t.contains("ValidCard$ Card.Self"))
            .ok_or("missing linked exile return")?;
        crate::spell_script::reanimate::return_linked_exile(triggers.remove(index), &vars)?;
        card.returns_linked_exile = true;
    }
    if fields.get("A").is_some_and(|a| {
        crate::ability::field(a, "AB") == Some("PutCounter")
            && crate::ability::field(a, "CounterType") == Some("BURDEN")
    }) {
        crate::spell_script::ring::draw(fields.remove("A").unwrap(), &vars)?;
        card.ring.burden_draw = true;
    }
    if fields
        .get("A")
        .is_some_and(|a| crate::ability::field(a, "AB") == Some("PeekAndReveal"))
    {
        crate::spell_script::slowtrip(fields.remove("A").unwrap(), &vars)?;
        card.peek_slowtrip = true;
    }
    if let Some(&a) = fields.get("A") {
        if crate::ability::field(a, "AB") == Some("Pump")
            && crate::ability::field(a, "RememberObjects") == Some("ThisTargetedCard")
        {
            crate::spell_script::artifact_recursion::welder(a, &vars)?;
            card.artifact_recursion = Some(crate::game::artifact_recursion::Method::Welder);
            fields.remove("A");
        } else if crate::ability::field(a, "AB") == Some("ChangeZone")
            && crate::ability::field(a, "Cost") == Some("R T Sac<1/Artifact>")
            && crate::ability::field(a, "Origin") == Some("Graveyard")
        {
            crate::spell_script::artifact_recursion::engineer(a)?;
            card.artifact_recursion = Some(crate::game::artifact_recursion::Method::Engineer);
            fields.remove("A");
        }
    }
    if fields.get("A").is_some_and(|a| {
        crate::ability::field(a, "AB") == Some("ChangeZone")
            && crate::ability::field(a, "Origin") == Some("Graveyard")
            && crate::ability::field(a, "RememberChanged") == Some("True")
            && crate::ability::field(a, "Destination") == Some("Exile")
    }) {
        crate::spell_script::cauldron::exile(fields.remove("A").unwrap(), &vars)?;
        card.cauldron.exile = true;
    }
    if let Some(line) = fields
        .get("A")
        .copied()
        .filter(|a| crate::ability::field(a, "AB") == Some("Counter"))
    {
        let guarded = crate::spell_script::guarded::discard_counter(line, &vars)?;
        card.discard_counter = Some(crate::game::DiscardCounter { guarded });
        fields.remove("A");
    }
    if let Some(index) = triggers.iter().position(|line| {
        crate::ability::field(line, "Mode") == Some("LifeGained")
            && crate::ability::field(line, "TriggerZones") == Some("Graveyard")
    }) {
        card.graveyard_life_return = Some(crate::spell_script::zone_triggers::life_gain_recovery(
            triggers.remove(index),
            &vars,
        )?);
    }
    // Entry triggers use the same stack regardless of the host permanent's type.
    if card.has_type("Land")
        || creature
        || card.has_type("Artifact")
        || card.has_type("Enchantment")
        || kind == "Battle Siege"
    {
        let mut phase_sacrifices = Vec::new();
        let mut phase_triggers = Vec::new();
        let mut draw_triggers = Vec::new();
        let mut explore_rewards = Vec::new();
        let mut enchantment_triggers = Vec::new();
        let mut life_change_triggers = Vec::new();
        let mut land_play_triggers = Vec::new();
        let mut discard_batch_tokens = Vec::new();
        let mut graveyard_entry_delays = Vec::new();
        let mut other = Vec::new();
        for trigger in triggers {
            let mode = crate::ability::field(trigger, "Mode");
            if mode == Some("DiscardedAll") {
                discard_batch_tokens
                    .push(crate::spell_script::discard_batch_tokens(trigger, &vars)?);
                continue;
            }
            if mode == Some("ChangesZone")
                && crate::ability::field(trigger, "Origin") == Some("Battlefield")
                && crate::ability::field(trigger, "Destination") == Some("Graveyard")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|key| vars.get(key))
                    .is_some_and(|action| {
                        crate::ability::field(action, "DB") == Some("OpenAttraction")
                    })
            {
                let amount = crate::spell_script::attraction::opens_on_death(trigger, &vars)?;
                if card.dies_open_attractions.replace(amount).is_some() {
                    return Err("duplicate Attraction opening death trigger".into());
                }
                continue;
            }
            if mode == Some("ChangesZone")
                && crate::ability::field(trigger, "Origin") == Some("Battlefield")
                && crate::ability::field(trigger, "Destination") == Some("Graveyard")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.Self")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|key| vars.get(key))
                    .is_some_and(|action| crate::ability::field(action, "DB") == Some("Charm"))
            {
                let spec = crate::spell_script::modal::compile_death(trigger, &vars)?;
                if card
                    .death_modes
                    .replace(std::sync::Arc::new(spec))
                    .is_some()
                {
                    return Err("multiple modal death triggers".into());
                }
                continue;
            }
            if mode == Some("LandPlayed") {
                land_play_triggers.push(crate::spell_script::zone_triggers::land_played(
                    trigger, &vars,
                )?);
                continue;
            }
            if mode == Some("Phase")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .is_some_and(|action| crate::ability::field(action, "DB") == Some("Meld"))
                && let Some(back) = combined.take()
            {
                let partner = *fields.get("MeldPair").ok_or("missing meld partner")?;
                let (phase, pair) =
                    crate::spell_script::phase_meld(trigger, &vars, name, partner, back.name)?;
                card.meld = Some(std::sync::Arc::new(crate::game::meld::Face::Primary {
                    phase: Some(phase),
                    pair,
                    back: Box::new(back),
                }));
                continue;
            }
            if mode == Some("SpellCast")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.Self")
                && let Some((rule, _)) =
                    crate::spell_script::graveyard_recovery::trigger(trigger, &vars)?
            {
                if card
                    .cast_recovery
                    .replace(std::sync::Arc::new(rule))
                    .is_some()
                {
                    return Err("duplicate graveyard recovery on cast".into());
                }
                continue;
            }
            if mode == Some("Mutates") {
                let rule = crate::spell_script::mutate_trigger(trigger, &vars)?;
                card.mutate_triggers = card.mutate_triggers.iter().copied().chain([rule]).collect();
                continue;
            }
            if enchant == Some(crate::game::aura::Subject::GraveyardCreature)
                && mode == Some("ChangesZone")
                && (crate::ability::field(trigger, "IsPresent") == Some("Card.StrictlySelf")
                    || crate::ability::field(trigger, "Static") == Some("True"))
            {
                let entry = crate::spell_script::aura::reanimate_trigger(trigger, &vars)?;
                let slot = if entry {
                    &mut aura.reanimates
                } else {
                    &mut graveyard_aura_cleanup
                };
                if std::mem::replace(slot, true) {
                    return Err("duplicate graveyard Aura trigger".into());
                }
                continue;
            }
            if enchant.is_none()
                && mode == Some("ChangesZone")
                && crate::ability::field(trigger, "Static") == Some("True")
                && crate::spell_script::aura::sticker_aura_cleanup(trigger, &vars).is_ok()
            {
                if std::mem::replace(&mut sticker_aura_cleanup, true) {
                    return Err("duplicate sticker Aura cleanup".into());
                }
                continue;
            }
            if mode == Some("Phase")
                && crate::ability::field(trigger, "Phase") == Some("Upkeep")
                && let Some(action) =
                    crate::ability::field(trigger, "Execute").and_then(|key| vars.get(key))
                && crate::ability::field(action, "AB") == Some("ChangeZone")
                && crate::ability::field(action, "Destination") == Some("Library")
            {
                let life = crate::spell_script::upkeep_life_tutor(trigger, action)?;
                if card.upkeep_life_tutor.replace(life).is_some() {
                    return Err("duplicate upkeep tutor".into());
                }
                continue;
            }
            if mode == Some("Phase")
                && let Some(phase @ ("Upkeep" | "End of Turn")) =
                    crate::ability::field(trigger, "Phase")
                && let Some(action) =
                    crate::ability::field(trigger, "Execute").and_then(|name| vars.get(name))
                && crate::ability::field(action, "DB") == Some("Token")
                && let Ok(rule) = crate::spell_script::phase_tokens(trigger, action, phase, &vars)
            {
                let slot = if phase == "Upkeep" {
                    &mut card.upkeep_tokens
                } else {
                    &mut card.end_step_token
                };
                if slot.replace(rule).is_some() {
                    return Err("multiple token triggers in the same phase".into());
                }
                continue;
            }
            if mode == Some("ChangesZone")
                && card.sticker_entry.is_none()
                && let Some(effect) =
                    crate::ability::field(trigger, "Execute").and_then(|name| vars.get(name))
                && (crate::ability::field(effect, "DB") == Some("PutSticker")
                    || crate::ability::field(effect, "CounterType") == Some("TICKET"))
                && let Ok(rule) = crate::spell_script::stickers::entry(trigger, &vars)
            {
                card.sticker_entry = Some(rule);
                continue;
            }
            if mode == Some("StickerPlaced")
                && let Ok(n) = crate::spell_script::stickers::counters_on_placement(trigger, &vars)
            {
                if card.counters_on_ability_sticker.replace(n).is_some() {
                    return Err("multiple ability sticker counter triggers".into());
                }
                continue;
            }
            if mode == Some("Phase")
                && crate::ability::field(trigger, "Phase") == Some("BeginCombat")
                && !card.sets_stats_from_stickers_at_combat
                && crate::spell_script::stickers::combat_stats(trigger, &vars).is_ok()
            {
                card.sets_stats_from_stickers_at_combat = true;
                continue;
            }
            if mode == Some("Attacks")
                && !card.name_sticker_attack
                && let Some(effect) =
                    crate::ability::field(trigger, "Execute").and_then(|name| vars.get(name))
                && crate::ability::field(effect, "Type") == Some("Letter")
                && crate::spell_script::stickers::attack_letter(trigger, &vars).is_ok()
            {
                card.name_sticker_attack = true;
                continue;
            }
            if (mode == Some("FullyUnlock")
                || mode == Some("ChangesZone")
                    && crate::ability::field(trigger, "ValidCard")
                        .is_some_and(|s| s.starts_with("Enchantment.")))
                && let Ok(rule) = crate::spell_script::rooms::enchantment_trigger(trigger, &vars)
            {
                enchantment_triggers.push(rule);
                continue;
            }
            let linked = crate::ability::field(trigger, "Execute").and_then(|k| vars.get(k));
            if crate::ability::field(trigger, "TriggerZones") == Some("Graveyard")
                && let Some(action) = linked
            {
                if mode == Some("Phase")
                    && let Ok(color) =
                        crate::spell_script::graveyard_recurrence::exile_for_upkeep_return(
                            trigger, action,
                        )
                {
                    if card.exile_color_for_upkeep_return.replace(color).is_some() {
                        return Err("multiple upkeep graveyard returns".into());
                    }
                    continue;
                }
                if mode == Some("ChangesZone")
                    && let Ok(rule) = crate::spell_script::graveyard_recurrence::return_at_end_step(
                        trigger, action, &vars,
                    )
                {
                    graveyard_entry_delays.push(rule);
                    continue;
                }
            }
            if mode == Some("Phase")
                && crate::ability::field(trigger, "Phase") == Some("End of Turn")
                && linked.is_some_and(|action| {
                    crate::ability::field(action, "DB") == Some("Pump")
                        && crate::ability::field(action, "ValidTgts") == Some("Opponent")
                        && crate::ability::field(action, "SubAbility")
                            .and_then(|next| vars.get(next))
                            .is_some_and(|next| {
                                crate::ability::field(next, "DB") == Some("GainControl")
                            })
                })
            {
                let count = crate::spell_script::donation::end_step(trigger, &vars)?;
                if card.end_step_donation.replace(count).is_some() {
                    return Err("multiple end-step donation triggers".into());
                }
                continue;
            }
            if mode == Some("Attacks")
                && crate::ability::field(trigger, "ValidCard")
                    == Some("Creature.YouDontCtrl+YouOwn")
                && let Some(action) =
                    linked.filter(|action| crate::ability::field(action, "DB") == Some("Draw"))
            {
                if card.draw_owned_opposing_attacker != 0 {
                    return Err("multiple owned creature attack draw triggers".into());
                }
                card.draw_owned_opposing_attacker =
                    crate::spell_script::donation::drawn_for_attack(trigger, action)?;
                continue;
            }
            if mode == Some("ChangesZone")
                && let Some(effect) = linked.filter(|action| {
                    crate::ability::field(action, "DB") == Some("PutCounter")
                        && crate::ability::field(action, "CounterType") == Some("ENERGY")
                })
                && crate::ability::field(trigger, "ValidCard") == Some("Permanent.YouCtrl")
                && crate::ability::field(trigger, "Destination") == Some("Graveyard")
            {
                let amount =
                    crate::spell_script::counters::permanent_graveyard_energy(trigger, effect)?;
                if card.energy_on_permanent_graveyard.replace(amount).is_some() {
                    return Err("multiple permanent graveyard energy triggers".into());
                }
                continue;
            }
            if mode == Some("ChangesZoneAll")
                && crate::ability::field(trigger, "ValidCards") == Some("Permanent.YouOwn+!token")
                && let Some(effect) = linked
                    .filter(|action| crate::ability::field(action, "DB") == Some("RemoveCounter"))
            {
                let rule = crate::spell_script::counters::owned_graveyard_counter_removal(
                    trigger, effect,
                )?;
                if card
                    .remove_counters_on_owned_graveyard
                    .replace(rule)
                    .is_some()
                {
                    return Err("multiple owned graveyard counter-removal triggers".into());
                }
                continue;
            }
            if card.equipment.is_some()
                && mode == Some("ChangesZone")
                && crate::ability::field(trigger, "TriggerZones") == Some("Graveyard")
                && let Ok(rule) = crate::spell_script::graveyard_entry_attachment(trigger, &vars)
            {
                if card.graveyard_entry_return.replace(rule).is_some() {
                    return Err("multiple graveyard entry return triggers".into());
                }
                continue;
            }
            if mode == Some("ChangesZone")
                && linked.is_some_and(|action| {
                    matches!(
                        crate::ability::field(action, "DB"),
                        Some("PeekAndReveal" | "FlipCoin")
                    )
                })
                && let Ok(rule) = crate::spell_script::phase_trigger::compile_entry(trigger, &vars)
            {
                phase_triggers.push(rule);
                continue;
            }
            if mode == Some("Phase")
                && crate::ability::field(trigger, "Phase") == Some("BeginCombat")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "DB") == Some("Attach"))
                && let Ok(rule) =
                    crate::spell_script::equipment::combat_attachment_transfer(trigger, action)
            {
                if card
                    .combat_attachment_transfer
                    .replace(std::sync::Arc::new(rule))
                    .is_some()
                {
                    return Err("multiple combat attachment transfers".into());
                }
                continue;
            }
            if mode == Some("Attacks")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "DB") == Some("Attach"))
            {
                let rule = crate::spell_script::equipment::attack_attach(trigger, action, &vars)?;
                if card
                    .attach_on_attack
                    .replace(std::sync::Arc::new(rule))
                    .is_some()
                {
                    return Err("multiple attack attachment triggers".into());
                }
                continue;
            }
            if mode == Some("SpellCast")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.Self")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "DB") == Some("AddTurn"))
            {
                if card.cast_extra_turns != 0 {
                    return Err("duplicate extra turn cast trigger".into());
                }
                card.cast_extra_turns =
                    crate::spell_script::self_cast_extra_turns(trigger, action)?;
                continue;
            }
            if mode == Some("SpellCast")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.wasCastFromTheirHand")
                && linked.is_some_and(|a| crate::ability::field(a, "Imprint") == Some("True"))
            {
                let rule = crate::spell_script::knowledge_pool::cast_trigger(trigger, &vars)?;
                cast_triggers.push(rule);
                continue;
            }
            if mode == Some("ChangesZone")
                && crate::ability::field(trigger, "Static") == Some("True")
                && (card.dynamic_mana == Some(crate::mana::DynamicMana::ImprintedColors)
                    || card
                        .spell_cost_rules
                        .iter()
                        .any(|r| r.spells == crate::game::spell_cost::Spells::SharesImprintedTypes)
                    || card
                        .board_abilities
                        .iter()
                        .any(|a| a.effect == crate::game::board_ability::Effect::CopyImprinted)
                    || cast_triggers.iter().any(|rule| {
                        matches!(
                            rule.action,
                            crate::game::CastTriggerAction::ImprintCastSpell
                        )
                    }))
                && let Some(action) = linked
                && crate::spell_script::imprint_cleanup(trigger, action)?
            {
                continue;
            }
            if mode == Some("ChangesZone")
                && crate::ability::field(trigger, "Destination") == Some("Graveyard")
                && crate::ability::field(trigger, "Origin") == Some("Any")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "Shuffle") == Some("True"))
            {
                let rule = crate::spell_script::death::graveyard_shuffle(trigger, action)?;
                if card.graveyard_shuffle_trigger.replace(rule).is_some() {
                    return Err("duplicate graveyard shuffle trigger".into());
                }
                continue;
            }
            if mode == Some("ChangesZone")
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("Draw"))
                && let Some(rule) = crate::spell_script::loot_stun_entry(trigger, &vars)?
            {
                if card.entry_loot_stun.replace(rule).is_some() {
                    return Err("duplicate entry loot and stun trigger".into());
                }
                continue;
            }
            if mode == Some("Attacks")
                && let Some(action) = linked.filter(|a| {
                    crate::ability::field(a, "DB") == Some("Tap")
                        && crate::ability::field(a, "ValidTgts") == Some("Creature")
                })
            {
                crate::spell_script::board_ability::optional_attack_tap(trigger, action)?;
                if std::mem::replace(&mut card.optional_attack_tap, true) {
                    return Err("duplicate optional attack tap trigger".into());
                }
                continue;
            }
            if mode == Some("Attacks")
                && let Some(action) = linked.filter(|a| {
                    crate::ability::field(a, "DB") == Some("Untap")
                        && crate::ability::field(a, "UnlessPayer") == Some("DefendingPlayer")
                })
            {
                crate::spell_script::board_ability::draw_to_withdraw(trigger, action, &vars)?;
                if std::mem::replace(&mut card.attack_draw_to_withdraw, true) {
                    return Err("duplicate defending player draw trigger".into());
                }
                continue;
            }
            if mode == Some("AttackerBlocked")
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("Untap"))
            {
                let rule = crate::spell_script::board_ability::withdrawal(trigger, &vars)?;
                if card.withdraw_when_blocked.replace(rule).is_some() {
                    return Err("multiple blocked withdrawal triggers".into());
                }
                continue;
            }
            let upkeep = mode == Some("Phase");
            if mode == Some("ChangesZone")
                && crate::ability::field(trigger, "Origin") == Some("Battlefield")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.Self")
                && let Some(loss) =
                    linked.filter(|a| crate::ability::field(a, "DB") == Some("LosesGame"))
            {
                crate::spell_script::zone_triggers::lose_on_leaving(trigger, loss)?;
                if std::mem::replace(&mut card.lose_on_leaving, true) {
                    return Err("duplicate controller loss trigger on leaving".into());
                }
                continue;
            }
            if mode == Some("ChangesZone")
                && crate::ability::field(trigger, "Origin") == Some("Battlefield")
                && crate::ability::field(trigger, "Destination") == Some("Any")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.Self")
                && let Some(draw) = linked.filter(|a| {
                    crate::ability::field(a, "DB") == Some("Draw")
                        && crate::ability::field(a, "ValidTgts") == Some("Opponent")
                })
            {
                let count =
                    crate::spell_script::zone_triggers::opponent_draws_on_leaving(trigger, draw)?;
                if card.leaves_opponent_draw.replace(count).is_some() {
                    return Err("multiple opponent draw triggers on leaving".into());
                }
                continue;
            }
            if mode == Some("ChangesZone")
                && crate::ability::field(trigger, "Origin") == Some("Battlefield")
                && crate::ability::field(trigger, "Destination") == Some("Any")
                && crate::ability::field(trigger, "ValidCard") == Some("Permanent.Other")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "DB") == Some("PutCounter"))
            {
                let count = crate::spell_script::zone_triggers::counters_on_other_departure(
                    trigger, action,
                )?;
                if card.counters_on_other_departure.replace(count).is_some() {
                    return Err("multiple counter triggers on other permanents leaving".into());
                }
                continue;
            }
            if upkeep
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "DB") == Some("Clone"))
            {
                crate::spell_script::upkeep_copy(trigger, action)?;
                card.upkeep_copy_triggers = card
                    .upkeep_copy_triggers
                    .checked_add(1)
                    .ok_or("too many clone triggers")?;
                continue;
            }
            if upkeep
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("PeekAndReveal"))
                && linked.is_some_and(|a| {
                    crate::ability::field(a, "AILogic") == Some("InstantOrSorcery")
                })
            {
                crate::spell_script::reveal_upkeep::peek_transform(trigger, &vars)?;
                if std::mem::replace(&mut card.peek_transform, true) {
                    return Err("duplicate peek and transform upkeep".into());
                }
                continue;
            }
            if upkeep
                && let Ok(rule) = crate::spell_script::phase_sacrifice::compile(trigger, &vars)
            {
                phase_sacrifices.push(rule);
                continue;
            }
            if (upkeep || crate::ability::field(trigger, "Mode") == Some("ChangesZone"))
                && let Some(n) =
                    crate::spell_script::zone_triggers::controller_life(trigger, &vars, upkeep)?
            {
                let slot = if upkeep {
                    &mut card.upkeep_life_change
                } else {
                    &mut card.leaves_life_change
                };
                if slot.replace(n).is_some() {
                    return Err("multiple controller life triggers for the same event".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "ValidTarget") == Some("You")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .is_some_and(|effect| {
                        crate::ability::field(effect, "Defined") == Some("TriggeredSourceLKICopy")
                    })
            {
                let rule = crate::spell_script::death::destroy_damage_source(trigger, &vars)?;
                if card
                    .damage_rules
                    .destroy_damage_source
                    .replace(rule)
                    .is_some()
                {
                    return Err("duplicate destroy-damage-source trigger".into());
                }
                continue;
            }
            if let Some(condition) = crate::spell_script::werewolf_transform(trigger, &vars)? {
                if card.werewolf_upkeep.replace(condition).is_some() {
                    return Err("multiple werewolf upkeep triggers".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "Mode") == Some("ChangesZoneAll")
                && crate::ability::field(trigger, "ValidCards") == Some("Land.YouOwn+!token")
            {
                let effect = crate::spell_script::zone_triggers::land_graveyard(trigger, &vars)?;
                if card.on_land_graveyard().is_some() {
                    return Err("duplicate graveyard land trigger".into());
                }
                if effect == crate::game::zone_triggers::LandGraveyard::Draw(1) {
                    card.draw_on_land_graveyard = true;
                } else {
                    card.land_graveyard_trigger = Some(effect);
                }
                continue;
            }
            if crate::ability::field(trigger, "Mode") == Some("Phase")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .is_some_and(|a| crate::ability::field(a, "UnlessCost") == Some("Sac<1/Land>"))
            {
                crate::spell_script::zone_triggers::upkeep_land(trigger, &vars)?;
                if std::mem::replace(&mut card.upkeep_sacrifice_land, true) {
                    return Err("duplicate land sacrifice upkeep".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "Mode") == Some("AbilityCast")
                && crate::ability::field(trigger, "ValidSA") == Some("Activated.Outlast")
            {
                if card
                    .outlast_token
                    .replace(crate::spell_script::outlast_token(trigger, &vars)?)
                    .is_some()
                {
                    return Err("multiple outlast token triggers".into());
                }
                continue;
            }
            if let Some(cost) = crate::spell_script::copy_activation::trigger(trigger, &vars)? {
                if card
                    .copy_activation
                    .replace(std::sync::Arc::new(cost))
                    .is_some()
                {
                    return Err("multiple activated-ability copy triggers".into());
                }
                continue;
            }
            if matches!(mode, Some("LifeGained" | "LifeLost"))
                && let Some(rule) = crate::spell_script::life_gain::trigger(trigger, &vars)?
            {
                life_change_triggers.push(rule);
                continue;
            }
            if mode == Some("LifeGained") {
                if card.counters_on_life_gain != 0 {
                    return Err("repeated life gain counter trigger".into());
                }
                (card.counters_on_life_gain, card.targets_life_gain_counters) =
                    counters::life_gain_counter(trigger, &vars)?;
                continue;
            }
            if crate::ability::field(trigger, "Mode") == Some("DamagePreventedOnce") {
                crate::spell_script::damage::prevented_damage_trigger(trigger, &vars)?;
                if std::mem::replace(&mut card.counters_on_prevented_damage, true) {
                    return Err("duplicate prevented damage trigger".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "Mode") == Some("DamageDealtOnce")
                && crate::ability::field(trigger, "ValidSource") == Some("Card.AttachedBy")
            {
                crate::spell_script::gain_damage_dealt(trigger, "Card.AttachedBy", &vars)?;
                if std::mem::replace(&mut aura.gain_damage_dealt, true) {
                    return Err("repeated Aura damage trigger".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "Execute")
                .and_then(|var| vars.get(var))
                .is_some_and(|a| {
                    crate::ability::field(a, "AB") == Some("Tap")
                        && crate::ability::field(a, "Defined") == Some("Enchanted")
                })
            {
                let fee = crate::spell_script::aura::tap_on_entry(trigger, &vars)?;
                if aura.entry_tap_fee.replace(fee).is_some() {
                    return Err("multiple Aura tap triggers".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "Mode") == Some("SpellCast")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.nonCreature")
                && crate::ability::field(trigger, "TriggerZones") == Some("Battlefield")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|v| vars.get(v))
                    .is_some_and(|a| a.starts_with("DB$ Pump "))
            {
                if card
                    .noncreature_spell_pump
                    .replace(crate::spell_script::noncreature_spell_pump(trigger, &vars)?)
                    .is_some()
                {
                    return Err("multiple noncreature spell pump triggers".into());
                }
                continue;
            }
            if mode == Some("SpellCast")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.Self")
                && let Some(action) = linked.filter(|a| {
                    crate::ability::field(a, "DB") == Some("ChangeZone")
                        && crate::ability::field(a, "Destination") == Some("Exile")
                        && crate::ability::field(a, "ValidTgts") == Some("Permanent")
                })
            {
                let count = crate::spell_script::guarded::exile_on_cast(trigger, action)?;
                if std::mem::replace(&mut card.cast_exile_permanents, count) != 0 {
                    return Err("multiple cast exile triggers".into());
                }
                continue;
            }
            if mode == Some("SpellCast")
                && matches!(
                    crate::ability::field(trigger, "ValidCard"),
                    Some(
                        "Card.Self"
                            | "Card.Self+kicked"
                            | "Card.Self+kicked 1"
                            | "Card.Self+kicked 2"
                    )
                )
                && let Some(action) = linked.filter(|a| {
                    crate::ability::field(a, "DB") == Some("ChangeZone")
                        && matches!(
                            (
                                crate::ability::field(a, "Origin"),
                                crate::ability::field(a, "Destination")
                            ),
                            (Some("Library"), Some("Battlefield"))
                                | (Some("Battlefield"), Some("Exile" | "Hand"))
                        )
                })
            {
                self_cast_zone_triggers.push(crate::spell_script::self_cast_zone_trigger(
                    trigger, action,
                )?);
                continue;
            }
            if mode == Some("SpellCast")
                && crate::ability::field(trigger, "ValidCard") == Some("Card.Self")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "DB") == Some("Draw"))
            {
                let size = crate::spell_script::guarded::draw_to_hand_size(trigger, action, &vars)?;
                if card.cast_refill_to.replace(size).is_some() {
                    return Err("multiple cast refill triggers".into());
                }
                continue;
            }
            if mode == Some("SpellCast")
                && let Some(
                    filter @ ("Card.Colorless" | "Instant,Sorcery" | "Card.wasCastFromExile"),
                ) = crate::ability::field(trigger, "ValidCard")
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("Token"))
            {
                let rule = crate::spell_script::raker::cast_token(trigger, &vars, filter)?;
                let slot = match filter {
                    "Card.Colorless" => &mut card.colorless_cast_token,
                    "Card.wasCastFromExile" => &mut card.exile_cast_token,
                    _ => &mut card.spell_token,
                };
                if slot.replace(rule).is_some() {
                    return Err("duplicate cast token trigger".into());
                }
                continue;
            }
            if let Some(effect) = linked.filter(|a| crate::ability::field(a, "DB") == Some("Heist"))
            {
                let upkeep = crate::spell_script::alternate_mana::heist_on_upkeep(trigger, effect)?;
                let flag = if upkeep {
                    &mut card.heist_at_upkeep
                } else {
                    &mut card.heist_on_entry
                };
                if std::mem::replace(flag, true) {
                    return Err("duplicate heist trigger".into());
                }
                continue;
            }
            if linked.is_some_and(|a| {
                crate::ability::field(a, "DB") == Some("PutCounter")
                    && crate::ability::field(a, "CounterType") == Some("TIME")
            }) && crate::ability::field(trigger, "Phase") == Some("Upkeep")
            {
                crate::spell_script::alternate_mana::upkeep(trigger, &vars)?;
                if std::mem::replace(&mut card.time_at_upkeep, true) {
                    return Err("duplicate time upkeep trigger".into());
                }
                continue;
            }
            if mode == Some("ChangesZone")
                && linked.is_some_and(|action| {
                    crate::ability::field(action, "DB") == Some("ChangeZoneAll")
                        && crate::ability::field(action, "ChangeType")
                            == Some("Card.ExiledWithSource")
                        && crate::ability::field(action, "Destination") == Some("Battlefield")
                })
            {
                crate::spell_script::reanimate::return_linked_exile(trigger, &vars)?;
                if std::mem::replace(&mut card.returns_linked_exile, true) {
                    return Err("duplicate linked exile return".into());
                }
                continue;
            }
            if card.behold_exile.is_some()
                && linked.is_some_and(|a| {
                    crate::ability::field(a, "Defined") == Some("ExiledWith")
                        && crate::ability::field(a, "Destination") == Some("Hand")
                })
            {
                crate::spell_script::behold_return(trigger, &vars)?;
                if std::mem::replace(&mut card.return_beheld_to_hand, true) {
                    return Err("duplicate behold return".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "ValidCard") == Some("Card.Self+wasCastByYou")
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("Pump"))
            {
                let limit = crate::spell_script::graveyard_spell_copies(trigger, &vars)?;
                if card.cast_graveyard_copies.replace(limit).is_some() {
                    return Err("duplicate graveyard spell copy trigger".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "ValidCard") == Some("Card.Self+wasCastByYou")
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("SacrificeAll"))
            {
                crate::spell_script::cast_mass_return(trigger, &vars)?;
                if std::mem::replace(&mut card.cast_mass_return, true) {
                    return Err("duplicate cast mass return".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "ValidCard") == Some("Card.Self+wasCast")
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("RepeatEach"))
            {
                let keep = crate::spell_script::library_cut(trigger, &vars)?;
                if card.cast_library_cut.replace(keep).is_some() {
                    return Err("duplicate cast library cut".into());
                }
                continue;
            }
            if mode == Some("Phase")
                && let Some(n) = linked
                    .filter(|a| crate::ability::field(a, "DB") == Some("Draw"))
                    .and_then(|a| crate::spell_script::controller_upkeep_draw(trigger, a))
            {
                if card.controller_upkeep_draw.replace(n).is_some() {
                    return Err("duplicate upkeep draw".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "ValidCard") == Some("Card.wasCastByYou+Self")
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("ChangeZoneAll"))
            {
                let count = crate::spell_script::alternate_mana::wheel(trigger, &vars)?;
                if card.cast_entry_wheel.replace(count).is_some() {
                    return Err("duplicate cast entry shuffle".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "Phase") == Some("Upkeep")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .is_some_and(|a| {
                        crate::ability::field(a, "DB") == Some("Dig")
                            && crate::ability::field(a, "RememberChanged") == Some("True")
                    })
            {
                crate::spell_script::reveal_upkeep::compile(trigger, &vars)?;
                if std::mem::replace(&mut card.reveal_upkeep, true) {
                    return Err("duplicate reveal upkeep".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "Phase") == Some("Upkeep")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .is_some_and(|a| {
                        crate::ability::field(a, "TargetingPlayer") == Some("TriggeredPlayer")
                    })
            {
                crate::spell_script::oath::oath(trigger, &vars)?;
                if std::mem::replace(&mut card.oath_upkeep, true) {
                    return Err("duplicate Oath upkeep".into());
                }
                continue;
            }
            if crate::ability::field(trigger, "ValidCard") == Some("Card.wasCastByYou+Self")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .is_some_and(|e| {
                        crate::ability::field(e, "KW") == Some("Protection from everything")
                    })
            {
                crate::spell_script::ring::protect(trigger, &vars)?;
                if std::mem::replace(&mut card.ring.cast_protection, true) {
                    return Err("duplicate cast protection".into());
                }
            } else if crate::ability::field(trigger, "Phase") == Some("Upkeep")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .is_some_and(|e| {
                        crate::ability::field(e, "DB") == Some("LoseLife")
                            && crate::ability::field(e, "LifeAmount").and_then(|k| vars.get(k))
                                == Some(&"Count$CardCounters.BURDEN")
                    })
            {
                crate::spell_script::ring::upkeep(trigger, &vars)?;
                if std::mem::replace(&mut card.ring.burden_upkeep, true) {
                    return Err("duplicate burden upkeep".into());
                }
            } else if trigger.starts_with("Mode$ CounterAddedOnce ") {
                let rule =
                    crate::spell_script::counters::counter_placement_trigger(trigger, &vars)?;
                if card.plus_counter_trigger.replace(rule).is_some() {
                    return Err("duplicate counter placement trigger".into());
                }
            } else if trigger.starts_with("Mode$ CounterAddedAll ") {
                let kind = crate::spell_script::counters::counter_draw(trigger, &vars)?;
                if card.counter_draw_type.replace(kind).is_some() {
                    return Err("duplicate counter draw trigger".into());
                }
            } else if mode == Some("Always")
                && crate::ability::field(trigger, "IsPresent").is_some()
                && linked.is_some_and(|line| crate::ability::field(line, "DB") == Some("Sacrifice"))
            {
                let filter = crate::spell_script::sacrifice_without_permanent(trigger, &vars)?;
                if card.state_sacrifice.replace(filter.into()).is_some() {
                    return Err("multiple state sacrifice triggers".into());
                }
            } else if trigger.starts_with("Mode$ Always ") {
                if card
                    .zero_ice_token
                    .replace(crate::spell_script::depths::zero_ice(trigger, &vars)?)
                    .is_some()
                {
                    return Err("multiple zero-ice triggers".into());
                }
            } else if mode == Some("Drawn") {
                draw_triggers.push(crate::spell_script::draw_triggers::drawn(trigger, &vars)?);
            } else if trigger.starts_with("Mode$ DamageDoneOnce ")
                && crate::ability::field(trigger, "TriggerZones") == Some("Graveyard")
            {
                let cost = crate::spell_script::combat_graveyard_return(trigger, &vars)?;
                if card
                    .combat_graveyard_return
                    .replace(std::sync::Arc::new(cost))
                    .is_some()
                {
                    return Err("duplicate combat graveyard return".into());
                }
            } else if mode == Some("DamageDoneOnce")
                && crate::ability::field(trigger, "ValidTarget") == Some("Card.Self")
            {
                let rule = crate::spell_script::damage_received::compile(trigger, &vars)?;
                card.damage_received = card.damage_received.iter().copied().chain([rule]).collect();
            } else if trigger.starts_with("Mode$ DamageDealtOnce ") {
                if crate::ability::field(trigger, "ValidSource") == Some("Card.RedSource+YouCtrl") {
                    let amount =
                        crate::spell_script::counters::red_damage_counters(trigger, &vars)?;
                    if std::mem::replace(&mut card.red_damage_counters, amount) != 0 {
                        return Err("multiple red damage counter triggers".into());
                    }
                    continue;
                }
                if linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("LoseLife")) {
                    crate::spell_script::lose_life_and_transform_on_damage(trigger, &vars)?;
                    if std::mem::replace(&mut card.damage_life_loss_transform, true) {
                        return Err("multiple damage transformation triggers".into());
                    }
                    continue;
                }
                crate::spell_script::gain_damage_dealt(trigger, "Card.Self", &vars)?;
                if std::mem::replace(&mut card.gain_dealt_damage, true) {
                    return Err("multiple life gain damage triggers".into());
                }
            } else if trigger.starts_with("Mode$ TurnFaceUp ") {
                let effect = crate::spell_script::morph::turn_up_effect(trigger, &vars)?;
                if card
                    .turned_up
                    .replace(std::sync::Arc::new(effect))
                    .is_some()
                {
                    return Err("multiple face-up triggers".into());
                }
            } else if card.equipment.is_some()
                && mode == Some("DamageDone")
                && crate::ability::field(trigger, "ValidSource") == Some("Card.EquippedBy")
                && crate::ability::field(trigger, "ValidTarget") == Some("Creature")
            {
                crate::spell_script::equipment::exile_damaged(trigger, &vars)?;
                if std::mem::replace(&mut card.damage_rules.exile_creature_hit_by_equipped, true) {
                    return Err("duplicate equipment damage trigger".into());
                }
            } else if let Some(rule) = if mode == Some("BecomesTarget") {
                Some(crate::spell_script::target_trigger::compile(
                    trigger, &vars,
                )?)
            } else if mode == Some("SpellCast") {
                crate::spell_script::target_trigger::heroic(trigger, &vars).ok()
            } else {
                None
            } {
                card.target_triggers = Some(
                    card.target_triggers
                        .iter()
                        .flat_map(|rules| rules.iter().copied())
                        .chain([rule])
                        .collect(),
                );
            } else if mode == Some("DamageDone")
                && let Ok(effect) = crate::spell_script::draw_triggers::combat_hit(trigger, &vars)
                && !matches!(effect, crate::game::combat_hit::Effect::Tokens(_))
            {
                card.combat_hit_effects = Some(
                    card.combat_hit_effects
                        .iter()
                        .flat_map(|effects| effects.iter().copied())
                        .chain([effect])
                        .collect(),
                );
            } else if creature
                && trigger.starts_with("Mode$ DamageDone ")
                && let Some((tribal, hit)) =
                    crate::spell_script::draw_triggers::player_hit(trigger, &vars)?
            {
                let slot = if tribal {
                    &mut card.on_ninja_player_hit
                } else {
                    &mut card.on_combat_player_hit
                };
                if slot.replace(hit).is_some() {
                    return Err("duplicate player damage trigger".into());
                }
            } else if creature
                && trigger.starts_with("Mode$ DamageDone ")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .and_then(|a| crate::ability::field(a, "DB"))
                    == Some("Draw")
            {
                crate::spell_script::draw_triggers::combat_draw(trigger, &vars)?;
                if std::mem::replace(&mut card.combat_draw_both, true) {
                    return Err("multiple combat draw triggers".into());
                }
            } else if trigger.starts_with("Mode$ DamageDone ")
                && crate::ability::field(trigger, "Execute")
                    .and_then(|k| vars.get(k))
                    .and_then(|a| crate::ability::field(a, "DB"))
                    == Some("Token")
            {
                let rule = crate::spell_script::combat_tokens(trigger, &vars)?;
                if card.combat_tokens.replace(rule).is_some() {
                    return Err("multiple combat token triggers".into());
                }
            } else if creature && trigger.starts_with("Mode$ DamageDone ") {
                if card.destroys_combat_victim {
                    return Err("multiple combat damage triggers".into());
                }
                card.destroys_combat_victim =
                    crate::spell_script::destroys_combat_victim(trigger, &vars)?;
            } else if trigger.starts_with("Mode$ SpellCast")
                && trigger
                    .split('|')
                    .any(|part| part.trim() == "TriggerZones$ Graveyard")
            {
                crate::spell_script::return_on_cast_from_outside_hand(trigger, &vars)?;
                if card.returns_on_cast_from_outside_hand {
                    return Err("duplicate graveyard cast trigger".into());
                }
                card.returns_on_cast_from_outside_hand = true;
            } else if mode == Some("ChangesZoneAll")
                && crate::ability::field(trigger, "Destination")
                    == Some("Ante,Command,Exile,Hand,Library")
            {
                let amount = crate::spell_script::departure_experience(trigger, &vars)?;
                if card
                    .experience_on_nondeath_departure
                    .replace(amount)
                    .is_some()
                {
                    return Err("duplicate departure experience trigger".into());
                }
            } else if trigger.starts_with("Mode$ ChangesZoneAll ")
                && crate::ability::field(trigger, "ValidCards") == Some("Card.token+YouCtrl")
                && crate::spell_script::zone_triggers::token_batch_counters(trigger, &vars).is_ok()
            {
                if std::mem::replace(&mut card.counter_on_token_batch, true) {
                    return Err("duplicate batch token entry counter trigger".into());
                }
            } else if trigger.starts_with("Mode$ ChangesZoneAll ")
                && crate::ability::field(trigger, "ValidCards") == Some("Artifact.YouCtrl")
                && crate::spell_script::zone_triggers::artifact_damage(trigger, &vars).is_ok()
            {
                if std::mem::replace(&mut card.artifact_entry_damage, true) {
                    return Err("duplicate artifact entry damage".into());
                }
            } else if trigger.starts_with("Mode$ ChangesZone") {
                if let Some(rule) =
                    crate::spell_script::graveyard_play::departure_counters(trigger, &vars)?
                {
                    if card.graveyard_departure_counters.replace(rule).is_some() {
                        return Err("duplicate graveyard departure counter trigger".into());
                    }
                    continue;
                }
                if crate::ability::field(trigger, "ValidCard") == Some("Card.Self+!HasCounters")
                    && crate::ability::field(trigger, "Execute")
                        .and_then(|k| vars.get(k))
                        .and_then(|action| crate::ability::field(action, "WithCountersType"))
                        == Some("STUN")
                {
                    let count =
                        crate::spell_script::death::return_with_stun_on_death(trigger, &vars)?;
                    if card.return_with_stun_on_death.replace(count).is_some() {
                        return Err("duplicate stunned return trigger".into());
                    }
                    continue;
                }
                if crate::ability::field(trigger, "ValidCard") == Some("Creature.DamagedBy") {
                    crate::spell_script::death::gain_for_creature_damaged_by_source(
                        trigger, &vars,
                    )?;
                    if std::mem::replace(&mut card.damage_rules.gain_for_creature_death, true) {
                        return Err("duplicate life gain for damaged creatures".into());
                    }
                    continue;
                }
                if let Some(rule) = crate::spell_script::death::return_to_hand(trigger, &vars)? {
                    if card.return_to_hand_on_death.replace(rule).is_some() {
                        return Err("duplicate return to hand on death".into());
                    }
                    continue;
                }
                if let Some(amount) = crate::spell_script::death::draw(trigger, &vars)? {
                    if std::mem::replace(&mut card.draw_on_death, amount) != 0 {
                        return Err("duplicate death draw".into());
                    }
                    continue;
                }
                if let Some(budget) = crate::spell_script::death::creature_budget(trigger, &vars)? {
                    if card.death_creature_budget.replace(budget).is_some() {
                        return Err("duplicate creature search on death".into());
                    }
                    continue;
                }
                if let Some(time) = crate::spell_script::death::suspend(trigger, &vars)? {
                    if card.suspend_on_death.replace(time).is_some() {
                        return Err("duplicate suspend on death".into());
                    }
                    continue;
                }
                if crate::spell_script::death::exiles_permanent(trigger, &vars)? {
                    if std::mem::replace(&mut card.dies_exile_permanent, true) {
                        return Err("duplicate permanent exile death trigger".into());
                    }
                    continue;
                }
                if let Some((rule, other_artifact)) =
                    crate::spell_script::graveyard_recovery::trigger(trigger, &vars)?
                {
                    let slot = if other_artifact {
                        &mut card.artifact_death_recovery
                    } else {
                        &mut card.death_recovery
                    };
                    if slot.replace(std::sync::Arc::new(rule)).is_some() {
                        return Err("duplicate death recovery trigger".into());
                    }
                    continue;
                }
                if crate::ability::field(trigger, "TriggerZones") == Some("Graveyard")
                    && crate::ability::field(trigger, "ValidCard") == Some("Land.YouCtrl")
                {
                    crate::spell_script::return_on_land_entry(trigger, &vars)?;
                    if std::mem::replace(&mut card.returns_on_land_entry, true) {
                        return Err("duplicate landfall return trigger".into());
                    }
                    continue;
                }
                if crate::ability::field(trigger, "Origin") == Some("Battlefield")
                    && crate::ability::field(trigger, "Destination") == Some("Graveyard")
                    && crate::ability::field(trigger, "Execute")
                        .and_then(|k| vars.get(k))
                        .is_some_and(|a| {
                            crate::ability::field(a, "DB") == Some("Sacrifice")
                                && crate::ability::field(a, "SacValid") == Some("Creature")
                        })
                {
                    let rule = crate::spell_script::death::opponent_sacrifices(trigger, &vars)?;
                    if card.death_forces_sacrifice.replace(rule).is_some() {
                        return Err("duplicate sacrifice death trigger".into());
                    }
                    continue;
                }
                if let Some(rule) =
                    crate::spell_script::death::legendary_death_copy(trigger, &vars)?
                {
                    if card.legendary_death_copy.replace(rule).is_some() {
                        return Err("duplicate legendary death copy trigger".into());
                    }
                    continue;
                }
                if let Some(effect) =
                    crate::spell_script::death::return_transformed(trigger, &vars)?
                {
                    if card.death_transform.replace(effect).is_some() {
                        return Err("duplicate death transform trigger".into());
                    }
                    continue;
                }
                if let Some(effect) = crate::spell_script::death::death_tokens(trigger, &vars)? {
                    if card
                        .dies_tokens
                        .replace(std::sync::Arc::new(effect))
                        .is_some()
                    {
                        return Err("duplicate death token trigger".into());
                    }
                    continue;
                }
                if let Some(action) = crate::spell_script::graveyard_death(trigger, &vars)? {
                    match action {
                        GraveyardDeathAction::Tokens(e)
                            if card.graveyard_death_tokens.replace(e).is_none() => {}
                        GraveyardDeathAction::ExileSelf
                            if !card.graveyard_opponent_death_exiles =>
                        {
                            card.graveyard_opponent_death_exiles = true
                        }
                        _ => return Err("duplicate graveyard death trigger".into()),
                    }
                    continue;
                }
                if crate::spell_script::returns_when_milled(trigger, &vars)? {
                    if card.returns_when_milled {
                        return Err("multiple mill-return triggers".into());
                    }
                    card.returns_when_milled = true;
                    continue;
                }
                if let Some(draw) = crate::spell_script::paid_draw_on_death(trigger, &vars)? {
                    if card.paid_draw_on_death.replace(draw).is_some() {
                        return Err("multiple paid death draw triggers".into());
                    }
                    continue;
                }
                if let Some(amount) = crate::spell_script::life_on_death(trigger, &vars)? {
                    if card.life_on_death.replace(amount).is_some() {
                        return Err("multiple death life triggers".into());
                    }
                    continue;
                }
                let entry = crate::spell_script::entry_trigger(trigger, &vars)?;
                if let crate::game::EntryAction::AttachmentTransfer(rule) = entry.action
                    && rule.items == crate::game::attachment_transfer::Items::Source
                    && !card.has_type("Equipment")
                    && !card.has_type("Fortification")
                    && !card.has_type("Aura")
                {
                    return Err("unsupported attachment transfer source".into());
                }
                if let crate::game::EntryAction::Attach(rule) = entry.action
                    && !rule.targets_equipment
                    && if rule.use_entrant {
                        !matches!(
                            entry.subject,
                            crate::game::EntrySubject::ControlledEquipment
                                | crate::game::EntrySubject::ThisOrOtherControlled("Equipment")
                        )
                    } else {
                        !card.has_type("Equipment") && !card.has_type("Fortification")
                    }
                {
                    return Err("unsupported attachment source".into());
                }
                card.push_entry_trigger(entry);
            } else if mode == Some("SpellCast")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "AB") == Some("Mill"))
            {
                let rule = crate::spell_script::mill_on_cast(trigger, action)?;
                if card
                    .spell_cast_mill
                    .replace(std::sync::Arc::new(rule))
                    .is_some()
                {
                    return Err("multiple mill triggers".into());
                }
            } else if mode == Some("SpellCast")
                && let Ok(rule) = crate::spell_script::battlefield_cast_trigger(trigger, &vars)
            {
                cast_triggers.push(rule);
            } else if layout == Some("Prepare")
                && mode == Some("Attacks")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "Attributes") == Some("Prepared"))
            {
                if card
                    .prepare_on_attack
                    .replace(crate::spell_script::prepare_attack(trigger, action)?)
                    .is_some()
                {
                    return Err("duplicate prepare attack trigger".into());
                }
            } else if mode == Some("AttackersDeclared")
                && let Ok(rule) = crate::spell_script::explore::attack(trigger, &vars)
            {
                if card.attack_explore.replace(rule).is_some() {
                    return Err("multiple attack exploration triggers".into());
                }
            } else if mode == Some("Explores") {
                explore_rewards.push(crate::spell_script::explore::reward(trigger, &vars)?);
            } else if matches!(
                mode,
                Some("AttackersDeclared" | "AttackersDeclaredOneTarget")
            ) && let Ok(rule) =
                crate::spell_script::declared_attack_tokens(trigger, &vars)
            {
                if card.declared_attack_tokens.replace(rule).is_some() {
                    return Err("multiple attack-declaration token triggers".into());
                }
            } else if mode == Some("Attacks")
                && crate::ability::field(trigger, "ValidCard")
                    == Some("Creature.ChosenType+YouCtrl")
                && let Some(action) =
                    linked.filter(|a| crate::ability::field(a, "DB") == Some("Draw"))
            {
                let count = crate::spell_script::draw_for_chosen_type_attack(trigger, action)?;
                if card.draw_for_chosen_type_attack.replace(count).is_some() {
                    return Err("multiple chosen type attack draw triggers".into());
                }
            } else if mode == Some("Attacks")
                && linked.is_some_and(|a| crate::ability::field(a, "DB") == Some("Mill"))
            {
                let count = crate::spell_script::attack_mill(trigger, linked.unwrap())?;
                if card.attack_mill.replace(count).is_some() {
                    return Err("duplicate attack mill".into());
                }
            } else if mode == Some("Attacks")
                && linked.is_some_and(|a| {
                    crate::ability::field(a, "TokenOwner") == Some("TriggeredAttackerController")
                })
            {
                if card
                    .typed_attack_tokens
                    .replace(crate::spell_script::typed_attack_tokens(trigger, &vars)?)
                    .is_some()
                {
                    return Err("duplicate typed attack token trigger".into());
                }
            } else if mode == Some("Attacks")
                && let Some(action) = linked
                && let Some(rule) = counters::attack_counter_doubler(trigger, action)?
            {
                if card.attack_counter_doubler.replace(rule).is_some() {
                    return Err("multiple attack counter multipliers".into());
                }
            } else if creature && trigger.starts_with("Mode$ Attacks ") {
                if let Some(rule) = crate::spell_script::attack_graveyard_tokens(trigger, &vars)? {
                    if card.attack_graveyard.replace(rule).is_some() {
                        return Err("multiple attack graveyard token triggers".into());
                    }
                    continue;
                }
                if let Some((effect, attacking)) =
                    crate::spell_script::attack_tokens(trigger, &vars)?
                {
                    card.tokens_enter_attacking = attacking;
                    if card.attack_tokens.replace(effect).is_some() {
                        return Err("multiple attack token triggers".into());
                    }
                    continue;
                }
                if let Some(amount) = counters::controlled_attack_damage(trigger, &vars)? {
                    if card.damage_per_attacking_creature.replace(amount).is_some() {
                        return Err("multiple controlled-creature attack damage triggers".into());
                    }
                    continue;
                }
                if card
                    .attack_trigger
                    .replace(counters::attack_trigger(trigger, &vars)?)
                    .is_some()
                {
                    return Err("multiple attack triggers".into());
                }
            } else if mode == Some("Phase")
                && let Ok(rule) = crate::spell_script::phase_trigger::compile(trigger, &vars)
            {
                phase_triggers.push(rule);
            } else {
                other.push(trigger);
            }
        }
        card.phase_sacrifices = phase_sacrifices.into();
        card.phase_triggers = phase_triggers.into();
        card.draw_triggers = draw_triggers.into();
        card.explore_rewards = explore_rewards.into();
        card.enchantment_triggers = enchantment_triggers.into();
        card.life_change_triggers = life_change_triggers.into();
        card.land_play_triggers = land_play_triggers.into();
        card.discard_batch_tokens = discard_batch_tokens.into();
        card.graveyard_entry_delays = graveyard_entry_delays.into();
        triggers = other;
    }
    if search_exile.is_some() {
        return Err("library search replacement requires a search controller".into());
    }
    if !creature
        && card.has_type("Enchantment")
        && fields
            .get("A")
            .is_some_and(|a| a.starts_with("SP$ PermanentNoncreature "))
    {
        crate::spell_script::never_cast_permanent(fields.remove("A").unwrap(), card.cost)?;
        card.ai_never_cast = true;
    }
    if !creature
        && !matches!(kind, "Instant" | "Sorcery")
        && fields
            .get("A")
            .is_some_and(|a| crate::ability::field(a, "AB") == Some("Token"))
    {
        card.tap_tokens = Some(crate::spell_script::tokens(
            fields.remove("A").unwrap(),
            &vars,
        )?);
    }
    if (fields.contains_key("A") && !creature && !matches!(kind, "Instant" | "Sorcery"))
        || (!triggers.is_empty() && !matches!(kind, "Enchantment" | "Artifact") && !creature)
        || ((lifelink || deathtouch || fields.contains_key("PT"))
            && !creature
            && card
                .tap_creatures
                .as_deref()
                .is_none_or(|a| a.form.is_none()))
    {
        return Err("unsupported combination of type and rules".into());
    }
    let land = card.has_type("Land");
    if land {
        if raw_cost != "no cost" || !creature && !triggers.is_empty() {
            return Err("unsupported land definition".into());
        }
        let intrinsic = [
            ("Plains", Color::White),
            ("Island", Color::Blue),
            ("Swamp", Color::Black),
            ("Mountain", Color::Red),
            ("Forest", Color::Green),
        ];
        let mut basic = None;
        let mut colors = 0;
        for (ty, c) in intrinsic {
            if card.has_type(ty) {
                basic = Some(c);
                colors |= 1 << c as u8;
            }
        }
        card.permanent = Permanent::Land;
        if colors != 0 {
            if let Some(ability) = &mut card.mana_ability {
                if ability.taps
                    && ability.sacrifice == crate::mana::SacrificeCost::None
                    && ability.amount == 1
                {
                    ability.colors |= colors;
                } else {
                    card.additional_mana.push(*ability);
                    *ability = crate::mana::PermanentMana::tap(colors);
                }
            } else if !creature && card.has_type("Basic") && colors.count_ones() == 1 {
                card.permanent = Permanent::BasicLand(basic.unwrap());
            } else {
                card.mana_ability = Some(crate::mana::PermanentMana::tap(colors));
            }
        }
    }
    if creature {
        if let Some(ability) = fields.get("A") {
            if ability.starts_with("AB$ Pump ")
                && crate::ability::field(ability, "Cost") == Some("Discard<1/Card>")
            {
                card.discard_pump =
                    Some(crate::spell_script::madness::discard_pump(ability, &vars)?);
            } else if ability.starts_with("AB$ Pump ")
                && crate::ability::field(ability, "ActivationZone") == Some("Hand")
            {
                card.bloodrush = Some(std::sync::Arc::new(crate::spell_script::bloodrush(
                    ability, &vars,
                )?));
            } else if ability.starts_with("AB$ Pump ")
                && crate::ability::field(ability, "SubAbility")
                    .and_then(|k| vars.get(k))
                    .is_some_and(|sub| crate::ability::field(sub, "ReplacementEffects").is_some())
            {
                card.split_damage = Some(std::sync::Arc::new(
                    crate::spell_script::split_damage::ability(ability, &vars)?,
                ));
            } else if ability.starts_with("AB$ Pump ") {
                card.self_pump = Some(crate::spell_script::self_pump(ability, &vars)?);
            } else if ability.starts_with("AB$ DigUntil ") {
                card.sacrifice_to_mill = Some(crate::spell_script::sacrifice_to_mill(ability)?);
            } else if ability.starts_with("AB$ Protection ") {
                card.tap_protection = Some(crate::spell_script::tap_protection(ability)?);
            } else if ability.starts_with("AB$ PreventDamage") {
                card.tap_prevent = Some(crate::spell_script::tap_prevent(ability)?);
            } else if ability.starts_with("AB$ DamageAll") {
                crate::spell_script::black_sweep(ability, &vars)?;
                card.black_x_sweep = true;
            } else if ability.starts_with("AB$ DealDamage") {
                if ability.split('|').any(|f| f.trim() == "NumDmg$ X") {
                    card.sacrifice_damage_x =
                        Some(crate::spell_script::sacrifice_damage_x(ability, &vars)?);
                } else {
                    card.tap_damage =
                        Some(crate::spell_script::single_target_damage(ability, "T")?);
                }
            } else if ability.starts_with("AB$ Token") {
                card.tap_tokens = Some(crate::spell_script::tokens(ability, &vars)?);
            } else {
                return Err(format!("unsupported activated ability {ability}"));
            }
        }
        for trigger in triggers {
            if trigger.starts_with("Mode$ SpellCast") {
                cast_triggers.push(crate::spell_script::battlefield_cast_trigger(
                    trigger, &vars,
                )?);
                continue;
            }
            let attacking = crate::spell_script::compile_block_trigger(trigger, &vars)?;
            let flag = if attacking {
                &mut card.destroy_blocker_gain_life
            } else {
                &mut card.destroy_attacker_gain_life
            };
            if *flag {
                return Err("repeated combat trigger".into());
            }
            *flag = true;
        }
        let (p, t) = fields
            .get("PT")
            .ok_or("missing PT")?
            .split_once('/')
            .ok_or("invalid PT")?;
        card.permanent = Permanent::Creature {
            power: if p.contains('*')
                && card
                    .defined_stats
                    .as_ref()
                    .is_some_and(|rule| rule.has_variable_power())
            {
                0
            } else {
                p.parse().map_err(|_| "unsupported power")?
            },
            toughness: if let Some(rule) = card.defined_stats.as_ref()
                && rule.has_variable_toughness()
                && t.contains('*')
            {
                if matches!(rule, crate::game::DefinedStats::Formula(_)) {
                    // SetToughness includes its own offset, even where the printed stat displays it.
                    0
                } else {
                    let offset = match t {
                        "*" => 0,
                        raw => raw
                            .strip_prefix("*+")
                            .or_else(|| raw.strip_suffix("+*"))
                            .ok_or("unsupported printed toughness")?
                            .parse()
                            .map_err(|_| "invalid toughness offset")?,
                    };
                    if offset != rule.toughness_bonus() {
                        return Err("toughness formula differs from printed offset".into());
                    }
                    offset
                }
            } else {
                t.parse().map_err(|_| "unsupported toughness")?
            },
            lifelink,
            deathtouch,
        };
    } else if !land {
        match kind {
            "Instant" | "Sorcery" => {
                let ability = fields.get("A").ok_or("missing spell effect")?;
                if crate::ability::field(ability, "SP") == Some("Charm") {
                    card.modal = Some(std::sync::Arc::new(crate::spell_script::modal::compile(
                        ability,
                        &vars,
                        modal_costs.take().unwrap_or(modal::Costs::None),
                    )?));
                } else if matches!(
                    crate::ability::field(ability, "SP"),
                    Some(
                        "Pump"
                            | "PutCounter"
                            | "DealDamage"
                            | "TapOrUntap"
                            | "ChangeZone"
                            | "Destroy"
                    )
                ) && [
                    "TargetMin",
                    "TargetMax",
                    "TargetUnique",
                    "DamageMap",
                    "SubAbility",
                ]
                .iter()
                .any(|k| crate::ability::field(ability, k).is_some())
                    && let Ok(spec) = crate::spell_script::target_clauses::compile(ability, &vars)
                {
                    card.target_clauses = Some(std::sync::Arc::new(spec));
                } else {
                    let mut rolls = Vec::new();
                    let mut flips = Vec::new();
                    let (effects, discard_cost) = crate::spell_script::compile_spell(
                        ability, &vars, card.cost, &mut rolls, &mut flips,
                    )?;
                    card.spell_rolls = rolls.into();
                    card.spell_flips = flips.into();
                    card.spell = effects.into();
                    card.discard_cost = discard_cost;
                    card.ai_targets_large_creatures = crate::ability::field(ability, "AITgts")
                        == Some("Card.cmcGE3,Card.powerGE3");
                }
            }
            _ if card.has_type("Planeswalker")
                && triggers.is_empty()
                && !fields.contains_key("A") =>
            {
                let starting_loyalty = fields
                    .get("Loyalty")
                    .ok_or("missing starting loyalty")?
                    .parse()
                    .map_err(|_| "unsupported starting loyalty")?;
                card.permanent = Permanent::Planeswalker { starting_loyalty };
            }
            "Battle Siege" => {
                let starting_defense = fields
                    .get("Defense")
                    .ok_or("missing starting defense")?
                    .parse()
                    .map_err(|_| "unsupported starting defense")?;
                card.permanent = Permanent::Siege { starting_defense };
                card.entry_choice =
                    Some(crate::game::cast_restriction::ChoiceKind::BattleProtector);
            }
            "Artifact" if !triggers.is_empty() => {
                let [trigger] = triggers.as_slice() else {
                    return Err("unsupported artifact triggers".into());
                };
                if trigger.starts_with("Mode$ Phase ") {
                    crate::spell_script::hand_entry::charge_at_upkeep(trigger, &vars)?;
                    card.charge_at_upkeep = true;
                } else {
                    card.spell_cast_counter =
                        Some(crate::spell_script::cast_counter(trigger, &vars)?);
                }
                card.permanent = Permanent::Artifact;
            }
            _ if card.has_type("Artifact")
                && triggers.is_empty()
                && (card.mana_ability.is_some()
                    || card
                        .tap_creatures
                        .as_deref()
                        .is_some_and(|a| a.form.is_some())
                    || matches!(
                        kind,
                        "Artifact Equipment"
                            | "Artifact Fortification"
                            | "Artifact Clue"
                            | "Artifact Food"
                            | "Artifact Map"
                            | "Artifact Mutagen"
                            | "Artifact Attraction"
                            | "Artifact Book"
                            | "Artifact"
                            | "Artifact Enchantment"
                            | "Enchantment Artifact"
                    )) =>
            {
                card.permanent = Permanent::Artifact
            }
            _ if enchant.is_some()
                && card.has_type("Enchantment")
                && card.has_type("Aura")
                && triggers.is_empty()
                && !fields.contains_key("A") =>
            {
                card.permanent = Permanent::Enchantment
            }
            "Enchantment Saga" if triggers.is_empty() && !card.chapters.is_empty() => {
                card.permanent = Permanent::Enchantment
            }
            "Enchantment Class"
                if triggers.is_empty()
                    && card.board_abilities.iter().any(|rule| {
                        matches!(
                            rule.effect,
                            crate::game::board_ability::Effect::ClassLevelUp(_)
                        )
                    }) =>
            {
                card.permanent = Permanent::Enchantment
            }
            "Enchantment" | "World Enchantment" if triggers.is_empty() => {
                card.permanent = Permanent::Enchantment
            }
            "Enchantment" => {
                let [trigger] = triggers.as_slice() else {
                    return Err("expected one enchantment trigger".into());
                };
                card.permanent = crate::spell_script::compile_upkeep_win(trigger, &vars)?
            }
            _ => return Err(format!("unsupported type {types}")),
        }
    }
    if card
        .sticker_entry
        .is_some_and(|rule| rule.follow_up == crate::game::stickers::FollowUp::ReanimateWithAura)
    {
        if enchant.is_some()
            || !sticker_aura_cleanup
            || !card.has_type("Enchantment")
            || card.has_type("Aura")
        {
            return Err("incomplete sticker Aura reanimation".into());
        }
        aura.subject = crate::game::aura::Subject::LinkedCreature;
        card.sticker_reanimation_aura = Some(std::sync::Arc::new(aura));
    } else if let Some(subject) = enchant
        && card.has_type("Aura")
    {
        aura.subject = subject;
        if graveyard_aura_cleanup != aura.reanimates {
            return Err("incomplete graveyard Aura reanimation".into());
        }
        aura.beneficial = match vars.get("AttachAILogic").copied() {
            Some("Pump") => true,
            Some("Reanimate") if aura.reanimates => {
                aura.avoid_worldgorger = match vars.get("AttachAITgts").copied() {
                    None => false,
                    Some("Creature.!namedWorldgorger Dragon") => true,
                    Some(_) => return Err("unsupported graveyard Aura target preference".into()),
                };
                true
            }
            None | Some("Curse" | "GainControl") => false,
            Some(other) => return Err(format!("unsupported Aura attachment policy {other}")),
        };
        card.aura = Some(std::sync::Arc::new(aura));
    } else if enchant.is_some()
        || card.aura_board_ability.is_some()
        || sticker_aura_cleanup
        || aura.controls_enchanted
        || !aura.bonuses.is_empty()
        || aura.name_sticker_bonus.is_some()
        || aura.gain_damage_dealt
        || aura.prevents_beam
        || aura.prevents_untap
        || aura.entry_tap_fee.is_some()
    {
        return Err("unsupported enchant condition".into());
    }
    card.on_cast = cast_triggers.into();
    card.self_cast_zone_triggers =
        (!self_cast_zone_triggers.is_empty()).then(|| self_cast_zone_triggers.into());
    card.combo_weight = crate::combo_catalog::Catalog::bundled().weight(&card);
    if card.cost.x_symbols > 0 {
        card.x_choice = crate::x_choice::XChoice::for_ability(script, false);
    }
    card.opening = crate::opening_hand::HandCard::from_script(script)?;
    card.hold = crate::monte_carlo::HoldProfile::from_script(script);
    if modal_costs.is_some() {
        return Err("modal cost without Charm".into());
    }
    if combined.is_some() {
        return Err("unsupported meld ability".into());
    }
    Ok(card)
}

pub fn read_deck<'a>(
    text: &str,
    catalog: &HashMap<&str, Card<'a>>,
) -> Result<Vec<Card<'a>>, String> {
    let list = read_deck_list(text, catalog)?;
    if !list.stickers.is_empty() {
        return Err("sticker sheets require variant zone setup".into());
    }
    if !list.attractions.is_empty() {
        return Err("Attractions require variant zone setup".into());
    }
    if !list.commanders.is_empty() {
        return Err("Commander deck requires command zones".into());
    }
    Ok(list.main)
}
pub fn read_deck_list<'a>(
    text: &str,
    catalog: &HashMap<&str, Card<'a>>,
) -> Result<crate::deck::DeckList<Card<'a>>, String> {
    read_deck_list_with(text, |raw| {
        let name = crate::card_request::Request::parse(raw).name;
        catalog
            .get(name)
            .cloned()
            .ok_or_else(|| format!("unsupported card: {name}"))
    })
}

pub fn read_deck_list_with<'a>(
    text: &str,
    resolve: impl FnMut(&str) -> Result<Card<'a>, String>,
) -> Result<crate::deck::DeckList<Card<'a>>, String> {
    let list = crate::deck::DeckList::parse_entries(text, resolve)?;
    if !list.avatars.is_empty() {
        return Err("avatars require Vanguard setup".into());
    }
    if list.stickers.iter().any(|c| c.sticker_sheet.is_none())
        || list
            .main
            .iter()
            .chain(&list.sideboard)
            .chain(&list.commanders)
            .chain(&list.attractions)
            .any(|c| c.sticker_sheet.is_some())
    {
        return Err("sticker sheets belong in the Stickers section".into());
    }
    validate_attraction_deck(&list)?;
    if list.main.len() < 7 {
        return Err("deck cannot provide opening hand".into());
    }
    if !list.commanders.is_empty() {
        use crate::deck::{DeckList, Printed};
        let printed = |cards: &[Card<'a>]| {
            cards
                .iter()
                .map(|card| Printed::read(card.script))
                .collect::<Result<Vec<_>, _>>()
        };
        let mut audit = DeckList::new(&list.name, printed(&list.main)?);
        audit.commanders = printed(&list.commanders)?;
        if let Some(problem) = audit.conformance_problem() {
            return Err(problem.to_string());
        }
    }
    Ok(list)
}

fn validate_attraction_deck(list: &crate::deck::DeckList<Card>) -> Result<(), &'static str> {
    if list.attractions.iter().any(|c| !c.is_attraction_card())
        || list
            .main
            .iter()
            .chain(&list.sideboard)
            .chain(&list.commanders)
            .any(Card::is_attraction_card)
    {
        return Err("Attractions belong in the Attractions section");
    }
    if !list.attractions.is_empty() {
        let names: std::collections::BTreeSet<_> =
            list.attractions.iter().map(|card| card.name).collect();
        if names.len() < 10 || names.len() != list.attractions.len() {
            return Err(
                "a Constructed Attraction deck requires at least ten differently named cards",
            );
        }
    }
    Ok(())
}

#[derive(PartialEq, Clone, Debug)]
pub(crate) struct Rng {
    pub(crate) state: u64,
    pub(crate) calls: u64,
}
impl Rng {
    pub(crate) fn new(state: u64) -> Self {
        Self { state, calls: 0 }
    }
    pub(crate) fn next(&mut self) -> u64 {
        self.calls = self.calls.wrapping_add(1);
        self.state = self.state.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.state;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    pub(crate) fn below(&mut self, bound: u64) -> u64 {
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let value = self.next();
            if value >= threshold {
                return value % bound;
            }
        }
    }
    pub(crate) fn next_fraction(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u32 << 24) as f32
    }
    pub(crate) fn shuffle<T>(&mut self, cards: &mut [T]) {
        for i in (1..cards.len()).rev() {
            let j = self.next() % (i as u64 + 1);
            cards.swap(i, j as usize);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AiPolicy {
    pub full_simulation: bool,
    pub land_planner: bool,
    pub land_removal: crate::game::depths::RemovalPolicy,
    pub danger_thresholds: (u8, u8),
    pub play_aggro: bool,
    pub scry_settings: crate::game::ScrySettings,
    pub attack_search: Option<crate::monte_carlo::Config>,
    pub spell_search: Option<crate::monte_carlo::Config>,
    pub strength: crate::monte_carlo::Strength,
    pub archetype: crate::opening_hand::Archetype,
    pub deck_plan: crate::deck_plan::Setting,
    pub decision_time: std::time::Duration,
}
impl AiPolicy {
    fn rollout_strength(self, game: &Game) -> crate::monte_carlo::Strength {
        if self.strength == Default::default() {
            game.match_strength
        } else {
            self.strength
        }
    }

    pub fn spell_mode(self) -> crate::deck_ai::AiMode {
        if self.full_simulation {
            crate::deck_ai::AiMode::FullSimulation
        } else if self.spell_search.is_some() {
            crate::deck_ai::AiMode::FlatMonteCarlo
        } else {
            crate::deck_ai::AiMode::Heuristic
        }
    }
}
impl Default for AiPolicy {
    fn default() -> Self {
        Self {
            full_simulation: false,
            land_planner: true,
            land_removal: Default::default(),
            danger_thresholds: (4, 4),
            play_aggro: false,
            scry_settings: Default::default(),
            attack_search: None,
            spell_search: None,
            strength: Default::default(),
            archetype: crate::opening_hand::Archetype::Midrange,
            deck_plan: Default::default(),
            decision_time: DECISION_TIME,
        }
    }
}
fn main_land_choice(game: &mut Game, policy: AiPolicy) -> Option<PriorityPlay> {
    let seat = game.active;
    if !game.can_play_land() {
        return None;
    }
    let player = game.player(seat);
    let first = crate::land_planner::for_game(game, seat, policy.land_planner)
        .filter(|&i| game.ai_land_acceptable(seat, Some(i), |g| g.play_land(i)));
    let mut exile_lands = game.granted_exile_lands(seat).filter(|(play, c)| {
        player.wants_land_drop(c)
            && game.ai_land_acceptable(seat, None, |g| g.play_land_from_exile(*play))
    });
    let origin = game
        .library_top_land_face(seat)
        .filter(|&face| {
            game.ai_land_acceptable(seat, None, |g| {
                g.play_land_face(LandOrigin::LibraryTop, face)
            })
        })
        .map(|_| LandOrigin::LibraryTop)
        .or_else(|| exile_lands.next().map(|(play, _)| LandOrigin::Exile(play)))
        .or_else(|| first.map(LandOrigin::Hand))
        .or_else(|| {
            game.preferred_graveyard_land()
                .map(|(owner, id)| LandOrigin::Graveyard {
                    owner,
                    id,
                    grant: None,
                })
        })?;
    let card = origin.card_in(game)?;
    let heuristic = PriorityPlay::for_land(origin, card.first_land_face()?);
    let controller = &player.monte_carlo;
    if game.is_search_simulation()
        || !controller.enabled(policy.spell_search.is_some())
        || controller.is_tripped(game.turn)
    {
        return Some(heuristic);
    }
    let Some(mut cfg) = controller
        .config(
            game.turn,
            policy.spell_search.unwrap_or_default(),
            policy.rollout_strength(game),
        )
        .filter(|c| c.land_choice)
    else {
        return Some(heuristic);
    };
    let mut candidates = vec![heuristic.clone()];
    let mut names = vec![card.name];
    for (i, c) in player
        .hand
        .iter()
        .enumerate()
        .filter(|(_, c)| player.wants_land_drop(c))
    {
        if !names.contains(&c.name) && game.ai_land_acceptable(seat, Some(i), |g| g.play_land(i)) {
            names.push(c.name);
            candidates.push(PriorityPlay::for_land(
                LandOrigin::Hand(i),
                c.first_land_face()?,
            ));
            if names.len() == 3 {
                break;
            }
        }
    }
    for (play, card) in exile_lands {
        if names.len() >= 3 {
            break;
        }
        if !names.contains(&card.name) {
            names.push(card.name);
            candidates.push(PriorityPlay::for_land(
                LandOrigin::Exile(play),
                card.first_land_face()?,
            ));
        }
    }
    if names.len() < 3 {
        for (owner, id, c) in game.heuristic_graveyard_lands(seat) {
            if !names.contains(&c.name)
                && game.ai_land_acceptable(seat, None, |g| g.play_land_from_graveyard(owner, id))
            {
                names.push(c.name);
                candidates.push(PriorityPlay::for_land(
                    LandOrigin::Graveyard {
                        owner,
                        id,
                        grant: None,
                    },
                    c.first_land_face()?,
                ));
                if names.len() == 3 {
                    break;
                }
            }
        }
    }
    if candidates.len() == 1 {
        return Some(heuristic);
    }
    cfg.consider_holding = false;
    cfg.extra_candidates = 0;
    cfg.target_variants = 0;
    spell_search::compare_priority_plays(game, cfg, None, candidates)
}

fn play_main_lands(game: &mut Game, policy: AiPolicy) -> Result<(), &'static str> {
    while let Some(play) = main_land_choice(game, policy) {
        apply_priority_play(game, game.active, play)?;
        game.resolve_with_responses()?;
    }
    Ok(())
}
pub fn main_phase_with_limit(
    game: &mut Game,
    policy: AiPolicy,
    limit: usize,
) -> Result<(), &'static str> {
    game.resolve_with_responses()?;
    if game.outcome != Outcome::InProgress {
        return Ok(());
    }
    let seat = game.active;
    if policy.full_simulation || game.decision_controller(seat) != seat {
        return play_main_casts(game, limit, policy, |_| {});
    }
    if limit > 0
        && let Some((index, target)) = game.preferred_channel(seat)
    {
        game.activate_channel(seat, index, target)?;
        game.resolve_with_responses()?;
    }
    let mut limit = limit;
    while limit > 0 && game.can_play_land() {
        let play = game
            .player(seat)
            .hand
            .iter()
            .enumerate()
            .find_map(|(i, c)| {
                let source = CastFrom::Hand(i);
                (c.discard_land_to_enter && game.payment_from(source, Target::None).is_ok())
                    .then_some(source)
            });
        let Some(source) = play else { break };
        game.try_ai_cast(source, |_| Target::None)?;
        game.resolve_with_responses()?;
        limit -= 1;
    }
    play_main_lands(game, policy)?;
    if limit > 0 {
        game.play_hand_entries(seat, &[])?;
        game.prepare_mass_reanimation(seat, limit)?;
    }
    if game.player(seat).deck_plan.dark_depths {
        game.play_depths_abilities(seat, limit, false)?;
    }
    play_main_casts(game, limit, policy, |_| {})?;
    game.play_depths_abilities(seat, limit, true)?;
    game.use_fade_exile(seat, limit)?;
    for _ in 0..limit {
        if let Some((source, action)) = game.next_vault_action(seat) {
            game.activate_vault_action(source, action)?;
        } else if let Some(action) = game.next_forge_loop(seat) {
            match action {
                crate::game::raker::Action::CastTop => {
                    game.try_ai_cast(CastFrom::LibraryTop, |_| Target::None)?
                }
                crate::game::raker::Action::Draw(source) => game.activate_top_draw(source)?,
            }
        } else if let Some((source, card)) = game.next_cauldron_exile(seat) {
            game.activate_cauldron_exile(source, card)?;
        } else if let Some(action) = game.next_artifact_recursion(seat) {
            game.activate_artifact_recursion(action)?;
        } else if let Some((source, creature)) = game.sacrifice_land_search_play(seat) {
            game.activate_sacrifice_land_search(seat, source, creature)?;
        } else if let Some(source) = game.next_burden_draw(seat) {
            game.activate_burden_draw(source)?;
        } else if let Some(source) = game.next_crown(seat) {
            game.activate_crown(source)?;
        } else if let Some((id, target)) = game.next_peek(seat) {
            game.activate_peek(seat, id, target)?;
        } else {
            break;
        }
        game.resolve_with_responses()?;
    }
    for _ in 0..limit {
        let p = game.player(seat);
        let Some(i) = p
            .hand
            .iter()
            .enumerate()
            .position(|(i, c)| c.suspend.is_some() && game.suspend_payment(seat, i).is_some())
        else {
            break;
        };
        game.suspend(seat, i)?;
        game.resolve_with_responses()?;
    }
    for _ in 0..limit {
        if game.outcome != Outcome::InProgress || crate::ai_timeout::check().is_err() {
            break;
        }
        let Some(id) = game.basic_land_search_play(seat) else {
            break;
        };
        game.activate_basic_land_search(seat, id)?;
        game.resolve_with_responses()?;
    }
    if game.library_out_plan(seat).active()
        || crate::game::doomsday::draws_through_pile(game.player(seat), 1)
    {
        for _ in 0..limit {
            let p = game.player(seat);
            if game.outcome != Outcome::InProgress
                || p.library.is_empty()
                || crate::ai_timeout::check().is_err()
            {
                break;
            }
            let Some(index) = p
                .hand
                .iter()
                .enumerate()
                .position(|(i, c)| c.cycling_life > 0 && game.willing_to_cycle(seat, i))
            else {
                break;
            };
            game.cycle(seat, index)?;
            game.resolve_with_responses()?;
            if game.outcome == Outcome::InProgress {
                play_main_casts(game, limit, policy, |_| {})?;
            }
        }
    }
    if game.outcome == Outcome::InProgress && crate::ai_timeout::check().is_ok() {
        if let Some((source, victim, target)) = game.informer_play(seat) {
            game.activate_mill_outlet(seat, source, victim, target)?;
            game.resolve_with_responses()?;
            if game.outcome == Outcome::InProgress {
                play_main_casts(game, limit, policy, |_| {})?;
            }
        }
        let activated: Vec<_> = game
            .player(seat)
            .battlefield
            .iter()
            .filter_map(|b| {
                (b.card.self_pump.is_some() || b.card.draw_ability.is_some()).then_some(b.id)
            })
            .collect();
        for id in activated {
            if policy.spell_mode() == crate::deck_ai::AiMode::Heuristic
                && game.phase == Phase::Main1
                && game.wants_to_pump(seat, id)
            {
                let budget = game.player(seat).mana_bound(false, false);
                for _ in 0..budget {
                    if crate::ai_timeout::check().is_err() || !game.wants_to_pump(seat, id) {
                        break;
                    }
                    game.activate_self_pump(seat, id)?;
                    game.resolve_with_responses()?;
                    if game.outcome != Outcome::InProgress {
                        return Ok(());
                    }
                }
            } else if game.phase == Phase::Main2
                && let Some(target) = game.preferred_draw_target(seat, id)
            {
                game.activate_draw_for(seat, id, target)?;
                game.resolve_with_responses()?;
                if game.outcome != Outcome::InProgress {
                    return Ok(());
                }
            }
        }
        let proliferate_sources: Vec<_> = game
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.proliferate_cost.is_some())
            .map(|b| b.id)
            .collect();
        for id in proliferate_sources {
            if game.wants_to_proliferate(seat, id) {
                game.activate_proliferate(seat, id)?;
                game.resolve_with_responses()?;
                if game.outcome != Outcome::InProgress {
                    return Ok(());
                }
            }
        }
        for _ in 0..limit {
            let Some((source, victim)) = game.preferred_sacrifice_scry(seat) else {
                break;
            };
            game.ai_sacrifice_for_scry(seat, source, victim)?;
            game.resolve_with_responses()?;
            if game.outcome != Outcome::InProgress {
                return Ok(());
            }
        }
        while let Some((source, creature, target)) = game.preferred_sacrifice_damage(seat) {
            game.sacrifice_for_damage(seat, source, creature, target)?;
            game.resolve_with_responses()?;
            if game.outcome != Outcome::InProgress {
                return Ok(());
            }
        }
        let variable_sources: Vec<_> = game
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.sacrifice_damage_x.is_some())
            .map(|b| b.id)
            .collect();
        for id in variable_sources {
            if let Some((x, target)) = game.discover_damage_x(seat, id) {
                game.activate_damage_x(seat, id, x, target)?;
                game.resolve_with_responses()?;
            }
        }
        // Budget each host from mana already available. Replacing a sacrificed token with another
        // token that can pay the same cost would otherwise leave the AI in a loop.
        let hosts: Vec<_> = game
            .player(seat)
            .battlefield
            .iter()
            .filter_map(|b| b.card.tap_tokens.map(|a| (b.id, a)))
            .collect();
        for (id, ability) in hosts {
            let activations = if ability.tap
                || ability.sacrifice
                || ability.cost.x_symbols > 0
                || ability.cost.remaining() == 0
            {
                1
            } else {
                game.player(seat).mana_bound(false, false) / ability.cost.remaining() as usize
            };
            for _ in 0..activations {
                if crate::ai_timeout::check().is_err() || !game.discovers_token_activation(seat, id)
                {
                    break;
                }
                game.activate_tokens(seat, id)?;
                game.resolve_with_responses()?;
            }
        }
        if let Some(id) = game
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.black_x_sweep && game.nonmana_activation_allowed(&b.card))
            .map(|b| b.id)
        {
            let p = game.player(seat);
            let max = p.max_payable_x(|n| p.pay_ability_in_color(id, Color::Black, n).is_some());
            let x = crate::x_choice::XChoice::DamageAll.adjust(game, seat, max);
            if x > 0 {
                game.activate_black_sweep(seat, id, x)?;
                game.resolve_with_responses()?;
            }
        }
        let items: Vec<_> = game
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.equipment.is_some() && b.attached_to.is_none())
            .map(|b| b.id)
            .collect();
        for item in items {
            if let Some(target) = game.preferred_equip_target(seat, item)
                && game.equip(item, target).is_ok()
            {
                game.resolve_with_responses()?;
            }
        }
    }
    Ok(())
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CastDecision<'a> {
    pub name: &'a str,
    pub source: CastFrom,
    pub target: Target,
}
/// Preview successive spell decisions from the current main-phase position, including responses.
pub fn plan_main_casts<'a>(
    game: &Game<'a>,
    limit: usize,
) -> Result<Vec<CastDecision<'a>>, &'static str> {
    let mut decisions = Vec::new();
    let mut copy = game.clone();
    play_main_casts(&mut copy, limit, AiPolicy::default(), |decision| {
        decisions.push(decision)
    })?;
    Ok(decisions)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PriorityPlay {
    Room(crate::game::rooms::Action),
    Loyalty(crate::game::loyalty::Play),
    Land(usize),
    LandFace {
        origin: LandOrigin,
        face: CardFace,
    },
    ExileLand(crate::game::ExiledLand),
    SearchForLand {
        source: CastFrom,
        sacrifice: crate::game::card_identity::CardId,
        find: crate::game::card_identity::CardId,
    },
    PermanentAbility {
        source: crate::game::depths::PermanentRef,
        action: crate::game::depths::Action,
    },
    GraveyardLand {
        owner: Seat,
        id: u64,
    },
    CastMorph(CastFrom),
    Dash(CastFrom),
    Mutate {
        source: CastFrom,
        target: crate::game::depths::PermanentRef,
    },
    Adventure {
        source: CastFrom,
        target: Target,
        x: u16,
    },
    Omen {
        source: CastFrom,
        target: Target,
        x: u16,
    },
    ModalBack {
        source: CastFrom,
        target: Target,
        x: u16,
    },
    SplitSpell {
        source: CastFrom,
        half: crate::game::split_card::Half,
        target: Target,
        x: u16,
    },
    Warp {
        source: CastFrom,
        x: u16,
    },
    Evoke {
        source: CastFrom,
        exile: Option<crate::game::card_identity::CardId>,
    },
    Blitz {
        source: CastFrom,
        origin: crate::game::BlitzOrigin,
        x: u16,
    },
    PumpSelf(u64),
    DiscardForGraveyardText(u64),
    GraveyardPump {
        source: u64,
        cards: Vec<u64>,
    },
    SacrificeTutor(u64),
    SacrificeForLand {
        source: u64,
        creature: u64,
    },
    HandEntry(u64),
    GraveyardAbility(u64),
    RecoverGraveyardCard(crate::game::graveyard_recovery::Play),
    TargetPlayer {
        source: u64,
        target: Seat,
    },
    TargetPlayerWithX {
        source: u64,
        target: Seat,
        x: u16,
    },
    Animate(crate::game::depths::PermanentRef),
    ArtifactControl(artifact_control::Play),
    DiscardToCopy(crate::game::depths::PermanentRef, usize),
    DiscardCounter {
        source: u64,
        target: Target,
        discard: usize,
    },
    CounterDamage {
        source: u64,
        target: Target,
    },
    TapDamage {
        source: u64,
        target: Target,
    },
    CreateTokens(u64),
    TapCreatures(crate::game::tap_creatures::Activation),
    TurnFaceUp {
        source: u64,
        payment: crate::game::morph::Payment,
    },
    Forecast {
        index: usize,
        tapped: Vec<u64>,
    },
    SacrificeForScry {
        source: u64,
        victim: u64,
    },
    SacrificeForDamage {
        source: u64,
        creature: u64,
        target: Target,
    },
    DamageX {
        source: u64,
        x: u16,
        target: Target,
    },
    Equip {
        source: u64,
        target: u64,
    },
    LibraryMana(u64),
    FetchLand(u64),
    ManaLoop(crate::game::mana_loops::Play),
    ExileGraveyardCard(crate::game::graveyard_exiler::Play),
    Defer(usize),
    Suspend(usize),
    Channel {
        index: usize,
        target: Option<crate::game::depths::PermanentRef>,
    },
    Ninjutsu {
        source: CastFrom,
        attacker: u64,
    },
    Bloodrush {
        index: usize,
        target: crate::game::depths::PermanentRef,
    },
    Reinforce {
        index: usize,
        target: crate::game::depths::PermanentRef,
        x: u16,
    },
    Scavenge {
        source: u64,
        target: crate::game::depths::PermanentRef,
    },
    HandSearch {
        index: usize,
        ability: usize,
    },
    RedirectDamage(crate::game::split_damage::Play),
    Outlast(u64),
    BoardAbility(crate::game::board_ability::Play),
    Retaliation(
        crate::game::depths::PermanentRef,
        crate::game::depths::PermanentRef,
    ),
    ReturnNextSpell(u64),
    SacrificeCounters {
        source: u64,
        victim: u64,
    },
    Monstrosity {
        source: u64,
        x: u16,
    },
    Cast(CastFrom, Target),
    AssemblyCast(crate::game::cast_restriction::AssemblyCast),
    CastWithAdditional {
        source: CastFrom,
        target: Target,
        option: usize,
    },
    CastAlternative {
        source: CastFrom,
        target: Target,
        cost: usize,
    },
    Modal(CastFrom, std::sync::Arc<[modal::ModeChoice]>),
    TargetClauses(CastFrom, std::sync::Arc<[modal::ModeChoice]>),
    DiscardPump {
        source: u64,
        discard: usize,
    },
}

impl PriorityPlay {
    fn for_land(origin: LandOrigin, face: CardFace) -> Self {
        match (origin, face) {
            (LandOrigin::Hand(i), CardFace::Front) => Self::Land(i),
            (LandOrigin::Exile(play), CardFace::Front) => Self::ExileLand(play),
            (
                LandOrigin::Graveyard {
                    owner,
                    id,
                    grant: None,
                },
                CardFace::Front,
            ) => Self::GraveyardLand { owner, id },
            _ => Self::LandFace { origin, face },
        }
    }
    pub fn land_play(&self) -> Option<(LandOrigin, CardFace)> {
        Some(match *self {
            Self::Land(index) => (LandOrigin::Hand(index), CardFace::Front),
            Self::ExileLand(play) => (LandOrigin::Exile(play), CardFace::Front),
            Self::GraveyardLand { owner, id } => (
                LandOrigin::Graveyard {
                    owner,
                    id,
                    grant: None,
                },
                CardFace::Front,
            ),
            Self::LandFace { origin, face } => (origin, face),
            _ => return None,
        })
    }
}

fn deferral_action(game: &Game, seat: Seat, index: usize, card: &Card) -> Option<PriorityPlay> {
    if !game.discovers_deferral(seat, index) {
        return None;
    }
    if card.deferral.is_some() {
        Some(PriorityPlay::Defer(index))
    } else {
        card.suspend.map(|_| PriorityPlay::Suspend(index))
    }
}

/// Rank spells and discard outlets when a controller receives priority on an empty stack.
pub fn choose_priority_play(game: &mut Game, seat: Seat, policy: AiPolicy) -> Option<PriorityPlay> {
    if game.seats().len() > 2 {
        return game.choose_table_priority_play(seat);
    }
    if seat == game.active
        && game.stack_size() == 0
        && matches!(game.phase, Phase::Main1 | Phase::Main2)
    {
        game.begin_spell_choice(seat);
    }
    priority_play(game, seat, policy)
}

pub(crate) fn controlled_priority_play(game: &Game, seat: Seat) -> Option<PriorityPlay> {
    let chooser = game.decision_controller(seat);
    let passing = if game.stack_size() == 0 {
        attack_search::position_value(game, chooser)
    } else {
        let mut copy = game.simulation_copy(crate::game::SimulationKind::Rollout, true);
        copy.resolve_simulation_stack().ok()?;
        attack_search::position_value(&copy, chooser)
    };
    let mut best = None;
    let mut best_score = passing;
    for candidate in simulation_candidates(game, seat) {
        if crate::ai_timeout::check().is_err() {
            break;
        }
        if let Ok(after) = candidate.simulate(game, seat) {
            let score = attack_search::position_value(&after, chooser);
            if score > best_score {
                best_score = score;
                best = Some(candidate.action);
            }
        }
    }
    best
}

fn priority_play(game: &mut Game, seat: Seat, policy: AiPolicy) -> Option<PriorityPlay> {
    if game.outcome != Outcome::InProgress || game.phase == Phase::Restarted {
        return None;
    }
    if game.decision_controller(seat) != seat {
        return controlled_priority_play(game, seat);
    }
    if let Some(source) = game.consultation_response(seat) {
        return Some(PriorityPlay::Cast(source, Target::None));
    }
    let equip_play = |game: &Game| {
        game.equip_plays(seat)
            .next()
            .map(|(source, target)| PriorityPlay::Equip { source, target })
    };
    if game.phase == Phase::Upkeep && game.stack_size() == 0 {
        if let Some((source, target)) = game.upkeep_restriction(seat) {
            return Some(PriorityPlay::Cast(source, target));
        }
        return game
            .next_forecast(seat)
            .map(|(index, tapped)| PriorityPlay::Forecast { index, tapped })
            .or_else(|| {
                game.preferred_imprinted_copy(seat)
                    .map(PriorityPlay::BoardAbility)
            })
            .or_else(|| {
                game.preferred_upkeep_untap(seat)
                    .map(PriorityPlay::BoardAbility)
            })
            .or_else(|| equip_play(game));
    }
    if let Some(play) = game.ascendancy_loop_play(seat) {
        return Some(play);
    }
    if let Some(play) = game.opposing_creature_lock_play(seat) {
        return Some(play);
    }
    if let Some(play) = game.preferred_turn_control(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if let Some(play) = game.preferred_artifact_ability_copy(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if policy.spell_mode() == crate::deck_ai::AiMode::FullSimulation {
        return simulation_plan(game, seat)
            .decisions
            .first()
            .map(|p| p.action.clone());
    }
    if let Some(play) = game.preferred_imprinted_copy(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if policy.spell_search.is_some()
        && game.stack_size() == 0
        && let Some((src, t)) =
            game.donated_finish(seat, (0..game.player(seat).hand.len()).map(CastFrom::Hand))
    {
        return Some(PriorityPlay::Cast(src, t));
    }
    if let Some(play) = forecast::answer_lethal_attack(game, seat) {
        return Some(play);
    }
    if seat == game.active && game.can_play_land() {
        if let Some(source) = game.sacrifice_tutor_play(seat) {
            return Some(PriorityPlay::SacrificeTutor(source));
        }
        if let Some((index, target)) = game.preferred_channel(seat) {
            return Some(PriorityPlay::Channel { index, target });
        }
        for (i, card) in game.player(seat).hand.iter().enumerate() {
            let source = CastFrom::Hand(i);
            if card.discard_land_to_enter
                && !game.ai_failed_to_cast(source)
                && game.payment_from(source, Target::None).is_ok()
            {
                return Some(PriorityPlay::Cast(source, Target::None));
            }
        }
        if let Some(play) = main_land_choice(game, policy) {
            return Some(play);
        }
    }
    if policy.spell_mode() == crate::deck_ai::AiMode::FlatMonteCarlo
        && let Some(play) = game
            .heliod_ballista_play(seat)
            .or_else(|| game.freed_tender_play(seat))
            .or_else(|| game.high_tide_play(seat))
    {
        return Some(play);
    }
    if let Some(play) = game
        .counter_untap_mana_play(seat)
        .or_else(|| game.monolith_mana_play(seat))
        .or_else(|| game.architect_pili_play(seat))
        .or_else(|| game.metalworker_staff_play(seat))
        .or_else(|| game.sliver_echoes_play(seat))
    {
        return Some(play);
    }
    if let Some(host) = game.preferred_hand_entry(seat, &[]) {
        return Some(PriorityPlay::HandEntry(host));
    }
    if game.active != seat
        && game.stack_size() == 0
        && let Some(play) = game.preferred_tap_or_untap(seat)
    {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if let Some(play) = game.graveyard_exile_response(seat) {
        return Some(play);
    }
    if let Some((source, victim)) = game.preferred_sacrifice_scry(seat) {
        return Some(PriorityPlay::SacrificeForScry { source, victim });
    }
    if let Some((source, creature, target)) = game.preferred_sacrifice_damage(seat) {
        return Some(PriorityPlay::SacrificeForDamage {
            source,
            creature,
            target,
        });
    }
    if let Some((source, target)) = game.preferred_counter_damage(seat) {
        return Some(PriorityPlay::CounterDamage { source, target });
    }
    if let Some(play) = game.preferred_counter_transfer(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if let Some(play) = game.preferred_retaliation(seat) {
        return Some(play);
    }
    if let Some(play) = game.preferred_boast_damage(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    let timed_play = |g: &Game| {
        g.tap_creature_plays(seat)
            .next()
            .map(PriorityPlay::TapCreatures)
            .or_else(|| g.animation_plays(seat).next().map(PriorityPlay::Animate))
    };
    if !(seat == game.active && matches!(game.phase, Phase::Main1 | Phase::Main2))
        && let Some(play) = timed_play(game)
    {
        return Some(play);
    }
    if game.stack_size() != 0 {
        if let Some(play) = choose_alternative_cast(
            game,
            seat,
            policy.spell_search,
            policy.rollout_strength(game),
        ) {
            return Some(play);
        }
        return game
            .preferred_redirection(seat)
            .map(PriorityPlay::RedirectDamage)
            .or_else(|| game.atog_damage_response(seat))
            .or_else(|| equip_play(game));
    }
    if game.phase == Phase::End
        && let Some(play) =
            preferred_secondary_spell(game, seat).or_else(|| preferred_split_spell(game, seat))
    {
        return Some(play);
    }
    if game.end_step_before_untap(seat)
        && let Some(play) = choose_alternative_cast(
            game,
            seat,
            policy.spell_search,
            policy.rollout_strength(game),
        )
    {
        return Some(play);
    }
    if !(seat == game.active && matches!(game.phase, Phase::Main1 | Phase::Main2))
        && let Some(source) = game.priority_creature_tutor(seat)
    {
        return Some(PriorityPlay::Cast(source, Target::None));
    }
    if game.phase == Phase::End
        && seat != game.active
        && let Some(play) = game.preferred_recovery(seat)
    {
        return Some(PriorityPlay::RecoverGraveyardCard(play));
    }
    if let Some(play) = game.end_step_power_up(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if let Some(play) = game.end_step_storage_counter(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if let Some(play) = game.end_step_self_untap(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if let Some(play) = game.end_step_board_ability(seat) {
        return Some(PriorityPlay::BoardAbility(play));
    }
    if game.end_step_before_untap(seat)
        && let Some((id, _, _)) = game
            .graveyard_ability_plays(seat, false)
            .find(|&(_, _, kind)| kind == graveyard_ability::Kind::ReturnAfterOpponentDamage)
    {
        return Some(PriorityPlay::GraveyardAbility(id));
    }
    if let Some((source, target)) = game.end_step_mill(seat) {
        return Some(PriorityPlay::TargetPlayer { source, target });
    }
    if let Some((source, target, x)) = game.variable_mill_plays(seat).next() {
        return Some(PriorityPlay::TargetPlayerWithX { source, target, x });
    }
    if let Some(source) = game.preferred_graveyard_text_discard(seat) {
        return Some(PriorityPlay::DiscardForGraveyardText(source));
    }
    if game.end_step_before_untap(seat)
        && let Some((source, target)) = spell_search::end_step_bounce(game, seat, policy)
    {
        return Some(PriorityPlay::Cast(source, target));
    }
    if game.pending_combat_damage() {
        return game
            .choose_declared_combat_trick(seat)
            .or_else(|| equip_play(game));
    }
    if matches!(game.phase, Phase::Main1 | Phase::Main2)
        && seat == game.active
        && let Some((source, creature)) = game.sacrifice_land_search_play(seat)
    {
        return Some(PriorityPlay::SacrificeForLand { source, creature });
    }
    if let Some(source) = game.sacrifice_tutor_play(seat) {
        return Some(PriorityPlay::SacrificeTutor(source));
    }
    if let Some((index, target)) = game.preferred_channel(seat) {
        return Some(PriorityPlay::Channel { index, target });
    }
    if game.stack_size() == 0
        && (seat == game.active && matches!(game.phase, Phase::Main1 | Phase::Main2)
            || seat != game.active && game.phase == Phase::End)
        && let Some((source, action)) = game.preferred_land_removal(seat, policy.land_removal)
    {
        return Some(PriorityPlay::PermanentAbility { source, action });
    }
    if let Some((outlet, discard)) = game.choose_madness_play(seat) {
        return Some(match outlet {
            crate::game::madness::Outlet::Hand(i) => {
                PriorityPlay::Cast(CastFrom::Hand(i), Target::None)
            }
            crate::game::madness::Outlet::Permanent(source) => {
                PriorityPlay::DiscardPump { source, discard }
            }
        });
    }
    if seat == game.active && matches!(game.phase, Phase::Main1 | Phase::Main2) {
        if let Some(source) = game.preferred_spell_return(seat) {
            return Some(PriorityPlay::ReturnNextSpell(source));
        }
        if let Some(play) = choose_alternative_cast(
            game,
            seat,
            policy.spell_search,
            policy.rollout_strength(game),
        ) {
            return Some(play);
        }
        let cast = spell_search::choose_with_policy(game, policy);
        let controller = &game.player(seat).monte_carlo;
        if !game.is_search_simulation()
            && controller.enabled(policy.spell_search.is_some())
            && !controller.is_tripped(game.turn)
            && game.player(seat).has_rollout_activations()
            && let Some(cfg) = controller.config(
                game.turn,
                policy.spell_search.unwrap_or_default(),
                policy.rollout_strength(game),
            )
        {
            let walkers = game.loyalty_plays(seat);
            let board = game.board_plays(seat);
            let damage = game.preferred_tap_damage(seat);
            if !walkers.is_empty() || !board.is_empty() || damage.is_some() {
                let mut actions = Vec::new();
                actions.extend(game.next_room_action(seat).map(PriorityPlay::Room));
                actions.extend(game.preferred_loyalty(seat).map(PriorityPlay::Loyalty));
                actions.extend(
                    game.preferred_board_play(seat, &board)
                        .map(PriorityPlay::BoardAbility),
                );
                actions.extend(
                    walkers
                        .into_iter()
                        .map(|(_, play)| PriorityPlay::Loyalty(play)),
                );
                actions.extend(board.into_iter().map(PriorityPlay::BoardAbility));
                if let Some((source, target)) = damage {
                    actions.push(PriorityPlay::TapDamage { source, target });
                    actions.extend(
                        game.tap_damage_plays(seat)
                            .map(|(source, target)| PriorityPlay::TapDamage { source, target }),
                    );
                }
                return spell_search::compare_priority_plays(game, cfg, cast, actions);
            }
        }
        return cast
            .or_else(|| {
                game.player_ability_plays(seat)
                    .next()
                    .map(|(source, target)| PriorityPlay::TargetPlayer { source, target })
            })
            .or_else(|| {
                game.preferred_tap_damage(seat)
                    .map(|(source, target)| PriorityPlay::TapDamage { source, target })
            })
            .or_else(|| {
                game.preferred_discard_copy(seat)
                    .map(|(s, i)| PriorityPlay::DiscardToCopy(s, i))
            })
            .or_else(|| timed_play(game))
            .or_else(|| {
                game.preferred_artifact_control(seat)
                    .map(PriorityPlay::ArtifactControl)
            })
            .or_else(|| game.preferred_mutate(seat))
            .or_else(|| game.preferred_evoke(seat))
            .or_else(|| game.preferred_warp(seat))
            .or_else(|| preferred_secondary_spell(game, seat))
            .or_else(|| preferred_split_spell(game, seat))
            .or_else(|| game.preferred_blitz(seat))
            .or_else(|| game.preferred_dash(seat).map(PriorityPlay::Dash))
            .or_else(|| game.first_castable_morph(seat).map(PriorityPlay::CastMorph))
            .or_else(|| {
                game.preferred_turn_up(seat)
                    .map(|(source, payment)| PriorityPlay::TurnFaceUp { source, payment })
            })
            .or_else(|| game.next_room_action(seat).map(PriorityPlay::Room))
            .or_else(|| game.preferred_loyalty(seat).map(PriorityPlay::Loyalty))
            .or_else(|| {
                game.preferred_recovery(seat)
                    .map(PriorityPlay::RecoverGraveyardCard)
            })
            .or_else(|| {
                game.preferred_graveyard_exile(seat)
                    .map(PriorityPlay::ExileGraveyardCard)
            })
            .or_else(|| {
                game.preferred_library_mana(seat)
                    .map(PriorityPlay::LibraryMana)
            })
            .or_else(|| {
                game.preferred_sacrifice_counters(seat)
                    .map(|(source, victim)| PriorityPlay::SacrificeCounters { source, victim })
            })
            .or_else(|| {
                game.preferred_board_ability(seat)
                    .map(PriorityPlay::BoardAbility)
            })
            .or_else(|| {
                (game.phase == Phase::Main2)
                    .then(|| game.outlast_plays(seat).next())
                    .flatten()
                    .map(PriorityPlay::Outlast)
            })
            .or_else(|| {
                game.monstrosity_plays(seat)
                    .next()
                    .map(|(source, x)| PriorityPlay::Monstrosity { source, x })
            })
            .or_else(|| {
                game.player(seat)
                    .hand
                    .iter()
                    .enumerate()
                    .find_map(|(i, c)| deferral_action(game, seat, i, c))
            })
            .or_else(|| {
                game.player(seat)
                    .hand
                    .iter()
                    .enumerate()
                    .find_map(|(index, c)| {
                        c.hand_searches
                            .iter()
                            .position(|a| {
                                game.tutor_has_use(
                                    seat,
                                    index,
                                    crate::game::hand_search::TutorAbility::Hand(*a),
                                )
                            })
                            .map(|ability| PriorityPlay::HandSearch { index, ability })
                    })
            })
            .or_else(|| {
                game.damage_x_plays(seat)
                    .next()
                    .map(|(source, x, target)| PriorityPlay::DamageX { source, x, target })
            })
            .or_else(|| equip_play(game))
            .or_else(|| {
                game.graveyard_ability_plays(seat, true)
                    .find_map(|(id, card, kind)| {
                        (kind != graveyard_ability::Kind::Unearth
                            || card.entry_triggers().next().is_some()
                            || game.phase == Phase::Main1 && card.has_type("Creature"))
                        .then_some(PriorityPlay::GraveyardAbility(id))
                    })
            })
            .or_else(|| {
                game.scavenge_plays(seat)
                    .next()
                    .map(|(source, target)| PriorityPlay::Scavenge { source, target })
            });
    }
    equip_play(game)
}

/// Pass priority back after each end-step action and resolve responses before choosing again.
pub(crate) fn play_end_step_priority(
    game: &mut Game,
    seat: Seat,
    policy: AiPolicy,
) -> Result<(), &'static str> {
    while let Some(play) = choose_priority_play(game, seat, policy) {
        match play {
            PriorityPlay::Room(action) => game.play_room_action(seat, action)?,
            PriorityPlay::Land(_)
            | PriorityPlay::LandFace { .. }
            | PriorityPlay::GraveyardLand { .. }
            | PriorityPlay::ExileLand(_) => {
                return Err("cannot play a land on the opponent's end step");
            }
            PriorityPlay::DiscardPump { source, discard } => {
                game.activate_discard_pump(seat, source, discard, Color::Green)?
            }
            PriorityPlay::Cast(from, target) => {
                game.cast_with_priority(seat, from, target, game.ai_x_for(seat, from, target))?
            }
            PriorityPlay::TargetClauses(from, choices) | PriorityPlay::Modal(from, choices) => {
                game.cast_ai_announced(seat, from, &choices)?
            }
            PriorityPlay::Monstrosity { source, x } => {
                game.activate_monstrosity(seat, source, x)?
            }
            PriorityPlay::HandSearch { index, ability } => {
                game.activate_hand_search(seat, index, ability)?
            }
            action @ (PriorityPlay::Channel { .. }
            | PriorityPlay::AssemblyCast(_)
            | PriorityPlay::Ninjutsu { .. }
            | PriorityPlay::Bloodrush { .. }
            | PriorityPlay::Reinforce { .. }
            | PriorityPlay::Equip { .. }
            | PriorityPlay::TargetPlayer { .. }
            | PriorityPlay::TargetPlayerWithX { .. }
            | PriorityPlay::RecoverGraveyardCard(_)
            | PriorityPlay::HandEntry(_)
            | PriorityPlay::GraveyardAbility(_)
            | PriorityPlay::PumpSelf(_)
            | PriorityPlay::DiscardForGraveyardText(_)
            | PriorityPlay::GraveyardPump { .. }
            | PriorityPlay::DiscardCounter { .. }
            | PriorityPlay::CounterDamage { .. }
            | PriorityPlay::TapDamage { .. }
            | PriorityPlay::CreateTokens(_)
            | PriorityPlay::DiscardToCopy(_, _)
            | PriorityPlay::TapCreatures(_)
            | PriorityPlay::ArtifactControl(_)
            | PriorityPlay::Animate(_)
            | PriorityPlay::Blitz { .. }
            | PriorityPlay::Mutate { .. }
            | PriorityPlay::Evoke { .. }
            | PriorityPlay::CastWithAdditional { .. }
            | PriorityPlay::CastAlternative { .. }
            | PriorityPlay::Adventure { .. }
            | PriorityPlay::Omen { .. }
            | PriorityPlay::ModalBack { .. }
            | PriorityPlay::SplitSpell { .. }
            | PriorityPlay::Warp { .. }
            | PriorityPlay::Dash(_)
            | PriorityPlay::CastMorph(_)
            | PriorityPlay::TurnFaceUp { .. }
            | PriorityPlay::Forecast { .. }
            | PriorityPlay::Retaliation(_, _)
            | PriorityPlay::BoardAbility(_)
            | PriorityPlay::Outlast(_)
            | PriorityPlay::Loyalty(_)
            | PriorityPlay::RedirectDamage(_)
            | PriorityPlay::ReturnNextSpell(_)
            | PriorityPlay::SacrificeCounters { .. }
            | PriorityPlay::SacrificeForScry { .. }
            | PriorityPlay::SacrificeForDamage { .. }
            | PriorityPlay::SearchForLand { .. }
            | PriorityPlay::PermanentAbility { .. }
            | PriorityPlay::SacrificeTutor(_)
            | PriorityPlay::SacrificeForLand { .. }
            | PriorityPlay::DamageX { .. }) => apply_priority_play(game, seat, action)?,
            PriorityPlay::Scavenge { source, target } => game.activate_zone_counters(
                seat,
                crate::game::zone_counter::Source::Scavenge(source),
                target,
                0,
            )?,
            PriorityPlay::Defer(index) => game.defer_card(seat, index)?,
            PriorityPlay::Suspend(index) => game.suspend(seat, index)?,
            PriorityPlay::ExileGraveyardCard(play) => game.activate_graveyard_exile(seat, play)?,
            PriorityPlay::ManaLoop(play) => game.apply_mana_loop(seat, play)?,
            PriorityPlay::LibraryMana(source) => game.activate_library_mana(seat, source)?,
            PriorityPlay::FetchLand(source) => game.activate_basic_land_search(seat, source)?,
        }
        game.resolve_with_responses()?;
    }
    Ok(())
}

fn play_main_casts<'a>(
    game: &mut Game<'a>,
    limit: usize,
    policy: AiPolicy,
    mut record: impl FnMut(CastDecision<'a>),
) -> Result<(), &'static str> {
    if !matches!(game.phase, Phase::Main1 | Phase::Main2) {
        return Ok(());
    }
    for _ in 0..limit {
        if game.outcome != Outcome::InProgress {
            break;
        }
        if !policy.full_simulation
            && game.can_play_land()
            && game.player(game.active).command_zone.iter().any(|c| {
                matches!(
                    c.player_effect,
                    Some(player_effect::PlayerEffect::AdditionalLandPlays(_))
                )
            })
        {
            play_main_lands(game, policy)?;
            if game.outcome != Outcome::InProgress {
                break;
            }
        }
        game.begin_spell_choice(game.active);
        let action =
            if policy.full_simulation || game.decision_controller(game.active) != game.active {
                None
            } else {
                game.next_doomsday_play(game.active, 0..game.player(game.active).hand.len())
                    .or_else(|| game.fund_doomsday(game.active))
            };
        let (source, target) = match action {
            Some(crate::game::doomsday::PilePlay::Cycle(i)) => {
                game.cycle(game.active, i)?;
                game.resolve_with_responses()?;
                continue;
            }
            Some(crate::game::doomsday::PilePlay::Cast(i, t)) => (CastFrom::Hand(i), t),
            None => match priority_play(game, game.active, policy) {
                Some(PriorityPlay::Room(action)) => {
                    game.play_room_action(game.active, action)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(
                    play @ (PriorityPlay::Land(_)
                    | PriorityPlay::ExileLand(_)
                    | PriorityPlay::GraveyardLand { .. }
                    | PriorityPlay::LandFace { .. }),
                ) => {
                    let (origin, face) = play.land_play().unwrap();
                    game.play_land_face(origin, face)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(PriorityPlay::Cast(source, target)) => (source, target),
                Some(PriorityPlay::AssemblyCast(cast)) => {
                    let name = cast
                        .source
                        .card_in(game, game.active)
                        .ok_or("missing combo piece")?
                        .name;
                    game.cast_assembly_fallback(game.active, cast)?;
                    game.resolve_with_responses()?;
                    record(CastDecision {
                        name,
                        source: cast.source,
                        target: Target::None,
                    });
                    continue;
                }
                Some(PriorityPlay::Monstrosity { source, x }) => {
                    game.activate_monstrosity(game.active, source, x)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(PriorityPlay::HandSearch { index, ability }) => {
                    game.activate_hand_search(game.active, index, ability)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(
                    action @ (PriorityPlay::Channel { .. }
                    | PriorityPlay::Ninjutsu { .. }
                    | PriorityPlay::Bloodrush { .. }
                    | PriorityPlay::Reinforce { .. }
                    | PriorityPlay::Equip { .. }
                    | PriorityPlay::TargetPlayer { .. }
                    | PriorityPlay::TargetPlayerWithX { .. }
                    | PriorityPlay::RecoverGraveyardCard(_)
                    | PriorityPlay::HandEntry(_)
                    | PriorityPlay::GraveyardAbility(_)
                    | PriorityPlay::PumpSelf(_)
                    | PriorityPlay::DiscardForGraveyardText(_)
                    | PriorityPlay::GraveyardPump { .. }
                    | PriorityPlay::DiscardCounter { .. }
                    | PriorityPlay::CounterDamage { .. }
                    | PriorityPlay::TapDamage { .. }
                    | PriorityPlay::CreateTokens(_)
                    | PriorityPlay::DiscardToCopy(_, _)
                    | PriorityPlay::TapCreatures(_)
                    | PriorityPlay::ArtifactControl(_)
                    | PriorityPlay::Animate(_)
                    | PriorityPlay::Blitz { .. }
                    | PriorityPlay::Mutate { .. }
                    | PriorityPlay::Evoke { .. }
                    | PriorityPlay::CastWithAdditional { .. }
                    | PriorityPlay::CastAlternative { .. }
                    | PriorityPlay::Adventure { .. }
                    | PriorityPlay::Omen { .. }
                    | PriorityPlay::ModalBack { .. }
                    | PriorityPlay::SplitSpell { .. }
                    | PriorityPlay::Warp { .. }
                    | PriorityPlay::Dash(_)
                    | PriorityPlay::CastMorph(_)
                    | PriorityPlay::TurnFaceUp { .. }
                    | PriorityPlay::Forecast { .. }
                    | PriorityPlay::Retaliation(_, _)
                    | PriorityPlay::BoardAbility(_)
                    | PriorityPlay::Outlast(_)
                    | PriorityPlay::Loyalty(_)
                    | PriorityPlay::RedirectDamage(_)
                    | PriorityPlay::ReturnNextSpell(_)
                    | PriorityPlay::SacrificeCounters { .. }
                    | PriorityPlay::SacrificeForScry { .. }
                    | PriorityPlay::SacrificeForDamage { .. }
                    | PriorityPlay::SearchForLand { .. }
                    | PriorityPlay::PermanentAbility { .. }
                    | PriorityPlay::SacrificeTutor(_)
                    | PriorityPlay::SacrificeForLand { .. }
                    | PriorityPlay::DamageX { .. }),
                ) => {
                    apply_priority_play(game, game.active, action)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(PriorityPlay::Scavenge { source, target }) => {
                    game.activate_zone_counters(
                        game.active,
                        crate::game::zone_counter::Source::Scavenge(source),
                        target,
                        0,
                    )?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(PriorityPlay::Suspend(index)) => {
                    game.suspend(game.active, index)?;
                    continue;
                }
                Some(PriorityPlay::Defer(index)) => {
                    game.defer_card(game.active, index)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(PriorityPlay::ExileGraveyardCard(play)) => {
                    game.activate_graveyard_exile(game.active, play)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(PriorityPlay::ManaLoop(play)) => {
                    game.apply_mana_loop(game.active, play)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(PriorityPlay::FetchLand(source)) => {
                    game.activate_basic_land_search(game.active, source)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(PriorityPlay::LibraryMana(source)) => {
                    game.activate_library_mana(game.active, source)?;
                    game.resolve_with_responses()?;
                    continue;
                }
                Some(
                    PriorityPlay::TargetClauses(source, modes) | PriorityPlay::Modal(source, modes),
                ) => {
                    let name = source
                        .card_in(game, game.active)
                        .ok_or("missing modal spell")?
                        .name;
                    game.cast_ai_announced(game.active, source, &modes)?;
                    game.resolve_with_responses()?;
                    record(CastDecision {
                        name,
                        source,
                        target: Target::None,
                    });
                    continue;
                }
                Some(PriorityPlay::DiscardPump { source, discard }) => {
                    game.activate_discard_pump(
                        game.active,
                        source,
                        discard,
                        crate::mana::Color::Green,
                    )?;
                    game.resolve_with_responses()?;
                    continue;
                }
                None => break,
            },
        };
        let name = source
            .card_in(game, game.active)
            .ok_or("missing chosen card")?
            .name;
        game.try_ai_cast(source, |_| target)?;
        game.resolve_with_responses()?;
        record(CastDecision {
            name,
            source,
            target,
        });
    }
    Ok(())
}
/// Pick from legal spells without modifying real cards while evaluating hypothetical payments.
pub fn choose_main_spell(game: &Game) -> Option<usize> {
    match best_cast(game, false)?.0 {
        CastFrom::Hand(i) => Some(i),
        _ => None,
    }
}
pub fn choose_main_cast(game: &Game) -> Option<CastFrom> {
    best_cast(game, true).map(|(source, _)| source)
}
pub(crate) fn preferred_secondary_spell(game: &Game, seat: Seat) -> Option<PriorityPlay> {
    game.alternative_cast_sources(seat)
        .find_map(|source| secondary_spell_play(game, seat, source, false))
}
fn preferred_split_spell(game: &Game, seat: Seat) -> Option<PriorityPlay> {
    game.alternative_cast_sources(seat)
        .flat_map(|source| split_spell_plays(game, seat, source, false))
        .max_by_key(|(_, value)| *value)
        .map(|(play, _)| play)
}

fn split_spell_plays<'g>(
    game: &'g Game,
    seat: Seat,
    source: CastFrom,
    discovery: bool,
) -> impl Iterator<Item = (PriorityPlay, u8)> + 'g {
    let card = source.card_in(game, seat);
    crate::game::split_card::Half::ALL
        .into_iter()
        .filter_map(move |half| {
            let spell = card?.split_half(half)?;
            let draw = spell.spell.iter().find_map(|effect| match effect {
                Effect::Draw(n) => Some(usize::from(*n)),
                _ => None,
            });
            if !discovery
                && draw.is_some_and(|count| !game.wants_untargeted_draw(seat, spell, count))
            {
                return None;
            }
            let mut preview = game.clone();
            preview.select_split_half(seat, source, half).ok()?;
            let opposing = game.opponents(seat).flat_map(|controller| {
                game.player(controller).battlefield.iter().map(move |body| {
                    (
                        body,
                        Target::Creature {
                            controller,
                            id: body.id,
                        },
                    )
                })
            });
            let (target, value) = match spell.divided_damage() {
                Some(total) => {
                    let lethal = game.opponents(seat).find_map(|other| {
                        let target = Target::Player(other);
                        (game.player(other).life <= i32::from(total)
                            && game.valid_target(seat, spell, target))
                        .then_some(target)
                    });
                    if let Some(target) = lethal {
                        (target, 3)
                    } else if let Some((_, target)) = opposing
                        .filter(|(body, target)| {
                            !body.has_indestructible()
                                && body.power_toughness().is_some_and(|(_, toughness)| {
                                    u32::from(toughness) <= u32::from(total) + body.marked_damage()
                                })
                                && game.valid_target(seat, spell, *target)
                        })
                        .max_by_key(|(body, _)| crate::state_evaluator::sacrifice_value(body))
                    {
                        (target, 2)
                    } else {
                        (game.exile_target(seat, spell)?, 0)
                    }
                }
                None if matches!(spell.spell.first(), Some(Effect::TapPermanent { .. })) => {
                    let target = opposing
                        .filter(|(_, target)| game.valid_target(seat, spell, *target))
                        .max_by_key(|(body, _)| {
                            (!body.tapped, crate::state_evaluator::sacrifice_value(body))
                        })
                        .map(|(_, target)| target)
                        .or_else(|| game.exile_target(seat, spell))?;
                    (target, 1)
                }
                None => (game.exile_target(seat, spell)?, 1),
            };
            let x = preview.ai_x_for(seat, source, target);
            preview
                .can_pay_ai_spell(seat, source, target, x)
                .then_some((
                    PriorityPlay::SplitSpell {
                        source,
                        half,
                        target,
                        x,
                    },
                    value,
                ))
        })
}

fn secondary_spell_play(
    game: &Game,
    seat: Seat,
    source: CastFrom,
    discovery: bool,
) -> Option<PriorityPlay> {
    let card = source.card_in(game, seat)?;
    let modal = card.modal_back_spell();
    let spell = card.secondary_spell().or(modal)?;
    let adventure = card.adventure_spell().is_some();
    let action = |target, x| {
        if adventure {
            PriorityPlay::Adventure { source, target, x }
        } else if modal.is_some() {
            PriorityPlay::ModalBack { source, target, x }
        } else {
            PriorityPlay::Omen { source, target, x }
        }
    };
    let draw = match spell.spell.first() {
        Some(Effect::Draw(n)) => Some(usize::from(*n)),
        _ => None,
    };
    if !discovery && draw.is_some_and(|count| !game.wants_untargeted_draw(seat, spell, count)) {
        return None;
    }
    if seat != game.active && game.phase != Phase::End {
        return None;
    }
    let mut preview = game.clone();
    if modal.is_some() {
        preview.select_modal_back(seat, source).ok()?;
    } else {
        preview
            .select_secondary_for_cast(seat, source, adventure)
            .ok()?;
    }
    if game.phase == Phase::End {
        return (draw.is_some() && preview.can_pay_ai_spell(seat, source, Target::None, 0))
            .then_some(action(Target::None, 0));
    }
    let mut play = None;
    visit_casts(&preview, true, discovery, |(from, target), _| {
        if from == source {
            let target = if source
                .card_in(&preview, seat)
                .is_some_and(|spell| preview.valid_target(seat, spell, Target::None))
            {
                Target::None
            } else {
                target
            };
            play = Some(action(target, preview.ai_x(source, target)));
        }
        play.is_none()
    });
    play
}
fn best_cast(game: &Game, include_command: bool) -> Option<(CastFrom, Target)> {
    let mut plays = approved_casts(game, include_command);
    cast_order::sort_approved(game, &mut plays, |(source, _)| *source);
    plays.into_iter().next().map(|(action, _)| action)
}

fn approved_casts(game: &Game, include_command: bool) -> Vec<((CastFrom, Target), CastRank)> {
    let mut plays = Vec::new();
    visit_casts(game, include_command, false, |action, value| {
        plays.push((action, value));
        value != CastRank::Immediate
    });
    plays
}

fn best_heuristic_play(game: &Game) -> Option<PriorityPlay> {
    let seat = game.active;
    let mut candidates: Vec<_> = approved_casts(game, true)
        .into_iter()
        .map(|((source, target), rank)| ((source, PriorityPlay::Cast(source, target)), rank))
        .collect();
    for source in game.alternative_cast_sources(seat) {
        let Some(card) = source.card_in(game, seat) else {
            continue;
        };
        let Some(cost) = card.evoke_cost.as_ref() else {
            continue;
        };
        if !game.ai_failed_to_cast(source)
            && let Some(play) = game.heuristic_evoke(seat, source, card)
        {
            let rank = CastRank::with_cost(game, source, card, cost.mana, false);
            candidates.push(((source, play), rank));
        }
    }
    cast_order::sort_approved(game, &mut candidates, |(source, _)| *source);
    candidates.into_iter().next().map(|((_, action), _)| action)
}
fn ritual_has_payoff(game: &Game, source: CastFrom, color: u8) -> bool {
    let p = game.player(game.active);
    let payoff = |c: &&Card| {
        !c.is_land()
            && !c.has_type("Instant")
            && c.cost.remaining() > 0
            && (c.colors == 0 || c.colors & color != 0)
            && (c.permanent == Permanent::Plain || c.keywords.haste || game.phase == Phase::Main2)
            && !matches!(&c.spell[..], [Effect::AddMana { .. }])
            && (!p.predicts_payment(c) || c.keywords.storm)
    };
    if !p.hand.iter().any(|c| payoff(&c)) {
        return false;
    }
    let mut copy = game.clone();
    if copy.cast_from(source, Target::None).is_err() || copy.resolve_stack().is_err() {
        return false;
    }
    let after = copy.player(game.active);
    after
        .hand
        .iter()
        .filter(payoff)
        .any(|c| after.predicts_payment(c))
}
fn visit_casts(
    game: &Game,
    include_command: bool,
    discovery: bool,
    mut visit: impl FnMut((CastFrom, Target), CastRank) -> bool,
) -> Option<()> {
    if !matches!(game.phase, Phase::Main1 | Phase::Main2) {
        return None;
    }
    let p = game.player(game.active);
    let madness = game.choose_madness_play(game.active);
    if let Some((crate::game::madness::Outlet::Hand(i), _)) = madness
        && !visit((CastFrom::Hand(i), Target::None), CastRank::Immediate)
    {
        return Some(());
    }
    if let Some(source) = game.consultation_setup(game.active) {
        visit((source, Target::None), CastRank::Immediate);
        return Some(());
    }
    let fuel_first = game.dredge_plan(game.active).fuel_first(p);
    let madness_first = game.madness_fuel_first(game.active);
    let mass = p.is_mass_reanimation_deck();
    let danger = mass && next_combat_danger(game, game.active) > 0;
    let command_size = if include_command {
        p.command_zone.len()
    } else {
        0
    };
    let sacrifice = if include_command && p.graveyard.iter().any(|c| c.flashback_sacrifice) {
        crate::state_evaluator::choose_fodder(
            p.battlefield
                .iter()
                .filter(|b| b.card.commander.is_none() && b.power_toughness().is_some()),
        )
        .map(|b| b.id)
    } else {
        None
    };
    let three = if include_command && p.graveyard.iter().any(|c| c.flashback_three_creatures) {
        p.three_flashback_creatures()
    } else {
        None
    };
    if let Some(sacrifices) = three {
        let candidates = p
            .graveyard
            .iter()
            .enumerate()
            .filter(|(_, c)| c.flashback_three_creatures)
            .map(|(index, _)| CastFrom::FlashbackThree { index, sacrifices });
        if let Some(play) = game.dread_return_win(game.active, candidates) {
            visit(play, CastRank::Immediate);
            return Some(());
        }
    }
    if let Some(source) = game.sure_stiflenought(game.active, (0..p.hand.len()).map(CastFrom::Hand))
    {
        visit((source, Target::None), CastRank::Immediate);
        return Some(());
    }
    let flashback = p.graveyard.iter().enumerate().filter_map(|(index, card)| {
        if !include_command {
            None
        } else if card.flashback_mana.is_some() {
            Some(CastFrom::ManaFlashback(index))
        } else if card.flashback_three_creatures {
            three.map(|sacrifices| CastFrom::FlashbackThree { index, sacrifices })
        } else if card.flashback_sacrifice {
            sacrifice.map(|sacrifice| CastFrom::Flashback { index, sacrifice })
        } else {
            None
        }
    });
    for source in (0..p.hand.len())
        .map(CastFrom::Hand)
        .chain((0..command_size).map(CastFrom::Command))
        .chain(
            (include_command && CastFrom::LibraryTop.card(p).is_some())
                .then_some(CastFrom::LibraryTop),
        )
        .chain(flashback)
        .chain(
            game.graveyard_keyword_casts(game.active)
                .filter(|_| include_command),
        )
        .chain(game.deferred_sources(game.active))
        .chain(game.granted_exile_sources(game.active))
        .chain(
            game.foreign_graveyard_casts(game.active)
                .filter(|_| include_command),
        )
        .chain(
            p.graveyard
                .iter()
                .filter(|c| include_command && p.may_recast(c))
                .filter_map(|c| c.graveyard_id.map(CastFrom::Graveyard)),
        )
    {
        if game.ai_failed_to_cast(source)
            || (discovery || p.ai_mode == crate::deck_ai::AiMode::FlatMonteCarlo)
                && game.holds_high_tide_piece(game.active, source)
        {
            continue;
        }
        let card = source.card_in(game, game.active)?;
        if !game.accepts_ai_creature_type_spell(game.active, card) {
            continue;
        }
        if card.spell.iter().any(|effect| {
            matches!(effect, Effect::CountedPlayerDamage(rule) if !rule.wants_cast(game, game.active))
        }) {
            continue;
        }
        if !discovery
            && let Some(Effect::Draw(n)) = card.spell.first()
            && !game.wants_untargeted_draw(game.active, card, usize::from(*n))
        {
            continue;
        }
        if card.instant_combat_pump()
            || (card.spell.contains(&Effect::DestroyDamageDealers)
                && game.retaliation_sweep_value(game.active) <= 0)
        {
            continue;
        }
        if let CastFrom::Hand(i) = source
            && (madness.is_some_and(|(outlet, _)| outlet == crate::game::madness::Outlet::Hand(i))
                || (card
                    .spell
                    .iter()
                    .any(|e| matches!(e, Effect::DiscardChosen(_)))
                    && game.outlet_decision(game.active, crate::game::madness::Outlet::Hand(i))
                        == crate::game::madness::OutletDecision::AnotherTime)
                || !game.selection_in_main(card, discovery, i))
        {
            continue;
        }
        if let Some(crate::game::EntryAction::SacrificeUnlessPower(minimum)) = card
            .entry_triggers()
            .map(|t| t.action)
            .find(|a| matches!(a, EntryAction::SacrificeUnlessPower(_)))
            && p.battlefield
                .iter()
                .filter_map(|b| b.power_toughness())
                .map(|(power, _)| u32::from(power))
                .sum::<u32>()
                < u32::from(minimum)
        {
            continue;
        }
        let tinker = card
            .spell
            .contains(&Effect::SearchArtifactSacrificingArtifact);
        let tinker_loop = tinker && game.tinker_completes_loop(game.active, source);
        if tinker && !tinker_loop && p.has_vault_loop() {
            continue;
        }
        let outcome = card.spell.contains(&Effect::ReturnPermanentsAndDraw);
        if card
            .entry_triggers()
            .any(|t| t.action == EntryAction::PhaseUntilLeaves)
            && !game.one_play_acceptable(game.active, card.game_id, false, |g| {
                g.cast_from(source, Target::None)
            })
        {
            continue;
        }
        if card.spell.contains(&Effect::PhaseControlledNonlands)
            || card.spell.contains(&Effect::PhaseControlledPermanents)
        {
            // Keep the rescue instant for a threat on the stack.
            continue;
        }
        if outcome && game.paradox_targets(game.active, source).is_none() {
            continue;
        }
        let flash = game.card_has_flash(source.zone_owner(game.active), card);
        if !discovery
            && game.flat_mc_only_play(
                game.active,
                card,
                p.monte_carlo.enabled(false) || card.nonland_mana_permanent(),
            )
            || (flash && card.permanent != Permanent::Plain && !card.has_type("Creature")
                || (flash || !discovery) && !game.heuristic_creature_in_main(game.active, card))
                && !game.airbend_partner_available(game.active, card)
            || p.deck_plan.engines.tutor_storm.payoff(card.name)
                && card.storm_role().takes_life()
                && !game.storm_is_lethal(game.active, card)
            || p.holds_storm_mana(card)
            || p.wastes_storm_fodder(card)
            || card.ai_never_cast
            || card.spell.contains(&Effect::Exhume)
                && !p.graveyard.iter().any(|c| {
                    c.has_type("Creature") && !game.duplicates_working_legend(game.active, c)
                })
            || p.deck_plan.replenish.must_wait(p, card)
            || game.cheat_cast_problem(game.active, card).is_some()
            || card.spell.contains(&Effect::SearchLandSacrificingLand) && p.hold_land_tutor()
            || game.hold_land_exchange(game.active, card)
            || game
                .doomsday_cast_problem(game.active, card, false)
                .is_some()
            || game.dredge_cast_problem(game.active, card).is_some()
            || game
                .mill_outlet_problem(game.active, card, true, None)
                .is_some()
        {
            continue;
        }
        crate::ai_timeout::check().ok()?;
        let opponent = game.active.opponent();
        if let [Effect::AddMana { color, .. }] = &card.spell[..]
            && (!ritual_has_payoff(game, source, *color)
                || !game.one_play_acceptable(game.active, card.game_id, false, |g| {
                    g.cast_from(source, Target::None)
                }))
        {
            continue;
        }
        if matches!(card.spell.first(), Some(Effect::PreventCasting { .. })) {
            continue;
        }
        // Keep prevention instants for the damage they can stop.
        if card.spell.iter().any(|e| {
            matches!(
                e,
                Effect::Prevent(_) | Effect::PreventNextFromSource | Effect::PreventCombatDamage
            )
        }) {
            continue;
        }
        let target = if let Some(amount) = card.spell.iter().find_map(Effect::target_draw) {
            if let Some(action) = game.finishing_draw(game.active, [source]) {
                if !visit(action, CastRank::Immediate) {
                    break;
                }
                continue;
            }
            let draw = match amount {
                crate::game::draw::Amount::Fixed(n) => n,
                _ => 0,
            };
            if let Some(loss) = card.spell.iter().find_map(|e| match e {
                Effect::LoseTargetLife(n) => Some(i32::from(*n)),
                _ => None,
            }) {
                let enemy = game.player(opponent);
                let deck_out = usize::from(draw) >= enemy.library.len().max(1)
                    && game.can_draw(opponent)
                    && !game.loss_prevented(opponent)
                    && !enemy
                        .battlefield
                        .iter()
                        .any(|b| b.card.name == "Laboratory Maniac");
                let other = Target::Player(opponent);
                if (loss >= enemy.life || deck_out) && game.valid_target(game.active, card, other) {
                    other
                } else if loss >= p.life {
                    continue;
                } else {
                    Target::Player(game.active)
                }
            } else {
                Target::Player(game.active)
            }
        } else if card
            .spell
            .contains(&Effect::LibraryTutor(crate::game::LibraryTutor::Intuition))
        {
            Target::Player(opponent)
        } else if let Some(exile) = card.player_graveyard_exile() {
            let Some(target) = exile.preferred_target(game, game.active) else {
                continue;
            };
            if exile.count(game, target) == 0 {
                continue;
            }
            Target::Player(target)
        } else if card.spell.contains(&Effect::ShuffleGraveyardCreatures) {
            if !game
                .player(opponent)
                .graveyard
                .iter()
                .any(|c| c.has_type("Creature"))
            {
                continue;
            }
            Target::Player(opponent)
        } else if card.bounce_exact_x().is_some()
            || card.converge_removal()
            || card
                .spell_return_targets()
                .is_some_and(|rule| rule.permanents != "Creature")
            || card.spell.contains(&Effect::WarpPermanent)
            || card.spell.contains(&Effect::AirbendNonland)
        {
            let Some(target) = game.permanent_removal_target(game.active, card, Some(source))
            else {
                continue;
            };
            target
        } else if card.gift_recipient_rule().is_some() {
            let Some(target) = game.gift_target(game.active, card) else {
                continue;
            };
            target
        } else if let Some(rule) = card.control_spell() {
            let Some(target) = rule.ai_target(game, game.active, card) else {
                continue;
            };
            target
        } else if card.aura.is_some()
            || card.destruction_types().is_some()
            || card.named_group().is_some()
            || card.spell.iter().any(|e| {
                matches!(
                    e,
                    Effect::ReplayOpposingSpell
                        | Effect::CreatureDealsPowerToOthers { .. }
                        | Effect::CreatureBrawlsWithAllies
                )
            })
        {
            let Some(target) = game.exile_target(game.active, card) else {
                continue;
            };
            target
        } else if card
            .spell
            .iter()
            .any(|e| matches!(e, Effect::AwakenLand { .. }))
        {
            let Some(target) = p
                .battlefield
                .iter()
                .filter(|b| {
                    game.valid_target(
                        game.active,
                        card,
                        Target::Creature {
                            controller: game.active,
                            id: b.id,
                        },
                    )
                })
                .min_by_key(|b| {
                    (
                        b.tapped,
                        b.card.has_type("Creature"),
                        b.card.printed_mana_value(),
                    )
                })
            else {
                continue;
            };
            Target::Creature {
                controller: game.active,
                id: target.id,
            }
        } else if card.spell.contains(&Effect::CopyChosenCreatureUntilCleanup) {
            let Some(target) = game.temporary_copy_target(game.active, card) else {
                continue;
            };
            target
        } else if card.divided_damage().is_some() || card.spell.contains(&Effect::EvenlyDividedX) {
            game.exile_target(game.active, card)?
        } else if card
            .spell
            .contains(&Effect::ExileChosenCreatureAndGraveyard)
        {
            let enemy = game.player(opponent);
            if enemy.graveyard.is_empty()
                && !enemy
                    .battlefield
                    .iter()
                    .any(|b| b.power_toughness().is_some())
            {
                continue;
            }
            Target::Player(opponent)
        } else if let Some(opponent_only) = card.spell.iter().find_map(|e| match e {
            Effect::DiscardRandom { opponent_only, .. } => Some(*opponent_only),
            _ => None,
        }) {
            if !matches!(game.phase, Phase::Main2 | Phase::End) {
                continue;
            }
            if !opponent_only && game.self_discard_name(game.active, Some(card)).is_some() {
                Target::Player(game.active)
            } else if !game.player(opponent).hand.is_empty() {
                Target::Player(opponent)
            } else {
                continue;
            }
        } else if card.reveal_discard().is_some() {
            let Some(target) = game.reveal_discard_target(game.active, card) else {
                continue;
            };
            target
        } else if card
            .spell
            .iter()
            .any(|e| matches!(e, Effect::TargetDiscards(_)))
        {
            let Some(target) = game
                .opponents(game.active)
                .filter(|&seat| !game.player(seat).hand.is_empty())
                .map(Target::Player)
                .find(|&target| game.valid_target(game.active, card, target))
            else {
                continue;
            };
            target
        } else if card.spell.contains(&Effect::TemporaryCopiesPaidX) {
            let Some(target) = p
                .battlefield
                .iter()
                .filter_map(|b| {
                    let target = Target::Creature {
                        controller: game.active,
                        id: b.id,
                    };
                    game.valid_target(game.active, card, target)
                        .then_some((b, target))
                })
                .max_by_key(|(b, _)| {
                    (
                        p.deck_plan.engines.creature_copy.enabler(b.card.name),
                        crate::state_evaluator::creature(b)
                            .unwrap_or_else(|| crate::state_evaluator::deploy_value(&b.card)),
                    )
                })
            else {
                continue;
            };
            target.1
        } else if card.spell.contains(&Effect::TargetSacrificesCreature) {
            if !game
                .player(opponent)
                .battlefield
                .iter()
                .any(|b| b.power_toughness().is_some())
            {
                continue;
            }
            Target::Player(opponent)
        } else if card.spell.contains(&Effect::DiscardNamed) {
            let Some(target) = game.named_discard_target(game.active, source) else {
                continue;
            };
            target
        } else if let Some(rule) = card.return_to_hand_rule() {
            let Some(target) = rule.choose(game, game.active) else {
                continue;
            };
            target
        } else if let Some(creatures_only) = card.graveyard_exile() {
            let target = [opponent, game.active].into_iter().find_map(|owner| {
                let first = game
                    .player(owner)
                    .graveyard
                    .iter()
                    .filter(|c| !creatures_only || c.has_type("Creature"))
                    .max_by_key(|c| c.printed_mana_value())?
                    .graveyard_id?;
                Some(Target::Graveyard {
                    owner,
                    first,
                    second: None,
                })
            });
            let Some(target) = target else { continue };
            target
        } else if let Some(rule) = card.reanimation() {
            let Some(target) = rule.choose(game, game.active) else {
                continue;
            };
            target
        } else if card.spell.iter().any(|e| {
            matches!(
                e,
                Effect::PlaceCounters(crate::game::StatCounter::Plus, _)
                    | Effect::PlaceRuleCounters(crate::game::rule_counters::Kind::Shield, _)
            )
        }) {
            let Some(target) = p
                .battlefield
                .iter()
                .filter(|b| b.targetable_from(game.active, game.active, card.colors))
                .max_by_key(|b| crate::state_evaluator::creature(b))
            else {
                continue;
            };
            Target::Creature {
                controller: game.active,
                id: target.id,
            }
        } else if card.spell.iter().any(|e| {
            matches!(e, Effect::GrantFlying | Effect::GrantDoubleStrike)
                || matches!(e, Effect::PumpCreature(p,t) if *p >= 0 && *t >= 0)
        }) {
            if game.phase != Phase::Main1 {
                continue;
            }
            let Some((_, id)) = p
                .battlefield
                .iter()
                .filter(|b| {
                    b.targetable_from(game.active, game.active, card.colors)
                        && !b.tapped
                        && !b.attack_forbidden()
                        && (!b.summoning_sick || b.has_haste())
                })
                .filter_map(|b| {
                    b.power_toughness()
                        .map(|stats| ((b.keywords().trample, b.keywords().flying, stats), b.id))
                })
                .max()
            else {
                continue;
            };
            Target::Creature {
                controller: game.active,
                id,
            }
        } else if card.spell.iter().any(|e| {
            matches!(
                e,
                Effect::MoveCreature(_)
                    | Effect::ExileDamageDealer
                    | Effect::ReturnSpellOrPermanent(_)
                    | Effect::PreventBlocking
                    | Effect::DestroyCreature
                    | Effect::DestroyCreatureUpTo(_)
                    | Effect::DamageCreature(_)
                    | Effect::DamageCreatureWithFlying { .. }
                    | Effect::PlaceCounters(crate::game::StatCounter::Minus, _)
                    | Effect::PlaceRuleCounters(
                        crate::game::rule_counters::Kind::Stun
                            | crate::game::rule_counters::Kind::Finality,
                        _
                    )
                    | Effect::DestroyWithRevolt { .. }
                    | Effect::DestroyNonblack
                    | Effect::DestroyNonblackNoRegeneration { .. }
            ) || matches!(e,Effect::PumpCreature(p,t) if *p < 0 || *t < 0)
        }) {
            let nonblack = card.restricts_to_nonblack();
            let destroy = nonblack
                || card.spell.iter().any(|e| {
                    matches!(
                        e,
                        Effect::DestroyCreature
                            | Effect::DestroyCreatureUpTo(_)
                            | Effect::DestroyWithRevolt { .. }
                    )
                });
            let burn = card.spell.iter().find_map(|e| {
                if let Effect::DamageCreature(n)
                | Effect::DamageCreatureWithFlying { amount: n, .. } = e
                {
                    Some(*n)
                } else {
                    None
                }
            });
            let victim = game
                .player(opponent)
                .battlefield
                .iter()
                .filter(|b| {
                    b.targetable_from(game.active, opponent, card.colors)
                        && (!card.spell.contains(&Effect::ExileDamageDealer)
                            || game.valid_target(
                                game.active,
                                card,
                                Target::Creature {
                                    controller: opponent,
                                    id: b.id,
                                },
                            ))
                        && burn.is_none_or(|amount| {
                            !b.has_indestructible()
                                && b.power_toughness().is_some_and(|(_, t)| {
                                    u32::from(t) <= b.marked_damage() + u32::from(amount)
                                })
                        })
                        && card.prefers_ai_target(b, game.revolt(game.active))
                        && !(destroy && b.has_indestructible())
                        && card.permits_creature_target(b)
                })
                .filter_map(|b| {
                    b.power_toughness().map(|stats| {
                        (
                            (
                                if b.card.combo_weight != 0 {
                                    crate::combo_catalog::Catalog::bundled().target_rank(
                                        game,
                                        game.active,
                                        opponent,
                                        &b.card,
                                    )
                                } else {
                                    0
                                },
                                stats,
                            ),
                            b.id,
                        )
                    })
                })
                .max();
            let Some((_, id)) = victim else { continue };
            Target::Creature {
                controller: opponent,
                id,
            }
        } else if card.spell.contains(&Effect::DrawForDiscards(
            crate::game::DrawForDiscards::TargetOpponent,
        )) {
            let Some(target) = game.opponent_discard_draw_target(game.active, card) else {
                continue;
            };
            target
        } else if game.valid_target(game.active, card, Target::None) {
            Target::None
        } else {
            Target::Player(opponent)
        };
        let Ok(payment) = game.payment_from(source, target) else {
            continue;
        };
        if card.spell.iter().any(
            |effect| matches!(effect, Effect::PlaceFromHand(rule) if rule.requires_keep_payment()),
        ) && (!p
            .hand
            .iter()
            .any(|candidate| candidate.has_type("Creature"))
            || !game.one_play_acceptable(game.active, card.game_id, false, |copy| {
                copy.cast_from(source, target)
            }))
        {
            continue;
        }
        if card
            .spell
            .iter()
            .any(|e| matches!(e, Effect::EachDraws(_) | Effect::EachDrawsX))
            && !game.one_play_acceptable(game.active, card.game_id, false, |copy| {
                copy.cast_from(source, target)
            })
        {
            continue;
        }
        if matches!(target, Target::Creature {controller, ..} if controller == opponent)
            && game
                .player(opponent)
                .battlefield
                .iter()
                .any(|b| b.card.death_forces_sacrifice.is_some())
            && !game.one_play_acceptable(game.active, card.game_id, false, |copy| {
                copy.cast_from(source, target)
            })
        {
            continue;
        }
        if game.phase == Phase::Main1
            && payment.iter().any(|p| p.convoked)
            && convokes_combat_creature(game, &payment)
        {
            continue;
        }
        let ruling = if mass {
            game.mass_cast_ruling(game.active, card, true, danger)
        } else {
            crate::game::mass_reanimation::Ruling::NoOpinion
        };
        if ruling == crate::game::mass_reanimation::Ruling::Skip {
            continue;
        }
        let x = game.ai_x(source, target);
        if card.reanimation().is_some_and(|rule| {
            rule.requires_distinct_mana_values() && !rule.has_distinct_target(game, game.active, x)
        }) {
            continue;
        }
        if let Some(Effect::SearchCreatureByManaValue(rule)) = card.spell.first()
            && !rule.can_find(p, x)
        {
            continue;
        }
        if x == 0
            && (card.spell.contains(&Effect::ReturnXNonlands)
                || card.spell.contains(&Effect::TemporaryCopiesPaidX))
        {
            continue;
        }
        if x == 0
            && card.cost.x_symbols > 0
            && matches!(source, CastFrom::Hand(_))
            && card.sunburst.is_none_or(|_| card.cost.remaining() == 0)
            && matches!(card.permanent, Permanent::Creature { toughness: 0, .. })
        {
            continue;
        }
        if x == 0
            && matches!(
                card.spell.first(),
                Some(Effect::VariableDraw {
                    amount: crate::game::draw::Amount::PaidX,
                    ..
                })
            )
        {
            continue;
        }
        // Check a potentially game-ending effect on a private copy before prioritizing mana spent.
        let mut damage = 0i64;
        let mut draws = 0usize;
        let mut added_discards = 0;
        for effect in card.spell.iter() {
            match effect {
                Effect::DamagePlayer(n)
                | Effect::DamagePlayerOrWalker(n)
                | Effect::DamageTarget(n)
                | Effect::DividedDamage { total: n, .. }
                | Effect::LoseTargetLife(n) => damage += i64::from(*n),
                Effect::DamageGroup {
                    amount,
                    players: true,
                    ..
                } => damage += i64::from(*amount),
                Effect::CountedPlayerDamage(rule) => {
                    damage += i64::from(rule.amount_for(game, opponent))
                }
                Effect::DamageX | Effect::EvenlyDividedX | Effect::DamageAllX(_) => {
                    damage += i64::from(x)
                }
                Effect::Draw(n) | Effect::DrawPlayer(n)
                    if target == Target::Player(game.active)
                        || matches!(effect, Effect::Draw(_)) =>
                {
                    draws += usize::from(*n)
                }
                Effect::VariableDraw { amount, targeted }
                    if !targeted || target == Target::Player(game.active) =>
                {
                    draws += amount.count(x, p.library.len());
                }
                Effect::DiscardOwnHand => {
                    added_discards = p
                        .hand
                        .len()
                        .saturating_sub(usize::from(matches!(source, CastFrom::Hand(_))));
                }
                Effect::DrawForDiscards(amount) => {
                    use crate::game::DrawForDiscards;
                    let current = amount.count(game, game.active, target);
                    draws += match amount {
                        DrawForDiscards::Controller => current + added_discards,
                        DrawForDiscards::OneIfControllerDiscarded => {
                            usize::from(current > 0 || added_discards > 0)
                        }
                        DrawForDiscards::TargetOpponent => current,
                    };
                }
                _ => {}
            }
        }
        if card.keywords.storm {
            damage = damage.saturating_mul(game.storm_count().saturating_add(1) as i64);
        }
        if damage > 0 && damage >= i64::from(game.player(opponent).life)
            || draws > game.player(game.active).library.len()
        {
            let mut copy = game.clone();
            copy.cast_from_x(source, target, x).ok()?;
            copy.resolve_with_responses().ok()?;
            if let Some(score) = crate::state_evaluator::terminal(&copy, game.active) {
                if crate::state_evaluator::is_winning(score)
                    && !visit((source, target), CastRank::Immediate)
                {
                    break;
                }
                continue;
            }
        }
        let fuel = ruling == crate::game::mass_reanimation::Ruling::Play
            || madness_first
                && matches!(source,CastFrom::Hand(i) if !game.madness_options(game.active,crate::game::madness::Outlet::Hand(i)).is_empty()
                && game.madness_window(game.active,crate::game::madness::Outlet::Hand(i)))
            || fuel_first && crate::game::dredge::fuel_spell(card)
            || p.reanimator_needs_fuel() && p.reanimator_fuel_play(card);
        // Combo plans and immediate wins take precedence over the ordinary spell order.
        let rank = if outcome || tinker_loop {
            CastRank::Combo
        } else {
            CastRank::spell(game, source, card, fuel)
        };
        if !visit((source, target), rank) {
            break;
        }
    }
    Some(())
}
#[derive(Copy, Clone)]
struct Fighter {
    controlled_land_qualities: u16,
    colors: u8,
    index: usize,
    artifact: bool,
    signed_power: i64,
    power: u16,
    toughness: u16,
    touch: bool,
    destroys_opponent: bool,
    wall: bool,
    no_walls: bool,
    no_smaller_power_blockers: bool,
    excludes_blockers_through_power: Option<i32>,
    must_attack: bool,
    keywords: Keywords,
    protection_source: crate::game::protection::Source,
}
impl Fighter {
    fn can_block(self, other: Self) -> bool {
        other.keywords.landwalk & self.controlled_land_qualities == 0
            && !other.keywords.protects_against(self.protection_source)
            && !(other.no_walls && self.wall)
            && (!other.no_smaller_power_blockers || self.signed_power >= other.signed_power)
            && other
                .excludes_blockers_through_power
                .is_none_or(|limit| self.signed_power > i64::from(limit))
            && other.keywords.permits_blocker(
                self.keywords,
                other.colors,
                self.colors,
                self.artifact,
                self.signed_power > other.signed_power,
            )
    }
    fn kills(self, other: Self) -> bool {
        let damage_gets_through =
            self.power > 0 && !other.keywords.protects_against(self.protection_source);
        if other.keywords.indestructible {
            return damage_gets_through
                && (self.keywords.infect || self.keywords.wither)
                && self.power >= other.toughness;
        }
        self.destroys_opponent
            || damage_gets_through && (self.touch || self.power >= other.toughness)
    }
}
fn convokes_combat_creature(game: &Game, payment: &[crate::mana::Payment]) -> bool {
    let spends = |i: usize| payment.iter().any(|p| p.convoked && p.index == i);
    if choose_attackers(game, game.active).into_iter().any(spends) {
        return true;
    }
    likely_blockers(game, game.active).into_iter().any(spends)
}
pub(crate) fn likely_blockers(game: &Game, defender: Seat) -> Vec<usize> {
    let opponent = defender.opponent();
    let incoming = fighters(game.player(opponent), CombatRole::NextTurnAttacker);
    assign_block_groups(game, opponent, incoming, &[])
        .unwrap_or_default()
        .into_iter()
        .flat_map(|a| a.blockers)
        .collect()
}
#[derive(Clone, Copy, PartialEq)]
enum CombatRole {
    Attacker,
    NextTurnAttacker,
    DeclaredAttacker,
    Blocker,
}
pub(crate) fn precombat_pump_threat(game: &Game, seat: Seat, index: usize) -> u32 {
    let Some(attacker) = duel_attackers(game, seat)
        .into_iter()
        .find(|f| f.index == index)
    else {
        return 0;
    };
    let blocked = blockers(game, seat.opponent())
        .into_iter()
        .any(|b| b.can_block(attacker));
    u32::from(attacker.power)
        * (1 + u32::from(attacker.keywords.double_strike))
        * (1 + u32::from(!blocked))
}
fn unblocked_damage(p: &Player, role: CombatRole, ready: &[Fighter], blocker_count: usize) -> i64 {
    let mut free = 0i64;
    let mut stopped = Vec::new();
    for a in fighters(p, role) {
        if ready.iter().any(|&b| b.can_block(a)) {
            stopped.push(a.power);
        } else {
            free += i64::from(a.power);
        }
    }
    stopped.sort_unstable_by(|a, b| b.cmp(a));
    free + stopped
        .into_iter()
        .skip(blocker_count)
        .map(i64::from)
        .sum::<i64>()
}
pub(crate) fn can_win_by_attacking_now(game: &Game, seat: Seat) -> bool {
    let enemy = game.player(seat.opponent());
    if game.active != seat
        || game.attacks_prohibited()
        || !matches!(game.phase, Phase::Upkeep | Phase::Draw | Phase::Main1)
        || enemy.life <= 0
    {
        return false;
    }
    let ready = blockers(game, seat.opponent());
    unblocked_damage(game.player(seat), CombatRole::Attacker, &ready, ready.len())
        >= i64::from(enemy.life)
}
/// Conservative damage used by ComboGuard. Each defender can absorb one blockable attacker.
pub(crate) fn threatens_unblocked_win(game: &Game, seat: Seat) -> bool {
    let p = game.player(seat);
    let q = game.player(seat.opponent());
    let ready = blockers(game, seat.opponent());
    (game.active == seat
        && !game.attacks_prohibited()
        && matches!(game.phase, Phase::Upkeep | Phase::Draw | Phase::Main1)
        && unblocked_damage(p, CombatRole::Attacker, &ready, ready.len()) >= i64::from(q.life))
        || unblocked_damage(
            p,
            CombatRole::NextTurnAttacker,
            &ready,
            q.battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some())
                .count(),
        ) * 100
            >= i64::from(q.life) * 125
}
fn blockers(game: &Game, seat: Seat) -> Vec<Fighter> {
    let mut result = fighters(game.player(seat), CombatRole::Blocker);
    if let Some(max) = game.blocking_power_limit() {
        result.retain(|b| b.power > max);
    }
    result
}
fn duel_attackers(game: &Game, seat: Seat) -> Vec<Fighter> {
    let own = game.player(seat);
    let mut attackers = fighters(own, CombatRole::Attacker);
    attackers.retain(|a| game.defender_has_attack_land(seat.opponent(), &own.battlefield[a.index]));
    attackers
}

fn fighters(p: &Player, role: CombatRole) -> Vec<Fighter> {
    let controlled_land_qualities = p.landwalk_qualities();
    p.battlefield
        .iter()
        .enumerate()
        .filter_map(|(index, b)| {
            let eligible = match role {
                CombatRole::Blocker => !b.tapped && !b.keywords().cant_block,
                CombatRole::DeclaredAttacker => b.is_attacking(),
                CombatRole::NextTurnAttacker => !b.attack_forbidden(),
                CombatRole::Attacker => {
                    !b.tapped && (!b.summoning_sick || b.has_haste()) && !b.attack_forbidden()
                }
            };
            if !eligible {
                return None;
            }
            if let Permanent::Creature { deathtouch, .. } = b.card.permanent {
                let (signed_power, signed_toughness) = b.signed_power_toughness()?;
                let power = signed_power.clamp(0, i64::from(u16::MAX)) as u16;
                let toughness = signed_toughness.clamp(0, i64::from(u16::MAX)) as u16;
                Some(Fighter {
                    artifact: b.card.has_type("Artifact"),
                    signed_power,
                    controlled_land_qualities,
                    colors: b.card.colors,
                    index,
                    power,
                    toughness,
                    touch: deathtouch,
                    wall: b.card.wall,
                    no_walls: b.card.no_wall_blockers,
                    no_smaller_power_blockers: b.card.no_smaller_power_blockers,
                    excludes_blockers_through_power: b.card.excludes_blockers_through_power,
                    must_attack: b.must_attack(),
                    destroys_opponent: if role != CombatRole::Blocker {
                        b.card.destroy_blocker_gain_life
                    } else {
                        b.card.destroy_attacker_gain_life
                    },
                    keywords: b.keywords(),
                    protection_source: crate::game::protection::Source::permanent(&b.card),
                })
            } else {
                None
            }
        })
        .collect()
}
// Resolve the declared attack triggers on a private board before evaluating trades.
// The real combat window still allows responses and spends energy on the live game.
fn attack_counter_preview<'a>(game: &Game<'a>, seat: Seat, indices: &[usize]) -> Option<Game<'a>> {
    let mut copy = None;
    let modifiers = game.source_trigger_modifiers(&[]);
    for (id, instances) in game.training_attackers(seat, indices) {
        let board = copy.get_or_insert_with(|| game.clone());
        let count = game
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .map_or(1, |host| modifiers.count(seat, host));
        for _ in 0..usize::from(instances) * count {
            board.put_plus_counters(seat, seat, id, 1);
        }
    }
    for &index in indices {
        let Some(body) = game.player(seat).battlefield.get(index) else {
            continue;
        };
        for effect in body.active_ability_stickers().filter_map(|s| s.attack) {
            use crate::sticker::AttackEffect::{Counters, Pump};
            if matches!(effect, Counters(_) | Pump { .. }) {
                copy.get_or_insert_with(|| game.clone())
                    .preview_sticker_attack(
                        crate::game::depths::PermanentRef {
                            controller: seat,
                            id: body.id,
                        },
                        effect,
                        modifiers.count(seat, body),
                    );
            }
        }
        if let Some(trigger) = body.card.attack_trigger {
            if matches!(
                trigger,
                crate::game::AttackTrigger::DefenderRevealsLand
                    | crate::game::AttackTrigger::PlayFromGraveyard
                    | crate::game::AttackTrigger::ProtectOtherAttackers
            ) {
                // These triggers make no immediate change to the attacker's combat characteristics.
                continue;
            }
            let board = copy.get_or_insert_with(|| game.clone());
            if trigger == crate::game::AttackTrigger::GiveAnotherAttackerFlying {
                let ids: Vec<_> = indices
                    .iter()
                    .filter_map(|&i| game.player(seat).battlefield.get(i).map(|b| b.id))
                    .collect();
                if let Some(id) = board.flying_target(seat, body.id, body.card.colors, &ids) {
                    board.grant_flying_until_cleanup(seat, id);
                }
            } else {
                for _ in 0..modifiers.count(seat, body) {
                    board.resolve_attack_trigger(seat, body.id, seat.opponent(), trigger, true);
                }
            }
        }
    }
    let attackers = indices.iter().filter_map(|&index| {
        game.player(seat)
            .battlefield
            .get(index)
            .map(|body| crate::game::depths::PermanentRef {
                controller: seat,
                id: body.id,
            })
    });
    for (controller, attacker, count) in game.attacking_counter_triggers(attackers, &modifiers) {
        let board = copy.get_or_insert_with(|| game.clone());
        for _ in 0..count {
            board.double_attacker_counters(controller, attacker);
        }
    }
    copy
}

/// Compute a prediction without publishing partial results on expiration.
pub fn predict_attackers(
    game: &Game,
    seat: Seat,
) -> Result<Vec<usize>, crate::ai_timeout::Expired> {
    if game.attacks_prohibited() {
        return Ok(Vec::new());
    }
    crate::ai_timeout::check()?;
    let attackers = duel_attackers(game, seat);
    let blockers = blockers(game, seat.opponent());
    let ahead = attackers.len() > blockers.len();
    let mut declared = Vec::new();
    for mut a in attackers.iter().copied() {
        crate::ai_timeout::check()?;
        if let Some(preview) = attack_counter_preview(game, seat, &[a.index]) {
            (a.power, a.toughness) = preview.player(seat).battlefield[a.index]
                .power_toughness()
                .expect("attacker is a creature");
        }
        if a.must_attack
            || a.power > 0
                && (ahead
                    || !blockers.iter().any(|&b| {
                        b.can_block(a) && b.kills(a) && (b.power < a.power || !a.kills(b))
                    }))
        {
            declared.push(a.index);
        }
    }
    keep_payable_attackers(game, seat, &mut declared);
    if declared.len() < attackers.len()
        && game.active == seat
        && game.phase == Phase::Combat
        && game
            .player(seat)
            .battlefield
            .iter()
            .any(|b| b.card.damage_per_attacking_creature.is_some())
    {
        let mut all: Vec<_> = attackers.iter().map(|a| a.index).collect();
        keep_payable_attackers(game, seat, &mut all);
        let mut preview = game.clone();
        if preview.declare_attackers(&all, |_| true).is_ok()
            && preview.resolve_stack().is_ok()
            && preview.outcome == Outcome::Win(seat)
        {
            return Ok(all);
        }
    }
    Ok(declared)
}
fn keep_payable_attackers(game: &Game, seat: Seat, declared: &mut Vec<usize>) {
    if declared.is_empty()
        && game.player_required_to_attack(seat)
        && let Some((i, _)) = game
            .player(seat)
            .battlefield
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.can_declare_attack() && game.defender_has_attack_land(seat.opponent(), b)
            })
            .min_by_key(|(_, b)| b.card.printed_mana_value())
    {
        declared.push(i);
    }
    if game.attack_tax(seat) > 0 {
        while game
            .attack_payment_for(
                seat,
                declared,
                declared.len() - game.preferred_combat_defenders(seat, declared).len(),
            )
            .is_none()
        {
            declared.pop();
        }
    }
}
pub fn choose_attackers(game: &Game, seat: Seat) -> Vec<usize> {
    predict_attackers(game, seat).unwrap_or_else(|_| {
        let mut mandatory = duel_attackers(game, seat)
            .into_iter()
            .filter(|a| a.must_attack)
            .map(|a| a.index)
            .collect();
        keep_payable_attackers(game, seat, &mut mandatory);
        mandatory
    })
}

/// Discard an incomplete menace block before handing declarations back to the game.
pub fn complete_required_blocks(
    game: &Game,
    seat: Seat,
    groups: &mut [Attack],
) -> Result<(), &'static str> {
    for g in groups.iter() {
        game.player(seat)
            .battlefield
            .get(g.attacker)
            .ok_or("invalid attacker")?;
    }
    let unpaired = |g: &Attack| {
        game.player(seat).battlefield[g.attacker]
            .card
            .keywords
            .menace
            && g.blockers.len() == 1
    };
    for g in groups.iter_mut() {
        if unpaired(g) {
            g.blockers.clear();
        }
    }
    let plan = game.duel_block_plan(seat, groups);
    if plan.score > 0 && game.declared_duel_block_score(seat, groups) < plan.score {
        let mut blockers: Vec<_> = groups
            .iter_mut()
            .map(|g| std::mem::take(&mut g.blockers))
            .collect();
        plan.complete(&mut blockers);
        for (g, blockers) in groups.iter_mut().zip(blockers) {
            g.blockers = blockers;
        }
    }
    Ok(())
}
pub fn choose_block_groups(
    game: &Game,
    seat: Seat,
    declared: &[usize],
) -> Result<Vec<Attack>, &'static str> {
    choose_block_groups_excluding(game, seat, declared, &[])
}

pub(crate) fn choose_declared_blocks(game: &Game) -> Result<Vec<Attack>, &'static str> {
    let active = game.active;
    let incoming = fighters(game.player(active), CombatRole::DeclaredAttacker);
    assign_block_groups(game, active, incoming, &[])
}

fn choose_block_groups_excluding(
    game: &Game,
    seat: Seat,
    declared: &[usize],
    excluded: &[u64],
) -> Result<Vec<Attack>, &'static str> {
    let preview = attack_counter_preview(game, seat, declared);
    let game = preview.as_ref().unwrap_or(game);
    let attackers = duel_attackers(game, seat);
    let mut incoming = Vec::with_capacity(declared.len());
    for &index in declared {
        if incoming.iter().any(|a: &Fighter| a.index == index) {
            return Err("duplicate attacker");
        }
        incoming.push(
            *attackers
                .iter()
                .find(|a| a.index == index)
                .ok_or("invalid attacker")?,
        );
    }
    assign_block_groups(game, seat, incoming, excluded)
}
fn assign_block_groups(
    game: &Game,
    seat: Seat,
    mut incoming: Vec<Fighter>,
    excluded: &[u64],
) -> Result<Vec<Attack>, &'static str> {
    let mut blockers = blockers(game, seat.opponent());
    if !excluded.is_empty() {
        let board = &game.player(seat.opponent()).battlefield;
        blockers.retain(|b| !excluded.contains(&board[b.index].id));
    }
    incoming.sort_by_key(|a| (!a.keywords.lure, std::cmp::Reverse(a.power)));
    let defender = game.player(seat.opponent());
    let life = defender.life;
    let margin = i64::from(life) * 2 - 5;
    let trade_margin = if defender.play_aggro {
        margin.min(0)
    } else {
        margin
    };
    let mut damage: i32 = incoming
        .iter()
        .map(|a| i32::from(a.power) * if a.keywords.double_strike { 2 } else { 1 })
        .sum();
    let mut groups = Vec::new();
    for a in incoming {
        let minimum = if a.keywords.menace { 2 } else { 1 };
        let mut eligible: Vec<_> = blockers
            .iter()
            .copied()
            .filter(|b| {
                b.can_block(a)
                    && !defender.battlefield[b.index]
                        .forbidden_to_block(&game.player(seat).battlefield[a.index])
            })
            .collect();
        eligible.sort_by_key(|&b| (a.kills(b), !b.kills(a), b.power));
        let mut chosen = Vec::new();
        let afflict = game.player(seat).battlefield[a.index]
            .card
            .afflict_magnitude();
        let threatening_afflict = afflict > 0 && (afflict > i32::from(a.power) || afflict >= life);
        if eligible.len() >= minimum && (a.keywords.lure || !threatening_afflict) {
            if a.keywords.lure {
                chosen.extend_from_slice(&eligible);
            } else if crate::ai_timeout::check().is_ok() {
                let attacker_value =
                    crate::state_evaluator::creature(&game.player(seat).battlefield[a.index])
                        .unwrap_or(0);
                let blocker_value = |b: Fighter| {
                    crate::state_evaluator::creature(&defender.battlefield[b.index]).unwrap_or(0)
                };
                let favorable = eligible
                    .iter()
                    .take_while(|&&b| {
                        !a.kills(b)
                            || (!a.destroys_opponent
                                && b.kills(a)
                                && blocker_value(b) + trade_margin < attacker_value)
                    })
                    .count();
                if favorable >= minimum {
                    chosen.extend_from_slice(&eligible[..minimum]);
                } else if !a.destroys_opponent && !a.keywords.indestructible {
                    let mut power = 0;
                    for (pos, b) in eligible.iter().enumerate() {
                        power += u32::from(b.power);
                        if pos + 1 >= minimum && power >= u32::from(a.toughness) {
                            let lost_value = eligible[..=pos]
                                .iter()
                                .filter(|&&b| a.kills(b))
                                .map(|&b| blocker_value(b))
                                .sum::<i64>();
                            if lost_value == 0 || lost_value + trade_margin < attacker_value {
                                chosen.extend_from_slice(&eligible[..=pos]);
                            }
                            break;
                        }
                    }
                }
            }
            if chosen.is_empty() && life - damage < life.min(4) {
                let helps = !a.keywords.trample
                    || eligible
                        .iter()
                        .take(minimum)
                        .any(|b| b.keywords.indestructible || !a.destroys_opponent);
                if helps {
                    chosen.extend_from_slice(&eligible[..minimum]);
                }
            }
        }
        if !chosen.is_empty() {
            let absorbed = if a.keywords.trample {
                chosen
                    .iter()
                    .filter(|b| b.keywords.indestructible || !a.destroys_opponent)
                    .map(|b| if a.touch { 1 } else { i32::from(b.toughness) })
                    .sum::<i32>()
                    .min(i32::from(a.power))
            } else {
                i32::from(a.power)
            };
            damage = damage.saturating_sub(absorbed).saturating_add(afflict);
        }
        let indices: Vec<_> = chosen.iter().map(|b| b.index).collect();
        blockers.retain(|b| !indices.contains(&b.index));
        groups.push(Attack {
            attacker: a.index,
            blockers: indices,
        });
    }
    complete_required_blocks(game, seat, &mut groups)?;
    Ok(groups)
}
pub fn choose_blocks(
    game: &Game,
    seat: Seat,
    declared: &[usize],
) -> Result<Vec<(usize, Option<usize>)>, &'static str> {
    choose_block_groups(game, seat, declared)?
        .into_iter()
        .map(|a| match a.blockers.as_slice() {
            [] => Ok((a.attacker, None)),
            [b] => Ok((a.attacker, Some(*b))),
            _ => Err("use choose_block_groups for multiple blockers"),
        })
        .collect()
}
const DECISION_TIME: std::time::Duration = std::time::Duration::from_secs(10);
/// Human combat predictions do not start a thinking timer on the game display.
pub fn declare_attackers(
    game: &Game,
    seat: Seat,
    ai_controlled: bool,
    sessions: &crate::ai_timeout::Sessions,
) -> Vec<usize> {
    declare_attackers_timed(game, seat, ai_controlled, sessions, DECISION_TIME)
}
fn declare_attackers_timed(
    game: &Game,
    seat: Seat,
    ai_controlled: bool,
    sessions: &crate::ai_timeout::Sessions,
    time: std::time::Duration,
) -> Vec<usize> {
    if ai_controlled {
        sessions.with_session(seat as u64, time, || choose_attackers(game, seat))
    } else {
        choose_attackers(game, seat)
    }
}
/// The native match loop and callers making individual combat decisions share the same
/// per-player search budget and fallback. A failed refinement leaves a legal heuristic attack.
pub fn choose_attack_with_policy(
    game: &mut Game,
    sessions: &crate::ai_timeout::Sessions,
    policy: AiPolicy,
    seed: u64,
) -> Vec<usize> {
    use crate::monte_carlo::{Config, DecisionOutcome};
    if game.attacks_prohibited() {
        return Vec::new();
    }
    let seat = game.active;
    let chooser = game.decision_controller(seat);
    if chooser != seat {
        return sessions.with_session(chooser as u64, policy.decision_time, || {
            controlled_attackers(game, seat, chooser)
        });
    }
    let controller = &game.player(seat).monte_carlo;
    let base = policy.attack_search.or_else(|| {
        policy
            .rollout_strength(game)
            .searches_attacks()
            .then(Config::default)
    });
    let cfg =
        base.and_then(|base| controller.config(game.turn, base, policy.rollout_strength(game)));
    if !policy.full_simulation
        && !game.is_search_simulation()
        && controller.enabled(base.is_some())
        && !controller.is_tripped(game.turn)
        && let Some(mut cfg) = cfg
    {
        cfg.control_factor =
            crate::monte_carlo::ControlFactor::for_player(game.player(seat), cfg.category_hold);
        let started = std::time::Instant::now();
        let result = sessions.with_session(seat as u64, policy.decision_time, || {
            let attack = search_attacks(game, &cfg, seed)?;
            let outcome = if crate::ai_timeout::check().is_err() {
                // Forge's outer controller deadline is separate from an unaffordable rollout.
                DecisionOutcome::Deadline
            } else if attack.candidates > 1 && attack.samples < 2 {
                if attack.samples == 0 {
                    DecisionOutcome::NoTime
                } else {
                    DecisionOutcome::TooSlow
                }
            } else {
                DecisionOutcome::Completed
            };
            Ok::<_, &'static str>((attack, outcome))
        });
        match result {
            Ok((attack, outcome)) => {
                let mut decision = attack.decision;
                if outcome == DecisionOutcome::Deadline {
                    decision.reason = "deadline";
                    decision.decided_by_rollouts = false;
                }
                let elapsed = started.elapsed();
                game.note_search_stats(|s| {
                    s.note_reactive_point("ATTACK", true);
                    s.note_reactive_result("ATTACK", decision, attack.changed, false, elapsed);
                });
                game.record_rollouts(seat, outcome, elapsed, decision, 0);
                if outcome != DecisionOutcome::Deadline {
                    return attack.attackers;
                }
            }
            Err(message) => game.record_search_failure(seat, started.elapsed(), message),
        }
    }
    declare_attackers_timed(game, seat, true, sessions, policy.decision_time)
}

fn controlled_attackers(game: &Game, seat: Seat, chooser: Seat) -> Vec<usize> {
    let mut required: Vec<_> = duel_attackers(game, seat)
        .into_iter()
        .filter(|attacker| attacker.must_attack)
        .map(|attacker| attacker.index)
        .collect();
    keep_payable_attackers(game, seat, &mut required);
    let possible = duel_attackers(game, seat);
    let mut plans = vec![required.clone()];
    for attacker in possible {
        if !required.contains(&attacker.index) {
            let mut plan = required.clone();
            plan.push(attacker.index);
            plans.push(plan);
        }
    }
    let mut best = required;
    let mut best_score = i64::MIN;
    for plan in plans {
        if crate::ai_timeout::check().is_err() {
            break;
        }
        if !game.meets_attack_requirements(seat, &plan) {
            continue;
        }
        let mut copy = game.simulation_copy(crate::game::SimulationKind::Rollout, true);
        if fight_rollout(&mut copy, &plan).is_ok() {
            let score = attack_search::position_value(&copy, chooser);
            if score > best_score {
                best_score = score;
                best = plan;
            }
        }
    }
    best
}

fn fight(
    game: &mut Game,
    sessions: &crate::ai_timeout::Sessions,
    policies: &[AiPolicy; 2],
    seed: u64,
) -> Result<(), &'static str> {
    let defender = game.active.opponent();
    while game.outcome == Outcome::InProgress
        && let Some(play) = game.preferred_tap_or_untap(defender)
    {
        game.activate_board_ability_for_ai(play)?;
        game.resolve_with_responses()?;
    }
    if game.outcome != Outcome::InProgress {
        return Ok(());
    }
    let policy = policies[game.decision_controller(game.active) as usize];
    let attacks = choose_attack_with_policy(game, sessions, policy, seed);
    fight_declared(game, &attacks, |g, attackers| {
        sessions.with_session(
            defender as u64,
            policies[defender as usize].decision_time,
            || assign_block_groups(g, g.active, attackers, &[]),
        )
    })
}
fn fight_rollout(game: &mut Game, attacks: &[usize]) -> Result<(), &'static str> {
    fight_declared(game, attacks, |g, incoming| {
        assign_block_groups(g, g.active, incoming, &[])
    })
}
fn fight_declared(
    game: &mut Game,
    attacks: &[usize],
    choose: impl FnOnce(&Game, Vec<Fighter>) -> Result<Vec<Attack>, &'static str>,
) -> Result<(), &'static str> {
    let defenders = game.preferred_combat_defenders(game.active, attacks);
    game.declare_attacks_at_defenders(attacks, &defenders, |_| true)?;
    game.resolve_with_responses()?;
    while game.outcome == Outcome::InProgress
        && let Some(play) = game.preferred_boast_damage(game.active)
    {
        game.activate_board_ability_for_ai(play)?;
        game.resolve_with_responses()?;
    }
    if game.outcome != Outcome::InProgress {
        return Ok(());
    }
    loop {
        let source = game.animation_plays(game.active.opponent()).next();
        let Some(source) = source else { break };
        game.activate_animation(source)?;
        game.resolve_with_responses()?;
        if game.outcome != Outcome::InProgress {
            return Ok(());
        }
    }
    loop {
        let play = game.tap_creature_plays(game.active.opponent()).next();
        let Some(play) = play else { break };
        game.activate_tapping_creatures(&play)?;
        game.resolve_with_responses()?;
        if game.outcome != Outcome::InProgress {
            return Ok(());
        }
    }
    let incoming_ids: Vec<_> = game
        .player(game.active)
        .battlefield
        .iter()
        .filter(|b| b.is_attacking())
        .map(|b| b.id)
        .collect();
    game.play_hand_entries(game.active.opponent(), &incoming_ids)?;
    if game.outcome != Outcome::InProgress {
        return Ok(());
    }
    let defender = game.active.opponent();
    while let Some(play) = forecast::answer_lethal_attack(game, defender) {
        apply_priority_play(game, defender, play)?;
        game.resolve_with_responses()?;
        if game.outcome != Outcome::InProgress {
            return Ok(());
        }
    }
    let incoming = fighters(game.player(game.active), CombatRole::DeclaredAttacker);
    let blocks = choose(game, incoming)?;
    game.finish_ai_blocks(&blocks)
}
pub(crate) fn opening_actions(players: &[Player; 2]) -> [Vec<usize>; 2] {
    players.each_ref().map(opening_actions_for)
}

pub(crate) fn opening_actions_for(player: &Player) -> Vec<usize> {
    let mut singularity = false;
    player
        .hand
        .iter()
        .enumerate()
        .filter_map(|(i, card)| {
            if !card.may_begin_on_battlefield && card.opening_counter_fee.is_none()
                || card.name == "Leyline of Singularity"
                    && std::mem::replace(&mut singularity, true)
            {
                return None;
            }
            Some(i)
        })
        .collect()
}

fn draw_opening_hand<'a>(
    mut deck: Vec<Card<'a>>,
    rng: &mut Rng,
    on_play: bool,
    plan: &crate::deck_plan::DeckPlan,
) -> Result<Player<'a>, &'static str> {
    rng.shuffle(&mut deck);
    keep_opening_hand(deck, rng, on_play, plan)
}

pub(crate) fn keep_opening_hand<'a>(
    deck: Vec<Card<'a>>,
    rng: &mut Rng,
    on_play: bool,
    plan: &crate::deck_plan::DeckPlan,
) -> Result<Player<'a>, &'static str> {
    keep_hand(deck, rng, on_play, plan, 0)
}

fn keep_hand<'a>(
    mut deck: Vec<Card<'a>>,
    rng: &mut Rng,
    on_play: bool,
    plan: &crate::deck_plan::DeckPlan,
    free_mulligans: usize,
) -> Result<Player<'a>, &'static str> {
    use crate::opening_hand::Library;

    for redraws in 0..=7 + free_mulligans {
        let count = redraws.saturating_sub(free_mulligans);
        let mut player = Player::opening_hand(deck)?;
        let hand: Vec<_> = player.hand.iter().map(|c| c.opening).collect();
        let library = Library::new(player.library.iter().map(|c| c.opening)).with_deck_plan(plan);
        if library.keep(&hand, count, on_play, plan.archetype, 5) {
            let indices = library.to_bottom(&hand, count, on_play, plan.archetype);
            if !indices.is_empty() {
                let mut bottom = Vec::with_capacity(player.library.len() + indices.len());
                for &i in indices.iter().rev() {
                    bottom.push(player.hand[i].clone());
                }
                let mut pos = 0;
                player.hand.retain(|_| {
                    pos += 1;
                    !indices.contains(&(pos - 1))
                });
                bottom.append(&mut player.library);
                player.library = bottom;
            }
            return Ok(player);
        }
        deck = player.library;
        deck.append(&mut player.hand);
        rng.shuffle(&mut deck);
    }
    unreachable!("the minimum hand is always kept")
}

pub fn play<'a>(decks: [Vec<Card<'a>>; 2], seed: u64) -> Result<(Outcome, u32), &'static str> {
    play_with_policies(decks, seed, [AiPolicy::default(); 2])
}
pub fn play_with_policies<'a>(
    decks: [Vec<Card<'a>>; 2],
    seed: u64,
    policies: [AiPolicy; 2],
) -> Result<(Outcome, u32), &'static str> {
    play_deck_lists(
        decks.map(|main| crate::deck::DeckList::new("", main)),
        seed,
        policies,
    )
}
pub fn play_deck_lists<'a>(
    decks: [crate::deck::DeckList<Card<'a>>; 2],
    seed: u64,
    policies: [AiPolicy; 2],
) -> Result<(Outcome, u32), &'static str> {
    let mut game = prepare_deck_match(decks, seed, policies)?;
    let sessions = crate::ai_timeout::Sessions::default();
    while game.outcome == Outcome::InProgress {
        play_ai_phase(&mut game, &sessions, &policies, seed)?;
    }
    Ok((game.outcome, game.turn))
}

/// Prepare the same seeded match for batch play or an externally driven phase loop.
pub fn prepare_deck_match<'a>(
    decks: [crate::deck::DeckList<Card<'a>>; 2],
    seed: u64,
    policies: [AiPolicy; 2],
) -> Result<Game<'a>, &'static str> {
    prepare_deck_match_starting(decks, seed, policies, Seat::One)
}

/// Prepare the two submitted decks with the chosen seat on the play.
pub fn prepare_deck_match_starting<'a>(
    decks: [crate::deck::DeckList<Card<'a>>; 2],
    seed: u64,
    policies: [AiPolicy; 2],
    first: Seat,
) -> Result<Game<'a>, &'static str> {
    if !matches!(first, Seat::One | Seat::Two) {
        return Err("a duel only has two starting seats");
    }
    let mut rng = Rng::new(seed);
    let [a, b] = decks;
    let commander_game = !a.commanders.is_empty();
    if commander_game == b.commanders.is_empty() {
        return Err("both decks must use the same format");
    }
    let (a, cmd_a) = prepare_deck_player(a, first == Seat::One, policies[0], &mut rng, 0)?;
    let (b, cmd_b) = prepare_deck_player(b, first == Seat::Two, policies[1], &mut rng, 0)?;
    let mut players = [a, b];
    if commander_game {
        Game::prepare_commanders(&mut players, [cmd_a, cmd_b])?;
    }
    let choices = opening_actions(&players);
    let mut game = Game::from_kept_hands(players, first, choices)?;
    if policies[0].strength == policies[1].strength {
        game.match_strength = policies[0].strength;
    }
    game.set_random_seed(seed);
    Ok(game)
}

pub(crate) fn prepare_deck_player<'a>(
    mut d: crate::deck::DeckList<Card<'a>>,
    on_play: bool,
    policy: AiPolicy,
    rng: &mut Rng,
    free_mulligans: usize,
) -> Result<(Player<'a>, Vec<Card<'a>>), &'static str> {
    validate_attraction_deck(&d)?;
    let plan = (!d.commanders.is_empty()).then(|| {
        std::sync::Arc::new(crate::commander_plan::CommanderPlan::for_cards(
            &d.commanders,
            d.main.iter().map(|c| c.script),
        ))
    });
    let setting = if policy.archetype != crate::opening_hand::Archetype::Midrange {
        crate::deck_plan::Setting::Force(policy.archetype)
    } else {
        policy.deck_plan
    };
    let mut deck_plan =
        crate::deck_plan::DeckPlan::read(d.main.iter().chain(&d.commanders), setting);
    if let Some(commander) = &plan
        && setting != crate::deck_plan::Setting::Off
    {
        deck_plan.archetype = commander.archetype(deck_plan.archetype);
        deck_plan.long_playouts |= !commander.combos.is_empty();
    }
    let demand = crate::state_evaluator::ManaDemand::read(d.main.iter().chain(&d.commanders));
    let mut player = if free_mulligans == 0 {
        draw_opening_hand(d.main, rng, on_play, &deck_plan)?
    } else {
        rng.shuffle(&mut d.main);
        keep_hand(d.main, rng, on_play, &deck_plan, free_mulligans)?
    };
    if !d.stickers.is_empty() {
        let sheets = d
            .stickers
            .into_iter()
            .map(|c| c.sticker_sheet.ok_or("invalid sticker sheet"))
            .collect::<Result<Vec<_>, _>>()?;
        player.reveal_sticker_sheets(sheets, rng.next());
    }
    if !d.attractions.is_empty() {
        rng.shuffle(&mut d.attractions);
        player.attraction_deck = d.attractions;
    }
    player.sideboard = d.sideboard;
    player.registered_key_cards = d.key_cards.into();
    player.registered_mana_demand = Some(demand);
    player.deck_plan = deck_plan;
    player.commander_plan = plan;
    Ok((player, d.commanders))
}

/// Advance one phase of a running match using each seat's AI policy.
pub fn play_ai_phase(
    game: &mut Game,
    sessions: &crate::ai_timeout::Sessions,
    policies: &[AiPolicy; 2],
    seed: u64,
) -> Result<(), &'static str> {
    if game.seats().len() != 2 {
        return Err("the AI phase driver requires two players");
    }
    if game.outcome != Outcome::InProgress {
        return Err("game over");
    }
    let mut policies = *policies;
    if game.is_search_simulation() {
        for p in &mut policies {
            p.full_simulation = false;
            p.attack_search = None;
            p.spell_search = None;
        }
    }
    for seat in [Seat::One, Seat::Two] {
        let policy = &policies[seat as usize];
        let strength = policy.rollout_strength(game);
        let p = game.player_mut(seat);
        p.ai_mode = policy.spell_mode();
        p.danger_thresholds = policy.danger_thresholds;
        p.play_aggro = policy.play_aggro;
        p.scry_settings = policy.scry_settings;
        p.response_search = (policy.spell_search, strength);
    }
    match game.phase {
        Phase::Main1 | Phase::Main2 => {
            let chooser = game.decision_controller(game.active);
            let policy = policies[chooser as usize];
            sessions.with_session(chooser as u64, policy.decision_time, || {
                main_phase_with_limit(game, policy, usize::MAX)
            })?;
            if game.outcome == Outcome::InProgress {
                game.advance_with_responses()?;
            }
        }
        Phase::Combat => {
            let combat_seed = seed.wrapping_add(u64::from(game.turn));
            fight(game, sessions, &policies, combat_seed)?;
        }
        Phase::End => {
            let seat = game.active.opponent();
            let policy = policies[seat as usize];
            sessions.with_session(seat as u64, policy.decision_time, || {
                game.advance_with_end_policy(policy)
            })?;
        }
        _ => game.advance_with_responses()?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn london_redraws_keep_card_counts_and_bottom_only_after_keeping() {
        let land = parse_card(include_str!("../fixtures/cards/forest.txt")).unwrap();
        let plains = parse_card(include_str!("../fixtures/cards/plains.txt")).unwrap();
        let deck: Vec<_> = std::iter::repeat_n(land, 39)
            .chain(std::iter::once(plains))
            .collect();
        let p = draw_opening_hand(
            deck,
            &mut Rng::new(7),
            true,
            &crate::deck_plan::DeckPlan::default(),
        )
        .unwrap();
        assert_eq!(p.hand.len(), 4);
        assert_eq!(p.library.len(), 36);
        assert_eq!(
            p.library
                .iter()
                .chain(&p.hand)
                .filter(|c| c.name == "Plains")
                .count(),
            1
        );
    }
}
