//! Java data streams encode UTF-16 code units separately, including unpaired surrogates.
use super::{invalid, read_array};
use std::fmt;
use std::io::{self, Read, Write};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JavaString(pub std::sync::Arc<[u16]>);

impl From<&str> for JavaString {
    fn from(value: &str) -> Self {
        Self(value.encode_utf16().collect())
    }
}

impl fmt::Display for JavaString {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}", String::from_utf16_lossy(&self.0))
    }
}

impl JavaString {
    pub(super) fn encoded_len(&self) -> usize {
        self.0
            .iter()
            .map(|unit| match unit {
                1..=0x7f => 1,
                0..=0x7ff => 2,
                _ => 3,
            })
            .sum()
    }

    pub(super) fn write_body(&self, out: &mut impl Write) -> io::Result<()> {
        for &unit in self.0.iter() {
            let lo = (unit & 0x3f) as u8 | 0x80;
            match unit {
                1..=0x7f => out.write_all(&[unit as u8])?,
                0..=0x7ff => out.write_all(&[0xc0 | (unit >> 6) as u8, lo])?,
                _ => out.write_all(&[
                    0xe0 | (unit >> 12) as u8,
                    0x80 | ((unit >> 6) & 0x3f) as u8,
                    lo,
                ])?,
            }
        }
        Ok(())
    }

    pub(crate) fn write_short(&self, out: &mut impl Write) -> io::Result<()> {
        let len = u16::try_from(self.encoded_len())
            .map_err(|_| invalid("Java UTF field exceeds 65535 bytes"))?;
        out.write_all(&len.to_be_bytes())?;
        self.write_body(out)
    }

    pub(crate) fn read_short(input: &mut impl Read) -> io::Result<Self> {
        let len = u16::from_be_bytes(read_array(input)?);
        let mut bytes = vec![0; usize::from(len)];
        input.read_exact(&mut bytes)?;
        Self::decode(&bytes)
    }

    pub(super) fn decode(bytes: &[u8]) -> io::Result<Self> {
        let mut units = Vec::with_capacity(bytes.len());
        let mut source = bytes.iter().copied();
        while let Some(first) = source.next() {
            let mut continuation = || {
                source
                    .next()
                    .filter(|b| b & 0xc0 == 0x80)
                    .map(|b| u16::from(b & 0x3f))
                    .ok_or_else(|| invalid("invalid modified UTF continuation"))
            };
            let first = u16::from(first);
            units.push(match first {
                0..=0x7f => first,
                0xc0..=0xdf => ((first & 0x1f) << 6) | continuation()?,
                0xe0..=0xef => ((first & 0xf) << 12) | (continuation()? << 6) | continuation()?,
                _ => return Err(invalid("invalid modified UTF leading byte")),
            });
        }
        Ok(Self(units.into()))
    }
}
