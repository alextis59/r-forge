//! Cast permissions granted by a resolving ability for cards outside the game.
use super::{
    Card, CastFrom, Game, ResolutionChoice, Seat, StackItem, board_ability::Effect,
    card_identity::CardId, commander::SideboardPlay, control::Visit, library_play,
    validity::library_card_matches,
};

#[derive(Clone, Copy, Debug)]
pub struct Cast<'c> {
    pub card: CardId,
    pub spell: library_play::Cast<'c>,
}

impl<'a> Game<'a> {
    pub(super) fn sideboard_spells<'g>(
        &'g self,
        seat: Seat,
        valid: &'g str,
    ) -> impl Iterator<Item = (SideboardPlay, &'g Card<'a>)> + use<'a, 'g> {
        self.player(seat).sideboard.iter().filter_map(move |card| {
            if card.owner != Some(seat)
                || !card.has_spell_ability()
                || !library_card_matches(card, valid)
            {
                return None;
            }
            Some((SideboardPlay(Visit::from_card(card)?), card))
        })
    }

    fn pending_sideboard_rule(&self, caster: Seat) -> Option<&'a str> {
        let StackItem::BoardAbility(pending) = self.stack.last()? else {
            return None;
        };
        let Effect::CastSideboardSpells(valid) = pending.effect else {
            return None;
        };
        (pending.activator == caster).then_some(valid)
    }

    /// The cards the caster's resolving ability can offer from their sideboard.
    pub fn sideboard_cast_options(&self, caster: Seat) -> Option<Vec<(CardId, &Card<'a>)>> {
        self.pending_sideboard_rule(caster).map(|valid| {
            self.sideboard_spells(caster, valid)
                .map(|(grant, card)| (grant.0.card_id(), card))
                .collect()
        })
    }

    /// Cast the chosen cards in order. An empty slice declines the offer.
    /// An invalid choice leaves the ability on the stack so the caster can choose again.
    pub fn resolve_sideboard_casts(
        &mut self,
        caster: Seat,
        casts: &[Cast<'_>],
    ) -> Result<(), &'static str> {
        if self.pending_sideboard_rule(caster).is_none() {
            return Err("expected a resolving sideboard play ability for this player");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::SideboardCasts(casts), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn play_sideboard_spells(
        &mut self,
        seat: Seat,
        valid: &str,
        choices: Option<&[Cast<'_>]>,
    ) -> Result<(), &'static str> {
        self.stack.hold_triggers();
        let result = if let Some(choices) = choices {
            choices.iter().try_for_each(|cast| {
                let grant = self
                    .sideboard_spells(seat, valid)
                    .find_map(|(grant, _)| (grant.0.card_id() == cast.card).then_some(grant))
                    .ok_or("card is not eligible for this sideboard cast")?;
                self.cast_granted_spell(seat, CastFrom::EffectSideboard(grant), cast.spell, false)
            })
        } else {
            let grants: Vec<_> = self
                .sideboard_spells(seat, valid)
                .map(|(grant, _)| grant)
                .collect();
            for grant in grants {
                self.try_cast_granted_spell(seat, CastFrom::EffectSideboard(grant));
            }
            Ok(())
        };
        self.stack.release_triggers(self.active);
        result
    }
}
