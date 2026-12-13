use super::{Card, DefinedStats, Game, InPlay, Seat};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Formula<'a> {
    pub(crate) power: Option<super::characteristic_amount::Amount<'a>>,
    pub(crate) toughness: Option<super::characteristic_amount::Amount<'a>>,
    pub(crate) battlefield_only: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Graveyards {
    All,
    Yours,
    Opponents,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum GraveyardCount<'a> {
    Cards,
    CardsOfType(&'a str),
    PermanentCards,
    DistinctTypes,
}

// CardType.CoreType in the pinned release. Supertypes and subtypes do not count.
const CORE_TYPES: [&str; 16] = [
    "Kindred",
    "Artifact",
    "Battle",
    "Conspiracy",
    "Enchantment",
    "Creature",
    "Dungeon",
    "Instant",
    "Land",
    "Phenomenon",
    "Plane",
    "Planeswalker",
    "Scheme",
    "Sorcery",
    "Stickers",
    "Vanguard",
];

impl GraveyardCount<'_> {
    pub(crate) fn core_type(name: &str) -> bool {
        CORE_TYPES.contains(&name)
    }
    pub(crate) fn core_type_bit(name: &str) -> Option<u16> {
        CORE_TYPES.iter().position(|&ty| ty == name).map(|i| 1 << i)
    }
    pub(super) fn type_mask<'p, 'a: 'p>(cards: impl Iterator<Item = &'p Card<'a>>) -> u16 {
        cards
            .flat_map(|card| card.current_types().split_whitespace())
            .filter_map(Self::core_type_bit)
            .fold(0, |mask, bit| mask | bit)
    }
    pub(super) fn distinct_types<'p, 'a: 'p>(cards: impl Iterator<Item = &'p Card<'a>>) -> u32 {
        Self::type_mask(cards).count_ones()
    }
}
impl DefinedStats<'_> {
    pub(crate) fn has_variable_power(&self) -> bool {
        !matches!(self, Self::Formula(rule) if rule.power.is_none())
    }

    pub(crate) fn has_variable_toughness(&self) -> bool {
        !matches!(self, Self::ControlledPower(_))
            && !matches!(self, Self::Formula(rule) if rule.toughness.is_none())
    }

    pub(crate) fn toughness(&self, power: i32, printed: u16) -> i32 {
        if matches!(self, Self::ControlledPower(_)) {
            return i32::from(printed);
        }
        power.saturating_add(i32::from(self.toughness_bonus()))
    }

    pub(crate) fn toughness_bonus(&self) -> u16 {
        match self {
            Self::Graveyard {
                toughness_bonus, ..
            } => *toughness_bonus,
            _ => 0,
        }
    }

    fn value(&self, game: &Game, controller: Seat) -> i32 {
        let p = game.player(controller);
        let count = match self {
            Self::ControllerLife => return p.life,
            Self::FaceDownCreatures => game
                .players
                .iter()
                .flat_map(|p| &p.battlefield)
                .filter(|b| b.card.face_down && b.card.has_type("Creature"))
                .count(),
            Self::ControlledType(ty) | Self::ControlledPower(ty) => {
                p.battlefield.iter().filter(|b| b.card.has_type(ty)).count()
            }
            Self::Graveyard { zones, count, .. } => {
                let cards = game
                    .seat_order_from(controller)
                    .filter(|&s| match zones {
                        Graveyards::All => true,
                        Graveyards::Yours => s == controller,
                        Graveyards::Opponents => !game.allied(s, controller),
                    })
                    .flat_map(|s| &game.player(s).graveyard);
                match count {
                    GraveyardCount::Cards => cards.count(),
                    GraveyardCount::CardsOfType(ty) => cards.filter(|c| c.has_type(ty)).count(),
                    GraveyardCount::PermanentCards => {
                        cards.filter(|c| c.is_permanent_card()).count()
                    }
                    GraveyardCount::DistinctTypes => {
                        return GraveyardCount::distinct_types(cards) as i32;
                    }
                }
            }
            Self::Formula(_) => unreachable!("formula defines its power and toughness separately"),
        };
        i32::try_from(count).unwrap_or(i32::MAX)
    }

    fn evaluate(
        &self,
        game: &Game,
        controller: Seat,
        card: &Card,
        body: Option<&InPlay>,
        printed: (u16, u16),
    ) -> (i32, i32) {
        if let Self::Formula(rule) = self {
            if rule.battlefield_only && body.is_none() {
                return (i32::from(printed.0), i32::from(printed.1));
            }
            let evaluate = |amount: super::characteristic_amount::Amount| {
                amount.evaluate(game, controller, card, body)
            };
            let power = rule.power.map_or(i32::from(printed.0), evaluate);
            let toughness = if rule.power.is_some() && rule.power == rule.toughness {
                power
            } else {
                rule.toughness.map_or(i32::from(printed.1), evaluate)
            };
            (power, toughness)
        } else {
            let base = self.value(game, controller);
            (base, self.toughness(base, printed.1))
        }
    }
}

impl Game<'_> {
    /// Retain the identity of an applied characteristic effect, including a last-known source.
    pub fn remember_characteristic_effect(&mut self, source: &Card) -> bool {
        let Some(id) = source.game_id.filter(|_| source.defined_stats.is_some()) else {
            return false;
        };
        if !self.characteristic_sources.contains(&id) {
            self.characteristic_sources.push(id);
        }
        true
    }

    pub fn characteristic_effect_sources(&self) -> &[super::card_identity::CardId] {
        &self.characteristic_sources
    }
    /// Evaluate creature characteristics in a hand, library, graveyard, exile or on the stack.
    pub fn zone_creature_stats(&self, controller: Seat, card: &Card) -> Option<(u16, u16)> {
        let printed = card.base_creature_stats()?;
        if card.sticker_stats().is_some() {
            return Some(printed);
        }
        let Some(rule) = card.defined_stats.as_ref() else {
            return Some(printed);
        };
        let (power, toughness) = rule.evaluate(self, controller, card, None, printed);
        Some((
            power.clamp(0, i32::from(u16::MAX)) as u16,
            toughness.clamp(0, i32::from(u16::MAX)) as u16,
        ))
    }

    pub(super) fn refresh_defined_stats(&mut self) {
        if self.characteristic_sources.is_empty()
            && !self.players.iter().any(|p| p.seen_defined_stats)
        {
            return;
        }
        // An applied source can be an old copy, a vanished token or an object a scenario removed.
        // Undo its cached layer on the current physical card, if it still exists.
        let mut sources = std::mem::take(&mut self.characteristic_sources);
        if !sources.is_empty() {
            for b in self.players.iter_mut().flat_map(|p| &mut p.battlefield) {
                if b.card.game_id.is_some_and(|id| sources.contains(&id)) {
                    b.defined_stats_values = (0, 0);
                }
            }
            sources.clear();
        }
        for &controller in self.seats() {
            let mut counts = std::collections::HashMap::new();
            let board = &self.player(controller).battlefield;
            let mut updates = Vec::new();
            for (index, body) in board.iter().enumerate() {
                if let Some(rule) = body.card.defined_stats.as_ref() {
                    let printed = match body.card.permanent {
                        super::Permanent::Creature {
                            power, toughness, ..
                        } => (power, toughness),
                        _ => continue,
                    };
                    let stats = if matches!(rule, DefinedStats::Formula(_)) {
                        rule.evaluate(self, controller, &body.card, Some(body), printed)
                    } else {
                        let base = *counts
                            .entry(rule)
                            .or_insert_with(|| rule.value(self, controller));
                        (base, rule.toughness(base, printed.1))
                    };
                    updates.push((index, stats));
                    if let Some(id) = body.card.game_id {
                        sources.push(id);
                    }
                }
            }
            for (index, stats) in updates {
                self.player_mut(controller).battlefield[index].defined_stats_values = stats;
            }
        }
        self.characteristic_sources = sources;
    }
}
impl InPlay<'_> {
    pub(super) fn base_power_toughness(&self) -> Option<(i32, i32)> {
        let super::Permanent::Creature {
            power: p,
            toughness: t,
            ..
        } = self.card.permanent
        else {
            return None;
        };
        if self.fixed_base_stats.is_some() || self.card.applied_stickers.is_some() {
            let sticker = self
                .card
                .applied_stickers
                .as_deref()
                .and_then(|s| s.stats)
                .map(|(stamp, (p, t))| (stamp, (i32::from(p), i32::from(t))));
            if let Some((stamp, stats)) = self.fixed_base_stats.max(sticker)
                && stamp >= self.layered_base_stamp
            {
                return Some(stats);
            }
        }
        if self.card.defined_stats.is_some() {
            return Some(self.defined_stats_values);
        }
        Some((p.into(), t.into()))
    }
}
impl super::Player<'_> {
    pub(super) fn legend_rule_conflicts(&self) -> Vec<u64> {
        let mut keep: Vec<&super::InPlay> = Vec::new();
        let mut remove = Vec::new();
        for body in self
            .battlefield
            .iter()
            .filter(|b| b.card.legendary && !b.card.display_name().is_empty())
        {
            if let Some(best) = keep
                .iter_mut()
                .find(|b| b.card.display_name() == body.card.display_name())
            {
                let rank = |b: &super::InPlay| {
                    (
                        std::cmp::Reverse(if b.card.zero_ice_token.is_some() {
                            b.ice_counters
                        } else {
                            0
                        }),
                        b.power_toughness().is_none_or(|(power, _)| power != 0),
                        crate::state_evaluator::sacrifice_value(b),
                    )
                };
                let lost = if rank(body) > rank(best) {
                    std::mem::replace(best, body)
                } else {
                    body
                };
                remove.push(lost.id);
            } else {
                keep.push(body);
            }
        }
        remove
    }
}
