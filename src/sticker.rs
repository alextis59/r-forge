//! Sticker sheets are variant game pieces. A physical sticker is identified by its revealed sheet and slot.
use crate::{ability::field, game::Card};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Name,
    Art,
    Ability,
    Pt,
}
impl Kind {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "Name" => Some(Self::Name),
            "Art" => Some(Self::Art),
            "Ability" => Some(Self::Ability),
            "PT" => Some(Self::Pt),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Art => "art",
            Self::Ability => "ability",
            Self::Pt => "pt",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttackTap {
    pub power: bool,
    pub toughness: bool,
}
impl AttackTap {
    pub fn matches(self, source: (i64, i64), candidate: (i64, i64)) -> bool {
        self.power && source.0 == candidate.0 || self.toughness && source.1 == candidate.1
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackEffect<'a> {
    BattleCry,
    UntapPermanent,
    Bolster(u16),
    PumpForTypes,
    LifeAndDraw {
        life: u16,
        draw: u16,
    },
    Tickets(u16),
    Counters(u16),
    Pump {
        power: i32,
        toughness: i32,
        all: bool,
    },
    Scry(u16),
    Proliferate,
    Tokens(crate::game::TokenEffect<'a>),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DepartureEffect<'a> {
    Draw(u16),
    Tickets(u16),
    Drain { loss: u16, gain: u16 },
    Tokens(crate::game::TokenEffect<'a>),
    Destroy(crate::game::board_ability::Filter<'a>),
    BounceCreature,
    CountersForPower,
    Recover(crate::game::graveyard_recovery::Filter<'a>),
    Discard(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Departure<'a> {
    pub death_only: bool,
    pub your_creatures: bool,
    pub optional: bool,
    pub effect: DepartureEffect<'a>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sticker<'a> {
    pub slot: &'a str,
    pub kind: Kind,
    pub tickets: u16,
    pub word: &'a str,
    pub text: &'a str,
    pub stats: (u16, u16),
    pub board: Option<crate::game::board_ability::Ability<'a>>,
    pub(crate) graveyard_exiler: Option<crate::game::graveyard_exiler::Ability<'a>>,
    pub attack_tap: Option<AttackTap>,
    pub attack: Option<AttackEffect<'a>>,
    pub(crate) entry: Option<Arc<crate::game::EntryTrigger<'a>>>,
    pub(crate) phase: Option<Arc<crate::game::phase_trigger::Rule<'a>>>,
    pub(crate) cast_trigger: Option<crate::game::CastTrigger<'a>>,
    pub(crate) anthem: Option<Arc<crate::game::anthem::Anthem<'a>>>,
    pub(crate) heroic: Option<crate::game::target_trigger::Rule>,
    pub(crate) ward: Option<crate::game::ward::Cost>,
    pub(crate) bushido: Option<u16>,
    pub(crate) blocker_pump: Option<(i16, i16)>,
    pub(crate) pump_for_blockers: bool,
    pub(crate) departure: Option<Departure<'a>>,
    pub(crate) combat_hit: Option<crate::game::combat_hit::Effect<'a>>,
    pub mana: Option<crate::mana::PermanentMana>,
    pub graveyard_life: Option<u16>,
    pub keywords: &'a str,
    pub ability: &'a str,
    pub triggers: &'a str,
    pub statics: &'a str,
}
impl<'a> Sticker<'a> {
    pub fn description(&self) -> String {
        match self.kind {
            Kind::Name => self.word.into(),
            Kind::Art => format!(
                "art sticker {}",
                self.slot.trim_start_matches(|c: char| !c.is_ascii_digit())
            ),
            Kind::Ability => self.text.into(),
            Kind::Pt => format!("{}/{}", self.stats.0, self.stats.1),
        }
    }
    pub fn vowels(&self) -> i32 {
        b"AEIOUY"
            .iter()
            .filter(|v| self.word.bytes().any(|b| b.to_ascii_uppercase() == **v))
            .count() as i32
    }
    pub(crate) fn afflict(&self) -> impl Iterator<Item = u16> + 'a {
        self.keywords
            .split(',')
            .filter_map(|k| afflict_value(k.trim()))
    }
    pub fn supported(&self) -> bool {
        self.kind != Kind::Ability
            || self.board.is_some()
            || self.graveyard_exiler.is_some()
            || self.attached_rule_count() != 0
            || self.mana.is_some()
            || (self.ability.is_empty()
                && self.triggers.is_empty()
                && self.statics.is_empty()
                && !self.keywords.is_empty()
                && self.keywords.split(',').all(|k| {
                    afflict_value(k.trim()).is_some()
                        || crate::game::Keywords::default().grant_sticker(k.trim())
                }))
    }

    pub(crate) fn attached_rule_count(&self) -> usize {
        [
            self.graveyard_life.is_some(),
            self.attack_tap.is_some(),
            self.attack.is_some(),
            self.entry.is_some(),
            self.phase.is_some(),
            self.cast_trigger.is_some(),
            self.anthem.is_some(),
            self.heroic.is_some(),
            self.ward.is_some(),
            self.bushido.is_some(),
            self.blocker_pump.is_some(),
            self.pump_for_blockers,
            self.departure.is_some(),
            self.combat_hit.is_some(),
        ]
        .into_iter()
        .filter(|&present| present)
        .count()
    }
}
pub(crate) fn afflict_value(keyword: &str) -> Option<u16> {
    keyword.strip_prefix("Afflict:")?.parse().ok()
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sheet<'a> {
    pub name: &'a str,
    pub stickers: Vec<Sticker<'a>>,
    pub script: &'a str,
}
impl<'a> Sheet<'a> {
    pub fn parse(script: &'a str) -> Result<Self, String> {
        let line = |key: &str| {
            script
                .lines()
                .find_map(|s| s.strip_prefix(key))
                .map(str::trim)
        };
        if line("Types:") != Some("Stickers") {
            return Err("expected a sticker sheet".into());
        }
        let mut stickers = Vec::new();
        let vars = script
            .lines()
            .filter_map(|s| s.strip_prefix("SVar:")?.split_once(':'))
            .collect::<std::collections::HashMap<_, _>>();
        for slot in line("K:StickerSheet:")
            .ok_or("missing sticker slots")?
            .split(',')
            .map(str::trim)
        {
            let rule = *vars
                .get(slot)
                .ok_or_else(|| format!("missing sticker {slot}"))?;
            let value = |key| field(rule, key).unwrap_or("");
            let kind = Kind::parse(value("Kind")).ok_or("unknown sticker kind")?;
            let number = |key| {
                field(rule, key)
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| format!("invalid sticker {key}"))
            };
            let graveyard_life = vars.get(value("Statics")).and_then(|line| {
                let allowed = [
                    ("Mode", "Continuous"),
                    ("Affected", "Card.Self"),
                    ("MayPlay", "True"),
                    ("EffectZone", "Graveyard"),
                    ("AffectedZone", "Graveyard"),
                ];
                if !allowed.iter().all(|(k, v)| field(line, k) == Some(v))
                    || !line.split('|').all(|f| {
                        f.split_once('$').is_some_and(|(k, _)| {
                            allowed.iter().any(|(a, _)| *a == k.trim())
                                || matches!(k.trim(), "RaiseCost" | "Description")
                        })
                    })
                    || ["Keywords", "Triggers", "Ability"]
                        .iter()
                        .any(|k| !value(k).is_empty())
                {
                    return None;
                }
                field(line, "RaiseCost")?
                    .strip_prefix("PayLife<")?
                    .strip_suffix('>')?
                    .parse()
                    .ok()
            });
            let single_trait = |key: &str| {
                ["Ability", "Statics", "Triggers", "Keywords"]
                    .iter()
                    .all(|&k| k == key || value(k).is_empty())
            };
            let outlast = single_trait("Keywords")
                .then(|| {
                    crate::spell_script::board_ability::sticker_outlast(
                        value("Keywords"),
                        value("Text"),
                    )
                })
                .flatten();
            let has_outlast = outlast.is_some();
            let board = outlast.or_else(|| {
                vars.get(value("Ability"))
                    .filter(|_| single_trait("Ability"))
                    .and_then(|s| {
                        crate::spell_script::board_ability::compile(s)
                            .or_else(|_| {
                                crate::spell_script::board_ability::library_activation(s, &vars)
                            })
                            .or_else(|_| {
                                crate::spell_script::board_ability::special_activation(s, &vars)
                            })
                            .ok()
                    })
            });
            let graveyard_exiler = vars
                .get(value("Ability"))
                .filter(|_| single_trait("Ability"))
                .and_then(|s| crate::spell_script::graveyard_play::exiler(s, &vars).ok());
            let attack_tap = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|s| crate::spell_script::stickers::attack_tap(s, &vars).ok());
            let attack = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|s| crate::spell_script::stickers::attack(s, &vars).ok());
            let entry = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|s| crate::spell_script::entry_trigger(s, &vars).ok())
                .map(Arc::new);
            let heroic = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|s| crate::spell_script::target_trigger::heroic(s, &vars).ok());
            let phase = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|script| crate::spell_script::phase_trigger::compile(script, &vars).ok())
                .map(Arc::new);
            let cast_trigger = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|script| {
                    crate::spell_script::battlefield_cast_trigger(script, &vars).ok()
                });
            let anthem = vars
                .get(value("Statics"))
                .filter(|_| single_trait("Statics"))
                .and_then(|s| crate::spell_script::anthem(s, &vars))
                .filter(|rule| {
                    matches!(rule.kind, crate::game::anthem::AffectedType::Source(_))
                        && rule.zones.battlefield
                        && !rule.zones.graveyard
                        && rule.color == crate::game::anthem::AffectedColor::Any
                })
                .map(Arc::new);
            let ward = single_trait("Keywords")
                .then(|| value("Keywords").strip_prefix("Ward:"))
                .flatten()
                .and_then(|cost| crate::game::ward::Cost::parse(cost).ok());
            let bushido = single_trait("Keywords")
                .then(|| value("Keywords").strip_prefix("Bushido:"))
                .flatten()
                .and_then(|value| value.parse::<u16>().ok());
            let blocker_pump = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|script| crate::spell_script::stickers::blocker_pump(script, &vars).ok());
            let pump_for_blockers = value("Keywords") == "CARDNAME must be blocked if able."
                && value("Ability").is_empty()
                && value("Statics").is_empty()
                && vars.get(value("Triggers")).is_some_and(|script| {
                    crate::spell_script::stickers::pump_for_blockers(script, &vars).is_ok()
                });
            let departure = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|s| crate::spell_script::stickers::departure(s, &vars).ok());
            let combat_hit = vars
                .get(value("Triggers"))
                .filter(|_| single_trait("Triggers"))
                .and_then(|s| crate::spell_script::draw_triggers::combat_hit(s, &vars).ok());
            let mana = vars
                .get(value("Ability"))
                .filter(|_| single_trait("Ability"))
                .and_then(
                    |s| match crate::spell_script::mana_ability(s, script).ok()? {
                        crate::spell_script::CompiledMana::Simple(mana) => Some(mana),
                        _ => None,
                    },
                );
            let sticker = Sticker {
                board,
                graveyard_exiler,
                attack_tap,
                attack,
                entry,
                phase,
                cast_trigger,
                anthem,
                heroic,
                ward,
                bushido,
                blocker_pump,
                pump_for_blockers,
                departure,
                combat_hit,
                mana,
                slot,
                kind,
                graveyard_life,
                tickets: number("Tickets")?,
                word: value("Word"),
                text: value("Text"),
                stats: (number("Power")?, number("Toughness")?),
                keywords: if has_outlast || ward.is_some() || bushido.is_some() {
                    ""
                } else {
                    value("Keywords")
                },
                ability: value("Ability"),
                triggers: value("Triggers"),
                statics: value("Statics"),
            };
            if stickers.iter().any(|s: &Sticker| s.slot == slot)
                || (kind == Kind::Name && sticker.word.is_empty())
            {
                return Err("invalid sticker slot".into());
            }
            for refs in [sticker.ability, sticker.triggers, sticker.statics] {
                for name in refs.split(',').filter(|s| !s.is_empty()) {
                    if !vars.contains_key(name.trim()) {
                        return Err(format!("missing sticker ability {name}"));
                    }
                }
            }
            stickers.push(sticker);
        }
        Ok(Self {
            name: line("Name:").ok_or("missing sticker sheet name")?,
            script,
            stickers,
        })
    }
    pub fn playable_card(self) -> Result<Card<'a>, String> {
        if let Some(s) = self.stickers.iter().find(|s| !s.supported()) {
            return Err(format!(
                "unsupported ability sticker {} on {}",
                s.slot, self.name
            ));
        }
        let mut c = Card::plain(self.name);
        c.types = "Stickers";
        c.no_mana_cost = true;
        c.script = self.script;
        c.sticker_sheet = Some(Arc::new(self));
        Ok(c)
    }
}
