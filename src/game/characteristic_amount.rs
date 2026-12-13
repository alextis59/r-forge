use super::{Card, Game, InPlay, Seat, StatCounter, control::Visit, validity};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Amount<'a> {
    value: Value<'a>,
    modifier: Modifier<'a>,
    negative: bool,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Value<'a> {
    Fixed(i32),
    Cards {
        zones: Zones,
        filter: &'a str,
        measure: Measure,
    },
    Domain,
    Devotion(u8),
    ChromaInGraveyard(u8),
    Life,
    StartingLife,
    LifeGained,
    LifeLost,
    Descents,
    HighestOpponentLife,
    LowestOpponentLife,
    LargestOpponentHand,
    LargestOpponentGraveyard,
    HighestOpponentPoison,
    TotalOpponentPoison,
    TotalHandSize,
    Draws,
    SourceColors,
    Experience,
    CommanderCasts,
    SpellsCast,
    InstantsAndSorceriesCast,
    OpponentCount,
    OwnCounters(Counter),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Modifier<'a> {
    None,
    Plus(Value<'a>),
    Minus(Value<'a>),
    SubtractFrom(Value<'a>),
    Times(Value<'a>),
    HalfUp,
    HalfDown,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Measure {
    Count,
    Types,
    Names,
    GreatestNameCount,
    Colors,
    HighestManaValue,
    TotalManaValue,
    DistinctManaValues,
    TotalCounters(Counter),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Counter {
    Stat(StatCounter),
    Age,
    Fade,
    All,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Zones(u8);

impl Zones {
    const BATTLEFIELD: u8 = 1;
    const GRAVEYARD: u8 = 2;
    const HAND: u8 = 4;
    const EXILE: u8 = 8;
    const LIBRARY: u8 = 16;

    fn parse(name: &str) -> Option<Self> {
        if name.is_empty() {
            return Some(Self(Self::BATTLEFIELD));
        }
        name.split(',').try_fold(Self(0), |zones, zone| {
            let bit = match zone {
                "Battlefield" => Self::BATTLEFIELD,
                "Graveyard" => Self::GRAVEYARD,
                "Hand" => Self::HAND,
                "Exile" => Self::EXILE,
                "Library" => Self::LIBRARY,
                _ => return None,
            };
            Some(Self(zones.0 | bit))
        })
    }

    fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
}

impl Counter {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "P1P1" => Self::Stat(StatCounter::Plus),
            "M1M1" => Self::Stat(StatCounter::Minus),
            "TIME" => Self::Stat(StatCounter::Time),
            "STUN" => Self::Stat(StatCounter::Stun),
            "AGE" => Self::Age,
            "FADE" => Self::Fade,
            "ALL" => Self::All,
            other => Self::Stat(StatCounter::mana_counter(other)?),
        })
    }

    pub(super) fn count(self, body: &InPlay) -> i32 {
        i32::from(match self {
            Self::Stat(kind) => body.counter_count(kind),
            Self::Age => body.age_counters,
            Self::Fade => body.fade_counters,
            Self::All => return body.total_counter_count(),
        })
    }
}

fn color_mask(color: &str) -> Option<u8> {
    use crate::mana::Color;
    let color = match color {
        "White" => Color::White,
        "Blue" => Color::Blue,
        "Black" => Color::Black,
        "Red" => Color::Red,
        "Green" => Color::Green,
        _ => return None,
    };
    Some(1 << color as u8)
}

impl<'a> Amount<'a> {
    pub(crate) fn parse(text: &'a str, vars: &HashMap<&str, &'a str>) -> Option<Self> {
        let negative = text.starts_with('-');
        let base = text.strip_prefix(['+', '-']).unwrap_or(text);
        if base.starts_with(['+', '-']) {
            return None;
        }
        Self::expression(base, vars, 0).map(|expression| Self {
            negative,
            ..expression
        })
    }

    fn expression(text: &'a str, vars: &HashMap<&str, &'a str>, depth: u8) -> Option<Self> {
        if depth == 8 {
            return None;
        }
        let text = vars.get(text).copied().unwrap_or(text);
        let (base, operator) = text.split_once('/').unwrap_or((text, "none"));
        let original = match base.strip_prefix("SVar$") {
            Some(name) => Self::expression(vars.get(name)?, vars, depth + 1)?,
            None => Self {
                value: Value::parse(base)?,
                modifier: Modifier::None,
                negative: false,
            },
        };
        if operator == "none" {
            return Some(original);
        }
        if original.modifier != Modifier::None {
            return None;
        }
        let (op, argument) = operator.split_once('.').unwrap_or((operator, ""));
        let operand = || {
            let expr = Self::expression(argument, vars, depth + 1)?;
            (expr.modifier == Modifier::None).then_some(expr.value)
        };
        let modifier = match (op, argument) {
            ("Plus", _) => Modifier::Plus(operand()?),
            ("Minus", _) => Modifier::Minus(operand()?),
            ("NMinus", _) => Modifier::SubtractFrom(operand()?),
            ("Times", _) => Modifier::Times(operand()?),
            ("Twice", "") => Modifier::Times(Value::Fixed(2)),
            ("Thrice", "") => Modifier::Times(Value::Fixed(3)),
            ("Negative", "") => Modifier::Times(Value::Fixed(-1)),
            ("HalfUp", "") => Modifier::HalfUp,
            ("HalfDown", "") => Modifier::HalfDown,
            _ => return None,
        };
        Some(Self {
            modifier,
            ..original
        })
    }

    pub(super) fn evaluate(
        self,
        game: &Game,
        seat: Seat,
        card: &Card,
        body: Option<&InPlay>,
    ) -> i32 {
        self.evaluate_with_sign(game, seat, card, body, false)
    }

    pub(super) fn evaluate_bonus(
        self,
        game: &Game,
        seat: Seat,
        card: &Card,
        body: Option<&InPlay>,
    ) -> i32 {
        self.evaluate_with_sign(game, seat, card, body, true)
    }

    fn evaluate_with_sign(
        self,
        game: &Game,
        seat: Seat,
        card: &Card,
        body: Option<&InPlay>,
        positive_magnitude: bool,
    ) -> i32 {
        let value = |rule: Value| rule.evaluate(game, seat, card, body);
        let base = value(self.value);
        let total = match self.modifier {
            Modifier::None => base,
            Modifier::Plus(other) => base.wrapping_add(value(other)),
            Modifier::Minus(other) => base.wrapping_sub(value(other)),
            Modifier::SubtractFrom(other) => value(other).wrapping_sub(base),
            Modifier::Times(other) => base.wrapping_mul(value(other)),
            Modifier::HalfUp => base / 2 + i32::from(base % 2 > 0),
            Modifier::HalfDown => base.div_euclid(2),
        };
        let total = if positive_magnitude {
            total.max(0)
        } else {
            total
        };
        if self.negative {
            total.wrapping_neg()
        } else {
            total
        }
    }
}

impl<'a> Value<'a> {
    fn parse(text: &'a str) -> Option<Self> {
        if let Ok(value) = text.strip_prefix("Number$").unwrap_or(text).parse() {
            return Some(Self::Fixed(value));
        }
        match text {
            "PlayerCountOpponents$HighestLifeTotal" => return Some(Self::HighestOpponentLife),
            "PlayerCountOpponents$LowestLifeTotal" => return Some(Self::LowestOpponentLife),
            "PlayerCountOpponents$HighestCardsInHand" => return Some(Self::LargestOpponentHand),
            "PlayerCountOpponents$HighestCardsInGraveyard" => {
                return Some(Self::LargestOpponentGraveyard);
            }
            "PlayerCountOpponents$HighestCounters.Poison" => {
                return Some(Self::HighestOpponentPoison);
            }
            "PlayerCountOpponents$Amount" => return Some(Self::OpponentCount),
            _ => (),
        }
        let count = text.strip_prefix("Count$")?;
        if let Some((zones, filter)) = count
            .strip_prefix("MostCardName")
            .and_then(|s| s.split_once(' '))
        {
            return validity::characteristic_filter_supported(filter).then_some(Self::Cards {
                zones: Zones::parse(zones)?,
                filter,
                measure: Measure::GreatestNameCount,
            });
        }
        if let Some((zones, filter)) = count.strip_prefix("Valid").and_then(|s| s.split_once(' ')) {
            let zones = Zones::parse(zones)?;
            let (filter, measure) = filter.split_once('$').unwrap_or((filter, "Amount"));
            if !validity::characteristic_filter_supported(filter) {
                return None;
            }
            let measure = match measure {
                "Amount" => Measure::Count,
                "CardTypes" => Measure::Types,
                "DifferentCardNames" => Measure::Names,
                "Colors" => Measure::Colors,
                "GreatestCardManaCost" => Measure::HighestManaValue,
                "CardManaCost" => Measure::TotalManaValue,
                "DifferentCardManaCost" => Measure::DistinctManaValues,
                counters if zones == Zones(Zones::BATTLEFIELD) => {
                    Measure::TotalCounters(Counter::parse(counters.strip_prefix("CardCounters.")?)?)
                }
                _ => return None,
            };
            return Some(Self::Cards {
                zones,
                filter,
                measure,
            });
        }
        Some(match count {
            "Domain" => Self::Domain,
            "YourLifeTotal" => Self::Life,
            "YourStartingLife" => Self::StartingLife,
            "LifeYouGainedThisTurn" => Self::LifeGained,
            "LifeYouLostThisTurn" => Self::LifeLost,
            "YouDescendedThisTurn" => Self::Descents,
            "NumInAllHands" => Self::TotalHandSize,
            "YouDrewThisTurn" => Self::Draws,
            "CardNumColors" => Self::SourceColors,
            "YourCountersExperience" => Self::Experience,
            "TotalCommanderCastFromCommandZone" => Self::CommanderCasts,
            "ThisTurnCast_Card.YouCtrl" => Self::SpellsCast,
            "ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl"
            | "ThisTurnCast_Sorcery.YouCtrl,Instant.YouCtrl" => Self::InstantsAndSorceriesCast,
            "TotalOppPoisonCounters" => Self::TotalOpponentPoison,
            _ if count.starts_with("DevotionDual.") => {
                let (first, second) = count.strip_prefix("DevotionDual.")?.split_once('.')?;
                Self::Devotion(color_mask(first)? | color_mask(second)?)
            }
            _ if count.starts_with("Devotion.") || count.starts_with("Chroma.") => {
                Self::Devotion(color_mask(count.split_once('.')?.1)?)
            }
            _ if count.starts_with("ChromaInGrave.") => {
                Self::ChromaInGraveyard(color_mask(count.split_once('.')?.1)?)
            }
            other => Self::OwnCounters(Counter::parse(other.strip_prefix("CardCounters.")?)?),
        })
    }

    fn evaluate(self, game: &Game, seat: Seat, source: &Card, body: Option<&InPlay>) -> i32 {
        let p = game.player(seat);
        let size = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        match self {
            Self::Fixed(n) => n,
            Self::Cards {
                zones,
                filter,
                measure,
            } => {
                let source = Visit::from_card(source);
                let cards = game.playing_seats().flat_map(|owner| {
                    let p = game.player(owner);
                    let hidden = [
                        (Zones::GRAVEYARD, &p.graveyard),
                        (Zones::HAND, &p.hand),
                        (Zones::EXILE, &p.exile),
                        (Zones::LIBRARY, &p.library),
                    ]
                    .into_iter()
                    .filter(|(bit, _)| zones.has(*bit))
                    .flat_map(|(_, cards)| cards)
                    .filter(move |card| {
                        validity::zone_card_matches_in_game(game, card, filter, owner, seat, source)
                    })
                    .map(|card| (card, None));
                    let battlefield = p
                        .battlefield
                        .iter()
                        .filter(move |body| {
                            zones.has(Zones::BATTLEFIELD)
                                && validity::battlefield_matches_in_game(
                                    game, body, filter, owner, seat, source,
                                )
                        })
                        .map(|body| (&body.card, Some(body)));
                    battlefield.chain(hidden)
                });
                match measure {
                    Measure::Count => size(cards.count()),
                    Measure::Types => {
                        super::GraveyardCount::distinct_types(cards.map(|(c, _)| c)) as i32
                    }
                    Measure::Names => {
                        let mut names: Vec<&Card> = Vec::new();
                        for (card, _) in cards {
                            if !card.display_name().is_empty()
                                && !card.face_down
                                && !names.iter().any(|other| card.shares_name_with(other))
                            {
                                names.push(card);
                            }
                        }
                        size(names.len())
                    }
                    Measure::GreatestNameCount => {
                        let mut counts = HashMap::<_, usize>::new();
                        for (card, _) in cards {
                            *counts.entry(card.display_name()).or_default() += 1;
                        }
                        size(counts.into_values().max().unwrap_or(0))
                    }
                    Measure::Colors => {
                        cards.fold(0, |mask, (c, _)| mask | c.colors).count_ones() as i32
                    }
                    Measure::HighestManaValue => cards
                        .map(|(c, _)| c.printed_mana_value() as i32)
                        .max()
                        .unwrap_or(0),
                    Measure::TotalManaValue => cards
                        .map(|(c, _)| c.printed_mana_value() as i32)
                        .fold(0, i32::wrapping_add),
                    Measure::DistinctManaValues => size(
                        cards
                            .map(|(c, _)| c.printed_mana_value())
                            .collect::<std::collections::BTreeSet<_>>()
                            .len(),
                    ),
                    Measure::TotalCounters(counter) => cards
                        .filter_map(|(_, body)| body)
                        .map(|body| counter.count(body))
                        .fold(0, i32::wrapping_add),
                }
            }
            Self::Domain => (p.landwalk_qualities() & 31).count_ones() as i32,
            Self::Devotion(mask) => p.devotion_to(mask) as i32,
            Self::ChromaInGraveyard(mask) => p
                .graveyard
                .iter()
                .map(|c| c.cost.devotion_to(mask) as i32)
                .fold(0, i32::wrapping_add),
            Self::Life => p.life,
            Self::StartingLife => p.starting_life,
            Self::LifeGained => p.life_gained_this_turn.min(i32::MAX as u32) as i32,
            Self::LifeLost => p.life_lost_this_turn.min(i32::MAX as u32) as i32,
            Self::Descents => p.descended_this_turn.min(i32::MAX as u32) as i32,
            Self::HighestOpponentLife => game
                .opponents(seat)
                .map(|other| game.player(other).life)
                .max()
                .unwrap_or(0),
            Self::LowestOpponentLife => game
                .opponents(seat)
                .map(|other| game.player(other).life)
                .min()
                .unwrap_or(0),
            Self::LargestOpponentHand => size(
                game.opponents(seat)
                    .map(|other| game.player(other).hand.len())
                    .max()
                    .unwrap_or(0),
            ),
            Self::TotalHandSize => size(
                game.playing_seats()
                    .map(|other| game.player(other).hand.len())
                    .sum(),
            ),
            Self::Draws => i32::try_from(p.draws_this_turn).unwrap_or(i32::MAX),
            Self::LargestOpponentGraveyard => size(
                game.opponents(seat)
                    .map(|other| game.player(other).graveyard.len())
                    .max()
                    .unwrap_or(0),
            ),
            Self::HighestOpponentPoison => i32::from(
                game.opponents(seat)
                    .map(|other| game.player(other).poison)
                    .max()
                    .unwrap_or(0),
            ),
            Self::TotalOpponentPoison => game
                .opponents(seat)
                .map(|other| i32::from(game.player(other).poison))
                .sum(),
            Self::SourceColors => source.colors.count_ones() as i32,
            Self::Experience => i32::from(p.experience),
            Self::CommanderCasts => p.commanders.iter().map(|c| c.command_casts as i32).sum(),
            Self::SpellsCast => p.cast_counts.all as i32,
            Self::InstantsAndSorceriesCast => p.cast_counts.instant_or_sorcery as i32,
            Self::OpponentCount => size(game.opponents(seat).count()),
            Self::OwnCounters(counter) => body.map_or(0, |body| counter.count(body)),
        }
    }
}
