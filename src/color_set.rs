//! Forge color-set display order, indexed by the five-bit WUBRG mask.
use crate::mana::Color;
use std::sync::LazyLock;

const SHARDS: [&str; 32] = [
    "C", "W", "U", "WU", "B", "WB", "UB", "WUB", "R", "RW", "UR", "URW", "BR", "RWB", "UBR",
    "WUBR", "G", "GW", "GU", "GWU", "BG", "WBG", "BGU", "GWUB", "RG", "RGW", "GUR", "RGWU", "BRG",
    "BRGW", "UBRG", "WUBRG",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ColorSet(u8);

impl ColorSet {
    pub fn from_mask(mask: u8) -> Self {
        Self(mask & 31)
    }

    pub fn colors(self) -> impl Iterator<Item = Color> {
        SHARDS[usize::from(self.0)]
            .bytes()
            .map(|symbol| match symbol {
                b'W' => Color::White,
                b'U' => Color::Blue,
                b'B' => Color::Black,
                b'R' => Color::Red,
                b'G' => Color::Green,
                b'C' => Color::Colorless,
                _ => unreachable!(),
            })
    }

    pub fn symbols(self) -> &'static str {
        static SYMBOLS: LazyLock<[String; 32]> = LazyLock::new(|| {
            SHARDS.map(|shards| {
                let mut result = String::with_capacity(3 * shards.len());
                for symbol in shards.chars() {
                    result.push('{');
                    result.push(symbol);
                    result.push('}');
                }
                result
            })
        });
        &SYMBOLS[usize::from(self.0)]
    }
}
