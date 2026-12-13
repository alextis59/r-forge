//! Admission and reconnect deadlines for the remote seat of a hosted match.
use super::HostedMatch;
use crate::{
    game::Outcome,
    netplay::{
        Event, JavaString, invalid,
        lobby::ConnectionId,
        server::{Receive, Server},
        text::for_display,
    },
};
use std::{
    collections::VecDeque,
    io,
    net::SocketAddr,
    time::{Duration, Instant},
};

const MAX_NAME_UNITS: usize = 64;
const MAX_PENDING_LOGINS: usize = 64;
const MAX_ACCEPTS_PER_TICK: usize = 8;
const LOGIN_TIMEOUT: Duration = Duration::from_secs(60);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(45);
const RECONNECT_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SeatConnection {
    Connected,
    Waiting { until: Instant },
    Released,
}

struct PendingLogin {
    peer: ConnectionId,
    address: SocketAddr,
    until: Instant,
}

/// A hosted AI match with one previously assigned remote seat.
pub struct MatchSession<'game, 'cards> {
    host: HostedMatch<'game, 'cards>,
    seat_name: JavaString,
    connection: SeatConnection,
    last_activity: Instant,
    pending: VecDeque<PendingLogin>,
}

impl<'game, 'cards> MatchSession<'game, 'cards> {
    pub fn new(
        host: HostedMatch<'game, 'cards>,
        initial_login: &JavaString,
        now: Instant,
    ) -> io::Result<Self> {
        let seat_name = for_display(Some(initial_login), MAX_NAME_UNITS)
            .filter(|name| !name.0.is_empty())
            .ok_or_else(|| invalid("the assigned seat has no login name"))?;
        Ok(Self {
            host,
            seat_name,
            connection: SeatConnection::Connected,
            last_activity: now,
            pending: VecDeque::new(),
        })
    }

    pub fn connection(&self) -> SeatConnection {
        self.connection
    }

    pub fn outcome(&self) -> Outcome {
        self.host.outcome()
    }

    pub fn waiting_for_input(&self) -> bool {
        self.connection == SeatConnection::Connected && self.host.waiting_for_input()
    }

    /// Process logins and play at most one phase. While waiting to reconnect, the game view stays fixed.
    /// The caller checks whether the new peer is authorized to claim the previously assigned seat.
    pub fn tick(
        &mut self,
        server: &mut Server,
        now: Instant,
        mut authorize: impl FnMut(SocketAddr, &JavaString) -> bool,
    ) -> io::Result<Outcome> {
        if self.connection == SeatConnection::Connected {
            match self.host.poll_peer_activity(server) {
                Ok(true) => self.last_activity = now,
                Ok(false)
                    if now.saturating_duration_since(self.last_activity) >= HEARTBEAT_TIMEOUT =>
                {
                    server.disconnect(self.host.connection_id());
                    self.park(now);
                }
                Ok(false) => {}
                Err(_) if !server.is_connected(self.host.connection_id()) => self.park(now),
                Err(error) => return Err(error),
            }
        }
        if matches!(self.connection, SeatConnection::Waiting { until } if now >= until) {
            self.connection = SeatConnection::Released;
            self.host.release_remote_player();
        }
        self.poll_logins(server, now, &mut authorize)?;

        if self.outcome() == Outcome::InProgress {
            match self.connection {
                SeatConnection::Connected => match self.host.step(server) {
                    Ok(_) => {}
                    Err(error)
                        if !server.is_connected(self.host.connection_id())
                            && error.kind() != io::ErrorKind::InvalidData =>
                    {
                        self.park(now)
                    }
                    Err(error) => return Err(error),
                },
                SeatConnection::Waiting { .. } => {}
                SeatConnection::Released => self.host.play_phase()?,
            }
        }
        Ok(self.outcome())
    }

    fn park(&mut self, now: Instant) {
        self.connection = SeatConnection::Waiting {
            until: now + RECONNECT_TIMEOUT,
        };
    }

    fn poll_logins(
        &mut self,
        server: &mut Server,
        now: Instant,
        authorize: &mut impl FnMut(SocketAddr, &JavaString) -> bool,
    ) -> io::Result<()> {
        for _ in 0..MAX_ACCEPTS_PER_TICK.min(MAX_PENDING_LOGINS - self.pending.len()) {
            let Some((peer, address)) = server.accept()? else {
                break;
            };
            self.pending.push_back(PendingLogin {
                peer,
                address,
                until: now + LOGIN_TIMEOUT,
            });
        }
        for _ in 0..self.pending.len() {
            let login = self.pending.pop_front().expect("pending login");
            if now >= login.until {
                server.disconnect(login.peer);
                continue;
            }
            match server.poll(login.peer) {
                Ok(Receive::Idle) => self.pending.push_back(login),
                Ok(Receive::Closed) => {}
                Ok(Receive::Event(Event::Login { username, .. })) => {
                    self.complete_login(server, login, now, username, authorize)?
                }
                Ok(Receive::Event(_)) => server.disconnect(login.peer),
                Err(_) if !server.is_connected(login.peer) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn complete_login(
        &mut self,
        server: &mut Server,
        login: PendingLogin,
        now: Instant,
        username: Option<JavaString>,
        authorize: &mut impl FnMut(SocketAddr, &JavaString) -> bool,
    ) -> io::Result<()> {
        if matches!(self.connection, SeatConnection::Waiting { .. })
            && let Some(username) = username
            && for_display(Some(&username), MAX_NAME_UNITS).as_ref() == Some(&self.seat_name)
            && authorize(login.address, &username)
        {
            match self.host.rebind(server, login.peer, true) {
                Ok(()) => {
                    self.connection = SeatConnection::Connected;
                    self.last_activity = now;
                }
                Err(_) if !server.is_connected(login.peer) => {}
                Err(error) => return Err(error),
            }
        } else {
            let refused = server.send(login.peer, &Event::SeatLost);
            server.disconnect(login.peer);
            // A peer that closed before it could receive the refusal did not take a seat.
            if let Err(error) = refused
                && error.kind() == io::ErrorKind::InvalidData
            {
                return Err(error);
            }
        }
        Ok(())
    }
}
