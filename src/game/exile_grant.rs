//! Exile permissions follow a single zone visit and expire according to the effect that created them.
use super::{
    Card, CastFrom, Destination, Game, Seat, StackItem, card_identity::CardId,
    player_effect::PlayerEffect,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExiledLand {
    pub owner: Seat,
    pub exile_id: u64,
    pub source: CardId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExiledCard {
    pub owner: Seat,
    pub exile_id: u64,
}

#[derive(Clone, Copy)]
pub(super) enum PlayMode {
    Cast,
    Play,
    Free,
}

#[derive(PartialEq, Debug, Clone, Copy)]
pub(super) struct ExileGroup {
    owner: Seat,
    first: u64,
    end: u64,
}
impl ExileGroup {
    fn remembers(&self, card: &Card) -> bool {
        card.exile_id
            .is_some_and(|id| (self.first..self.end).contains(&id))
    }
}
impl CastFrom {
    pub(super) fn grants_any_mana(self, game: &Game, card: &Card, caster: Seat) -> bool {
        let Self::GrantedExile { owner, id } = self else {
            return false;
        };
        card.exile_cast_by == Some(caster)
            || game
                .player(caster)
                .has_effect(PlayerEffect::CastExiledThisTurn {
                    owner,
                    exile_id: id,
                    spend_as_any_type: true,
                })
    }
}
impl<'a> Game<'a> {
    pub(super) fn exile_top_cards(&mut self, owner: Seat, count: u16) -> std::ops::Range<u64> {
        self.exile_library_prefix(owner, usize::from(count))
    }

    pub(super) fn exile_library_prefix(
        &mut self,
        owner: Seat,
        count: usize,
    ) -> std::ops::Range<u64> {
        let removed = count.min(self.player(owner).library.len());
        let first = self.player(owner).next_exile;
        if removed == 0 {
            return first..first;
        }
        self.priority_barrier("Cards exiled from library");
        let player = self.player_mut(owner);
        let remaining = player.library.len() - removed;
        if removed >= player.private_top_count() {
            player.peeked_top.clear();
        } else {
            player
                .peeked_top
                .truncate(player.peeked_top.len() - removed);
        }
        player.revealed_bottom.truncate(remaining);
        let cards = player.library.split_off(remaining);
        for card in cards.into_iter().rev() {
            self.move_card(owner, card, Destination::Exile);
        }
        first..self.player(owner).next_exile
    }
    pub(super) fn exile_top_until_end_of_turn(
        &mut self,
        caster: Seat,
        victim: Seat,
        count: u16,
        source: Option<(&'a str, super::card_identity::CardId)>,
        edition: &'a str,
        mode: PlayMode,
    ) {
        for exile_id in self.exile_top_cards(victim, count) {
            self.grant_exile_visit(
                caster,
                ExiledCard {
                    owner: victim,
                    exile_id,
                },
                source,
                edition,
                mode,
            );
        }
    }

    pub(super) fn grant_exile_visit(
        &mut self,
        caster: Seat,
        card: ExiledCard,
        source: Option<(&'a str, CardId)>,
        edition: &'a str,
        mode: PlayMode,
    ) {
        let ExiledCard { owner, exile_id } = card;
        let permission = match mode {
            PlayMode::Play => PlayerEffect::PlayExiledThisTurn { owner, exile_id },
            PlayMode::Free => PlayerEffect::PlayExiledFreeThisTurn { owner, exile_id },
            PlayMode::Cast => PlayerEffect::CastExiledThisTurn {
                owner,
                exile_id,
                spend_as_any_type: false,
            },
        };
        self.add_source_effect(caster, permission, source, edition);
        self.player_mut(caster).has_granted_exile = true;
    }

    pub(super) fn cards_with_void_counters(
        &self,
        caster: Seat,
        minimum: u16,
    ) -> impl Iterator<Item = (ExiledCard, &Card<'a>)> {
        self.opponents(caster).flat_map(move |owner| {
            self.player(owner).exile.iter().filter_map(move |card| {
                let exile_id = card.exile_id.filter(|_| card.void_counters >= minimum)?;
                Some((ExiledCard { owner, exile_id }, card))
            })
        })
    }

    pub(super) fn preferred_void_counter_card(
        &self,
        caster: Seat,
        minimum: u16,
    ) -> Option<(ExiledCard, bool, i64)> {
        let main = self.is_player_turn(caster)
            && matches!(self.phase, super::Phase::Main1 | super::Phase::Main2);
        self.cards_with_void_counters(caster, minimum)
            .map(|(visit, card)| {
                let playable = (main && self.can_play_land() && card.first_land_face().is_some())
                    || (card.has_spell_ability()
                        && (main
                            || card.has_type("Instant")
                            || self.can_cast_as_instant(caster, visit.owner, card)));
                (visit, playable, crate::state_evaluator::deploy_value(card))
            })
            .max_by_key(|&(_, playable, value)| (playable, value))
    }
    pub(super) fn may_cast_from_exile(&self, caster: Seat, owner: Seat, card: &Card) -> bool {
        card.has_spell_ability()
            && (card.exile_cast_by == Some(caster)
                || self.draw_exile_permission(caster, owner, card).is_some()
                || (card.is_castable_copy && card.exile_id.is_some_and(|id| self.player(caster).battlefield_including_phased().any(|b| b.prepared == Some(super::prepared::Link { owner, exile_id: id }))))
                || card.exile_id.is_some_and(|exile_id| {
                    let p = self.player(caster);
                    (card.adventure_spell().is_some() && p.has_effect(PlayerEffect::Adventure { owner, exile_id }))
                        || p.has_effect(PlayerEffect::PlayExiledThisTurn { owner, exile_id })
                        || p.command_zone.iter().any(|effect| matches!(effect.player_effect,
                            Some(PlayerEffect::CastExiledThisTurn { owner: victim, exile_id: id, .. })
                                if victim == owner && id == exile_id))
                        || (owner == caster && !card.is_land() && p.command_zone.iter().any(|effect|
                            matches!(effect.player_effect, Some(PlayerEffect::Warped { exile_id: id, turn }) if id == exile_id && self.turn > turn)))
                }))
    }

    pub(super) fn may_cast_exiled_free(&self, caster: Seat, owner: Seat, card: &Card) -> bool {
        card.has_spell_ability()
            && card.exile_id.is_some_and(|exile_id| {
                self.player(caster)
                    .has_effect(PlayerEffect::PlayExiledFreeThisTurn { owner, exile_id })
            })
    }
    pub fn granted_exile_lands(
        &self,
        caster: Seat,
    ) -> impl Iterator<Item = (ExiledLand, &Card<'a>)> {
        let p = self.player(caster);
        p.command_zone
            .iter()
            .filter_map(move |effect| {
                let (PlayerEffect::PlayExiledThisTurn { owner, exile_id }
                | PlayerEffect::PlayExiledFreeThisTurn { owner, exile_id }
                | PlayerEffect::PlaySearchResult { owner, exile_id }
                | PlayerEffect::Adventure { owner, exile_id }) = effect.player_effect?
                else {
                    return None;
                };
                let (_, source) = effect.effect_source?;
                let card = self
                    .player(owner)
                    .exile
                    .iter()
                    .find(|c| c.exile_id == Some(exile_id) && c.first_land_face().is_some())?;
                Some((
                    ExiledLand {
                        owner,
                        exile_id,
                        source,
                    },
                    card,
                ))
            })
            .chain(
                self.seat_order_from(caster)
                    .filter(move |_| p.has_granted_exile)
                    .flat_map(move |owner| {
                        self.player(owner).exile.iter().filter_map(move |card| {
                            let exile_id = card.exile_id?;
                            card.first_land_face()?;
                            let source = self.draw_exile_permission(caster, owner, card)?;
                            Some((
                                ExiledLand {
                                    owner,
                                    exile_id,
                                    source,
                                },
                                card,
                            ))
                        })
                    }),
            )
    }

    pub fn play_land_from_exile(&mut self, play: ExiledLand) -> Result<(), &'static str> {
        self.play_default_land(super::LandOrigin::Exile(play))
    }

    pub(super) fn mnemonic_betrayal(&mut self, caster: Seat) {
        for owner in self.seat_order_from(caster).skip(1) {
            if self.allied(caster, owner) {
                continue;
            }
            let first = self.player(owner).next_exile;
            for card in std::mem::take(&mut self.player_mut(owner).graveyard) {
                self.move_card(owner, card, Destination::Exile);
            }
            let p = self.player_mut(owner);
            let group = ExileGroup {
                owner,
                first,
                end: p.next_exile,
            };
            if first == group.end {
                continue;
            }
            for c in p.exile.iter_mut().rev().take_while(|c| group.remembers(c)) {
                c.exile_cast_by = Some(caster);
            }
            self.player_mut(caster).has_granted_exile = true;
            self.end_graveyard_returns.push((caster, group));
        }
    }

    pub(super) fn queue_graveyard_returns(&mut self, controller: Seat) {
        for (caster, group) in &self.end_graveyard_returns {
            if *caster == controller
                && self
                    .player(group.owner)
                    .exile
                    .iter()
                    .any(|c| group.remembers(c))
            {
                self.stack
                    .trigger(controller, StackItem::ReturnExiledToGraveyard(*group));
            }
        }
    }
    pub(super) fn return_exile_group(&mut self, group: ExileGroup) {
        let cards: Vec<_> = self
            .player_mut(group.owner)
            .exile
            .extract_if(.., |c| group.remembers(c))
            .collect();
        for card in cards {
            self.move_card(group.owner, card, Destination::Graveyard);
        }
    }

    /// Exile casts granted to this player by another card, subject to ordinary timing.
    pub fn granted_exile_sources(&self, caster: Seat) -> impl Iterator<Item = CastFrom> + '_ {
        let permission = self.player(caster).has_granted_exile;
        self.seat_order_from(caster)
            .filter(move |_| permission)
            .flat_map(move |owner| {
                self.player(owner)
                    .exile
                    .iter()
                    .filter_map(move |c| c.exile_id.map(|id| (c, id)))
                    .flat_map(move |(card, id)| {
                        [
                            self.may_cast_from_exile(caster, owner, card)
                                .then_some(CastFrom::GrantedExile { owner, id }),
                            self.may_cast_exiled_free(caster, owner, card)
                                .then_some(CastFrom::FreeExile { owner, id }),
                        ]
                        .into_iter()
                        .flatten()
                    })
            })
            .chain(
                self.player(caster)
                    .command_zone
                    .iter()
                    .filter_map(move |effect| {
                        let PlayerEffect::Airbent { exile_id } = effect.player_effect? else {
                            return None;
                        };
                        let source = CastFrom::Airbent(exile_id);
                        source.card(self.player(caster)).map(|_| source)
                    }),
            )
    }
}
