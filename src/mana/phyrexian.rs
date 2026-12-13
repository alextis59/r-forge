use super::{MASKS, ManaCost};

pub(super) const FIRST: usize = 22;
pub(super) const FIRST_HYBRID: usize = FIRST + 5;
pub(super) const COUNT: usize = 15;

/// The optional life component is attached to the individual colored or hybrid shard.
pub(super) fn shard(token: &str) -> Option<usize> {
    let colors = token.strip_suffix(['P', 'p'])?;
    let colors = colors.strip_suffix('/').unwrap_or(colors);
    if colors.starts_with('/') || colors.ends_with('/') || colors.contains("//") {
        return None;
    }
    let mut mask = 0;
    for color in colors.bytes().filter(|&b| b != b'/') {
        let bit = match color.to_ascii_uppercase() {
            b'W' => 1,
            b'U' => 2,
            b'B' => 4,
            b'R' => 8,
            b'G' => 16,
            _ => return None,
        };
        if mask & bit != 0 {
            return None;
        }
        mask |= bit;
    }
    MASKS[FIRST..]
        .iter()
        .position(|&m| m == mask)
        .map(|i| i + FIRST)
}

impl ManaCost {
    pub fn phyrexian_shards(&self) -> u32 {
        self.symbols[FIRST..].iter().map(|&n| u32::from(n)).sum()
    }
    fn without_phyrexian(mut self, index: usize, n: u16) -> Self {
        self.symbols[index] -= n;
        self.remaining -= u32::from(n);
        self
    }
    /// Try mana-only payment first, followed by allocations requiring successively more life.
    /// An explicit choice specifies exactly which colored symbols the player will pay with life.
    pub(crate) fn phyrexian_payment<T>(
        self,
        available_life: i32,
        choice: Option<&Self>,
        mut try_mana: impl FnMut(Self, u32) -> Option<T>,
    ) -> Option<T> {
        if let Some(selected) = choice {
            let count = selected.phyrexian_shards();
            if selected.x_symbols != 0
                || selected.remaining() != count
                || count > available_life.max(0) as u32 / 2
            {
                return None;
            }
            let mut cost = self;
            for (i, &n) in selected.symbols.iter().enumerate().skip(FIRST) {
                if n > cost.symbols[i] {
                    return None;
                }
                cost = cost.without_phyrexian(i, n);
            }
            return try_mana(cost, count * 2);
        }
        if let Some(plan) = try_mana(self, 0) {
            return Some(plan);
        }
        if available_life < 2 || self.symbols[FIRST..] == [0; COUNT] {
            return None;
        }
        fn assign<T>(
            cost: ManaCost,
            kinds: &[(usize, u16)],
            left: u32,
            price: u32,
            pay: &mut impl FnMut(ManaCost, u32) -> Option<T>,
        ) -> Option<T> {
            if left == 0 {
                return pay(cost, price);
            }
            let (&(i, n), rest) = kinds.split_first()?;
            let later: u32 = rest.iter().map(|&(_, count)| u32::from(count)).sum();
            let min = left.saturating_sub(later);
            (min..=left.min(u32::from(n))).find_map(|take| {
                assign(
                    cost.without_phyrexian(i, take as u16),
                    rest,
                    left - take,
                    price,
                    pay,
                )
            })
        }
        let kinds: Vec<_> = self
            .symbols
            .iter()
            .copied()
            .enumerate()
            .skip(FIRST)
            .filter(|&(_, n)| n > 0)
            .collect();
        let limit = self.phyrexian_shards().min(available_life as u32 / 2);
        (1..=limit).find_map(|n| assign(self, &kinds, n, n * 2, &mut try_mana))
    }
}
