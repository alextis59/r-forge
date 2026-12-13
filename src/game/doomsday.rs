//! Select from the caster's library and graveyard, exile the other cards and order the resulting library.
use super::{Card, Destination, Effect, Game, Player, Seat, StackItem};
use crate::ai_lists::AiLists;
mod planner;

pub const PILE_SIZE: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PileCard {
    /// Zero is the top card of the current library.
    Library(usize),
    /// The physical card's current graveyard ID.
    Graveyard(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PilePlay {
    Cast(usize, super::Target),
    Cycle(usize),
}
pub fn draws_through_pile(p: &Player, count: usize) -> bool {
    let n = p.library.len();
    count > 0
        && n <= PILE_SIZE
        && count <= n
        && (winner_available(p) || count < n && p.library.iter().any(winner))
}

fn role(c: &Card, key: &str) -> bool {
    AiLists::bundled().has(key, Some(c.name))
}
pub(crate) fn key(c: &Card) -> bool {
    role(c, "DOOMSDAY") || winner(c)
}
fn winner(c: &Card) -> bool {
    role(c, "LIBRARY_OUT_PAYOFF")
}
pub fn winner_available(p: &Player) -> bool {
    p.hand
        .iter()
        .chain(p.battlefield.iter().map(|b| &b.card))
        .any(winner)
}

pub fn is_doomsday_deck(p: &Player) -> bool {
    detect_cards(p.deck_cards())
}
pub(crate) fn detect_cards<'a, 'c>(cards: impl Iterator<Item = &'c Card<'a>>) -> bool
where
    'a: 'c,
{
    strength(cards) > 0
}
pub(crate) fn strength<'a, 'c>(cards: impl Iterator<Item = &'c Card<'a>>) -> usize
where
    'a: 'c,
{
    let (mut spells, mut copies, mut winners, mut support) = (0, 0, 0, 0);
    for c in cards.filter(|c| !c.is_land() && !c.is_token) {
        spells += 1;
        if role(c, "DOOMSDAY") {
            copies += 1;
        } else if winner(c) {
            winners += 1;
        } else if role(c, "DOOMSDAY_DRAW") || role(c, "DOOMSDAY_MANA") {
            support += 1;
        }
    }
    if spells >= 12 && copies >= 2 && winners >= 1 && support >= 8 {
        30 + 4 * copies.min(4) + 8 * winners.min(3) + support.min(16)
    } else {
        0
    }
}

fn draw_amount(c: &Card) -> u16 {
    if let Some(n) = c.spell.iter().find_map(|e| {
        if let Effect::Draw(n) | Effect::DrawPlayer(n) = e {
            Some(*n)
        } else {
            None
        }
    }) {
        return n;
    }
    // Evaluation-only cards can expose their printed draw clauses before their full rules compile.
    let face = c.script.split("ALTERNATE").next().unwrap_or_default();
    let val = super::dredge::field;
    for start in face.lines().filter_map(|s| s.strip_prefix("A:")) {
        let mut part = start;
        for _ in 0..=face.lines().count() {
            if ["AB", "SP", "DB"]
                .iter()
                .any(|api| val(part, api) == Some("Draw"))
            {
                return val(part, "NumCards")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1);
            }
            let Some(next) = val(part, "SubAbility").and_then(|id| {
                face.lines()
                    .filter_map(|s| s.strip_prefix("SVar:")?.split_once(':'))
                    .find_map(|(key, v)| (key == id).then_some(v))
            }) else {
                break;
            };
            part = next;
        }
    }
    1
}
fn score(c: &Card) -> i32 {
    let cost = 3 * c.printed_mana_value() as i32;
    if role(c, "DOOMSDAY_DRAW") {
        100 + 20 * i32::from(draw_amount(c)) - cost
    } else if role(c, "DOOMSDAY_MANA") {
        50 - cost
    } else {
        0
    }
}

/// Forge's fallback pick when a winning sequence has not been selected.
pub fn fallback_pick<'c, 'a: 'c>(
    p: &Player,
    options: impl IntoIterator<Item = &'c Card<'a>>,
) -> Option<usize> {
    let needs_winner = !winner_available(p);
    let mut best: Option<(usize, i32, &str)> = None;
    for (i, c) in options.into_iter().enumerate() {
        if needs_winner && winner(c) {
            return Some(i);
        }
        let value = score(c);
        if value > 0
            && best.is_none_or(|(_, prior, name)| value > prior || value == prior && c.name < name)
        {
            best = Some((i, value, c.name));
        }
    }
    best.map(|(i, _, _)| i)
}
impl<'a> Game<'a> {
    pub fn doomsday_winning_pile(&self, seat: Seat) -> Option<Vec<PileCard>> {
        self.planned_doomsday(seat, false, false)
    }
    pub fn doomsday_ready(&self, seat: Seat) -> bool {
        let p = self.player(seat);
        p.life >= 4
            && p.library.len() > 2 * PILE_SIZE
            && (winner_available(p) || self.planned_doomsday(seat, false, true).is_some())
    }
    pub fn has_doomsday_plan(&self, seat: Seat) -> bool {
        self.doomsday_decks[seat as usize]
    }
    pub fn doomsday_cast_problem(
        &self,
        seat: Seat,
        card: &Card,
        cycling: bool,
    ) -> Option<&'static str> {
        let p = self.player(seat);
        if card.spell.contains(&Effect::Doomsday) {
            return (!self.doomsday_ready(seat)).then_some("doomsday-not-ready");
        }
        let uses_mana_or_draw = if cycling {
            role(card, "DOOMSDAY_DRAW")
        } else {
            !card.has_type("Sorcery") && !card.has_type("Instant") && !card.is_land()
        };
        if !uses_mana_or_draw
            || !p.hand.iter().any(|c| c.spell.contains(&Effect::Doomsday))
            || p.life < 4
            || p.library.len() <= 2 * PILE_SIZE
            || role(card, "DOOMSDAY_MANA")
        {
            return None;
        }
        self.planned_doomsday(seat, false, true)
            .is_some()
            .then_some("doomsday-first")
    }
    /// Choose up to five physical cards in top-to-bottom order. A search with fewer than five available must keep all of them.
    pub fn resolve_doomsday_choosing(&mut self, picks: &[PileCard]) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected Doomsday");
        };
        if !spell.card.spell.contains(&Effect::Doomsday) {
            return Err("expected Doomsday");
        }
        let p = self.player(spell.caster);
        if picks.len() != PILE_SIZE.min(p.library.len() + p.graveyard.len()) {
            return Err("wrong Doomsday pile size");
        }
        for (i, pick) in picks.iter().enumerate() {
            let available = match pick {
                PileCard::Library(depth) => *depth < p.library.len(),
                PileCard::Graveyard(id) => p.graveyard.iter().any(|c| c.graveyard_id == Some(*id)),
            };
            if !available || picks[..i].contains(pick) {
                return Err("invalid Doomsday pile card");
            }
        }
        self.resolve_top_choices(super::ResolutionChoice::Pile(picks), None)
    }

    pub fn recommended_doomsday_pile(&self, caster: Seat) -> Vec<PileCard> {
        let p = self.player(caster);
        let mut options = p
            .library
            .iter()
            .rev()
            .enumerate()
            .map(|(depth, c)| (PileCard::Library(depth), c))
            .chain(
                p.graveyard
                    .iter()
                    .filter_map(|c| Some((PileCard::Graveyard(c.graveyard_id?), c))),
            )
            .collect::<Vec<_>>();
        let mut keep = Vec::new();
        if let Some(winning) = self.planned_doomsday(caster, true, false) {
            for id in winning {
                let i = options
                    .iter()
                    .position(|&(option, _)| option == id)
                    .expect("planned a card from these zones");
                keep.push(options.remove(i));
            }
        } else {
            for _ in 0..PILE_SIZE.min(options.len()) {
                let index = fallback_pick(p, options.iter().map(|(_, c)| *c)).unwrap_or(0);
                keep.push(options.remove(index));
            }
        }
        // ChangeZone puts each chosen card on top. RearrangeTopOfLibrary then searches
        // the resulting top-first list, whose order breaks ties between equally good piles.
        keep.reverse();
        let cards = keep.iter().map(|(_, c)| *c).collect::<Vec<_>>();
        self.order_doomsday_refs(caster, &cards, true)
            .into_iter()
            .map(|i| keep[i].0)
            .collect()
    }

    pub(super) fn apply_doomsday(&mut self, caster: Seat, chosen: Option<&[PileCard]>) {
        let default;
        let picks = if let Some(chosen) = chosen {
            chosen
        } else {
            default = self.recommended_doomsday_pile(caster);
            &default
        };
        let p = self.player_mut(caster);
        let library = std::mem::take(&mut p.library);
        let graveyard = std::mem::take(&mut p.graveyard);
        let mut keep = vec![None; picks.len()];
        let cards = library
            .into_iter()
            .rev()
            .enumerate()
            .map(|(i, c)| (PileCard::Library(i), c))
            .chain(graveyard.into_iter().map(|c| {
                (
                    PileCard::Graveyard(c.graveyard_id.expect("current graveyard ID")),
                    c,
                )
            }));
        for (from, c) in cards {
            if let Some(index) = picks.iter().position(|&pick| pick == from) {
                keep[index] = Some((from, c));
            } else {
                self.move_card(caster, c, Destination::Exile);
            }
        }
        for (from, c) in keep.into_iter().rev().flatten() {
            match from {
                PileCard::Library(_) => self.player_mut(caster).library.push(c),
                PileCard::Graveyard(_) => self.move_card(caster, c, Destination::Library(0)),
            }
        }
        let positive = self.player(caster).life.max(0);
        self.change_life(caster, -(positive / 2 + positive % 2));
    }
}
