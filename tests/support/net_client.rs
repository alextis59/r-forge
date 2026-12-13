use forge_native::netplay::{
    Event,
    client::{Client, Login, Notice, ReconnectState},
    read_wire,
};
use std::io::{self, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

pub(super) const SEATED: &[u8] = include_bytes!("../../fixtures/netplay/seated.wire");

pub(super) fn join() -> (TcpListener, Client, TcpStream, Instant) {
    let host = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let client = Client::connect(
        host.local_addr().unwrap(),
        Login {
            username: "Fixture player".into(),
            version: Some("2.0.16".into()),
            avatar: 1,
            sleeve: 0,
            mobile: false,
        },
    )
    .unwrap();
    let peer = accept(&host);
    (host, client, peer, Instant::now())
}

pub(super) fn accept(host: &TcpListener) -> TcpStream {
    host.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut peer = loop {
        match host.accept() {
            Ok((peer, _)) => break peer,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "client did not open the expected connection"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("could not accept client connection: {error}"),
        }
    };
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    peer.set_nodelay(true).unwrap();
    assert!(matches!(read_wire(&mut peer, 4096).unwrap(),
        Some(Event::Login { username: Some(name), avatar: 1, sleeve: 0, .. })
            if name == "Fixture player".into()));
    peer
}

pub(super) fn next(client: &mut Client, now: Instant) -> Notice {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(notice) = client.poll_at(now) {
            return notice;
        }
        assert!(Instant::now() < deadline, "client did not deliver a notice");
    }
}

pub(super) fn seat(client: &mut Client, peer: &mut TcpStream, now: Instant) {
    peer.write_all(SEATED).unwrap();
    assert!(matches!(next(client, now),
        Notice::Received(Event::LobbySnapshot(state)) if state.seat() == Some(1)));
}

pub(super) fn no_connection(host: &TcpListener) {
    host.set_nonblocking(true).unwrap();
    assert_eq!(host.accept().unwrap_err().kind(), io::ErrorKind::WouldBlock);
}

pub(super) fn await_retry(client: &mut Client, now: Instant) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while client.reconnect_state() != ReconnectState::Reconnecting {
        assert!(client.poll_at(now).is_none());
        assert!(Instant::now() < deadline, "client did not start retrying");
    }
}
