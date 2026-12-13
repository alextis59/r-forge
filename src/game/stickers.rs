//! Sticker identity, CR 123.3 availability, and sticker changes to an object's characteristics.
mod departure;
use super::{
    Card, Game, InPlay, Keywords, Player, Seat, StackItem, control::Visit, depths::PermanentRef,
};
use crate::sticker::{AttackEffect, Kind, Sheet, Sticker};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Id {
    pub owner: Seat,
    pub sheet: usize,
    pub slot: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Grant {
    EquippedCreature,
    OtherOwned,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Granted<'a> {
    source: super::control::Visit,
    keywords: Vec<Sticker<'a>>,
    traits: Vec<Sticker<'a>>,
}
impl Applied<'_> {
    pub(super) fn time(&self) -> u64 {
        self.timestamp
    }
}
impl<'a> Granted<'a> {
    fn update(&mut self, current: &[Sticker<'a>]) {
        // The pinned StaticAbilityContinuous writes keywords and card traits separately.
        // StaticEffect does not clear these two sticker grants when a list becomes empty.
        if current.iter().any(|s| !s.keywords.is_empty()) {
            self.keywords = current
                .iter()
                .filter(|s| !s.keywords.is_empty())
                .cloned()
                .collect();
        }
        if current.iter().any(|s| {
            s.board.is_some()
                || s.graveyard_exiler.is_some()
                || s.attack_tap.is_some()
                || s.attack.is_some()
                || s.entry.is_some()
                || s.phase.is_some()
                || s.cast_trigger.is_some()
                || s.anthem.is_some()
                || s.heroic.is_some()
                || s.ward.is_some()
                || s.bushido.is_some()
                || s.blocker_pump.is_some()
                || s.pump_for_blockers
                || s.departure.is_some()
                || s.combat_hit.is_some()
                || s.mana.is_some()
        }) {
            self.traits = current
                .iter()
                .filter(|s| s.keywords.is_empty())
                .cloned()
                .collect();
        }
    }
}
pub enum Recipient {
    Battlefield(PermanentRef),
    Graveyard(super::cauldron::GraveyardCard),
}
impl From<PermanentRef> for Recipient {
    fn from(target: PermanentRef) -> Self {
        Self::Battlefield(target)
    }
}
impl From<super::cauldron::GraveyardCard> for Recipient {
    fn from(target: super::cauldron::GraveyardCard) -> Self {
        Self::Graveyard(target)
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Applied<'a> {
    pub id: Id,
    pub sticker: Sticker<'a>,
    pub position: usize,
    timestamp: u64,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OnCard<'a> {
    list: Vec<Applied<'a>>,
    name: Option<String>,
    base_keywords: Keywords,
    base_abilities: Arc<[super::board_ability::Ability<'a>]>,
    base_graveyard_exilers: Arc<[super::graveyard_exiler::Ability<'a>]>,
    base_mana: Vec<crate::mana::PermanentMana>,
    pub(super) stats: Option<(u64, (u16, u16))>,
}

fn add_word(name: &str, word: &str, position: usize) -> String {
    if let Some(i) = name.find("__") {
        let n = name.as_bytes()[i..]
            .iter()
            .take_while(|&&b| b == b'_')
            .count();
        return format!("{}{word}{}", &name[..i], &name[i + n..]);
    }
    let mut parts: Vec<_> = name.split_whitespace().collect();
    parts.insert(position.min(parts.len()), word);
    parts.join(" ")
}
impl<'a> Card<'a> {
    pub fn afflict_magnitude(&self) -> i32 {
        self.afflict_abilities()
            .map(i32::from)
            .fold(0, i32::saturating_add)
    }
    pub fn afflict_abilities(&self) -> impl Iterator<Item = u16> + '_ {
        self.printed_afflict
            .as_deref()
            .unwrap_or_default()
            .iter()
            .copied()
            .chain(self.sticker_abilities().flat_map(|s| s.afflict()))
    }
    pub fn sticker_stats(&self) -> Option<(u16, u16)> {
        self.applied_stickers
            .as_deref()?
            .stats
            .map(|(_, stats)| stats)
    }
    pub fn sticker_graveyard_life(&self) -> Option<u16> {
        self.sticker_abilities()
            .filter_map(|s| s.graveyard_life)
            .min()
    }
    pub fn stickers(&self) -> &[Applied<'a>] {
        self.applied_stickers.as_deref().map_or(&[], |a| &a.list)
    }
    fn physical_ability_stickers(&self) -> impl Iterator<Item = &Sticker<'a>> {
        self.stickers()
            .iter()
            .map(|a| &a.sticker)
            .filter(|s| s.kind == Kind::Ability)
    }
    pub(super) fn sticker_abilities(&self) -> impl Iterator<Item = &Sticker<'a>> {
        self.physical_ability_stickers().chain(
            self.inherited_stickers
                .as_deref()
                .unwrap_or_default()
                .iter(),
        )
    }
    pub(super) fn sticker_name(&self) -> Option<&str> {
        self.applied_stickers.as_deref()?.name.as_deref()
    }
    pub(super) fn clear_stickers(&mut self) {
        if let Some(data) = self.applied_stickers.take() {
            self.keywords = data.base_keywords;
            self.board_abilities = data.base_abilities.clone();
            self.graveyard_exilers = data.base_graveyard_exilers.clone();
            self.additional_mana.clone_from(&data.base_mana);
        }
    }
    pub(super) fn refresh_sticker_name(&mut self) {
        if self.applied_stickers.is_none() {
            return;
        }
        let mut name = None;
        for a in self
            .stickers()
            .iter()
            .filter(|a| a.sticker.kind == Kind::Name)
        {
            name = Some(add_word(
                name.as_deref().unwrap_or(self.unstickered_name()),
                a.sticker.word,
                a.position,
            ));
        }
        let state = self.applied_stickers.as_mut().unwrap();
        Arc::make_mut(state).name = name;
    }
    pub(super) fn attach_sticker(&mut self, applied: &Applied<'a>) {
        let state = self.applied_stickers.get_or_insert_with(|| {
            Arc::new(OnCard {
                list: Vec::new(),
                name: None,
                base_keywords: self.keywords,
                base_abilities: self.board_abilities.clone(),
                base_graveyard_exilers: self.graveyard_exilers.clone(),
                base_mana: self.additional_mana.clone(),
                stats: None,
            })
        });
        let state = Arc::make_mut(state);
        state.list.push(applied.clone());
        let s = &applied.sticker;
        match s.kind {
            Kind::Pt => state.stats = Some((applied.timestamp, s.stats)),
            Kind::Name => self.refresh_sticker_name(),
            Kind::Ability => self.apply_sticker_ability(s),
            Kind::Art => {}
        }
    }
    fn apply_sticker_ability(&mut self, sticker: &Sticker<'a>) {
        if let Some(ability) = &sticker.board {
            self.board_abilities = self
                .board_abilities
                .iter()
                .chain([ability])
                .cloned()
                .collect();
        }
        if let Some(ability) = sticker.graveyard_exiler {
            self.graveyard_exilers = self
                .graveyard_exilers
                .iter()
                .copied()
                .chain([ability])
                .collect();
        }
        if let Some(mana) = sticker.mana {
            self.additional_mana.push(mana);
        }
        for k in sticker
            .keywords
            .split(',')
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            assert!(crate::sticker::afflict_value(k).is_some() || self.keywords.grant_sticker(k));
        }
    }
    /// Rebuild the continuous effects on a new set of underlying characteristics.
    pub(super) fn transfer_physical_modifications(&self, to: &mut Card<'a>) {
        to.perpetual.clone_from(&self.perpetual);
        to.clear_stickers();
        for a in self.stickers() {
            to.attach_sticker(a);
        }
    }
    pub fn sticker_details(&self) -> String {
        if self.stickers().is_empty() {
            return String::new();
        }
        let mut text = String::from("Stickers:");
        for a in self.stickers() {
            text.push_str(&format!(
                "\r\n  {} ({})",
                a.sticker.description(),
                a.sticker.kind.label()
            ));
        }
        text
    }
}
impl<'a> InPlay<'a> {
    /// Rules read directly from the active stickers. Activated abilities, ordinary keywords,
    /// and afflict instances can also be inspected on the card.
    pub fn active_sticker_rule_count(&self) -> usize {
        self.active_ability_stickers()
            .map(Sticker::attached_rule_count)
            .sum()
    }

    pub(crate) fn active_ability_stickers(&self) -> impl Iterator<Item = &Sticker<'a>> {
        self.active_stickers_with_timestamps()
            .map(|(sticker, _)| sticker)
    }

    pub(super) fn active_stickers_with_timestamps(
        &self,
    ) -> impl Iterator<Item = (&Sticker<'a>, u64)> {
        let removed = self.ability_loss_timestamp();
        self.card
            .stickers()
            .iter()
            .filter(move |s| s.sticker.kind == Kind::Ability && s.time() > removed)
            .map(|s| (&s.sticker, s.time()))
            .chain(
                self.card
                    .inherited_stickers
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .map(|s| (s, self.effect_timestamp)),
            )
    }

    pub(super) fn sticker_attack_triggers(
        &self,
        seat: Seat,
        visit: Visit,
    ) -> impl Iterator<Item = StackItem<'a>> + '_ {
        self.active_ability_stickers().filter_map(move |sticker| {
            if let Some(rule) = sticker.attack_tap {
                return Some(StackItem::StickerAttackTap(seat, visit, rule));
            }
            Some(match sticker.attack? {
                AttackEffect::Proliferate => StackItem::Proliferate(seat),
                AttackEffect::Tickets(n) => StackItem::GainTickets(seat, n),
                AttackEffect::Scry(n) => {
                    StackItem::ActivatedSelection(seat, super::LibrarySelection::Scry(n))
                }
                AttackEffect::Tokens(effect) => {
                    StackItem::Tokens(seat, self.card.edition, effect, 0)
                }
                AttackEffect::Bolster(count) => StackItem::Bolster(seat, count),
                AttackEffect::PumpForTypes if self.card.has_type("Brushwagg") => return None,
                AttackEffect::UntapPermanent => StackItem::TargetedPermanents(
                    super::targeted_permanents::Pending::entry_permanent(
                        seat,
                        self,
                        "Permanent",
                        super::EntryPermanentEffect::Untap,
                        1,
                        1,
                    ),
                ),
                effect => StackItem::StickerAttack(seat, visit, effect),
            })
        })
    }
}
impl<'a> Player<'a> {
    pub fn reveal_sticker_sheets(&mut self, mut pool: Vec<Arc<Sheet<'a>>>, seed: u64) {
        crate::duel::Rng::new(seed).shuffle(&mut pool);
        pool.truncate(3);
        self.sticker_sheets = pool;
    }
}
impl<'a> Game<'a> {
    pub(crate) fn preview_sticker_attack(
        &mut self,
        source: PermanentRef,
        effect: AttackEffect<'a>,
        count: usize,
    ) {
        if let Some(visit) = self.permanent_by_ref(source).and_then(Visit::of) {
            for _ in 0..count {
                self.resolve_sticker_attack(source.controller, visit, effect);
            }
        }
    }

    pub(super) fn resolve_sticker_attack(
        &mut self,
        seat: Seat,
        visit: Visit,
        effect: AttackEffect<'a>,
    ) {
        match effect {
            AttackEffect::PumpForTypes => {
                if let Some(target) = visit.find(self)
                    && let Some(body) = self.permanent_by_ref(target)
                    && !body.card.has_type("Brushwagg")
                {
                    let mut types = std::collections::BTreeSet::new();
                    let mut words = body.card.current_types().split_whitespace().peekable();
                    while let Some(word) = words.next() {
                        if word == "Time" && words.peek() == Some(&"Lord") {
                            words.next();
                            types.insert("Time Lord");
                        } else {
                            types.insert(word);
                        }
                    }
                    if body.card.colors_before_reanimation.is_some() {
                        types.insert("Zombie");
                    }
                    self.modify_stats(target, types.len() as i32, 0);
                }
            }
            AttackEffect::BattleCry => {
                for body in self
                    .players
                    .iter_mut()
                    .flat_map(|player| &mut player.battlefield)
                {
                    if body.is_attacking() && Visit::of(body) != Some(visit) {
                        body.until_end_power = body.until_end_power.saturating_add(1);
                    }
                }
            }
            AttackEffect::LifeAndDraw { life, draw } => {
                self.change_life_from_ability(seat, i32::from(life), seat);
                self.draw_cards(seat, draw);
            }
            AttackEffect::Counters(n) => {
                if let Some(source) = visit.find(self) {
                    self.put_plus_counters(seat, source.controller, source.id, n);
                }
            }
            AttackEffect::Pump {
                power,
                toughness,
                all: true,
            } => {
                for body in &mut self.player_mut(seat).battlefield {
                    if body.power_toughness().is_some() {
                        body.until_end_power = body.until_end_power.saturating_add(power);
                        body.until_end_toughness =
                            body.until_end_toughness.saturating_add(toughness);
                    }
                }
            }
            AttackEffect::Pump {
                power,
                toughness,
                all: false,
            } => {
                if let Some(source) = visit.find(self) {
                    self.modify_stats(source, power, toughness);
                }
            }
            _ => unreachable!("ordinary stack item for the sticker effect"),
        }
    }
    fn used_stickers(&self) -> std::collections::HashSet<Id> {
        self.players
            .iter()
            .flat_map(|p| {
                p.battlefield_including_phased()
                    .map(|b| &b.card)
                    .chain(&p.graveyard)
                    .chain(&p.exile)
                    .chain(&p.command_zone)
            })
            .chain(self.stack_cards())
            .flat_map(|c| c.stickers().iter().map(|a| a.id))
            .collect()
    }
    pub fn available_stickers(&self, owner: Seat, tickets: u16) -> Vec<(Id, Sticker<'a>)> {
        if self.player(owner).sticker_sheets.is_empty() {
            return Vec::new();
        }
        let used = self.used_stickers();
        let mut out = Vec::new();
        for (i, sheet) in self.player(owner).sticker_sheets.iter().enumerate() {
            for (slot, s) in sheet.stickers.iter().enumerate() {
                let id = Id {
                    owner,
                    sheet: i,
                    slot,
                };
                if s.tickets <= tickets && !used.contains(&id) {
                    out.push((id, s.clone()));
                }
            }
        }
        out
    }
    pub fn sheet_details(&self, owner: Seat, sheet_id: usize) -> Option<String> {
        let sheet = self.player(owner).sticker_sheets.get(sheet_id)?;
        let used = self.used_stickers();
        let mut text = String::from("Stickers on this sheet:");
        for (slot, s) in sheet.stickers.iter().enumerate() {
            text.push_str("\r\n  ");
            text.push_str(&s.description());
            if s.tickets > 0 {
                text.push_str(&format!(" ({})", "{TK}".repeat(s.tickets as usize)));
            }
            if used.contains(&Id {
                owner,
                sheet: sheet_id,
                slot,
            }) {
                text.push_str(" - used");
            }
        }
        Some(text)
    }
    pub fn place_sticker(
        &mut self,
        actor: Seat,
        id: Id,
        target: impl Into<Recipient>,
        position: usize,
        free: bool,
    ) -> Result<(), &'static str> {
        self.attach_sticker_to(actor, id, target.into(), position, free)?;
        self.check_losses();
        Ok(())
    }
    fn attach_sticker_to(
        &mut self,
        actor: Seat,
        id: Id,
        target: Recipient,
        position: usize,
        free: bool,
    ) -> Result<(), &'static str> {
        let budget = if free {
            u16::MAX
        } else {
            self.player(actor).tickets
        };
        let (_, sticker) = self
            .available_stickers(actor, budget)
            .into_iter()
            .find(|(i, _)| *i == id)
            .ok_or("sticker unavailable")?;
        if !sticker.supported() {
            return Err("unsupported sticker ability");
        }
        let applied = Applied {
            id,
            sticker,
            position,
            timestamp: self.last_effect_timestamp + 1,
        };
        match target {
            Recipient::Battlefield(target) => {
                let player = self.player_mut(target.controller);
                let b = player
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == target.id)
                    .ok_or("sticker recipient missing")?;
                if b.card.owner.unwrap_or(target.controller) != actor {
                    return Err("sticker recipient has a different owner");
                }
                b.card.attach_sticker(&applied);
                // Retain physical stickers when continuous effects are recalculated.
                for underlying in b
                    .before_land_type
                    .as_deref_mut()
                    .into_iter()
                    .chain(b.before_ability_grants.as_deref_mut())
                {
                    underlying.attach_sticker(&applied);
                }
                player.seen_board_abilities |= applied.sticker.board.is_some();
                player.seen_graveyard_exiler |= applied.sticker.graveyard_exiler.is_some();
                player.seen_ward |= applied.sticker.ward.is_some();
                player.seen_target_triggers |= applied.sticker.heroic.is_some();
                player.seen_phase_trigger |= applied.sticker.phase.is_some();
                player.seen_spell_copy_trigger |= applied
                    .sticker
                    .cast_trigger
                    .is_some_and(super::CastTrigger::observes_copies);
                player.has_anthem_source |= applied.sticker.anthem.is_some();
                player.seen_batch_entry_trigger |= applied
                    .sticker
                    .entry
                    .as_deref()
                    .is_some_and(|trigger| trigger.group);
            }
            Recipient::Graveyard(target) => {
                if target.owner != actor {
                    return Err("sticker recipient has a different owner");
                }
                self.player_mut(actor)
                    .graveyard
                    .iter_mut()
                    .find(|c| c.graveyard_id == Some(target.id))
                    .ok_or("sticker recipient missing")?
                    .attach_sticker(&applied);
            }
        }
        self.last_effect_timestamp = applied.timestamp;
        if !free {
            self.player_mut(actor).tickets -= applied.sticker.tickets;
        }
        if applied.sticker.kind == Kind::Ability
            && let Recipient::Battlefield(target) = target
            && let Some(body) = self.permanent_by_ref(target)
            && body.card.has_type("Creature")
            && let Some(visit) = super::control::Visit::of(body)
        {
            self.pending_triggers[actor as usize].extend(
                self.players[actor as usize]
                    .battlefield
                    .iter()
                    .filter(|host| !host.card.intrinsic_abilities_removed)
                    .filter_map(|host| host.card.counters_on_ability_sticker)
                    .map(|count| super::StackItem::PutStatCounters {
                        controller: actor,
                        source: visit,
                        counter: super::StatCounter::Plus,
                        count,
                        optional: false,
                    }),
            );
        }
        Ok(())
    }
}

impl<'a> Game<'a> {
    pub(super) fn refresh_sticker_grants(&mut self) {
        let mut grants = Vec::new();
        for controller in [Seat::One, Seat::Two] {
            for b in &self.player(controller).battlefield {
                let Some(rule) = b.card.sticker_grant else {
                    continue;
                };
                let Some(source) = super::control::Visit::of(b) else {
                    continue;
                };
                let mut current = Vec::new();
                let recipient = match rule {
                    Grant::EquippedCreature => {
                        let Some(target) = b.equipment_target(controller) else {
                            continue;
                        };
                        if !self.permanent_by_ref(target).is_some_and(|c| {
                            c.power_toughness().is_some()
                                && !c
                                    .keywords()
                                    .protects_against(super::protection::Source::permanent(&b.card))
                        }) {
                            continue;
                        }
                        current.extend(b.card.physical_ability_stickers().cloned());
                        target
                    }
                    Grant::OtherOwned => {
                        for seat in [controller, controller.opponent()] {
                            for donor in &self.player(seat).battlefield {
                                if (seat != controller || donor.id != b.id)
                                    && donor.card.owner.unwrap_or(seat) == controller
                                {
                                    current.extend(donor.card.physical_ability_stickers().cloned());
                                }
                            }
                        }
                        for card in &self.player(controller).graveyard {
                            current.extend(card.physical_ability_stickers().cloned());
                        }
                        PermanentRef {
                            controller,
                            id: b.id,
                        }
                    }
                };
                if !current.is_empty() {
                    grants.push((source, recipient, current));
                }
            }
        }
        for (source, target, current) in grants {
            let b = self
                .player_mut(target.controller)
                .battlefield
                .iter_mut()
                .find(|b| b.id == target.id)
                .expect("current recipient");
            let previous = Arc::make_mut(b.sticker_grants.get_or_insert_with(Default::default));
            let i = previous
                .iter()
                .position(|g| g.source == source)
                .unwrap_or_else(|| {
                    previous.push(Granted {
                        source,
                        keywords: Vec::new(),
                        traits: Vec::new(),
                    });
                    previous.len() - 1
                });
            previous[i].update(&current);
        }
        for player in &mut self.players {
            for b in &mut player.battlefield {
                let Some(grants) = &b.sticker_grants else {
                    continue;
                };
                let inherited: Arc<[_]> = grants
                    .iter()
                    .flat_map(|g| g.keywords.iter().chain(&g.traits))
                    .cloned()
                    .collect();
                if inherited.is_empty() {
                    continue;
                }
                b.before_ability_grants
                    .get_or_insert_with(|| Box::new(b.card.clone()));
                for sticker in inherited.iter() {
                    b.card.apply_sticker_ability(sticker);
                    player.seen_graveyard_exiler |= sticker.graveyard_exiler.is_some();
                    player.seen_ward |= sticker.ward.is_some();
                    player.seen_target_triggers |= sticker.heroic.is_some();
                    player.seen_phase_trigger |= sticker.phase.is_some();
                    player.seen_spell_copy_trigger |= sticker
                        .cast_trigger
                        .is_some_and(super::CastTrigger::observes_copies);
                    player.has_anthem_source |= sticker.anthem.is_some();
                    player.seen_batch_entry_trigger |= sticker
                        .entry
                        .as_deref()
                        .is_some_and(|trigger| trigger.group);
                }
                b.card.inherited_stickers = Some(inherited);
                player.seen_board_abilities |= !b.card.board_abilities.is_empty();
                player.has_ability_grants = true;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choices {
    Source,
    Nonland,
    Creature,
    CreatureEnteredThisTurn,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Put {
    pub choices: Choices,
    pub kind: Option<Kind>,
    pub optional: bool,
    pub no_ticket_cost: bool,
    pub max_tickets: Option<u16>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entry {
    pub tickets: u16,
    pub put: Put,
    pub max_tickets_from_x: bool,
    pub follow_up: FollowUp,
    pub optional_trigger: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FollowUp {
    None,
    Repeat,
    VowelMana(u8),
    VowelLife,
    VowelCounters,
    VowelDig,
    ShrinkForVowels { power: i16, toughness: i16 },
    EnchantedCreatureFights,
    ReanimateWithAura,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placement {
    pub id: Id,
    pub target: PermanentRef,
    pub position: usize,
}
impl Put {
    fn accepts_target(
        self,
        body: &super::InPlay,
        controller: Seat,
        actor: Seat,
        source: Option<PermanentRef>,
        turn: u32,
    ) -> bool {
        body.card.owner.unwrap_or(controller) == actor
            && match self.choices {
                Choices::Nonland => !body.card.is_land(),
                Choices::Creature => body.card.has_type("Creature"),
                Choices::CreatureEnteredThisTurn => {
                    body.card.has_type("Creature") && body.entered_on_turn == turn
                }
                Choices::Source => {
                    Some(PermanentRef {
                        controller,
                        id: body.id,
                    }) == source
                }
            }
    }
}

impl Game<'_> {
    pub fn choose_sticker(&self, actor: Seat, put: Put) -> Option<(Id, PermanentRef)> {
        self.choose_sticker_for(actor, put, None)
    }
    fn choose_sticker_for(
        &self,
        actor: Seat,
        put: Put,
        source: Option<PermanentRef>,
    ) -> Option<(Id, PermanentRef)> {
        let tickets = if put.no_ticket_cost {
            u16::MAX
        } else {
            self.player(actor).tickets
        };
        let available =
            self.available_stickers(actor, tickets.min(put.max_tickets.unwrap_or(u16::MAX)));
        let mut best = None;
        for controller in
            std::iter::once(actor).chain(self.seats().iter().copied().filter(|&seat| seat != actor))
        {
            for b in &self.player(controller).battlefield {
                if !put.accepts_target(b, controller, actor, source, self.turn) {
                    continue;
                }
                let creature = b.power_toughness().is_some();
                let value = crate::state_evaluator::creature(b)
                    .unwrap_or_else(|| i64::from(b.card.printed_mana_value()));
                for (id, s) in &available {
                    if put.kind.is_some_and(|k| k != s.kind) {
                        continue;
                    }
                    let score = match s.kind {
                        Kind::Name => {
                            5 + s.vowels()
                                + if b.card.display_name().contains("__") {
                                    5
                                } else {
                                    0
                                }
                        }
                        Kind::Art => 5,
                        Kind::Ability => {
                            if creature {
                                30
                            } else {
                                4
                            }
                        }
                        Kind::Pt => {
                            if let Some((p, t)) = b.base_power_toughness() {
                                (i32::from(s.stats.0) - p) * 15 + (i32::from(s.stats.1) - t) * 10
                            } else {
                                0
                            }
                        }
                    } - if put.no_ticket_cost {
                        0
                    } else {
                        2 * i32::from(s.tickets)
                    };
                    let rank = (score, creature, b.card.stickers().is_empty(), value);
                    if (!put.optional || score > 0)
                        && best.as_ref().is_none_or(|(prior, _, _)| rank > *prior)
                    {
                        best = Some((
                            rank,
                            *id,
                            PermanentRef {
                                controller,
                                id: b.id,
                            },
                        ));
                    }
                }
            }
        }
        best.map(|(_, id, target)| (id, target))
    }
    pub fn resolve_put_sticker(&mut self, actor: Seat, put: Put) -> Result<(), &'static str> {
        if let Some((id, target)) = self.choose_sticker(actor, put) {
            self.place_sticker(actor, id, target, 0, put.no_ticket_cost)?;
        }
        Ok(())
    }
}

impl Keywords {
    pub(crate) fn grant_sticker(&mut self, k: &str) -> bool {
        match k {
            "Flying" => self.flying = true,
            "Lifelink" => self.lifelink = true,
            "Deathtouch" => self.deathtouch = true,
            "Haste" => self.haste = true,
            "Menace" => self.menace = true,
            "Persist" => self.persist = true,
            "Undying" => self.undying = true,
            "Exalted" => self.exalted += 1,
            "Battle cry" => self.battle_cry = self.battle_cry.saturating_add(1),
            "Mentor" => self.mentor = self.mentor.saturating_add(1),
            "Provoke" => self.provoke = self.provoke.saturating_add(1),
            "CARDNAME must be blocked if able." => {
                self.must_be_blocked = self.must_be_blocked.saturating_add(1);
            }
            "Prowess" => self.prowess = self.prowess.saturating_add(1),
            "Shadow" => self.shadow = true,
            "Trample" => self.trample = true,
            "Hexproof" => self.hexproof = true,
            "Reach" => self.reach = true,
            "Vigilance" => self.vigilance = true,
            "Infect" => self.infect = true,
            "Skulk" => self.skulk = true,
            "First Strike" => self.first_strike = true,
            "Double Strike" => self.double_strike = true,
            "Indestructible" => self.indestructible = true,
            protection if protection.starts_with("Protection:") => {
                let Some(quality) = super::protection::quality(protection) else {
                    return false;
                };
                self.protection_qualities |= quality;
            }
            _ => return false,
        }
        true
    }
}

impl Card<'_> {
    /// Count the first ASCII letter of each printed name sticker. Multiword stickers count once.
    pub fn sticker_initials(&self) -> [u16; 26] {
        let mut counts = [0u16; 26];
        for a in self
            .stickers()
            .iter()
            .filter(|a| a.sticker.kind == Kind::Name)
        {
            if let Some(b) = a.sticker.word.bytes().find(u8::is_ascii_alphabetic) {
                let n = &mut counts[usize::from(b.to_ascii_uppercase() - b'A')];
                *n = n.saturating_add(1);
            }
        }
        counts
    }
}
impl Game<'_> {
    /// Specify every placement, including each optional decline, and any subsequent library choice.
    pub fn resolve_sticker_entry(
        &mut self,
        placements: &[Option<Placement>],
        library: Option<&super::LibraryChoice>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(super::StackItem::TicketSticker(..))) {
            return Err("expected a sticker placement ability");
        }
        let mut copy = self.clone();
        copy.resolve_top_choices(
            super::ResolutionChoice::StickerEntry(placements, library),
            None,
        )?;
        self.commit_game_copy(copy);
        Ok(())
    }
    /// Resolve the optional sticker and select a creature card in the controller's graveyard.
    /// With no graveyard card specified, choose one if possible.
    pub fn resolve_sticker_reanimation(
        &mut self,
        sticker: Option<Placement>,
        creature: Option<u64>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(super::StackItem::TicketSticker(_, _, rule))
            if rule.follow_up == FollowUp::ReanimateWithAura)
        {
            return Err("expected a sticker reanimation trigger");
        }
        let mut copy = self.clone();
        copy.resolve_top_choices(
            super::ResolutionChoice::StickerReanimation(sticker, creature),
            None,
        )?;
        self.commit_game_copy(copy);
        Ok(())
    }

    pub(super) fn apply_sticker_entry(
        &mut self,
        actor: Seat,
        visit: super::control::Visit,
        rule: Entry,
        selection: super::ResolutionChoice,
    ) -> Result<(), &'static str> {
        let (choices, library) = match selection {
            super::ResolutionChoice::StickerEntry(p, l) => (Some(p), l),
            _ => (None, None),
        };
        let (sticker, creature) = match selection {
            super::ResolutionChoice::StickerReanimation(sticker, creature) => {
                (Some(sticker), creature)
            }
            _ => (None, None),
        };
        let repetitions = if rule.follow_up == FollowUp::Repeat {
            2
        } else {
            1
        };
        if choices.is_some_and(|p| p.len() != repetitions)
            || (library.is_some() && rule.follow_up != FollowUp::VowelDig)
        {
            return Err("invalid sticker entry choices");
        }
        // DigAi checks the drawback of an optional trigger before committing to the sticker.
        if choices.is_none() && rule.optional_trigger && rule.follow_up == FollowUp::VowelDig {
            let before_second_main = !matches!(self.phase, super::Phase::Main2 | super::Phase::End);
            let wants_source = visit
                .find(self)
                .and_then(|r| self.permanent_by_ref(r))
                .is_some_and(|b| self.source_wanted_before_combat(actor, &b.card));
            if self.player(actor).library.is_empty() || (before_second_main && !wants_source) {
                return Ok(());
            }
        }
        if rule.tickets > 0 {
            self.gain_tickets(actor, rule.tickets);
        }
        let mut placed = None;
        for i in 0..repetitions {
            let source = visit.find(self);
            if source.is_some() || rule.follow_up != FollowUp::ReanimateWithAura {
                placed = self.apply_sticker_placement(
                    actor,
                    rule.put,
                    source,
                    sticker.or_else(|| choices.map(|c| c[i])),
                )?;
            }
        }
        let vowels = placed.unwrap_or(0);
        match rule.follow_up {
            FollowUp::None | FollowUp::Repeat => {}
            FollowUp::VowelMana(color) => self
                .player_mut(actor)
                .mana_pool
                .extend(std::iter::repeat_n(u16::from(color), usize::from(vowels))),
            FollowUp::VowelLife => self.change_life_from_ability(actor, i32::from(vowels), actor),
            FollowUp::VowelCounters => {
                if let Some(r) = visit.find(self) {
                    self.put_plus_counters(actor, r.controller, r.id, vowels);
                }
            }
            FollowUp::VowelDig => self.select_library(
                actor,
                super::LibrarySelection::Dig {
                    look: usize::from(vowels),
                    take: 1,
                    graveyard: false,
                },
                library,
            )?,
            FollowUp::ShrinkForVowels { power, toughness } if placed.is_some() => {
                self.queue_sticker_trigger(
                    actor,
                    visit,
                    "Creature",
                    super::EntryPermanentEffect::AdjustStats { power, toughness },
                    vowels,
                );
            }
            FollowUp::EnchantedCreatureFights if placed.is_some() => {
                self.queue_sticker_trigger(
                    actor,
                    visit,
                    "Creature.YouDontCtrl",
                    super::EntryPermanentEffect::FightEnchanted,
                    1,
                );
            }
            FollowUp::ShrinkForVowels { .. } | FollowUp::EnchantedCreatureFights => {}
            FollowUp::ReanimateWithAura => {
                self.apply_sticker_reanimation(actor, visit, creature)?
            }
        }
        Ok(())
    }

    fn queue_sticker_trigger(
        &mut self,
        caster: Seat,
        visit: super::control::Visit,
        filter: &'static str,
        effect: super::EntryPermanentEffect,
        maximum: u16,
    ) {
        if let Some(host) = visit.find(self).and_then(|r| self.permanent_by_ref(r)) {
            let pending = super::targeted_permanents::Pending::entry_permanent(
                caster, host, filter, effect, 0, maximum,
            );
            self.pending_triggers[caster as usize]
                .push(super::StackItem::TargetedPermanents(pending));
        }
    }

    pub(super) fn apply_sticker_placement(
        &mut self,
        actor: Seat,
        put: Put,
        source: Option<PermanentRef>,
        explicit: Option<Option<Placement>>,
    ) -> Result<Option<u16>, &'static str> {
        let chosen = if let Some(placement) = explicit {
            placement
        } else {
            self.choose_sticker_for(actor, put, source)
                .map(|(id, target)| Placement {
                    id,
                    target,
                    position: 0,
                })
        };
        let Some(chosen) = chosen else {
            if explicit.is_some()
                && !put.optional
                && self.choose_sticker_for(actor, put, source).is_some()
            {
                return Err("mandatory sticker placement");
            }
            return Ok(None);
        };
        let sticker = self
            .player(actor)
            .sticker_sheets
            .get(chosen.id.sheet)
            .and_then(|s| s.stickers.get(chosen.id.slot))
            .ok_or("missing sticker slot")?;
        if !self.permanent_by_ref(chosen.target).is_some_and(|b| {
            put.accepts_target(b, chosen.target.controller, actor, source, self.turn)
        }) || put.kind.is_some_and(|k| k != sticker.kind)
            || put.max_tickets.is_some_and(|limit| sticker.tickets > limit)
        {
            return Err("illegal sticker placement");
        }
        let vowels = sticker.vowels() as u16;
        self.attach_sticker_to(
            actor,
            chosen.id,
            chosen.target.into(),
            chosen.position,
            put.no_ticket_cost,
        )?;
        Ok(Some(vowels))
    }

    pub fn resolve_sticker_spell(&mut self, chosen: Option<Placement>) -> Result<(), &'static str> {
        let Some(super::StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a spell that places a sticker");
        };
        let places_sticker = spell.card.choice_spec().is_some_and(|spec| {
            spec.modes
                .iter()
                .flat_map(|m| &m.actions)
                .any(|action| matches!(action, super::modal::ModeAction::TicketSticker(..)))
        });
        if !places_sticker {
            return Err("expected a spell that places a sticker");
        }
        self.resolve_modal_sticker(chosen)
    }

    pub fn resolve_triggered_sticker(
        &mut self,
        chosen: Option<Placement>,
    ) -> Result<(), &'static str> {
        let Some(super::StackItem::TriggeredModes(trigger)) = self.stack.last() else {
            return Err("expected a modal trigger that places a sticker");
        };
        let places_sticker = trigger.choices.iter().flatten().any(|mode| {
            trigger.spec.modes[mode.index]
                .actions
                .iter()
                .any(|a| matches!(a, super::modal::ModeAction::TicketSticker(..)))
        });
        if !places_sticker {
            return Err("expected a selected mode that places a sticker");
        }
        self.resolve_modal_sticker(chosen)
    }

    fn resolve_modal_sticker(&mut self, chosen: Option<Placement>) -> Result<(), &'static str> {
        let mut copy = self.clone();
        copy.resolve_top_choices(super::ResolutionChoice::SpellSticker(chosen), None)?;
        self.commit_game_copy(copy);
        Ok(())
    }
    pub fn resolve_sticker_letter(&mut self, letter: char) -> Result<(), &'static str> {
        if !letter.is_ascii_alphabetic()
            || !matches!(
                self.stack.last(),
                Some(super::StackItem::StickerAttackLetter(_))
            )
        {
            return Err("expected an English letter for the attack trigger");
        }
        self.resolve_top_choices(
            super::ResolutionChoice::StickerLetter(letter.to_ascii_uppercase() as u8 - b'A'),
            None,
        )
    }
    pub(super) fn apply_sticker_letter(
        &mut self,
        visit: super::control::Visit,
        selection: super::ResolutionChoice,
    ) {
        let Some(r) = visit.find(self) else {
            return;
        };
        let b = self
            .player_mut(r.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == r.id)
            .unwrap();
        let counts = b.card.sticker_initials();
        let letter = if let super::ResolutionChoice::StickerLetter(idx) = selection {
            idx
        } else {
            // Forge's controller breaks ties using the first letter in alphabetical order.
            (0..26u8)
                .min_by_key(|&idx| std::cmp::Reverse(counts[usize::from(idx)]))
                .unwrap()
        };
        b.chosen_letter = Some(char::from(b'A' + letter));
        let amount = counts[usize::from(letter)];
        b.until_end_power = b.until_end_power.saturating_add(i32::from(amount));
        b.until_end_toughness = b.until_end_toughness.saturating_add(i32::from(amount));
    }
}

impl Game<'_> {
    pub fn resolve_sticker_stats(&mut self, accept: bool) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(super::StackItem::SetStickerStats(..))
        ) {
            return Err("expected a combat sticker trigger");
        }
        self.resolve_top_choices(super::ResolutionChoice::SetStickerStats(accept), None)
    }

    pub(super) fn apply_sticker_stats(
        &mut self,
        controller: Seat,
        visit: super::control::Visit,
        choice: super::ResolutionChoice,
    ) {
        let Some(target) = visit.find(self) else {
            return;
        };
        if matches!(choice, super::ResolutionChoice::SetStickerStats(false)) {
            return;
        }
        // Every P/T sticker counts, even when a newer one sets the same permanent's base stats.
        let stats = self
            .player(controller)
            .battlefield
            .iter()
            .flat_map(|b| b.card.stickers())
            .filter(|s| s.sticker.kind == Kind::Pt)
            .fold((0i32, 0i32), |(p, t), s| {
                (
                    p.saturating_add(i32::from(s.sticker.stats.0)),
                    t.saturating_add(i32::from(s.sticker.stats.1)),
                )
            });
        let setting = (self.last_effect_timestamp + 1, stats);
        let host = self.players[target.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id)
            .unwrap();
        if !matches!(choice, super::ResolutionChoice::SetStickerStats(true))
            && target.controller == controller
            && host.power_toughness().is_some()
        {
            let mut projected = host.clone();
            projected.fixed_base_stats = Some(setting);
            if crate::state_evaluator::creature(&projected)
                <= crate::state_evaluator::creature(host)
            {
                return;
            }
        }
        self.last_effect_timestamp = setting.0;
        host.fixed_base_stats = Some(setting);
    }
}
