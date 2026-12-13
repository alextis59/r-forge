//! A frame decoder for both blocking readers and temporarily idle sockets.
use super::{Event, MAX_PAYLOAD, invalid};
use std::{
    io::{self, Read},
    net::TcpStream,
};

/// Bound the work in a poll even when a peer drips bytes continuously.
pub(super) struct SocketPoll<'a> {
    stream: &'a mut TcpStream,
    remaining_reads: u8,
}

impl<'a> SocketPoll<'a> {
    pub(super) fn new(stream: &'a mut TcpStream) -> Self {
        Self {
            stream,
            remaining_reads: 8,
        }
    }
}

impl Read for SocketPoll<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining_reads == 0 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.remaining_reads -= 1;
        self.stream.read(buf)
    }
}

#[derive(Debug)]
pub struct WireDecoder {
    limit: usize,
    header: [u8; 4],
    header_read: usize,
    payload: Vec<u8>,
    end: Option<usize>,
    invalid_frame: bool,
}

impl WireDecoder {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            header: [0; 4],
            header_read: 0,
            payload: Vec::new(),
            end: None,
            invalid_frame: false,
        }
    }

    /// Retains every accepted byte when the underlying reader times out or would block.
    pub fn read(&mut self, input: &mut impl Read) -> io::Result<Option<Event>> {
        if self.invalid_frame {
            return Err(invalid("wire decoder lost framing"));
        }
        while self.header_read < self.header.len() {
            let count = read_retry(input, &mut self.header[self.header_read..])?;
            if count == 0 {
                if self.header_read == 0 {
                    return Ok(None);
                }
                return self.truncated();
            }
            self.header_read += count;
        }
        let end = match self.end {
            Some(end) => end,
            None => {
                let length = u32::from_be_bytes(self.header) as usize;
                if length > MAX_PAYLOAD || length.saturating_add(4) > self.limit {
                    self.invalid_frame = true;
                    return Err(invalid("wire frame exceeds size limit"));
                }
                self.end = Some(length);
                length
            }
        };
        while self.payload.len() < end {
            let current = self.payload.len();
            let next = end.min(current + 8192);
            self.payload.resize(next, 0);
            let result = read_retry(input, &mut self.payload[current..]);
            self.payload
                .truncate(current + result.as_ref().copied().unwrap_or(0));
            if result? == 0 {
                return self.truncated();
            }
        }
        let result = Event::decode_payload(&self.payload);
        self.payload.clear();
        self.end = None;
        self.header_read = 0;
        result.map(Some)
    }

    fn truncated(&mut self) -> io::Result<Option<Event>> {
        self.invalid_frame = true;
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

fn read_retry(input: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    loop {
        match input.read(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => return result,
        }
    }
}
