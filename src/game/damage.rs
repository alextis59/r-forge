//! Apply the unprevented part of a damage event. Shields expire in the cleanup step.
mod choice;
mod continuous;
pub(super) use continuous::TurnRestrictions;
pub use continuous::{LifeFloor, Rules};
mod replacement;
use super::counters::{Counters, Recipient};
use super::{Card, Game, Outcome, Permanent, PlayerResult, Seat, Target};
pub use replacement::{Replacement, SelfDamagePrevention};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CounterChange {
    Add(super::StatCounter),
    RemovePlus,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CounterPrevention {
    pub(crate) change: CounterChange,
    /// None uses the amount of damage in the replaced event.
    pub(crate) fixed_amount: Option<u16>,
    pub(crate) combat: Option<bool>,
    pub(crate) requires_plus_counter: bool,
    pub(crate) even_if_unpreventable: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DamageMultiplier {
    pub(crate) controller_only: bool,
    pub(crate) requires_plus_counter: bool,
    pub(crate) opposing_target: bool,
    pub(crate) factor: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CountedPlayerDamage<'a> {
    pub(crate) filter: &'a str,
    pub(crate) multiplier: u16,
    pub(crate) opponents_only: bool,
    pub(crate) price_of_progress_ai: bool,
}

impl CountedPlayerDamage<'_> {
    pub(crate) fn amount_for(self, game: &Game, seat: Seat) -> u16 {
        let count = game
            .player(seat)
            .battlefield
            .iter()
            .filter(|body| {
                super::validity::battlefield_matches_in_game(
                    game,
                    body,
                    self.filter,
                    seat,
                    seat,
                    None,
                )
            })
            .count();
        u16::try_from(count)
            .unwrap_or(u16::MAX)
            .saturating_mul(self.multiplier)
    }

    pub(crate) fn wants_cast(self, game: &Game, caster: Seat) -> bool {
        if !self.price_of_progress_ai {
            return true;
        }
        if game.turn < 10 {
            return false;
        }
        let player = game.player(caster);
        let own_damage = i64::from(self.amount_for(game, caster));
        let own_life = i64::from(player.life);
        if own_damage < own_life
            && player.battlefield.iter().any(|b| {
                crate::ability::svar(b.card.script, "PreferredHandSize")
                    .and_then(|size| size.trim().parse::<usize>().ok())
                    .is_some_and(|size| player.hand.len() > size)
            })
        {
            return true;
        }
        let opponents = game.opponents(caster);
        let min_life = opponents
            .clone()
            .map(|seat| game.player(seat).life)
            .min()
            .unwrap_or(1);
        let mut favorable = true;
        for opponent in opponents {
            let damage = i64::from(self.amount_for(game, opponent));
            if damage == 0 {
                favorable = false;
                continue;
            }
            if damage >= i64::from(game.player(opponent).life) {
                return true;
            }
            let mine = own_damage * i64::from(min_life);
            let theirs = damage * own_life;
            favorable &= mine < theirs || mine == theirs && own_damage <= damage;
        }
        favorable
    }
}
impl Card<'_> {
    pub(crate) fn has_damage_replacement(&self) -> bool {
        self.damage_multiplier.is_some()
            || self.counter_prevention.is_some()
            || self.halves_incoming_damage
            || self.redirects_incoming_damage
            || self.damage_rules.exile_graveyard_for_damage
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DestroyDamageSource {
    Human,
    BattlefieldCreature,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct DamageSource {
    pub(super) identity: super::pact::Source,
    visit: Option<super::control::Visit>,
    pub controller: Seat,
    ability_controller: Seat,
    combat: bool,
    pub colors: u8,
    pub(super) protection_source: super::protection::Source,
    pub(super) artifact: bool,
    pub(super) land: bool,
    infect: bool,
    wither: bool,
    creature_with_plus_counter: bool,
    human: bool,
    battlefield_creature: bool,
    toxic: u16,
    deathtouch: bool,
    destroys_combat_victim: bool,
    combat_draw_both: bool,
    lifelink: bool,
    gain_dealt_damage: bool,
    damage_life_loss_transform: bool,
}

impl DamageSource {
    pub(super) fn visit(self) -> Option<super::control::Visit> {
        self.visit
    }
    pub(super) fn grant_lifelink(&mut self) {
        self.lifelink = true;
    }
    pub(super) fn spell(controller: Seat, card: &Card, id: u64) -> Self {
        Self::new(controller, card, super::pact::Source::Spell(id))
    }
    pub(super) fn card_ability(
        controller: Seat,
        card: &Card,
        id: super::card_identity::CardId,
    ) -> Self {
        Self::new(controller, card, super::pact::Source::CardAbility(id))
    }
    pub(super) fn permanent(controller: Seat, body: &super::InPlay) -> Self {
        let mut source = Self::new(
            controller,
            &body.card,
            super::pact::Source::Permanent {
                controller,
                id: body.id,
            },
        );
        let keywords = body.keywords();
        source.infect = keywords.infect;
        source.wither = keywords.wither;
        source.visit = super::control::Visit::of(body);
        source.battlefield_creature = body.card.has_type("Creature");
        source.creature_with_plus_counter =
            body.plus_one_counters > 0 && body.power_toughness().is_some();
        source.deathtouch = body.has_deathtouch();
        source.lifelink = body.lifelink_instances() > 0;
        source
    }
    pub(super) fn legal_ability_target(self, game: &Game, target: Target) -> bool {
        let source = self.at_resolution(game);
        !game.protected_against(target, source.protection_source)
            && game.damage_target_legal(self.ability_controller, target, source.colors)
    }
    pub(super) fn battlefield_source<'g, 'a>(
        self,
        game: &'g Game<'a>,
    ) -> Option<(Seat, &'g super::InPlay<'a>)> {
        let super::pact::Source::Permanent { controller, id } = self.identity else {
            return None;
        };
        game.permanent_by_ref(super::depths::PermanentRef { controller, id })
            .map(|body| (controller, body))
    }
    pub(super) fn at_resolution(self, game: &Game) -> Self {
        self.battlefield_source(game)
            .map_or(self, |(controller, body)| {
                let mut source = Self::permanent(controller, body);
                source.ability_controller = self.ability_controller;
                source
            })
    }
    fn new(controller: Seat, card: &Card, identity: super::pact::Source) -> Self {
        let protection_source = match identity {
            super::pact::Source::Spell(_) => super::protection::Source::spell(card, card.x_paid),
            super::pact::Source::Permanent { .. } => super::protection::Source::permanent(card),
            _ => super::protection::Source::card_ability(card),
        };
        Self {
            controller,
            ability_controller: controller,
            combat: false,
            identity,
            visit: super::control::Visit::from_card(card),
            colors: card.colors,
            protection_source,
            artifact: card.has_type("Artifact"),
            land: card.is_land(),
            infect: card.keywords.infect,
            gain_dealt_damage: card.gain_dealt_damage,
            damage_life_loss_transform: card.damage_life_loss_transform,
            destroys_combat_victim: card.destroys_combat_victim,
            combat_draw_both: card.combat_draw_both,
            wither: card.keywords.wither,
            creature_with_plus_counter: false,
            human: card.has_type("Human"),
            battlefield_creature: false,
            toxic: card.keywords.toxic,
            deathtouch: card.keywords.deathtouch
                || matches!(
                    card.permanent,
                    Permanent::Creature {
                        deathtouch: true,
                        ..
                    }
                ),
            lifelink: card.keywords.lifelink
                || matches!(card.permanent, Permanent::Creature { lifelink: true, .. }),
        }
    }
}

impl super::StackItem<'_> {
    pub(super) fn damage_source(&self) -> Option<DamageSource> {
        match self {
            Self::PhaseTrigger(pending) => Some(pending.damage_source_record()),
            Self::DiceTrigger(pending) => pending.damage_source(),
            Self::TargetedPermanents(pending) => {
                pending.phase_trigger().map(|t| t.damage_source_record())
            }
            Self::EntryDamage(pending) | Self::EnteringPowerDamage(_, pending) => {
                Some(pending.source)
            }
            Self::TriggeredModes(pending) => Some(pending.source.damage),
            Self::Loyalty(pending) => Some(pending.source),
            Self::SacrificeDrain(pending) => Some(pending.source),
            Self::BoardAbility(pending) => Some(pending.damage),
            Self::TargetTrigger(pending) if pending.deals_damage() => Some(pending.damage),
            Self::DamageReceived(pending) if pending.deals_damage() => Some(pending.damage_source),
            Self::Channel(pending) => Some(pending.damage),
            Self::DamageAttackedWalker(_, _, _, s)
            | Self::DamagePlayer(_, _, s)
            | Self::DamageOpponents(_, _, s)
            | Self::Damage(_, _, s)
            | Self::DamageAll(_, s)
            | Self::DividedCreatureDamage(s, _) => Some(*s),
            _ => None,
        }
    }

    pub(super) fn damage_source_mut(&mut self) -> Option<&mut DamageSource> {
        match self {
            Self::PhaseTrigger(pending) => pending.damage_source_mut(),
            Self::DiceTrigger(pending) => pending.damage_source_mut(),
            Self::TargetedPermanents(pending) => pending
                .phase_trigger_mut()
                .and_then(|t| t.damage_source_mut()),
            Self::EntryDamage(pending) | Self::EnteringPowerDamage(_, pending) => {
                Some(&mut pending.source)
            }
            Self::TriggeredModes(pending) => Some(&mut pending.source.damage),
            Self::TargetedOpponent(pending) => Some(&mut pending.source),
            Self::Loyalty(pending) => Some(&mut pending.source),
            Self::SacrificeDrain(pending) => Some(&mut pending.source),
            Self::BoardAbility(pending) => Some(&mut pending.damage),
            Self::TargetTrigger(pending) if pending.deals_damage() => Some(&mut pending.damage),
            Self::DamageReceived(pending) => Some(&mut pending.damage_source),
            Self::DamageAttackedWalker(_, _, _, s)
            | Self::Prevent(_, _, s)
            | Self::DamagePlayer(_, _, s)
            | Self::DamageOpponents(_, _, s)
            | Self::Damage(_, _, s)
            | Self::DamageAll(_, s)
            | Self::CountedPlayerDamage(_, _, s)
            | Self::DividedCreatureDamage(s, _) => Some(s),
            _ => None,
        }
    }
    pub(super) fn remember_damage_source(&mut self, controller: Seat, departing: &super::InPlay) {
        let Some(source) = self.damage_source_mut() else {
            return;
        };
        if source.identity
            == (super::pact::Source::Permanent {
                controller,
                id: departing.id,
            })
        {
            let ability_controller = source.ability_controller;
            *source = DamageSource::permanent(controller, departing);
            source.ability_controller = ability_controller;
            if let Self::EntryDamage(pending) | Self::EnteringPowerDamage(_, pending) = self {
                pending.last_power = departing.power_toughness().map_or(0, |(p, _)| p);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LifeLossTransform {
    controller: Seat,
    source: super::control::Visit,
    transforms: u64,
    damage: u32,
}

#[derive(Default)]
pub(super) struct DamageCounters {
    prevented_to_players: [u16; Seat::MAX],
    replacements: Vec<(super::depths::PermanentRef, CounterPrevention, u16)>,
    end_after_event: Vec<super::card_identity::CardId>,
    counters: Vec<(Target, u16)>,
    combat_hits_player: [bool; Seat::MAX],
    combat_damage_to_initiative: [u8; Seat::MAX],
    hit_players: u8,
    losses: [bool; Seat::MAX],
    life_triggers: Vec<(super::pact::Source, Seat, u32)>,
    life_loss_transforms: Vec<(LifeLossTransform, usize)>,
    red_sources: Vec<(Seat, super::pact::Source)>,
    received: Vec<super::damage_received::Hit>,
    lifelink: Vec<(super::pact::Source, Seat, u32)>,
    pact_gains: Vec<(Seat, u16)>,
}
impl DamageCounters {
    fn add_gain(
        gains: &mut Vec<(super::pact::Source, Seat, u32)>,
        source: super::pact::Source,
        seat: Seat,
        dealt: u16,
    ) {
        if let Some((_, _, sum)) = gains
            .iter_mut()
            .find(|(id, owner, _)| *id == source && *owner == seat)
        {
            *sum = sum.saturating_add(u32::from(dealt));
        } else {
            gains.push((source, seat, u32::from(dealt)));
        }
    }
    fn add(&mut self, target: Target, n: u16) {
        if n == 0 {
            return;
        }
        if let Some((_, count)) = self
            .counters
            .iter_mut()
            .find(|(recipient, _)| *recipient == target)
        {
            *count = count.saturating_add(n);
        } else {
            self.counters.push((target, n));
        }
    }
    pub(super) fn place(self, game: &mut Game, by_effect: bool) {
        for &holder in game.seats() {
            let controllers = self.combat_damage_to_initiative[holder as usize];
            if controllers != 0 {
                game.queue_initiative_combat(holder, controllers);
            }
        }
        for hit in self.received {
            game.queue_damage_received(hit);
        }
        if !self.red_sources.is_empty() {
            let modifiers = game.source_trigger_modifiers(&[]);
            for (controller, _) in self.red_sources {
                let seat = controller as usize;
                for body in &game.players[seat].battlefield {
                    if body.card.red_damage_counters == 0 {
                        continue;
                    }
                    if let Some(source) = super::control::Visit::of(body) {
                        let event = super::StackItem::PutStatCounters {
                            controller,
                            source,
                            counter: super::StatCounter::Plus,
                            count: body.card.red_damage_counters,
                            optional: false,
                        };
                        let event = super::StackItem::MandatoryTrigger(
                            super::stack::TriggerKey::DamageCounters(source),
                            Box::new(event),
                        );
                        game.pending_triggers[seat].extend(std::iter::repeat_n(
                            event,
                            modifiers.count(controller, body),
                        ));
                    }
                }
            }
        }
        for &seat in game.seats() {
            let amount = self.prevented_to_players[seat as usize];
            if amount > 0 {
                game.pending_triggers[seat as usize].extend(
                    game.players[seat as usize]
                        .battlefield
                        .iter()
                        .filter(|b| b.card.counters_on_prevented_damage)
                        .filter_map(|b| {
                            Some(super::StackItem::PreventionCounters(
                                seat,
                                super::control::Visit::of(b)?,
                                amount,
                            ))
                        }),
                );
            }
        }
        for (reference, rule, damage) in self.replacements {
            let amount = rule.fixed_amount.unwrap_or(damage);
            match rule.change {
                CounterChange::Add(kind) => game.place_stat_counters(
                    reference.controller,
                    reference.controller,
                    reference.id,
                    kind,
                    amount,
                ),
                CounterChange::RemovePlus => {
                    if let Some(b) = game
                        .player_mut(reference.controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == reference.id)
                    {
                        b.plus_one_counters = b.plus_one_counters.saturating_sub(amount);
                    }
                }
            }
        }
        if !self.end_after_event.is_empty() {
            for p in &mut game.players {
                p.command_zone.retain(|c| {
                    c.game_id
                        .is_none_or(|id| !self.end_after_event.contains(&id))
                });
            }
        }
        for &seat in game.seats() {
            if self.combat_hits_player[seat as usize] && game.player(seat).seen_room {
                let count = game
                    .player(seat)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.room.is_some())
                    .flat_map(|b| b.card.open_room_abilities())
                    .filter(|a| matches!(a, super::rooms::Ability::CombatDraw))
                    .count();
                game.pending_triggers[seat as usize]
                    .extend(std::iter::repeat_n(super::StackItem::Draw(seat, 1), count));
            }
            if self.combat_hits_player[seat as usize]
                && game.player(seat).graveyard_has_combat_returns
            {
                for card in &game.players[seat as usize].graveyard {
                    if card.combat_graveyard_return.is_some()
                        && let Some(id) = card.graveyard_id
                    {
                        game.pending_triggers[seat as usize]
                            .push(super::StackItem::CombatGraveyardReturn(seat, id));
                    }
                }
            }
        }
        for (_, seat, n) in self.life_triggers {
            game.pending_triggers[seat as usize].push(super::StackItem::ChangeLife(
                seat,
                i32::try_from(n).unwrap_or(i32::MAX),
            ));
        }
        for (trigger, copies) in self.life_loss_transforms {
            game.pending_triggers[trigger.controller as usize].extend(std::iter::repeat_n(
                super::StackItem::DamageLifeLossTransform(trigger),
                copies,
            ));
        }
        for (target, n) in self.counters {
            match target {
                Target::Player(seat) => game.give_poison(seat, n, by_effect),
                Target::Creature { controller, id } => {
                    let p = game.player(controller);
                    if let Some(i) = p.battlefield.iter().position(|b| b.id == id) {
                        let counts = game.replace_counters(
                            controller,
                            Recipient::Card(&p.battlefield[i].card, Some(id)),
                            Counters {
                                minus: n,
                                ..Default::default()
                            },
                            by_effect,
                        );
                        let body = &mut game.player_mut(controller).battlefield[i];
                        body.minus_one_counters =
                            body.minus_one_counters.saturating_add(counts.minus);
                    }
                }
                _ => unreachable!("damage counters require a player or creature"),
            }
        }
        if self.losses.iter().any(|&loss| loss) {
            game.apply_game_losses(self.losses);
        }
        // A draw replacing part of a damage event follows its other results (CR 121.7).
        let mut draws = Vec::new();
        let gains = self
            .pact_gains
            .into_iter()
            .map(|(seat, n)| (seat, i32::from(n), Some(seat)))
            .chain(
                self.lifelink
                    .into_iter()
                    .map(|(_, seat, n)| (seat, i32::try_from(n).unwrap_or(i32::MAX), None)),
            );
        for (seat, amount, ability_controller) in gains {
            if game.player_result(seat) == Some(PlayerResult::Playing) {
                let life = game.player(seat).life.saturating_add(amount);
                if let Some(count) =
                    game.set_life_with_deferred_draw(seat, life, ability_controller, false)
                {
                    draws.push((seat, count));
                }
            }
        }
        for (seat, count) in draws {
            if game.outcome != Outcome::InProgress {
                break;
            }
            game.draw_many(seat, count);
        }
    }
}

impl Game<'_> {
    /// Apply these battlefield multipliers before the affected player's prevention effects.
    /// Unlisted multipliers apply afterward. The affected player may choose either order.
    pub fn set_multipliers_before_prevention(
        &mut self,
        affected: Seat,
        early: Vec<super::depths::PermanentRef>,
    ) {
        self.set_damage_replacement_order(
            affected,
            early.into_iter().map(Replacement::Permanent).collect(),
        );
    }
    pub(super) fn creature_deals_power_to_others(
        &mut self,
        controller: Seat,
        id: u64,
        turn_up: bool,
    ) {
        if turn_up && self.turn_up_in_effect(super::depths::PermanentRef { controller, id }) {
            self.refresh_characteristics();
            self.refresh_equipment();
        }
        let Some(body) = self
            .player(controller)
            .battlefield
            .iter()
            .find(|b| b.id == id)
        else {
            return;
        };
        let Some((power, _)) = body.power_toughness() else {
            return;
        };
        let source = DamageSource::permanent(controller, body);
        self.damage_group(
            power,
            None,
            Group::OtherCreatures {
                controller,
                id,
                opponents: !turn_up,
            },
            source,
        );
    }

    pub(crate) fn choose_ignition_target(&self, caster: Seat, card: &Card) -> Option<Target> {
        let brawl = card
            .spell
            .contains(&super::Effect::CreatureBrawlsWithAllies);
        let controller = if brawl { caster.opponent() } else { caster };
        let before = crate::duel::position_value(self, caster);
        self.player(controller)
            .battlefield
            .iter()
            .filter(|b| b.targetable_from(caster, controller, card.colors))
            .filter_map(|b| {
                let (power, _) = b.power_toughness()?;
                if power == 0 && !brawl {
                    return None;
                }
                let mut trial = self.clone();
                if brawl {
                    trial.brawl_with_allies(controller, b.id);
                } else {
                    let turn_up = card
                        .spell
                        .contains(&super::Effect::CreatureDealsPowerToOthers { turn_up: true });
                    trial.creature_deals_power_to_others(controller, b.id, turn_up);
                }
                trial.check_losses();
                let score = crate::duel::position_value(&trial, caster);
                (score > before).then_some((score, b.id))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, id)| Target::Creature { controller, id })
    }

    pub(super) fn brawl_with_allies(&mut self, controller: Seat, id: u64) {
        let p = self.player(controller);
        let Some(host) = p.battlefield.iter().find(|b| b.id == id) else {
            return;
        };
        let Some((power, _)) = host.power_toughness() else {
            return;
        };
        let source = DamageSource::permanent(controller, host);
        let others: Vec<_> = p
            .battlefield
            .iter()
            .filter(|b| b.id != id && b.power_toughness().is_some())
            .map(|b| b.id)
            .collect();
        let mut outward = DamageCounters::default();
        for &other in &others {
            self.apply_damage(
                Target::Creature {
                    controller,
                    id: other,
                },
                power,
                true,
                source,
                None,
                &mut outward,
            );
        }
        outward.place(self, true);
        // The second event uses the creatures' new powers. Lethally damaged creatures
        // remain on the battlefield until the spell finishes resolving.
        let mut inward = DamageCounters::default();
        for other in others {
            let Some(b) = self
                .player(controller)
                .battlefield
                .iter()
                .find(|b| b.id == other)
            else {
                continue;
            };
            if let Some((power, _)) = b.power_toughness() {
                self.apply_damage(
                    Target::Creature { controller, id },
                    power,
                    true,
                    DamageSource::permanent(controller, b),
                    None,
                    &mut inward,
                );
            }
        }
        inward.place(self, true);
    }
    pub(super) fn regeneration_can_save_from_damage(
        &self,
        seat: Seat,
        body: &super::InPlay,
        source: DamageSource,
        amount: u16,
        preventable: bool,
        counter_cost: u16,
    ) -> bool {
        let Some((_, toughness)) = body.power_toughness() else {
            return false;
        };
        let target = Target::Creature {
            controller: seat,
            id: body.id,
        };
        let packet = self.damage_packet(target, amount, preventable, source);
        let dealt = packet
            .hits()
            .find(|(t, _)| *t == target)
            .map_or(0, |(_, n)| n);
        if dealt == 0 {
            return false;
        }
        let (marked, toughness) =
            if source.infect || source.wither || self.player(source.controller).damage_withers {
                let placed = self.replace_counters(
                    seat,
                    Recipient::Card(&body.card, Some(body.id)),
                    Counters {
                        minus: dealt,
                        ..Default::default()
                    },
                    true,
                );
                (body.damage, toughness.saturating_sub(placed.minus))
            } else {
                (body.damage.saturating_add(u32::from(dealt)), toughness)
            };
        toughness > counter_cost && (marked >= u32::from(toughness) || source.deathtouch)
    }
    pub(super) fn add_shield(&mut self, target: Target, amount: u16) {
        let shield = match target {
            Target::Player(s) => Some(&mut self.player_mut(s).shield),
            Target::Creature { controller, id } => self
                .player_mut(controller)
                .battlefield
                .iter_mut()
                .find(|b| b.id == id)
                .map(|b| &mut b.shield),
            _ => None,
        };
        if let Some(shield) = shield {
            *shield = shield.saturating_add(u32::from(amount));
        }
    }
    pub(super) fn opponent_damage_this_turn(&self, seat: Seat) -> u32 {
        self.seats()
            .iter()
            .copied()
            .filter(|&opponent| !self.allied(seat, opponent))
            .map(|opponent| self.player(opponent).damage_received_this_turn)
            .fold(0, u32::saturating_add)
    }

    pub(super) fn deal_damage(
        &mut self,
        target: Target,
        amount: u16,
        preventable: bool,
        source: DamageSource,
    ) {
        let mut counters = DamageCounters::default();
        self.apply_damage(target, amount, preventable, source, None, &mut counters);
        counters.place(self, true);
    }

    pub(super) fn deal_damage_restricting_life_gain(
        &mut self,
        controller: Seat,
        target: Target,
        amount: u16,
        source: DamageSource,
    ) {
        let mut counters = DamageCounters::default();
        self.apply_damage(target, amount, true, source, None, &mut counters);
        let hit_players = counters.hit_players;
        counters.place(self, true);
        let from = source.visit().and_then(|visit| {
            let body = visit.last_known(self)?;
            Some(((body.card.name, visit.card_id()), body.card.edition))
        });
        self.add_source_effect(
            controller,
            super::player_effect::PlayerEffect::CannotGainLife {
                players: hit_players,
            },
            from.map(|(origin, _)| origin),
            from.map_or("", |(_, edition)| edition),
        );
        for &seat in self.seats() {
            if hit_players & (1 << seat as u8) != 0 {
                self.player_mut(seat).cannot_gain_life = true;
            }
        }
    }
    pub(super) fn creature_damage_source(&self, target: Target) -> Option<(u16, DamageSource)> {
        let Target::Creature { controller, id } = target else {
            return None;
        };
        let body = self
            .player(controller)
            .battlefield
            .iter()
            .find(|b| b.id == id)?;
        Some((
            body.power_toughness()?.0,
            DamageSource::permanent(controller, body),
        ))
    }
    /// Forge's PowerDmg policy predicts a kill before choosing any optional stickers.
    pub(super) fn can_kill_with_power(&self, attacker: Target, target: Target, pump: i32) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        let Some(body) = self
            .player(controller)
            .battlefield
            .iter()
            .find(|b| b.id == id)
        else {
            return false;
        };
        let Some((_, toughness)) = body.power_toughness() else {
            return false;
        };
        let Some((power, source)) = self.creature_damage_source(attacker) else {
            return false;
        };
        let power = i32::from(power)
            .saturating_add(pump)
            .clamp(0, i32::from(u16::MAX)) as u16;
        if power == 0
            || body.regeneration_shields() > 0
            || body.card.regeneration.is_some()
                && self.clone().activate_regeneration(controller, id).is_ok()
        {
            return false;
        }
        let dealt = self.preview_damage_to(target, power, source);
        let zero_toughness = (source.infect || source.wither) && dealt >= u32::from(toughness);
        dealt > 0
            && (zero_toughness
                || !body.has_indestructible()
                    && (source.deathtouch
                        || body.marked_damage().saturating_add(dealt) >= u32::from(toughness)))
    }

    pub(super) fn preview_damage_to(
        &self,
        target: Target,
        amount: u16,
        source: DamageSource,
    ) -> u32 {
        self.damage_packet(target, amount, true, source)
            .hits()
            .filter(|(recipient, _)| *recipient == target)
            .map(|(_, amount)| u32::from(amount))
            .sum()
    }
    pub(super) fn fight_value(&self, seat: Seat, first: Target, second: Target) -> i64 {
        let before = crate::duel::position_value(self, seat);
        let mut trial = self.clone();
        trial.fight(first, second);
        trial.check_losses();
        crate::duel::position_value(&trial, seat) - before
    }

    pub(super) fn fight(&mut self, first: Target, second: Target) {
        if let (Some((a, source_a)), Some((b, source_b))) = (
            self.creature_damage_source(first),
            self.creature_damage_source(second),
        ) {
            let mut counters = DamageCounters::default();
            self.apply_damage(second, a, true, source_a, None, &mut counters);
            self.apply_damage(first, b, true, source_b, None, &mut counters);
            counters.place(self, true);
        }
    }
    pub(super) fn apply_damage(
        &mut self,
        target: Target,
        amount: u16,
        preventable: bool,
        source: DamageSource,
        combat_source: Option<usize>,
        counters: &mut DamageCounters,
    ) -> u16 {
        let combat = combat_source.is_some();
        let mut source = if combat {
            source
        } else {
            source.at_resolution(self)
        };
        source.combat = combat;
        let packet = self.damage_packet(target, amount, preventable, source);
        self.spend_damage_shields(&packet, source, &mut counters.pact_gains);
        for &(seat, amount) in &packet.graveyard_exiles {
            if !self.exile_graveyard_for_damage(seat, amount) && !self.loss_prevented(seat) {
                counters.losses[seat as usize] = true;
            }
        }
        for (total, n) in counters
            .prevented_to_players
            .iter_mut()
            .zip(packet.prevented_to_players)
        {
            *total = total.saturating_add(n);
        }
        for &(host, rule, n) in &packet.counter_changes {
            if let Some((_, _, total)) = counters
                .replacements
                .iter_mut()
                .find(|(r, effect, _)| *r == host && *effect == rule)
            {
                *total = total.saturating_add(n);
            } else {
                counters.replacements.push((host, rule, n));
            }
        }
        counters.end_after_event.extend(&packet.end_after_event);
        let dealt = packet.hits().fold(0u16, |sum, (target, n)| {
            sum.saturating_add(self.mark_damage(target, n, source, combat_source, counters))
        });
        if dealt > 0
            && source.colors & (1 << crate::mana::Color::Red as u8) != 0
            && self.player(source.controller).seen_red_damage_counters
        {
            let key = (source.controller, source.identity);
            if !counters.red_sources.contains(&key) {
                counters.red_sources.push(key);
            }
        }
        dealt
    }
    fn queue_combat_hit_effects(
        &mut self,
        controller: Seat,
        source_index: usize,
        victim: Seat,
        damage: u16,
        planeswalker: bool,
    ) {
        let body = &self.players[controller as usize].battlefield[source_index];
        let mut hits = body
            .combat_hit_triggers(controller, victim, damage, planeswalker)
            .peekable();
        if hits.peek().is_some() {
            let copies = self.source_trigger_modifiers(&[]).count(controller, body);
            self.pending_triggers[controller as usize]
                .extend(hits.flat_map(|item| std::iter::repeat_n(item, copies)));
        }
    }

    fn mark_damage(
        &mut self,
        target: Target,
        n: u16,
        source: DamageSource,
        combat_source: Option<usize>,
        counters: &mut DamageCounters,
    ) -> u16 {
        let combat = combat_source.is_some();
        if n == 0 {
            return 0;
        }
        let withers = source.wither || self.player(source.controller).damage_withers;
        let dealt = match target {
            Target::Player(seat) => {
                counters.hit_players |= 1 << seat as u8;
                let player = self.player_mut(seat);
                player.damage_received_this_turn = player
                    .damage_received_this_turn
                    .saturating_add(u32::from(n));
                if let super::pact::Source::Permanent { controller, id } = source.identity {
                    let battlefield = &mut self.player_mut(controller).battlefield;
                    let body = match combat_source {
                        Some(i) => battlefield.get_mut(i),
                        None => battlefield.iter_mut().find(|b| b.id == id),
                    };
                    if let Some(b) = body {
                        b.dealt_damage_to[seat as usize] = true;
                    }
                }
                if !source.infect {
                    self.lose_life_from_damage(seat, n);
                }
                if let Some(index) = combat_source {
                    let controller = source.controller;
                    counters.combat_hits_player[controller as usize] = true;
                    if let Some(commander) = self.players[controller as usize].battlefield[index]
                        .card
                        .commander
                    {
                        self.player_mut(seat)
                            .record_commander_damage(commander, u32::from(n));
                    }
                    self.queue_combat_hit_effects(controller, index, seat, n, false);
                    let body = &self.players[controller as usize].battlefield[index];
                    for hit in body.card.on_combat_player_hit.into_iter().chain(
                        body.card
                            .additional_combat_hits
                            .iter()
                            .flat_map(|hits| hits.iter().copied()),
                    ) {
                        self.pending_triggers[controller as usize]
                            .push(super::StackItem::CombatHit(hit, controller, n));
                    }
                    if body.card.has_type("Ninja") {
                        for host in &self.players[controller as usize].battlefield {
                            if let Some(hit) = host.card.on_ninja_player_hit {
                                self.pending_triggers[controller as usize]
                                    .push(super::StackItem::CombatHit(hit, controller, n));
                            }
                        }
                    }
                    let p = &self.players[controller as usize];
                    if p.has_combat_token_trigger {
                        for host in &p.battlefield {
                            let Some(rule) = host.card.combat_tokens else {
                                continue;
                            };
                            let matches =
                                rule.sources
                                    .split(',')
                                    .any(|s| match s.strip_suffix(".YouCtrl") {
                                        Some(kind) => body.card.has_type(kind),
                                        None => host.id == body.id,
                                    });
                            if matches {
                                let trigger = if rule.cast_victims_top_card {
                                    super::StackItem::TokenThenExile {
                                        caster: controller,
                                        victim: seat,
                                        edition: host.card.edition,
                                        source: host.card.game_id.map(|id| (host.card.name, id)),
                                        tokens: rule.effect,
                                        damage: n,
                                    }
                                } else {
                                    super::StackItem::Tokens(
                                        controller,
                                        host.card.edition,
                                        rule.effect,
                                        n,
                                    )
                                };
                                self.pending_triggers[controller as usize].push(trigger);
                            }
                        }
                    }
                }
                if combat && source.combat_draw_both {
                    self.pending_triggers[source.controller as usize]
                        .push(super::StackItem::CombatDraws(source.controller, seat, n));
                }
                if combat && self.monarch() == Some(seat) {
                    self.pending_triggers[seat as usize]
                        .push(super::StackItem::BecomeMonarch(source.controller));
                }
                if combat
                    && self
                        .player(seat)
                        .has_effect(super::player_effect::PlayerEffect::Initiative)
                {
                    counters.combat_damage_to_initiative[seat as usize] |=
                        1 << source.controller as usize;
                }
                let poison = if source.infect { n } else { 0 };
                counters.add(
                    target,
                    poison.saturating_add(if combat { source.toxic } else { 0 }),
                );
                n
            }
            Target::Creature { controller, id } => {
                let Some(b) = self
                    .player_mut(controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| {
                        b.id == id
                            && (b.power_toughness().is_some()
                                || b.is_planeswalker()
                                || b.is_battle())
                    })
                else {
                    return 0;
                };
                let planeswalker = b.is_planeswalker();
                if planeswalker {
                    b.loyalty_counters = b.loyalty_counters.saturating_sub(n);
                }
                let defeated = b.remove_defense(n, controller);
                if !b.card.damage_received.is_empty() {
                    super::damage_received::Hit::record(
                        &mut counters.received,
                        controller,
                        id,
                        n,
                        combat,
                    );
                }
                if b.power_toughness().is_some() {
                    if source.infect || withers {
                        counters.add(target, n);
                    } else {
                        b.damage = b.damage.saturating_add(u32::from(n));
                    }
                    b.lethal_touch |= source.deathtouch;
                    if let Some(hit) = source.visit.zip(super::control::Visit::of(b))
                        && !self.creature_damage_this_turn.contains(&hit)
                    {
                        self.creature_damage_this_turn.push(hit);
                    }
                }
                if let Some(defeated) = defeated {
                    self.queue_battle_defeat(defeated);
                }
                if planeswalker && let Some(index) = combat_source {
                    self.queue_combat_hit_effects(source.controller, index, controller, n, true);
                }
                n
            }
            _ => 0,
        };
        if let Some(hits) = &mut self.observed_damage
            && dealt > 0
        {
            if let Some((_, total)) = hits.iter_mut().find(|(t, _)| *t == target) {
                *total = total.saturating_add(u32::from(dealt));
            } else {
                hits.push((target, u32::from(dealt)));
            }
        }
        if let Target::Player(seat) = target
            && dealt > 0
            && self.player(seat).seen_damage_rules
        {
            let permanent = match source.identity {
                super::pact::Source::Permanent { controller, id } => Some((controller, id)),
                _ => None,
            };
            let triggers = self
                .player(seat)
                .battlefield
                .iter()
                .filter_map(|b| b.card.damage_rules.destroy_damage_source)
                .filter(|rule| match rule {
                    DestroyDamageSource::Human => source.human,
                    // Forge checks the source as it last existed on the battlefield.
                    DestroyDamageSource::BattlefieldCreature => source.battlefield_creature,
                })
                .count();
            let victim = permanent.map_or(Target::None, |(controller, id)| Target::Creature {
                controller,
                id,
            });
            self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                super::StackItem::DestroyDamaged(victim),
                triggers,
            ));
        }
        if combat
            && dealt > 0
            && source.destroys_combat_victim
            && matches!(target, Target::Creature { .. })
        {
            self.pending_triggers[source.controller as usize]
                .push(super::StackItem::DestroyDamaged(target));
        }
        if source.gain_dealt_damage && dealt > 0 {
            DamageCounters::add_gain(
                &mut counters.life_triggers,
                source.identity,
                source.controller,
                dealt,
            );
        }
        if source.damage_life_loss_transform
            && dealt > 0
            && let Some(visit) = source.visit
        {
            if let Some((hit, _)) = counters
                .life_loss_transforms
                .iter_mut()
                .find(|(hit, _)| hit.source == visit)
            {
                hit.damage = hit.damage.saturating_add(u32::from(dealt));
            } else if let Some(reference) = visit.find(self)
                && let Some(body) = self.permanent_by_ref(reference)
                && body.card.damage_life_loss_transform
            {
                let controller = reference.controller;
                counters.life_loss_transforms.push((
                    LifeLossTransform {
                        controller,
                        source: visit,
                        transforms: body.transforms,
                        damage: u32::from(dealt),
                    },
                    self.source_trigger_modifiers(&[]).count(controller, body),
                ));
            }
        }
        if dealt > 0
            && let super::pact::Source::Permanent { controller, id } = source.identity
        {
            let host = super::depths::PermanentRef { controller, id };
            if let Target::Creature { controller, id } = target
                && self.players.iter().any(|p| p.seen_damage_rules)
                && let Some(victim) =
                    self.permanent_by_ref(super::depths::PermanentRef { controller, id })
                && victim.power_toughness().is_some()
                && let Some(visit) = super::control::Visit::of(victim)
            {
                for seat in [Seat::One, Seat::Two] {
                    let copies = self
                        .player(seat)
                        .battlefield
                        .iter()
                        .filter(|b| {
                            b.card.damage_rules.exile_creature_hit_by_equipped
                                && b.equipment_target(seat) == Some(host)
                        })
                        .count();
                    self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                        super::StackItem::ExileDamaged(visit),
                        copies,
                    ));
                }
            }
            for seat in [Seat::One, Seat::Two] {
                if !self.player(seat).has_auras {
                    continue;
                }
                for aura in &self.player(seat).battlefield {
                    if aura.enchanted == Some(host)
                        && aura
                            .card
                            .aura
                            .as_deref()
                            .is_some_and(|a| a.gain_damage_dealt)
                    {
                        DamageCounters::add_gain(
                            &mut counters.life_triggers,
                            super::pact::Source::Permanent {
                                controller: seat,
                                id: aura.id,
                            },
                            seat,
                            dealt,
                        );
                    }
                }
            }
        }
        if source.lifelink && dealt > 0 {
            DamageCounters::add_gain(
                &mut counters.lifelink,
                source.identity,
                source.controller,
                dealt,
            );
        }
        dealt
    }
    pub(super) fn resolve_damage_life_loss_transform(&mut self, trigger: LifeLossTransform) {
        let controller = trigger.controller;
        let loss = i32::try_from(trigger.damage).unwrap_or(i32::MAX);
        self.change_life_from_ability(controller, -loss, controller);
        let player = self.player(controller);
        if player.life > player.starting_life.div_euclid(2) {
            return;
        }
        if let Some(reference) = trigger.source.find(self)
            && let Some(body) = self.players[reference.controller as usize]
                .battlefield
                .iter_mut()
                .find(|body| body.id == reference.id)
        {
            body.set_tapped_by_effect(false, &mut self.events);
            if body.transforms == trigger.transforms {
                self.transform_permanent(reference);
            }
        }
    }

    pub(super) fn damage_all(&mut self, amount: u16, flying: Option<bool>, source: DamageSource) {
        self.damage_group(amount, flying, Group::All, source);
    }

    pub(super) fn damage_counted_players(
        &mut self,
        caster: Seat,
        rule: CountedPlayerDamage<'_>,
        source: DamageSource,
    ) {
        let amounts = Seat::ALL.map(|seat| {
            if self.player_result(seat) != Some(PlayerResult::Playing)
                || rule.opponents_only && self.allied(caster, seat)
            {
                return None;
            }
            Some((seat, rule.amount_for(self, seat)))
        });
        let mut counters = DamageCounters::default();
        for (seat, amount) in amounts
            .into_iter()
            .flatten()
            .filter(|&(_, amount)| amount > 0)
        {
            self.apply_damage(seat.into(), amount, true, source, None, &mut counters);
        }
        counters.place(self, true);
    }
    pub(super) fn damage_each_creature(&mut self, amount: u16, source: DamageSource) {
        self.damage_group(amount, None, Group::Creatures, source);
    }

    /// Forge scores the creatures a damage sweep would kill on each player's board.
    pub(super) fn damage_casualty_value(
        &self,
        controller: Seat,
        amount: u16,
        source: DamageSource,
    ) -> i64 {
        let source = source.at_resolution(self);
        self.player(controller)
            .battlefield
            .iter()
            .filter_map(|body| {
                let (_, toughness) = body.signed_power_toughness()?;
                if body.has_indestructible() {
                    return None;
                }
                let target = Target::Creature {
                    controller,
                    id: body.id,
                };
                let damage: i64 = self
                    .damage_packet(target, amount, true, source)
                    .hits()
                    .filter(|(recipient, _)| *recipient == target)
                    .map(|(_, damage)| i64::from(damage))
                    .sum();
                (damage >= (toughness - i64::from(body.marked_damage())).max(0))
                    .then(|| crate::state_evaluator::creature(body))
                    .flatten()
            })
            .sum()
    }

    pub(super) fn damage_group(
        &mut self,
        amount: u16,
        flying: Option<bool>,
        group: Group,
        source: DamageSource,
    ) {
        let mut counters = DamageCounters::default();
        for &seat in self.seats() {
            if self.player_result(seat) != Some(PlayerResult::Playing) {
                continue;
            }
            if matches!(group, Group::All | Group::Players)
                || matches!(group, Group::Opponents(controller) if !self.allied(controller, seat))
                || matches!(group, Group::OtherCreatures { controller, opponents: true, .. } if controller != seat)
            {
                self.apply_damage(seat.into(), amount, true, source, None, &mut counters);
            }
            if matches!(group, Group::Players | Group::Opponents(_)) {
                continue;
            }
            for i in 0..self.player(seat).battlefield.len() {
                let b = &self.player(seat).battlefield[i];
                if !matches!(group, Group::OtherCreatures { controller,id,.. } if controller == seat && id == b.id)
                    && b.power_toughness().is_some()
                    && flying.is_none_or(|f| f == b.keywords().flying)
                {
                    self.apply_damage(
                        Target::Creature {
                            controller: seat,
                            id: b.id,
                        },
                        amount,
                        true,
                        source,
                        None,
                        &mut counters,
                    );
                }
            }
        }
        counters.place(self, true);
    }
}

#[derive(Clone, Copy)]
pub(super) enum Group {
    Creatures,
    All,
    Players,
    Opponents(Seat),
    OtherCreatures {
        controller: Seat,
        id: u64,
        opponents: bool,
    },
}

impl Card<'_> {
    pub(crate) fn divided_damage(&self) -> Option<u16> {
        self.damage_division().map(|(total, _, _)| total)
    }

    pub(super) fn damage_division(&self) -> Option<(u16, u16, u16)> {
        self.spell.iter().find_map(|e| match e {
            super::Effect::DividedDamage { total, min, max } => Some((*total, *min, *max)),
            _ => None,
        })
    }
}

impl Game<'_> {
    /// Assign damage at announcement. An empty assignment selects zero targets.
    pub fn cast_dividing_damage(
        &mut self,
        seat: Seat,
        source: super::CastFrom,
        shares: &[(Target, u16)],
    ) -> Result<(), &'static str> {
        let first = shares.first().map_or(Target::None, |s| s.0);
        self.commit_cast(
            seat,
            source,
            first,
            super::CastCosts {
                division: Some(shares),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    /// Cast a spell such as Fireball; the number of legal targets at resolution determines each share.
    pub fn cast_evenly_divided_x(
        &mut self,
        seat: Seat,
        source: super::CastFrom,
        x: u16,
        targets: &[Target],
    ) -> Result<(), &'static str> {
        if !source
            .card_in(self, seat)
            .is_some_and(|c| c.spell.contains(&super::Effect::EvenlyDividedX))
        {
            return Err("spell does not divide X evenly");
        }
        let targets: Vec<_> = targets.iter().map(|&t| (t, 1)).collect();
        self.commit_cast(
            seat,
            source,
            targets.first().map_or(Target::None, |t| t.0),
            super::CastCosts {
                x,
                division: Some(&targets),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub(super) fn valid_damage_division(
        &self,
        seat: Seat,
        card: &Card,
        x: u16,
        shares: &[(Target, u16)],
    ) -> bool {
        if shares
            .iter()
            .any(|&(target, _)| self.spell_protection_blocks(target, card, x))
        {
            return false;
        }
        if card.spell.contains(&super::Effect::EvenlyDividedX) {
            return shares.iter().enumerate().all(|(i, &(t, n))| {
                n == 1
                    && self.damage_target_legal(seat, t, card.colors)
                    && !shares[..i].iter().any(|&(old, _)| old == t)
            });
        }
        let Some((total, min, max)) = card.damage_division() else {
            return false;
        };
        (usize::from(min)..=usize::from(max)).contains(&shares.len())
            && (shares.is_empty() || self.damage_shares_legal(seat, card.colors, total, shares))
    }

    pub(super) fn damage_shares_legal(
        &self,
        seat: Seat,
        colors: u8,
        total: u16,
        shares: &[(Target, u16)],
    ) -> bool {
        shares.len() <= usize::from(total)
            && shares.iter().map(|&(_, v)| u32::from(v)).sum::<u32>() == u32::from(total)
            && shares.iter().enumerate().all(|(i, &(target, n))| {
                n > 0
                    && self.damage_target_legal(seat, target, colors)
                    && shares[..i].iter().all(|s| s.0 != target)
            })
    }
}
