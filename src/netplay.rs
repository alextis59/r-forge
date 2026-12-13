//! Forge's length-prefixed netplay codec, shared with the replay file reader and recorder.
mod blocks;
pub mod card_events;
pub mod class_filter;
pub mod client;
pub mod event_forwarder;
mod frame;
pub mod gui;
pub mod harness;
pub mod lobby;
pub mod log_analysis;
pub mod match_host;
pub mod metrics;
mod modified_utf;
pub mod object_stream;
pub mod server;
pub mod text;
pub use frame::WireDecoder;
pub use modified_utf::JavaString;

use std::io::{self, Read, Write};

pub(crate) const MAX_PAYLOAD: usize = 64 * 1024 * 1024;
const FRAME_LIMIT: usize = 9766 * 1024;
const MAX_ARRAY: usize = 1 << 20;
const CLASS_PACKAGE: &str = "forge.gamemodes.net.event.";
const STREAM_OBJECT: [u8; 5] = [0xac, 0xed, 0, 5, 0x73];
const BASE_HANDLE: u32 = 0x7e_0000;

pub(crate) fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(crate) fn read_array<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut buffer = [0; N];
    input.read_exact(&mut buffer)?;
    Ok(buffer)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Event {
    Gui(gui::GuiEvent),
    Reply {
        id: i32,
        value: object_stream::Object,
    },
    LobbyUpdate(Box<lobby::Update>),
    LobbySnapshot(lobby::LobbySnapshot),
    Heartbeat,
    SeatLost,
    Logout {
        username: Option<JavaString>,
    },
    Login {
        avatar: i32,
        mobile: bool,
        sleeve: i32,
        username: Option<JavaString>,
        version: Option<JavaString>,
    },
    Message {
        message: Option<JavaString>,
        source: Option<JavaString>,
        kind: Option<JavaString>,
    },
    DraftSeatPicked {
        seat: i32,
        queue_depths: Vec<i32>,
    },
}

impl Event {
    pub fn class_name(&self) -> &'static str {
        match self {
            Self::Gui(_) => "GuiGameEvent",
            Self::Reply { .. } => "ReplyEvent",
            Self::LobbyUpdate(_) => "UpdateLobbyPlayerEvent",
            Self::LobbySnapshot(_) => "LobbyUpdateEvent",
            Self::Heartbeat => "HeartbeatEvent",
            Self::SeatLost => "SeatLostEvent",
            Self::Logout { .. } => "LogoutEvent",
            Self::Login { .. } => "LoginEvent",
            Self::Message { .. } => "MessageEvent",
            Self::DraftSeatPicked { .. } => "DraftSeatPickedEvent",
        }
    }

    fn object_bytes(&self) -> io::Result<Vec<u8>> {
        let mut out = STREAM_OBJECT.to_vec();
        write_descriptor(&mut out, &format!("{CLASS_PACKAGE}{}", self.class_name()))?;
        match self {
            Self::Gui(event) => event.write(&mut out)?,
            Self::Reply { id, value } => {
                out.extend_from_slice(&id.to_be_bytes());
                out.extend(object_stream::encode_reply_field(value)?);
            }
            Self::LobbyUpdate(event) => event.write(&mut out)?,
            Self::LobbySnapshot(event) => event.write(&mut out),
            Self::Heartbeat | Self::SeatLost => {}
            Self::Logout { username } => write_string(&mut out, username)?,
            Self::Login {
                avatar,
                mobile,
                sleeve,
                username,
                version,
            } => {
                out.extend_from_slice(&avatar.to_be_bytes());
                out.push(u8::from(*mobile));
                out.extend_from_slice(&sleeve.to_be_bytes());
                write_string(&mut out, username)?;
                write_string(&mut out, version)?;
            }
            Self::Message {
                message,
                source,
                kind,
            } => {
                for field in [message, source, kind] {
                    write_string(&mut out, field)?;
                }
            }
            Self::DraftSeatPicked { seat, queue_depths } => {
                if queue_depths.len() > MAX_ARRAY {
                    return Err(invalid("too many draft seats"));
                }
                out.extend_from_slice(&seat.to_be_bytes());
                out.push(0x75); // TC_ARRAY
                write_descriptor(&mut out, "[I")?;
                out.extend_from_slice(&(queue_depths.len() as i32).to_be_bytes());
                for depth in queue_depths {
                    out.extend_from_slice(&depth.to_be_bytes());
                }
            }
        }
        Ok(out)
    }

    /// The replay recorder uses 16 KiB blocks. Network messages use 64 KiB.
    pub fn replay_payload(&self) -> io::Result<Vec<u8>> {
        blocks::encode(&self.object_bytes()?, 4)
    }

    pub fn write_wire(&self, out: &mut impl Write) -> io::Result<()> {
        self.write_frame(out).map(|_| ())
    }

    fn wire_payload(&self) -> io::Result<Vec<u8>> {
        blocks::encode(&self.object_bytes()?, 6)
    }

    fn write_frame(&self, out: &mut impl Write) -> io::Result<u64> {
        let payload = self.wire_payload()?;
        write_wire_payload(out, &payload)?;
        Ok(payload.len() as u64 + 4)
    }

    /// Record the compressed frame size only after the writer accepts the entire frame.
    pub fn write_wire_tracked(
        &self,
        out: &mut impl Write,
        tracker: &metrics::WireByteTracker,
    ) -> io::Result<()> {
        let bytes = self.write_frame(out)?;
        let kind = match self {
            Self::Gui(call) if call.method == "applyDelta" => metrics::MessageKind::Delta,
            Self::Gui(call) if call.method == "setGameView" => metrics::MessageKind::FullState,
            _ => metrics::MessageKind::Other,
        };
        tracker.record_bytes_sent(bytes, kind);
        Ok(())
    }

    pub fn decode_payload(payload: &[u8]) -> io::Result<Self> {
        let object = blocks::decode(payload)?;
        let mut input = object.as_slice();
        if read_array::<5>(&mut input)? != STREAM_OBJECT {
            return Err(invalid("expected a Java object stream"));
        }
        let class = read_descriptor(&mut input)?;
        let name = class
            .strip_prefix(CLASS_PACKAGE)
            .ok_or_else(|| invalid("unknown event class"))?;
        // The class descriptor and the event instance own the first two handles.
        let mut strings = vec![None; 2];
        let event = match name {
            "GuiGameEvent" => Self::Gui(gui::GuiEvent::read(&mut input)?),
            "ReplyEvent" => {
                let id = i32::from_be_bytes(read_array(&mut input)?);
                let value = object_stream::decode_reply_field(input)?;
                input = &[];
                Self::Reply { id, value }
            }
            "UpdateLobbyPlayerEvent" => {
                Self::LobbyUpdate(Box::new(lobby::Update::read(&mut input)?))
            }
            "LobbyUpdateEvent" => Self::LobbySnapshot(lobby::LobbySnapshot::read(&mut input)?),
            "HeartbeatEvent" => Self::Heartbeat,
            "SeatLostEvent" => Self::SeatLost,
            "LogoutEvent" => Self::Logout {
                username: read_string(&mut input, &mut strings)?,
            },
            "LoginEvent" => Self::Login {
                avatar: i32::from_be_bytes(read_array(&mut input)?),
                mobile: read_array::<1>(&mut input)?[0] != 0,
                sleeve: i32::from_be_bytes(read_array(&mut input)?),
                username: read_string(&mut input, &mut strings)?,
                version: read_string(&mut input, &mut strings)?,
            },
            "MessageEvent" => Self::Message {
                message: read_string(&mut input, &mut strings)?,
                source: read_string(&mut input, &mut strings)?,
                kind: read_string(&mut input, &mut strings)?,
            },
            "DraftSeatPickedEvent" => {
                let seat = i32::from_be_bytes(read_array(&mut input)?);
                if read_array::<1>(&mut input)? != [0x75] || read_descriptor(&mut input)? != "[I" {
                    return Err(invalid("expected integer array for draft queue depths"));
                }
                let count = u32::from_be_bytes(read_array(&mut input)?) as usize;
                if count > MAX_ARRAY || count != input.len() / 4 || !input.len().is_multiple_of(4) {
                    return Err(invalid("invalid draft queue length"));
                }
                let queue_depths = (0..count)
                    .map(|_| read_array(&mut input).map(i32::from_be_bytes))
                    .collect::<io::Result<_>>()?;
                Self::DraftSeatPicked { seat, queue_depths }
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    format!("unsupported Forge event {name}"),
                ));
            }
        };
        if !input.is_empty() {
            return Err(invalid("trailing bytes in event"));
        }
        Ok(event)
    }
}

fn write_descriptor(out: &mut Vec<u8>, name: &str) -> io::Result<()> {
    out.extend_from_slice(&[0x72, 1]); // TC_CLASSDESC, thin descriptor
    JavaString::from(name).write_short(out)?;
    out.extend_from_slice(&[0x78, 0x70]); // end annotations, no serializable superclass
    Ok(())
}

fn read_descriptor(input: &mut &[u8]) -> io::Result<String> {
    if read_array::<1>(input)? != [0x72] {
        return Err(invalid("expected Forge thin class descriptor"));
    }
    let class = read_thin_name(input)?;
    if read_array::<2>(input)? != [0x78, 0x70] {
        return Err(invalid("unexpected class descriptor hierarchy"));
    }
    Ok(class)
}

fn read_thin_name(input: &mut &[u8]) -> io::Result<String> {
    if read_array::<1>(input)? != [1] {
        return Err(invalid("expected Forge thin class descriptor"));
    }
    let class = JavaString::read_short(input)?;
    let class = String::from_utf16(&class.0).map_err(|_| invalid("invalid class name"))?;
    if !class_filter::is_allowed(Some(&class)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("class {class:?} is not permitted on the Forge wire"),
        ));
    }
    Ok(class)
}

fn write_string(out: &mut Vec<u8>, field: &Option<JavaString>) -> io::Result<()> {
    let Some(value) = field else {
        out.push(0x70); // TC_NULL
        return Ok(());
    };
    let len = value.encoded_len();
    if out.len() + 9 + len > MAX_PAYLOAD {
        return Err(invalid("string exceeds message size"));
    }
    if let Ok(short) = u16::try_from(len) {
        out.push(0x74); // TC_STRING
        out.extend_from_slice(&short.to_be_bytes());
    } else {
        out.push(0x7c); // TC_LONGSTRING
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    value.write_body(out)
}

fn read_string(
    input: &mut &[u8],
    strings: &mut Vec<Option<JavaString>>,
) -> io::Result<Option<JavaString>> {
    let [tag] = read_array(input)?;
    match tag {
        0x70 => return Ok(None),
        0x71 => {
            let handle = u32::from_be_bytes(read_array(input)?);
            return handle
                .checked_sub(BASE_HANDLE)
                .and_then(|index| strings.get(index as usize))
                .cloned()
                .flatten()
                .map(Some)
                .ok_or_else(|| invalid("invalid string reference"));
        }
        _ => {}
    }
    let value = read_new_string(input, tag)?;
    strings.push(Some(value.clone()));
    Ok(Some(value))
}

fn read_new_string(input: &mut &[u8], tag: u8) -> io::Result<JavaString> {
    let len = match tag {
        0x74 => u64::from(u16::from_be_bytes(read_array(input)?)),
        0x7c => u64::from_be_bytes(read_array(input)?),
        _ => return Err(invalid("expected serialized string")),
    };
    let len = usize::try_from(len).map_err(|_| invalid("invalid string length"))?;
    let (body, rest) = input
        .split_at_checked(len)
        .ok_or_else(|| invalid("truncated string"))?;
    let value = JavaString::decode(body)?;
    *input = rest;
    Ok(value)
}

pub fn write_wire_payload(out: &mut impl Write, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_PAYLOAD {
        return Err(invalid("oversized encoded payload"));
    }
    out.write_all(&(payload.len() as u32).to_be_bytes())?;
    out.write_all(payload)
}

/// Read a complete message from a blocking reader, or return None at a frame boundary.
pub fn read_wire(input: &mut impl Read, max_frame_size: usize) -> io::Result<Option<Event>> {
    WireDecoder::new(max_frame_size).read(input)
}

pub(crate) fn read_payload(input: &mut impl Read, len: usize) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    input.take(len as u64).read_to_end(&mut data)?;
    if data.len() != len {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thin_descriptor_reader_applies_the_class_filter_to_reference_arrays() {
        let mut descriptor = Vec::new();
        let allowed = "[[Ljava.lang.String;";
        write_descriptor(&mut descriptor, allowed).unwrap();
        assert_eq!(
            read_descriptor(&mut descriptor.as_slice()).unwrap(),
            allowed
        );

        descriptor.clear();
        write_descriptor(&mut descriptor, "[[Lexample.protocol.Unrelated;").unwrap();
        let error = read_descriptor(&mut descriptor.as_slice()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("example.protocol.Unrelated"));
    }
}
