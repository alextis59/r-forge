//! Battlefield abilities triggered by individual cards leaving a graveyard.
use super::{Card, Game, Seat, StackItem, StatCounter, control::Visit};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Counters<'a> {
    pub(crate) types: &'a str,
    pub(crate) counter: StatCounter,
    pub(crate) amount: u16,
}

impl Counters<'_> {
    fn matches(self, card: &Card) -> bool {
        self.types.split(',').any(|clause| {
            let ty = clause
                .strip_suffix(".YouOwn")
                .expect("validated graveyard filter");
            ty == "Card" || card.has_type(ty)
        })
    }
}

impl Game<'_> {
    pub(super) fn graveyard_departure(&mut self, owner: Seat, departing: &Card) {
        let player = &self.players[owner as usize];
        if !player.seen_graveyard_departure || departing.graveyard_id.is_none() {
            return;
        }
        self.pending_triggers[owner as usize].extend(player.battlefield.iter().filter_map(
            |body| {
                let rule = body.card.graveyard_departure_counters?;
                if body.card.face_down
                    || body.card.intrinsic_abilities_removed
                    || !rule.matches(departing)
                {
                    return None;
                }
                Some(StackItem::PutStatCounters {
                    controller: owner,
                    source: Visit::of(body)?,
                    counter: rule.counter,
                    count: rule.amount,
                    optional: false,
                })
            },
        ));
    }
}
