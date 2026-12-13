//! The pinned lz4-java library uses its own block framing and a 28-bit XXH32 checksum.
use super::{MAX_PAYLOAD, invalid, read_array};
use std::io;
use xxhash_rust::xxh32::xxh32;

const MAGIC: &[u8; 8] = b"LZ4Block";
const RAW: u8 = 0x10;
const COMPRESSED: u8 = 0x20;

fn checksum(data: &[u8]) -> u32 {
    xxh32(data, 0x9747_b28c) & 0x0fff_ffff
}

fn block(out: &mut Vec<u8>, token: u8, data: &[u8], original_len: usize, sum: u32) {
    out.extend_from_slice(MAGIC);
    out.push(token);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(original_len as u32).to_le_bytes());
    out.extend_from_slice(&sum.to_le_bytes());
    out.extend_from_slice(data);
}

pub(super) fn encode(data: &[u8], level: u8) -> io::Result<Vec<u8>> {
    if data.len() > MAX_PAYLOAD {
        return Err(invalid("object exceeds uncompressed message limit"));
    }
    let mut out = Vec::new();
    for original in data.chunks(1 << (10 + level)) {
        let packed = lz4_flex::block::compress(original);
        let (mode, bytes) = if packed.len() < original.len() {
            (COMPRESSED, packed.as_slice())
        } else {
            (RAW, original)
        };
        block(
            &mut out,
            level | mode,
            bytes,
            original.len(),
            checksum(original),
        );
    }
    block(&mut out, level | RAW, &[], 0, 0);
    if out.len() > MAX_PAYLOAD {
        return Err(invalid("oversized encoded payload"));
    }
    Ok(out)
}

pub(super) fn decode(mut input: &[u8]) -> io::Result<Vec<u8>> {
    if input.len() > MAX_PAYLOAD {
        return Err(invalid("oversized encoded payload"));
    }
    let mut output = Vec::new();
    loop {
        if &read_array::<8>(&mut input)? != MAGIC {
            return Err(invalid("invalid LZ4 block signature"));
        }
        let [token] = read_array(&mut input)?;
        let mode = token & 0xf0;
        let size = u32::from_le_bytes(read_array(&mut input)?) as usize;
        let original = u32::from_le_bytes(read_array(&mut input)?) as usize;
        let sum = u32::from_le_bytes(read_array(&mut input)?);
        if !matches!(mode, RAW | COMPRESSED)
            || (mode == RAW && size != original)
            || original > 1 << (10 + (token & 0x0f))
            || original > MAX_PAYLOAD - output.len()
            || ((size == 0) != (original == 0))
        {
            return Err(invalid("invalid LZ4 block size or mode"));
        }
        if size == 0 {
            return if sum == 0 && input.is_empty() {
                Ok(output)
            } else {
                Err(invalid("invalid LZ4 stream terminator"))
            };
        }
        let (data, rest) = input
            .split_at_checked(size)
            .ok_or_else(|| invalid("truncated LZ4 block"))?;
        input = rest;
        let start = output.len();
        if mode == RAW {
            output.extend_from_slice(data);
        } else {
            output.resize(start + original, 0);
            let len = lz4_flex::block::decompress_into(data, &mut output[start..])
                .map_err(|_| invalid("invalid LZ4 block"))?;
            if len != original {
                return Err(invalid("LZ4 length mismatch"));
            }
        }
        if checksum(&output[start..]) != sum {
            return Err(invalid("LZ4 checksum mismatch"));
        }
    }
}
