//! Bloodrush discards the source from hand to give an attacking creature a temporary bonus.
use super::{CombatStep, Game, InPlay, ManaCost, Outcome, Phase, Restrictions, Seat, StackItem};
use crate::game::ability_loss::TemporaryKeyword;
use crate::game::depths::PermanentRef;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Granted {
    Trample,
    FirstStrike,
    DoubleStrike,
    Deathtouch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bonus {
    Fixed(u16, u16),
    ControlledLands,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Bloodrush {
    pub cost: ManaCost,
    pub bonus: Bonus,
    pub keyword: Option<Granted>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    caster: Seat,
    colors: u8,
    pub(super) target: PermanentRef,
    rule: Bloodrush,
}

impl super::Card<'_> {
    /// Activated abilities in hand that Forge considers after blockers are declared.
    pub fn is_hand_combat_trick(&self) -> bool {
        self.ninjutsu.is_some() || self.bloodrush.is_some() || self.reinforce.is_some()
    }
}

impl InPlay<'_> {
    pub(crate) fn bloodrush_targetable_from(
        &self,
        caster: Seat,
        controller: Seat,
        colors: u8,
    ) -> bool {
        self.declared_attacker
            && !self.removed_from_combat
            && self.targetable_from(caster, controller, colors)
    }
    pub fn has_deathtouch(&self) -> bool {
        self.card.keywords.deathtouch
            || self.equipment_keywords.deathtouch
            || self.has_temporary_keyword(TemporaryKeyword::Deathtouch)
            || self.anthem_bonus.deathtouch
            || matches!(
                self.card.permanent,
                super::Permanent::Creature {
                    deathtouch: true,
                    ..
                }
            )
    }
}

impl Game<'_> {
    fn bloodrush_target(&self, pending: Pending) -> Option<usize> {
        if !matches!(self.phase, Phase::Combat | Phase::CombatEnd)
            || pending.target.controller != self.active
        {
            return None;
        }
        self.player(self.active)
            .battlefield
            .iter()
            .position(|body| {
                body.id == pending.target.id
                    && body.bloodrush_targetable_from(pending.caster, self.active, pending.colors)
            })
    }

    /// The AI holds this hand ability until its attacker has received its block assignment.
    pub fn discovers_bloodrush(&self, seat: Seat, hand: usize) -> bool {
        self.phase == Phase::Combat
            && self.combat_step == CombatStep::DeclareBlockers
            && self.active == seat
            && self
                .player(seat)
                .hand
                .get(hand)
                .is_some_and(|c| c.bloodrush.is_some() && self.nonmana_activation_allowed(c))
    }

    pub fn activate_bloodrush(
        &mut self,
        seat: Seat,
        index: usize,
        target: PermanentRef,
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        let host = p
            .hand
            .get(index)
            .filter(|c| self.nonmana_activation_allowed(c))
            .ok_or("bloodrush source is not in hand")?;
        let rule = **host.bloodrush.as_ref().ok_or("missing bloodrush ability")?;
        let pending = Pending {
            caster: seat,
            target,
            colors: host.colors,
            rule,
        };
        if self.outcome != Outcome::InProgress || self.bloodrush_target(pending).is_none() {
            return Err("bloodrush needs a targetable attacking creature");
        }
        let payment = p
            .pay_ability(
                rule.cost,
                0,
                Restrictions {
                    protected_hand_card: Some(index),
                    zone_ability: Some(host),
                    ..Default::default()
                },
            )
            .ok_or("cannot pay bloodrush cost")?;
        let discard = index - payment.exiles_before(index);
        self.stack.activate(seat, StackItem::Bloodrush(pending));
        self.spend_mana_sources(seat, payment);
        let card = self.player_mut(seat).hand.remove(discard);
        self.discard_one(seat, card);
        self.stack_pending_triggers();
        self.check_losses();
        Ok(())
    }

    pub(super) fn resolve_bloodrush(&mut self, effect: Pending) {
        let Some(index) = self.bloodrush_target(effect) else {
            return;
        };
        let (power, toughness) = match effect.rule.bonus {
            Bonus::Fixed(power, toughness) => (power, toughness),
            Bonus::ControlledLands => {
                let n = self
                    .player(effect.caster)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.is_land())
                    .count()
                    .min(usize::from(u16::MAX)) as u16;
                (n, n)
            }
        };
        let stamp = self.next_effect_timestamp();
        let body = &mut self.player_mut(effect.target.controller).battlefield[index];
        body.until_end_power = body.until_end_power.saturating_add(i32::from(power));
        body.until_end_toughness = body
            .until_end_toughness
            .saturating_add(i32::from(toughness));
        match effect.rule.keyword {
            Some(Granted::Trample) => body.grant_until_cleanup(TemporaryKeyword::Trample, stamp),
            Some(Granted::FirstStrike) => {
                body.grant_until_cleanup(TemporaryKeyword::FirstStrike, stamp)
            }
            Some(Granted::DoubleStrike) => {
                body.grant_until_cleanup(TemporaryKeyword::DoubleStrike, stamp)
            }
            Some(Granted::Deathtouch) => {
                body.grant_until_cleanup(TemporaryKeyword::Deathtouch, stamp)
            }
            None => {}
        }
    }
}
