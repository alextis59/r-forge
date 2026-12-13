//! Prepared spells are castable copies in exile, linked to one battlefield visit.
use super::{
    Destination, Game, Player, ResolutionChoice, Seat, StackItem, control::Visit,
    depths::PermanentRef, player_effect::PlayerEffect,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Link {
    pub owner: Seat,
    pub exile_id: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Attack {
    Always,
    Lands(u16),
    ExileGraveyard(u16),
}

impl Attack {
    pub(super) fn condition(self, p: &Player) -> bool {
        match self {
            Self::Lands(count) => {
                p.battlefield.iter().filter(|b| b.card.is_land()).count() >= usize::from(count)
            }
            _ => true,
        }
    }
}

impl Game<'_> {
    pub(super) fn prepare_entrants(&mut self, seat: Seat, count: usize) {
        let first = self.player(seat).battlefield.len() - count;
        for i in first..first + count {
            let b = &self.player(seat).battlefield[i];
            if b.card.enters_prepared {
                self.prepare_creature(
                    seat,
                    PermanentRef {
                        controller: seat,
                        id: b.id,
                    },
                );
            }
        }
    }

    fn prepare_creature(&mut self, activator: Seat, source: PermanentRef) {
        let Some(body) = self.permanent_by_ref(source) else {
            return;
        };
        if body.prepared.is_some() {
            return;
        }
        let (Some(face), Some(id)) = (&body.card.prepared_face, body.card.game_id) else {
            return;
        };
        let name = body.card.name;
        let edition = body.card.edition;
        let mut spell = face.as_ref().clone();
        spell.edition = edition;
        let exile_id = self.add_castable_copy_to_exile(activator, spell);
        let p = self.player_mut(source.controller);
        p.has_granted_exile = true;
        p.battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .unwrap()
            .prepared = Some(Link {
            owner: activator,
            exile_id,
        });
        self.add_source_effect(
            activator,
            PlayerEffect::PreparedSpell { exile_id },
            Some((name, id)),
            edition,
        );
    }

    pub(super) fn remove_prepared_spell(&mut self, link: Link) {
        let p = self.player_mut(link.owner);
        p.exile.retain(|c| c.exile_id != Some(link.exile_id));
        p.command_zone.retain(|c| {
            c.player_effect
                != Some(PlayerEffect::PreparedSpell {
                    exile_id: link.exile_id,
                })
        });
    }

    pub(super) fn unprepare_after_cast(&mut self, link: Link) {
        for p in &mut self.players {
            for b in p
                .battlefield
                .iter_mut()
                .chain(p.phased.iter_mut().map(|p| &mut p.body))
            {
                if b.prepared == Some(link) {
                    b.prepared = None;
                }
            }
        }
        self.remove_prepared_spell(link);
    }

    /// Choose the graveyard visits to exile or decline the optional payment.
    pub fn resolve_preparation(&mut self, cards: Option<&[u64]>) -> Result<(), &'static str> {
        let Some(&StackItem::Prepare(seat, _, Attack::ExileGraveyard(count))) = self.stack.last()
        else {
            return Err("expected a prepare trigger with an exile cost");
        };
        if let Some(cards) = cards
            && (cards.len() != usize::from(count)
                || cards.iter().enumerate().any(|(i, id)| {
                    cards[..i].contains(id)
                        || !self
                            .player(seat)
                            .graveyard
                            .iter()
                            .any(|c| c.graveyard_id == Some(*id))
                }))
        {
            return Err("invalid graveyard payment for preparation");
        }
        self.resolve_top_choices(ResolutionChoice::Prepare(cards), None)
    }

    pub(super) fn finish_preparation(
        &mut self,
        seat: Seat,
        source: Visit,
        rule: Attack,
        choice: ResolutionChoice,
    ) {
        if !rule.condition(self.player(seat)) {
            return;
        }
        if let Attack::ExileGraveyard(count) = rule {
            let default;
            let ids = match choice {
                ResolutionChoice::Prepare(None) => return,
                ResolutionChoice::Prepare(Some(ids)) => ids,
                _ => {
                    if source
                        .find(self)
                        .and_then(|r| self.permanent_by_ref(r))
                        .is_none_or(|b| b.prepared.is_some())
                    {
                        return;
                    }
                    default = self.choose_escape_payment(seat, seat.opponent(), 0, count, &[]);
                    if default.len() != usize::from(count) {
                        return;
                    }
                    &default
                }
            };
            for &id in ids {
                let yard = &mut self.player_mut(seat).graveyard;
                let index = yard
                    .iter()
                    .position(|c| c.graveyard_id == Some(id))
                    .expect("validated cost");
                let card = yard.remove(index);
                self.move_card(seat, card, Destination::Exile);
            }
        }
        if let Some(target) = source.find(self) {
            self.prepare_creature(seat, target);
        }
    }
}
