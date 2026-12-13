//! The value of leaving mana open depends on the answers in hand and what they can answer.
use super::Config;
use crate::{
    ability::field,
    game::{Game, Player, Seat},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HoldKind {
    Counter,
    Removal,
    Trick,
    FlashInteraction,
    FlashCreature,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HoldProfile {
    pub kind: HoldKind,
    instant_speed: bool,
    stack_spells: bool,
    stack_abilities: bool,
    opposing_ability: bool,
}
use crate::ability::{front, svar};
impl HoldProfile {
    pub fn from_script(script: &str) -> Self {
        let mut result = Self::default();
        let mut removal = false;
        let mut trick = false;
        let mut counter = false;
        let mut flash = false;
        let mut instant = false;
        let mut creature = false;
        let mut land = false;
        for line in front(script) {
            if let Some(types) = line.strip_prefix("Types:") {
                for ty in types.split_ascii_whitespace() {
                    match ty {
                        "Instant" => instant = true,
                        "Creature" => creature = true,
                        "Land" => land = true,
                        _ => {}
                    }
                }
            } else if line == "K:Flash" {
                flash = true;
            } else if let Some(a) = line.strip_prefix("A:") {
                let ab = field(a, "AB");
                let op = ab.or_else(|| field(a, "SP"));
                result.opposing_ability |= ab.is_some()
                    && (!matches!(op, Some("Mana" | "ManaReflected"))
                        || field(a, "ValidTgts").is_some()
                        || field(a, "Planeswalker").is_some());
                match op {
                    Some("Counter") => counter = true,
                    Some(
                        "Destroy" | "DestroyAll" | "DealDamage" | "DamageAll" | "Fight"
                        | "Sacrifice" | "SacrificeAll",
                    ) => removal = true,
                    Some("ChangeZone" | "ChangeZoneAll") => {
                        removal |= field(a, "Origin").is_some_and(|s| s.contains("Battlefield"))
                    }
                    Some("Pump" | "PumpAll") => {
                        if ["NumAtt", "NumDef"]
                            .iter()
                            .any(|k| field(a, k).is_some_and(|v| v.starts_with('-')))
                        {
                            removal = true;
                        } else {
                            trick = true;
                        }
                    }
                    Some("Protection" | "ProtectionAll") => trick = true,
                    _ => {}
                }
            } else if let Some(t) = line.strip_prefix("T:") {
                let mode = field(t, "Mode");
                result.opposing_ability |= !matches!(mode, Some("TapsForMana" | "ManaAdded"));
                if mode == Some("ChangesZone")
                    && field(t, "Destination") == Some("Battlefield")
                    && field(t, "ValidCard").is_none_or(|v| v.contains("Self"))
                    && let Some(a) = field(t, "Execute").and_then(|name| svar(script, name))
                {
                    let mut next = Some(a);
                    let mut seen = std::collections::HashSet::new();
                    while let Some(effect) = next {
                        if !seen.insert(effect) {
                            break;
                        }
                        result.stack_targets(effect);
                        if field(effect, "DB") == Some("Charm")
                            && let Some(choices) = field(effect, "Choices")
                        {
                            for choice in choices
                                .split(',')
                                .filter_map(|name| svar(script, name.trim()))
                            {
                                result.stack_targets(choice);
                            }
                        }
                        next = field(effect, "SubAbility").and_then(|name| svar(script, name));
                    }
                }
            }
        }
        result.instant_speed = !land && (flash || instant);
        result.kind = if counter {
            HoldKind::Counter
        } else if removal {
            HoldKind::Removal
        } else if trick {
            HoldKind::Trick
        } else if creature && flash && (result.stack_spells || result.stack_abilities) {
            HoldKind::FlashInteraction
        } else if creature {
            HoldKind::FlashCreature
        } else {
            HoldKind::Other
        };
        result
    }
    fn stack_targets(&mut self, effect: &str) {
        match field(effect, "DB").or_else(|| field(effect, "AB")) {
            Some("Counter") => {
                for target in field(effect, "TargetType")
                    .filter(|v| !v.is_empty())
                    .unwrap_or("Spell")
                    .split(',')
                    .map(str::trim)
                {
                    self.stack_spells |= target.starts_with("Spell");
                    self.stack_abilities |= matches!(target, "Activated" | "Triggered");
                }
            }
            Some("ChangeZone" | "ChangeZoneAll") => {
                self.stack_spells |= ["Origin", "TgtZone"]
                    .iter()
                    .any(|k| field(effect, k).is_some_and(|v| v.contains("Stack")))
                    || field(effect, "ValidTgts").is_some_and(|v| v.contains("inZoneStack"));
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ControlFactor {
    Aggro,
    #[default]
    Neutral,
    Control,
}
impl ControlFactor {
    pub fn for_player(p: &Player, refined: bool) -> Self {
        let (mut spells, mut creatures, mut reactive, mut counters) =
            (0usize, 0usize, 0usize, 0usize);
        for c in p
            .deck_cards()
            .filter(|c| !c.is_land() && !c.has_type("Land") && !c.is_token)
        {
            spells += 1;
            creatures += usize::from(c.has_type("Creature"));
            let counter = c.hold.kind == HoldKind::Counter;
            counters += usize::from(counter);
            reactive += usize::from(counter || c.hold.instant_speed);
        }
        if spells == 0 {
            return Self::Neutral;
        }
        let fraction = reactive * 100 / spells;
        if counters >= 3 || fraction >= 30 && (!refined || creatures * 100 / spells <= 40) {
            Self::Control
        } else if fraction <= 5 {
            Self::Aggro
        } else {
            Self::Neutral
        }
    }
    pub fn percent(self) -> u32 {
        match self {
            Self::Aggro => 50,
            Self::Neutral => 100,
            Self::Control => 175,
        }
    }
}
#[derive(Clone, Copy)]
struct OptionValue {
    value: u32,
    mana: usize,
    interaction: bool,
}
pub fn hold_up_bonus(game: &Game, seat: Seat, cfg: &Config) -> i64 {
    let p = game.player(seat);
    let mut mana = p.available_mana_estimate();
    if mana == 0 || cfg.hold_mana_weight_percent == 0 {
        return 0;
    }
    let opponent = game.player(seat.opponent());
    let cards = !opponent.hand.is_empty();
    let mut options = Vec::new();
    for c in &p.hand {
        let profile = c.hold;
        if !profile.instant_speed {
            continue;
        }
        let cmc = c.printed_mana_value();
        if cmc as usize > mana {
            continue;
        }
        let cmc = cmc.max(1);
        let value = if !cfg.category_hold {
            if profile.kind == HoldKind::Counter && !cards {
                0
            } else {
                (if profile.kind == HoldKind::Counter {
                    22
                } else {
                    14
                }) * cmc
                    / (if cards { 1 } else { 2 })
            }
        } else {
            match profile.kind {
                HoldKind::Counter => {
                    if cards {
                        22 * cmc
                    } else {
                        0
                    }
                }
                HoldKind::Removal => {
                    16 * cmc
                        / if opponent
                            .battlefield
                            .iter()
                            .any(|b| b.card.has_type("Creature"))
                        {
                            1
                        } else {
                            2
                        }
                }
                HoldKind::Trick => {
                    10 * cmc
                        / if p.battlefield.iter().any(|b| b.card.has_type("Creature")) {
                            1
                        } else {
                            3
                        }
                }
                HoldKind::FlashCreature => 12 * cmc,
                HoldKind::FlashInteraction => {
                    if profile.stack_spells && cards
                        || profile.stack_abilities
                            && opponent
                                .battlefield
                                .iter()
                                .any(|b| b.card.hold.opposing_ability)
                    {
                        100 * cmc
                    } else {
                        12 * cmc
                    }
                }
                HoldKind::Other => 7 * cmc,
            }
        };
        if value > 0 {
            options.push(OptionValue {
                value,
                mana: cmc as usize,
                interaction: profile.kind == HoldKind::FlashInteraction,
            });
        }
    }
    for b in &p.battlefield {
        let Some(a) = b.card.hand_entry else {
            continue;
        };
        let needed = a.mana.remaining() as usize;
        if needed > mana || a.tap && !b.can_pay_tap_cost() {
            continue;
        }
        if let Some(best) = p
            .hand
            .iter()
            .filter(|c| a.accepts(c, b.charge_counters, b.chosen_creature_type()))
            .map(|c| c.printed_mana_value())
            .max()
            && best > 0
        {
            options.push(OptionValue {
                value: 12 * best,
                mana: needed.max(1),
                interaction: false,
            });
        }
    }
    options.sort_by_key(|o| std::cmp::Reverse(o.value));
    let mut total = 0;
    let mut interaction = false;
    for o in options {
        if o.mana > mana {
            continue;
        }
        mana -= o.mana;
        interaction |= o.interaction;
        total += o.value.min(if o.interaction { 300 } else { 90 }) / if total == 0 { 1 } else { 2 };
    }
    let cap = if interaction { 300 } else { 140 };
    let factor = cfg
        .control_factor
        .percent()
        .max(if interaction { 100 } else { 0 });
    (i64::from(total.min(cap)) * i64::from(cfg.hold_mana_weight_percent) * i64::from(factor) + 5000)
        / 10000
}
