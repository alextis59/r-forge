//! Regeneration creates a shield that replaces the next destruction this turn.
use super::{
    Effect, Game, InPlay, ManaCost, Outcome, Seat, StackItem, Target, payment::Restrictions,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegenerationCost {
    pub mana: ManaCost,
    pub counters: u16,
}
impl InPlay<'_> {
    pub fn regeneration_shields(&self) -> u16 {
        self.regeneration_shields
    }
    pub(super) fn would_be_destroyed(
        &mut self,
        allow_regeneration: bool,
        events: &mut super::events::EventLog,
    ) -> bool {
        if !self.has_indestructible()
            && self.has_rule_counter_replacement(super::rule_counters::Replacement::Destruction)
        {
            self.shield_counters -= 1;
            return false;
        }
        self.destroy_after_replacements(allow_regeneration, events)
    }

    pub(super) fn destroy_after_replacements(
        &mut self,
        allow_regeneration: bool,
        events: &mut super::events::EventLog,
    ) -> bool {
        if self.has_indestructible() {
            return false;
        }
        if allow_regeneration && self.regeneration_shields > 0 {
            self.regeneration_shields -= 1;
            self.damage = 0;
            self.lethal_touch = false;
            self.set_tapped(true, events);
            self.remove_from_combat();
            return false;
        }
        true
    }
}
impl Game<'_> {
    pub fn activate_regeneration(&mut self, seat: Seat, id: u64) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let index = p
            .battlefield
            .iter()
            .position(|b| b.id == id && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing regeneration source")?;
        let b = &p.battlefield[index];
        let cost = b.card.regeneration.ok_or("missing regeneration ability")?;
        if b.plus_one_counters < cost.counters {
            return Err("missing counters for regeneration");
        }
        let limits = Restrictions {
            no_sacrifice: &[index],
            ..Default::default()
        };
        let payment = p
            .pay_source_ability(id, cost.mana, 0, limits)
            .or_else(|| p.pay_source_ability(id, cost.mana, 0, Default::default()))
            .ok_or("cannot pay regeneration cost")?;
        self.player_mut(seat).battlefield[index].plus_one_counters -= cost.counters;
        self.spend_mana_sources(seat, payment);
        self.stack.activate(seat, StackItem::Regenerate(seat, id));
        self.check_losses();
        Ok(())
    }

    pub(super) fn resolve_regeneration(&mut self, seat: Seat, id: u64) {
        if let Some(b) = self
            .player_mut(seat)
            .battlefield
            .iter_mut()
            .find(|b| b.id == id)
        {
            b.regeneration_shields = b.regeneration_shields.saturating_add(1);
        }
    }

    pub fn regeneration_response(&self, seat: Seat) -> Option<u64> {
        let threat = self.stack.last()?;
        let p = self.player(seat);
        p.battlefield.iter().enumerate().find_map(|(index, b)| {
            let cost = b.card.regeneration?;
            let (_, toughness) = b.power_toughness()?;
            if b.regeneration_shields > 0
                || b.has_indestructible()
                || b.plus_one_counters < cost.counters
                || u32::from(toughness.saturating_sub(cost.counters)) <= b.damage
            {
                return None;
            }
            let victim = Target::Creature {
                controller: seat,
                id: b.id,
            };
            let saves = |n, source, preventable| {
                self.regeneration_can_save_from_damage(
                    seat,
                    b,
                    source,
                    n,
                    preventable,
                    cost.counters,
                )
            };
            let danger =
                match threat {
                    StackItem::Spell(s)
                        if s.card.choice_spec().is_some_and(|spec| {
                            s.modes.iter().any(|choice| {
                                let mode = &spec.modes[choice.index];
                                mode.actions.iter().any(|action| {
                                    matches!(
                                        action,
                                        super::modal::ModeAction::Destroy { regenerate: true }
                                    )
                                }) && choice.targets.iter().enumerate().any(
                                    |(index, &(target, _))| {
                                        target == victim
                                            && mode.target.permits_copy_target(
                                                index,
                                                self,
                                                s.caster,
                                                s.card.colors,
                                                victim,
                                                s.card.x_paid,
                                            )
                                    },
                                )
                            })
                        }) =>
                    {
                        true
                    }
                    StackItem::Spell(s)
                        if s.recipients()
                            .any(|t| self.valid_target(s.caster, &s.card, t)) =>
                    {
                        let source = self.spell_damage_source(s.caster, &s.card, s.id);
                        let preventable = s
                            .card
                            .unpreventable_from_x
                            .is_none_or(|min| s.card.x_paid < min);
                        s.card.spell.iter().any(|e| match e {
                            Effect::DestroyAllCreatures {
                                no_regeneration: false,
                            } => true,
                            Effect::DestroyAllPermanents {
                                kinds,
                                no_regeneration: false,
                            } => super::zone::permanent_matches_sweep(b, kinds),
                            Effect::StripAndDestroyUpToX => {
                                b.card.printed_mana_value() <= u32::from(s.card.x_paid)
                            }
                            Effect::DestroyDamageDealers => b.dealt_damage_to[s.caster as usize],
                            Effect::DestroyWithRevolt { .. } => {
                                s.target == victim
                                    && s.card.destruction_condition_met(b, self.revolt(s.caster))
                            }
                            Effect::DestroyCreature
                            | Effect::DestroyCreatureUpTo(_)
                            | Effect::DestroyNonblack
                            | Effect::DestroyMatchingPermanent {
                                regenerate: true, ..
                            } => s.target == victim,
                            Effect::AffectNamedGroup(rule) => rule.affects(
                                self,
                                s.target,
                                super::depths::PermanentRef {
                                    controller: seat,
                                    id: b.id,
                                },
                            ),
                            Effect::DividedDamage { .. } | Effect::EvenlyDividedX => {
                                self.damage_target_legal(s.caster, victim, s.card.colors)
                                    && saves(s.damage_to(self, victim) as u16, source, preventable)
                            }
                            Effect::DamageCreature(n)
                            | Effect::DamageCreatureWithFlying { amount: n, .. }
                            | Effect::DamageTarget(n)
                            | Effect::DamagePlayerOrWalker(n) => {
                                s.target == victim && saves(*n, source, preventable)
                            }
                            Effect::DamageX => {
                                s.target == victim && saves(s.card.x_paid, source, preventable)
                            }
                            Effect::DamageGroup { amount, flying, .. } => {
                                flying.is_none_or(|f| f == b.keywords().flying)
                                    && saves(*amount, source, true)
                            }
                            Effect::DamageAllX(flying) => {
                                flying.is_none_or(|f| f == b.keywords().flying)
                                    && saves(s.card.x_paid, source, true)
                            }
                            _ => false,
                        })
                    }
                    StackItem::EntryDamage(p) => {
                        p.target == victim
                            && p.legal(self, victim)
                            && saves(p.amount(self), p.source, true)
                    }
                    StackItem::Damage(t, n, source) => {
                        *t == victim
                            && self.damage_target_legal(source.controller, *t, source.colors)
                            && saves(*n, *source, true)
                    }
                    StackItem::DamageAll(n, source) => saves(*n, *source, true),
                    StackItem::TargetedPermanents(pending) => pending.can_regenerate_target(
                        self,
                        super::depths::PermanentRef {
                            controller: seat,
                            id: b.id,
                        },
                    ),
                    StackItem::DestroyDamaged(t) => *t == victim,
                    StackItem::Retaliation(ability) => {
                        ability.target.target() == victim && ability.legal(self)
                    }
                    _ => false,
                };
            if !danger {
                return None;
            }
            p.pay_source_ability(
                b.id,
                cost.mana,
                0,
                Restrictions {
                    no_sacrifice: &[index],
                    ..Default::default()
                },
            )
            .map(|_| b.id)
        })
    }
}
