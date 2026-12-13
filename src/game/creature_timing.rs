//! Main-phase timing for the heuristic creature picker.
use super::{Card, Game, Phase, Seat};
use crate::ability::{field, front, svar};

impl<'a> Game<'a> {
    pub(crate) fn heuristic_creature_in_main(&self, seat: Seat, card: &Card<'a>) -> bool {
        if !card.has_type("Creature") {
            return true;
        }
        let p = self.player(seat);
        if card.entry_triggers().any(
            |t| matches!(t.action, super::EntryAction::RevealDiscard(rule) if rule.opponents_only),
        ) && self.player(seat.opponent()).hand.is_empty()
        {
            return false;
        }
        let flash = self.card_has_flash(card.owner.unwrap_or(seat), card);
        let has_entry = flash
            && front(card.script)
                .filter_map(|s| s.strip_prefix("T:"))
                .any(|t| {
                    field(t, "Mode") == Some("ChangesZone")
                        && field(t, "Destination") == Some("Battlefield")
                        && field(t, "ValidCard").is_none_or(|v| v.contains("Self"))
                });
        let leaves_mana = (!p.mana_pool.is_empty() || !p.restricted_mana_pool.is_empty()) && {
            let (generic, pips) = card.cost.planned_pips();
            p.mana_pool
                .iter()
                .copied()
                .chain(
                    p.restricted_mana_pool
                        .iter()
                        .filter(|m| m.pays_for(Some(card), None))
                        .map(|m| m.mana),
                )
                .any(|mana| generic > 0 || pips.iter().any(|&mask| mana & u16::from(mask) != 0))
        };
        let haste = !card.keywords.defender
            && (card.keywords.haste || p.battlefield.iter().any(|b| b.card.grants_haste));
        if flash
            && card.entry_triggers().any(|trigger| {
                if let super::EntryAction::Airbend(rule) = trigger.action {
                    !self.would_airbend_on_entry(seat, card, rule)
                } else {
                    false
                }
            })
        {
            return false;
        }
        if flash
            && (card.commander.is_some()
                || leaves_mana
                || has_entry && svar(card.script, "AmbushAI").is_none())
        {
            return true;
        }
        if self.phase != Phase::Main1 {
            return !flash;
        }
        let has_creature = |side| {
            self.player(side)
                .battlefield
                .iter()
                .any(|b| b.power_toughness().is_some())
        };
        leaves_mana
            || haste
            || card.cost == super::ManaCost::ZERO
            || card.keywords.exalted > 0
            || self.source_wanted_before_combat(seat, card)
            || match svar(card.script, "PlayMain1") {
                Some("OPPONENTCREATURES") => has_creature(seat.opponent()),
                Some(_) => has_creature(seat),
                None => false,
            }
    }
}
