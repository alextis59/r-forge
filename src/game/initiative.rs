//! The initiative and the Undercity dungeon from Commander Legends: Battle for Baldur's Gate.
use super::{
    Card, Game, GameLogEntry, LibraryChoice, LibrarySelection, Player, ResolutionChoice, Seat,
    StackItem, Target, TokenCount, TokenEffect, card_identity::CardId, control::Visit,
    counters::EntryOrigin, depths::PermanentRef, player_effect::PlayerEffect, table::PlayerResult,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Room {
    SecretEntrance,
    Forge,
    LostWell,
    Trap,
    Arena,
    Stash,
    Archives,
    Catacombs,
    Throne,
}

impl Room {
    pub fn name(self) -> &'static str {
        match self {
            Self::SecretEntrance => "Secret Entrance",
            Self::Forge => "Forge",
            Self::LostWell => "Lost Well",
            Self::Trap => "Trap!",
            Self::Arena => "Arena",
            Self::Stash => "Stash",
            Self::Archives => "Archive",
            Self::Catacombs => "Catacombs",
            Self::Throne => "Throne of the Dead Three",
        }
    }

    fn next(self) -> &'static [Self] {
        use Room::*;
        match self {
            SecretEntrance => &[Forge, LostWell],
            Forge => &[Trap, Arena],
            LostWell => &[Arena, Stash],
            Trap => &[Archives],
            Arena => &[Archives, Catacombs],
            Stash => &[Catacombs],
            Archives | Catacombs => &[Throne],
            Throne => &[SecretEntrance],
        }
    }

    fn targets_creature(self) -> bool {
        matches!(self, Self::Forge | Self::Arena)
    }
}

#[derive(Clone, Copy, Debug)]
enum RoomTarget {
    Player(Seat),
    Creature(Visit),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct RoomAbility {
    dungeon: CardId,
    controller: Seat,
    pub(super) room: Room,
    target: Option<RoomTarget>,
}

impl RoomAbility {
    pub(super) fn announce(&mut self, game: &Game<'_>) -> bool {
        if self.target.is_none() {
            self.target = game.default_undercity_target(self.controller, self.room);
        }
        self.target.is_some() || !self.room.targets_creature() && self.room != Room::Trap
    }

    pub(super) fn targets(&self, visit: Visit) -> bool {
        matches!(self.target, Some(RoomTarget::Creature(target)) if target == visit)
    }
}

impl Player<'_> {
    pub fn dungeons_completed(&self) -> u32 {
        self.dungeons_completed
    }

    fn undercity(&self) -> Option<(CardId, Room)> {
        self.command_zone.iter().find_map(|card| {
            let PlayerEffect::Undercity(room) = card.player_effect? else {
                return None;
            };
            Some((card.game_id?, room))
        })
    }
}

impl<'a> Game<'a> {
    pub fn initiative(&self) -> Option<Seat> {
        self.seats()
            .iter()
            .copied()
            .find(|&seat| self.player(seat).has_effect(PlayerEffect::Initiative))
    }

    pub fn undercity_room(&self, seat: Seat) -> Option<Room> {
        self.player(seat).undercity().map(|(_, room)| room)
    }

    pub fn undercity_exits(&self, seat: Seat) -> &'static [Room] {
        self.undercity_room(seat)
            .map_or(&[Room::SecretEntrance], Room::next)
    }

    /// Resolve a venture trigger, choosing an exit and, if required, its room ability's target.
    pub fn resolve_undercity_exit(
        &mut self,
        room: Room,
        target: Option<Target>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::VentureUndercity(seat)) = self.stack.last() else {
            return Err("expected a venture into Undercity trigger");
        };
        if !self.undercity_exits(*seat).contains(&room) {
            return Err("room is not reachable");
        }
        if let Some(target) = target
            && self.undercity_target(*seat, room, target).is_none()
        {
            return Err("illegal room ability target");
        }
        self.resolve_top_choices(ResolutionChoice::UndercityRoom(room, target), None)
    }

    /// Choose a creature revealed by the Throne, using its zero-based depth from the library top.
    pub fn resolve_throne_creature(&mut self, depth: usize) -> Result<(), &'static str> {
        let Some(StackItem::UndercityRoom(room)) = self.stack.last() else {
            return Err("expected the Throne of the Dead Three");
        };
        if room.room != Room::Throne {
            return Err("expected the Throne of the Dead Three");
        }
        if depth >= 10
            || !self
                .player(room.controller)
                .library
                .iter()
                .rev()
                .nth(depth)
                .is_some_and(|c| c.has_type("Creature"))
        {
            return Err("invalid revealed creature");
        }
        self.resolve_top_choices(ResolutionChoice::ThroneCreature(depth), None)
    }

    pub(super) fn take_initiative(&mut self, seat: Seat, edition: &'a str) {
        let seat = if self.player_result(seat) == Some(PlayerResult::Playing) {
            seat
        } else if let Some(next) = self.next_regular_player(seat) {
            next
        } else {
            return;
        };
        let previous = self.initiative();
        if previous != Some(seat) {
            if let Some(previous) = previous {
                self.set_player_effect(previous, PlayerEffect::Initiative, false, edition);
            }
            let (id, edition) = self.player(seat).initiative_effect.unwrap_or_else(|| {
                let id = self.next_card_id();
                self.player_mut(seat).initiative_effect = Some((id, edition));
                (id, edition)
            });
            let mut effect = Card::plain("The Initiative");
            effect.game_id = Some(id);
            effect.owner = Some(seat);
            effect.edition = edition;
            effect.player_effect = Some(PlayerEffect::Initiative);
            self.insert_command_card(seat, effect);
        }
        self.queue_undercity_venture(seat);
    }

    pub(super) fn queue_undercity_venture(&mut self, seat: Seat) {
        self.pending_triggers[seat as usize].push(StackItem::VentureUndercity(seat));
    }

    pub(super) fn queue_initiative_combat(&mut self, holder: Seat, controllers: u8) {
        let edition = self
            .player(holder)
            .initiative_effect
            .map_or("CLB", |(_, edition)| edition);
        self.pending_triggers[holder as usize].extend(
            Seat::ALL
                .into_iter()
                .filter(|&attacker| controllers & (1 << attacker as usize) != 0)
                .map(|attacker| StackItem::TakeInitiative(attacker, edition)),
        );
    }

    fn complete_undercity(&mut self, seat: Seat, dungeon: CardId) {
        let player = self.player_mut(seat);
        player
            .command_zone
            .retain(|card| card.game_id != Some(dungeon));
        player.dungeons_completed += 1;
    }

    pub(super) fn complete_finished_dungeons(&mut self) {
        for &seat in self.seats() {
            if let Some((id, Room::Throne)) = self.player(seat).undercity() {
                let from_dungeon = |item: &StackItem| matches!(item, StackItem::UndercityRoom(r) if r.dungeon == id);
                if !self.stack.has_source_trigger(from_dungeon)
                    && !self.pending_triggers[seat as usize]
                        .iter()
                        .any(from_dungeon)
                {
                    self.complete_undercity(seat, id);
                }
            }
        }
    }

    pub(super) fn resolve_undercity_venture(&mut self, seat: Seat, selection: ResolutionChoice) {
        let (room, target) = match selection {
            ResolutionChoice::UndercityRoom(room, target) => (
                room,
                target.and_then(|target| self.undercity_target(seat, room, target)),
            ),
            _ => (self.automatic_room(seat), None),
        };
        let dungeon = if let Some((dungeon, previous)) = self.player(seat).undercity()
            && previous != Room::Throne
        {
            let card = self
                .player_mut(seat)
                .command_zone
                .iter_mut()
                .find(|c| c.game_id == Some(dungeon))
                .expect("current dungeon");
            card.player_effect = Some(PlayerEffect::Undercity(room));
            dungeon
        } else {
            if let Some((previous, Room::Throne)) = self.player(seat).undercity() {
                self.complete_undercity(seat, previous);
            }
            let dungeon = self.next_card_id();
            let mut card = Card::plain("Undercity");
            card.types = "Dungeon Undercity";
            card.edition = "CLB";
            card.owner = Some(seat);
            card.game_id = Some(dungeon);
            card.player_effect = Some(PlayerEffect::Undercity(room));
            self.insert_command_card(seat, card);
            dungeon
        };
        self.pending_triggers[seat as usize].push(StackItem::UndercityRoom(RoomAbility {
            dungeon,
            controller: seat,
            room,
            target,
        }));
    }

    fn automatic_room(&mut self, seat: Seat) -> Room {
        let exits = self.undercity_exits(seat);
        let [first, second] = *exits else {
            return exits[0];
        };
        let useful = |room| match room {
            Room::Forge => self.legal_room_creatures(seat).any(|(s, _)| s == seat),
            Room::Arena => self
                .legal_room_creatures(seat)
                .any(|(s, _)| self.opponents(seat).any(|o| o == s)),
            Room::Trap => self
                .opponents(seat)
                .any(|o| !self.player(o).protected_until_next_turn),
            _ => true,
        };
        match (useful(first), useful(second)) {
            (true, false) => first,
            (false, true) => second,
            _ => exits[(self.rng.next() % 2) as usize],
        }
    }

    fn legal_room_creatures(&self, seat: Seat) -> impl Iterator<Item = (Seat, &super::InPlay<'a>)> {
        self.turn_order().flat_map(move |controller| {
            self.player(controller)
                .battlefield
                .iter()
                .filter(move |b| b.targetable_from(seat, controller, 0))
                .map(move |b| (controller, b))
        })
    }

    fn undercity_target(&self, seat: Seat, room: Room, target: Target) -> Option<RoomTarget> {
        match target {
            Target::Player(player)
                if room == Room::Trap
                    && self.player_result(player) == Some(PlayerResult::Playing)
                    && !self.player(player).protected_until_next_turn =>
            {
                Some(RoomTarget::Player(player))
            }
            Target::Creature { controller, id }
                if room.targets_creature()
                    && self.player_result(controller) == Some(PlayerResult::Playing) =>
            {
                self.permanent_by_ref(PermanentRef { controller, id })
                    .filter(|b| b.targetable_from(seat, controller, 0))
                    .and_then(Visit::of)
                    .map(RoomTarget::Creature)
            }
            _ => None,
        }
    }

    fn default_undercity_target(&self, seat: Seat, room: Room) -> Option<RoomTarget> {
        match room {
            Room::Trap => self
                .opponents(seat)
                .chain(self.turn_order())
                .filter_map(|s| self.undercity_target(seat, room, Target::Player(s)))
                .next(),
            Room::Forge | Room::Arena => self
                .legal_room_creatures(seat)
                .max_by_key(|(controller, b)| {
                    let preferred = if room == Room::Forge {
                        *controller == seat
                    } else {
                        self.opponents(seat).any(|s| s == *controller)
                    };
                    (
                        preferred,
                        b.power_toughness()
                            .map(|(p, t)| u32::from(p) + u32::from(t)),
                    )
                })
                .and_then(|(_, b)| Visit::of(b))
                .map(RoomTarget::Creature),
            _ => None,
        }
    }

    pub(super) fn resolve_undercity_room(
        &mut self,
        ability: RoomAbility,
        selection: ResolutionChoice,
        library_choice: Option<&LibraryChoice>,
    ) -> Result<(), &'static str> {
        let seat = ability.controller;
        match ability.room {
            Room::SecretEntrance => {
                let depths = match selection {
                    ResolutionChoice::BasicLands([depths]) => Some(*depths),
                    _ => None,
                };
                self.basic_lands_to_hand(seat, 1, depths)?;
            }
            Room::Forge | Room::Arena => {
                if let Some(RoomTarget::Creature(visit)) = ability.target
                    && let Some(target) = visit.find(self)
                    && self
                        .undercity_target(seat, ability.room, target.target())
                        .is_some()
                {
                    if ability.room == Room::Forge {
                        self.put_plus_counters(seat, target.controller, target.id, 2);
                    } else if let Some(body) = self
                        .player_mut(target.controller)
                        .battlefield
                        .iter_mut()
                        .find(|body| body.id == target.id)
                    {
                        body.goaded_by |= 1 << seat as usize;
                    }
                }
            }
            Room::LostWell => {
                self.select_library(seat, LibrarySelection::Scry(2), library_choice)?
            }
            Room::Trap => {
                if let Some(RoomTarget::Player(player)) = ability.target
                    && self
                        .undercity_target(seat, ability.room, Target::Player(player))
                        .is_some()
                {
                    self.change_life_from_ability(player, -5, seat);
                }
            }
            Room::Archives => self.draw_cards(seat, 1),
            Room::Stash | Room::Catacombs => self.make_tokens(
                seat,
                "CLB",
                TokenEffect {
                    script: if ability.room == Room::Stash {
                        "c_a_treasure_sac"
                    } else {
                        "b_4_1_skeleton_menace"
                    },
                    count: TokenCount::Fixed(1),
                    opponent: false,
                    tapped: false,
                },
                0,
            )?,
            Room::Throne => {
                let depth = match selection {
                    ResolutionChoice::ThroneCreature(depth) => Some(depth),
                    _ => self
                        .player(seat)
                        .library
                        .iter()
                        .rev()
                        .take(10)
                        .enumerate()
                        .filter(|(_, c)| c.has_type("Creature"))
                        .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
                        .map(|(depth, _)| depth),
                };
                self.resolve_throne(seat, depth);
            }
        }
        Ok(())
    }

    fn resolve_throne(&mut self, seat: Seat, depth: Option<usize>) {
        let reveals: Vec<_> = self
            .player(seat)
            .library
            .iter()
            .rev()
            .take(10)
            .map(|c| c.name)
            .collect();
        for name in reveals {
            self.log_reveal(GameLogEntry::Revealed {
                player: seat,
                name: name.into(),
            });
        }
        if let Some(depth) = depth {
            let index = self.player(seat).library.len() - 1 - depth;
            let allowed = self
                .graveyard_and_library_entries()
                .allows(&self.player(seat).library[index]);
            if allowed {
                let card = self.player_mut(seat).library.remove(index);
                let id = self.player(seat).next_permanent;
                self.enter_permanents(seat, card, false, 1, EntryOrigin::LibraryWithCounters(3));
                let stamp = self.next_effect_timestamp();
                if let Some(body) = self
                    .player_mut(seat)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == id)
                {
                    body.throne_hexproof = Some((seat, stamp));
                }
            }
        }
        self.shuffle_library(seat);
    }

    pub(super) fn expire_goad_and_throne_hexproof(&mut self, seat: Seat) {
        for player in &mut self.players {
            for body in player
                .battlefield
                .iter_mut()
                .chain(player.phased.iter_mut().map(|p| &mut p.body))
            {
                body.goaded_by &= !(1 << seat as usize);
                if body.throne_hexproof.is_some_and(|(owner, _)| owner == seat) {
                    body.throne_hexproof = None;
                }
            }
        }
    }
}
