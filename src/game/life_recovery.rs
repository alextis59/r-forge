//! Life-gain triggers that return the triggering graveyard visit to hand.
use super::{
    Destination, Game, ManaCost, PlayerResult, ResolutionChoice, Restrictions, Seat, StackItem,
    cauldron::GraveyardCard, counters::PendingLifeTrigger,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub(crate) opponents: bool,
    pub(crate) first_only: bool,
    pub(crate) payment: Option<ManaCost>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Pending {
    source: GraveyardCard,
    payment: Option<ManaCost>,
}

impl Pending {
    fn index(self, game: &Game) -> Option<usize> {
        game.player(self.source.owner)
            .graveyard
            .iter()
            .position(|card| card.graveyard_id == Some(self.source.id))
    }
}

impl Game<'_> {
    pub(super) fn queue_graveyard_life_returns(&mut self, recipient: Seat, first: bool) {
        for &seat in self.seats() {
            if !self.player(seat).graveyard_has_life_return
                || self.player_result(seat) != Some(PlayerResult::Playing)
            {
                continue;
            }
            let opponent = !self.allied(seat, recipient);
            let player = &mut self.players[seat as usize];
            let returns = player.graveyard.iter().filter_map(|card| {
                let rule = card.graveyard_life_return?;
                let matches_player = if rule.opponents {
                    opponent
                } else {
                    recipient == seat
                };
                if !matches_player || rule.first_only && !first {
                    return None;
                }
                Some(PendingLifeTrigger::Recover(Pending {
                    source: GraveyardCard {
                        owner: seat,
                        id: card.graveyard_id?,
                    },
                    payment: rule.payment,
                }))
            });
            player.pending_life_triggers.extend(returns);
        }
    }

    /// Accept or decline the optional payment for a life-gain return trigger.
    pub fn resolve_life_gain_return(&mut self, pay: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::LifeGainRecovery(pending)) if pending.payment.is_some())
        {
            return Err("expected an optional life-gain recovery on the stack");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::LifeGainRecovery(pay), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn finish_life_gain_return(
        &mut self,
        pending: Pending,
        selection: ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        let seat = pending.source.owner;
        if let Some(cost) = pending.payment {
            let pay = match selection {
                ResolutionChoice::LifeGainRecovery(pay) => pay,
                _ => pending.index(self).is_some(),
            };
            if !pay {
                return Ok(());
            }
            if let Some(plan) = self
                .player(seat)
                .pay_ability(cost, 0, Restrictions::default())
            {
                self.spend_mana_sources(seat, plan);
            } else if matches!(selection, ResolutionChoice::LifeGainRecovery(true)) {
                return Err("cannot pay the life-gain recovery cost");
            } else {
                return Ok(());
            }
        }
        if let Some(index) = pending.index(self) {
            let card = self.player_mut(seat).graveyard.remove(index);
            self.move_card(seat, card, Destination::Hand);
        }
        Ok(())
    }
}
