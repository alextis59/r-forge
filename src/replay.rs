//! Streaming Forge format-2 replay container. Encoded frames remain available for forwarding.
use crate::netplay::{Event, JavaString, MAX_PAYLOAD, invalid, read_array, read_payload};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAGIC: [u8; 4] = *b"FRP1";
const FORMAT: u32 = 2;
// Implementation-Version in the pinned desktop JAR manifest (BuildInfo.getVersionString()).
const PINNED_BUILD: &str = "2.0.16-SNAPSHOT-11.11";
const BUFFER_SIZE: usize = 32 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Header {
    pub version: JavaString,
    pub start_millis: i64,
    pub title: JavaString,
}

impl Header {
    pub fn new(title: impl Into<JavaString>) -> Self {
        let start_millis = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
            Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(i64::MAX),
        };
        Self {
            version: PINNED_BUILD.into(),
            start_millis,
            title: title.into(),
        }
    }

    fn bytes(&self) -> io::Result<Vec<u8>> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&FORMAT.to_be_bytes());
        self.version.write_short(&mut bytes)?;
        bytes.extend_from_slice(&self.start_millis.to_be_bytes());
        self.title.write_short(&mut bytes)?;
        Ok(bytes)
    }

    fn read(input: &mut impl Read) -> io::Result<Self> {
        if read_array::<4>(input)? != MAGIC {
            return Err(invalid("invalid Forge replay signature"));
        }
        if u32::from_be_bytes(read_array(input)?) != FORMAT {
            return Err(invalid("unsupported Forge replay version"));
        }
        Ok(Self {
            version: JavaString::read_short(input)?,
            start_millis: i64::from_be_bytes(read_array(input)?),
            title: JavaString::read_short(input)?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    pub time_ms: i32,
    pub payload: Vec<u8>,
}

pub struct ReplayReader<R> {
    pub header: Header,
    input: BufReader<R>,
    ended: bool,
}

impl ReplayReader<File> {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::new(File::open(path)?)
    }
}

impl<R: Read> ReplayReader<R> {
    pub fn new(input: R) -> io::Result<Self> {
        let mut input = BufReader::with_capacity(BUFFER_SIZE, input);
        let header = Header::read(&mut input)?;
        Ok(Self {
            header,
            input,
            ended: false,
        })
    }

    fn frame(&mut self) -> io::Result<Frame> {
        let time_ms = i32::from_be_bytes(read_array(&mut self.input)?);
        let len = u32::from_be_bytes(read_array(&mut self.input)?) as usize;
        if len > MAX_PAYLOAD {
            return Err(invalid("invalid Forge replay frame length"));
        }
        Ok(Frame {
            time_ms,
            payload: read_payload(&mut self.input, len)?,
        })
    }
}

impl<R: Read> Iterator for ReplayReader<R> {
    type Item = Frame;
    fn next(&mut self) -> Option<Frame> {
        if self.ended {
            return None;
        }
        let frame = self.frame().ok();
        self.ended = frame.is_none();
        frame
    }
}
impl<R: Read> std::iter::FusedIterator for ReplayReader<R> {}

/// An output error disables subsequent sends. Finishing exposes the first error to the caller.
pub struct ReplayRecorder<W: Write> {
    out: BufWriter<W>,
    started: Instant,
    last_flush: Duration,
    failure: Option<io::Error>,
}

impl ReplayRecorder<File> {
    pub fn create(path: impl AsRef<Path>, title: impl Into<JavaString>) -> io::Result<Self> {
        let header = Header::new(title).bytes()?;
        Self::with_header(File::create(path)?, &header)
    }
}

impl<W: Write> ReplayRecorder<W> {
    pub fn new(out: W, header: &Header) -> io::Result<Self> {
        Self::with_header(out, &header.bytes()?)
    }

    fn with_header(out: W, header: &[u8]) -> io::Result<Self> {
        let mut out = BufWriter::with_capacity(BUFFER_SIZE, out);
        out.write_all(header)?;
        Ok(Self {
            out,
            started: Instant::now(),
            last_flush: Duration::ZERO,
            failure: None,
        })
    }

    pub fn has_failed(&self) -> bool {
        self.failure.is_some()
    }

    pub fn send(&mut self, event: &Event) {
        if self.has_failed() {
            return;
        }
        match event.replay_payload() {
            Ok(bytes) => self.send_payload(&bytes),
            Err(error) => self.failure = Some(error),
        }
    }

    /// The recorder is a spectator. A request that needs an answer is never recorded.
    pub fn send_and_wait(&self, _request: Option<&Event>) -> Option<Event> {
        None
    }

    pub fn send_payload(&mut self, payload: &[u8]) {
        let elapsed = self.started.elapsed();
        self.append(
            i32::try_from(elapsed.as_millis()).unwrap_or(i32::MAX),
            payload,
        )
    }

    /// Preserve the source timestamps when copying a recording, even for opaque messages.
    pub fn append(&mut self, time_ms: i32, payload: &[u8]) {
        if self.has_failed() {
            return;
        }
        self.failure = self.write_frame(time_ms, payload).err();
    }

    fn write_frame(&mut self, time_ms: i32, payload: &[u8]) -> io::Result<()> {
        if payload.len() > MAX_PAYLOAD {
            return Err(invalid("oversized Forge replay frame"));
        }
        self.out.write_all(&time_ms.to_be_bytes())?;
        self.out.write_all(&(payload.len() as u32).to_be_bytes())?;
        self.out.write_all(payload)?;
        let elapsed = self.started.elapsed();
        if elapsed - self.last_flush > Duration::from_secs(5) {
            self.out.flush()?;
            self.last_flush = elapsed;
        }
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<W> {
        let result = match self.failure {
            Some(error) => Err(error),
            None => self.out.flush(),
        };
        // A failed recording should never retry buffered bytes on drop.
        let (writer, _) = self.out.into_parts();
        result.map(|()| writer)
    }
}
