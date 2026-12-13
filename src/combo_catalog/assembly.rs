//! Assemble a complete hand in catalog order. Forge's dedicated combo policies run separately.
use super::{Catalog, Entry, PAIR_NUMBER_BASE};
use crate::{
    ai_lists::normalize,
    game::{CastFrom, Game, Outcome, Phase, Seat, Target},
};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

const DEDICATED: &[&str] = &[
    "Channel",
    "Time Vault",
    "Thassa's Oracle",
    "Doomsday",
    "Demonic Consultation",
    "Hermit Druid",
    "Tinker",
    "Ad Nauseam",
    "Tendrils",
    "Yawgmoth's Will",
    "Illusions of Grandeur",
    "Painter's Servant",
    "Hive Mind",
    "Dark Depths",
];

impl Entry {
    pub fn has_dedicated_play(&self) -> bool {
        DEDICATED.iter().any(|prefix| {
            self.name.starts_with(prefix)
                || self.number >= PAIR_NUMBER_BASE
                    && self.specs.iter().any(|s| s.starts_with(prefix))
        })
    }
}

fn by_name() -> &'static HashMap<String, Vec<&'static Entry>> {
    static INDEX: OnceLock<HashMap<String, Vec<&Entry>>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index: HashMap<String, Vec<&Entry>> = HashMap::new();
        for entry in Catalog::bundled()
            .entries
            .iter()
            .chain(Catalog::commander_entries())
            .filter(|e| !e.has_dedicated_play())
        {
            for name in entry.slots.iter().flatten() {
                let found = index.entry(name.clone()).or_default();
                if found.last().is_none_or(|e| e.number != entry.number) {
                    found.push(entry);
                }
            }
        }
        index
    })
}

fn in_hand(entry: &Entry, hand: &[String], play: &[String], yard: &[String]) -> Option<Vec<usize>> {
    let mut pieces = Vec::new();
    for slot in &entry.slots {
        if play.iter().any(|n| slot.contains(n)) {
            continue;
        }
        if let Some(i) = hand.iter().position(|n| slot.contains(n)) {
            pieces.push(i);
        } else if !yard.iter().any(|n| slot.contains(n)) {
            return None;
        }
    }
    Some(pieces)
}

pub(crate) struct AssemblyChoice<T> {
    pub source: CastFrom,
    pub approval: T,
    pub remaining: Vec<usize>,
}

impl Game<'_> {
    /// Ask the controller to approve individual spell candidates, in the order Forge would try them.
    pub fn assemble_combo(
        &self,
        seat: Seat,
        candidates: &[CastFrom],
        mut approve: impl FnMut(CastFrom) -> Option<Target>,
    ) -> Option<(CastFrom, Target)> {
        self.assembly_choice(seat, candidates, |source| {
            let target = approve(source)?;
            let card = source.card_in(self, seat)?;
            (card.cost.x_symbols == 0 || self.ai_x(source, target) > 0).then_some(target)
        })
        .map(|choice| (choice.source, choice.approval))
    }

    pub(crate) fn assembly_choice<T>(
        &self,
        seat: Seat,
        candidates: &[CastFrom],
        mut approve: impl FnMut(CastFrom) -> Option<T>,
    ) -> Option<AssemblyChoice<T>> {
        if self.outcome != Outcome::InProgress
            || seat != self.active
            || self.stack_size() != 0
            || !matches!(self.phase, Phase::Main1 | Phase::Main2)
        {
            return None;
        }
        let p = self.player(seat);
        let mut entries = BTreeMap::new();
        let index = by_name();
        for source in candidates {
            if let CastFrom::Hand(i) = *source
                && let Some(c) = p.hand.get(i)
                && let Some(matches) = index.get(&normalize(c.name))
            {
                entries.extend(matches.iter().map(|&e| (e.number, e)));
            }
        }
        if entries.is_empty() {
            return None;
        }
        let hand: Vec<_> = p.hand.iter().map(|c| normalize(c.name)).collect();
        let play: Vec<_> = p
            .battlefield
            .iter()
            .map(|b| normalize(b.card.name))
            .collect();
        let yard: Vec<_> = p.graveyard.iter().map(|c| normalize(c.name)).collect();
        let mana = p.available_mana_estimate();
        for e in entries.values() {
            let Some(mut pieces) = in_hand(e, &hand, &play, &yard) else {
                continue;
            };
            pieces.retain(|&i| !p.hand[i].is_land());
            if pieces.is_empty()
                || pieces.iter().any(|&i| {
                    let c = &p.hand[i];
                    self.hold_land_exchange(seat, c)
                        || e.number >= PAIR_NUMBER_BASE
                            && (c.has_type("Instant") || c.has_type("Sorcery"))
                })
            {
                continue;
            }
            let cost: u64 = pieces
                .iter()
                .map(|&i| {
                    let c = &p.hand[i];
                    u64::from(c.printed_mana_value()) + if c.cost.x_symbols > 0 { 2 } else { 0 }
                })
                .sum();
            if (mana as u64) < cost {
                continue;
            }
            pieces.sort_by_key(|&i| (p.hand[i].cost.x_symbols > 0, p.hand[i].printed_mana_value()));
            for &i in &pieces {
                let source = CastFrom::Hand(i);
                if candidates.contains(&source)
                    && let Some(approval) = approve(source)
                {
                    pieces.retain(|&other| other != i);
                    return Some(AssemblyChoice {
                        source,
                        approval,
                        remaining: pieces,
                    });
                }
            }
        }
        None
    }
}
