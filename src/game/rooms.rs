//! Door designations belong to one battlefield visit. Unlocking by paying a door's
//! mana cost is a special action. Unlock abilities and resulting triggers use the stack.
use super::{
    Card, CastCosts, CastFrom, Destination, Game, InPlay, LibrarySelection, ManaCost, Outcome,
    Restrictions, Seat, StackItem, Target, control::Visit, depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Door {
    Left,
    Right,
}
impl Door {
    const ALL: [Self; 2] = [Self::Left, Self::Right];
    const fn mask(self) -> u8 {
        1 << (self as u8)
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum View {
    #[default]
    Printed,
    Casting(Door),
    Battlefield(u8),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DoorEffect<'a> {
    BounceCreature,
    Damage(super::entry_damage::Targets, u16),
    Tokens(super::TokenEffect<'a>),
    Counters { maximum: u16, count: u16 },
    Draw { cards: u16, life: u16 },
    Library(LibrarySelection),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ability<'a> {
    Unlock(DoorEffect<'a>),
    EndDamage(u16),
    CombatDraw,
    EnchantNonlands,
    EnchantmentCastCounters,
    AttackAlone { power: i32 },
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Face<'a> {
    pub name: &'a str,
    pub cost: ManaCost,
    pub mana_value: u32,
    pub abilities: Vec<Ability<'a>>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Room<'a> {
    pub faces: [Face<'a>; 2],
    pub full_name: String,
    pub combined: ManaCost,
}

impl<'a> Card<'a> {
    pub(super) fn apply_stack_enchantment(&mut self, grant: bool) {
        if !grant {
            self.stack_enchantment_types = None;
        } else if self.is_permanent_card() && !self.is_land() && !self.has_type("Enchantment") {
            self.stack_enchantment_types =
                Some(format!("{} Enchantment", self.current_types()).into());
        }
    }
    /// Split cards have both names outside the stack and battlefield.
    pub fn display_name(&self) -> &str {
        self.sticker_name()
            .unwrap_or_else(|| self.unstickered_name())
    }
    pub(super) fn unstickered_name(&self) -> &str {
        if let Some(name) = self.split_name() {
            return name;
        }
        match (&self.room, self.room_view) {
            (Some(room), View::Printed | View::Battlefield(3)) => &room.full_name,
            _ => self.name,
        }
    }
    pub fn is_named(&self, name: &str) -> bool {
        if let Some(stickered) = self.sticker_name() {
            return !name.is_empty() && name == stickered;
        }
        !name.is_empty() && self.name == name
            || self.split_name().is_some_and(|full| {
                full == name
                    || self
                        .split_half(super::split_card::Half::Right)
                        .is_some_and(|right| right.name == name)
            })
            || self.room.as_ref().is_some_and(|room| {
                matches!(self.room_view, View::Printed | View::Battlefield(3))
                    && (room.faces[1].name == name || room.full_name == name)
            })
    }
    pub(super) fn shares_name_with(&self, other: &Card) -> bool {
        !self.face_down
            && !other.face_down
            && self.room_view != View::Battlefield(0)
            && other.room_view != View::Battlefield(0)
            && self.is_named(other.display_name())
    }
    pub(super) fn room_mana_value(&self, room: &Room) -> u32 {
        match self.room_view {
            View::Battlefield(0) => 0,
            View::Battlefield(1) | View::Casting(Door::Left) => room.faces[0].mana_value,
            View::Battlefield(2) | View::Casting(Door::Right) => room.faces[1].mana_value,
            _ => room.faces.iter().map(|f| f.mana_value).sum(),
        }
    }
    pub fn door_is_open(&self, door: Door) -> bool {
        self.room_designations & door.mask() != 0
    }
    fn offers_unlock(&self, door: Door) -> bool {
        matches!(self.room_view, View::Battlefield(mask) if mask & door.mask()==0)
            && !self.door_is_open(door)
    }
    pub(super) fn set_room_view(&mut self, view: View) {
        let Some(room) = &self.room else { return };
        let single = match view {
            View::Casting(d) => Some(d),
            View::Battlefield(1) => Some(Door::Left),
            View::Battlefield(2) => Some(Door::Right),
            _ => None,
        };
        (self.name, self.cost) = if let Some(door) = single {
            let face = &room.faces[door as usize];
            (face.name, face.cost)
        } else if view == View::Battlefield(0) {
            ("", ManaCost::ZERO)
        } else {
            (room.faces[0].name, room.combined)
        };
        self.colors = self.cost.color_profile();
        self.room_designations = match view {
            View::Battlefield(mask) => mask,
            _ => 0,
        };
        self.room_view = view;
        self.refresh_sticker_name();
    }
    pub(super) fn open_room_abilities(&self) -> impl Iterator<Item = Ability<'a>> + '_ {
        self.room
            .iter()
            .filter(|_| !self.intrinsic_abilities_removed)
            .flat_map(|r| {
                Door::ALL
                .into_iter()
                .filter(
                    |&d| matches!(self.room_view,View::Battlefield(mask) if mask & d.mask() != 0),
                )
                .flat_map(|d| r.faces[d as usize].abilities.iter().copied())
            })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Key { source: u64, target: u64 },
    Unlock { room: u64, door: Door },
}

#[derive(Clone, Copy, Debug)]
enum TargetEffect {
    Bounce,
    Counters { maximum: u16, count: u16 },
}
#[derive(Clone, Debug)]
pub(super) struct DoorTargets {
    seat: Seat,
    source: Visit,
    colors: u8,
    effect: TargetEffect,
    pub(super) targets: Vec<Visit>,
}

impl InPlay<'_> {
    fn display_room_doors(&mut self, displayed: u8, designated: u8) {
        // Layer recomputation can restore either saved copy of the permanent.
        for card in std::iter::once(&mut self.card)
            .chain(self.before_land_type.as_deref_mut())
            .chain(self.before_ability_grants.as_deref_mut())
        {
            card.set_room_view(View::Battlefield(displayed));
            card.room_designations = designated;
        }
    }
}

impl<'a> Game<'a> {
    pub(super) fn enchants_nonlands(&self, seat: Seat) -> bool {
        let p = self.player(seat);
        p.seen_room
            && p.battlefield.iter().any(|b| {
                b.card
                    .open_room_abilities()
                    .any(|a| a == Ability::EnchantNonlands)
            })
    }

    pub(super) fn refresh_room_types(&mut self) {
        if !self.players.iter().any(|p| p.seen_room) {
            return;
        }
        let mut grants = [false; Seat::MAX];
        for &seat in self.seats() {
            grants[seat as usize] = self.enchants_nonlands(seat);
        }
        for (player, &grant) in self.players.iter_mut().zip(&grants) {
            for body in &mut player.battlefield {
                if body.enchant_nonlands != grant {
                    body.enchant_nonlands = grant;
                    body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                }
            }
        }
        for item in self.stack.iter_mut() {
            if let StackItem::Spell(spell) = item {
                spell
                    .card
                    .apply_stack_enchantment(grants[spell.caster as usize]);
            }
        }
    }

    fn room_bounce_target(&self, seat: Seat, colors: u8) -> Option<PermanentRef> {
        self.player(seat.opponent())
            .battlefield
            .iter()
            .filter(|b| b.targetable_from(seat, seat.opponent(), colors))
            .max_by_key(|b| crate::state_evaluator::sacrifice_value(b))
            .map(|b| PermanentRef {
                controller: seat.opponent(),
                id: b.id,
            })
    }
    fn door_rank(&self, seat: Seat, face: &Face, colors: u8) -> u8 {
        let p = self.player(seat);
        let mut rank = 1;
        for ability in &face.abilities {
            let Ability::Unlock(effect) = ability else {
                continue;
            };
            let desirable = match *effect {
                DoorEffect::BounceCreature => self.room_bounce_target(seat, colors).is_some(),
                DoorEffect::Draw { cards, life } => {
                    self.loss_prevented(seat)
                        || (life == 0 || p.life_total_frozen() || i32::from(life) < p.life)
                            && usize::from(cards) <= p.library.len()
                }
                DoorEffect::Library(_) | DoorEffect::Tokens(_) => true,
                DoorEffect::Counters { .. } => p
                    .battlefield
                    .iter()
                    .any(|b| b.targetable_from(seat, seat, colors)),
                DoorEffect::Damage(targets, _) => self
                    .damage_targets(seat, colors)
                    .any(|t| targets.accepts(self, seat, t, None)),
            };
            if desirable {
                return 0;
            }
            rank = 2;
        }
        rank
    }
    pub(super) fn ranked_doors(&self, seat: Seat, card: &Card) -> [Door; 2] {
        let mut doors = Door::ALL;
        let room = card.room.as_ref().unwrap();
        doors.sort_by_key(|&d| {
            let f = &room.faces[d as usize];
            (
                card.door_is_open(d),
                self.door_rank(seat, f, f.cost.color_profile()),
                f.cost.remaining(),
            )
        });
        doors
    }
    pub(super) fn choose_room_payment(
        &self,
        seat: Seat,
        source: CastFrom,
        target: Target,
        costs: CastCosts,
        card: &Card,
    ) -> Result<(Door, super::PaymentPlan), &'static str> {
        let mut error = "no payable Room door";
        for door in self.ranked_doors(seat, card) {
            match self.payment_for_cast(
                seat,
                source,
                target,
                CastCosts {
                    room_door: Some(door),
                    ..costs
                },
            ) {
                Ok(plan) => return Ok((door, plan)),
                Err(problem) => error = problem,
            }
        }
        Err(error)
    }
    pub fn cast_room_door(&mut self, source: CastFrom, door: Door) -> Result<(), &'static str> {
        self.commit_cast(
            self.active,
            source,
            Target::None,
            CastCosts {
                room_door: Some(door),
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub fn cast_room_without_paying(
        &mut self,
        seat: Seat,
        index: usize,
        door: Door,
        target: Target,
    ) -> Result<(), &'static str> {
        let c = self
            .player_mut(seat)
            .hand
            .get_mut(index)
            .filter(|c| c.room.is_some())
            .ok_or("expected Room in hand")?;
        c.set_room_view(View::Casting(door));
        let result = self.cast_without_paying(seat, index, target);
        if result.is_err() {
            self.player_mut(seat).hand[index].set_room_view(View::Printed);
        }
        result
    }
    pub fn set_unlocked_doors(
        &mut self,
        target: PermanentRef,
        open: &[Door],
    ) -> Result<(), &'static str> {
        self.set_room_snapshot(target, open, open)
    }
    /// Forge stores the displayed card state separately from its unlocked door designations.
    /// Its raw scenario setter can change the designations before refreshing the displayed state.
    pub fn set_room_snapshot(
        &mut self,
        target: PermanentRef,
        displayed: &[Door],
        open: &[Door],
    ) -> Result<(), &'static str> {
        let body = self
            .player_mut(target.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id && b.card.room.is_some())
            .ok_or("expected a Room")?;
        let mask = |doors: &[Door]| doors.iter().fold(0, |mask, door| mask | door.mask());
        body.display_room_doors(mask(displayed), mask(open));
        self.check_losses();
        Ok(())
    }
    fn room_key_payment(&self, seat: Seat, source: u64) -> Option<super::PaymentPlan> {
        let p = self.player(seat);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == source && self.nonmana_activation_allowed(&b.card))?;
        let b = &p.battlefield[i];
        if !b.can_pay_tap_cost() {
            return None;
        }
        p.pay_source_ability(
            b.id,
            *b.card.room_key.as_deref()?,
            0,
            Restrictions::exclude(&[i]),
        )
    }
    fn room_target(&self, seat: Seat, id: u64, colors: u8) -> Option<&InPlay<'a>> {
        self.player(seat).battlefield.iter().find(|b| {
            b.id == id && b.card.room.is_some() && b.permanent_targetable_from(seat, seat, colors)
        })
    }
    pub fn play_room_action(&mut self, seat: Seat, action: Action) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress || seat != self.active || !self.main_with_priority()
        {
            return Err("doors require sorcery timing");
        }
        match action {
            Action::Key { source, target } => {
                let key = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .find(|b| b.id == source)
                    .ok_or("missing door ability")?;
                let colors = key.card.colors;
                let room = self
                    .room_target(seat, target, colors)
                    .and_then(Visit::of)
                    .ok_or("illegal Room target")?;
                let payment = self
                    .room_key_payment(seat, source)
                    .ok_or("cannot pay door ability cost")?;
                self.spend_mana_sources(seat, payment);
                let board = &mut self.player_mut(seat).battlefield;
                let i = board.iter().position(|b| b.id == source).unwrap();
                let mut key = board.remove(i);
                key.set_tapped(true, &mut self.events);
                self.stack
                    .activate(seat, StackItem::DoorKey(seat, room, colors));
                self.leave_battlefield(seat, key, Destination::Graveyard);
            }
            Action::Unlock { room, door } => {
                let body = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .find(|b| b.id == room && b.card.room.is_some())
                    .ok_or("missing controlled Room")?;
                if !body.card.offers_unlock(door) {
                    return Err("door already open");
                }
                let cost = body.card.room.as_ref().unwrap().faces[door as usize].cost;
                let visit = Visit::of(body).ok_or("Room has no identity")?;
                let pay = self
                    .player(seat)
                    .pay_ability(cost, 0, Default::default())
                    .ok_or("cannot pay door mana cost")?;
                self.spend_mana_sources(seat, pay);
                if let Some(target) = visit.find(self)
                    && target.controller == seat
                {
                    self.toggle_door(target, door);
                }
            }
        }
        self.check_losses();
        Ok(())
    }
    pub(crate) fn next_room_action(&self, seat: Seat) -> Option<Action> {
        let p = self.player(seat);
        if !p.seen_room || self.active != seat || !self.main_with_priority() {
            return None;
        }
        let rooms = p
            .battlefield
            .iter()
            .filter(|b| b.card.room.is_some() && b.card.room_designations != 3);
        // Forge's ability comparator considers zero first, then higher mana costs.
        let mut plays = Vec::new();
        for b in rooms.clone() {
            for door in Door::ALL {
                let f = &b.card.room.as_ref().unwrap().faces[door as usize];
                if b.card.offers_unlock(door)
                    && p.pay_ability(f.cost, 0, Default::default()).is_some()
                {
                    plays.push((f.mana_value, Action::Unlock { room: b.id, door }));
                }
            }
        }
        for key in p.battlefield.iter().filter(|b| b.card.room_key.is_some()) {
            if self.room_key_payment(seat, key.id).is_none() {
                continue;
            }
            if let Some(target) = rooms
                .clone()
                .filter(|b| b.permanent_targetable_from(seat, seat, key.card.colors))
                .min_by_key(|b| {
                    let face = &b.card.room.as_ref().unwrap().faces
                        [self.ranked_doors(seat, &b.card)[0] as usize];
                    self.door_rank(seat, face, face.cost.color_profile())
                })
            {
                plays.push((
                    key.card.room_key.as_ref().unwrap().remaining(),
                    Action::Key {
                        source: key.id,
                        target: target.id,
                    },
                ));
            }
        }
        plays
            .into_iter()
            .min_by_key(|(mana, _)| (*mana != 0, std::cmp::Reverse(*mana)))
            .map(|(_, play)| play)
    }
    fn toggle_door(&mut self, target: PermanentRef, door: Door) {
        let Some(body) = self
            .player_mut(target.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id)
        else {
            return;
        };
        let mask = body.card.room_designations;
        body.display_room_doors(mask ^ door.mask(), mask ^ door.mask());
        if mask & door.mask() == 0 {
            self.queue_door_unlock(target, door);
            if mask != 0 {
                self.queue_fully_unlocked(target.controller);
            }
        }
    }
    pub(super) fn queue_door_unlock(&mut self, target: PermanentRef, door: Door) {
        let Some(body) = self.permanent_by_ref(target) else {
            return;
        };
        let Some(r) = body.card.room.clone() else {
            return;
        };
        let seat = target.controller;
        let colors = body.card.colors;
        let edition = body.card.edition;
        let Some(source) = Visit::of(body) else {
            return;
        };
        for ability in &r.faces[door as usize].abilities {
            let Ability::Unlock(effect) = *ability else {
                continue;
            };
            let item = match effect {
                DoorEffect::BounceCreature => {
                    let target = self
                        .room_bounce_target(seat, colors)
                        .and_then(|r| Visit::of(self.permanent_by_ref(r)?));
                    StackItem::DoorTargets(DoorTargets {
                        seat,
                        source,
                        colors,
                        effect: TargetEffect::Bounce,
                        targets: target.into_iter().collect(),
                    })
                }
                DoorEffect::Draw { cards, life } => StackItem::DoorDraw(seat, cards, life),
                DoorEffect::Library(rule) => StackItem::ActivatedSelection(seat, rule),
                DoorEffect::Tokens(token) => StackItem::Tokens(seat, edition, token, 0),
                DoorEffect::Damage(targets, n) => {
                    StackItem::EntryDamage(super::entry_damage::Pending::new(
                        seat,
                        self.permanent_by_ref(target).unwrap(),
                        targets,
                        super::entry_damage::Amount::Fixed(n),
                    ))
                }
                DoorEffect::Counters { maximum, count } => {
                    self.room_counter_trigger(seat, source, colors, maximum, count)
                }
            };
            self.pending_triggers[seat as usize].push(item);
        }
    }
    pub(super) fn room_counter_trigger(
        &self,
        seat: Seat,
        source: Visit,
        colors: u8,
        maximum: u16,
        count: u16,
    ) -> StackItem<'a> {
        let mut bodies: Vec<_> = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.targetable_from(seat, seat, colors))
            .collect();
        bodies.sort_by_key(|b| std::cmp::Reverse(crate::state_evaluator::sacrifice_value(b)));
        StackItem::DoorTargets(DoorTargets {
            seat,
            source,
            colors,
            effect: TargetEffect::Counters { maximum, count },
            targets: bodies
                .into_iter()
                .take(maximum.into())
                .filter_map(Visit::of)
                .collect(),
        })
    }
    pub fn choose_door_targets(&mut self, targets: &[PermanentRef]) -> Result<(), &'static str> {
        let Some(StackItem::DoorTargets(p)) = self.stack.announced() else {
            return Err("expected targeted Room trigger");
        };
        let max = match p.effect {
            TargetEffect::Bounce => 1,
            TargetEffect::Counters { maximum, .. } => maximum,
        };
        if targets.len() > max.into() {
            return Err("too many Room targets");
        }
        let colors = p.source.source_colors(self, p.colors);
        let mut chosen = Vec::new();
        for r in targets {
            let v = self
                .permanent_by_ref(*r)
                .filter(|b| b.targetable_from(p.seat, r.controller, colors))
                .and_then(Visit::of)
                .ok_or("illegal Room target")?;
            if chosen.contains(&v) {
                return Err("duplicate Room target");
            }
            chosen.push(v);
        }
        self.stack.revise_targets(|item| {
            let StackItem::DoorTargets(p) = item else {
                unreachable!()
            };
            p.targets = chosen;
        });
        Ok(())
    }
    pub(super) fn resolve_door_targets(&mut self, p: DoorTargets) {
        let colors = p.source.source_colors(self, p.colors);
        for visit in p.targets {
            if let Some(r) = visit.find(self)
                && self
                    .permanent_by_ref(r)
                    .is_some_and(|b| b.targetable_from(p.seat, r.controller, colors))
            {
                match p.effect {
                    TargetEffect::Bounce => self.remove_target(
                        Target::Creature {
                            controller: r.controller,
                            id: r.id,
                        },
                        Destination::Hand,
                    ),
                    TargetEffect::Counters { count, .. } => {
                        self.put_plus_counters(p.seat, r.controller, r.id, count)
                    }
                }
            }
        }
    }
    pub(super) fn queue_room_end(&mut self, seat: Seat) {
        if !self.is_player_turn(seat) || !self.player(seat).seen_room {
            return;
        }
        let triggers = self.players[seat as usize]
            .battlefield
            .iter()
            .flat_map(|b| {
                b.card.open_room_abilities().filter_map(move |a| {
                    if let Ability::EndDamage(n) = a {
                        Some(StackItem::DamageOpponents(
                            seat,
                            n,
                            super::damage::DamageSource::permanent(seat, b),
                        ))
                    } else {
                        None
                    }
                })
            });
        self.stack.triggers(seat, triggers);
    }
    pub fn resolve_door_choice(&mut self, door: Door) -> Result<(), &'static str> {
        let Some(&StackItem::DoorKey(seat, visit, colors)) = self.stack.last() else {
            return Err("expected lock or unlock ability");
        };
        self.stack.pop();
        self.resolve_door_key(seat, visit, colors, Some(door));
        self.check_losses();
        Ok(())
    }
    pub(super) fn resolve_door_key(
        &mut self,
        seat: Seat,
        visit: Visit,
        colors: u8,
        choice: Option<Door>,
    ) {
        if let Some(target) = visit.find(self)
            && target.controller == seat
            && let Some(b) = self.room_target(seat, target.id, colors)
        {
            let d = choice.unwrap_or_else(|| self.ranked_doors(seat, &b.card)[0]);
            self.toggle_door(target, d);
        }
    }
}
