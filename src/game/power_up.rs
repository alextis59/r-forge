//! Power-up costs and activation counts belong to the particular battlefield object and ability.
use super::{Game, ManaCost, board_ability::AbilityId, depths::PermanentRef};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    Minimum(u32),
    OtherCreatureDiscount(u16),
    FreeFirstOnOwnTurn,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Payment {
    #[default]
    Auto,
    Normal,
    Free,
}

impl Game<'_> {
    pub(super) fn should_power_up_in_combat(
        &self,
        play: super::board_ability::Play,
        before: &Self,
        after: &Self,
        rng: &mut crate::duel::Rng,
    ) -> bool {
        let seat = play.source.controller;
        if self.player(seat).ai_mode == crate::deck_ai::AiMode::FullSimulation {
            return true;
        }
        let source = play.source;
        if before.permanent_by_ref(source).is_none() && after.permanent_by_ref(source).is_some() {
            return true;
        }
        let opponent = seat.opponent();
        let killed = |id| {
            let enemy = PermanentRef {
                controller: opponent,
                id,
            };
            before.permanent_by_ref(enemy).is_some() && after.permanent_by_ref(enemy).is_none()
        };
        let fights = self.declared_blocks.as_deref().unwrap_or_default();
        if seat != self.active {
            return fights
                .iter()
                .filter(|f| f.blockers.contains(&source.id))
                .any(|f| {
                    let attacker = PermanentRef {
                        controller: opponent,
                        id: f.attacker,
                    };
                    killed(f.attacker)
                        || self
                            .permanent_by_ref(attacker)
                            .is_some_and(|p| p.keywords().trample)
                });
        }
        if fights
            .iter()
            .any(|f| f.attacker == source.id && f.blockers.iter().copied().any(killed))
        {
            return true;
        }
        let (old, new) = (before.player(opponent), after.player(opponent));
        let gain = (old.life - new.life).max(i32::from(new.poison) - i32::from(old.poison));
        if gain <= 0 {
            return false;
        }
        let host = self.permanent_by_ref(source).unwrap();
        let ability = &host.card.board_abilities[play.ability];
        let super::board_ability::Effect::Counters(super::StatCounter::Plus, amount) =
            ability.effect
        else {
            return false;
        };
        let cost = ability.mana.remaining();
        if new.life <= 0 || new.poison >= 10 || cost == 0 {
            return true;
        }
        // ComputerUtilCard.shouldPumpCard prices extra damage against the printed activation cost.
        let chance = gain as f32 * f32::from(amount) / cost as f32;
        chance >= 1.0 || rng.next_fraction() < chance
    }

    pub(super) fn power_up_cost(
        &self,
        source: PermanentRef,
        key: AbilityId,
        printed: ManaCost,
        payment: Payment,
    ) -> Option<ManaCost> {
        let player = self.player(source.controller);
        let host = self.permanent_by_ref(source)?;
        let mut limit = 1;
        let mut discount = 0u16;
        let mut free = false;
        for body in &player.battlefield {
            match body.card.power_up_modifier {
                Some(Modifier::Minimum(n)) => limit = limit.max(n),
                Some(Modifier::OtherCreatureDiscount(n))
                    if body.id != source.id && host.power_toughness().is_some() =>
                {
                    discount = discount.saturating_add(n);
                }
                Some(Modifier::FreeFirstOnOwnTurn) => free = true,
                _ => {}
            }
        }
        if host.board_activations.count(key) >= limit {
            return None;
        }
        let offered = free
            && self.active == source.controller
            && player.last_power_up_turn != Some(self.turn);
        if payment != Payment::Normal && offered {
            return Some(ManaCost::ZERO);
        }
        if payment == Payment::Free {
            return None;
        }
        let mut cost = printed;
        if host.entered_on_turn == self.turn {
            cost.subtract_printed(host.card.cost);
        }
        cost.subtract_generic_shards(u32::from(discount));
        Some(cost)
    }
}
