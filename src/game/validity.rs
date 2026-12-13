//! The parsed part of a Forge card restriction is shared. Its game-dependent result is never cached.
use super::{Card, Game, InPlay, Seat, card_identity::CardId, player_effect::PlayerEffect};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, RwLock};

const CACHE_LIMIT: usize = 8192;
const CARD_TYPES: &[&str] = &[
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
    "Basic",
    "Elite",
    "Host",
    "Legendary",
    "Snow",
    "Ongoing",
    "World",
];

pub(crate) fn type_name(s: &str) -> Option<&'static str> {
    static TYPES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
        include_str!("../../resources/lists/TypeLists.txt")
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with(['[', '#']))
            .map(|s| s.split_once(':').map_or(s, |(one, _)| one))
            .chain(CARD_TYPES.iter().copied())
            .collect()
    });
    if let Some(&known) = TYPES.get(s) {
        return Some(known);
    }
    // hasStringType capitalizes core and supertype names. Creature subtype names also capitalize
    // each hyphen-separated word. The other subtypes use their exact stored spelling.
    if !s.as_bytes().first().is_some_and(u8::is_ascii_lowercase) && !s.contains('-') {
        return None;
    }
    let capitalized = s
        .split('-')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |c| {
                c.to_uppercase().collect::<String>() + chars.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join("-");
    TYPES
        .get(capitalized.as_str())
        .copied()
        .filter(|ty| CARD_TYPES.contains(ty) || super::animation::creature_type(ty))
}

#[derive(Clone, Copy, Debug)]
enum Stat {
    ManaValue,
    Power,
    Toughness,
    Total,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Comparison {
    Lt,
    Le,
    Eq,
    Ne,
    Ge,
    Gt,
}
impl Comparison {
    pub(crate) fn parse(text: &str) -> Option<(Self, i64)> {
        let (op, value) = text.split_at_checked(2)?;
        Some((Self::operator(op)?, value.parse().ok()?))
    }

    pub(crate) fn operator(op: &str) -> Option<Self> {
        Some(match op {
            "LT" => Self::Lt,
            "LE" => Self::Le,
            "EQ" => Self::Eq,
            "NE" => Self::Ne,
            "GE" => Self::Ge,
            "GT" => Self::Gt,
            _ => return None,
        })
    }

    pub(crate) fn test(self, left: i64, right: i64) -> bool {
        match self {
            Self::Lt => left < right,
            Self::Le => left <= right,
            Self::Eq => left == right,
            Self::Ne => left != right,
            Self::Ge => left >= right,
            Self::Gt => left > right,
        }
    }
}
#[derive(Debug)]
struct Limit {
    stat: Stat,
    comparison: Comparison,
    value: i64,
}

impl Limit {
    fn parse(s: &str) -> Option<Self> {
        let (stat, tail) = [
            ("cmc", Stat::ManaValue),
            ("power", Stat::Power),
            ("toughness", Stat::Toughness),
            ("totalPT_", Stat::Total),
        ]
        .into_iter()
        .find_map(|(prefix, stat)| Some((stat, s.strip_prefix(prefix)?)))?;
        let (comparison, value) = Comparison::parse(tail)?;
        Some(Self {
            stat,
            comparison,
            value,
        })
    }

    fn matches(&self, subject: &Subject) -> bool {
        let value = match self.stat {
            Stat::ManaValue if subject.on_stack => i64::from(subject.card.mana_value_on_stack()),
            Stat::ManaValue => i64::from(subject.card.printed_mana_value()),
            stat => {
                let (power, toughness) = subject
                    .body
                    .and_then(InPlay::signed_power_toughness)
                    .or_else(|| {
                        subject
                            .card
                            .base_creature_stats()
                            .map(|(p, t)| (i64::from(p), i64::from(t)))
                    })
                    .unwrap_or_default();
                match stat {
                    Stat::Power => power,
                    Stat::Toughness => toughness,
                    _ => power + toughness,
                }
            }
        };
        self.comparison.test(value, self.value)
    }
}

#[derive(Debug)]
struct Property {
    negated: bool,
    phased_only: bool,
    name: Box<str>,
    limit: Option<Limit>,
    required_name: Option<NameCheck>,
    counters: Option<(super::characteristic_amount::Counter, Comparison, i64)>,
}
impl Property {
    fn parse(text: &str) -> Self {
        let name = text.strip_prefix('!').unwrap_or(text);
        // For unphased subjects Forge passes the entire property, including "phasedOut", through.
        let (phased_only, name) = name
            .strip_prefix("phasedOut")
            .map_or((false, name), |p| (true, p));
        Self {
            negated: text.starts_with('!'),
            phased_only,
            limit: Limit::parse(name),
            required_name: NameCheck::parse(name),
            counters: name.strip_prefix("counters_").and_then(|counter| {
                let (compare, kind) = counter.split_once('_')?;
                let (compare, count) = Comparison::parse(compare)?;
                Some((
                    super::characteristic_amount::Counter::parse(kind)?,
                    compare,
                    count,
                ))
            }),
            name: name.into(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum NameScope {
    YourGraveyard,
    OtherYourBattlefield,
    Graveyard,
    Battlefield,
    NontokenBattlefield,
}

#[derive(Clone, Copy, Debug)]
struct NameCheck {
    scope: NameScope,
    shares: bool,
}

impl NameCheck {
    fn parse(property: &str) -> Option<Self> {
        let (verb, zone) = property.split_once(' ')?;
        let shares = match verb {
            "sharesNameWith" => true,
            "doesNotShareNameWith" => false,
            _ => return None,
        };
        let scope = match (shares, zone) {
            (_, "YourGraveyard") => NameScope::YourGraveyard,
            (false, "OtherYourBattlefield") => NameScope::OtherYourBattlefield,
            (true, "Graveyard") => NameScope::Graveyard,
            (true, "Battlefield") => NameScope::Battlefield,
            (true, "NonToken") => NameScope::NontokenBattlefield,
            _ => return None,
        };
        Some(Self { scope, shares })
    }

    fn matches(self, game: &Game, card: &Card, controller: Seat) -> bool {
        let matches = |other: &Card| other.shares_name_with(card);
        let present = match self.scope {
            NameScope::YourGraveyard => game.player(controller).graveyard.iter().any(matches),
            NameScope::OtherYourBattlefield => {
                let visit = super::control::Visit::from_card(card);
                game.player(controller).battlefield.iter().any(|body| {
                    matches(&body.card)
                        && (visit.is_none() || super::control::Visit::of(body) != visit)
                })
            }
            NameScope::Graveyard => game
                .seats()
                .iter()
                .any(|&seat| game.player(seat).graveyard.iter().any(matches)),
            NameScope::Battlefield | NameScope::NontokenBattlefield => {
                game.seats().iter().any(|&seat| {
                    game.player(seat).battlefield.iter().any(|body| {
                        (!matches!(self.scope, NameScope::NontokenBattlefield)
                            || !body.card.is_token)
                            && matches(&body.card)
                    })
                })
            }
        };
        present == self.shares
    }
}
#[derive(Debug)]
struct Restriction {
    negated: bool,
    kind: Box<str>,
    props: Box<[Property]>,
}

impl Restriction {
    fn parse(text: &str) -> Self {
        let (kind, props) = text
            .split_once('.')
            .map_or((text, None), |(t, p)| (t, Some(p)));
        // Java String.split drops trailing empty fields but splitting the empty string gives [""].
        let props = props
            .into_iter()
            .flat_map(|p| {
                let end = p.trim_end_matches('+');
                end.split('+')
                    .filter(move |_| p.is_empty() || !end.is_empty())
            })
            .map(Property::parse)
            .collect();
        Self {
            negated: kind.starts_with('!'),
            kind: kind.strip_prefix('!').unwrap_or(kind).into(),
            props,
        }
    }

    fn cached(text: &str) -> Arc<Self> {
        static CACHE: LazyLock<RwLock<HashMap<Box<str>, Arc<Restriction>>>> =
            LazyLock::new(Default::default);
        if let Some(parsed) = CACHE.read().unwrap().get(text) {
            return parsed.clone();
        }
        let mut cache = CACHE.write().unwrap();
        if let Some(parsed) = cache.get(text) {
            return parsed.clone();
        }
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        let parsed = Arc::new(Self::parse(text));
        cache.insert(text.into(), parsed.clone());
        parsed
    }
}

struct Subject<'g, 'a> {
    card: &'g Card<'a>,
    body: Option<&'g InPlay<'a>>,
    controller: Seat,
    phased: bool,
    prepared_in_exile: bool,
    on_stack: bool,
    opposition: Option<(bool, bool)>,
    source_visit: Option<super::control::Visit>,
}

impl<'g, 'a> Subject<'g, 'a> {
    fn card(card: &'g Card<'a>, controller: Seat) -> Self {
        Self {
            card,
            body: None,
            controller,
            phased: false,
            prepared_in_exile: false,
            on_stack: false,
            opposition: None,
            source_visit: None,
        }
    }

    fn has_type(&self, name: &str) -> bool {
        type_name(name).is_some_and(|t| self.card.has_type(t))
    }

    fn matches(
        &self,
        restriction: &Restriction,
        controller: Seat,
        source: Option<CardId>,
        game: Option<&Game>,
    ) -> bool {
        let c = self.card;
        if self.prepared_in_exile {
            return restriction.negated;
        }
        let included = match restriction.kind.as_ref() {
            "Spell" => {
                c.has_type("Instant")
                    || c.has_type("Sorcery")
                    || self.body.is_none() && c.has_type("Aura")
            }
            "Permanent" => {
                c.player_effect.is_none() && (self.body.is_some() || c.is_permanent_card())
            }
            "Effect" => c.player_effect.is_some(),
            "Emblem" => matches!(c.player_effect, Some(PlayerEffect::Emblem { .. })),
            "Boon" => c.is_boon,
            "Card" | "card" => c.player_effect.is_none(),
            "Any" => {
                if !["Creature", "Planeswalker", "Battle"]
                    .iter()
                    .any(|ty| c.has_type(ty))
                {
                    return false;
                }
                true
            }
            ty => self.has_type(ty),
        };
        let matched = included
            && restriction.props.iter().all(|p| {
                let value = self.phased == p.phased_only
                    && match (&p.limit, p.required_name) {
                        (Some(limit), _) => limit.matches(self),
                        (_, Some(check)) => {
                            game.is_some_and(|game| check.matches(game, c, controller))
                        }
                        _ => {
                            if let Some((counter, comparison, value)) = p.counters {
                                comparison.test(
                                    self.body.map_or(0, |body| i64::from(counter.count(body))),
                                    value,
                                )
                            } else if p.name.as_ref() == "sharesCreatureTypeWith" {
                                game.and_then(|game| match self.source_visit {
                                    Some(visit) => visit.last_known(game).map(|body| &body.card),
                                    None => game.card_by_id(source?),
                                })
                                .is_some_and(|source| shared_creature_type(c, source))
                            } else if p.name.as_ref()
                                == "sharesCreatureTypeWith Valid Creature.YouCtrl"
                            {
                                game.is_some_and(|game| {
                                    game.player(controller).battlefield.iter().any(|body| {
                                        body.card.has_type("Creature")
                                            && shared_creature_type(c, &body.card)
                                    })
                                })
                            } else if p.name.as_ref() == "Attached" {
                                game.is_some_and(|game| self.attached_to(game, source))
                            } else if matches!(p.name.as_ref(), "ChosenType" | "IsNotChosenType") {
                                let chosen = game.and_then(|game| {
                                    let host = match self.source_visit {
                                        Some(visit) => visit.last_known(game),
                                        None => {
                                            let source = source?;
                                            game.seats().iter().find_map(|&seat| {
                                                game.player(seat)
                                                    .battlefield_including_phased()
                                                    .find(|body| body.card.game_id == Some(source))
                                            })
                                        }
                                    }?;
                                    host.chosen_creature_type()
                                });
                                (p.name.as_ref() == "ChosenType")
                                    == chosen.is_some_and(|ty| self.has_type(ty))
                            } else {
                                self.property(&p.name, controller, source)
                            }
                        }
                    };
                p.negated != value
            });
        matched != restriction.negated
    }

    fn attached_to(&self, game: &Game, source: Option<CardId>) -> bool {
        if let Some(visit) = self.source_visit
            && visit.find(game).is_none()
        {
            return self
                .card
                .game_id
                .is_some_and(|id| game.departed_with_attachment(visit, id));
        }
        let host = self
            .body
            .and_then(|body| {
                body.enchanted
                    .or_else(|| body.equipment_target(self.controller))
            })
            .and_then(|target| game.permanent_by_ref(target));
        host.is_some_and(|host| {
            self.source_visit.map_or_else(
                || source.is_some() && host.card.game_id == source,
                |visit| super::control::Visit::of(host) == Some(visit),
            )
        })
    }

    fn property(&self, p: &str, ctrl: Seat, source: Option<CardId>) -> bool {
        let card = self.card;
        let same = source.is_some() && card.game_id == source;
        match p {
            "Self" => same,
            "Other" => !same,
            "StrictlySelf" | "StrictlyOther" => {
                let same = self.source_visit.map_or(same, |source| {
                    self.body.and_then(super::control::Visit::of) == Some(source)
                });
                (p == "StrictlySelf") == same
            }
            "YouCtrl" => self.controller == ctrl,
            "OppCtrl" => self
                .opposition
                .map_or(self.controller != ctrl, |(opposing, _)| opposing),
            "YouDontCtrl" => self.controller != ctrl,
            "YouOwn" => card.owner.unwrap_or(self.controller) == ctrl,
            "OppOwn" => self.opposition.map_or(
                card.owner.unwrap_or(self.controller) != ctrl,
                |(_, opposing)| opposing,
            ),
            "IsCommander" => card.commander.is_some(),
            "token" => card.is_token,
            "nontoken" => !card.is_token,
            "withModular" => !card.modular.is_empty(),
            property if let Some(kind) = sticker_kind(property) => card
                .stickers()
                .iter()
                .any(|placed| placed.sticker.kind == kind),
            "MonoColor" => card.colors.count_ones() == 1,
            "powerGTbasePower" => self.body.is_some_and(|body| {
                body.signed_power_toughness()
                    .zip(body.base_power_toughness())
                    .is_some_and(|((power, _), (base, _))| power > i64::from(base))
            }),
            "attackedThisTurn" => self.body.is_some_and(|b| b.attacked_this_turn),
            "tapped" => self.body.is_some_and(|b| b.tapped),
            "untapped" => self.body.is_none_or(|b| !b.tapped),
            "faceDown" => card.face_down,
            "attacking" => self.body.is_some_and(InPlay::is_attacking),
            property if let Some((keyword, negated)) = keyword_filter(property) => {
                self.body
                    .map_or(card.keywords, InPlay::keywords)
                    .matches_keyword(keyword)
                    .unwrap_or(false)
                    != negated
            }
            p if p.starts_with("named") => {
                let name = &p[5..];
                !card.face_down
                    && if name.contains([';', '_']) {
                        card.is_named(&name.replace(';', ",").replace('_', " "))
                    } else {
                        card.is_named(name)
                    }
            }
            _ => {
                let name = p.strip_prefix("non").unwrap_or(p);
                let value = match name {
                    "White" | "WhiteSource" => card.colors & 1 != 0,
                    "Blue" | "BlueSource" => card.colors & 2 != 0,
                    "Black" | "BlackSource" => card.colors & 4 != 0,
                    "Red" | "RedSource" => card.colors & 8 != 0,
                    "Green" | "GreenSource" => card.colors & 16 != 0,
                    "Colorless" => card.colors == 0,
                    _ => self.has_type(name),
                };
                p.starts_with("non") != value
            }
        }
    }
}

fn keyword_filter(property: &str) -> Option<(&str, bool)> {
    let (keyword, negated) = property
        .strip_prefix("without")
        .map(|kw| (kw, true))
        .or_else(|| property.strip_prefix("with").map(|kw| (kw, false)))?;
    super::Keywords::default().matches_keyword(keyword)?;
    Some((keyword, negated))
}

/// Library searches validate the expression at card compilation time. Properties depending on
/// a source, an ability or a battlefield object must be implemented by the corresponding search.
pub(crate) fn library_filter_supported(text: &str) -> bool {
    filter_supported(text, FilterContext::Library)
}

pub(crate) fn battlefield_filter_supported(text: &str) -> bool {
    filter_supported(text, FilterContext::Battlefield)
}

pub(crate) fn graveyard_filter_supported(text: &str) -> bool {
    filter_supported(text, FilterContext::Graveyard)
}

pub(crate) fn source_filter_supported(text: &str) -> bool {
    filter_supported(text, FilterContext::Source)
}

/// A characteristic-defining power/toughness effect runs before other power and toughness
/// layers. Keep those later characteristics out of the filters it counts.
pub(crate) fn characteristic_filter_supported(text: &str) -> bool {
    filter_supported(text, FilterContext::Characteristic)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterContext {
    Library,
    Graveyard,
    Battlefield,
    Source,
    Characteristic,
}

fn filter_supported(text: &str, context: FilterContext) -> bool {
    let battlefield = !matches!(context, FilterContext::Library | FilterContext::Graveyard);
    let has_controller = battlefield || context == FilterContext::Graveyard;
    let source = context == FilterContext::Source;
    text.split(',').all(|clause| {
        let r = Restriction::cached(clause);
        let kind = r.kind.as_ref();
        (matches!(kind, "Card" | "card" | "Spell" | "Permanent" | "Any")
            || source && matches!(kind, "Emblem" | "Effect")
            || type_name(kind).is_some())
            && r.props.iter().all(|p| {
                if p.phased_only {
                    return false;
                }
                if let Some(limit) = &p.limit {
                    return matches!(limit.stat, Stat::ManaValue)
                        || kind == "Creature"
                            && !r.negated
                            && battlefield
                            && context != FilterContext::Characteristic;
                }
                if p.required_name.is_some() {
                    return context == FilterContext::Battlefield;
                }
                if p.counters.is_some() {
                    return battlefield;
                }
                let p = p.name.as_ref();
                let name = p.strip_prefix("non").unwrap_or(p);
                type_name(name).is_some()
                    || p.strip_prefix("named").is_some_and(|name| !name.is_empty())
                    || matches!(
                        name,
                        "White" | "Blue" | "Black" | "Red" | "Green" | "Colorless"
                    )
                    || (context != FilterContext::Characteristic && keyword_filter(p).is_some())
                    || p == "MonoColor"
                    || sticker_kind(p).is_some()
                    || has_controller
                        && matches!(
                            p,
                            "YouCtrl"
                                | "OppCtrl"
                                | "YouDontCtrl"
                                | "YouOwn"
                                | "OppOwn"
                                | "Self"
                                | "Other"
                                | "StrictlySelf"
                                | "StrictlyOther"
                                | "IsCommander"
                        )
                    || context == FilterContext::Battlefield && p == "powerGTbasePower"
                    || battlefield
                        && !source
                        && matches!(p, "Attached" | "ChosenType" | "IsNotChosenType")
                    || source
                        && matches!(
                            name,
                            "WhiteSource"
                                | "BlueSource"
                                | "BlackSource"
                                | "RedSource"
                                | "GreenSource"
                        )
                    || battlefield
                        && matches!(
                            p,
                            "tapped"
                                | "untapped"
                                | "faceDown"
                                | "attacking"
                                | "token"
                                | "nontoken"
                                | "withModular"
                                | "attackedThisTurn"
                                | "sharesCreatureTypeWith"
                        )
            })
    })
}

fn sticker_kind(property: &str) -> Option<crate::sticker::Kind> {
    crate::sticker::Kind::parse(property.strip_prefix("stickeredWith ")?)
}

pub(super) fn shared_creature_type(first: &Card, second: &Card) -> bool {
    let has_creature_types = |card: &Card| card.has_type("Creature") || card.has_type("Kindred");
    if !has_creature_types(first) || !has_creature_types(second) {
        return false;
    }
    let has_shared_printed_type = |from: &Card, other: &Card| {
        from.current_types()
            .split_whitespace()
            .any(|name| super::animation::creature_type(name) && other.has_type(name))
            || from.has_type("Time Lord") && other.has_type("Time Lord")
    };
    first.all_creature_types && second.all_creature_types
        || has_shared_printed_type(first, second)
        || has_shared_printed_type(second, first)
}

pub(super) fn zone_card_matches_in_game(
    game: &Game,
    card: &Card,
    text: &str,
    zone_holder: Seat,
    chooser: Seat,
    source: Option<super::control::Visit>,
) -> bool {
    let subject = Subject {
        source_visit: source,
        opposition: Some((
            !game.allied(chooser, zone_holder),
            !game.allied(chooser, card.owner.unwrap_or(zone_holder)),
        )),
        ..Subject::card(card, zone_holder)
    };
    text.split(',').any(|r| {
        subject.matches(
            &Restriction::cached(r),
            chooser,
            source.map(super::control::Visit::card_id),
            Some(game),
        )
    })
}

pub(crate) fn library_card_matches(card: &Card, text: &str) -> bool {
    let owner = card.owner.unwrap_or(Seat::One);
    let subject = Subject::card(card, owner);
    text.split(',')
        .any(|r| subject.matches(&Restriction::cached(r), owner, None, None))
}

pub(super) fn controlled_permanent_matches(
    body: &InPlay,
    restriction: &str,
    source: Option<CardId>,
) -> bool {
    let controller = Seat::One;
    let subject = Subject {
        body: Some(body),
        ..Subject::card(&body.card, controller)
    };
    restriction
        .split(',')
        .any(|r| subject.matches(&Restriction::cached(r), controller, source, None))
}

pub(super) fn battlefield_card_matches(
    game: &Game,
    body: &InPlay,
    text: &str,
    controller: Seat,
    caster: Seat,
    source: Option<CardId>,
) -> bool {
    let subject = Subject {
        body: Some(body),
        ..Subject::card(&body.card, controller)
    };
    text.split(',')
        .any(|r| subject.matches(&Restriction::cached(r), caster, source, Some(game)))
}

pub(super) fn battlefield_matches_in_game(
    game: &Game,
    body: &InPlay,
    text: &str,
    controller: Seat,
    chooser: Seat,
    source: Option<super::control::Visit>,
) -> bool {
    let subject = Subject {
        body: Some(body),
        source_visit: source,
        opposition: Some((
            !game.allied(chooser, controller),
            !game.allied(chooser, body.card.owner.unwrap_or(controller)),
        )),
        ..Subject::card(&body.card, controller)
    };
    text.split(',').any(|r| {
        subject.matches(
            &Restriction::cached(r),
            chooser,
            source.map(super::control::Visit::card_id),
            Some(game),
        )
    })
}

pub(super) fn source_card_matches(
    card: &Card,
    body: Option<&InPlay>,
    on_stack: bool,
    text: &str,
    controller: Seat,
    chooser: Seat,
    source: CardId,
) -> bool {
    let subject = Subject {
        body,
        on_stack,
        ..Subject::card(card, controller)
    };
    text.split(',')
        .any(|r| subject.matches(&Restriction::cached(r), chooser, Some(source), None))
}

impl<'a> Game<'a> {
    /// Evaluate one inclusive card type and its '+' properties against the current game object.
    pub fn card_is_valid(
        &self,
        subject: CardId,
        text: &str,
        controller: Seat,
        source: CardId,
    ) -> bool {
        for &seat in self.seats() {
            let p = self.player(seat);
            let matches_id = |card: &Card| card.game_id == Some(subject);
            let found = if let Some((b, phased)) = p
                .battlefield
                .iter()
                .map(|b| (b, false))
                .chain(p.phased.iter().map(|p| (&p.body, true)))
                .find(|(b, _)| matches_id(&b.card))
            {
                Some(Subject {
                    body: Some(b),
                    phased,
                    ..Subject::card(&b.card, seat)
                })
            } else if let Some(card) = p.exile.iter().find(|c| matches_id(c)) {
                let prepared_in_exile = card.is_castable_copy
                    && card.exile_id.is_some_and(|id| {
                        p.command_zone.iter().any(|effect| {
                            effect.player_effect
                                == Some(PlayerEffect::PreparedSpell { exile_id: id })
                        })
                    });
                Some(Subject {
                    prepared_in_exile,
                    ..Subject::card(card, seat)
                })
            } else {
                p.hand
                    .iter()
                    .chain(&p.graveyard)
                    .chain(&p.library)
                    .chain(&p.command_zone)
                    .find(|c| matches_id(c))
                    .map(|c| Subject::card(c, seat))
                    .or_else(|| {
                        self.stack_cards_of(seat)
                            .find(|c| matches_id(c))
                            .map(|c| Subject {
                                on_stack: true,
                                ..Subject::card(c, seat)
                            })
                    })
            };
            if let Some(card) = found {
                return card.matches(
                    &Restriction::cached(text),
                    controller,
                    Some(source),
                    Some(self),
                );
            }
        }
        false
    }
}
