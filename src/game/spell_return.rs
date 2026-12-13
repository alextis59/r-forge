//! Soulfire Grand Master's continuous ability and its next-spell zone replacement.
use super::player_effect::PlayerEffect;
use super::{Card, CastFrom, Game, Outcome, PaymentPlan, Seat, StackItem};

impl<'a> Game<'a> {
    pub(super) fn spell_damage_source(
        &self,
        caster: Seat,
        card: &Card,
        id: u64,
    ) -> super::damage::DamageSource {
        let mut source = super::damage::DamageSource::spell(caster, card, id);
        if (card.has_type("Instant") || card.has_type("Sorcery"))
            && self
                .player(caster)
                .battlefield
                .iter()
                .any(|b| b.card.grants_spell_lifelink)
        {
            source.grant_lifelink();
        }
        source
    }

    fn spell_return_payment(&self, seat: Seat, id: u64) -> Option<(&Card<'a>, PaymentPlan)> {
        let p = self.player(seat);
        let host = p
            .battlefield
            .iter()
            .find(|b| b.id == id && self.nonmana_activation_allowed(&b.card))?;
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let cost = **host.card.spell_return_cost.as_ref()?;
        Some((
            &host.card,
            p.pay_source_ability(id, cost, 0, Default::default())?,
        ))
    }

    pub fn activate_spell_return(&mut self, seat: Seat, id: u64) -> Result<(), &'static str> {
        let (host, payment) = self
            .spell_return_payment(seat, id)
            .ok_or("cannot activate next-spell return")?;
        let source = host.game_id.map(|card_id| (host.name, card_id));
        let item = StackItem::SpellReturn(seat, source, host.edition);
        self.stack.activate(seat, item);
        self.spend_mana_sources(seat, payment);
        self.stack_pending_triggers();
        Ok(())
    }

    pub(crate) fn spell_return_plays(&self, seat: Seat) -> impl Iterator<Item = u64> + '_ {
        let p = self.player(seat);
        p.battlefield
            .iter()
            .filter(move |host| {
                host.card.spell_return_cost.is_some() && !p.has_effect(PlayerEffect::NextHandSpell)
            })
            .filter_map(move |host| {
                let (_, payment) = self.spell_return_payment(seat, host.id)?;
                self.approves_ability_payment(seat, &host.card, &payment)
                    .then_some(host.id)
            })
    }

    pub(crate) fn preferred_spell_return(&self, seat: Seat) -> Option<u64> {
        let source = self.spell_return_plays(seat).next()?;
        let after = self
            .simulate_play(true, |g| g.activate_spell_return(seat, source))
            .ok()?;
        let available = after.player(seat).hand.iter().enumerate().any(|(i, c)| {
            (c.has_type("Instant") || c.has_type("Sorcery"))
                && c.owner.is_none_or(|o| o == seat)
                && after.exile_target(seat, c).is_some_and(|target| {
                    after
                        .payment_from_x(seat, CastFrom::Hand(i), target, 0, true)
                        .is_ok()
                })
        });
        available.then_some(source)
    }

    pub(super) fn bind_hand_spell(&mut self, seat: Seat, from: CastFrom, card: &Card, id: u64) {
        if !matches!(from, CastFrom::Hand(_))
            || card.owner.is_some_and(|o| o != seat)
            || !(card.has_type("Instant") || card.has_type("Sorcery"))
        {
            return;
        }
        let waiting: Vec<_> = self
            .player_mut(seat)
            .command_zone
            .extract_if(.., |effect| {
                effect.player_effect == Some(PlayerEffect::NextHandSpell)
            })
            .collect();
        for effect in waiting {
            let parent = effect.game_id.unwrap_or_else(|| self.next_card_id());
            self.add_source_effect(
                seat,
                PlayerEffect::ReturnResolvingSpell { spell: id, parent },
                effect.effect_source,
                effect.edition,
            );
        }
    }

    pub(super) fn return_resolving_spell(&mut self, seat: Seat, id: u64) -> bool {
        let effects = &mut self.player_mut(seat).command_zone;
        if let Some(i) = effects
            .iter()
            .position(|c| matches!(c.player_effect, Some(PlayerEffect::ReturnResolvingSpell {spell, ..}) if spell == id))
        {
            effects.remove(i);
            true
        } else {
            false
        }
    }
}
