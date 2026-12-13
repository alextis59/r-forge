use super::{HostedMatch, MatchInfo, Peer, RemotePriority};
use crate::{
    duel::AiPolicy,
    game::{Game, GameEvent, Outcome},
    netplay::{
        gui::{PlayerInput, delta::DecodedDelta, game_view::GameSnapshot},
        object_stream::Object,
    },
};
use std::io;

/// A GUI method and its in-memory arguments.
#[derive(Clone, Copy, Debug)]
pub struct EmbeddedCall<'a> {
    pub id: i32,
    pub method: &'a str,
    pub arguments: &'a [Object],
}

pub enum EmbeddedUpdate<'a> {
    Snapshot(&'a GameSnapshot),
    Delta {
        state: &'a DecodedDelta,
        events: &'a [GameEvent],
    },
    Gui(EmbeddedCall<'a>),
}

pub trait EmbeddedClient {
    fn receive(&mut self, update: EmbeddedUpdate<'_>) -> io::Result<()>;

    /// Return the answer before the current input is allowed to complete.
    fn request(&mut self, call: EmbeddedCall<'_>) -> io::Result<Object>;

    /// Supply the next control input or return `None` when the caller should yield.
    fn await_input(&mut self) -> io::Result<Option<PlayerInput>>;
}

/// Drives the hosted rules on the thread that calls `step`.
pub struct EmbeddedMatch<'game, 'cards> {
    host: HostedMatch<'game, 'cards>,
}

impl<'game, 'cards> EmbeddedMatch<'game, 'cards> {
    pub fn start(
        client: &mut dyn EmbeddedClient,
        game: &'game mut Game<'cards>,
        info: &'game MatchInfo,
        policies: [AiPolicy; 2],
        seed: u64,
    ) -> io::Result<Self> {
        let host = HostedMatch::start_with_control(
            &mut Peer::Embedded(client),
            game,
            info,
            policies,
            seed,
            Some(RemotePriority::default()),
        )?;
        Ok(Self { host })
    }

    pub fn outcome(&self) -> Outcome {
        self.host.outcome()
    }

    pub fn step(&mut self, client: &mut dyn EmbeddedClient) -> io::Result<Outcome> {
        let mut peer = Peer::Embedded(client);
        if !self.host.waiting_for_input() {
            self.host.step_with(&mut peer)?;
        }
        if self.host.outcome() == Outcome::InProgress
            && self.host.waiting_for_input()
            && let Some(input) = client.await_input()?
        {
            let mut peer = Peer::Embedded(client);
            self.host.receive_player_input(&mut peer, Ok(Some(input)))?;
            self.host.step_with(&mut peer)?;
        }
        Ok(self.host.outcome())
    }
}

impl Drop for EmbeddedMatch<'_, '_> {
    fn drop(&mut self) {
        self.host.game.observe_events(false);
    }
}
