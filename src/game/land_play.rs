use super::{
    Card, CardFace, Destination, ExiledLand, Game, GameEvent, Player, ResolutionChoice, Seat,
    StackItem, card_identity::CardId, control::Visit, counters::EntryOrigin, damage::DamageSource,
    hand_entry::Placement, stack::TriggerKey,
};

/// The zone visit and permission for a land play. A graveyard grant identifies its source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandOrigin {
    Hand(usize),
    Graveyard {
        owner: Seat,
        id: u64,
        grant: Option<CardId>,
    },
    Exile(ExiledLand),
    LibraryTop,
    EffectLibrary(super::commander::LibraryPlay),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PlayerMatch {
    Any,
    Controller,
    Opponent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Effect {
    Source(SourceEffect),
    Draw { land_player: bool, amount: u16 },
    DamageController(u16),
    MayPutLand,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SourceEffect {
    Sacrifice,
    Return,
    PlusCounters(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub(crate) player: PlayerMatch,
    pub(crate) other: bool,
    pub(crate) after_first: bool,
    pub(crate) effect: Effect,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Pending {
    Source {
        source: Visit,
        controller: Seat,
        effect: SourceEffect,
    },
    PutLand(Seat),
}

impl LandOrigin {
    pub(crate) fn card_in<'g, 'a>(self, game: &'g Game<'a>) -> Option<&'g Card<'a>> {
        self.card_in_for(game, game.active)
    }

    fn card_in_for<'g, 'a>(self, game: &'g Game<'a>, seat: Seat) -> Option<&'g Card<'a>> {
        match self {
            Self::Hand(index) => game.player(seat).hand.get(index),
            Self::Graveyard { owner, id, .. } => game
                .player(owner)
                .graveyard
                .iter()
                .find(|c| c.graveyard_id == Some(id)),
            Self::Exile(play) => game
                .player(play.owner)
                .exile
                .iter()
                .find(|c| c.exile_id == Some(play.exile_id)),
            Self::LibraryTop => {
                let player = game.player(seat);
                player
                    .can_play_cards_from_top()
                    .then(|| player.library.last())
                    .flatten()
            }
            Self::EffectLibrary(grant) => super::CastFrom::EffectLibrary(grant).card_in(game, seat),
        }
    }
}

impl Player<'_> {
    /// Forge's heuristic saves the spell face once there are enough actual land cards in hand and play.
    pub(crate) fn wants_land_drop(&self, card: &Card) -> bool {
        if card.is_land() {
            if card
                .land_entry_replacement
                .is_some_and(|rule| !self.wants_land_entry_replacement(card, rule))
            {
                return false;
            }
            return card
                .entry_trigger
                .iter()
                .chain(card.other_entry_triggers.iter())
                .all(|trigger| match trigger.action {
                    super::EntryAction::LandEntrySacrifice(rule) => {
                        self.wants_sacrifice_land_entry(rule)
                    }
                    _ => true,
                });
        }
        if card.land_face(CardFace::Back).is_none() {
            return false;
        }
        let count = self.hand.iter().filter(|c| c.is_land()).count()
            + self.battlefield.iter().filter(|b| b.card.is_land()).count();
        let maximum = self
            .hand
            .iter()
            .map(Card::printed_mana_value)
            .max()
            .unwrap_or(0);
        count < maximum.max(6) as usize
    }
}

impl Game<'_> {
    fn queue_land_play_triggers(&mut self, land_player: Seat, land: CardId) {
        let is_first = self.player(land_player).lands_played_this_turn == 1;
        for &controller in self.seats() {
            let player = &self.players[controller as usize];
            if !player.seen_land_play_trigger {
                continue;
            }
            let opponent = !self.allied(controller, land_player);
            for body in &player.battlefield {
                if body.card.land_play_triggers.is_empty() {
                    continue;
                }
                let Some(source) = Visit::of(body) else {
                    continue;
                };
                for (index, rule) in body.card.land_play_triggers.iter().enumerate() {
                    let matches_player = match rule.player {
                        PlayerMatch::Any => true,
                        PlayerMatch::Controller => controller == land_player,
                        PlayerMatch::Opponent => opponent,
                    };
                    if !matches_player
                        || rule.other && source.card_id() == land
                        || rule.after_first && is_first
                    {
                        continue;
                    }
                    let item = match rule.effect {
                        Effect::Source(effect) => StackItem::LandPlayTrigger(Pending::Source {
                            controller,
                            source,
                            effect,
                        }),
                        Effect::Draw {
                            land_player: draw_for_land_player,
                            amount,
                        } => StackItem::Draw(
                            if draw_for_land_player {
                                land_player
                            } else {
                                controller
                            },
                            amount,
                        ),
                        Effect::DamageController(amount) => StackItem::DamagePlayer(
                            controller,
                            amount,
                            DamageSource::permanent(controller, body),
                        ),
                        Effect::MayPutLand => {
                            StackItem::LandPlayTrigger(Pending::PutLand(controller))
                        }
                    };
                    let item = if rule.effect == Effect::MayPutLand {
                        item
                    } else {
                        StackItem::MandatoryTrigger(
                            TriggerKey::LandPlayed(source, index),
                            Box::new(item),
                        )
                    };
                    self.pending_triggers[controller as usize].push(item);
                }
            }
        }
    }

    pub(super) fn resolve_land_play_trigger(
        &mut self,
        pending: Pending,
        selection: ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        let (source, controller, effect) = match pending {
            Pending::Source {
                source,
                controller,
                effect,
            } => (source, controller, effect),
            Pending::PutLand(controller) => {
                return match selection {
                    ResolutionChoice::Land(index) => self.place_from_hand(
                        controller,
                        Placement::LAND,
                        0,
                        Some((&|_, _| index, None)),
                    ),
                    _ => self.place_from_hand(controller, Placement::LAND, 0, None),
                };
            }
        };
        let Some(source) = source.find(self) else {
            return Ok(());
        };
        match effect {
            SourceEffect::Sacrifice => {
                if source.controller == controller {
                    self.sacrifice_permanent_id(source.controller, source.id);
                }
            }
            SourceEffect::Return => {
                self.move_from_battlefield(source.controller, source.id, Destination::Hand)?;
            }
            SourceEffect::PlusCounters(amount) => {
                self.put_plus_counters(controller, source.controller, source.id, amount)
            }
        }
        Ok(())
    }

    /// Resolve the optional placement with a hand index, or decline with `None`.
    pub fn resolve_land_placement_trigger(
        &mut self,
        chosen: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::LandPlayTrigger(Pending::PutLand(controller))) = self.stack.last()
        else {
            return Err("expected a land placement trigger");
        };
        if chosen.is_some_and(|index| !Placement::LAND.allows(self, controller, index, 0)) {
            return Err("expected a land card in the trigger controller's hand");
        }
        self.resolve_top_choices(ResolutionChoice::Land(chosen), None)
    }

    pub(super) fn play_default_land(&mut self, source: LandOrigin) -> Result<(), &'static str> {
        self.play_land_for(self.active, source, None)
    }

    pub(crate) fn play_land_for(
        &mut self,
        seat: Seat,
        source: LandOrigin,
        face: Option<CardFace>,
    ) -> Result<(), &'static str> {
        let face = source
            .card_in_for(self, seat)
            .and_then(|card| face.or_else(|| card.first_land_face()))
            .ok_or("expected a playable land face")?;
        self.resolve_land_play(seat, source, face, false)
    }

    /// Play a chosen printed land face before applying battlefield entry replacements.
    pub fn play_land_face(
        &mut self,
        source: LandOrigin,
        face: CardFace,
    ) -> Result<(), &'static str> {
        self.resolve_land_play(self.active, source, face, false)
    }

    pub(crate) fn preview_land_play(
        &mut self,
        source: LandOrigin,
        face: CardFace,
    ) -> Result<(), &'static str> {
        self.resolve_land_play(self.active, source, face, true)
    }

    pub(crate) fn can_play_hand_land(&self, seat: Seat, index: usize, face: CardFace) -> bool {
        self.land_for_play(seat, LandOrigin::Hand(index), face)
            .is_ok()
    }

    pub(crate) fn library_top_land_face(&self, seat: Seat) -> Option<CardFace> {
        let face = LandOrigin::LibraryTop
            .card_in_for(self, seat)?
            .first_land_face()?;
        self.land_for_play(seat, LandOrigin::LibraryTop, face)
            .ok()?;
        Some(face)
    }

    fn land_for_play(
        &self,
        seat: Seat,
        source: LandOrigin,
        face: CardFace,
    ) -> Result<&Card<'_>, &'static str> {
        let can_play = if matches!(source, LandOrigin::EffectLibrary(_)) {
            self.outcome == super::Outcome::InProgress
                && self.is_player_turn(seat)
                && self.player(seat).remaining_land_plays() > 0
        } else {
            self.can_play_land_for(seat)
        };
        if !can_play {
            return Err("cannot play a land now");
        }
        let card = source.card_in_for(self, seat).ok_or("missing land card")?;
        let chosen = card
            .land_face(face)
            .ok_or("expected a playable land face")?;
        if card.is_token || !self.can_enter_attached(seat, chosen) {
            return Err("expected a permanent that can enter");
        }
        if matches!(
            source,
            LandOrigin::Graveyard { .. } | LandOrigin::LibraryTop | LandOrigin::EffectLibrary(_)
        ) && !self.graveyard_and_library_entries().allows(card)
        {
            return Err("restricted land cannot enter from its current zone");
        }
        Ok(card)
    }

    fn resolve_land_play(
        &mut self,
        seat: Seat,
        source: LandOrigin,
        face: CardFace,
        preview: bool,
    ) -> Result<(), &'static str> {
        let card = self.land_for_play(seat, source, face)?;
        match source {
            LandOrigin::Graveyard { owner, grant, .. }
                if !self.can_play_graveyard_lands(seat, owner)
                    || grant.is_some_and(|id| {
                        !self
                            .player(seat)
                            .battlefield
                            .iter()
                            .any(|b| b.card.game_id == Some(id) && b.card.grants_graveyard_lands)
                    }) =>
            {
                return Err("cannot play a land from the graveyard now");
            }
            LandOrigin::Exile(play)
                if !self
                    .granted_exile_lands(seat)
                    .any(|(grant, _)| grant == play) =>
            {
                return Err("cannot play this exiled land now");
            }
            _ => {}
        }
        // GameSimulator calls Player.playLand with the copied card in its current state.
        // An instant, sorcery, or Aura without a legal attachment stays in its original zone.
        if preview && (!card.is_permanent_card() || !self.can_enter_attached(seat, card)) {
            let played = &mut self.player_mut(seat).lands_played_this_turn;
            *played = played.saturating_add(1);
            return Ok(());
        }
        let (mut land, origin) = match source {
            LandOrigin::Hand(index) => {
                (self.player_mut(seat).hand.remove(index), EntryOrigin::Hand)
            }
            LandOrigin::Graveyard { owner, id, .. } => {
                let yard = &mut self.player_mut(owner).graveyard;
                let origin = EntryOrigin::from_graveyard(yard, None);
                let index = yard
                    .iter()
                    .position(|c| c.graveyard_id == Some(id))
                    .unwrap();
                let mut land = yard.remove(index);
                land.owner.get_or_insert(owner);
                (land, origin)
            }
            LandOrigin::Exile(play) => {
                let exile = &mut self.player_mut(play.owner).exile;
                let index = exile
                    .iter()
                    .position(|c| c.exile_id == Some(play.exile_id))
                    .unwrap();
                let mut land = exile.remove(index);
                land.owner.get_or_insert(play.owner);
                land.face_down = false;
                (land, EntryOrigin::Exile)
            }
            LandOrigin::LibraryTop => {
                let top = self.player(seat).library.len() - 1;
                let (card, _) = self.take_peeked_library_card(seat, top);
                (card, EntryOrigin::Library)
            }
            LandOrigin::EffectLibrary(grant) => {
                let i = grant
                    .index(&self.player(seat).library)
                    .expect("validated library land");
                let (card, _) = self.take_peeked_library_card(seat, i);
                (card, EntryOrigin::Library)
            }
        };
        if !preview && face == CardFace::Back {
            land.change_face(true);
        }
        let played = &mut self.player_mut(seat).lands_played_this_turn;
        *played = played.saturating_add(1);
        if land.game_id.is_none() {
            land.game_id = Some(self.next_card_id());
        }
        let x = land.x_paid;
        let played_land = land.is_land().then_some(land.game_id).flatten();
        let mut entry = self.prepare_entry(seat, land, origin, false, None);
        if preview {
            // Player.playLand supplies an empty move-parameter map. Forge checks that an
            // Aura could enter, but its attachment picker receives no card snapshots.
            entry.enchanted = None;
            entry.enchanted_graveyard = None;
        }
        let is_land = entry.card.is_land();
        let id = entry.card.game_id;
        if self.admit_permanent(seat, entry, origin) {
            if !preview
                && is_land
                && let Some(card) = id
            {
                self.record_event(GameEvent::LandPlayed { player: seat, card });
            }
            self.finish_entries(seat, 1, is_land, x);
        }
        if let Some(id) = played_land {
            self.queue_land_play_triggers(seat, id);
        }
        self.check_losses();
        Ok(())
    }
}
