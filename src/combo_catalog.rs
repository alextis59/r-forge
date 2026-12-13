//! Forge's multi-slot combos and opponent threat evaluation. Only public opponent zones are visible.
mod assembly;
use crate::{
    ai_lists::{AiLists, deck_keys, fields, normalize},
    game::{Card, Game, Seat},
};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::OnceLock,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Win,
    Lock,
}
#[derive(Debug)]
pub struct Entry {
    pub number: usize,
    pub name: String,
    pub kind: Kind,
    pub specs: Vec<String>,
    slots: Vec<Vec<String>>,
}
impl Entry {
    fn new(number: usize, kind: Kind, name: &str, specs: &[&str]) -> Self {
        Self {
            number,
            kind,
            name: name.into(),
            specs: specs.iter().map(|s| s.to_string()).collect(),
            slots: specs
                .iter()
                .map(|s| s.split(" / ").map(normalize).collect())
                .collect(),
        }
    }
    fn fillers(&self, cards: &[Piece], skip: Option<usize>) -> Vec<usize> {
        let mut used = Vec::new();
        for slot in &self.slots {
            if let Some(i) = (0..cards.len())
                .find(|&i| Some(i) != skip && !used.contains(&i) && slot.contains(&cards[i].key))
            {
                used.push(i);
            }
        }
        used
    }
}
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub problems: Vec<String>,
    by_card: HashMap<String, Vec<usize>>,
}
struct Piece {
    key: String,
    permanent: bool,
    board: bool,
}
impl Piece {
    fn new(c: &Card, board: bool) -> Self {
        Self {
            key: normalize(c.name),
            permanent: c.types.split_whitespace().any(|t| {
                matches!(
                    t,
                    "Artifact" | "Battle" | "Creature" | "Enchantment" | "Land" | "Planeswalker"
                )
            }),
            board,
        }
    }
}
pub const PAIR_NUMBER_BASE: usize = 1000;
impl Catalog {
    pub fn parse(text: &str) -> Self {
        let mut cat = Self {
            entries: Vec::new(),
            problems: Vec::new(),
            by_card: HashMap::new(),
        };
        for line in text.lines() {
            let spec = fields(line);
            if spec.is_empty() {
                continue;
            }
            let kind = match spec[0].to_ascii_lowercase().as_str() {
                "win" => Some(Kind::Win),
                "lock" => Some(Kind::Lock),
                _ => None,
            };
            let Some(kind) =
                kind.filter(|_| spec.len() >= 4 && spec[2..].iter().all(|s| !s.is_empty()))
            else {
                cat.problems.push(format!("invalid combo: {line}"));
                continue;
            };
            let index = cat.entries.len();
            let e = Entry::new(index + 1, kind, spec[1], &spec[2..]);
            for key in e.slots.iter().flatten().collect::<HashSet<_>>() {
                cat.by_card.entry(key.clone()).or_default().push(index);
            }
            cat.entries.push(e);
        }
        cat
    }
    pub fn bundled() -> &'static Self {
        static CATALOG: OnceLock<Catalog> = OnceLock::new();
        CATALOG.get_or_init(|| Self::parse(include_str!("../resources/lists/ai-combos.txt")))
    }
    pub fn commander_entries() -> &'static [Entry] {
        static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
        ENTRIES.get_or_init(|| {
            AiLists::bundled()
                .all_pairs()
                .into_iter()
                .filter(|p| p.keys[0] != p.keys[1])
                .enumerate()
                .map(|(i, p)| {
                    Entry::new(
                        PAIR_NUMBER_BASE + i,
                        Kind::Win,
                        &format!("{} + {}", p.first, p.second),
                        &[&p.first, &p.second],
                    )
                })
                .collect()
        })
    }
    pub fn in_names<'n>(&self, names: impl IntoIterator<Item = &'n str>) -> Vec<&Entry> {
        let keys = deck_keys(names);
        self.entries
            .iter()
            .filter(|e| {
                e.slots
                    .iter()
                    .all(|slot| slot.iter().any(|k| keys.contains(k)))
            })
            .collect()
    }
    fn candidates(&self, pieces: &[Piece]) -> BTreeSet<usize> {
        pieces
            .iter()
            .filter_map(|p| self.by_card.get(&p.key))
            .flatten()
            .copied()
            .collect()
    }
    /// Forge reserves command-zone mana for another slot of an assembled WIN entry.
    pub fn can_use_command_mana_for(
        &self,
        game: &Game,
        seat: Seat,
        source: &Card,
        payoff: &Card,
    ) -> bool {
        let same = |a: &Card, b: &Card| {
            std::ptr::eq(a, b) || a.game_id.is_some() && a.game_id == b.game_id
        };
        if same(source, payoff)
            || !payoff.ignore_legend_rule
                && crate::ability::svar(payoff.script, "AILegendaryException").is_none()
                && game.duplicates_working_legend(seat, payoff)
        {
            return false;
        }
        let source_key = normalize(source.effect_source.map_or(source.name, |s| s.0));
        let Some(entries) = self.by_card.get(&source_key) else {
            return false;
        };
        let payoff_key = normalize(payoff.name);
        let p = game.player(seat);
        let available: Vec<_> = p
            .battlefield
            .iter()
            .map(|b| &b.card)
            .chain(&p.hand)
            .chain(&p.command_zone)
            .filter(|c| !same(c, source) && !same(c, payoff))
            .map(|c| normalize(c.name))
            .collect();
        for entry in entries
            .iter()
            .map(|&i| &self.entries[i])
            .filter(|e| e.kind == Kind::Win)
        {
            for (s, _) in entry
                .slots
                .iter()
                .enumerate()
                .filter(|(_, slot)| slot.contains(&source_key))
            {
                for (d, _) in entry
                    .slots
                    .iter()
                    .enumerate()
                    .filter(|(i, slot)| *i != s && slot.contains(&payoff_key))
                {
                    let mut used = Vec::new();
                    if entry
                        .slots
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != s && *i != d)
                        .all(|(_, slot)| {
                            if let Some(i) = available
                                .iter()
                                .enumerate()
                                .position(|(i, k)| !used.contains(&i) && slot.contains(k))
                            {
                                used.push(i);
                                true
                            } else {
                                false
                            }
                        })
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn term(&self, g: &Game, seat: Seat) -> i32 {
        let p = g.player(seat);
        let own: Vec<_> = p
            .battlefield
            .iter()
            .map(|b| Piece::new(&b.card, true))
            .chain(p.hand.iter().map(|c| Piece::new(c, false)))
            .filter(|c| self.by_card.contains_key(&c.key))
            .collect();
        let mut best = 0;
        for i in self.candidates(&own) {
            let e = &self.entries[i];
            let used = e.fillers(&own, None);
            // Board cards come before the hand in Forge's search for a slot's filler.
            let count = used.iter().filter(|&&i| own[i].board).count() as i32;
            let permanents = used.iter().all(|&i| own[i].permanent);
            let score = if permanents && used.len() == e.slots.len() {
                (if e.kind == Kind::Win { 160 } else { 100 }) + 10 * count
            } else if permanents && used.len() + 1 == e.slots.len() {
                30 + 5 * count
            } else {
                5 * count
            };
            best = best.max(score);
        }
        best
    }
    fn visible<'g, 'a>(g: &'g Game<'a>, seat: Seat) -> impl Iterator<Item = (&'g Card<'a>, bool)> {
        let opp = seat.opponent();
        let p = g.player(opp);
        p.battlefield
            .iter()
            .filter(move |b| !b.card.gifted_to(seat, opp))
            .map(|b| (&b.card, false))
            .chain(p.graveyard.iter().map(|c| (c, true)))
            .chain(g.stack_cards_of(opp).map(|c| (c, false)))
    }
    fn visible_pieces(&self, g: &Game, seat: Seat) -> Vec<Piece> {
        Self::visible(g, seat)
            .map(|(c, _)| Piece::new(c, false))
            .filter(|p| self.by_card.contains_key(&p.key))
            .collect()
    }
    pub fn visible_combos(&self, g: &Game, seat: Seat) -> Vec<&Entry> {
        let seen = self.visible_pieces(g, seat);
        self.candidates(&seen)
            .into_iter()
            .map(|i| &self.entries[i])
            .filter(|e| e.fillers(&seen, None).len() == e.slots.len())
            .collect()
    }
    pub fn visible_threat(&self, g: &Game, seat: Seat) -> i32 {
        let (mut best, mut rest) = (0, 0);
        for entry in self.visible_combos(g, seat) {
            let mut points = if entry.kind == Kind::Win { 140 } else { 90 };
            if points > best {
                std::mem::swap(&mut points, &mut best);
            }
            rest += points / 4;
        }
        best + rest
    }
    pub fn weight(&self, c: &Card) -> i32 {
        let lists = AiLists::bundled();
        if lists.has("ANTI_COMBO_KEY", Some(c.name)) || lists.has("ANTI_COMBO_SEEN", Some(c.name)) {
            60
        } else if lists.has("ANTI_COMBO_PIECE", Some(c.name))
            || self.by_card.contains_key(&normalize(c.name))
        {
            20
        } else {
            0
        }
    }
    pub fn anti_combo_term(&self, g: &Game, seat: Seat) -> i32 {
        -self.threat(g, seat)
    }
    pub fn threat(&self, g: &Game, seat: Seat) -> i32 {
        let (mut total, mut keys) = (0, 0);
        for (c, graveyard) in Self::visible(g, seat) {
            let w = self.weight(c);
            total += if graveyard { w * 40 / 100 } else { w };
            if !graveyard && w == 60 {
                keys += 1;
            }
        }
        if keys >= 2 {
            total = total * 150 / 100;
        }
        (total + self.visible_threat(g, seat)).min(300)
    }
    pub fn threats<'g, 'a>(&self, g: &'g Game<'a>, seat: Seat) -> Vec<&'g Card<'a>> {
        let opp = seat.opponent();
        let p = g.player(opp);
        let mut cards: Vec<_> = p
            .battlefield
            .iter()
            .map(|b| &b.card)
            .chain(&p.graveyard)
            .filter(|c| !c.gifted_to(seat, opp) && self.weight(c) > 0)
            .collect();
        cards.sort_by_cached_key(|c| std::cmp::Reverse(self.weight(c)));
        cards
    }
    pub fn target_rank(&self, g: &Game, ai: Seat, controller: Seat, c: &Card) -> i32 {
        if controller == ai {
            return 0;
        }
        if c.gifted_to(ai, controller) {
            return g.gifted_removal_rank(ai, controller, c);
        }
        let base = self.weight(c) * 10000 / 60;
        let Some(entries) = self.by_card.get(&normalize(c.name)) else {
            return base;
        };
        let mut skip = None;
        let seen: Vec<_> = Self::visible(g, ai)
            .enumerate()
            .map(|(i, (other, _))| {
                if std::ptr::eq(c, other) {
                    skip = Some(i);
                }
                Piece::new(other, false)
            })
            .collect();
        let completes = entries.iter().any(|&i| {
            let e = &self.entries[i];
            e.fillers(&seen, skip).len() + 1 == e.slots.len()
                && e.fillers(&seen, None).len() + 1 >= e.slots.len()
        });
        base.max(if completes { 8500 } else { 4000 })
    }
}
