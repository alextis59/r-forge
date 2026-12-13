use super::{
    MAX_PEER_MESSAGES_PER_POLL, Peer, SnapshotInfo, ViewStream, priority::button_arguments,
    snapshot_for_viewer,
};
use crate::{
    duel::PriorityPlay,
    game::{Controller, Game, GameEvent, MatchExit, Outcome, PlayerResult, Seat},
    netplay::{
        Event, JavaString,
        gui::{PlayerInput, player_reference},
        invalid,
        lobby::ConnectionId,
        object_stream::Value,
        server::{Receive, Server},
    },
};
use std::{io, sync::Arc};

/// A separate wire snapshot and delta sequence for one viewer of an AI table.
pub(in crate::netplay) struct TableView<'a> {
    peer: ConnectionId,
    info: SnapshotInfo<'a>,
    stream: ViewStream,
    priority_prompt: bool,
    ended: bool,
}

impl<'a> TableView<'a> {
    pub(in crate::netplay) fn open(
        server: &mut Server,
        peer: ConnectionId,
        game: &Game,
        info: SnapshotInfo<'a>,
    ) -> io::Result<Self> {
        let snapshot = snapshot_for_viewer(game, &info, 0)?;
        let stream = ViewStream::open(&mut Peer::Tcp(server, peer), snapshot, info.viewer)?;
        Ok(Self {
            peer,
            info,
            stream,
            priority_prompt: false,
            ended: false,
        })
    }

    pub(in crate::netplay) fn poll(&mut self, server: &mut Server) -> io::Result<()> {
        self.poll_input(server, false).map(|_| ())
    }

    fn poll_input(
        &mut self,
        server: &mut Server,
        accepts_input: bool,
    ) -> io::Result<Option<PlayerInput>> {
        let mut resync = false;
        let mut input = None;
        for _ in 0..MAX_PEER_MESSAGES_PER_POLL {
            match server.poll(self.peer)? {
                Receive::Idle => break,
                Receive::Closed => return Err(io::ErrorKind::NotConnected.into()),
                Receive::Event(Event::Heartbeat) => server.send(self.peer, &Event::Heartbeat)?,
                Receive::Event(Event::Gui(event)) if event.method == "requestResync" => {
                    if !event.object_arguments()?.is_empty() {
                        return Err(invalid("resync request carries arguments"));
                    }
                    resync = true;
                }
                Receive::Event(Event::Gui(event)) if accepts_input && !self.ended => {
                    match event.player_input()? {
                        Some(PlayerInput::Concede) => input = Some(PlayerInput::Concede),
                        Some(PlayerInput::Pass) if self.priority_prompt && input.is_none() => {
                            input = Some(PlayerInput::Pass);
                        }
                        _ => {}
                    }
                }
                Receive::Event(_) => {}
            }
        }
        if resync {
            self.stream
                .send_snapshot(&mut Peer::Tcp(server, self.peer))?;
        }
        Ok(input)
    }

    fn set_priority_prompt(&mut self, peer: &mut Peer<'_>, open: bool) -> io::Result<()> {
        if self.priority_prompt == open {
            return Ok(());
        }
        let viewer = player_reference(self.info.viewer as i32);
        if open {
            peer.call(
                self.stream.event_id()?,
                "showPromptMessage",
                &[
                    viewer.clone(),
                    Some(Arc::new(Value::Text(JavaString::from("Pass priority.")))),
                    None,
                ],
            )?;
        }
        peer.call(
            self.stream.event_id()?,
            "updateButtons",
            &button_arguments(viewer, "Pass", open, None),
        )?;
        self.priority_prompt = open;
        Ok(())
    }

    pub(in crate::netplay) fn publish(
        &mut self,
        server: &mut Server,
        game: &Game,
        events: &[GameEvent],
    ) -> io::Result<()> {
        let mut peer = Peer::Tcp(server, self.peer);
        let snapshot = snapshot_for_viewer(game, &self.info, self.stream.next_sequence()?)?;
        self.stream.publish(&mut peer, snapshot, events, true)?;
        if game.outcome != Outcome::InProgress && !self.ended {
            self.set_priority_prompt(&mut peer, false)?;
            self.stream.send_end(&mut peer)?;
            self.ended = true;
        }
        Ok(())
    }
}

pub struct TableMatchInfo<'a> {
    pub id: i32,
    pub title: &'a JavaString,
    pub players: &'a [JavaString],
    pub local_players: &'a [Seat],
}

/// A multiplayer table with local controls and individually assigned remote views.
pub struct HostedTable<'game, 'cards> {
    game: &'game mut Game<'cards>,
    local_players: &'game [Seat],
    peers: Vec<TableView<'game>>,
}

impl<'game, 'cards> HostedTable<'game, 'cards> {
    pub fn start(
        server: &mut Server,
        game: &'game mut Game<'cards>,
        info: TableMatchInfo<'game>,
        remote: &[(Seat, ConnectionId)],
    ) -> io::Result<Self> {
        if game.seats().len() < 3 || game.seats().len() != info.players.len() {
            return Err(invalid("expected a multiplayer match roster"));
        }
        let mut assigned = [false; Seat::MAX];
        for seat in info
            .local_players
            .iter()
            .copied()
            .chain(remote.iter().map(|&(seat, _)| seat))
        {
            if !game.seats().contains(&seat)
                || std::mem::replace(&mut assigned[seat as usize], true)
            {
                return Err(invalid("table control requires a distinct seated player"));
            }
        }
        for (index, &(_, peer)) in remote.iter().enumerate() {
            if !server.is_connected(peer) || remote[..index].iter().any(|&(_, other)| peer == other)
            {
                return Err(invalid("table control requires a distinct connected peer"));
            }
        }
        for &seat in game.seats() {
            if assigned[seat as usize] {
                game.player_mut(seat).controller = Controller::Human;
            }
        }
        let peers = remote
            .iter()
            .map(|&(viewer, peer)| {
                TableView::open(
                    server,
                    peer,
                    game,
                    SnapshotInfo {
                        id: info.id,
                        title: info.title,
                        players: info.players,
                        viewer,
                    },
                )
            })
            .collect::<io::Result<_>>()?;
        game.observe_events(true);
        let mut table = Self {
            game,
            local_players: info.local_players,
            peers,
        };
        table.publish(server)?;
        Ok(table)
    }

    pub fn game(&self) -> &Game<'cards> {
        self.game
    }

    pub fn concede_or_leave(&mut self, server: &mut Server) -> io::Result<MatchExit> {
        let exit = self
            .game
            .concede_or_leave(self.local_players)
            .map_err(invalid)?;
        self.publish(server)?;
        Ok(exit)
    }

    /// Apply a local play or pass and publish the resulting priority and view.
    pub fn local_priority(
        &mut self,
        server: &mut Server,
        seat: Seat,
        play: Option<PriorityPlay>,
    ) -> io::Result<()> {
        let chooser = self.game.decision_controller(seat);
        if !self.local_players.contains(&chooser) {
            return Err(invalid("that player is not controlled by the local view"));
        }
        match play {
            Some(play) => self.game.play_priority_action_by(chooser, seat, play),
            None => self.game.pass_priority_by(chooser, seat),
        }
        .map_err(invalid)?;
        self.publish(server)
    }

    /// Receive remote passes and concessions, then advance one AI priority decision.
    pub fn tick(
        &mut self,
        server: &mut Server,
        policy: crate::duel::AiPolicy,
    ) -> io::Result<Outcome> {
        for view in &mut self.peers {
            let input = view.poll_input(server, true)?;
            let seat = view.info.viewer;
            if self.game.outcome != Outcome::InProgress
                || self.game.player_result(seat) != Some(PlayerResult::Playing)
            {
                continue;
            }
            match input {
                Some(PlayerInput::Pass) => {
                    if let Some(holder) = self.game.priority_player()
                        && self.game.decision_controller(holder) == seat
                    {
                        self.game.pass_priority_by(seat, holder).map_err(invalid)?;
                    }
                }
                Some(PlayerInput::Concede) => self.game.concede(seat),
                _ => {}
            }
        }
        if let Some(seat) = self.game.priority_player()
            && self
                .game
                .player(self.game.decision_controller(seat))
                .controller
                == Controller::Ai
        {
            if let Some(play) = crate::duel::choose_priority_play(self.game, seat, policy) {
                self.game
                    .play_priority_action(seat, play)
                    .map_err(invalid)?;
            } else {
                self.game.pass_priority(seat).map_err(invalid)?;
            }
        }
        self.publish(server)?;
        Ok(self.game.outcome)
    }

    fn publish(&mut self, server: &mut Server) -> io::Result<()> {
        let events = self.game.take_events();
        let priority = self
            .game
            .priority_player()
            .map(|seat| self.game.decision_controller(seat));
        let mut first_error = None;
        for view in &mut self.peers {
            let sent = view.publish(server, self.game, &events).and_then(|()| {
                view.set_priority_prompt(
                    &mut Peer::Tcp(server, view.peer),
                    priority == Some(view.info.viewer),
                )
            });
            if let Err(error) = sent
                && first_error.is_none()
            {
                first_error = Some(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    }
}

impl Drop for HostedTable<'_, '_> {
    fn drop(&mut self) {
        self.game.observe_events(false);
    }
}
