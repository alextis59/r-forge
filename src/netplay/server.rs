//! Poll-driven TCP transport for a network host.
use super::{
    Event, FRAME_LIMIT, WireDecoder, frame::SocketPoll, lobby::ConnectionId,
    metrics::WireByteTracker,
};
use std::{
    collections::HashMap,
    io,
    net::{SocketAddr, TcpListener, TcpStream},
    time::Duration,
};

const READ_TIMEOUT: Duration = Duration::from_millis(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

struct Peer {
    stream: TcpStream,
    decoder: WireDecoder,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Receive {
    Event(Event),
    Idle,
    Closed,
}

/// Owns the listener and accepted peers. The caller drives the lobby and game protocol.
#[derive(Default)]
pub struct Server {
    listener: Option<TcpListener>,
    peers: HashMap<ConnectionId, Peer>,
    next_id: u64,
    bytes: WireByteTracker,
}

impl Server {
    pub fn start(&mut self, address: SocketAddr) -> io::Result<SocketAddr> {
        if self.is_hosting() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "already hosting",
            ));
        }
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        self.bytes.reset();
        self.listener = Some(listener);
        Ok(address)
    }

    pub fn is_hosting(&self) -> bool {
        self.listener.is_some()
    }

    pub fn is_connected(&self, id: ConnectionId) -> bool {
        self.peers.contains_key(&id)
    }

    pub fn accept(&mut self) -> io::Result<Option<(ConnectionId, SocketAddr)>> {
        let listener = self.listener.as_ref().ok_or_else(not_connected)?;
        let (stream, address) = match listener.accept() {
            Ok(peer) => peer,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(error) => return Err(error),
        };
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        let id = ConnectionId(self.next_id);
        self.next_id += 1;
        self.peers.insert(
            id,
            Peer {
                stream,
                decoder: WireDecoder::new(FRAME_LIMIT),
            },
        );
        Ok(Some((id, address)))
    }

    pub fn receive(&mut self, id: ConnectionId) -> io::Result<Receive> {
        self.read_peer(id, false)
    }

    /// Read available bytes without delaying a host's game loop when the peer is idle.
    /// The socket keeps its blocking write timeout between polls.
    pub fn poll(&mut self, id: ConnectionId) -> io::Result<Receive> {
        self.read_peer(id, true)
    }

    fn read_peer(&mut self, id: ConnectionId, nonblocking: bool) -> io::Result<Receive> {
        let peer = self.peers.get_mut(&id).ok_or_else(not_connected)?;
        if nonblocking {
            peer.stream.set_nonblocking(true)?;
        }
        let result = peer.decoder.read(&mut SocketPoll::new(&mut peer.stream));
        if nonblocking && let Err(error) = peer.stream.set_nonblocking(false) {
            self.disconnect(id);
            return Err(error);
        }
        match result {
            Ok(Some(event)) => Ok(Receive::Event(event)),
            Ok(None) => {
                self.disconnect(id);
                Ok(Receive::Closed)
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(Receive::Idle)
            }
            Err(error) => {
                self.disconnect(id);
                Err(error)
            }
        }
    }

    pub fn send(&mut self, id: ConnectionId, event: &Event) -> io::Result<()> {
        let peer = self.peers.get_mut(&id).ok_or_else(not_connected)?;
        let result = event.write_wire_tracked(&mut peer.stream, &self.bytes);
        if result.is_err() {
            self.disconnect(id);
        }
        result
    }

    pub fn byte_tracker(&self) -> &WireByteTracker {
        &self.bytes
    }

    pub fn disconnect(&mut self, id: ConnectionId) {
        self.peers.remove(&id);
    }

    pub fn stop(&mut self) {
        self.listener = None;
        self.peers.clear();
    }
}

fn not_connected() -> io::Error {
    io::ErrorKind::NotConnected.into()
}
