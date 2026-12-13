use super::{EmbeddedCall, EmbeddedClient, EmbeddedUpdate, call};
use crate::{
    game::GameEvent,
    netplay::{
        Event,
        card_events::CardEvent,
        gui::{GuiEvent, delta::DecodedDelta, game_view::GameSnapshot},
        lobby::ConnectionId,
        object_stream::Object,
        server::Server,
    },
};
use std::io;

pub(super) enum Peer<'a> {
    Tcp(&'a mut Server, ConnectionId),
    Embedded(&'a mut dyn EmbeddedClient),
}

impl Peer<'_> {
    pub(super) fn connection(&self) -> Option<ConnectionId> {
        match self {
            Self::Tcp(_, id) => Some(*id),
            Self::Embedded(_) => None,
        }
    }

    pub(super) fn snapshot(&mut self, id: i32, snapshot: &GameSnapshot) -> io::Result<()> {
        match self {
            Self::Tcp(server, conn) => server.send(
                *conn,
                &Event::Gui(GuiEvent::with_game_snapshot(id, snapshot)?),
            ),
            Self::Embedded(client) => client.receive(EmbeddedUpdate::Snapshot(snapshot)),
        }
    }

    pub(super) fn delta(
        &mut self,
        id: i32,
        mut state: DecodedDelta,
        events: &[GameEvent],
    ) -> io::Result<()> {
        match self {
            Self::Tcp(server, conn) => {
                state.append_events(events.iter().filter_map(|event| {
                    let GameEvent::CardTapped { card, tapped } = *event else {
                        return None;
                    };
                    Some(
                        i32::try_from(card.get())
                            .map_err(io::Error::other)
                            .and_then(|id| CardEvent::wrap_tapped(id, tapped)),
                    )
                }))?;
                server.send(*conn, &Event::Gui(GuiEvent::with_delta(id, &state)?))
            }
            Self::Embedded(client) => client.receive(EmbeddedUpdate::Delta {
                state: &state,
                events,
            }),
        }
    }

    pub(super) fn call(&mut self, id: i32, method: &str, arguments: &[Object]) -> io::Result<()> {
        match self {
            Self::Tcp(server, conn) => {
                server.send(*conn, &Event::Gui(call(method, id, arguments)?))
            }
            Self::Embedded(client) => client.receive(EmbeddedUpdate::Gui(EmbeddedCall {
                id,
                method,
                arguments,
            })),
        }
    }

    /// An embedded decision arrives inline. A network response arrives in a later poll.
    pub(super) fn request(
        &mut self,
        id: i32,
        method: &str,
        arguments: &[Object],
    ) -> io::Result<Option<Object>> {
        match self {
            Self::Embedded(client) => client
                .request(EmbeddedCall {
                    id,
                    method,
                    arguments,
                })
                .map(Some),
            Self::Tcp(..) => {
                self.call(id, method, arguments)?;
                Ok(None)
            }
        }
    }
}
