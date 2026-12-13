//! Continuous characteristic bonuses from permanents, emblems and graveyard cards.
use super::{
    Card, Game, InPlay, Seat, card_identity::CardId, characteristic_amount::Amount, control::Visit,
    depths::PermanentRef, validity,
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum AffectedColor {
    Any,
    Fixed(u8),
    Chosen,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Grant {
    Flanking,
    ExtraFlanking,
    Indestructible,
    Exalted,
    Haste,
    FirstStrike,
    DoubleStrike,
    Trample,
    Vigilance,
    Lifelink,
    Flying,
    Reach,
    Deathtouch,
    Hexproof,
    Shroud,
    Menace,
    Fear,
    Intimidate,
    Horsemanship,
    Skulk,
    Undying,
    WardOne,
    Shadow,
    Unblockable,
    Defender,
    WardLifeTwo,
    MustAttack,
}

impl Grant {
    const ALL: [Self; 27] = [
        Self::Flanking,
        Self::ExtraFlanking,
        Self::Indestructible,
        Self::Exalted,
        Self::Haste,
        Self::FirstStrike,
        Self::DoubleStrike,
        Self::Trample,
        Self::Vigilance,
        Self::Lifelink,
        Self::Flying,
        Self::Reach,
        Self::Deathtouch,
        Self::Hexproof,
        Self::Shroud,
        Self::Menace,
        Self::Fear,
        Self::Intimidate,
        Self::Horsemanship,
        Self::Skulk,
        Self::Undying,
        Self::WardOne,
        Self::Shadow,
        Self::Unblockable,
        Self::Defender,
        Self::WardLifeTwo,
        Self::MustAttack,
    ];
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub struct Grants {
    flags: u32,
    pub(crate) landwalk: u16,
    pub(crate) protection: u8,
    pub(crate) protection_qualities: u8,
}

impl Grants {
    pub(crate) fn insert(&mut self, grant: Grant) -> bool {
        let already_present = self.contains(grant);
        self.flags |= 1 << grant as u8;
        !already_present
    }

    pub(crate) fn contains(self, grant: Grant) -> bool {
        self.flags & (1 << grant as u8) != 0
    }

    fn iter(self) -> impl Iterator<Item = Grant> {
        let mut flags = self.flags;
        std::iter::from_fn(move || {
            if flags == 0 {
                return None;
            }
            let grant = Grant::ALL[flags.trailing_zeros() as usize];
            flags &= flags - 1;
            Some(grant)
        })
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum AffectedType<'a> {
    FaceDownCreature,
    Single(&'a str),
    ControlledUnion(&'a str),
    NamedEquipment(&'a str),
    ExceptCreatureType(&'a str),
    Filtered(&'a str),
    Source(Option<&'a str>),
    Attachment(AttachmentKind, Option<&'a str>),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum AttachmentKind {
    Enchanted,
    Equipped,
}

impl AffectedType<'_> {
    fn matches(
        self,
        game: &Game,
        body: &InPlay,
        seat: Seat,
        controller: Seat,
        source: Option<Visit>,
        attachment: Option<PermanentRef>,
    ) -> bool {
        let card = &body.card;
        let matches = |filter| {
            validity::battlefield_matches_in_game(game, body, filter, seat, controller, source)
        };
        match self {
            Self::FaceDownCreature => card.face_down && card.has_type("Creature"),
            Self::Single(kind) => card.has_type(kind),
            Self::NamedEquipment(filter) => {
                card.has_type("Equipment")
                    && filter.split(',').any(|term| {
                        term.strip_prefix("Equipment.named")
                            .is_some_and(|name| card.is_named(name))
                    })
            }
            Self::ExceptCreatureType(kind) => card.has_type("Creature") && !card.has_type(kind),
            Self::ControlledUnion(filter) => filter.split(',').any(|term| {
                term.strip_suffix(".YouCtrl")
                    .is_some_and(|kind| card.has_type(kind))
            }),
            Self::Filtered(filter) => matches(filter),
            Self::Source(filter) => {
                source.is_some() && source == Visit::of(body) && filter.is_none_or(matches)
            }
            Self::Attachment(_, filter) => {
                attachment
                    == Some(PermanentRef {
                        controller: seat,
                        id: body.id,
                    })
                    && filter.is_none_or(matches)
            }
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub enum Condition {
    #[default]
    Always,
    EnduringStory,
    PlayerTurn,
    NotPlayerTurn,
    Threshold,
    Metalcraft,
    Hellbent,
    Delirium,
    CityBlessing,
    FatefulHour,
    Monarch,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Presence<'a> {
    pub(crate) zones: PresenceZone,
    pub(crate) filter: &'a str,
    pub(crate) compare: (validity::Comparison, i64),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum PresenceZone {
    Battlefield,
    Graveyard,
    Hand,
    Exile,
}

impl Presence<'_> {
    fn matches(self, game: &Game, controller: Seat, source: Option<Visit>) -> bool {
        let count = game
            .playing_seats()
            .map(|seat| {
                let p = game.player(seat);
                let cards = match self.zones {
                    PresenceZone::Battlefield => {
                        return p
                            .battlefield
                            .iter()
                            .filter(|body| {
                                validity::battlefield_matches_in_game(
                                    game,
                                    body,
                                    self.filter,
                                    seat,
                                    controller,
                                    source,
                                )
                            })
                            .count();
                    }
                    PresenceZone::Graveyard => &p.graveyard,
                    PresenceZone::Hand => &p.hand,
                    PresenceZone::Exile => &p.exile,
                };
                cards
                    .iter()
                    .filter(|card| {
                        validity::zone_card_matches_in_game(
                            game,
                            card,
                            self.filter,
                            seat,
                            controller,
                            source,
                        )
                    })
                    .count()
            })
            .sum::<usize>();
        self.compare
            .0
            .test(count.try_into().unwrap_or(i64::MAX), self.compare.1)
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct ActiveZones {
    pub battlefield: bool,
    pub graveyard: bool,
    pub command: bool,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Anthem<'a> {
    pub zones: ActiveZones,
    pub condition: Condition,
    pub presence: Option<Presence<'a>>,
    pub kind: AffectedType<'a>,
    pub color: AffectedColor,
    pub controller: Option<bool>,
    pub others_only: bool,
    pub tokens_only: bool,
    pub creatures_only: bool,
    pub keywords: Grants,
    pub power: i32,
    pub toughness: i32,
    pub(crate) equipped_subtype: Option<&'static str>,
    pub(crate) computation: Option<Arc<Computation<'a>>>,
}

#[derive(Debug, Default, Clone, Eq, PartialEq)]
pub(crate) struct Computation<'a> {
    pub(crate) power: Option<CalculatedBonus<'a>>,
    pub(crate) toughness: Option<CalculatedBonus<'a>>,
    pub(crate) checks: Vec<Check<'a>>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) struct CalculatedBonus<'a> {
    pub(crate) amount: Amount<'a>,
    pub(crate) per_recipient: bool,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) struct Check<'a> {
    pub(crate) value: Amount<'a>,
    pub(crate) comparison: validity::Comparison,
    pub(crate) threshold: Amount<'a>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
struct ResolvedBonus {
    power: i32,
    toughness: i32,
    keywords: Grants,
}

impl Anthem<'_> {
    fn applies(&self, game: &Game, seat: Seat, source: Option<Visit>) -> bool {
        let player = game.player(seat);
        let active = match self.condition {
            Condition::Always => true,
            Condition::EnduringStory => {
                player.has_effect(super::player_effect::PlayerEffect::EnduringStory)
            }
            Condition::PlayerTurn => game.is_player_turn(seat),
            Condition::NotPlayerTurn => !game.is_player_turn(seat),
            Condition::Threshold => player.graveyard.len() >= 7,
            Condition::Metalcraft => {
                player
                    .battlefield
                    .iter()
                    .filter(|b| b.card.has_type("Artifact"))
                    .take(3)
                    .count()
                    == 3
            }
            Condition::Hellbent => player.hand.is_empty(),
            Condition::Delirium => {
                super::GraveyardCount::distinct_types(player.graveyard.iter()) >= 4
            }
            Condition::CityBlessing => {
                player.has_effect(super::player_effect::PlayerEffect::CityBlessing)
            }
            Condition::FatefulHour => player.life <= 5,
            Condition::Monarch => game.monarch() == Some(seat),
        };
        active
            && self
                .presence
                .is_none_or(|presence| presence.matches(game, seat, source))
    }
}

#[derive(Clone, Debug)]
struct Source<'a> {
    controller: Seat,
    battlefield: Option<PermanentRef>,
    visit: Option<Visit>,
    id: Option<CardId>,
    attachment: Option<PermanentRef>,
    rule: Anthem<'a>,
    color: Option<u8>,
    timestamp: u64,
    grant: ResolvedBonus,
}

impl<'a> Source<'a> {
    fn new(
        controller: Seat,
        card: &Card,
        rule: &Anthem<'a>,
        color: Option<u8>,
        timestamp: u64,
    ) -> Self {
        Self {
            controller,
            battlefield: None,
            visit: Visit::from_card(card),
            id: card.game_id,
            attachment: None,
            rule: rule.clone(),
            color,
            timestamp,
            grant: ResolvedBonus {
                power: rule.power,
                toughness: rule.toughness,
                keywords: rule.keywords,
            },
        }
    }

    fn prepare(&mut self, game: &Game) -> bool {
        let seat = self.controller;
        if !self.rule.applies(game, seat, self.visit) {
            return false;
        }
        let Some(formula) = &self.rule.computation else {
            return true;
        };
        let body = self
            .battlefield
            .and_then(|source| game.permanent_by_ref(source));
        let Some(card) = body
            .map(|b| &b.card)
            .or_else(|| self.id.and_then(|id| game.card_by_id(id)))
        else {
            return false;
        };
        if formula.checks.iter().any(|check| {
            !check.comparison.test(
                i64::from(check.value.evaluate(game, seat, card, body)),
                i64::from(check.threshold.evaluate(game, seat, card, body)),
            )
        }) {
            return false;
        }
        let evaluate = |bonus: CalculatedBonus| bonus.amount.evaluate_bonus(game, seat, card, body);
        if let Some(power) = formula.power.filter(|bonus| !bonus.per_recipient) {
            self.grant.power = evaluate(power);
        }
        if let Some(toughness) = formula.toughness.filter(|bonus| !bonus.per_recipient) {
            self.grant.toughness = if formula.power == Some(toughness) {
                self.grant.power
            } else {
                evaluate(toughness)
            };
        }
        true
    }

    fn for_recipient(&self, game: &Game, seat: Seat, body: &InPlay) -> ResolvedBonus {
        let mut grant = self.grant;
        if let Some(formula) = &self.rule.computation {
            let evaluate = |bonus: CalculatedBonus| {
                bonus
                    .amount
                    .evaluate_bonus(game, seat, &body.card, Some(body))
            };
            if let Some(power) = formula.power.filter(|bonus| bonus.per_recipient) {
                grant.power = evaluate(power);
            }
            if let Some(toughness) = formula.toughness.filter(|bonus| bonus.per_recipient) {
                grant.toughness = if formula.power == Some(toughness) {
                    grant.power
                } else {
                    evaluate(toughness)
                };
            }
        }
        grant
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct PresencePump<'a> {
    pub(crate) kind: &'a str,
    pub(crate) opposing: bool,
    pub(crate) other: bool,
    pub(crate) power: i32,
    pub(crate) toughness: i32,
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub(super) struct Bonus {
    pub power: i32,
    pub toughness: i32,
    pub life_penalty: i32,
    pub flying_at: u64,
    pub protection: u8,
    pub protection_qualities: u8,
    pub deathtouch: bool,
    pub reach: bool,
    pub double_strike: bool,
    pub shadow: bool,
    pub unblockable: bool,
    pub defender: bool,
    pub must_attack: bool,
    pub menace: bool,
    pub fear: bool,
    pub intimidate: bool,
    pub horsemanship: bool,
    pub skulk: bool,
    pub undying: bool,
    pub ward_one: u16,
    pub ward_life_two: u16,
    pub hexproof: u16,
    pub shroud: bool,
    pub indestructible: bool,
    pub haste: bool,
    pub first_strike: bool,
    pub trample: bool,
    pub vigilance: bool,
    pub lifelink: u16,
    pub flanking: u16,
    pub extra_flanking: u16,
    pub exalted: u16,
    pub landwalk: u16,
}

impl Bonus {
    fn apply(&mut self, effect: ResolvedBonus, timestamp: u64, removed_at: u64) {
        self.power = self.power.saturating_add(effect.power);
        self.toughness = self.toughness.saturating_add(effect.toughness);
        self.must_attack |= effect.keywords.contains(Grant::MustAttack);
        if removed_at != 0 && timestamp <= removed_at {
            return;
        }
        self.landwalk |= effect.keywords.landwalk;
        self.protection |= effect.keywords.protection;
        self.protection_qualities |= effect.keywords.protection_qualities;
        for keyword in effect.keywords.iter() {
            match keyword {
                Grant::Indestructible => self.indestructible = true,
                Grant::Flanking => self.flanking = self.flanking.saturating_add(1),
                Grant::ExtraFlanking => self.extra_flanking = self.extra_flanking.saturating_add(1),
                Grant::Exalted => self.exalted = self.exalted.saturating_add(1),
                Grant::Haste => self.haste = true,
                Grant::FirstStrike => self.first_strike = true,
                Grant::DoubleStrike => self.double_strike = true,
                Grant::Trample => self.trample = true,
                Grant::Flying => self.flying_at = self.flying_at.max(timestamp),
                Grant::Reach => self.reach = true,
                Grant::Shadow => self.shadow = true,
                Grant::Unblockable => self.unblockable = true,
                Grant::Defender => self.defender = true,
                Grant::Deathtouch => self.deathtouch = true,
                Grant::Hexproof => self.hexproof = self.hexproof.saturating_add(1),
                Grant::Shroud => self.shroud = true,
                Grant::Menace => self.menace = true,
                Grant::Fear => self.fear = true,
                Grant::Intimidate => self.intimidate = true,
                Grant::Horsemanship => self.horsemanship = true,
                Grant::Skulk => self.skulk = true,
                Grant::WardOne => self.ward_one = self.ward_one.saturating_add(1),
                Grant::WardLifeTwo => self.ward_life_two = self.ward_life_two.saturating_add(1),
                Grant::Undying => self.undying = true,
                Grant::Vigilance => self.vigilance = true,
                Grant::Lifelink => self.lifelink = self.lifelink.saturating_add(1),
                Grant::MustAttack => {}
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) struct Applied {
    source: CardId,
    target: Visit,
    effect: ResolvedBonus,
    timestamp: u64,
}

impl super::Card<'_> {
    pub(super) fn record_graveyard_anthem(
        &self,
        visit: u64,
        timestamps: &mut Vec<(u64, u64)>,
        clock: &mut u64,
    ) -> bool {
        if self.anthems.iter().all(|effect| !effect.zones.graveyard) {
            return false;
        }
        *clock += 1;
        timestamps.push((visit, *clock));
        true
    }
}

impl Game<'_> {
    /// GameCopier undoes an applied layer only when its source maps into the copy.
    /// The copied recipient keeps all other layer entries for this battlefield visit.
    pub(super) fn retain_unmapped_anthem_effects(&mut self) {
        let mut applied = std::mem::take(&mut self.applied_anthems);
        applied.retain(|entry| self.card_by_id(entry.source).is_none());
        self.inherited_anthems.append(&mut applied);
        self.applied_anthems = applied;
    }

    pub(super) fn refresh_anthems(&mut self) {
        if !self.players.iter().any(|p| p.has_anthem_source) {
            return;
        }
        let mut sources = Vec::new();
        let mut applied = std::mem::take(&mut self.applied_anthems);
        applied.clear();
        let mut inherited = std::mem::take(&mut self.inherited_anthems);
        inherited.retain(|entry| {
            self.players.iter().any(|p| {
                p.battlefield_including_phased()
                    .any(|b| Visit::of(b) == Some(entry.target))
            })
        });
        for &seat in self.seats() {
            let player = &mut self.players[seat as usize];
            player
                .graveyard_anthem_visits
                .retain(|&(visit, timestamp)| {
                    let Some(card) = player
                        .graveyard
                        .iter()
                        .find(|c| c.graveyard_id == Some(visit))
                    else {
                        return false;
                    };
                    for effect in card.anthems.iter() {
                        if effect.zones.graveyard {
                            let color = match effect.color {
                                AffectedColor::Fixed(mask) => Some(mask),
                                AffectedColor::Any => None,
                                AffectedColor::Chosen => continue,
                            };
                            sources.push(Source::new(seat, card, effect, color, timestamp));
                        }
                    }
                    true
                });
            for emblem in &player.command_zone {
                let Some(super::player_effect::PlayerEffect::Emblem { timestamp, .. }) =
                    emblem.player_effect
                else {
                    continue;
                };
                sources.extend(
                    emblem
                        .anthems
                        .iter()
                        .filter(|effect| effect.zones.command)
                        .map(|effect| {
                            let color = match effect.color {
                                AffectedColor::Fixed(mask) => Some(mask),
                                _ => None,
                            };
                            Source::new(seat, emblem, effect, color, timestamp)
                        }),
                );
            }
            for b in &mut player.battlefield {
                for effect in b.card.anthems.iter() {
                    if !effect.zones.battlefield {
                        continue;
                    }
                    let color = match effect.color {
                        AffectedColor::Any => None,
                        AffectedColor::Fixed(mask) => Some(mask),
                        AffectedColor::Chosen => match b.entry_choice {
                            Some(super::cast_restriction::Chosen::Color(color)) => {
                                Some(1 << color as u8)
                            }
                            _ => continue,
                        },
                    };
                    let attachment = match effect.kind {
                        AffectedType::Attachment(AttachmentKind::Enchanted, _) => b.enchanted,
                        AffectedType::Attachment(AttachmentKind::Equipped, _)
                            if b.is_equipment() =>
                        {
                            b.equipment_target(seat)
                        }
                        _ => None,
                    };
                    let stamp = if matches!(
                        effect.kind,
                        AffectedType::Attachment(AttachmentKind::Equipped, _)
                    ) {
                        if attachment.is_none() {
                            continue;
                        }
                        &mut b.equipment_attached_at
                    } else {
                        &mut b.effect_timestamp
                    };
                    if effect.keywords != Grants::default() && *stamp == 0 {
                        self.last_effect_timestamp += 1;
                        *stamp = self.last_effect_timestamp;
                    }
                    let mut source = Source::new(seat, &b.card, effect, color, *stamp);
                    source.visit = Visit::of(b);
                    source.battlefield = Some(PermanentRef {
                        controller: seat,
                        id: b.id,
                    });
                    source.attachment = attachment;
                    sources.push(source);
                }
                for (sticker, stamp) in b.active_stickers_with_timestamps() {
                    if let Some(effect) = &sticker.anthem {
                        let mut source = Source::new(seat, &b.card, effect, None, stamp);
                        source.visit = Visit::of(b);
                        source.battlefield = Some(PermanentRef {
                            controller: seat,
                            id: b.id,
                        });
                        sources.push(source);
                    }
                }
            }
        }
        sources.retain_mut(|source| source.prepare(self));
        for &seat in self.seats() {
            let life = self.player(seat).life.max(0);
            let opposing_life = self
                .opponents(seat)
                .map(|other| self.player(other).life)
                .min();
            let p = self.player(seat);
            let color_count = p.permanent_colors().count_ones() as i32;
            let mut type_counts = std::collections::HashMap::new();
            for ty in p
                .battlefield
                .iter()
                .filter_map(|b| b.card.counted_pump_type())
            {
                type_counts.entry(ty).or_insert_with(|| {
                    p.battlefield
                        .iter()
                        .filter(|b| b.card.has_type(ty))
                        .count()
                        .try_into()
                        .unwrap_or(i32::MAX)
                });
            }
            let graveyard_creatures = if p
                .battlefield
                .iter()
                .any(|b| b.card.grows_by_graveyard_creatures)
            {
                p.graveyard
                    .iter()
                    .filter(|c| !c.is_token && c.has_type("Creature"))
                    .count()
                    .try_into()
                    .unwrap_or(i32::MAX)
            } else {
                0
            };
            for index in 0..p.battlefield.len() {
                let body = &self.player(seat).battlefield[index];
                let mut bonus = Bonus::default();
                for rule in body.card.presence_pumps.iter() {
                    let has_kind = |owner| {
                        self.player(owner).battlefield.iter().any(|candidate| {
                            (!rule.other || owner != seat || candidate.id != body.id)
                                && candidate.card.has_type(rule.kind)
                        })
                    };
                    if if rule.opposing {
                        self.opponents(seat).any(has_kind)
                    } else {
                        has_kind(seat)
                    } {
                        bonus.power = bonus.power.saturating_add(rule.power);
                        bonus.toughness = bonus.toughness.saturating_add(rule.toughness);
                    }
                }
                if body.card.grows_by_graveyard_creatures {
                    bonus.power = bonus.power.saturating_add(graveyard_creatures);
                    bonus.toughness = bonus.toughness.saturating_add(graveyard_creatures);
                }
                if body.card.grows_by_controlled_colors {
                    bonus.power = bonus.power.saturating_add(color_count);
                    bonus.toughness = bonus.toughness.saturating_add(color_count);
                }
                if body.card.shrinks_by_controller_life {
                    bonus.life_penalty = life;
                }
                if let Some(count) = body
                    .card
                    .counted_pump_type()
                    .and_then(|ty| type_counts.get(ty))
                {
                    bonus.power = bonus.power.saturating_add(*count);
                    bonus.toughness = bonus.toughness.saturating_add(*count);
                }
                bonus.haste = body
                    .card
                    .haste_if_opponent_life_at_most
                    .is_some_and(|threshold| opposing_life.is_some_and(|life| life <= threshold));
                for entry in &inherited {
                    if Visit::of(body) == Some(entry.target) {
                        bonus.apply(entry.effect, entry.timestamp, body.ability_loss_timestamp());
                    }
                }
                for source in &sources {
                    let owner = source.controller;
                    let effect = &source.rule;
                    if effect.controller.is_some_and(|own| {
                        if own {
                            owner != seat
                        } else {
                            self.allied(owner, seat)
                        }
                    }) || (effect.others_only
                        && source.visit.is_some()
                        && source.visit == Visit::of(body))
                        || (effect.tokens_only && !body.card.is_token)
                        || (effect.creatures_only && body.power_toughness().is_none())
                        || !effect.kind.matches(
                            self,
                            body,
                            seat,
                            owner,
                            source.visit,
                            source.attachment,
                        )
                        || source.color.is_some_and(|mask| {
                            if mask == 0 {
                                body.card.colors != 0
                            } else {
                                body.card.colors & mask == 0
                            }
                        })
                    {
                        continue;
                    }
                    let grant = source.for_recipient(self, seat, body);
                    bonus.apply(grant, source.timestamp, body.ability_loss_timestamp());
                    if let (Some(id), Some(target)) = (source.id, Visit::of(body)) {
                        applied.push(Applied {
                            source: id,
                            target,
                            effect: grant,
                            timestamp: source.timestamp,
                        });
                    }
                }
                self.player_mut(seat).battlefield[index].anthem_bonus = bonus;
            }
        }
        self.applied_anthems = applied;
        self.inherited_anthems = inherited;
    }
}
