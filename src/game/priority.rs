//! Priority at a multiplayer table, including shared team turns.
use super::{
    CastFrom, Game, KickerPayment, Outcome, PlayerResult, Seat, Target, card_identity::CardId,
};
use crate::duel::{PriorityPlay, apply_priority_play};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Window {
    first: Seat,
    holder: Seat,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TriggerOrderEntry {
    pub controller: Seat,
    pub source: Option<CardId>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct TriggerOrder {
    pub chooser: Seat,
    pub entries: Vec<TriggerOrderEntry>,
}

impl Game<'_> {
    fn next_table_priority(&self, after: Seat) -> Option<Seat> {
        if self.turn_lead(after) == after
            && let Some(partner) = self.shared_partner(after)
            && self.player_result(partner) == Some(PlayerResult::Playing)
        {
            return Some(partner);
        }
        self.next_regular_player(self.turn_lead(after))
            .map(|seat| self.turn_lead(seat))
    }

    fn table_priority(&self) -> Option<Window> {
        let table = self.table.as_ref()?;
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let window = table.priority.unwrap_or(Window {
            first: self.active,
            holder: self.active,
        });
        let live = |seat| {
            if self.player_result(seat) == Some(PlayerResult::Playing) {
                Some(seat)
            } else {
                self.next_table_priority(seat)
            }
        };
        Some(Window {
            first: live(window.first)?,
            holder: live(window.holder)?,
        })
    }

    /// The current multiplayer priority holder, if all simultaneous triggers are ordered.
    pub fn priority_player(&self) -> Option<Seat> {
        if self.stack.needs_priority_trigger_order() {
            return None;
        }
        Some(self.table_priority()?.holder)
    }

    fn priority_for(&self, seat: Seat) -> Result<Window, &'static str> {
        if self.stack.needs_priority_trigger_order() {
            return Err("simultaneous triggers must be ordered");
        }
        self.table_priority()
            .filter(|window| window.holder == seat)
            .ok_or("that player does not have table priority")
    }

    pub(super) fn reset_table_priority(&mut self) {
        if let Some(table) = &mut self.table {
            table.priority = None;
        }
    }

    /// Pass at a multiplayer priority prompt. A full pass cycle advances a step
    /// or resolves the top object, then starts a new cycle with the active player.
    pub fn pass_priority(&mut self, seat: Seat) -> Result<(), &'static str> {
        self.pass_priority_with(seat, Self::advance).map(|_| ())
    }

    pub fn pass_priority_by(&mut self, chooser: Seat, seat: Seat) -> Result<(), &'static str> {
        self.require_decision_controller(chooser, seat)?;
        self.pass_priority(seat)
    }

    pub(super) fn pass_priority_with(
        &mut self,
        seat: Seat,
        advance: impl FnOnce(&mut Self) -> Result<(), &'static str>,
    ) -> Result<bool, &'static str> {
        let window = self.priority_for(seat)?;
        let next = self
            .next_table_priority(seat)
            .ok_or("no priority successor")?;
        if next != window.first {
            self.table.as_mut().expect("table priority").priority = Some(Window {
                first: window.first,
                holder: next,
            });
            return Ok(false);
        }
        self.stack.collect_priority_triggers();
        let result = if self.stack.is_empty() {
            advance(self)
        } else {
            self.resolve_top()
        };
        if result.is_ok() {
            self.reset_table_priority();
        }
        self.place_priority_triggers();
        result.map(|()| true)
    }

    /// Apply a play selected at a local human or AI priority prompt.
    pub fn play_priority_action(
        &mut self,
        seat: Seat,
        play: PriorityPlay,
    ) -> Result<(), &'static str> {
        if self.table.is_none() {
            return apply_priority_play(self, seat, play);
        }
        self.play_with_trigger_order(seat, |game| apply_priority_play(game, seat, play))
    }

    /// Cast with the chosen kicker payment and allow the caster to order simultaneous triggers.
    pub fn cast_kicked_with_trigger_order(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        kicks: u16,
    ) -> Result<(), &'static str> {
        self.cast_with_kickers_and_trigger_order(
            seat,
            source,
            target,
            KickerPayment {
                first: kicks,
                second: false,
            },
        )
    }

    /// Cast with either or both kicker costs and allow the caster to order simultaneous triggers.
    pub fn cast_with_kickers_and_trigger_order(
        &mut self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        kicker: KickerPayment,
    ) -> Result<(), &'static str> {
        self.play_with_trigger_order(seat, |game| {
            game.cast_with_kickers(seat, source, target, kicker)
        })
    }

    fn play_with_trigger_order(
        &mut self,
        seat: Seat,
        play: impl FnOnce(&mut Self) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        if self.table.is_some() {
            self.priority_for(seat)?;
        } else if self.stack.needs_priority_trigger_order() {
            return Err("simultaneous triggers must be ordered");
        }
        self.stack.collect_priority_triggers();
        let result = play(self);
        if result.is_ok() {
            let first = self.turn_lead(seat);
            if let Some(table) = &mut self.table {
                table.priority = Some(Window {
                    first,
                    holder: first,
                });
            }
        }
        self.place_priority_triggers();
        result
    }

    pub fn play_priority_action_by(
        &mut self,
        chooser: Seat,
        seat: Seat,
        play: PriorityPlay,
    ) -> Result<(), &'static str> {
        self.require_decision_controller(chooser, seat)?;
        self.play_priority_action(seat, play)
    }

    /// The next player or team lead to order simultaneous triggers.
    pub fn pending_trigger_order(&self) -> Option<TriggerOrder> {
        (self.outcome == Outcome::InProgress)
            .then(|| self.stack.pending_trigger_order())
            .flatten()
    }

    /// Place the selected entries in bottom-to-top order, using zero-based indices.
    pub fn order_priority_triggers(
        &mut self,
        chooser: Seat,
        order: &[usize],
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        self.stack.order_priority_triggers(chooser, order)?;
        self.place_priority_triggers();
        Ok(())
    }

    pub fn order_priority_triggers_by(
        &mut self,
        chooser: Seat,
        seat: Seat,
        order: &[usize],
    ) -> Result<(), &'static str> {
        self.require_decision_controller(chooser, seat)?;
        self.order_priority_triggers(seat, order)
    }

    pub(super) fn place_priority_triggers(&mut self) {
        if self.outcome != Outcome::InProgress || !self.stack.has_priority_triggers() {
            self.stack.discard_priority_triggers();
            return;
        }
        let order: Vec<_> = self
            .turn_order()
            .filter(|&seat| self.turn_lead(seat) == seat)
            .map(|seat| (seat, self.shared_partner(seat)))
            .collect();
        while let Some(groups) = self.stack.ready_priority_triggers(order.iter().copied()) {
            self.stack.place_priority_triggers(self.active, groups);
            if self.stack.mandatory_draw {
                self.outcome = Outcome::Draw;
                self.stack.discard_priority_triggers();
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        duel::parse_card,
        game::{CastFrom, Phase, Player, Target, card_identity::PlayerZone},
    };

    #[test]
    fn teammates_can_play_lands_and_cast_at_sorcery_speed_on_the_shared_turn() {
        use Seat::{Four, One, Three, Two};
        let island =
            parse_card("Name:Island\nManaCost:no cost\nTypes:Basic Land Island\n").unwrap();
        let forest =
            parse_card("Name:Forest\nManaCost:no cost\nTypes:Basic Land Forest\n").unwrap();
        let bear =
            parse_card("Name:Runeclaw Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\n").unwrap();
        let mut game = Game::before_two_headed_giant(
            std::array::from_fn(|_| Player::default()),
            One,
            [0, 0, 1, 1],
        )
        .unwrap();
        game.phase = Phase::Main1;
        game.add_card_to_zone(One, PlayerZone::Hand, island.clone());
        game.add_card_to_zone(Two, PlayerZone::Hand, island.clone());
        game.add_card_to_zone(Two, PlayerZone::Hand, bear);
        game.add_card_to_zone(Two, PlayerZone::Battlefield, forest);
        game.add_card_to_zone(Four, PlayerZone::Hand, island);

        assert!(
            game.play_priority_action(Two, PriorityPlay::Land(0))
                .is_err()
        );
        game.play_priority_action(One, PriorityPlay::Land(0))
            .unwrap();
        game.pass_priority(One).unwrap();
        game.play_priority_action(Two, PriorityPlay::Land(0))
            .unwrap();
        assert_eq!(game.active, One);
        assert_eq!(game.player(Two).battlefield[1].card.name, "Island");
        game.pass_priority(One).unwrap();
        game.play_priority_action(Two, PriorityPlay::Cast(CastFrom::Hand(0), Target::None))
            .unwrap();
        for seat in [One, Two, Three] {
            game.pass_priority(seat).unwrap();
        }
        assert!(
            game.play_priority_action(Four, PriorityPlay::Land(0))
                .is_err()
        );
        game.pass_priority(Four).unwrap();
        assert_eq!(game.player(Two).battlefield[2].card.name, "Runeclaw Bear");
        assert_eq!(game.priority_player(), Some(One));

        for seat in [One, Two, Three] {
            game.pass_priority(seat).unwrap();
        }
        assert!(
            game.play_priority_action(Four, PriorityPlay::Land(0))
                .is_err()
        );
        assert_eq!(game.player(Four).hand[0].name, "Island");
    }
}
