use super::{Game, PlayerResult, Seat, card_identity::CardId, player_effect::PlayerEffect};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Turn,
    Untap,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending<'a> {
    pub step: Step,
    pub count: u16,
    pub source: Option<(&'a str, CardId)>,
    pub edition: &'a str,
}

impl<'a> Game<'a> {
    pub(super) fn schedule_skip(&mut self, player: Seat, pending: Pending<'a>) {
        if pending.count == 0 || self.player_result(player) != Some(PlayerResult::Playing) {
            return;
        }
        self.add_source_effect(
            player,
            PlayerEffect::Skip {
                step: pending.step,
                remaining: pending.count,
            },
            pending.source,
            pending.edition,
        );
    }

    pub(super) fn schedule_opponents_skip(&mut self, controller: Seat, pending: Pending<'a>) {
        for &seat in self.seats() {
            if self.allied(controller, seat) || self.turn_lead(seat) != seat {
                continue;
            }
            self.schedule_skip(seat, pending);
        }
    }

    pub(super) fn consume_skip(&mut self, active: Seat, step: Step) -> bool {
        for seat in std::iter::once(active).chain(self.shared_partner(active)) {
            let zone = &mut self.player_mut(seat).command_zone;
            if let Some((index, remaining)) =
                zone.iter()
                    .enumerate()
                    .find_map(|(index, card)| match card.player_effect {
                        Some(PlayerEffect::Skip {
                            step: requested,
                            remaining,
                        }) if requested == step => Some((index, remaining)),
                        _ => None,
                    })
            {
                if remaining > 1 {
                    zone[index].player_effect = Some(PlayerEffect::Skip {
                        step,
                        remaining: remaining - 1,
                    });
                } else {
                    zone.remove(index);
                }
                return true;
            }
        }
        false
    }
}
