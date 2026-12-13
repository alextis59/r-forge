//! Each bit is a land quality that can make an attacker with landwalk unblockable.
use super::Player;

const BASIC_TYPES: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
const DESERT: u16 = 1 << 5;
const LEGENDARY: u16 = 1 << 6;
const NONBASIC: u16 = 1 << 7;
const SNOW: u16 = 1 << 8;
const SNOW_TYPE_OFFSET: u32 = 9;

pub(crate) fn condition(rule: &str) -> Option<u16> {
    let predicate = rule.split(':').next()?;
    match predicate {
        "Desert" => Some(DESERT),
        "Land.Legendary" => Some(LEGENDARY),
        "Land.nonBasic" => Some(NONBASIC),
        "Land.Snow" => Some(SNOW),
        _ => {
            let base = predicate.strip_suffix(".Snow");
            let i = BASIC_TYPES
                .iter()
                .position(|&s| s == base.unwrap_or(predicate))?;
            Some((1u16 << i) << if base.is_some() { SNOW_TYPE_OFFSET } else { 0 })
        }
    }
}

pub(crate) fn land_qualities(types: &str) -> u16 {
    let has = |ty| types.split_whitespace().any(|s| s == ty);
    if !has("Land") {
        return 0;
    }
    let basic = BASIC_TYPES
        .iter()
        .enumerate()
        .fold(0u16, |mask, (i, ty)| mask | (u16::from(has(ty)) << i));
    basic
        | if has("Basic") { 0 } else { NONBASIC }
        | if has("Desert") { DESERT } else { 0 }
        | if has("Legendary") { LEGENDARY } else { 0 }
        | if has("Snow") {
            SNOW | (basic << SNOW_TYPE_OFFSET)
        } else {
            0
        }
}
impl Player<'_> {
    pub(crate) fn landwalk_qualities(&self) -> u16 {
        self.battlefield
            .iter()
            .fold(0, |types, b| types | b.card.landwalk_qualities)
    }
}
