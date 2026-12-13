#[path = "../support/net_client.rs"]
mod host;

use forge_native::netplay::{
    client::{Notice, ReconnectState},
    read_wire,
};
use host::{await_retry, join, next, no_connection, seat};
use std::net::Shutdown;
use std::time::Duration;

#[test]
fn aRefusedClientDoesNotReconnect() {
    let (host, mut client, peer, now) = join();
    peer.shutdown(Shutdown::Both).unwrap();
    assert_eq!(next(&mut client, now), Notice::ConnectionClosed);
    assert_eq!(client.reconnect_state(), ReconnectState::Connected);
    assert!(client.poll_at(now + Duration::from_secs(60)).is_none());
    no_connection(&host);
}

#[test]
fn aSeatedClientReconnectsWhenItsConnectionDrops() {
    let (host, mut client, mut peer, now) = join();
    seat(&mut client, &mut peer, now);
    drop(peer);
    drop(host);
    await_retry(&mut client, now);
    assert!(client.poll_at(now + Duration::from_millis(500)).is_none());
    assert_eq!(client.reconnect_state(), ReconnectState::Reconnecting);
}

#[test]
fn aClosedClientDoesNotReconnect() {
    let (host, mut client, mut peer, now) = join();
    seat(&mut client, &mut peer, now);
    client.close();
    assert!(read_wire(&mut peer, 4096).unwrap().is_none());
    assert_eq!(client.reconnect_state(), ReconnectState::Connected);
    assert!(client.poll_at(now + Duration::from_secs(60)).is_none());
    assert!(client.poll_at(now + Duration::from_secs(61)).is_none());
    no_connection(&host);
}
