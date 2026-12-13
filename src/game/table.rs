use super::{Destination, Game, Outcome, Player, Seat};
use std::{
    ops::{Deref, DerefMut},
    slice,
};

/// Keep the common two-player board inline when copying it for the evaluator.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub(super) enum Players<'a> {
    Duel([Player<'a>; 2]),
    Table(Box<[Player<'a>]>),
}

impl<'a> Deref for Players<'a> {
    type Target = [Player<'a>];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Duel(players) => players,
            Self::Table(players) => players,
        }
    }
}

impl<'a> Players<'a> {
    pub(super) fn replaced(&mut self, replace: impl FnMut(&mut Player<'a>) -> Player<'a>) -> Self {
        match self {
            Self::Duel(players) => Self::Duel(players.each_mut().map(replace)),
            Self::Table(players) => Self::Table(players.iter_mut().map(replace).collect()),
        }
    }
}

impl DerefMut for Players<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Duel(players) => players,
            Self::Table(players) => players,
        }
    }
}

impl<'p, 'a> IntoIterator for &'p Players<'a> {
    type Item = &'p Player<'a>;
    type IntoIter = slice::Iter<'p, Player<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'p, 'a> IntoIterator for &'p mut Players<'a> {
    type Item = &'p mut Player<'a>;
    type IntoIter = slice::IterMut<'p, Player<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlayerResult {
    #[default]
    Playing,
    Lost,
    Won,
    Draw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Table {
    teams: [Option<u8>; Seat::MAX],
    shared_partners: Option<[Seat; Seat::MAX]>,
    results: [PlayerResult; Seat::MAX],
    pub(super) priority: Option<super::priority::Window>,
    pub(super) combat: Option<std::sync::Arc<Vec<super::combat::TableEngagement>>>,
}

impl<'a> Game<'a> {
    /// Set up a three- or four-player board with optional, ordinary teams.
    /// Supports manual phase progression, board inspection, and outcome queries.
    pub fn before_table_play(
        players: Vec<Player<'a>>,
        first: Seat,
        teams: &[Option<u8>],
    ) -> Result<Self, &'static str> {
        let count = players.len();
        if !(3..=Seat::MAX).contains(&count) || teams.len() != count || first as usize >= count {
            return Err("a table requires three or four players and a team setting per seat");
        }
        let mut table = Table {
            teams: [None; Seat::MAX],
            shared_partners: None,
            results: Default::default(),
            priority: None,
            combat: None,
        };
        table.teams[..count].copy_from_slice(teams);
        Ok(Self::setup_players(
            Players::Table(players.into_boxed_slice()),
            first,
            Some(table),
        ))
    }

    /// Create a Two-Headed Giant table with two pairs of teammates and 30 starting life per team.
    pub fn before_two_headed_giant(
        mut players: [Player<'a>; Seat::MAX],
        first: Seat,
        teams: [u8; Seat::MAX],
    ) -> Result<Self, &'static str> {
        let mut partners = Seat::ALL;
        for seat in Seat::ALL {
            let team = teams[seat as usize];
            let mut teammates = Seat::ALL
                .into_iter()
                .filter(|&other| other != seat && teams[other as usize] == team);
            let partner = teammates
                .next()
                .ok_or("Two-Headed Giant requires two teams of two")?;
            if teammates.next().is_some() {
                return Err("Two-Headed Giant requires two teams of two");
            }
            partners[seat as usize] = partner;
        }
        for player in &mut players {
            player.starting_life = 30;
            player.update_life_total(30);
            player.poison = 0;
        }
        let table = Table {
            teams: teams.map(Some),
            shared_partners: Some(partners),
            results: Default::default(),
            priority: None,
            combat: None,
        };
        let captain = Seat::ALL[(first as usize).min(partners[first as usize] as usize)];
        let mut game = Self::setup_players(Players::Table(Box::new(players)), captain, Some(table));
        game.starting_player = first;
        game.refresh_damage_rules();
        Ok(game)
    }

    pub fn is_two_headed_giant(&self) -> bool {
        self.table
            .as_ref()
            .is_some_and(|table| table.shared_partners.is_some())
    }

    pub(crate) fn shared_partner(&self, seat: Seat) -> Option<Seat> {
        Some(self.table.as_ref()?.shared_partners.as_ref()?[seat as usize])
    }

    pub fn is_player_turn(&self, seat: Seat) -> bool {
        self.active == seat || self.shared_partner(self.active) == Some(seat)
    }

    pub(super) fn turn_players(&self) -> impl Iterator<Item = Seat> + use<> {
        std::iter::once(self.active).chain(self.shared_partner(self.active))
    }

    pub(super) fn turn_lead(&self, seat: Seat) -> Seat {
        self.shared_partner(seat).map_or(seat, |partner| {
            Seat::ALL[(seat as usize).min(partner as usize)]
        })
    }

    pub fn seats(&self) -> &'static [Seat] {
        &Seat::ALL[..self.players.len()]
    }

    pub(crate) fn player_slots(&self) -> [Option<&Player<'a>>; Seat::MAX] {
        std::array::from_fn(|i| self.players.get(i))
    }

    pub(super) fn player_and_others(
        &mut self,
        seat: Seat,
    ) -> (&mut Player<'a>, [Option<&Player<'a>>; Seat::MAX]) {
        let index = seat as usize;
        let (before, tail) = self.players.split_at_mut(index);
        let (player, after) = tail.split_first_mut().expect("seated player");
        let others = std::array::from_fn(|i| match i.cmp(&index) {
            std::cmp::Ordering::Less => before.get(i),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => after.get(i - index - 1),
        });
        (player, others)
    }

    pub fn allied(&self, left: Seat, right: Seat) -> bool {
        (left as usize) < self.players.len()
            && (right as usize) < self.players.len()
            && (left == right
                || self.table.as_ref().is_some_and(|table| {
                    let team = table.teams[left as usize];
                    team.is_some() && team == table.teams[right as usize]
                }))
    }

    pub fn player_result(&self, seat: Seat) -> Option<PlayerResult> {
        if seat as usize >= self.players.len() {
            return None;
        }
        Some(match &self.table {
            Some(table) if table.results[seat as usize] != PlayerResult::Playing => {
                table.results[seat as usize]
            }
            Some(_) if matches!(self.outcome, Outcome::Win(winner) if self.allied(winner, seat)) => {
                PlayerResult::Won
            }
            _ => match self.outcome {
                Outcome::InProgress => PlayerResult::Playing,
                Outcome::Win(winner) if winner == seat => PlayerResult::Won,
                Outcome::Win(_) => PlayerResult::Lost,
                Outcome::Draw => PlayerResult::Draw,
            },
        })
    }

    pub fn playing_seats(&self) -> impl Iterator<Item = Seat> + '_ {
        self.seats()
            .iter()
            .copied()
            .filter(|&seat| self.player_result(seat) == Some(PlayerResult::Playing))
    }

    pub(crate) fn opponents(&self, seat: Seat) -> impl Iterator<Item = Seat> + Clone + '_ {
        self.seats().iter().copied().filter(move |&other| {
            !self.allied(seat, other)
                && (self.table.is_none()
                    || self.player_result(other) == Some(PlayerResult::Playing))
        })
    }

    pub(super) fn turn_order(&self) -> impl Iterator<Item = Seat> + use<> {
        let partner = self.shared_partner(self.active);
        std::iter::once(self.active).chain(partner).chain(
            self.seat_order_from(self.active)
                .skip(1)
                .filter(move |&seat| Some(seat) != partner),
        )
    }

    pub(super) fn seat_order_from(&self, first: Seat) -> impl Iterator<Item = Seat> + use<> {
        let seats = self.seats();
        let index = first as usize;
        seats[index..].iter().chain(&seats[..index]).copied()
    }

    pub fn next_regular_player(&self, after: Seat) -> Option<Seat> {
        let seats = self.seats();
        let index = seats.iter().position(|&s| s == after)? + 1;
        let partner = self.shared_partner(after);
        seats[index..]
            .iter()
            .chain(&seats[..index])
            .copied()
            .find(|&seat| {
                self.player_result(seat) == Some(PlayerResult::Playing)
                    && partner.is_none_or(|member| seat != member && seat != after)
            })
    }

    /// Record a completed individual result while the rest of the table can keep playing.
    pub fn finish_table_winner(&mut self, seat: Seat) -> Result<(), &'static str> {
        if self.table.is_none() || self.player_result(seat) != Some(PlayerResult::Playing) {
            return Err("expected a player still playing at a multiplayer table");
        }
        self.table.as_mut().expect("multiplayer table").results[seat as usize] = PlayerResult::Won;
        Ok(())
    }

    pub fn end_reason(&self) -> Option<super::GameEndReason> {
        self.end_reason
    }

    /// Apply a confirmed concession from the local match view. After the local
    /// players have lost, the same action ends the match for the remaining seats.
    pub fn concede_or_leave(&mut self, local: &[Seat]) -> Result<super::MatchExit, &'static str> {
        use super::{Controller, GameEndReason, MatchExit};
        if self.outcome != Outcome::InProgress || local.is_empty() {
            return Ok(MatchExit::Close);
        }
        for &seat in local {
            if !self.seats().contains(&seat) || self.player(seat).controller != Controller::Human {
                return Err("expected locally controlled human seats");
            }
        }

        if local
            .iter()
            .any(|&seat| self.player_result(seat) == Some(PlayerResult::Playing))
        {
            for &seat in local {
                self.concede(seat);
            }
        } else {
            // Forge awards wins to each surviving player when a host leaves.
            let table = self
                .table
                .as_mut()
                .expect("surviving players at a multiplayer table");
            for result in &mut table.results[..self.players.len()] {
                if *result == PlayerResult::Playing {
                    *result = PlayerResult::Won;
                }
            }
            self.outcome = self
                .seats()
                .iter()
                .copied()
                .find(|&seat| self.player_result(seat) == Some(PlayerResult::Won))
                .map_or(Outcome::Draw, Outcome::Win);
            self.end_reason = Some(GameEndReason::AllHumansLost);
            self.reset_table_priority();
            self.place_priority_triggers();
        }
        Ok(MatchExit::Stay)
    }

    pub(super) fn set_table_losses(&mut self, losses: [bool; Seat::MAX]) -> bool {
        let mut changed = false;
        for &seat in self.seats() {
            let team_lost = self
                .shared_partner(seat)
                .is_some_and(|other| losses[other as usize]);
            if (losses[seat as usize] || team_lost)
                && self.player_result(seat) == Some(PlayerResult::Playing)
            {
                self.leave_table(seat);
                changed = true;
            }
        }
        self.settle_table();
        changed
    }

    pub(super) fn leave_table(&mut self, seat: Seat) {
        let monarch = self.monarch() == Some(seat);
        let initiative = self.initiative() == Some(seat);
        let initiative_edition = self
            .player(seat)
            .initiative_effect
            .map(|(_, edition)| edition);
        let table = self.table.as_mut().expect("multiplayer table");
        table.results[seat as usize] = PlayerResult::Lost;
        self.turn_control.remove_player(seat);
        self.pending_extra.retain(|(owner, _)| *owner != seat);
        self.pending_triggers[seat as usize].clear();
        self.next_upkeep_draws[seat as usize] = 0;
        self.next_upkeep_rebounds[seat as usize].clear();
        self.end_step_land_untaps[seat as usize].clear();
        self.end_step_card_returns[seat as usize].clear();
        self.end_step_tokens[seat as usize].clear();
        self.pacts.due[seat as usize].clear();
        let exiled_spells = self.stack.remove_player(seat);
        for (index, player) in self.players.iter_mut().enumerate() {
            let fallback = Seat::ALL[index];
            let remains = |card: &super::Card| card.owner.unwrap_or(fallback) != seat;
            player.hand.retain(remains);
            player.library.retain(remains);
            player.graveyard.retain(remains);
            player.exile.retain(remains);
            player.command_zone.retain(remains);
            player.attraction_deck.retain(remains);
            player.junkyard.retain(remains);
            player.battlefield.retain(|body| remains(&body.card));
            player.phased.retain(|entry| remains(&entry.body.card));
        }
        self.expire_control_for(seat);
        // A non-owned permanent controlled by a leaving seat moves out after its control effect ends.
        let player = self.player_mut(seat);
        let bodies = std::mem::take(&mut player.battlefield).into_iter().chain(
            std::mem::take(&mut player.phased)
                .into_iter()
                .map(|entry| entry.body),
        );
        for mut body in bodies {
            let components = body.take_merged_components();
            if components.is_empty() {
                self.move_card(seat, body.into_physical_card(), Destination::Exile);
            } else {
                for card in components
                    .into_iter()
                    .filter(|card| card.owner != Some(seat))
                {
                    self.move_card(seat, card, Destination::Exile);
                }
            }
        }
        for card in exiled_spells {
            self.move_card(seat, card, Destination::Exile);
        }
        if monarch || initiative {
            let successor = if self.player_result(self.active) == Some(PlayerResult::Playing) {
                Some(self.active)
            } else {
                self.next_regular_player(self.active)
            };
            if let Some(successor) = successor {
                if monarch {
                    self.become_monarch(successor);
                }
                if initiative {
                    self.take_initiative(successor, initiative_edition.unwrap_or("CLB"));
                }
            }
        }
        self.refresh_land_types();
    }

    pub(super) fn settle_table(&mut self) {
        let eligible = || {
            self.seats().iter().copied().filter(|&seat| {
                matches!(
                    self.player_result(seat),
                    Some(PlayerResult::Playing | PlayerResult::Won)
                )
            })
        };
        let Some(winner) = eligible().next() else {
            self.outcome = Outcome::Draw;
            return;
        };
        if eligible().any(|seat| !self.allied(winner, seat)) {
            return;
        }
        let table = self.table.as_mut().expect("multiplayer table");
        for result in &mut table.results[..self.players.len()] {
            if *result == PlayerResult::Playing {
                *result = PlayerResult::Won;
            }
        }
        self.outcome = Outcome::Win(winner);
    }
}

#[cfg(test)]
mod tests {
    use super::{Game, Player, PlayerResult};
    use crate::game::{
        Card, Outcome, Phase,
        Seat::{Four, One, Three, Two},
        Target,
        card_identity::PlayerZone,
        damage::DamageSource,
        depths::PermanentRef,
    };

    #[test]
    fn damage_and_infect_update_the_team_and_checkpoint_restore_resets_both_members() {
        let mut game = Game::before_two_headed_giant(
            std::array::from_fn(|_| Player::default()),
            One,
            [0, 0, 1, 1],
        )
        .unwrap();
        let mut history = game.checkpoint_history();
        let mark = history.capture(&game).unwrap();

        let mut card = Card::plain("Damage source");
        game.deal_damage(
            Target::Player(Four),
            4,
            true,
            DamageSource::spell(One, &card, 0),
        );
        card.keywords.infect = true;
        game.deal_damage(
            Target::Player(Three),
            2,
            true,
            DamageSource::spell(Two, &card, 1),
        );
        assert_eq!((game.player(Three).life, game.player(Four).life), (26, 26));
        assert_eq!(
            (game.player(Three).poison, game.player(Four).poison),
            (2, 2)
        );
        assert_eq!((game.player(One).life, game.player(One).poison), (30, 0));

        assert!(history.restore(&mut game, &mark));
        assert_eq!((game.player(Three).life, game.player(Four).life), (30, 30));
        assert_eq!(
            (game.player(Three).poison, game.player(Four).poison),
            (0, 0)
        );
    }

    #[test]
    fn eliminating_a_seat_advances_the_schedule_and_undo_restores_the_team() {
        let teams = [Some(0), Some(1), Some(0), Some(2)];
        let mut game = Game::before_table_play(vec![Player::default(); 4], One, &teams).unwrap();
        let mut history = game.checkpoint_history();
        let mark = history.capture(&game).unwrap();

        game.concede(Two);
        assert_eq!(game.outcome, Outcome::InProgress);
        assert_eq!(game.next_scheduled_turn(), (Three, false));
        assert_eq!(game.next_scheduled_turn(), (Four, false));

        game.set_life_total(Four, 0);
        assert_eq!(game.outcome, Outcome::Win(One));
        assert_eq!(game.player_result(One), Some(PlayerResult::Won));
        assert_eq!(game.player_result(Three), Some(PlayerResult::Won));
        assert!(history.restore(&mut game, &mark));
        assert_eq!(game.outcome, Outcome::InProgress);
        assert_eq!(game.player_result(Two), Some(PlayerResult::Playing));
        assert_eq!(game.player_result(Four), Some(PlayerResult::Playing));
        assert_eq!(game.next_scheduled_turn(), (Two, false));
        assert!(game.allied(One, Three));
    }

    #[test]
    fn third_and_fourth_players_take_turns_and_trigger_opposing_draw_watchers() {
        let player = Player {
            library: vec![Card::plain("Drawn card"); 4],
            ..Player::default()
        };
        let mut game =
            Game::before_table_play(vec![player; 4], Two, &[None, Some(0), Some(0), None]).unwrap();
        for (seat, damage) in [(One, 1), (Two, 6), (Four, 2)] {
            let mut watcher = Card::plain("Draw watcher");
            watcher.draw_triggers = [crate::game::draw::Trigger {
                subject: crate::game::draw::DrawSubject::OpponentDraws,
                number: None,
                first_in_draw_step: None,
                effect: crate::game::draw::TriggerEffect::DamageDrawer(damage),
            }]
            .into();
            game.add_card_to_zone(seat, PlayerZone::Battlefield, watcher);
        }
        let mut upkeep = Card::plain("Upkeep draw");
        upkeep.controller_upkeep_draw = Some(1);
        game.add_card_to_zone(Three, PlayerZone::Battlefield, upkeep);
        for _ in 0..7 {
            game.add_card_to_zone(Three, PlayerZone::Hand, Card::plain("Opening card"));
        }

        game.advance().unwrap();
        assert_eq!(game.phase, Phase::Draw);
        while !game.stack.is_empty() {
            game.resolve_top().unwrap();
        }
        assert_eq!(game.player(Two).hand.len(), 1);

        game.phase = Phase::End;
        game.advance().unwrap();
        assert_eq!((game.active, game.phase), (Three, Phase::Upkeep));
        assert!(game.advance().is_err());
        while !game.stack.is_empty() {
            game.resolve_top().unwrap();
        }
        assert_eq!(game.player(Three).life, 17);
        game.advance().unwrap();
        assert_eq!(game.phase, Phase::Draw);
        while !game.stack.is_empty() {
            game.resolve_top().unwrap();
        }
        assert_eq!(game.player(Three).life, 14);
        assert_eq!(game.player(Three).hand.len(), 9);

        for phase in [
            Phase::Main1,
            Phase::Combat,
            Phase::CombatEnd,
            Phase::Main2,
            Phase::End,
            Phase::Upkeep,
        ] {
            game.advance().unwrap();
            assert_eq!(game.phase, phase);
        }
        assert_eq!(game.active, Four);
        assert_eq!(game.player(Three).hand.len(), 7);
        assert_eq!(game.player(Three).graveyard.len(), 2);
        game.advance().unwrap();
        while !game.stack.is_empty() {
            game.resolve_top().unwrap();
        }
        assert_eq!(game.player(Four).life, 13);
        assert_eq!(game.player(Four).hand.len(), 1);
    }

    #[test]
    fn departing_player_removes_owned_cards_and_returns_borrowed_permanents() {
        let mut game =
            Game::before_table_play(vec![Player::default(); 4], Four, &[None; 4]).unwrap();
        let donated = game.add_card_to_zone(
            Three,
            PlayerZone::Battlefield,
            Card::plain("Owned by Three"),
        );
        let borrowed =
            game.add_card_to_zone(One, PlayerZone::Battlefield, Card::plain("Owned by One"));
        let in_hand = game.add_card_to_zone(Three, PlayerZone::Hand, Card::plain("Third hand"));
        game.gain_control(
            PermanentRef {
                controller: Three,
                id: game.player(Three).battlefield[0].id,
            },
            Two,
            false,
        );
        game.gain_control(
            PermanentRef {
                controller: One,
                id: game.player(One).battlefield[0].id,
            },
            Three,
            true,
        );
        assert_eq!(game.player(Two).battlefield[0].card.game_id, Some(donated));
        assert_eq!(
            game.player(Three).battlefield[0].card.game_id,
            Some(borrowed)
        );

        game.become_monarch(Three);
        game.concede(Three);
        assert_eq!(game.outcome, Outcome::InProgress);
        assert_eq!(game.monarch(), Some(Four));
        assert!(game.card_by_id(donated).is_none());
        assert!(game.card_by_id(in_hand).is_none());
        assert_eq!(game.player(One).battlefield[0].card.game_id, Some(borrowed));
    }
}
