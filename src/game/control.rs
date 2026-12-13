//! Control effects follow battlefield objects across changes of controller.
use super::{
    Card, Game, InPlay, Seat, StackItem, Target, card_identity::CardId, depths::PermanentRef,
};
use crate::game::ability_loss::TemporaryKeyword;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Visit(CardId, u64);
impl Visit {
    pub(super) fn from_card(card: &Card) -> Option<Self> {
        Some(Self(card.game_id?, card.zone_changes))
    }

    pub(super) fn of(body: &InPlay) -> Option<Self> {
        Some(Self(body.card.game_id?, body.copyable_card().zone_changes))
    }
    pub(super) fn card_id(self) -> CardId {
        self.0
    }

    pub(super) fn matches_card(self, card: &Card) -> bool {
        Self::from_card(card) == Some(self)
    }
    pub(super) fn last_known<'g, 'a>(self, game: &'g Game<'a>) -> Option<&'g InPlay<'a>> {
        self.last_known_with_controller(game).map(|(_, body)| body)
    }
    pub(super) fn last_known_with_controller<'g, 'a>(
        self,
        game: &'g Game<'a>,
    ) -> Option<(Seat, &'g InPlay<'a>)> {
        self.find(game)
            .and_then(|r| game.permanent_by_ref(r).map(|body| (r.controller, body)))
            .or_else(|| {
                game.left_battlefield_this_turn()
                    .rev()
                    .find(|&(_, b)| Self::of(b) == Some(self))
            })
    }
    pub(super) fn source_colors(self, game: &Game, original: u8) -> u8 {
        self.last_known(game).map_or(original, |b| b.card.colors)
    }
    pub(super) fn find(self, game: &Game) -> Option<PermanentRef> {
        game.seats().iter().copied().find_map(|controller| {
            game.player(controller)
                .battlefield
                .iter()
                .find(|b| {
                    b.card.game_id == Some(self.0) && b.copyable_card().zone_changes == self.1
                })
                .map(|b| PermanentRef {
                    controller,
                    id: b.id,
                })
        })
    }

    pub(super) fn current_including_phased<'g, 'a>(
        self,
        game: &'g Game<'a>,
    ) -> Option<&'g InPlay<'a>> {
        game.seats().iter().find_map(|&seat| {
            game.player(seat)
                .battlefield_including_phased()
                .find(|body| Self::of(body) == Some(self))
        })
    }
}

impl Game<'_> {
    fn transfer_permanent(&mut self, from: PermanentRef, controller: Seat) {
        let old = self.player_mut(from.controller);
        let index = old
            .battlefield
            .iter()
            .position(|b| b.id == from.id)
            .unwrap();
        let mut body = old.battlefield.remove(index);
        for card in std::iter::once(&mut body.card)
            .chain(body.before_land_type.as_deref_mut())
            .chain(body.before_ability_grants.as_deref_mut())
            .chain(body.printed_before_copy.as_deref_mut())
            .chain(body.before_temporary_copy.as_deref_mut())
        {
            card.owner.get_or_insert(from.controller);
            card.sync_hidden_identity();
        }
        if body.attached_to.is_some() {
            body.attached_controller.get_or_insert(from.controller);
        }
        old.mana_reservations
            .retain(|(source, _)| *source != from.id);
        let new = self.player_mut(controller);
        let to = PermanentRef {
            controller,
            id: new.next_permanent,
        };
        new.next_permanent += 1;
        body.id = to.id;
        body.summoning_sick = body.power_toughness().is_some();
        body.entered_since_untap = true;
        body.remove_from_combat();
        new.observe_permanent_abilities(&body.card);
        if body.card.intrinsic_abilities_removed {
            new.observe_permanent_abilities(body.text_characteristics());
        }
        new.seen_graveyard_text |= body.copyable_card().graveyard_text_discard.is_some();
        new.has_granted_exile |= body.prepared.is_some();
        new.has_ability_grants |= body.before_ability_grants.is_some();
        new.battlefield.push(body);
        for &seat in self.seats() {
            let player = self.player_mut(seat);
            player.refresh_granted_haste();
            for permanent in player
                .battlefield
                .iter_mut()
                .chain(player.phased.iter_mut().map(|p| &mut p.body))
            {
                if permanent.attached_to == Some(from.id)
                    && permanent.attached_controller.unwrap_or(seat) == from.controller
                {
                    permanent.attached_controller = Some(to.controller);
                    permanent.attached_to = Some(to.id);
                }
                if permanent.enchanted == Some(from) {
                    permanent.enchanted = Some(to);
                }
            }
        }
        for effect in self
            .players
            .iter_mut()
            .flat_map(|p| &mut p.command_zone)
            .filter_map(|c| c.player_effect.as_mut())
        {
            use super::player_effect::PlayerEffect;
            match effect {
                PlayerEffect::CombatRestriction { target, .. }
                | PlayerEffect::PreventAllDamageTo(target)
                | PlayerEffect::AmassSubtype { target, .. }
                    if *target == from =>
                {
                    *target = to
                }
                PlayerEffect::PhaseUntilLeaves { source, target } => {
                    if *source == from {
                        *source = to;
                    }
                    if *target == from {
                        *target = to;
                    }
                }
                PlayerEffect::SplitDamage(shield) => {
                    if shield.from == from {
                        shield.from = to;
                    }
                    if shield.to == from.target() {
                        shield.to = to.target();
                    }
                }
                _ => {}
            }
        }
        let old_source = super::pact::Source::Permanent {
            controller: from.controller,
            id: from.id,
        };
        for shield in self
            .pacts
            .shields
            .iter_mut()
            .flatten()
            .filter(|s| **s == old_source)
        {
            *shield = super::pact::Source::Permanent {
                controller: to.controller,
                id: to.id,
            };
        }
        for item in self
            .stack
            .iter_mut()
            .chain(self.pending_triggers.iter_mut().flatten())
        {
            item.retarget_after_control_change(from, to);
        }
        self.refresh_reflected_mana();
    }
}

impl StackItem<'_> {
    fn retarget_after_control_change(&mut self, from: PermanentRef, to: PermanentRef) {
        use super::pact::Source::Permanent;
        if let Some(damage) = self.damage_source_mut()
            && damage.identity
                == (Permanent {
                    controller: from.controller,
                    id: from.id,
                })
        {
            damage.identity = Permanent {
                controller: to.controller,
                id: to.id,
            };
        }
        let update = |t: &mut Target| {
            if *t
                == (Target::Creature {
                    controller: from.controller,
                    id: from.id,
                })
            {
                *t = Target::Creature {
                    controller: to.controller,
                    id: to.id,
                };
            }
        };
        match self {
            Self::Spell(s) | Self::CopyOnCast { original: s, .. } => {
                if let Target::Gift { permanent, .. } = &mut s.target
                    && *permanent == from
                {
                    *permanent = to;
                }
                update(&mut s.target);
                for (target, _) in &mut s.division {
                    update(target);
                }
                for mode in &mut s.modes {
                    for (target, _) in &mut mode.targets {
                        update(target);
                    }
                }
                for r in &mut s.permanent_targets {
                    if *r == from {
                        *r = to;
                    }
                }
            }
            Self::EntryDamage(pending) => update(&mut pending.target),
            Self::TriggeredModes(pending) => {
                for mode in pending.choices.iter_mut().flatten() {
                    for (target, _) in &mut mode.targets {
                        update(target);
                    }
                }
            }
            Self::Damage(target, ..) | Self::Prevent(target, ..) | Self::DestroyDamaged(target) => {
                update(target)
            }
            Self::DividedCreatureDamage(_, targets) => {
                for (target, _) in targets {
                    update(target);
                }
            }
            Self::Saddle(r) | Self::Animate(r, _) | Self::Fade(r) | Self::AuraTap(_, r, _)
                if *r == from =>
            {
                *r = to
            }
            Self::SacrificeForCounters { host, .. } if *host == from => *host = to,
            Self::BoardAbility(pending) => {
                if pending.source == from {
                    pending.source = to;
                }
                pending.targets.retarget(from, to);
            }
            Self::Equip { source, target, .. } => {
                if *source == from {
                    *source = to;
                }
                if *target == from {
                    *target = to;
                }
            }
            Self::EntryPump(pending) if pending.target == from => pending.target = to,
            Self::PhaseUntilLeaves { source, target, .. } => {
                if *source == from {
                    *source = to;
                }
                if *target == from {
                    *target = to;
                }
            }
            Self::ModifyStats(s, id, ..)
            | Self::DiscardPump(s, id, ..)
            | Self::PutPlusCounters(s, id, _)
            | Self::Regenerate(s, id)
            | Self::Monstrosity(s, id, _)
                if *s == from.controller && *id == from.id =>
            {
                *s = to.controller;
                *id = to.id;
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Gain<'a> {
    pub(crate) subject: &'a str,
    pub(crate) until_end: bool,
    pub(crate) untap: bool,
    pub(crate) haste: bool,
    pub(crate) pump: Option<Pump>,
    pub(crate) counters: u16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Pump {
    pub(crate) condition: Option<crate::mana::ManaSpentCondition>,
    pub(crate) keywords: super::Keywords,
    pub(crate) power: i32,
    pub(crate) toughness: i32,
}
impl<'a> super::Card<'a> {
    pub(crate) fn control_spell(&self) -> Option<Gain<'a>> {
        self.spell.iter().find_map(|e| {
            if let super::Effect::GainControl(rule) = e {
                Some(*rule)
            } else {
                None
            }
        })
    }
}
impl Gain<'_> {
    pub(crate) fn legal(
        self,
        game: &Game,
        caster: Seat,
        card: &super::Card,
        target: Target,
    ) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        let Some(body) = game.permanent_by_ref(PermanentRef { controller, id }) else {
            return false;
        };
        self.subject.split(',').any(|clause| {
            let (ty, condition) = clause.split_once('.').unwrap_or((clause, ""));
            (ty == "Permanent"
                || if ty == "Creature" {
                    body.power_toughness().is_some()
                } else {
                    body.card.has_type(ty)
                })
                && match condition {
                    "" => true,
                    "OppCtrl" => controller != caster,
                    "cmcLE3" => body.card.printed_mana_value() <= 3,
                    "powerLE2" => body.power_toughness().is_some_and(|(p, _)| p <= 2),
                    "powerLE4" => body.power_toughness().is_some_and(|(p, _)| p <= 4),
                    _ => false,
                }
        }) && body.permanent_targetable_from(caster, controller, card.colors)
    }
    pub(crate) fn ai_target(self, game: &Game, seat: Seat, card: &super::Card) -> Option<Target> {
        let controller = seat.opponent();
        game.player(controller)
            .battlefield
            .iter()
            .filter(|b| {
                self.legal(
                    game,
                    seat,
                    card,
                    Target::Creature {
                        controller,
                        id: b.id,
                    },
                )
            })
            .max_by_key(|b| {
                (
                    crate::state_evaluator::creature(b).unwrap_or_default(),
                    crate::state_evaluator::deploy_value(&b.card),
                )
            })
            .map(|b| Target::Creature {
                controller,
                id: b.id,
            })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Source {
    Spell { controller: Seat, until_end: bool },
    Aura(Visit),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Grant {
    target: Visit,
    source: Source,
}

#[derive(PartialEq, Clone, Debug, Default)]
pub(super) struct Layers {
    // Relative order is the timestamp order. Reattaching an Aura gives it a new timestamp.
    grants: Vec<Grant>,
    original: BTreeMap<Visit, Seat>,
}

// The newest applicable grant wins. For "you control enchanted permanent", follow
// the Aura's own controller. A dependency loop uses the effects' timestamp order.
fn controller_of(
    subject: Visit,
    base: &BTreeMap<Visit, Seat>,
    grants: &[Grant],
    path: &mut Vec<(Visit, usize)>,
) -> Seat {
    if let Some(start) = path.iter().position(|(target, _)| *target == subject) {
        let (_, first) = path[start..].iter().min_by_key(|(_, stamp)| stamp).unwrap();
        let Source::Aura(source) = grants[*first].source else {
            unreachable!()
        };
        return controller_of(source, base, &grants[..*first], &mut Vec::new());
    }
    let Some((stamp, grant)) = grants
        .iter()
        .enumerate()
        .rev()
        .find(|(_, g)| g.target == subject)
    else {
        return base[&subject];
    };
    match grant.source {
        Source::Spell { controller, .. } => controller,
        Source::Aura(source) => {
            path.push((subject, stamp));
            let seat = controller_of(source, base, grants, path);
            path.pop();
            seat
        }
    }
}

impl Game<'_> {
    pub(super) fn gain_control(&mut self, target: PermanentRef, controller: Seat, until_end: bool) {
        let Some(visit) = self.permanent_by_ref(target).and_then(Visit::of) else {
            return;
        };
        self.control
            .original
            .entry(visit)
            .or_insert(target.controller);
        self.control.grants.push(Grant {
            target: visit,
            source: Source::Spell {
                controller,
                until_end,
            },
        });
        self.refresh_control();
    }
    pub(super) fn resolve_control_spell(
        &mut self,
        caster: Seat,
        target: Target,
        rule: Gain,
        spent: crate::mana::SpentMana,
    ) {
        let Target::Creature { controller, id } = target else {
            return;
        };
        let target = PermanentRef { controller, id };
        let Some(visit) = self.permanent_by_ref(target).and_then(Visit::of) else {
            return;
        };
        self.gain_control(target, caster, rule.until_end);
        let Some(current) = visit.find(self) else {
            return;
        };
        let stamp = self.next_effect_timestamp();
        let body = self.players[current.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == current.id)
            .unwrap();
        if rule.untap {
            body.untap(&mut self.events);
        }
        if rule.haste {
            body.grant_until_cleanup(TemporaryKeyword::Haste, stamp);
        }
        if let Some(pump) = rule.pump.filter(|pump| {
            pump.condition
                .is_none_or(|condition| condition.matches(spent))
        }) {
            super::batch_entry::TargetPump {
                keywords: pump.keywords,
                ..Default::default()
            }
            .apply_with_bonus(body, stamp, pump.power, pump.toughness);
        }
        if rule.counters > 0 {
            self.put_plus_counters(caster, current.controller, current.id, rule.counters);
        }
    }
    pub(super) fn expire_control(&mut self) {
        let before = self.control.grants.len();
        self.control.grants.retain(|g| {
            !matches!(
                g.source,
                Source::Spell {
                    until_end: true,
                    ..
                }
            )
        });
        if self.control.grants.len() != before {
            self.refresh_control();
        }
    }
    pub(super) fn expire_control_for(&mut self, seat: Seat) {
        self.control.grants.retain(
            |grant| !matches!(grant.source, Source::Spell { controller, .. } if controller == seat),
        );
        self.refresh_control();
    }

    pub(super) fn refresh_control(&mut self) {
        if self.control.original.is_empty() && !self.players.iter().any(|p| p.seen_control_aura) {
            return;
        }
        let mut layers = std::mem::take(&mut self.control);
        let mut live = BTreeMap::new();
        let mut auras = Vec::new();
        let mut phased = Vec::new();
        for &seat in self.seats() {
            let p = self.player(seat);
            phased.extend(p.phased.iter().filter_map(|p| Visit::of(&p.body)));
            for b in &p.battlefield {
                let Some(visit) = Visit::of(b) else {
                    continue;
                };
                live.insert(
                    visit,
                    PermanentRef {
                        controller: seat,
                        id: b.id,
                    },
                );
                if b.card.aura.as_deref().is_some_and(|a| a.controls_enchanted)
                    && let Some(target) = b.enchanted
                    && let Some(target_visit) = self.permanent_by_ref(target).and_then(Visit::of)
                {
                    layers
                        .original
                        .entry(target_visit)
                        .or_insert(target.controller);
                    auras.push(Grant {
                        target: target_visit,
                        source: Source::Aura(visit),
                    });
                }
            }
        }
        layers.grants.retain(|g| {
            (live.contains_key(&g.target) || phased.contains(&g.target))
                && match g.source {
                    Source::Spell { .. } => true,
                    Source::Aura(a) => phased.contains(&a) || auras.contains(g),
                }
        });
        for &grant in &auras {
            if !layers.grants.contains(&grant) {
                layers.grants.push(grant);
            }
        }
        if !layers.original.is_empty() {
            let active: Vec<_> = layers
                .grants
                .iter()
                .copied()
                .filter(|g| {
                    live.contains_key(&g.target)
                        && match g.source {
                            Source::Spell { .. } => true,
                            Source::Aura(a) => live.contains_key(&a),
                        }
                })
                .collect();
            let base = live
                .iter()
                .map(|(visit, r)| {
                    (
                        *visit,
                        layers.original.get(visit).copied().unwrap_or(r.controller),
                    )
                })
                .collect();
            for &visit in layers.original.keys() {
                if let Some(&from) = live.get(&visit) {
                    let seat = controller_of(visit, &base, &active, &mut Vec::new());
                    if seat != from.controller {
                        self.transfer_permanent(from, seat);
                    }
                }
            }
            layers
                .original
                .retain(|v, _| phased.contains(v) || layers.grants.iter().any(|g| g.target == *v));
        }
        self.control = layers;
    }
}
