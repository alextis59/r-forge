use super::{Effect, Game, Pending, Seat, StackItem, Target};
use crate::game::{
    CastCosts, CastFrom, Destination, GameLogEntry, ResolutionChoice, SpellMana,
    commander::{ExileCast, ExilePermission},
};

impl Game<'_> {
    /// Resolve the loyalty ability with an explicit cast (target, mana cost, X), or decline.
    pub fn resolve_loyalty_exile_cast(
        &mut self,
        cast: Option<(Target, SpellMana, u16)>,
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Loyalty(Pending {
                effect: Effect::ExileCastOrDamage(_),
                ..
            }))
        ) {
            return Err("expected a loyalty ability offering an exiled spell");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::LoyaltyCast(cast), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn offer_top_spell(
        &mut self,
        seat: Seat,
        choice: ResolutionChoice,
    ) -> Result<bool, &'static str> {
        let explicit = match choice {
            ResolutionChoice::Auto => None,
            ResolutionChoice::LoyaltyCast(cast) => Some(cast),
            _ => return Err("expected a cast or decline choice"),
        };
        let from = CastFrom::EffectExile(ExileCast {
            id: self.player(seat).next_exile,
            owner: None,
            permission: ExilePermission::Printed,
        });
        if let Some(card) = self.player_mut(seat).library.pop() {
            self.log_reveal(GameLogEntry::Revealed {
                player: seat,
                name: card.name.to_owned(),
            });
            self.move_card(seat, card, Destination::Exile);
        }
        let card = from
            .card(self.player(seat))
            .filter(|card| card.is_castable_spell());
        if let Some(cast) = explicit {
            let Some((target, mana, x)) = cast else {
                return Ok(false);
            };
            self.check_exile_target(seat, card.ok_or("no castable spell was exiled")?, target)?;
            self.commit_cast(
                seat,
                from,
                target,
                CastCosts {
                    mana,
                    x,
                    ..Default::default()
                },
                |_, _| {},
            )?;
            return Ok(true);
        }
        let Some(target) = card.and_then(|card| self.exile_target(seat, card)) else {
            return Ok(false);
        };
        let x = self.ai_x(from, target);
        for mana in self.spell_mana_options_at_x(seat, seat, from, x) {
            let costs = CastCosts {
                ai: true,
                mana,
                x,
                ..Default::default()
            };
            let mut next = self.clone();
            if next
                .commit_cast(seat, from, target, costs, |_, _| {})
                .is_ok()
            {
                self.commit_game_copy(next);
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn loyalty_mana_enables_spell(&self, seat: Seat, mask: u8, amount: u16) -> bool {
        let mut boosted = self.clone();
        boosted
            .player_mut(seat)
            .mana_pool
            .extend(std::iter::repeat_n(u16::from(mask), usize::from(amount)));
        self.player(seat).hand.iter().enumerate().any(|(i, card)| {
            let from = CastFrom::Hand(i);
            card.is_castable_spell()
                && self.exile_target(seat, card).is_some_and(|target| {
                    !self.can_pay_ai_spell(seat, from, target, 0)
                        && boosted.can_pay_ai_spell(seat, from, target, 0)
                })
        })
    }
}
