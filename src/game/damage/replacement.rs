use super::{DamageSource, Game, Seat, Target};
use crate::game::{
    Destination, card_identity::CardId, depths::PermanentRef, player_effect::PlayerEffect,
    split_damage::Limit,
};

/// The affected player may order simultaneous replacements for a damage event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Replacement {
    Permanent(PermanentRef),
    Shield(Target),
    ShieldCounter(PermanentRef),
    Protection(Target),
    InterventionPact,
    CommandEffect(CardId),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SelfDamagePrevention {
    pub controller_turn: bool,
    pub combat: Option<bool>,
    pub maximum: Option<u16>,
}

#[derive(Clone, Copy)]
enum Change {
    Multiply(u16),
    PreventHalf,
    PreventAllButOne,
    ExileGraveyard,
    Redirect(Target),
    RedirectEvent(CardId, Target),
    Split(CardId, Target, u16),
    Shield(u32),
    ShieldCounter(PermanentRef, bool),
    Protection,
    PreventSourceOnce(CardId),
    Counters(PermanentRef, super::CounterPrevention, bool),
    Pact(Seat),
}
impl Change {
    fn default_order(self) -> u8 {
        match self {
            Self::Pact(_) => 0,
            Self::Protection | Self::PreventSourceOnce(_) | Self::Counters(..) => 1,
            Self::Shield(_) | Self::ShieldCounter(..) => 2,
            Self::Redirect(_) | Self::RedirectEvent(..) | Self::Split(..) => 3,
            Self::PreventHalf | Self::PreventAllButOne => 4,
            Self::ExileGraveyard => 5,
            Self::Multiply(_) => 6,
        }
    }
}

#[derive(Default)]
pub(super) struct Packet {
    pub(super) prevented_to_players: [u16; Seat::MAX],
    pub(super) counter_changes: Vec<(PermanentRef, super::CounterPrevention, u16)>,
    pub(super) graveyard_exiles: Vec<(Seat, u16)>,
    first: Option<(Target, i64)>,
    extra: Vec<(Target, i64)>,
    shields: Vec<(Target, u32)>,
    spent_shield_counters: Vec<PermanentRef>,
    pacts: Vec<(Seat, u16)>,
    splits: Vec<(CardId, u16)>,
    pub(super) end_after_event: Vec<CardId>,
}

impl Packet {
    pub fn hits(&self) -> impl Iterator<Item = (Target, u16)> + '_ {
        self.first
            .into_iter()
            .chain(self.extra.iter().copied())
            .filter_map(|(t, n)| (n > 0).then_some((t, n.clamp(0, i64::from(u16::MAX)) as u16)))
    }
    fn adjust(&mut self, target: Target, delta: i64) {
        if let Some((_, n)) = self
            .first
            .iter_mut()
            .chain(&mut self.extra)
            .find(|(t, _)| *t == target)
        {
            *n += delta;
        } else if self.first.is_none() {
            self.first = Some((target, delta));
        } else {
            self.extra.push((target, delta));
        }
    }
    fn clear(&mut self, target: Target) {
        if let Some((_, n)) = self
            .first
            .iter_mut()
            .chain(&mut self.extra)
            .find(|(t, _)| *t == target)
        {
            *n = 0;
        }
    }
    fn used_split(&self, id: CardId) -> u16 {
        self.splits
            .iter()
            .find(|(key, _)| *key == id)
            .map_or(0, |(_, n)| *n)
    }
}

impl Game<'_> {
    pub fn set_damage_replacement_order(&mut self, affected: Seat, order: Vec<Replacement>) {
        self.player_mut(affected).damage_replacement_order = order;
    }

    /// Prefer these physical cards for mandatory graveyard exile that replaces damage.
    pub fn set_damage_graveyard_exile_order(&mut self, affected: Seat, order: Vec<CardId>) {
        self.player_mut(affected).damage_graveyard_exile_order = order;
    }

    pub(super) fn exile_graveyard_for_damage(&mut self, seat: Seat, amount: u16) -> bool {
        let player = self.player(seat);
        let mut candidates: Vec<_> = player
            .graveyard
            .iter()
            .enumerate()
            .filter(|(_, card)| card.owner.unwrap_or(seat) == seat)
            .collect();
        let count = usize::from(amount);
        if candidates.len() < count {
            return false;
        }
        candidates.sort_by_cached_key(|(_, card)| {
            let rank = card.game_id.and_then(|id| {
                player
                    .damage_graveyard_exile_order
                    .iter()
                    .position(|&pick| pick == id)
            });
            (
                rank.unwrap_or(usize::MAX),
                crate::game::graveyard_keyword::graveyard_exile_priority(card),
            )
        });
        let mut selected: Vec<_> = candidates
            .into_iter()
            .take(count)
            .map(|(index, _)| index)
            .collect();
        selected.sort_unstable_by(|a, b| b.cmp(a));
        let mut moved = 0;
        for index in selected {
            let card = self.player_mut(seat).graveyard.remove(index);
            let id = card.game_id;
            self.move_card(seat, card, Destination::Exile);
            if self
                .player(seat)
                .exile
                .last()
                .is_some_and(|card| card.game_id == id)
            {
                moved += 1;
            }
        }
        moved == count
    }

    fn next_damage_replacement(
        &self,
        target: Target,
        amount: u16,
        preventable: bool,
        source: DamageSource,
        used: &[(Seat, Replacement, u8)],
        packet: &Packet,
    ) -> Option<(Seat, Replacement, Change)> {
        let affected = match target {
            Target::Player(s) | Target::Creature { controller: s, .. } => s,
            _ => return None,
        };
        let p = self.player(affected);
        let preventable = preventable && !p.damage_unpreventable;
        let mut best = None;
        let mut rank = (usize::MAX, u8::MAX);
        let mut consider = |owner: Seat, key: Replacement, change: Change| {
            if used.contains(&(owner, key, change.default_order())) {
                return;
            }
            let next = (
                p.damage_replacement_order
                    .iter()
                    .position(|k| *k == key)
                    .unwrap_or(usize::MAX),
                change.default_order(),
            );
            if next < rank {
                best = Some((owner, key, change));
                rank = next;
            }
        };
        let body = if let Target::Creature { id, .. } = target {
            p.battlefield.iter().find(|b| b.id == id)
        } else {
            None
        };
        if let Some(b) = body
            && b.has_rule_counter_replacement(crate::game::rule_counters::Replacement::Damage)
        {
            let host = PermanentRef {
                controller: affected,
                id: b.id,
            };
            if packet
                .spent_shield_counters
                .iter()
                .filter(|&&r| r == host)
                .count()
                < usize::from(b.shield_counters)
            {
                consider(
                    affected,
                    Replacement::ShieldCounter(host),
                    Change::ShieldCounter(host, preventable),
                );
            }
        }
        if preventable {
            let (shield, protected) = match target {
                Target::Player(_) => {
                    if self.pacts.shields[affected as usize].contains(&source.identity)
                        && !packet.pacts.iter().any(|(s, _)| *s == affected)
                    {
                        consider(
                            affected,
                            Replacement::InterventionPact,
                            Change::Pact(affected),
                        );
                    }
                    (p.shield, p.protected_until_next_turn)
                }
                Target::Creature { .. } => {
                    let body = body?;
                    (
                        body.shield,
                        body.keywords().protects_against(source.protection_source)
                            || body.card.self_damage_prevention.iter().any(|rule| {
                                (!rule.controller_turn || self.is_player_turn(affected))
                                    && rule.combat.is_none_or(|combat| source.combat == combat)
                                    && rule.maximum.is_none_or(|maximum| amount <= maximum)
                            }),
                    )
                }
                _ => return None,
            };
            if protected {
                consider(
                    affected,
                    Replacement::Protection(target),
                    Change::Protection,
                );
            }
            if shield > 0 {
                let spent: u32 = packet
                    .shields
                    .iter()
                    .filter(|(t, _)| *t == target)
                    .map(|(_, n)| *n)
                    .sum();
                if spent < shield {
                    consider(
                        affected,
                        Replacement::Shield(target),
                        Change::Shield(shield - spent),
                    );
                }
            }
        }
        for side in self.seat_order_from(affected) {
            let player = self.player(side);
            if player.has_damage_replacement {
                for b in &player.battlefield {
                    let key = Replacement::Permanent(PermanentRef {
                        controller: side,
                        id: b.id,
                    });
                    if let Some(rule) = b.card.damage_multiplier
                        && (!rule.controller_only || side == source.controller)
                        && (!rule.requires_plus_counter || source.creature_with_plus_counter)
                        && (!rule.opposing_target || side != affected)
                    {
                        consider(side, key, Change::Multiply(rule.factor));
                    }
                    if side == affected {
                        if b.card.damage_rules.exile_graveyard_for_damage
                            && target == Target::Player(side)
                        {
                            consider(side, key, Change::ExileGraveyard);
                        }
                        if let Some(rule) = b.card.counter_prevention
                            && target
                                == (Target::Creature {
                                    controller: side,
                                    id: b.id,
                                })
                            && (preventable || rule.even_if_unpreventable)
                            && (!rule.requires_plus_counter || b.plus_one_counters != 0)
                            && rule.combat.is_none_or(|combat| combat == source.combat)
                        {
                            let host = PermanentRef {
                                controller: side,
                                id: b.id,
                            };
                            consider(side, key, Change::Counters(host, rule, preventable));
                        }
                        if b.card.halves_incoming_damage && preventable {
                            consider(side, key, Change::PreventHalf);
                        }
                        let redirect = Target::Creature {
                            controller: side,
                            id: b.id,
                        };
                        if b.card.redirects_incoming_damage && target != redirect {
                            consider(side, key, Change::Redirect(redirect));
                        }
                    }
                }
            }
            for effect in &player.command_zone {
                if side == affected
                    && target == Target::Player(side)
                    && preventable
                    && let Some(PlayerEffect::PreventSourceOnce(shield)) = effect.player_effect
                    && let Some(id) = effect.game_id
                    && !packet.end_after_event.contains(&id)
                    && shield.prevents(source)
                {
                    consider(
                        side,
                        Replacement::CommandEffect(id),
                        Change::PreventSourceOnce(id),
                    );
                }
                let prevents = match effect.player_effect {
                    Some(PlayerEffect::CombatRestriction {
                        target: protected,
                        prevent_damage: true,
                    }) if source.combat => {
                        target == protected.target()
                            || source.identity
                                == (crate::game::pact::Source::Permanent {
                                    controller: protected.controller,
                                    id: protected.id,
                                })
                    }
                    Some(PlayerEffect::PreventDamageToController) => target == Target::Player(side),
                    Some(PlayerEffect::PreventAllDamageTo(protected)) => {
                        protected.target() == target
                    }
                    Some(PlayerEffect::PreventCombatDamage) => source.combat,
                    Some(PlayerEffect::PreventNonWolfCombatDamage) if source.combat => {
                        matches!(source.identity, crate::game::pact::Source::Permanent { controller, id }
                        if self.permanent_by_ref(PermanentRef { controller, id }).is_some_and(|body| {
                            body.card.has_type("Creature") && !body.card.has_type("Wolf")
                                && !body.card.has_type("Werewolf")
                        }))
                    }
                    _ => false,
                };
                if matches!(
                    effect.player_effect,
                    Some(PlayerEffect::Emblem {
                        prevent_all_but_one: true,
                        ..
                    })
                ) && preventable
                    && side == affected
                    && let Some(id) = effect.game_id
                    && (target == Target::Player(side)
                        || matches!(target, Target::Creature { controller, id } if self.permanent_by_ref(PermanentRef{controller,id}).is_some_and(|b| b.is_planeswalker())))
                {
                    consider(
                        side,
                        Replacement::CommandEffect(id),
                        Change::PreventAllButOne,
                    );
                }
                if prevents
                    && preventable
                    && let Some(id) = effect.game_id
                {
                    consider(side, Replacement::CommandEffect(id), Change::Protection);
                }
                let Some(PlayerEffect::SplitDamage(shield)) = effect.player_effect else {
                    continue;
                };
                if shield.from.target() != target
                    && !(shield.limit == Limit::NextEvent && target == Target::Player(side))
                {
                    continue;
                }
                if let Target::Creature { controller, id } = shield.to
                    && self
                        .permanent_by_ref(PermanentRef { controller, id })
                        .is_none_or(|b| b.power_toughness().is_none())
                {
                    continue;
                }
                let Some(id) = effect.game_id else {
                    continue;
                };
                let change = match shield.limit {
                    Limit::NextEvent => Change::RedirectEvent(id, shield.to),
                    Limit::Points(n) => {
                        let remaining = n.saturating_sub(packet.used_split(id));
                        if remaining == 0 {
                            continue;
                        }
                        Change::Split(id, shield.to, remaining)
                    }
                };
                consider(side, Replacement::CommandEffect(id), change);
            }
        }
        best
    }

    pub(super) fn damage_packet(
        &self,
        target: Target,
        amount: u16,
        preventable: bool,
        source: DamageSource,
    ) -> Packet {
        let mut packet = Packet {
            first: Some((target, i64::from(amount))),
            ..Default::default()
        };
        let mut branch = (target, amount, Vec::new());
        let mut pending = Vec::new();
        loop {
            let (mut recipient, mut n, mut used) = branch;
            while n > 0 {
                let Some((owner, key, change)) =
                    self.next_damage_replacement(recipient, n, preventable, source, &used, &packet)
                else {
                    break;
                };
                used.push((owner, key, change.default_order()));
                let old = n;
                let original = recipient;
                match change {
                    Change::Counters(host, rule, prevent) => {
                        packet.counter_changes.push((host, rule, n));
                        if prevent {
                            n = 0;
                        }
                    }
                    Change::Multiply(factor) => n = n.saturating_mul(factor),
                    Change::PreventHalf => n /= 2,
                    Change::PreventAllButOne => n = n.min(1),
                    Change::ExileGraveyard => {
                        packet.graveyard_exiles.push((owner, n));
                        n = 0;
                    }
                    Change::Redirect(to) => recipient = to,
                    Change::RedirectEvent(id, to) => {
                        packet.end_after_event.push(id);
                        recipient = to;
                    }
                    Change::Split(id, to, remaining) => {
                        let moved = n.min(remaining);
                        if let Some((_, spent)) = packet.splits.iter_mut().find(|(k, _)| *k == id) {
                            *spent += moved;
                        } else {
                            packet.splits.push((id, moved));
                        }
                        if n > moved {
                            // The pinned handler creates fresh replacement parameters for the remainder.
                            // Earlier multipliers can apply again to that part.
                            pending.push((
                                recipient,
                                n - moved,
                                vec![(owner, key, change.default_order())],
                            ));
                        }
                        // Forge's damage table applies an update to the original cell when
                        // a creature redirects part of its own damage back to itself.
                        if to == recipient {
                            packet.adjust(recipient, i64::from(moved) - i64::from(n));
                        } else {
                            if moved == n {
                                packet.clear(recipient);
                            } else {
                                packet.adjust(recipient, -i64::from(moved));
                            }
                            packet.adjust(to, i64::from(moved));
                        }
                        recipient = to;
                        n = moved;
                        continue;
                    }
                    Change::Protection => n = 0,
                    Change::PreventSourceOnce(id) => {
                        packet.end_after_event.push(id);
                        n = 0;
                    }
                    Change::Pact(seat) => {
                        packet.pacts.push((seat, n));
                        n = 0;
                    }
                    Change::Shield(shield) => {
                        let prevented = shield.min(u32::from(n));
                        packet.shields.push((recipient, prevented));
                        n -= prevented as u16;
                    }
                    Change::ShieldCounter(host, prevent) => {
                        packet.spent_shield_counters.push(host);
                        if prevent {
                            n = 0;
                        }
                    }
                }
                if let Target::Player(seat) = original
                    && matches!(
                        change,
                        Change::PreventHalf
                            | Change::Protection
                            | Change::Shield(_)
                            | Change::Pact(_)
                            | Change::PreventAllButOne
                    )
                {
                    let prevented = &mut packet.prevented_to_players[seat as usize];
                    *prevented = prevented.saturating_add(old - n);
                }
                if original != recipient {
                    packet.clear(original);
                    packet.adjust(recipient, i64::from(n));
                } else if n == 0 {
                    packet.clear(original);
                } else {
                    packet.adjust(recipient, i64::from(n) - i64::from(old));
                }
            }
            let Some(next) = pending.pop() else {
                return packet;
            };
            branch = next;
        }
    }

    pub(super) fn spend_damage_shields(
        &mut self,
        packet: &Packet,
        source: DamageSource,
        pact_gains: &mut Vec<(Seat, u16)>,
    ) {
        for &host in &packet.spent_shield_counters {
            if let Some(b) = self
                .player_mut(host.controller)
                .battlefield
                .iter_mut()
                .find(|b| b.id == host.id)
            {
                b.shield_counters = b.shield_counters.saturating_sub(1);
            }
        }
        for &(seat, gain) in &packet.pacts {
            if let Some(i) = self.pacts.shields[seat as usize]
                .iter()
                .position(|s| *s == source.identity)
            {
                self.pacts.shields[seat as usize].remove(i);
                pact_gains.push((seat, gain));
            }
        }
        for &(target, spent) in &packet.shields {
            match target {
                Target::Player(seat) => self.player_mut(seat).shield -= spent,
                Target::Creature { controller, id } => {
                    if let Some(b) = self
                        .player_mut(controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == id)
                    {
                        b.shield -= spent;
                    }
                }
                _ => {}
            }
        }
        if !packet.splits.is_empty() {
            for p in &mut self.players {
                p.command_zone.retain_mut(|c| {
                    if let Some(PlayerEffect::SplitDamage(s)) = &mut c.player_effect
                        && let Limit::Points(remaining) = &mut s.limit
                        && let Some(id) = c.game_id
                    {
                        *remaining -= packet.used_split(id);
                        return *remaining > 0;
                    }
                    true
                });
            }
        }
    }
}
