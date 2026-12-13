use super::{Game, InPlay, Seat, card_identity::CardId};

/// Committed game actions available to match observers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameEvent {
    LandPlayed {
        player: Seat,
        card: CardId,
    },
    SpellCast {
        player: Seat,
        card: CardId,
    },
    PlayerConceded(Seat),
    CardTapped {
        card: CardId,
        tapped: bool,
    },
    CoinFlipped {
        player: Seat,
        face: super::coin_flip::Face,
        called: Option<super::coin_flip::Face>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EventLog {
    pub(super) observed: Option<Vec<GameEvent>>,
    pub(super) fortified_taps: Vec<(CardId, super::artifact_attachments::TapTrigger)>,
}

impl EventLog {
    pub(super) fn lengths(&self) -> (usize, usize) {
        (
            self.observed.as_ref().map_or(0, Vec::len),
            self.fortified_taps.len(),
        )
    }

    pub(super) fn truncate(&mut self, (observed, taps): (usize, usize)) {
        if let Some(events) = &mut self.observed {
            events.truncate(observed);
        }
        self.fortified_taps.truncate(taps);
    }
}

impl InPlay<'_> {
    pub(super) fn set_tapped(&mut self, tapped: bool, events: &mut EventLog) {
        if self.tapped == tapped {
            return;
        }
        self.tapped = tapped;
        if let (Some(events), Some(card)) = (&mut events.observed, self.card.game_id) {
            events.push(GameEvent::CardTapped { card, tapped });
        }
        if tapped
            && let (Some(triggers), Some(card)) = (&self.fortified_tap_triggers, self.card.game_id)
        {
            events
                .fortified_taps
                .extend(triggers.iter().map(|&trigger| (card, trigger)));
        }
    }
}

impl Game<'_> {
    /// Begin or stop recording committed game actions.
    pub fn observe_events(&mut self, enabled: bool) {
        self.events.observed = enabled.then(Vec::new);
    }

    /// Drain the recorded actions in their original order.
    pub fn take_events(&mut self) -> Vec<GameEvent> {
        self.events
            .observed
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    pub(super) fn record_event(&mut self, event: GameEvent) {
        if let Some(events) = &mut self.events.observed {
            events.push(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        catalog::Catalog,
        duel::parse_card,
        game::{CastCosts, CastFrom, Phase, Player, Target},
    };

    #[test]
    fn a_rejected_spell_discards_provisional_tap_events() {
        let catalog = Catalog::installed().unwrap();
        let card = |name| parse_card(catalog.get(name).unwrap()).unwrap();
        let mut player = Player::default();
        player.put_in_play(card("Mountain"));
        player.hand.push(card("Lightning Bolt"));
        let mut game = Game::new([player, Player::default()]);
        game.phase = Phase::Main1;
        game.observe_events(true);
        let target = Target::Player(Seat::Two);
        assert_eq!(
            game.commit_cast(
                Seat::One,
                CastFrom::Hand(0),
                target,
                CastCosts::default(),
                |_, target| *target = Target::None
            ),
            Err("invalid target after payment"),
        );
        assert!(game.take_events().is_empty());
        let mountain = &game.player(Seat::One).battlefield[0];
        assert!(!mountain.tapped);
        let mountain_id = mountain.card.game_id.unwrap();
        let bolt_id = game.player(Seat::One).hand[0].game_id.unwrap();

        game.cast_main(0, target).unwrap();
        assert_eq!(
            game.take_events(),
            [
                GameEvent::CardTapped {
                    card: mountain_id,
                    tapped: true
                },
                GameEvent::SpellCast {
                    player: Seat::One,
                    card: bolt_id
                },
            ]
        );
    }
}
