use crate::duel::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Constructed,
    Commander,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Game {
    pub index: usize,
    pub players: u8,
    pub format: Format,
    pub seed: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Schedule {
    /// Counts for two-, three-, and four-player games.
    pub games: [usize; 3],
    pub commander_percent: u8,
    pub seed: u64,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            games: [3, 0, 0],
            commander_percent: 30,
            seed: 1,
        }
    }
}

impl Schedule {
    pub fn plan(self) -> Result<Vec<Game>, &'static str> {
        if self.commander_percent > 100 {
            return Err("Commander percentage must be between 0 and 100");
        }
        let total = self
            .games
            .into_iter()
            .try_fold(0usize, usize::checked_add)
            .ok_or("batch game count is too large")?;
        let mut players = Vec::new();
        players
            .try_reserve_exact(total)
            .map_err(|_| "batch game count is too large")?;
        for (count, players_per_game) in self.games.into_iter().zip([2, 3, 4]) {
            players.extend(std::iter::repeat_n(players_per_game, count));
        }
        let mut rng = Rng::new(self.seed);
        rng.shuffle(&mut players);
        let mut games = Vec::new();
        games
            .try_reserve_exact(total)
            .map_err(|_| "batch game count is too large")?;
        games.extend(
            players
                .into_iter()
                .enumerate()
                .map(|(index, players)| Game {
                    index,
                    players,
                    format: Format::Constructed,
                    seed: self.seed.wrapping_add(index as u64),
                }),
        );
        if total > 0 && self.commander_percent > 0 {
            let mut indices: Vec<_> = (0..total).collect();
            rng.shuffle(&mut indices);
            let commanders = ((total as u128 * u128::from(self.commander_percent)) / 100) as usize;
            for index in indices.into_iter().take(commanders.max(1)) {
                games[index].format = Format::Commander;
            }
        }
        Ok(games)
    }
}
