use super::{Game, Player, Seat, activated::StackItem};

const MAX_SPEED: u8 = 4;

impl Player<'_> {
    pub fn speed(&self) -> u8 {
        self.speed
    }

    pub(crate) fn at_max_speed(&self) -> bool {
        self.speed == MAX_SPEED
    }
}

impl Game<'_> {
    pub(super) fn start_engines(&mut self) {
        for player in &mut self.players {
            if player.speed == 0
                && player.seen_start_engines
                && player.battlefield.iter().any(|body| {
                    body.card.keywords.starts_engines && !body.card.intrinsic_abilities_removed
                })
            {
                player.speed = 1;
            }
        }
    }

    pub(super) fn queue_speed_for_life_loss(&mut self, loser: Seat) {
        let turn = self.turn;
        for seat in self.turn_players() {
            if self.allied(loser, seat) {
                continue;
            }
            let player = self.player_mut(seat);
            if player.speed > 0 && !player.at_max_speed() && player.speed_trigger_turn != Some(turn)
            {
                player.speed_trigger_turn = Some(turn);
                self.pending_triggers[seat as usize].push(StackItem::IncreaseSpeed(seat));
            }
        }
    }

    pub(super) fn increase_speed(&mut self, seat: Seat) {
        let player = self.player_mut(seat);
        player.speed = (player.speed + 1).min(MAX_SPEED);
    }
}
