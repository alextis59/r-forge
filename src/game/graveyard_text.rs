//! Text-changing effects run after copying and leave the underlying card intact.
use super::{
    Card, CastFrom, Game, InPlay, Outcome, PaymentPlan, Phase, Player, Seat, StackItem, Target,
};
use std::sync::Arc;

impl<'a> Card<'a> {
    pub(super) fn graveyard_text_template<'g>(
        &self,
        player: &'g Player<'a>,
    ) -> Option<&'g Card<'a>> {
        self.graveyard_text_discard.as_ref()?;
        player.graveyard.last().filter(|c| c.has_type("Creature"))
    }

    pub(super) fn with_text_of(&self, template: &Self) -> Self {
        let mut text = template.copy_characteristics().for_recipient(self);
        text.edition = self.edition;
        text.collector = self.collector;
        text.transforming.clone_from(&self.transforming);
        text.meld.clone_from(&self.meld);
        text.graveyard_id = self.graveyard_id;
        text.graveyard_text_discard
            .clone_from(&self.graveyard_text_discard);
        text
    }
}

impl<'a> InPlay<'a> {
    pub(super) fn text_characteristics(&self) -> &Card<'a> {
        self.graveyard_text
            .as_deref()
            .unwrap_or_else(|| self.copyable_card())
    }
}

impl Game<'_> {
    pub(super) fn refresh_graveyard_text(&mut self) {
        let mut changed = false;
        let mut land_changed = false;
        for player in &mut self.players {
            if !player.seen_graveyard_text {
                continue;
            }
            let mut shared = None;
            let mut player_changed = false;
            for index in 0..player.battlefield.len() {
                let body = &player.battlefield[index];
                let template = body.copyable_card().graveyard_text_template(player);
                let current = body.graveyard_text.as_deref();
                if template.zip(current).is_some_and(|(new, old)| {
                    body.before_land_type.is_some() && new.game_id == old.game_id && new == old
                }) || (template.is_none() && current.is_none())
                {
                    continue;
                }
                let text =
                    template.map(|c| Arc::clone(shared.get_or_insert_with(|| Arc::new(c.clone()))));
                let body = &mut player.battlefield[index];
                land_changed |= body.text_characteristics().land_type_effect
                    != text
                        .as_deref()
                        .unwrap_or_else(|| body.copyable_card())
                        .land_type_effect;
                body.graveyard_text = text;
                body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                let observed = body.card.clone();
                player.observe_permanent_abilities(&observed);
                player_changed = true;
            }
            if player_changed {
                player.refresh_granted_haste();
                changed = true;
            }
        }
        if land_changed {
            self.refresh_land_types();
        } else if changed {
            self.refresh_reflected_mana();
        }
    }

    fn graveyard_text_payment(&self, seat: Seat, source: u64) -> Option<PaymentPlan> {
        let p = self.player(seat);
        let body = p.battlefield.iter().find(|b| b.id == source)?;
        if !self.nonmana_activation_allowed(&body.card) || self.outcome != Outcome::InProgress {
            return None;
        }
        p.pay_source_ability(
            source,
            **body.card.graveyard_text_discard.as_ref()?,
            0,
            Default::default(),
        )
    }

    pub fn can_activate_graveyard_text_discard(&self, seat: Seat, source: u64) -> bool {
        self.graveyard_text_payment(seat, source).is_some()
    }

    pub fn activate_graveyard_text_discard(
        &mut self,
        seat: Seat,
        source: u64,
    ) -> Result<(), &'static str> {
        let mana = self
            .graveyard_text_payment(seat, source)
            .ok_or("cannot activate discard ability")?;
        self.stack.activate(seat, StackItem::DiscardForText(seat));
        self.spend_mana_sources(seat, mana);
        self.stack_pending_triggers();
        Ok(())
    }

    fn preferred_creature_to_discard(&self, seat: Seat) -> Option<(usize, i64)> {
        self.player(seat)
            .hand
            .iter()
            .enumerate()
            .filter_map(|(i, card)| {
                crate::state_evaluator::creature_score(card, None).map(|score| (i, score))
            })
            .max_by_key(|&(_, score)| score)
    }

    pub(crate) fn preferred_graveyard_text_discard(&self, seat: Seat) -> Option<u64> {
        use crate::state_evaluator::creature_score;
        let player = self.player(seat);
        if !player.seen_graveyard_text
            || matches!(
                self.phase,
                Phase::Restarted | Phase::Upkeep | Phase::Draw | Phase::Main1
            )
        {
            return None;
        }
        let (index, best) = self.preferred_creature_to_discard(seat)?;
        if player
            .graveyard
            .last()
            .and_then(|card| creature_score(card, None))
            .is_some_and(|top| best <= top + 80)
            || player
                .hand
                .iter()
                .filter(|c| c.has_type("Creature"))
                .take(2)
                .count()
                < 2
                && self.can_pay_ai_spell(seat, CastFrom::Hand(index), Target::None, 0)
        {
            return None;
        }
        player.battlefield.iter().find_map(|b| {
            b.card.graveyard_text_discard.as_ref()?;
            let payment = self.graveyard_text_payment(seat, b.id)?;
            self.approves_ability_payment(seat, &b.card, &payment)
                .then_some(b.id)
        })
    }

    pub(super) fn resolve_discard_for_text(&mut self, seat: Seat) -> Result<(), &'static str> {
        if self.player(seat).hand.is_empty() {
            return Ok(());
        }
        let index = self
            .preferred_creature_to_discard(seat)
            .map_or_else(|| self.choose_discards(seat, 1)[0], |(index, _)| index);
        self.discard_cards(seat, 1, &[index])
    }
}
