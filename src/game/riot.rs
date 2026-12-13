//! Each instance of riot modifies the entry before any enters-the-battlefield trigger sees it.
use super::{
    Card, CombatStep, Game, Phase, Player, Seat, counters::EntryOrigin, entry_copy::Entry,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Grant {
    NontokenCreatures,
    OtherSpiders,
}

impl Player<'_> {
    /// Count riot on a battlefield card or the characteristics it would have upon entering.
    pub fn riot_instances(&self, card: &Card) -> u16 {
        let grants = if self.seen_riot_grant {
            self.battlefield
                .iter()
                .filter(|b| match b.card.riot_grant {
                    Some(Grant::NontokenCreatures) => !card.is_token && card.has_type("Creature"),
                    Some(Grant::OtherSpiders) => {
                        card.has_type("Spider")
                            && !std::ptr::eq(&b.card, card)
                            && (card.game_id.is_none() || b.card.game_id != card.game_id)
                    }
                    None => false,
                })
                .count()
        } else {
            0
        };
        card.keywords
            .riot
            .saturating_add(u16::try_from(grants).unwrap_or(u16::MAX))
    }
}

impl<'a> Game<'a> {
    pub(super) fn apply_riot(&mut self, seat: Seat, entry: &mut Entry<'a>, origin: EntryOrigin) {
        if !self.player(seat).seen_riot_grant && entry.card.keywords.riot == 0 {
            return;
        }
        let entering =
            entry
                .card
                .as_entering(self.player(seat), &self.land_effects, self.active == seat);
        let count = self.player(seat).riot_instances(&entering);
        if count == 0 {
            return;
        }
        let recipient = super::counters::Recipient::Card(&entering, None);
        let forbidden = self.players.iter().any(|p| {
            p.battlefield
                .iter()
                .any(|b| recipient.prohibited_by(&b.card))
        });
        let before_attacks = self.active == seat
            && (matches!(self.phase, Phase::Upkeep | Phase::Draw | Phase::Main1)
                || self.phase == Phase::Combat && self.combat_step == CombatStep::Begin);
        let mut counters = 0;
        for _ in 0..count {
            let choice = self
                .player_mut(seat)
                .riot_choices
                .pop_front_if(|&mut haste| haste || !forbidden);
            let haste = choice.unwrap_or_else(|| {
                forbidden
                    || before_attacks && !entry.riot_haste && self.prefers_riot_haste(seat, entry)
            });
            if haste {
                entry.riot_haste = true;
            } else {
                counters += 1;
                entry.counters =
                    self.entry_counters(seat, &entering, origin, counters, entry.copy_counters);
            }
        }
    }
    fn prefers_riot_haste(&self, seat: Seat, entry: &Entry<'a>) -> bool {
        // Forge evaluates this permanent with its prospective battlefield characteristics.
        let mut preview = self.clone();
        preview.player_mut(seat).enter_prepared(entry.clone());
        preview.refresh_anthems();
        let body = preview.player(seat).battlefield.last().unwrap();
        !body.has_haste()
            && body
                .power_toughness()
                .is_some_and(|(power, _)| i32::from(power) > self.player(seat.opponent()).life)
    }
}
