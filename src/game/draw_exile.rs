//! Library exile replacements and play permissions tied to the source's battlefield visit.
use super::{
    Card, Destination, Game, InPlay, PlayerChoice, Seat, card_identity::CardId, control::Visit,
    depths::PermanentRef, player_effect::PlayerEffect,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode {
    PlayUntilCleanup(u16),
    Mask,
    Contract,
    OpponentsLibrary,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Permission {
    OwnerThisTurn,
    Exiler,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Link {
    source: Visit,
    exiler: Seat,
    turn: u32,
    may_look: bool,
}

impl Link {
    pub(crate) fn visible_to(self, viewer: Seat) -> bool {
        self.may_look && self.exiler == viewer
    }
}

impl<'a> Game<'a> {
    pub(super) fn replace_draw_with_exile(
        &mut self,
        affected: Seat,
        source: PermanentRef,
        mode: Mode,
        opponent: Option<Seat>,
    ) {
        let host = self
            .permanent_by_ref(source)
            .expect("active replacement source");
        let visit = Visit::of(host).expect("battlefield card identity");
        let edition = host.card.edition;
        let source_card = Some((host.card.name, visit.card_id()));
        let may_look = mode == Mode::OpponentsLibrary
            && host.card.draw_exile_permission == Some(Permission::Exiler);
        if let Mode::PlayUntilCleanup(count) = mode {
            let exiled = self.exile_top_cards(affected, count);
            if !exiled.is_empty() {
                for exile_id in exiled {
                    self.add_source_effect(
                        affected,
                        PlayerEffect::PlayExiledThisTurn {
                            owner: affected,
                            exile_id,
                        },
                        source_card,
                        edition,
                    );
                }
                self.player_mut(affected).has_granted_exile = true;
            }
            return;
        }
        let owner = if mode == Mode::OpponentsLibrary {
            let choices: Vec<_> = self.opponents(affected).collect();
            let Some(chosen) = opponent
                .filter(|player| choices.contains(player))
                .or_else(|| self.choose_player(affected, &choices, PlayerChoice::Curse))
            else {
                return;
            };
            chosen
        } else {
            affected
        };
        let exiled = self.exile_top_cards(owner, 1);
        if exiled.is_empty() {
            return;
        }
        let link = Link {
            source: visit,
            exiler: affected,
            turn: self.turn,
            may_look,
        };
        let card = self
            .player_mut(owner)
            .exile
            .last_mut()
            .expect("exiled library card");
        card.draw_exile_link = Some(link);
        card.face_down = mode != Mode::Mask;
        if mode != Mode::Contract {
            self.player_mut(affected).has_granted_exile = true;
        }
    }

    pub(super) fn draw_exile_permission(
        &self,
        caster: Seat,
        owner: Seat,
        card: &Card,
    ) -> Option<CardId> {
        let link = card.draw_exile_link?;
        let source = self.permanent_by_ref(link.source.find(self)?)?;
        let allowed = match source.card.draw_exile_permission? {
            Permission::OwnerThisTurn => {
                self.turn == link.turn && card.owner.unwrap_or(owner) == caster
            }
            Permission::Exiler => link.exiler == caster,
        };
        allowed.then_some(link.source.card_id())
    }

    pub(super) fn linked_draw_exile_count(&self, source: Visit) -> usize {
        self.players
            .iter()
            .flat_map(|player| &player.exile)
            .filter(|card| {
                card.draw_exile_link
                    .is_some_and(|link| link.source == source)
            })
            .count()
    }

    pub(super) fn wants_linked_draw_exile(&self, seat: Seat, host: &InPlay) -> bool {
        let count = Visit::of(host).map_or(0, |source| self.linked_draw_exile_count(source));
        let player = self.player(seat);
        count > 0
            && (count < player.life.max(0) as usize
                || player.life_total_frozen()
                || self.loss_prevented(seat))
    }

    pub(super) fn return_linked_draw_exile(&mut self, activator: Seat, source: Visit) {
        let mut returned = 0i32;
        for &owner in self.seats() {
            let cards: Vec<_> = self
                .player_mut(owner)
                .exile
                .extract_if(.., |card| {
                    card.draw_exile_link
                        .is_some_and(|link| link.source == source)
                })
                .collect();
            for card in cards {
                self.move_card(owner, card, Destination::Hand);
                returned = returned.saturating_add(1);
            }
        }
        self.change_life(activator, -returned);
    }
}
