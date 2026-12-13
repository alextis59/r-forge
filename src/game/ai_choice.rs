use super::{Game, PlayerResult, Seat};

/// How a ChoosePlayer ability ranks the legal players it offers.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PlayerChoice {
    Protect,
    Curse,
    Pump,
    BestAllyBoardPosition,
    MostCardsInHand,
    LeastCreatures,
    #[default]
    Default,
}

impl Game<'_> {
    /// Resolve a "give this permanent to an opponent" trigger using a human choice.
    pub fn resolve_give_to_opponent(&mut self, opponent: Seat) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(super::StackItem::GiveToOpponent { controller, .. })
                if self.opponents(*controller).any(|seat| seat == opponent)
        ) {
            return Err("expected an opponent for the resolving control change");
        }
        self.resolve_top_choices(super::ResolutionChoice::Player(opponent), None)
    }

    fn player_board_rating(&self, seat: Seat) -> i64 {
        let player = self.player(seat);
        let lands = player
            .battlefield
            .iter()
            .filter(|body| body.card.is_land())
            .count();
        let mut rating = 15 * player.hand.len() as i64 + 8 * lands as i64;
        if player.library.len() < 3 {
            rating /= 5;
        }
        for body in &player.battlefield {
            let mana_value = i64::from(body.card.printed_mana_value());
            rating += if let Some(value) = crate::state_evaluator::creature(body) {
                value / 2
            } else if body.is_planeswalker() {
                50 + 20 * mana_value + 10 * i64::from(body.loyalty_counters)
            } else if !body.card.is_land() {
                25 + 15 * mana_value
            } else {
                0
            };
        }
        rating + 3 * i64::from(player.life)
    }

    pub fn choose_player(
        &self,
        seat: Seat,
        choices: &[Seat],
        policy: PlayerChoice,
    ) -> Option<Seat> {
        let live = || {
            choices
                .iter()
                .copied()
                .filter(|&player| self.player_result(player) == Some(PlayerResult::Playing))
        };
        let first = || live().next();
        match policy {
            PlayerChoice::Protect => live().min_by_key(|&player| self.player(player).life),
            PlayerChoice::Curse | PlayerChoice::BestAllyBoardPosition => live()
                .filter(|&player| {
                    self.allied(seat, player) == (policy == PlayerChoice::BestAllyBoardPosition)
                })
                .enumerate()
                .max_by_key(|&(index, player)| {
                    (self.player_board_rating(player), std::cmp::Reverse(index))
                })
                .map(|(_, player)| player)
                .or_else(first),
            PlayerChoice::MostCardsInHand => {
                live().max_by_key(|&player| self.player(player).hand.len())
            }
            PlayerChoice::LeastCreatures => live()
                .map(|player| {
                    (
                        player,
                        self.player(player)
                            .battlefield
                            .iter()
                            .filter(|body| body.power_toughness().is_some())
                            .count(),
                    )
                })
                .filter(|&(_, count)| count <= 50)
                .max_by_key(|&(_, count)| std::cmp::Reverse(count))
                .map(|(player, _)| player),
            PlayerChoice::Pump | PlayerChoice::Default => {
                live().find(|&player| player == seat).or_else(first)
            }
        }
    }
}
