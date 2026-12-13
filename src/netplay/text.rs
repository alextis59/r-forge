//! Safe text views for network messages and player names.
use super::JavaString;

pub const DEFAULT_MAX_UNITS: usize = 512;
const TRUNCATED: &str = "…[truncated]";
const HEX: &[u8; 16] = b"0123456789abcdef";

/// Render C0 and C1 controls as visible escapes for a single log record.
pub fn for_log(text: Option<&JavaString>, max_units: usize) -> Option<JavaString> {
    text.map(|value| scrub(value, max_units, true))
}

/// Strip C0 and C1 controls before displaying remote text in a chat pane.
pub fn for_display(text: Option<&JavaString>, max_units: usize) -> Option<JavaString> {
    text.map(|value| scrub(value, max_units, false))
}

fn control(unit: u16) -> bool {
    matches!(unit, 0..=0x1f | 0x7f..=0x9f)
}

fn scrub(text: &JavaString, max_units: usize, escape: bool) -> JavaString {
    // The pinned service measures Java String.length(), in UTF-16 units.
    let all = text.0.as_ref();
    let clipped = &all[..all.len().min(max_units)];
    if clipped.len() == all.len() && !clipped.iter().copied().any(control) {
        return text.clone();
    }
    let mut safe = Vec::with_capacity(clipped.len());
    for &unit in clipped {
        match unit {
            0x0a if escape => safe.extend([u16::from(b'\\'), u16::from(b'n')]),
            0x0d if escape => safe.extend([u16::from(b'\\'), u16::from(b'r')]),
            0x09 if escape => safe.extend([u16::from(b'\\'), u16::from(b't')]),
            unit if control(unit) => {
                if escape {
                    safe.extend([
                        u16::from(b'\\'),
                        u16::from(b'u'),
                        u16::from(b'0'),
                        u16::from(b'0'),
                    ]);
                    safe.push(u16::from(HEX[usize::from(unit >> 4)]));
                    safe.push(u16::from(HEX[usize::from(unit & 15)]));
                }
            }
            unit => safe.push(unit),
        }
    }
    if clipped.len() < all.len() {
        safe.extend(TRUNCATED.encode_utf16());
    }
    JavaString(safe.into())
}
