//! Forge's AI remembers the identities of mana producers assigned to a later spell.
//! A floated unit has no permanent left to reserve.
use super::{CastFrom, Controller, Game, PaymentPolicy, Phase, Player, Seat, Target};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ReserveUntil {
    Main2,
    OurDeclareBlockers,
    OpponentsDeclareBlockers,
    NextSpellChoice,
}
impl Player<'_> {
    pub fn reserved_mana_sources(&self, until: ReserveUntil) -> impl Iterator<Item = u64> + '_ {
        self.mana_reservations
            .iter()
            .filter_map(move |&(id, window)| (window == until).then_some(id))
    }
    pub(super) fn holds_mana_source(&self, id: u64) -> bool {
        self.mana_reservations.iter().any(|&(held, _)| held == id)
    }
    pub(super) fn release_mana(&mut self, until: ReserveUntil) {
        self.mana_reservations
            .retain(|&(_, window)| window != until);
    }
}
impl Game<'_> {
    pub(crate) fn begin_spell_choice(&mut self, seat: Seat) {
        self.player_mut(seat)
            .release_mana(ReserveUntil::NextSpellChoice);
    }
    pub(super) fn release_blocker_mana(&mut self) {
        self.player_mut(self.active)
            .release_mana(ReserveUntil::OurDeclareBlockers);
        for seat in self.turn_order().skip(1) {
            self.player_mut(seat)
                .release_mana(ReserveUntil::OpponentsDeclareBlockers);
        }
    }
    fn sources_for_reservation(
        &self,
        seat: Seat,
        source: CastFrom,
        specific_mana_only: bool,
    ) -> Option<Vec<u64>> {
        let p = self.player(seat);
        let card = source.card_in(self, seat)?;
        let mut cost = if self
            .alternate_mana_for(seat, source, card, super::SpellMana::Auto)
            .is_some()
        {
            super::ManaCost::ZERO
        } else {
            source.mana_cost(card)?
        };
        if specific_mana_only {
            cost.reduce_generic(u16::MAX);
            if cost.remaining() == 0 {
                return Some(Vec::new());
            }
        }
        if !self.permits_spell(seat, card, source) {
            return None;
        }
        let tax = if matches!(source, CastFrom::Command(_)) {
            self.commander_tax(card).ok()?
        } else {
            0
        };
        let policy = if self.phase == Phase::Main1 && seat == self.active {
            PaymentPolicy::AiBeforeCombat
        } else {
            PaymentPolicy::AiOther
        };
        let plan = p.spell_payment(
            card,
            cost,
            tax,
            policy,
            &[],
            super::Restrictions {
                spend_as_any_type: source.grants_any_mana(self, card, seat),
                ..Default::default()
            },
        )?;
        let mut sources = Vec::new();
        for part in &plan.actions {
            if part.convoked || part.improvised {
                continue;
            }
            if let Some(outlet) = part.sacrifice_outlet {
                sources.push(p.battlefield[outlet].id);
                // A mana creature may tap before paying the sacrifice cost.
                if part.taps {
                    sources.push(p.battlefield[part.index].id);
                }
            } else {
                sources.push(p.battlefield[part.index].id);
            }
        }
        sources.sort_unstable();
        sources.dedup();
        Some(sources)
    }
    /// Leave mana of the required types for the other spells in the assembled combo.
    pub(crate) fn reserve_combo_mana(
        &mut self,
        seat: Seat,
        first: (CastFrom, Target),
        remaining: &[usize],
    ) {
        if remaining.is_empty() {
            return;
        }
        let (source, target) = first;
        let x = self.ai_x(source, target);
        for &i in remaining {
            let Some(ids) = self.sources_for_reservation(seat, CastFrom::Hand(i), true) else {
                continue;
            };
            let p = self.player_mut(seat);
            let before = p.mana_reservations.len();
            p.mana_reservations.extend(
                ids.into_iter()
                    .map(|id| (id, ReserveUntil::NextSpellChoice)),
            );
            if before < p.mana_reservations.len()
                && self.payment_from_x(seat, source, target, x, true).is_err()
            {
                self.player_mut(seat).mana_reservations.truncate(before);
            }
        }
    }
    /// Reserve producers in the prospective payment. The earlier spell in a chain keeps any
    /// shared sources. Forge remembers remaining sources even if the overlap is partial.
    pub fn reserve_spell_mana(
        &mut self,
        seat: Seat,
        source: CastFrom,
        until: ReserveUntil,
        earlier: Option<CastFrom>,
    ) -> bool {
        if self.player(seat).controller != Controller::Ai {
            return false;
        }
        let Some(mut sources) = self.sources_for_reservation(seat, source, false) else {
            return false;
        };
        if let Some(first) = earlier.and_then(|s| self.sources_for_reservation(seat, s, false)) {
            sources.retain(|s| !first.contains(s));
        }
        if sources.is_empty() {
            return false;
        }
        let p = self.player_mut(seat);
        for id in sources {
            if !p.mana_reservations.contains(&(id, until)) {
                p.mana_reservations.push((id, until));
            }
        }
        true
    }
}
