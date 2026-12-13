//! Activated bonuses paid by exiling cards from the controller's graveyard.
use super::{Card, Destination, Game, Outcome, Seat, StackItem};
use std::num::NonZeroU8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraveyardCost {
    Any(NonZeroU8),
    TopCreature,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bonus {
    Stats { power: i32, toughness: i32 },
    Flying,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraveyardPump {
    pub cost: GraveyardCost,
    pub bonus: Bonus,
}

impl GraveyardCost {
    fn count(self) -> usize {
        match self {
            Self::Any(n) => usize::from(n.get()),
            Self::TopCreature => 1,
        }
    }

    fn eligible(self, yard: &[Card], index: usize) -> bool {
        match self {
            Self::Any(_) => index < yard.len(),
            Self::TopCreature => yard.iter().rposition(|c| c.has_type("Creature")) == Some(index),
        }
    }

    pub(crate) fn payment(self, yard: &[Card]) -> Option<Vec<u64>> {
        if self == Self::TopCreature {
            let card = yard.iter().rev().find(|c| c.has_type("Creature"))?;
            return Some(vec![card.graveyard_id?]);
        }
        let mut available: Vec<_> = yard
            .iter()
            .filter_map(|c| Some((c.graveyard_id?, c)))
            .collect();
        if available.len() < self.count() {
            return None;
        }
        available.sort_by_cached_key(|(_, c)| {
            (
                super::dredge::works_from_graveyard(c.types, c.script),
                crate::state_evaluator::deploy_value(c),
            )
        });
        Some(
            available
                .into_iter()
                .take(self.count())
                .map(|(id, _)| id)
                .collect(),
        )
    }
}

impl Game<'_> {
    pub(super) fn atog_activation(
        &self,
        seat: Seat,
        source: u64,
    ) -> Option<crate::duel::PriorityPlay> {
        use crate::duel::PriorityPlay;
        let player = self.player(seat);
        let card = &player.battlefield.iter().find(|b| b.id == source)?.card;
        if card.self_pump.is_some_and(|pump| pump.sacrifice_artifact)
            && self.can_pay_self_pump(seat, source)
        {
            return Some(PriorityPlay::PumpSelf(source));
        }
        if let Some(cards) = card
            .graveyard_pump
            .filter(|rule| matches!(rule.bonus, Bonus::Stats { .. }))
            .and_then(|rule| rule.cost.payment(&player.graveyard))
        {
            return Some(PriorityPlay::GraveyardPump { source, cards });
        }
        card.discard_pump?;
        if player.hand.is_empty() {
            return None;
        }
        let discard = self.choose_discards(seat, 1).first().copied()?;
        Some(PriorityPlay::DiscardPump { source, discard })
    }

    pub(crate) fn atog_damage_response(&self, seat: Seat) -> Option<crate::duel::PriorityPlay> {
        use super::{SimulationKind, Target};
        let threat = self.stack.last()?;
        let p = self.player(seat);
        for b in &p.battlefield {
            if !self.nonmana_activation_allowed(&b.card)
                || b.card.graveyard_pump.is_none()
                    && b.card.discard_pump.is_none()
                    && !b.card.self_pump.is_some_and(|pump| pump.sacrifice_artifact)
            {
                continue;
            }
            let source = b.id;
            let target = Target::Creature {
                controller: seat,
                id: source,
            };
            let targeted = match threat {
                StackItem::Spell(s) => s.damage_to(self, target) > 0,
                StackItem::Damage(t, ..) => *t == target,
                StackItem::EntryDamage(entry) => entry.target == target,
                StackItem::DividedCreatureDamage(_, targets) => {
                    targets.iter().any(|&(t, _)| t == target)
                }
                _ => false,
            };
            if !targeted {
                continue;
            }
            let Some(first) = self.atog_activation(seat, source) else {
                continue;
            };
            let mut sim = self.simulation_copy(SimulationKind::Standard, true);
            let survives = |mut copy: Self| {
                copy.resolve_top().is_ok()
                    && copy.player(seat).battlefield.iter().any(|b| b.id == source)
            };
            if survives(sim.clone()) {
                continue;
            }
            let depth = sim.stack_size();
            let artifacts = if b.card.self_pump.is_some_and(|pump| pump.sacrifice_artifact) {
                p.battlefield
                    .iter()
                    .filter(|b| b.card.has_type("Artifact"))
                    .count()
            } else {
                0
            };
            for _ in 0..(2 * p.hand.len() + p.graveyard.len() + artifacts) {
                if crate::ai_timeout::check().is_err() {
                    return None;
                }
                let Some(payment) = sim.atog_activation(seat, source) else {
                    break;
                };
                crate::duel::apply_priority_play(&mut sim, seat, payment).ok()?;
                while sim.stack_size() > depth {
                    sim.resolve_top().ok()?;
                }
                if survives(sim.clone()) {
                    return Some(first);
                }
            }
        }
        None
    }

    pub fn activate_graveyard_pump(
        &mut self,
        seat: Seat,
        source: u64,
        cards: &[u64],
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        let (source_index, rule) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))
            .and_then(|(index, b)| b.card.graveyard_pump.map(|ability| (index, ability)))
            .ok_or("missing graveyard pump ability")?;
        if self.outcome != Outcome::InProgress || cards.len() != rule.cost.count() {
            return Err("incorrect graveyard payment");
        }
        let mut indices = Vec::with_capacity(cards.len());
        for id in cards {
            let i = p
                .graveyard
                .iter()
                .position(|c| c.graveyard_id == Some(*id))
                .ok_or("missing graveyard card")?;
            if indices.contains(&i) || !rule.cost.eligible(&p.graveyard, i) {
                return Err("ineligible graveyard card");
            }
            indices.push(i);
        }
        let payment = p
            .pay_activation_surcharge(source_index, Default::default())
            .ok_or("cannot pay graveyard pump surcharge")?;
        let effect = match rule.bonus {
            Bonus::Stats { power, toughness } => {
                StackItem::ModifyStats(seat, source, power, toughness)
            }
            Bonus::Flying => StackItem::GrantFlyingOnVisit(
                super::control::Visit::of(&p.battlefield[source_index])
                    .ok_or("missing graveyard pump source")?,
            ),
        };
        self.spend_mana_sources(seat, payment);
        self.stack.activate(seat, effect);
        let yard = &mut self.player_mut(seat).graveyard;
        let mut paid = Vec::with_capacity(indices.len());
        for (n, &index) in indices.iter().enumerate() {
            let removed_before = indices[..n].iter().filter(|&&i| i < index).count();
            paid.push(yard.remove(index - removed_before));
        }
        for c in paid {
            self.move_card(seat, c, Destination::Exile);
        }
        self.check_losses();
        Ok(())
    }
}
