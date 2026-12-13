//! Dash pays an alternative spell cost and registers a one-shot return for the permanent it creates.
use super::{CastCosts, CastFrom, Game, Phase, Seat, SpellMana, Target};

impl Game<'_> {
    pub fn can_dash(&self, seat: Seat, source: CastFrom) -> bool {
        self.payment_for_cast(
            seat,
            source,
            Target::None,
            CastCosts {
                mana: SpellMana::Dash,
                ..Default::default()
            },
        )
        .is_ok()
    }

    pub(crate) fn preferred_dash(&self, seat: Seat) -> Option<CastFrom> {
        if self.active != seat || self.phase != Phase::Main1 || self.attacks_prohibited() {
            return None;
        }
        self.alternative_cast_sources(seat).find(|&source| {
            let Some(card) = source.card_in(self, seat).filter(|c| c.dash_cost.is_some()) else {
                return false;
            };
            // Forge's heuristic saves the creature if it can pay the ordinary cost.
            if self
                .payment_for_cast(seat, source, Target::None, CastCosts::default())
                .is_ok()
                || !self.can_dash(seat, source)
            {
                return false;
            }
            let mut preview = self.clone();
            preview.player_mut(seat).put_in_play(card.clone());
            let body = preview.player_mut(seat).battlefield.last_mut().unwrap();
            body.summoning_sick = false;
            let index = preview.player(seat).battlefield.len() - 1;
            preview.refresh_anthems();
            crate::duel::choose_attackers(&preview, seat).contains(&index)
        })
    }
}

impl Game<'_> {
    pub(crate) fn warp_play(
        &self,
        caster: Seat,
        source: CastFrom,
    ) -> Option<crate::duel::PriorityPlay> {
        let CastFrom::Hand(index) = source else {
            return None;
        };
        let p = self.player(caster);
        let card = p.hand.get(index)?;
        let rule = card.warp_cost.as_deref()?;
        let payable = |x| {
            self.payment_for_cast(
                caster,
                source,
                Target::None,
                CastCosts {
                    mana: SpellMana::Warp,
                    x,
                    ai: true,
                    ..Default::default()
                },
            )
            .is_ok()
        };
        if !payable(0) {
            return None;
        }
        let x = if rule.mana.x_symbols > 0 {
            p.max_payable_x(payable)
        } else {
            0
        };
        Some(crate::duel::PriorityPlay::Warp { source, x })
    }

    pub(crate) fn preferred_warp(&self, caster: Seat) -> Option<crate::duel::PriorityPlay> {
        self.player(caster)
            .hand
            .iter()
            .enumerate()
            .find_map(|(i, card)| {
                card.warp_cost.as_ref()?;
                let source = CastFrom::Hand(i);
                if self
                    .payment_for_cast(caster, source, Target::None, CastCosts::default())
                    .is_ok()
                {
                    return None;
                }
                self.warp_play(caster, source)
            })
    }
}
