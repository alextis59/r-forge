#[path = "support/net_client.rs"]
mod host;

use forge_native::netplay::{
    Event, WireDecoder,
    client::{Notice, ReconnectState},
    gui::{Arguments, GuiEvent, InlineArguments},
    read_wire,
};
use host::{SEATED, accept, await_retry, join, next, no_connection, seat};
use std::io::{self, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

#[test]
fn resumed_client_receives_a_new_view_without_replaying_local_actions() {
    let (host, mut client, mut peer, now) = join();
    seat(&mut client, &mut peer, now);
    // Simulate an interrupted frame from the old socket.
    peer.write_all(&SEATED[..9]).unwrap();
    assert!(client.poll_at(now).is_none());
    drop(peer);
    await_retry(&mut client, now);
    assert!(client.send(&Event::Heartbeat).is_err());
    let after_backoff = now + Duration::from_secs(1);
    assert!(client.poll_at(after_backoff).is_none());
    let mut peer = accept(&host);
    peer.write_all(SEATED).unwrap();
    assert!(client.poll_at(after_backoff).is_none());
    assert_eq!(client.reconnect_state(), ReconnectState::Reconnecting);

    let placeholder = Event::Gui(GuiEvent {
        id: 1,
        method: "setGameView".into(),
        arguments: Arguments::Inline(InlineArguments::from_text(&[None, None]).unwrap()),
    });
    placeholder.write_wire(&mut peer).unwrap();
    assert_eq!(
        next(&mut client, after_backoff),
        Notice::Received(placeholder)
    );
    assert_eq!(client.reconnect_state(), ReconnectState::Reconnecting);

    let resume = include_bytes!("../fixtures/netplay/resume.wire");
    let game_view = read_wire(&mut resume.as_slice(), 4096).unwrap().unwrap();
    peer.write_all(resume).unwrap();
    assert_eq!(
        next(&mut client, after_backoff),
        Notice::Received(game_view)
    );
    assert_eq!(client.reconnect_state(), ReconnectState::Connected);
    client.send(&Event::Heartbeat).unwrap();
    assert_eq!(read_wire(&mut peer, 4096).unwrap(), Some(Event::Heartbeat));
}

#[test]
fn lost_seat_and_expired_resume_stop_using_the_current_socket() {
    let (host, mut client, mut peer, now) = join();
    seat(&mut client, &mut peer, now);
    drop(peer);
    await_retry(&mut client, now);
    assert!(client.poll_at(now + Duration::from_secs(1)).is_none());
    let mut retry = accept(&host);
    Event::Heartbeat.write_wire(&mut retry).unwrap();
    assert!(client.poll_at(now + Duration::from_secs(7)).is_none());
    assert!(read_wire(&mut retry, 4096).unwrap().is_none());
    assert!(client.poll_at(now + Duration::from_secs(12)).is_none());
    let mut retry = accept(&host);
    Event::SeatLost.write_wire(&mut retry).unwrap();
    assert_eq!(
        next(&mut client, now + Duration::from_secs(12)),
        Notice::Received(Event::SeatLost)
    );
    assert_eq!(client.reconnect_state(), ReconnectState::SeatLost);
    assert!(read_wire(&mut retry, 4096).unwrap().is_none());
    assert!(client.poll_at(now + Duration::from_secs(90)).is_none());
    no_connection(&host);
}

#[test]
fn nonblocking_wire_reader_keeps_a_partial_prefix_and_payload() {
    let host = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut client = TcpStream::connect(host.local_addr().unwrap()).unwrap();
    let (mut peer, _) = host.accept().unwrap();
    peer.set_nodelay(true).unwrap();
    client.set_nonblocking(true).unwrap();

    let mut bytes = Vec::new();
    for frame in [Event::Heartbeat, Event::SeatLost] {
        frame.write_wire(&mut bytes).unwrap();
    }
    let mut decoder = WireDecoder::new(1024);
    for range in [0..2, 2..11] {
        peer.write_all(&bytes[range]).unwrap();
        assert_eq!(
            decoder.read(&mut client).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }
    peer.write_all(&bytes[11..]).unwrap();
    drop(peer);
    for event in [Event::Heartbeat, Event::SeatLost] {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match decoder.read(&mut client) {
                Ok(Some(decoded)) => {
                    assert_eq!(decoded, event);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline);
                    std::thread::yield_now();
                }
                other => panic!("unexpected decoder response: {other:?}"),
            }
        }
    }
    assert!(decoder.read(&mut client).unwrap().is_none());
}

#[test]
fn heartbeat_and_idle_deadlines_are_independent() {
    let (_host, mut client, mut peer, now) = join();
    seat(&mut client, &mut peer, now);
    let at = now + Duration::from_secs(16);
    let message = Event::Message {
        message: Some("example".into()),
        source: None,
        kind: None,
    };
    message.write_wire(&mut peer).unwrap();
    assert_eq!(next(&mut client, at), Notice::Received(message));
    assert_eq!(read_wire(&mut peer, 4096).unwrap(), Some(Event::Heartbeat));
    assert!(client.poll_at(at + Duration::from_secs(45)).is_none());
    assert_eq!(client.reconnect_state(), ReconnectState::Reconnecting);
}

#[test]
fn retry_budget_is_bounded_even_when_every_new_connection_closes() {
    let (host, mut client, mut peer, mut now) = join();
    seat(&mut client, &mut peer, now);
    drop(peer);
    await_retry(&mut client, now);
    for delay in [1, 5, 15, 45, 60] {
        assert!(
            client
                .poll_at(now + Duration::from_secs(delay) - Duration::from_millis(1))
                .is_none()
        );
        no_connection(&host);
        now += Duration::from_secs(delay);
        assert!(client.poll_at(now).is_none());
        let peer = accept(&host);
        drop(peer);
        assert!(client.poll_at(now).is_none());
    }
    assert_eq!(client.reconnect_state(), ReconnectState::Failed);
    assert!(client.poll_at(now + Duration::from_secs(500)).is_none());
    no_connection(&host);
}
