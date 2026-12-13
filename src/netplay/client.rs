//! Poll-driven TCP client with the pinned reconnect and resume behavior.
mod match_view;
pub use match_view::{MatchNotice, MatchView, TapEventStats};

use super::{
    Event, FRAME_LIMIT, JavaString, WireDecoder,
    frame::SocketPoll,
    gui::{
        Arguments, GuiEvent, InlineArguments,
        delta::{ChecksumMode, ChecksumStatus, DecodedDelta, DeltaState},
    },
    write_wire_payload,
};
use std::{
    io,
    net::{Shutdown, SocketAddr, TcpStream},
    time::{Duration, Instant},
};

const BACKOFF_SECONDS: [u64; 5] = [1, 5, 15, 45, 60];
const RESUME_TIMEOUT: Duration = Duration::from_secs(5);
const HEARTBEAT: Duration = Duration::from_secs(15);
const RECEIVE_TIMEOUT: Duration = Duration::from_secs(45);
const IO_WAIT: Duration = Duration::from_millis(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReconnectState {
    Connected,
    Reconnecting,
    Failed,
    SeatLost,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Login {
    pub username: JavaString,
    pub version: Option<JavaString>,
    pub avatar: i32,
    pub sleeve: i32,
    pub mobile: bool,
}

impl Login {
    fn event(&self) -> Event {
        Event::Login {
            username: Some(self.username.clone()),
            version: self.version.clone(),
            avatar: self.avatar,
            sleeve: self.sleeve,
            mobile: self.mobile,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Notice {
    Received(Event),
    ConnectionClosed,
}

#[derive(Clone, Copy)]
enum Reconnect {
    Waiting { attempt: usize, until: Instant },
    AwaitingResume { attempt: usize, until: Instant },
}

struct Link {
    stream: TcpStream,
    decoder: WireDecoder,
    received: Instant,
    sent: Instant,
}

impl Link {
    fn open(address: SocketAddr, login: &Login, now: Instant) -> io::Result<Self> {
        let opened = Instant::now();
        let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
        stream.set_read_timeout(Some(IO_WAIT))?;
        stream.set_write_timeout(Some(CONNECT_TIMEOUT))?;
        stream.set_nodelay(true)?;
        login.event().write_wire(&mut stream)?;
        let now = now + opened.elapsed();
        Ok(Self {
            stream,
            decoder: WireDecoder::new(FRAME_LIMIT),
            received: now,
            sent: now,
        })
    }

    fn send(&mut self, event: &Event, now: Instant) -> io::Result<()> {
        event.write_wire(&mut self.stream)?;
        self.sent = now;
        Ok(())
    }
}

/// Poll this client to service its socket, heartbeat, and retry deadlines.
pub struct Client {
    address: SocketAddr,
    login: Login,
    link: Option<Link>,
    retry: Option<Reconnect>,
    state: ReconnectState,
    seated: bool,
    shutdown: bool,
    closed_notice: bool,
    snapshot_requested: bool,
}

impl Client {
    pub fn connect(address: SocketAddr, login: Login) -> io::Result<Self> {
        let link = Link::open(address, &login, Instant::now())?;
        Ok(Self {
            address,
            login,
            link: Some(link),
            retry: None,
            state: ReconnectState::Connected,
            seated: false,
            shutdown: false,
            closed_notice: false,
            snapshot_requested: false,
        })
    }

    pub fn reconnect_state(&self) -> ReconnectState {
        self.state
    }

    /// The connection can no longer send or reconnect after deliberate close.
    pub fn close(&mut self) {
        if self.shutdown {
            return;
        }
        self.shutdown = true;
        self.closed_notice = false;
        self.drop_link();
        self.retry = None;
    }

    /// Sends on the current session. An interrupted frame closes that connection.
    pub fn send(&mut self, event: &Event) -> io::Result<()> {
        let now = Instant::now();
        let link = self
            .link
            .as_mut()
            .filter(|_| self.state == ReconnectState::Connected)
            .ok_or(io::ErrorKind::NotConnected)?;
        // Encode first, so an invalid local message does not interrupt the connection.
        let payload = event.wire_payload()?;
        if let Err(error) = write_wire_payload(&mut link.stream, &payload) {
            self.disconnected(now);
            return Err(error);
        }
        link.sent = now;
        Ok(())
    }

    /// Apply a received delta and request a replacement snapshot after a confirmed mismatch.
    /// The caller supplies its next outbound GUI event ID and installs snapshots from poll().
    pub fn apply_game_delta(
        &mut self,
        state: &mut DeltaState,
        delta: &DecodedDelta,
        mode: ChecksumMode,
        request_id: i32,
    ) -> io::Result<(usize, ChecksumStatus)> {
        let skipped = state.apply(delta)?;
        let checksum = state.verify_checksum(delta, mode)?;
        if matches!(checksum, ChecksumStatus::Mismatch { .. }) && !self.snapshot_requested {
            self.send(&Event::Gui(GuiEvent {
                id: request_id,
                method: "requestResync".into(),
                arguments: Arguments::Inline(InlineArguments::from_text(&[])?),
            }))?;
            self.snapshot_requested = true;
        }
        Ok((skipped, checksum))
    }

    pub fn poll(&mut self) -> Option<Notice> {
        self.poll_at(Instant::now())
    }

    /// Use the event loop's monotonic clock for deadlines.
    pub fn poll_at(&mut self, now: Instant) -> Option<Notice> {
        if std::mem::take(&mut self.closed_notice) {
            return Some(Notice::ConnectionClosed);
        }
        if self.shutdown {
            return None;
        }
        if let Some(Reconnect::Waiting { attempt, until }) = self.retry {
            if now < until {
                return None;
            }
            let connecting = Instant::now();
            let result = Link::open(self.address, &self.login, now);
            let connected_at = now + connecting.elapsed();
            match result {
                Ok(link) => {
                    self.link = Some(link);
                    self.retry = Some(Reconnect::AwaitingResume {
                        attempt,
                        until: connected_at + RESUME_TIMEOUT,
                    });
                }
                Err(_) => {
                    self.schedule(attempt + 1, connected_at);
                    return None;
                }
            }
        }

        let link = self.link.as_mut()?;
        let mut read = SocketPoll::new(&mut link.stream);
        let notice = match link.decoder.read(&mut read) {
            Ok(Some(event)) => {
                link.received = now;
                self.receive(event)
            }
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                // A valid envelope may contain an event outside the supported codec.
                link.received = now;
                None
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                None
            }
            _ => {
                self.disconnected(now);
                return std::mem::take(&mut self.closed_notice).then_some(Notice::ConnectionClosed);
            }
        };

        if let Some(link) = self.link.as_mut() {
            let waiting_too_long =
                matches!(self.retry, Some(Reconnect::AwaitingResume { until, .. }) if now >= until);
            let idle = now.saturating_duration_since(link.received) >= RECEIVE_TIMEOUT;
            let heartbeat_due = now.saturating_duration_since(link.sent) >= HEARTBEAT;
            if waiting_too_long
                || idle
                || heartbeat_due && link.send(&Event::Heartbeat, now).is_err()
            {
                self.disconnected(now);
            }
        }
        notice
            .or_else(|| std::mem::take(&mut self.closed_notice).then_some(Notice::ConnectionClosed))
    }

    fn receive(&mut self, event: Event) -> Option<Notice> {
        match &event {
            Event::LobbySnapshot(_) if self.state == ReconnectState::Reconnecting => return None,
            Event::LobbySnapshot(snapshot) if snapshot.seat().is_some() => self.seated = true,
            Event::Gui(GuiEvent {
                method,
                arguments: Arguments::Inline(args),
                ..
            }) => match method.as_str() {
                "openView"
                    if args.len() == 1
                        && args.starts_with_object_class("forge.trackable.TrackableCollection") =>
                {
                    self.seated = true;
                }
                "setGameView"
                    if args.len() == 2 && args.starts_with_object_class("forge.game.GameView") =>
                {
                    self.snapshot_requested = false;
                    if self.state == ReconnectState::Reconnecting {
                        self.state = ReconnectState::Connected;
                        self.retry = None;
                    }
                }
                _ => {}
            },
            Event::SeatLost if self.state == ReconnectState::Reconnecting => {
                self.state = ReconnectState::SeatLost;
                self.retry = None;
                self.drop_link();
            }
            Event::Heartbeat => return None,
            _ => {}
        }
        Some(Notice::Received(event))
    }

    fn disconnected(&mut self, now: Instant) {
        self.drop_link();
        match self.retry {
            Some(Reconnect::AwaitingResume { attempt, .. }) => self.schedule(attempt + 1, now),
            None if self.seated && self.state == ReconnectState::Connected => self.schedule(0, now),
            None if self.state == ReconnectState::Connected => {
                self.shutdown = true;
                self.closed_notice = true;
            }
            _ => {}
        }
    }

    fn schedule(&mut self, attempt: usize, now: Instant) {
        if let Some(&delay) = BACKOFF_SECONDS.get(attempt) {
            self.state = ReconnectState::Reconnecting;
            self.retry = Some(Reconnect::Waiting {
                attempt,
                until: now + Duration::from_secs(delay),
            });
        } else {
            self.state = ReconnectState::Failed;
            self.retry = None;
        }
    }

    fn drop_link(&mut self) {
        self.snapshot_requested = false;
        if let Some(link) = self.link.take() {
            let _ = link.stream.shutdown(Shutdown::Both);
        }
    }
}
