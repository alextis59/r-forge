//! Stream a match to a connected netplay peer.
mod combat;
mod damage;
mod embedded;
mod peer;
mod priority;
mod session;
mod stream;
mod table;
mod view;

pub use embedded::{EmbeddedCall, EmbeddedClient, EmbeddedMatch, EmbeddedUpdate};
pub use session::{MatchSession, SeatConnection};
pub(super) use table::TableView;
pub use table::{HostedTable, TableMatchInfo};

use super::{
    Event, JavaString,
    gui::{Arguments, GuiEvent, InlineArguments, game_view::GameSnapshot},
    invalid,
    lobby::ConnectionId,
    object_stream::Object,
    server::{Receive, Server},
};
use crate::{
    ai_timeout::Sessions,
    duel::{AiPolicy, play_ai_phase},
    game::{CombatStep, Controller, Game, Outcome, Phase, Seat},
};
use peer::Peer;
use priority::RemotePriority;
use std::io;
use stream::ViewStream;

const MAX_PEER_MESSAGES_PER_POLL: usize = 8;

#[derive(Default)]
struct PendingReply {
    request: Option<i32>,
    value: Option<Object>,
}

impl PendingReply {
    fn open(&mut self, id: i32) {
        self.request = Some(id);
        self.value = None;
    }

    fn receive(&mut self, id: i32, value: Object) {
        if self.request == Some(id) && self.value.is_none() {
            self.value = Some(value);
        }
    }

    fn take(&mut self) -> Option<Object> {
        let value = self.value.take()?;
        self.request = None;
        Some(value)
    }

    fn waiting(&self) -> bool {
        self.value.is_none()
    }
}

pub struct MatchInfo {
    pub id: i32,
    pub title: JavaString,
    pub players: [JavaString; 2],
    pub viewer: Seat,
}

/// Identifies the table and whose private information the snapshot may include.
pub struct SnapshotInfo<'a> {
    pub id: i32,
    pub title: &'a JavaString,
    pub players: &'a [JavaString],
    pub viewer: Seat,
}

pub fn snapshot_for_viewer(
    game: &Game,
    info: &SnapshotInfo<'_>,
    sequence: i64,
) -> io::Result<GameSnapshot> {
    view::build_snapshot(game, info, sequence, None)
}

/// Keeps the phase loop and the assigned viewer's latest full state on the same thread.
pub struct HostedMatch<'game, 'cards> {
    game: &'game mut Game<'cards>,
    info: &'game MatchInfo,
    peer: Option<ConnectionId>,
    stream: ViewStream,
    sessions: Sessions,
    policies: [AiPolicy; 2],
    seed: u64,
    remote: Option<RemotePriority>,
}

impl<'game, 'cards> HostedMatch<'game, 'cards> {
    pub fn start(
        server: &mut Server,
        peer: ConnectionId,
        game: &'game mut Game<'cards>,
        info: &'game MatchInfo,
        policies: [AiPolicy; 2],
        seed: u64,
    ) -> io::Result<Self> {
        Self::start_with_control(
            &mut Peer::Tcp(server, peer),
            game,
            info,
            policies,
            seed,
            None,
        )
    }

    /// Give the assigned remote seat control of its priority and combat decisions.
    pub fn start_with_remote_priority(
        server: &mut Server,
        peer: ConnectionId,
        game: &'game mut Game<'cards>,
        info: &'game MatchInfo,
        policies: [AiPolicy; 2],
        seed: u64,
    ) -> io::Result<Self> {
        Self::start_with_control(
            &mut Peer::Tcp(server, peer),
            game,
            info,
            policies,
            seed,
            Some(RemotePriority::default()),
        )
    }

    fn start_with_control(
        peer: &mut Peer<'_>,
        game: &'game mut Game<'cards>,
        info: &'game MatchInfo,
        policies: [AiPolicy; 2],
        seed: u64,
        remote: Option<RemotePriority>,
    ) -> io::Result<Self> {
        if game.seats().len() != 2 {
            return Err(invalid("the match host requires two players"));
        }
        if remote.is_some() {
            game.player_mut(info.viewer).controller = Controller::Human;
        }
        let snapshot = view::snapshot(game, info, 0, remote.as_ref())?;
        let stream = ViewStream::open(peer, snapshot, info.viewer)?;
        game.observe_events(true);
        let mut host = Self {
            game,
            info,
            peer: peer.connection(),
            stream,
            sessions: Sessions::default(),
            policies,
            seed,
            remote,
        };
        if host.outcome() != Outcome::InProgress {
            host.send_end(peer)?;
        }
        Ok(host)
    }

    pub fn outcome(&self) -> Outcome {
        self.game.outcome
    }

    pub fn waiting_for_input(&self) -> bool {
        self.remote.as_ref().is_some_and(RemotePriority::waiting)
    }

    fn connection_id(&self) -> ConnectionId {
        self.peer.expect("TCP match connection")
    }

    /// Drain ready messages without pausing the game. A batch of resync requests gets one snapshot.
    pub fn poll_peer(&mut self, server: &mut Server) -> io::Result<()> {
        self.poll_peer_activity(server).map(|_| ())
    }

    fn poll_peer_activity(&mut self, server: &mut Server) -> io::Result<bool> {
        let mut resync = false;
        let mut heartbeat = false;
        let mut active = false;
        let peer = self.connection_id();
        for _ in 0..MAX_PEER_MESSAGES_PER_POLL {
            match server.poll(peer)? {
                Receive::Idle => break,
                Receive::Closed => return Err(io::ErrorKind::NotConnected.into()),
                Receive::Event(Event::Heartbeat) => {
                    active = true;
                    heartbeat = true;
                }
                Receive::Event(Event::Gui(event)) if event.method == "requestResync" => {
                    if !event.object_arguments()?.is_empty() {
                        return Err(invalid("resync request carries arguments"));
                    }
                    active = true;
                    resync = true;
                }
                Receive::Event(Event::Gui(event)) => {
                    active = true;
                    self.receive_player_input(&mut Peer::Tcp(server, peer), event.player_input())?;
                }
                Receive::Event(Event::Reply { id, value }) => {
                    active = true;
                    if let Some(remote) = &mut self.remote {
                        remote.receive_reply(id, value);
                    }
                }
                Receive::Event(_) => active = true,
            }
        }
        if resync {
            if let Some(remote) = &mut self.remote
                && !remote.has_reply_prompt()
            {
                remote.reset_prompt();
            }
            self.send_snapshot(&mut Peer::Tcp(server, peer))?;
        }
        if heartbeat {
            server.send(peer, &Event::Heartbeat)?;
        }
        Ok(active)
    }

    /// Resume the same view at its current sequence on a replacement connection.
    /// The caller must have authorized this connection for the assigned seat.
    pub fn resume(&mut self, server: &mut Server, peer: ConnectionId) -> io::Result<()> {
        self.rebind(server, peer, false)
    }

    fn rebind(
        &mut self,
        server: &mut Server,
        peer: ConnectionId,
        open_view: bool,
    ) -> io::Result<()> {
        let open = if open_view {
            Some(self.stream.viewer(self.info.viewer)?)
        } else {
            None
        };
        self.send_snapshot(&mut Peer::Tcp(server, peer))?;
        if let Some(viewer) = open {
            let open = call(
                "openView",
                self.event_id()?,
                &[view::collection(vec![viewer])],
            )?;
            server.send(peer, &Event::Gui(open))?;
        }
        let previous = self.connection_id();
        if previous != peer {
            server.disconnect(previous);
            self.peer = Some(peer);
            if let Some(remote) = &mut self.remote {
                remote.reset_connection();
            }
        }
        if self.outcome() != Outcome::InProgress {
            self.send_end(&mut Peer::Tcp(server, peer))?;
        }
        Ok(())
    }

    /// Play and publish the next step when its controller is ready.
    /// The latest view remains available after a send failure.
    pub fn step(&mut self, server: &mut Server) -> io::Result<Outcome> {
        self.step_with(&mut Peer::Tcp(server, self.connection_id()))
    }

    fn step_with(&mut self, peer: &mut Peer<'_>) -> io::Result<Outcome> {
        if self.outcome() != Outcome::InProgress {
            return Ok(self.outcome());
        }
        let prompt_was_open = self.remote.as_ref().is_some_and(RemotePriority::is_open);
        let had_selection = self
            .remote
            .as_ref()
            .is_some_and(RemotePriority::has_selection);
        let previous_window = self
            .remote
            .as_ref()
            .and_then(|remote| remote.window(self.game));
        if !self.advance_with_input(peer)? {
            return Ok(self.outcome());
        }
        let owner = self
            .remote
            .as_ref()
            .and_then(|remote| remote.input_owner(self.game));
        let has_remote_input = owner == Some(self.info.viewer);
        let window = self
            .remote
            .as_ref()
            .and_then(|remote| remote.window(self.game));
        if let Some(remote) = &mut self.remote {
            match owner {
                None => *remote = RemotePriority::default(),
                Some(holder) if holder != self.info.viewer => remote.close_prompt(),
                Some(_) => {}
            }
            if window != previous_window {
                remote.reset_prompt();
            }
        }
        let sequence = self.stream.next_sequence()?;
        let snapshot = view::snapshot(self.game, self.info, sequence, self.remote.as_ref())?;
        self.stream
            .publish(peer, snapshot, &self.game.take_events(), false)?;
        let has_selection = self
            .remote
            .as_ref()
            .is_some_and(RemotePriority::has_selection);
        if had_selection && !has_selection {
            self.clear_target_selection(peer)?;
            if has_remote_input && previous_window == window {
                self.open_remote_prompt(peer)?;
            }
        }
        if has_remote_input
            && self
                .remote
                .as_ref()
                .is_some_and(RemotePriority::needs_combat_prompt)
        {
            self.open_remote_prompt(peer)?;
        }
        if prompt_was_open && !self.remote.as_ref().is_some_and(RemotePriority::is_open) {
            self.disable_remote_buttons(peer)?;
        }
        if self.outcome() != Outcome::InProgress {
            self.send_end(peer)?;
        }
        Ok(self.outcome())
    }

    fn play_phase(&mut self) -> io::Result<()> {
        if self.game.phase == Phase::Combat && self.game.combat_step != CombatStep::Begin {
            return self.finish_released_combat_step();
        }
        play_ai_phase(self.game, &self.sessions, &self.policies, self.seed)
            .map_err(io::Error::other)
    }

    fn release_remote_player(&mut self) {
        if self.remote.take().is_some() {
            self.game.player_mut(self.info.viewer).controller = Controller::Ai;
        }
    }

    fn send_snapshot(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        self.stream.send_snapshot(peer)
    }

    fn send_end(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        self.stream.send_end(peer)
    }

    fn event_id(&mut self) -> io::Result<i32> {
        self.stream.event_id()
    }
}

/// Run the ordinary native AI phase loop and stream its state to a single assigned seat.
pub fn stream_ai_match(
    server: &mut Server,
    peer: ConnectionId,
    game: &mut Game<'_>,
    info: &MatchInfo,
    policies: [AiPolicy; 2],
    seed: u64,
) -> io::Result<Outcome> {
    let mut host = HostedMatch::start(server, peer, game, info, policies, seed)?;
    while host.outcome() == Outcome::InProgress {
        host.poll_peer(server)?;
        host.step(server)?;
    }
    Ok(host.outcome())
}

fn call(method: &str, id: i32, arguments: &[super::object_stream::Object]) -> io::Result<GuiEvent> {
    Ok(GuiEvent {
        id,
        method: method.to_owned(),
        arguments: Arguments::Inline(InlineArguments::from_objects(arguments)?),
    })
}
