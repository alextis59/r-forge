//! Three-turn mana scheduling used to break ties between playable lands.
use crate::game::{Card, Permanent, Player};
use std::collections::HashSet;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub colors: u8,
    pub from: u8,
}
pub struct Wanted {
    pub pips: Vec<u8>,
    pub generic: usize,
    pub weight: f64,
}
pub const MIN_MARGIN: f64 = 10.0;

/// Match each colored pip to a distinct source, rerouting earlier assignments as needed.
pub fn can_pay(pips: &[u8], generic: usize, sources: &[u8]) -> bool {
    if generic > sources.len() || pips.len() > sources.len() - generic {
        return false;
    }
    match_pips(pips, sources.len(), |i, pip| sources[i] & pip != 0)
}
pub(crate) fn match_pips(
    pips: &[u8],
    sources: usize,
    eligible: impl Fn(usize, u8) -> bool,
) -> bool {
    let mut matcher = PipMatcher::new(sources);
    pips.iter().all(|&pip| matcher.add(pip, &eligible))
}
/// Incrementally match pips to distinct sources, preserving prior requirements on a failed addition.
pub(crate) struct PipMatcher {
    assigned: Vec<Option<u8>>,
    seen: Vec<bool>,
}
impl PipMatcher {
    pub(crate) fn new(count: usize) -> Self {
        Self {
            assigned: vec![None; count],
            seen: vec![false; count],
        }
    }
    pub(crate) fn add(&mut self, pip: u8, eligible: &impl Fn(usize, u8) -> bool) -> bool {
        self.seen.fill(false);
        self.assign(pip, eligible)
    }
    fn assign(&mut self, pip: u8, eligible: &impl Fn(usize, u8) -> bool) -> bool {
        for n in 0..self.assigned.len() {
            if self.seen[n] || !eligible(n, pip) {
                continue;
            }
            self.seen[n] = true;
            if self.assigned[n].is_none_or(|previous| self.assign(previous, eligible)) {
                self.assigned[n] = Some(pip);
                return true;
            }
        }
        false
    }
}

pub fn score(sources: &[Source], hand: &[Wanted], demand: [f64; 5]) -> f64 {
    let mut cast = vec![false; hand.len()];
    let mut total = 0.;
    for (turn, decay) in [1., 0.7, 0.5].into_iter().enumerate() {
        let available = sources
            .iter()
            .filter(|s| s.from as usize <= turn)
            .map(|s| s.colors)
            .collect::<Vec<_>>();
        let mut pips = Vec::new();
        let mut generic = 0;
        for (i, spell) in hand.iter().enumerate() {
            if cast[i] {
                continue;
            }
            let before = pips.len();
            pips.extend_from_slice(&spell.pips);
            if can_pay(&pips, generic + spell.generic, &available) {
                generic += spell.generic;
                total += spell.weight * decay;
                cast[i] = true;
            } else {
                pips.truncate(before);
            }
        }
    }
    for (color, d) in demand.iter().enumerate() {
        let count = sources
            .iter()
            .filter(|s| s.colors & (1 << color) != 0)
            .count();
        total += d * match count {
            0 => 0.,
            1 => 18.,
            _ => 30.,
        };
    }
    total
}

pub fn battlefield_sources(p: &Player) -> Vec<Source> {
    let mut units = Vec::new();
    for b in &p.battlefield {
        let Some(a) = p.effective_mana(&b.card) else {
            continue;
        };
        if a.sacrifice != crate::mana::SacrificeCost::None {
            continue;
        }
        let source = Source {
            colors: a.colors | if b.card.has_type("Snow") { 64 } else { 0 },
            from: u8::from(
                b.tapped
                    || matches!(b.card.permanent, Permanent::Creature { .. })
                        && b.summoning_sick
                        && !b.has_haste(),
            ),
        };
        units.extend(std::iter::repeat_n(source, usize::from(a.amount.min(4))));
    }
    units
}
pub fn library_demand(cards: &[Card]) -> [f64; 5] {
    let mut count = 0;
    let mut freq = [0usize; 5];
    for card in cards {
        if card.is_land() {
            continue;
        }
        count += 1;
        let colors = card.cost.color_profile();
        for (i, n) in freq.iter_mut().enumerate() {
            if colors & (1 << i) != 0 {
                *n += 1;
            }
        }
    }
    freq.map(|n| (2.0 * n as f64 / count.max(1) as f64).min(1.))
}
pub fn choose(
    base: &[Source],
    options: &[Source],
    hand: &[Wanted],
    demand: [f64; 5],
) -> Option<usize> {
    if options.len() < 2 || options.iter().all(|s| s == &options[0]) {
        return None;
    }
    fn future(
        sources: &mut Vec<Source>,
        options: &[Source],
        used: &mut [bool],
        turn: u8,
        hand: &[Wanted],
        demand: [f64; 5],
    ) -> f64 {
        if turn >= 3 {
            return score(sources, hand, demand);
        }
        let mut best: Option<f64> = None;
        let mut seen = HashSet::new();
        for (i, land) in options.iter().enumerate() {
            if used[i] || !seen.insert((land.colors, land.from)) {
                continue;
            }
            used[i] = true;
            sources.push(Source {
                colors: land.colors,
                from: turn.saturating_add(land.from),
            });
            let value = future(sources, options, used, turn + 1, hand, demand);
            sources.pop();
            used[i] = false;
            best = Some(best.map_or(value, |b| b.max(value)));
        }
        best.unwrap_or_else(|| score(sources, hand, demand))
    }
    let mut used = vec![false; options.len()];
    let mut sources = base.to_vec();
    let mut seen = HashSet::new();
    let mut choices = Vec::new();
    for (i, &land) in options.iter().enumerate() {
        if !seen.insert((land.colors, land.from)) {
            continue;
        }
        sources.push(land);
        used[i] = true;
        choices.push((i, future(&mut sources, options, &mut used, 1, hand, demand)));
        sources.pop();
        used[i] = false;
    }
    choices.sort_by(|a, b| b.1.total_cmp(&a.1));
    (choices[0].1 - choices[1].1 >= MIN_MARGIN).then_some(choices[0].0)
}
pub fn preferred_basic(p: &Player) -> Option<usize> {
    basic_with_policy(p, true)
}
pub fn basic_with_policy(p: &Player, enabled: bool) -> Option<usize> {
    choose_land_with_policy(p, enabled, |card| card.enters_tapped(p))
}
pub(crate) fn for_game(
    game: &crate::game::Game,
    seat: crate::game::Seat,
    enabled: bool,
) -> Option<usize> {
    choose_land_with_policy(game.player(seat), enabled, |card| {
        game.predict_land_enters_tapped(seat, card)
    })
}
fn choose_land_with_policy(
    p: &Player,
    enabled: bool,
    enters_tapped: impl Fn(&Card) -> bool + std::panic::RefUnwindSafe,
) -> Option<usize> {
    let mut lands: Vec<_> = p
        .hand
        .iter()
        .enumerate()
        .filter(|(_, c)| p.wants_land_drop(c))
        .map(|(i, _)| i)
        .collect();
    if lands.len() < 2 {
        return lands.first().copied();
    }
    if lands
        .iter()
        .any(|&i| p.hand[i].dynamic_mana != Some(crate::mana::DynamicMana::OpposingLandColors))
    {
        lands.retain(|&i| {
            p.hand[i].dynamic_mana != Some(crate::mana::DynamicMana::OpposingLandColors)
        });
    }
    if let Some(preferred) = p.depths_land_drop(&lands) {
        return Some(preferred);
    }
    if enabled && let Some(i) = choose_playable(p, &lands, &enters_tapped) {
        return Some(i);
    }
    let spells = || p.hand.iter().filter(|c| !c.is_land());
    if spells().next().is_some() && lands.len() > 1 {
        let untapped: Vec<_> = lands
            .iter()
            .copied()
            .filter(|&i| !enters_tapped(&p.hand[i]))
            .collect();
        if !untapped.is_empty() && untapped.len() < lands.len() {
            let available = p.available_mana_estimate();
            let increment = untapped
                .iter()
                .map(|&i| {
                    let c = &p.hand[i];
                    p.mana_for_land_drop(c, true)
                        .into_iter()
                        .chain(c.additional_mana_abilities())
                        .map(|a| usize::from(a.amount))
                        .chain(
                            c.mana_filters
                                .iter()
                                .map(|f| p.mana_filter_output(f).amount()),
                        )
                        .max()
                        .unwrap_or(0)
                })
                .max()
                .unwrap_or(0);
            if available > 6
                || increment > 0
                    && spells().any(|c| {
                        let mv = c.printed_mana_value() as usize;
                        (mv > available && mv <= available.saturating_add(increment))
                            || (c.cost.x_symbols > 0 && mv >= available)
                    })
            {
                lands = untapped;
            }
        }
    }
    if lands.len() == 1 {
        return lands.first().copied();
    }
    let basics = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
    if !p.battlefield.iter().any(|b| b.card.is_land()) {
        for (color, basic) in basics.iter().enumerate() {
            let bit = 1 << color;
            if spells().any(|c| c.printed_mana_value() == 1 && c.colors & bit != 0)
                && let Some(&i) = lands.iter().find(|&&i| {
                    let c = &p.hand[i];
                    c.has_type(basic)
                        || p.effective_abilities(c).any(|a| a.colors & bit != 0)
                        || c.mana_filters.iter().any(|f| {
                            f.fee.remaining() == 0 && p.mana_filter_output(f).colors() & bit != 0
                        })
                })
            {
                return Some(i);
            }
        }
    }
    let count_pips = |c: &Card| {
        let mut counts = [0i64; 6];
        for mask in p.effective_abilities(c).map(|a| a.colors).chain(
            c.mana_filters
                .iter()
                .map(|f| p.mana_filter_output(f).colors()),
        ) {
            for (i, n) in counts.iter_mut().enumerate() {
                *n += i64::from(mask & (1 << i) != 0);
            }
        }
        counts
    };
    let mut available = [0i64; 6];
    for b in &p.battlefield {
        for (n, more) in available.iter_mut().zip(count_pips(&b.card)) {
            *n += more;
        }
    }
    lands.into_iter().max_by_key(|&i| {
        let c = &p.hand[i];
        let new_types = basics
            .iter()
            .filter(|ty| {
                c.has_type(ty)
                    && !p
                        .battlefield
                        .iter()
                        .any(|b| b.card.is_land() && b.card.has_type(ty))
            })
            .count();
        let new_pips: i64 = count_pips(c)
            .iter()
            .zip(available)
            .map(|(n, held)| n * 50 / (held + 1))
            .sum();
        (
            crate::state_evaluator::land_value(p, c) + 25 * new_types as i64 + new_pips,
            std::cmp::Reverse(i),
        )
    })
}
/// An optional refinement to the legal land list. A failed enters-tapped predicate yields no preference.
pub fn choose_playable(
    p: &Player,
    playable: &[usize],
    enters_tapped: impl Fn(&Card) -> bool + std::panic::RefUnwindSafe,
) -> Option<usize> {
    if playable.len() < 2 {
        return None;
    }
    let mut options = Vec::with_capacity(playable.len());
    for &index in playable {
        let c = p.hand.get(index)?;
        c.first_land_face()?;
        let tapped = std::panic::catch_unwind(|| enters_tapped(c)).ok()?;
        options.push(Source {
            colors: p
                .mana_for_land_drop(c, true)
                .map_or(0, |m| m.colors | if c.has_type("Snow") { 64 } else { 0 }),
            from: if let Some(ability) = p.mana_for_land_drop(c, true) {
                u8::from(
                    tapped
                        || ability.taps
                            && matches!(c.permanent, Permanent::Creature { .. })
                            && !c.keywords.haste,
                )
            } else {
                u8::MAX
            },
        });
    }
    if options.iter().all(|s| *s == options[0]) {
        return None;
    }
    let mut hand = p
        .hand
        .iter()
        .filter(|c| !c.is_land())
        .map(|c| {
            let (generic, pips) = c.cost.planned_pips();
            Wanted {
                generic,
                pips,
                weight: 60. + 30. * f64::from(c.cost.remaining().clamp(1, 8)),
            }
        })
        .collect::<Vec<_>>();
    hand.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    hand.truncate(12);
    choose(
        &battlefield_sources(p),
        &options,
        &hand,
        library_demand(&p.library),
    )
    .map(|i| playable[i])
}

/// Read printed costs for evaluating a hand even when its spells cannot be simulated yet.
pub fn wanted_from_scripts<'a>(
    cards: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<Wanted>, String> {
    let mut wanted = Vec::new();
    for script in cards {
        let field = |prefix: &str| script.lines().find_map(|l| l.strip_prefix(prefix));
        let types = field("Types:").ok_or("missing types")?;
        let cost = field("ManaCost:").ok_or("missing cost")?;
        if types.split_whitespace().any(|t| t == "Land") || cost == "no cost" {
            continue;
        }
        let mut generic = 0usize;
        let mut mana_value = 0usize;
        let mut pips = Vec::new();
        for shard in cost.split_whitespace() {
            let value = if let Ok(n) = shard.parse::<u16>() {
                generic += usize::from(n);
                usize::from(n)
            } else if shard == "X" {
                0
            } else {
                let mut mask = 0u8;
                for letter in shard.chars() {
                    mask |= match letter {
                        'W' => 1,
                        'U' => 2,
                        'B' => 4,
                        'R' => 8,
                        'G' => 16,
                        'C' => 32,
                        '2' | 'P' | 'S' => 0,
                        _ => return Err(format!("unsupported planning shard {shard}")),
                    };
                }
                if shard.starts_with('2') {
                    generic += 2;
                    2
                } else if shard.ends_with('P') {
                    1
                } else if mask == 0 {
                    generic += 1;
                    1
                } else {
                    pips.push(mask);
                    1
                }
            };
            mana_value += value;
        }
        wanted.push(Wanted {
            generic,
            pips,
            weight: 60. + 30. * mana_value.clamp(1, 8) as f64,
        });
    }
    wanted.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    wanted.truncate(12);
    Ok(wanted)
}
