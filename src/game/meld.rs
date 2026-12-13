//! CR 713. The two physical cards leave play together, then enter as one new permanent.
use super::{
    Card, Destination, Game, InPlay, ResolutionChoice, Seat, StackItem, card_identity::CardId,
    control::Visit, counters::EntryOrigin, mutate::Components,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pair<'a> {
    pub(crate) primary: &'a str,
    pub(crate) partner: &'a str,
    pub(crate) partner_type: &'a str,
    pub(crate) minimum_graveyard_lands: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Face<'a> {
    Partner(&'a str),
    Primary {
        phase: Option<super::Phase>,
        pair: Pair<'a>,
        back: Box<Card<'a>>,
    },
    Combined(u32),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Trigger<'a> {
    controller: Seat,
    source: Visit,
    pair: Pair<'a>,
}

impl InPlay<'_> {
    /// Physical identity of the other half of a melded permanent.
    pub fn meld_partner(&self) -> Option<CardId> {
        self.components.as_deref()?.meld_partner
    }
}

impl<'a> Trigger<'a> {
    pub(super) fn on(controller: Seat, body: &InPlay, pair: Pair<'a>) -> Option<Self> {
        Some(Self {
            controller,
            source: Visit::of(body)?,
            pair,
        })
    }

    pub(super) fn can_meld(self, board: &[InPlay]) -> bool {
        board.iter().any(|b| self.accepts_partner(b))
    }

    fn graveyard_ready(&self, p: &super::Player) -> bool {
        self.pair.minimum_graveyard_lands == 0
            || p.graveyard
                .iter()
                .filter(|c| c.is_land())
                .take(usize::from(self.pair.minimum_graveyard_lands))
                .count()
                == usize::from(self.pair.minimum_graveyard_lands)
    }
    fn accepts_partner(&self, b: &InPlay) -> bool {
        b.card.owner.is_none_or(|owner| owner == self.controller)
            && b.card.game_id != Some(self.source.card_id())
            && b.card.has_type(self.pair.partner_type)
            && b.card.is_named(self.pair.partner)
    }
}

impl<'a> Game<'a> {
    pub(super) fn queue_phase_melds(&mut self) {
        for seat in self.turn_players() {
            let board = &self.players[seat as usize].battlefield;
            let triggers = board.iter().filter_map(|b| {
                let Face::Primary {
                    phase: Some(phase),
                    pair,
                    ..
                } = b.card.meld.as_deref()?
                else {
                    return None;
                };
                if *phase != self.phase
                    || b.card.intrinsic_abilities_removed
                    || b.card.owner.is_some_and(|owner| owner != seat)
                {
                    return None;
                }
                let trigger = Trigger::on(seat, b, *pair)?;
                (trigger.graveyard_ready(&self.players[seat as usize]) && trigger.can_meld(board))
                    .then_some(StackItem::Meld(trigger))
            });
            self.stack.triggers(seat, triggers);
        }
    }

    /// Choose a partner while the ability resolves. Meld does not target either permanent.
    pub fn resolve_meld_with(&mut self, partner: u64) -> Result<(), &'static str> {
        let Some(StackItem::Meld(t)) = self.stack.last() else {
            return Err("expected a meld ability");
        };
        if !self
            .player(t.controller)
            .battlefield
            .iter()
            .any(|b| b.id == partner && t.accepts_partner(b))
        {
            return Err("choose an eligible meld partner");
        }
        self.resolve_top_choices(ResolutionChoice::MeldPartner(partner), None)
    }

    pub(super) fn apply_meld(&mut self, t: Trigger<'a>, choice: ResolutionChoice) {
        let seat = t.controller;
        if !t.graveyard_ready(self.player(seat)) {
            return;
        }
        let Some(source) = t.source.find(self).filter(|r| r.controller == seat) else {
            return;
        };
        if self
            .permanent_by_ref(source)
            .is_none_or(|b| b.card.owner.is_some_and(|owner| owner != seat))
        {
            return;
        }
        let board = &self.player(seat).battlefield;
        let Some(partner) = board
            .iter()
            .filter(|b| t.accepts_partner(b))
            .filter(|b| !matches!(choice, ResolutionChoice::MeldPartner(id) if b.id != id))
            .min_by_key(|b| crate::state_evaluator::sacrifice_value(b))
            .and_then(|b| Some((b.id, b.card.game_id?)))
        else {
            return;
        };
        let parts: Vec<_> = self
            .player_mut(seat)
            .battlefield
            .extract_if(.., |b| b.id == source.id || b.id == partner.0)
            .map(|b| (seat, b))
            .collect();
        self.leave_together(parts, Destination::Exile);

        // A token ceases to exist. An impostor returns to its own printed characteristics in exile.
        let exile = &self.player(seat).exile;
        let Some(a) = exile
            .iter()
            .position(|c| c.game_id == Some(t.source.card_id()) && c.is_named(t.pair.primary))
        else {
            return;
        };
        let Some(b) = exile
            .iter()
            .position(|c| c.game_id == Some(partner.1) && c.is_named(t.pair.partner))
        else {
            return;
        };
        let Some(Face::Primary { pair, back, .. }) = exile[a].meld.as_deref() else {
            return;
        };
        if *pair != t.pair
            || !matches!(exile[b].meld.as_deref(), Some(Face::Partner(name)) if *name == t.pair.primary)
        {
            return;
        }
        let mut combined = (**back).clone();
        let exile = &mut self.player_mut(seat).exile;
        let mut primary = exile.remove(a);
        let mut secondary = exile.remove(if a < b { b - 1 } else { b });
        combined.meld = Some(Arc::new(Face::Combined(
            primary.printed_mana_value() + secondary.printed_mana_value(),
        )));
        combined.game_id = primary.game_id;
        combined.owner = Some(seat);
        combined.commander = primary.commander.or(secondary.commander);
        combined.zone_changes = primary.zone_changes;
        combined.edition = primary.edition;
        combined.collector = primary.collector;
        primary.transfer_physical_modifications(&mut combined);
        let mut stickers = combined.stickers().to_vec();
        stickers.extend_from_slice(secondary.stickers());
        stickers.sort_by_key(|s| s.time());
        combined.clear_stickers();
        for sticker in &stickers {
            combined.attach_sticker(sticker);
        }

        let entry = self.prepare_entry(seat, combined, EntryOrigin::Exile, false, None);
        if self.admit_permanent(seat, entry, EntryOrigin::Exile) {
            for c in [&mut primary, &mut secondary] {
                c.zone_changes += 1;
                c.exile_id = None;
                c.exiled_by = None;
                c.clear_stickers();
            }
            self.player_mut(seat)
                .battlefield
                .last_mut()
                .unwrap()
                .components = Some(Box::new(Components::melded(primary, secondary, partner.1)));
            self.finish_entries(seat, 1, false, 0);
        }
    }
}
