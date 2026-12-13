use crate::netplay::{invalid, read_array, read_descriptor};
use std::io;

/// A host-assigned seat and the original serialized lobby data.
/// The client can act on its assignment before it has a view for the full lobby.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LobbySnapshot {
    slot: i32,
    data: Vec<u8>,
}

impl LobbySnapshot {
    pub fn seat(&self) -> Option<u32> {
        u32::try_from(self.slot).ok()
    }

    pub(in crate::netplay) fn read(input: &mut &[u8]) -> io::Result<Self> {
        let slot = i32::from_be_bytes(read_array(input)?);
        if slot < -1 {
            return Err(invalid("invalid lobby seat"));
        }
        let mut state = *input;
        if read_array::<1>(&mut state)? != [0x73]
            || read_descriptor(&mut state)? != "forge.gamemodes.match.GameLobby$GameLobbyData"
            || state.len() < 11
        {
            return Err(invalid("expected a lobby data object"));
        }
        Ok(Self {
            slot,
            data: std::mem::take(input).to_vec(),
        })
    }

    pub(in crate::netplay) fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.slot.to_be_bytes());
        out.extend_from_slice(&self.data);
    }
}
