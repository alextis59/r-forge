//! Run a complete AI match with local or TCP observers.
pub mod schedule;
use super::{
    Event, JavaString,
    client::{Client, Login, MatchNotice, MatchView, Notice, ReconnectState, TapEventStats},
    gui::delta::{ChecksumMode, ChecksumStatus, DeltaState, StateProperty},
    invalid,
    lobby::{ConnectionId, HostSlot, SlotSettings, SlotType, Update},
    match_host::{HostedMatch, MatchInfo, SnapshotInfo, TableView},
    metrics::WireStats,
    object_stream::Value,
    server::{Receive, Server},
};
use crate::{
    ai_timeout::Sessions,
    deck::DeckList,
    duel::{AiPolicy, play_ai_phase, prepare_deck_match},
    game::{Card, Game, Outcome, Seat, table_match},
};
use std::{
    io,
    net::SocketAddr,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Observer {
    #[default]
    Local,
    Tcp,
}

#[derive(Clone, Copy, Debug)]
pub struct Harness {
    pub observer: Observer,
    /// Port zero lets the operating system choose an available loopback port.
    pub port: u16,
    pub timeout: Duration,
}

impl Default for Harness {
    fn default() -> Self {
        Self {
            observer: Observer::Local,
            port: 0,
            timeout: Duration::from_secs(300),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct MatchResult {
    pub port: u16,
    pub decks: Vec<String>,
    pub remote_clients: usize,
    pub outcome: Outcome,
    pub turns: u32,
    pub duration: Duration,
    pub traffic: WireStats,
    pub verified_deltas: u64,
    #[serde(flatten)]
    pub tap_stats: TapEventStats,
}

#[derive(Default)]
struct Observation {
    deltas: u64,
    snapshots: u64,
    taps: TapEventStats,
}

impl Harness {
    /// Run to game end or return the validation, transport, or timeout error.
    pub fn run(
        self,
        decks: [DeckList<Card<'_>>; 2],
        policies: [AiPolicy; 2],
        seed: u64,
    ) -> io::Result<MatchResult> {
        let started = Instant::now();
        let deadline = started
            .checked_add(self.timeout)
            .ok_or_else(|| invalid("invalid match timeout"))?;
        check_deadline(deadline)?;
        let names = decks.each_ref().map(|deck| deck.name.clone());
        let mut game = prepare_deck_match(decks, seed, policies).map_err(invalid)?;
        let mut server = Server::default();
        let address = server.start(SocketAddr::from(([127, 0, 0, 1], self.port)))?;
        let observed = match self.observer {
            Observer::Local => {
                let sessions = Sessions::default();
                while game.outcome == Outcome::InProgress {
                    check_deadline(deadline)?;
                    play_ai_phase(&mut game, &sessions, &policies, seed)
                        .map_err(io::Error::other)?;
                }
                Observation::default()
            }
            Observer::Tcp => observe_tcp(
                &mut server,
                address,
                &mut game,
                &names[1],
                policies,
                seed,
                deadline,
            )?,
        };
        check_deadline(deadline)?;
        let traffic = server.byte_tracker().stats();
        server.stop();
        Ok(MatchResult {
            port: address.port(),
            decks: names.into(),
            remote_clients: usize::from(self.observer == Observer::Tcp),
            outcome: game.outcome,
            turns: game.turn,
            duration: started.elapsed(),
            traffic,
            verified_deltas: observed.deltas,
            tap_stats: observed.taps,
        })
    }

    /// Run a complete multiplayer AI game with a TCP client for every non-host seat.
    pub fn run_table(
        self,
        decks: Vec<DeckList<Card<'_>>>,
        first: Seat,
        seed: u64,
        mode: table_match::Mode,
    ) -> io::Result<MatchResult> {
        let started = Instant::now();
        let deadline = started
            .checked_add(self.timeout)
            .ok_or_else(|| invalid("invalid match timeout"))?;
        check_deadline(deadline)?;
        let names: Vec<_> = decks.iter().map(|deck| deck.name.clone()).collect();
        let mut game = table_match::prepare(decks, first, seed, mode).map_err(invalid)?;
        let mut server = Server::default();
        let address = server.start(SocketAddr::from(([127, 0, 0, 1], self.port)))?;
        let (remote_clients, observed) = match self.observer {
            Observer::Local => {
                drive_table(&mut game, deadline, |_| Ok(()))?;
                (0, Observation::default())
            }
            Observer::Tcp => (
                names.len() - 1,
                observe_table(&mut server, address, &mut game, &names, deadline)?,
            ),
        };
        check_deadline(deadline)?;
        let traffic = server.byte_tracker().stats();
        server.stop();
        Ok(MatchResult {
            port: address.port(),
            decks: names,
            remote_clients,
            outcome: game.outcome,
            turns: game.turn,
            duration: started.elapsed(),
            traffic,
            verified_deltas: observed.deltas,
            tap_stats: observed.taps,
        })
    }
}

fn observe_tcp(
    server: &mut Server,
    address: SocketAddr,
    game: &mut Game<'_>,
    deck_name: &str,
    policies: [AiPolicy; 2],
    seed: u64,
    deadline: Instant,
) -> io::Result<Observation> {
    let remote_name = JavaString::from("Bob (Remote)");
    let (client, peer, slot) =
        connect_observer(server, address, &remote_name, deck_name, deadline)?;
    let info = MatchInfo {
        id: 1,
        title: "Harness match".into(),
        players: ["Alice (Host AI)".into(), remote_name],
        viewer: Seat::Two,
    };

    thread::scope(|scope| {
        let observer = scope.spawn(move || receive_match(client, Seat::Two, deadline));
        let hosted: io::Result<()> = (|| {
            observer_ready(server, peer, slot, deadline)?;
            let mut host = HostedMatch::start(server, peer, game, &info, policies, seed)?;
            while host.outcome() == Outcome::InProgress {
                check_deadline(deadline)?;
                host.poll_peer(server)?;
                host.step(server)?;
            }
            Ok(())
        })();
        if hosted.is_err() {
            server.disconnect(peer);
        }
        let observed = observer
            .join()
            .map_err(|_| io::Error::other("harness client panicked"))?;
        hosted?;
        verify_observers(game, &info.players, server, [observed?])
    })
}

fn drive_table(
    game: &mut Game<'_>,
    deadline: Instant,
    mut after_step: impl FnMut(&mut Game<'_>) -> io::Result<()>,
) -> io::Result<()> {
    for _ in 0..table_match::MAX_DECISIONS {
        check_deadline(deadline)?;
        if game.outcome != Outcome::InProgress {
            return Ok(());
        }
        if table_match::step_changed(game).map_err(io::Error::other)? {
            after_step(game)?;
        }
    }
    if game.outcome != Outcome::InProgress {
        return Ok(());
    }
    Err(invalid("AI table did not finish within the decision limit"))
}

fn observe_table(
    server: &mut Server,
    address: SocketAddr,
    game: &mut Game<'_>,
    deck_names: &[String],
    deadline: Instant,
) -> io::Result<Observation> {
    let names = [
        "Alice (Host AI)",
        "Bob (Remote)",
        "Carol (Remote)",
        "Dana (Remote)",
    ]
    .map(JavaString::from);
    let players = &names[..deck_names.len()];
    let title = JavaString::from("Harness match");
    let connected = game
        .seats()
        .iter()
        .copied()
        .skip(1)
        .map(|seat| {
            let index = seat as usize;
            let (client, peer, slot) = connect_observer(
                server,
                address,
                &players[index],
                &deck_names[index],
                deadline,
            )?;
            Ok((seat, client, peer, slot))
        })
        .collect::<io::Result<Vec<_>>>()?;

    thread::scope(|scope| {
        let mut peers = Vec::new();
        let mut observers = Vec::new();
        for (seat, client, peer, slot) in connected {
            peers.push((seat, peer, slot));
            observers.push(scope.spawn(move || receive_match(client, seat, deadline)));
        }
        let connections: Vec<_> = peers.iter().map(|&(_, peer, _)| peer).collect();
        // Close sockets before unwinding so observer threads can leave the scope.
        let hosted = catch_unwind(AssertUnwindSafe(|| {
            let mut views = peers
                .into_iter()
                .map(|(viewer, peer, slot)| {
                    observer_ready(server, peer, slot, deadline)?;
                    TableView::open(
                        server,
                        peer,
                        game,
                        SnapshotInfo {
                            id: 1,
                            title: &title,
                            players,
                            viewer,
                        },
                    )
                })
                .collect::<io::Result<Vec<_>>>()?;
            if game.outcome != Outcome::InProgress {
                for view in &mut views {
                    view.publish(server, game, &[])?;
                }
            }
            game.observe_events(true);
            drive_table(game, deadline, |game| {
                let events = game.take_events();
                for view in &mut views {
                    view.poll(server)?;
                    view.publish(server, game, &events)?;
                }
                Ok(())
            })
        }));
        if !matches!(hosted, Ok(Ok(()))) {
            for peer in connections {
                server.disconnect(peer);
            }
        }
        let hosted = hosted.unwrap_or_else(|panic| resume_unwind(panic));
        let observed: Vec<_> = observers
            .into_iter()
            .map(|observer| {
                observer
                    .join()
                    .map_err(|_| io::Error::other("harness client panicked"))?
            })
            .collect();
        if let Some(error) = observed
            .iter()
            .filter_map(|result| result.as_ref().err())
            .find(|error| error.kind() == io::ErrorKind::InvalidData)
        {
            return Err(io::Error::new(error.kind(), error.to_string()));
        }
        hosted?;
        verify_observers(
            game,
            players,
            server,
            observed.into_iter().collect::<io::Result<Vec<_>>>()?,
        )
    })
}

fn connect_observer(
    server: &mut Server,
    address: SocketAddr,
    remote_name: &JavaString,
    deck_name: &str,
    deadline: Instant,
) -> io::Result<(Client, ConnectionId, HostSlot)> {
    let client = Client::connect(
        address,
        Login {
            username: remote_name.clone(),
            version: Some("2.0.16".into()),
            avatar: 0,
            sleeve: 0,
            mobile: false,
        },
    )?;
    let (peer, _) = server
        .accept()?
        .ok_or_else(|| invalid("harness client did not connect"))?;
    let Event::Login {
        username: Some(username),
        ..
    } = wait_event(server, peer, deadline)?
    else {
        return Err(invalid("harness client did not log in"));
    };
    if &username != remote_name {
        return Err(invalid("unexpected harness client"));
    }
    let slot = HostSlot::new(
        Update {
            settings: SlotSettings {
                name: Some(username),
                deck_name: Some(deck_name.into()),
                ready: Some(false),
                ..Default::default()
            },
            slot_type: Some(SlotType::Remote),
            ..Default::default()
        },
        Some(peer),
    );
    Ok((client, peer, slot))
}

fn observer_ready(
    server: &mut Server,
    peer: ConnectionId,
    mut slot: HostSlot,
    deadline: Instant,
) -> io::Result<()> {
    let Event::LobbyUpdate(update) = wait_event(server, peer, deadline)? else {
        return Err(invalid("harness client did not send its ready state"));
    };
    slot.apply_remote_update(peer, *update, 64)
        .map_err(invalid)?;
    if slot.state().settings.ready != Some(true) {
        return Err(invalid("harness client is not ready"));
    }
    Ok(())
}

fn verify_observers(
    game: &Game,
    names: &[JavaString],
    server: &Server,
    observed: impl IntoIterator<Item = ClientResult>,
) -> io::Result<Observation> {
    let expected = match game.outcome {
        Outcome::Win(seat) => Some(&names[seat as usize]),
        Outcome::Draw => None,
        Outcome::InProgress => return Err(invalid("harness match did not finish")),
    };
    let mut counts = Observation::default();
    for result in observed {
        if result.turns != game.turn || result.winner.as_ref() != expected {
            return Err(invalid(
                "client and host disagree about the completed match",
            ));
        }
        counts.deltas += result.observation.deltas;
        counts.snapshots += result.observation.snapshots;
        counts.taps.merge(result.observation.taps);
    }
    let traffic = server.byte_tracker().stats();
    if counts.deltas != traffic.delta_frames || counts.snapshots != traffic.full_state_frames {
        return Err(invalid(
            "client and host disagree about the match frame counts",
        ));
    }
    Ok(counts)
}

struct ClientResult {
    turns: u32,
    winner: Option<JavaString>,
    observation: Observation,
}

fn receive_match(mut client: Client, seat: Seat, deadline: Instant) -> io::Result<ClientResult> {
    client.send(&Event::LobbyUpdate(Box::new(Update {
        settings: SlotSettings {
            ready: Some(true),
            ..Default::default()
        },
        ..Default::default()
    })))?;
    let mut view = MatchView::default();
    let mut deltas = 0;
    let mut snapshots = 0;
    loop {
        check_deadline(deadline)?;
        let notice = match client.poll() {
            Some(Notice::Received(Event::Gui(event))) => view
                .receive(&mut client, event, ChecksumMode::Sampled)
                .map_err(|error| io::Error::new(error.kind(), format!("seat {seat:?}: {error}")))?,
            Some(Notice::ConnectionClosed) => return Err(io::ErrorKind::NotConnected.into()),
            _ if client.reconnect_state() != ReconnectState::Connected => {
                return Err(io::ErrorKind::NotConnected.into());
            }
            _ => continue,
        };
        match notice {
            MatchNotice::Snapshot => snapshots += 1,
            MatchNotice::Opened if view.opened_for() == [seat as i32] => {}
            MatchNotice::Opened => return Err(invalid("harness client was given the wrong seat")),
            MatchNotice::Delta {
                skipped: 0,
                checksum: ChecksumStatus::Match { .. },
            } => deltas += 1,
            MatchNotice::Delta { skipped, checksum } => {
                let sequence = view.state().map(DeltaState::sequence);
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "seat {seat:?} received an inconsistent delta at sequence {sequence:?} ({skipped} skipped, checksum {checksum:?})"
                    ),
                ));
            }
            MatchNotice::Ended => break,
            MatchNotice::Other => {}
        }
    }
    let state = view
        .state()
        .ok_or_else(|| invalid("harness client did not receive a snapshot"))?;
    let key = state
        .game_key()
        .ok_or_else(|| invalid("harness snapshot has no match key"))?;
    let data = |name| match state.property(key, name) {
        Some(StateProperty::Data(data)) => Some(data.as_ref()),
        _ => None,
    };
    if data("GameOver") != Some(&Value::Boolean(true)) || view.opened_for() != [seat as i32] {
        return Err(invalid(
            "harness client did not receive the completed match",
        ));
    }
    let Some(Value::Integer(turns)) = data("Turn") else {
        return Err(invalid("harness client did not receive a turn count"));
    };
    let winner = match data("WinningPlayerName") {
        Some(Value::Text(winner)) => Some(winner.clone()),
        None => None,
        _ => return Err(invalid("harness client received an invalid winner")),
    };
    let turns = u32::try_from(*turns).map_err(io::Error::other)?;
    Ok(ClientResult {
        turns,
        winner,
        observation: Observation {
            deltas,
            snapshots,
            taps: view.tap_stats(),
        },
    })
}

fn wait_event(server: &mut Server, peer: ConnectionId, deadline: Instant) -> io::Result<Event> {
    loop {
        check_deadline(deadline)?;
        match server.receive(peer)? {
            Receive::Event(event) => return Ok(event),
            Receive::Closed => return Err(io::ErrorKind::NotConnected.into()),
            Receive::Idle => {}
        }
    }
}

fn check_deadline(deadline: Instant) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "harness match exceeded its timeout",
        ));
    }
    Ok(())
}
