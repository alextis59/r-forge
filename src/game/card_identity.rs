//! Card IDs are local to a game. A simulation copy preserves both the IDs and the allocator.
use super::{Card, Destination, Game, Seat};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct CardId(NonZeroU64);

impl CardId {
    pub fn get(self) -> u64 {
        self.0.get()
    }
}

impl std::fmt::Display for CardId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl Card<'_> {
    /// Forge includes the source's game-local ID in the name of an effect it generates.
    pub fn game_name(&self) -> std::borrow::Cow<'_, str> {
        use super::player_effect::PlayerEffect;
        match (self.effect_source, self.player_effect) {
            (_, Some(PlayerEffect::Emblem { .. })) => self.name.into(),
            (_, Some(PlayerEffect::SplitDamage(_))) if self.name != "Effect" => self.name.into(),
            (Some((name, id)), Some(PlayerEffect::Adventure { .. })) => {
                format!("{name} ({id})'s Adventure").into()
            }
            (Some((name, id)), Some(PlayerEffect::Warped { .. })) => {
                format!("Warped {name} ({id})").into()
            }
            (Some((name, id)), Some(PlayerEffect::PreparedSpell { .. })) => {
                format!("{name} ({id})'s Prepared Spell").into()
            }
            (Some((name, id)), Some(PlayerEffect::Heist { .. })) => {
                format!("{name} ({id})'s Heist Effect").into()
            }
            (Some((name, id)), Some(PlayerEffect::ReturnResolvingSpell { parent, .. })) => {
                format!("{name} ({id})'s Effect ({parent})'s Effect").into()
            }
            (Some((name, id)), _) => format!("{name} ({id})'s Effect").into(),
            (None, _) => self.display_name().into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum PlayerZone {
    Hand,
    Library,
    Graveyard,
    Battlefield,
    Exile,
    Command,
    AttractionDeck,
    Junkyard,
}

impl<'a> Game<'a> {
    pub fn next_card_id(&mut self) -> CardId {
        self.last_card_id = self.last_card_id.checked_add(1).expect("card ID overflow");
        CardId(NonZeroU64::new(self.last_card_id).unwrap())
    }

    pub(super) fn assign_initial_card_ids(&mut self) {
        let mut next = self.last_card_id;
        for p in &mut self.players {
            for card in p
                .battlefield
                .iter_mut()
                .map(|b| &mut b.card)
                .chain(p.phased.iter_mut().map(|p| &mut p.body.card))
                .chain(&mut p.library)
                .chain(&mut p.hand)
                .chain(&mut p.graveyard)
                .chain(&mut p.exile)
                .chain(&mut p.command_zone)
                .chain(&mut p.attraction_deck)
                .chain(&mut p.junkyard)
            {
                next = next.checked_add(1).expect("card ID overflow");
                card.game_id = NonZeroU64::new(next).map(CardId);
                card.sync_hidden_identity();
            }
        }
        for (seat, p) in Seat::ALL.into_iter().zip(&mut self.players) {
            for card in &mut p.sideboard {
                next = next.checked_add(1).expect("card ID overflow");
                card.game_id = NonZeroU64::new(next).map(CardId);
                card.owner = Some(seat);
                card.sync_hidden_identity();
            }
        }
        self.last_card_id = next;
    }

    /// Introduce a new card to a scenario. Library cards are appended at the bottom,
    /// as in Forge’s zone setup. In-game moves keep the card’s ID.
    pub fn add_card_to_zone(&mut self, seat: Seat, zone: PlayerZone, mut card: Card<'a>) -> CardId {
        let id = self.next_card_id();
        card.game_id = Some(id);
        card.owner = Some(seat);
        card.sync_hidden_identity();
        std::sync::Arc::make_mut(&mut self.madness_decks[seat as usize]).record(&card);
        match zone {
            PlayerZone::Battlefield => {
                self.look_before_naming(seat, card.entry_choice);
                let enchanted_graveyard = self.choose_graveyard_attachment(seat, &card, false);
                let enchanted_player = self.choose_enchanted_player(seat, &card, false);
                let enchanted = card
                    .aura
                    .as_ref()
                    .and_then(|_| self.choose_enchanted(seat, &card, false));
                let kind = self.entry_choice_kind(seat, &card);
                let chosen = kind.map(|kind| self.default_entry_choice(seat, kind, &card));
                let turn = self.turn;
                let player = self.player_mut(seat);
                let chosen = kind
                    .and_then(|kind| player.take_entry_choice(kind))
                    .or(chosen);
                player.put_in_play_on_turn(card, turn);
                let body = player.battlefield.last_mut().unwrap();
                body.enchanted = enchanted;
                body.enchanted_player = enchanted_player;
                body.enchanted_graveyard = enchanted_graveyard;
                body.set_entry_choice(chosen);
                if body.card.land_type_effect.is_some()
                    || body.card.land_on_battlefield
                    || !self.land_effects.is_empty()
                {
                    self.refresh_land_types();
                }
            }
            PlayerZone::Library => self.player_mut(seat).library.insert(0, card),
            PlayerZone::Hand => self.player_mut(seat).hand.push(card),
            PlayerZone::Command => self.insert_command_card(seat, card),
            PlayerZone::AttractionDeck => self.player_mut(seat).attraction_deck.insert(0, card),
            PlayerZone::Junkyard => self.move_card(seat, card, Destination::Junkyard),
            PlayerZone::Graveyard => self.move_card(seat, card, Destination::Graveyard),
            PlayerZone::Exile => self.move_card(seat, card, Destination::Exile),
        }
        self.check_losses();
        id
    }

    /// Place a card directly in a rules scenario, without an entry event or its replacements.
    pub fn add_scenario_battlefield_card(&mut self, seat: Seat, mut card: Card<'a>) -> CardId {
        let id = self.next_card_id();
        card.game_id = Some(id);
        card.owner = Some(seat);
        card.sync_hidden_identity();
        self.last_effect_timestamp += 1;
        let stamp = self.last_effect_timestamp;
        let turn = self.turn;
        let player = self.player_mut(seat);
        player.enter(card, false, Default::default(), turn);
        let body = player.battlefield.last_mut().unwrap();
        body.effect_timestamp = stamp;
        if body.card.land_type_effect.is_some()
            || body.card.land_on_battlefield
            || !self.land_effects.is_empty()
        {
            self.refresh_land_types();
        }
        id
    }

    pub fn card_by_id(&self, id: CardId) -> Option<&Card<'a>> {
        self.cards_in_game().find(|c| c.game_id == Some(id))
    }

    /// Direct scenario editing equivalent to removing an object from its zone before a state check.
    pub fn detach_scenario_permanent(
        &mut self,
        controller: Seat,
        id: CardId,
    ) -> Option<super::InPlay<'a>> {
        let board = &mut self.player_mut(controller).battlefield;
        let index = board.iter().position(|b| b.card.game_id == Some(id))?;
        Some(board.remove(index))
    }

    /// Relocate a scenario card by physical ID without settling pending continuous effects.
    pub fn move_scenario_permanent_to_hand(&mut self, controller: Seat, id: CardId) -> Option<()> {
        let body = self.detach_scenario_permanent(controller, id)?;
        let owner = body.card.owner.unwrap_or(controller);
        self.player_mut(owner).hand.push(body.into_physical_card());
        Some(())
    }

    /// Forge traverses player zones in this order, then the spell stack.
    pub fn cards_in_game(&self) -> impl Iterator<Item = &Card<'a>> {
        self.players
            .iter()
            .flat_map(super::Player::cards_in_zone_order)
            .chain(self.stack_cards())
    }
}

impl<'a> super::Player<'a> {
    pub(super) fn cards_in_zone_order(&self) -> impl Iterator<Item = &Card<'a>> {
        self.graveyard
            .iter()
            .chain(&self.hand)
            .chain(self.library.iter().rev())
            .chain(self.battlefield_including_phased().map(|b| &b.card))
            .chain(&self.exile)
            .chain(&self.command_zone)
            .chain(self.attraction_deck.iter().rev())
            .chain(&self.junkyard)
    }
}

impl super::Player<'_> {
    pub fn card_ids_in_zone(&self, zone: PlayerZone) -> crate::fcollection::FCollection<CardId> {
        let result = crate::fcollection::FCollection::default();
        self.append_zone_ids(zone, false, None, &result);
        result
    }

    fn append_zone_ids(
        &self,
        zone: PlayerZone,
        include_phased: bool,
        owner: Option<(Seat, Seat)>,
        result: &crate::fcollection::FCollection<CardId>,
    ) {
        fn append<'c, 'a: 'c>(
            result: &crate::fcollection::FCollection<CardId>,
            cards: impl Iterator<Item = &'c Card<'a>>,
            owner: Option<(Seat, Seat)>,
        ) {
            result.add_all_unique(
                cards
                    .filter(|c| {
                        owner.is_none_or(|(controller, wanted)| {
                            c.owner.unwrap_or(controller) == wanted
                        })
                    })
                    .map(|c| c.game_id.expect("card in a game")),
            );
        }
        match zone {
            PlayerZone::Battlefield if include_phased => append(
                result,
                self.battlefield_including_phased().map(|b| &b.card),
                owner,
            ),
            PlayerZone::Battlefield => {
                append(result, self.battlefield.iter().map(|b| &b.card), owner)
            }
            PlayerZone::Hand => append(result, self.hand.iter(), owner),
            PlayerZone::Library => append(result, self.library.iter().rev(), owner),
            PlayerZone::Graveyard => append(result, self.graveyard.iter(), owner),
            PlayerZone::Exile => append(result, self.exile.iter(), owner),
            PlayerZone::Command => append(result, self.command_zone.iter(), owner),
            PlayerZone::AttractionDeck => append(result, self.attraction_deck.iter().rev(), owner),
            PlayerZone::Junkyard => append(result, self.junkyard.iter(), owner),
        }
    }
}

impl Game<'_> {
    /// A mutable snapshot of the IDs. The order follows the supplied zones, then seating order.
    pub fn card_ids_in_zones(
        &self,
        zones: &[PlayerZone],
    ) -> crate::fcollection::FCollection<CardId> {
        self.zone_ids(zones, false, None)
    }
    pub fn card_ids_including_phased(
        &self,
        zones: &[PlayerZone],
    ) -> crate::fcollection::FCollection<CardId> {
        self.zone_ids(zones, true, None)
    }
    pub fn card_ids_owned_by(
        &self,
        zones: &[PlayerZone],
        owner: Seat,
    ) -> crate::fcollection::FCollection<CardId> {
        self.zone_ids(zones, true, Some(owner))
    }
    fn zone_ids(
        &self,
        zones: &[PlayerZone],
        include_phased: bool,
        owner: Option<Seat>,
    ) -> crate::fcollection::FCollection<CardId> {
        let result = crate::fcollection::FCollection::default();
        for (i, &zone) in zones.iter().enumerate() {
            if zones[..i].contains(&zone) {
                continue;
            }
            for seat in [Seat::One, Seat::Two] {
                self.player(seat).append_zone_ids(
                    zone,
                    include_phased,
                    owner.map(|s| (seat, s)),
                    &result,
                );
            }
        }
        result
    }

    pub fn card_ids_in_zone_set(
        &self,
        zones: &std::collections::BTreeSet<PlayerZone>,
    ) -> crate::fcollection::FCollection<CardId> {
        let result = crate::fcollection::FCollection::default();
        for &zone in zones {
            for p in &self.players {
                p.append_zone_ids(zone, false, None, &result);
            }
        }
        result
    }

    pub fn battlefield_ids_matching(
        &self,
        mut predicate: impl FnMut(&super::InPlay) -> bool,
    ) -> crate::fcollection::FCollection<CardId> {
        let result = crate::fcollection::FCollection::default();
        for p in &self.players {
            result.add_all_unique(
                p.battlefield
                    .iter()
                    .filter(|b| predicate(b))
                    .map(|b| b.card.game_id.expect("card in game")),
            );
        }
        result
    }

    pub fn stack_card_ids(&self) -> crate::fcollection::FCollection<CardId> {
        let result = crate::fcollection::FCollection::default();
        result.add_all_unique(
            self.stack_cards()
                .map(|c| c.game_id.expect("card on stack")),
        );
        result
    }

    pub fn all_card_ids(&self) -> crate::fcollection::FCollection<CardId> {
        let result = crate::fcollection::FCollection::default();
        for p in &self.players {
            for zone in [
                PlayerZone::Graveyard,
                PlayerZone::Hand,
                PlayerZone::Library,
                PlayerZone::Battlefield,
                PlayerZone::Exile,
                PlayerZone::Command,
                PlayerZone::AttractionDeck,
                PlayerZone::Junkyard,
            ] {
                p.append_zone_ids(zone, true, None, &result);
            }
        }
        result.add_all_unique(
            self.stack_cards()
                .map(|c| c.game_id.expect("card on stack")),
        );
        result
    }
}

impl<'a> Game<'a> {
    pub fn copy_last_state_battlefield(&self) -> Vec<(Seat, super::InPlay<'a>)> {
        [Seat::One, Seat::Two]
            .into_iter()
            .flat_map(|s| {
                self.player(s)
                    .battlefield
                    .iter()
                    .cloned()
                    .map(move |b| (s, b))
            })
            .collect()
    }
}
