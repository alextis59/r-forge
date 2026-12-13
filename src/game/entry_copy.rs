//! Replacement choices use the battlefield immediately before the event and copy layer-one values.
use super::{
    Card, Effect, Game, InPlay, Player, ResolutionChoice, Seat, StackItem, Target,
    control::Visit,
    counters::{Counters, EntryOrigin},
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyEntryRule<'a> {
    #[default]
    Creature,
    CreatureWithPaidXCounters,
    NonlegendaryControlledCreatureOrWalker,
    Battlefield {
        choices: &'a str,
        added_types: Option<&'a str>,
    },
}

impl CopyEntryRule<'_> {
    fn accepts(
        self,
        game: &Game,
        caster: Seat,
        controller: Seat,
        body: &InPlay,
        card: &Card,
    ) -> bool {
        match self {
            Self::Creature | Self::CreatureWithPaidXCounters => body.card.has_type("Creature"),
            Self::NonlegendaryControlledCreatureOrWalker => {
                caster == controller && (body.card.has_type("Creature") || body.is_planeswalker())
            }
            Self::Battlefield { choices, .. } => super::validity::battlefield_matches_in_game(
                game,
                body,
                choices,
                controller,
                caster,
                Visit::from_card(card),
            ),
        }
    }

    fn apply(self, copy: &mut Card, x_paid: u16) -> CopyEntryCounters {
        match self {
            Self::CreatureWithPaidXCounters => return CopyEntryCounters::Plus(x_paid),
            Self::NonlegendaryControlledCreatureOrWalker => {
                copy.remove_legendary();
                return CopyEntryCounters::CreatureOrWalker;
            }
            Self::Battlefield {
                added_types: Some(types),
                ..
            } => copy.add_copiable_types(types),
            _ => {}
        }
        CopyEntryCounters::None
    }
}

#[derive(Clone, Copy, Default)]
pub(super) enum CopyEntryCounters {
    #[default]
    None,
    Plus(u16),
    CreatureOrWalker,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct UpkeepCopy {
    controller: Seat,
    source: Visit,
    pub(super) target: Visit,
    colors: u8,
}

#[derive(Clone)]
pub(super) struct Entry<'a> {
    turn: u32,
    from_graveyard: bool,
    cast_from_graveyard: bool,
    pub card: Card<'a>,
    pub(super) enchanted: Option<PermanentRef>,
    pub(super) enchanted_player: Option<Seat>,
    pub(super) enchanted_graveyard: Option<super::cauldron::GraveyardCard>,
    copy_origin_to_exile: Option<super::cauldron::GraveyardCard>,
    pub(super) original: Option<Box<Card<'a>>>,
    choice_kind: Option<super::cast_restriction::ChoiceKind>,
    pub(super) chosen: Option<super::cast_restriction::Chosen>,
    pub(super) counters: Counters,
    pub(super) riot_haste: bool,
    pub(super) mana_haste: Option<(crate::mana::HasteDuration, u64)>,
    pub(super) copy_counters: CopyEntryCounters,
    pub(super) tapped: bool,
    pub(super) tapped_by_effect: bool,
    pub(super) tap_on_entry: Option<super::TapOnEntry<'a>>,
}
impl<'a> Player<'a> {
    pub(super) fn enter_prepared(&mut self, entry: Entry<'a>) {
        let choice = entry
            .choice_kind
            .and_then(|kind| self.take_entry_choice(kind))
            .or(entry.chosen);
        self.enter(entry.card, true, entry.counters, entry.turn);
        let body = self.battlefield.last_mut().unwrap();
        body.entered_from_graveyard = entry.from_graveyard;
        body.entered_by_graveyard_cast = entry.cast_from_graveyard;
        body.riot_haste = entry.riot_haste;
        match entry.mana_haste {
            Some((crate::mana::HasteDuration::UntilCleanup, timestamp)) => {
                body.grant_until_cleanup(super::ability_loss::TemporaryKeyword::Haste, timestamp)
            }
            Some((crate::mana::HasteDuration::UntilLeaves, timestamp)) => {
                body.mana_haste_until_leaves = timestamp;
            }
            None => {}
        }
        body.enchanted = entry.enchanted;
        body.enchanted_player = entry.enchanted_player;
        body.enchanted_graveyard = entry.enchanted_graveyard;
        body.copy_origin_to_exile = entry.copy_origin_to_exile;
        body.tapped = entry.tapped;
        body.set_entry_choice(choice);
        body.printed_before_copy = entry.original;
    }
}

impl<'a> InPlay<'a> {
    pub fn is_cloned(&self) -> bool {
        self.printed_before_copy.is_some() || self.before_temporary_copy.is_some()
    }

    /// The physical card keeps its own faces beneath battlefield copy effects.
    pub fn physical_card(&self) -> &Card<'a> {
        self.printed_before_copy
            .as_deref()
            .or(self.before_temporary_copy.as_deref())
            .unwrap_or_else(|| self.copyable_card())
    }

    pub fn can_transform(&self) -> bool {
        !self.card.face_down && self.physical_card().transform_destination_is_permanent()
    }

    pub(super) fn expire_creature_copy(
        &mut self,
        land_effects: &[super::land_types::LandTypeEffect],
        animation_stamps: super::land_types::AnimationStamps,
    ) -> bool {
        let Some(original) = self.before_temporary_copy.take() else {
            return false;
        };
        self.undo_land_type();
        let mut original = *original;
        self.card.transfer_physical_modifications(&mut original);
        self.card = original;
        self.summoning_sick = self.entered_since_untap && self.card.has_type("Creature");
        self.apply_land_types(land_effects, animation_stamps);
        true
    }

    pub(super) fn copiable_characteristics(&self) -> Card<'a> {
        let mut copy = self.copyable_card().copy_characteristics();
        if let Some(colors) = copy.colors_before_reanimation.take() {
            copy.colors = colors;
        }
        copy
    }

    fn copy_for(&self, recipient: &Card<'a>) -> Card<'a> {
        let mut copy = self.copiable_characteristics();
        copy.transforming = None;
        copy.for_recipient(recipient)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraveyardCopy<'a> {
    pub name: &'a str,
    pub types: &'a str,
    pub power: u16,
    pub toughness: u16,
}

impl<'a> Card<'a> {
    pub(super) fn for_recipient(mut self, recipient: &Card<'a>) -> Self {
        if recipient.colors_before_reanimation.is_some() {
            self.colors_before_reanimation = Some(self.colors);
            self.colors |= 4;
        }
        self.game_id = recipient.game_id;
        self.zone_changes = recipient.zone_changes;
        self.owner = recipient.owner;
        self.is_token = recipient.is_token;
        self.commander = recipient.commander;
        self.cast_with_suspend_haste = recipient.cast_with_suspend_haste;
        self.escaped = recipient.escaped;
        self.x_paid = recipient.x_paid;
        self.cast_mana = recipient.cast_mana;
        self.exiled_by = recipient.exiled_by;
        self.times_kicked = recipient.times_kicked;
        self.second_kicker_paid = recipient.second_kicker_paid;
        recipient.transfer_physical_modifications(&mut self);
        self
    }
}

impl<'a> Game<'a> {
    pub fn resolve_graveyard_clone(
        &mut self,
        choice: Option<super::cauldron::GraveyardCard>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected graveyard copy spell");
        };
        if spell.card.graveyard_copy.is_none()
            || choice.is_some_and(|host| self.graveyard_creature(host).is_none())
        {
            return Err("invalid graveyard copy choice");
        }
        self.resolve_top_choices(ResolutionChoice::CopyGraveyard(choice), None)
    }

    fn choose_graveyard_copy(&self, caster: Seat) -> Option<super::cauldron::GraveyardCard> {
        let choices = [caster, caster.opponent()]
            .into_iter()
            .flat_map(|owner| self.player(owner).graveyard.iter().map(move |c| (owner, c)))
            .filter(|(_, c)| c.has_type("Creature"));
        let preferred = self
            .player(caster)
            .library_cut_clone_choice(choices.clone().map(|(_, c)| c));
        let (owner, c) = if let Some(preferred) = preferred {
            choices.clone().find(|(_, c)| std::ptr::eq(*c, preferred))?
        } else {
            choices.max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))?
        };
        Some(super::cauldron::GraveyardCard {
            owner,
            id: c.graveyard_id?,
        })
    }
    fn copy_source(&self, r: PermanentRef) -> Option<&InPlay<'a>> {
        self.player(r.controller)
            .battlefield
            .iter()
            .find(|b| b.id == r.id && b.card.has_type("Creature"))
    }
    /// Choose the object to copy. Entry replacements allow the player to decline.
    pub fn resolve_clone(&mut self, source: Option<PermanentRef>) -> Result<(), &'static str> {
        self.resolve_clone_choice(source, None)
    }

    /// Choose a copy and the object or player it will enchant as it enters.
    pub fn resolve_clone_attached(
        &mut self,
        source: PermanentRef,
        attachment: Target,
    ) -> Result<(), &'static str> {
        self.resolve_clone_choice(Some(source), Some(attachment))
    }

    fn resolve_clone_choice(
        &mut self,
        source: Option<PermanentRef>,
        attachment: Option<Target>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a spell that copies a permanent");
        };
        if spell
            .card
            .spell
            .contains(&Effect::CopyChosenCreatureUntilCleanup)
        {
            if attachment.is_some() {
                return Err("a temporary copy does not enter the battlefield");
            }
            if self.valid_target(spell.caster, &spell.card, spell.target) {
                let eligible = self
                    .players
                    .iter()
                    .flat_map(|p| &p.battlefield)
                    .any(|b| b.card.has_type("Creature") && !b.card.legendary);
                if source.is_some_and(|r| self.copy_source(r).is_none_or(|b| b.card.legendary))
                    || eligible && source.is_none()
                {
                    return Err("choose a nonlegendary creature on the battlefield");
                }
            }
        } else if !spell.card.copy_creature_on_entry {
            return Err("expected a spell that copies a permanent");
        } else if let Some(r) = source {
            let rule = spell.card.copy_entry_rule;
            let body = self
                .entry_copy_source(spell.caster, &spell.card, r)
                .ok_or("choose a permanent allowed by the copy replacement")?;
            if let Some(attachment) = attachment {
                let mut copy = body.copy_for(&spell.card);
                rule.apply(&mut copy, spell.card.x_paid);
                if !self.aura_subject_legal(spell.caster, &copy, attachment, false) {
                    return Err("the copy cannot enchant the chosen object or player");
                }
            }
        }
        self.resolve_top_choices(ResolutionChoice::CopyPermanent { source, attachment }, None)
    }

    fn entry_copy_source(
        &self,
        caster: Seat,
        card: &Card,
        source: PermanentRef,
    ) -> Option<&InPlay<'a>> {
        self.seats().contains(&source.controller).then_some(())?;
        self.permanent_by_ref(source).filter(|body| {
            card.copy_entry_rule
                .accepts(self, caster, source.controller, body, card)
        })
    }

    fn preferred_controlled_copy(&self, caster: Seat) -> Option<&InPlay<'a>> {
        let board = &self.player(caster).battlefield;
        let options = board
            .iter()
            .filter(|b| b.card.has_type("Creature") || b.is_planeswalker());
        if options.clone().all(|b| b.card.has_type("Creature")) {
            return options
                .enumerate()
                .max_by_key(|(i, b)| (crate::state_evaluator::creature(b), std::cmp::Reverse(*i)))
                .map(|(_, b)| b);
        }
        options.max_by_key(|b| {
            let r = PermanentRef {
                controller: caster,
                id: b.id,
            };
            b.card.printed_mana_value()
                + board
                    .iter()
                    .filter(|a| a.enchanted == Some(r))
                    .map(|a| a.card.printed_mana_value() + 1)
                    .sum::<u32>()
        })
    }

    fn preferred_creature_copy(&self, caster: Seat, controller: Seat) -> Option<&InPlay<'a>> {
        [caster, caster.opponent()]
            .into_iter()
            .flat_map(|s| &self.player(s).battlefield)
            .filter(|b| b.card.has_type("Creature") && !b.card.legendary)
            .max_by_key(|b| {
                let score = crate::state_evaluator::creature(b).unwrap_or_default();
                if controller == caster { score } else { -score }
            })
    }

    pub(crate) fn temporary_copy_target(&self, caster: Seat, spell: &Card) -> Option<Target> {
        [caster, caster.opponent()]
            .into_iter()
            .filter_map(|controller| {
                let template = self.preferred_creature_copy(caster, controller)?;
                let copy_value = crate::state_evaluator::deploy_value(template.copyable_card());
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter_map(|body| {
                        let target = Target::Creature {
                            controller,
                            id: body.id,
                        };
                        let difference =
                            copy_value - crate::state_evaluator::deploy_value(body.copyable_card());
                        let gain = if controller == caster {
                            difference
                        } else {
                            -difference
                        };
                        (gain > 0 && self.valid_target(caster, spell, target))
                            .then_some((gain, target))
                    })
                    .max_by_key(|(gain, _)| *gain)
            })
            .max_by_key(|(gain, _)| *gain)
            .map(|(_, target)| target)
    }

    pub(super) fn resolve_temporary_copy(
        &mut self,
        caster: Seat,
        target: PermanentRef,
        selection: ResolutionChoice,
    ) {
        let source = match selection {
            ResolutionChoice::CopyPermanent { source, .. } => {
                source.and_then(|r| self.copy_source(r))
            }
            _ => self.preferred_creature_copy(caster, target.controller),
        };
        let Some(source) = source else { return };
        let copy = source.copy_for(&self.permanent_by_ref(target).unwrap().card);
        self.apply_copy(target, copy, true);
    }

    pub(super) fn copy_permanent_until_cleanup(
        &mut self,
        recipient: PermanentRef,
        template: PermanentRef,
    ) {
        let Some(host) = self.permanent_by_ref(recipient) else {
            return;
        };
        let Some(template) = self.permanent_by_ref(template) else {
            return;
        };
        let copy = template.copy_for(&host.card);
        self.apply_copy(recipient, copy, true);
    }

    fn apply_copy(&mut self, target: PermanentRef, copy: Card<'a>, until_cleanup: bool) {
        let player = &mut self.players[target.controller as usize];
        let host = player
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id)
            .unwrap();
        host.undo_land_type();
        let original = || Box::new(host.card.clone());
        if until_cleanup {
            host.before_temporary_copy.get_or_insert_with(original);
        } else {
            let earlier = host.before_temporary_copy.take();
            host.printed_before_copy
                .get_or_insert_with(|| earlier.unwrap_or_else(original));
        }
        host.card.replace_face_up_characteristics(copy);
        host.summoning_sick = host.entered_since_untap && host.card.has_type("Creature");
        host.apply_land_types(&self.land_effects, self.land_animation_stamps);
        let active = host.card.clone();
        player.observe_permanent_abilities(&active);
        player.refresh_granted_haste();
        self.refresh_land_types();
        self.refresh_reflected_mana();
    }

    fn upkeep_copy_would_live(
        &self,
        receiver: PermanentRef,
        target: PermanentRef,
        body: &InPlay,
    ) -> bool {
        receiver.controller == target.controller
            || body.card.defined_stats.is_none()
            || self
                .zone_creature_stats(receiver.controller, body.copyable_card())
                .is_some_and(|(_, toughness)| toughness > 0)
    }

    pub(super) fn queue_upkeep_copy_triggers(&mut self, seat: Seat) {
        let mut stack = Vec::new();
        for host in self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.upkeep_copy_triggers > 0)
        {
            let receiver = PermanentRef {
                controller: seat,
                id: host.id,
            };
            let source = Visit::of(host).expect("upkeep source in play");
            let target = self
                .seat_order_from(seat)
                .flat_map(|controller| {
                    self.player(controller)
                        .battlefield
                        .iter()
                        .filter_map(move |b| {
                            let r = PermanentRef {
                                controller,
                                id: b.id,
                            };
                            (r != receiver && b.targetable_from(seat, controller, host.card.colors))
                                .then_some((r, b))
                        })
                })
                .max_by_key(|(r, b)| {
                    (
                        self.upkeep_copy_would_live(receiver, *r, b),
                        crate::state_evaluator::creature(b),
                    )
                });
            if let Some((_, body)) = target {
                let trigger = UpkeepCopy {
                    controller: seat,
                    source,
                    target: Visit::of(body).unwrap(),
                    colors: host.card.colors,
                };
                stack.extend(std::iter::repeat_n(
                    StackItem::UpkeepCopy(trigger),
                    usize::from(host.card.upkeep_copy_triggers),
                ));
            }
        }
        self.stack.triggers(seat, stack);
    }

    pub fn upkeep_copy_target(&self) -> Option<PermanentRef> {
        let StackItem::UpkeepCopy(trigger) = self.stack.last()? else {
            return None;
        };
        trigger.target.find(self)
    }

    pub fn choose_upkeep_copy_target(&mut self, target: PermanentRef) -> Result<(), &'static str> {
        let Some(&StackItem::UpkeepCopy(trigger)) = self.stack.announced() else {
            return Err("expected upkeep copy");
        };
        let Some(b) = self.permanent_by_ref(target) else {
            return Err("missing target");
        };
        let colors = trigger.source.source_colors(self, trigger.colors);
        let visit = Visit::of(b).ok_or("missing target identity")?;
        if trigger.source == visit
            || !b.targetable_from(trigger.controller, target.controller, colors)
        {
            return Err("expected another target creature");
        }
        self.stack.revise_targets(|item| {
            let StackItem::UpkeepCopy(t) = item else {
                unreachable!()
            };
            t.target = visit;
        });
        Ok(())
    }

    /// Accept or decline the optional copy after players have responded to its target.
    pub fn resolve_upkeep_copy(&mut self, accept: bool) -> Result<(), &'static str> {
        if self.outcome != super::Outcome::InProgress {
            return Err("game over");
        }
        let Some(&StackItem::UpkeepCopy(trigger)) = self.stack.last() else {
            return Err("expected upkeep copy");
        };
        self.stack.pop();
        self.copy_at_upkeep(trigger, Some(accept));
        self.check_losses();
        Ok(())
    }

    pub(super) fn copy_at_upkeep(&mut self, trigger: UpkeepCopy, accept: Option<bool>) {
        let (Some(receiver), Some(target)) = (trigger.source.find(self), trigger.target.find(self))
        else {
            return;
        };
        let host = self.permanent_by_ref(receiver).unwrap();
        let body = self.permanent_by_ref(target).unwrap();
        if !body.targetable_from(trigger.controller, target.controller, host.card.colors)
            || !accept.unwrap_or_else(|| {
                self.upkeep_copy_would_live(receiver, target, body)
                    && crate::state_evaluator::creature(body)
                        > crate::state_evaluator::creature(host)
            })
        {
            return;
        }
        let mut copy = body.copy_for(&host.card);
        copy.upkeep_copy_triggers = copy.upkeep_copy_triggers.saturating_add(1);
        self.apply_copy(receiver, copy, false);
    }

    pub(super) fn prepare_entry(
        &self,
        seat: Seat,
        mut card: Card<'a>,
        origin: EntryOrigin,
        tapped: bool,
        choice: Option<ResolutionChoice<'_, '_>>,
    ) -> Entry<'a> {
        card.stack_enchantment_types = None;
        card.set_lattice_color(false);
        if !matches!(origin, EntryOrigin::Stack { .. }) {
            card.cast_mana = Default::default();
        }
        let mana_haste = card.cast_mana.haste(&card).map(|duration| (duration, 0));
        let mut original = None;
        let mut copy_origin_to_exile = None;
        if card.graveyard_copy.is_some()
            && let Some(rule) = card
                .as_entering(self.player(seat), &self.land_effects, self.active == seat)
                .graveyard_copy
        {
            let host = match choice {
                Some(ResolutionChoice::CopyGraveyard(chosen)) => chosen,
                _ => self.choose_graveyard_copy(seat),
            };
            if let Some((id, source)) = host.and_then(|id| Some((id, self.graveyard_creature(id)?)))
            {
                let mut copy = source.copy_characteristics().for_recipient(&card);
                copy.name = rule.name;
                let mut types = copy.current_types().to_owned();
                for ty in rule.types.split(" & ").filter(|ty| !copy.has_type(ty)) {
                    types.push(' ');
                    types.push_str(ty);
                }
                copy.battlefield_types = Some(types.into());
                if let super::Permanent::Creature {
                    power, toughness, ..
                } = &mut copy.permanent
                {
                    *power = rule.power;
                    *toughness = rule.toughness;
                }
                copy.defined_stats = None;
                copy.transforming = None;
                original = Some(Box::new(std::mem::replace(&mut card, copy)));
                copy_origin_to_exile = Some(id);
            }
        }
        let mut copy_counters = CopyEntryCounters::default();
        if card.copy_creature_on_entry
            && card
                .as_entering(self.player(seat), &self.land_effects, self.active == seat)
                .copy_creature_on_entry
        {
            let rule = card.copy_entry_rule;
            let source = match choice {
                Some(ResolutionChoice::CopyPermanent { source, .. }) => {
                    source.and_then(|r| self.entry_copy_source(seat, &card, r))
                }
                _ if rule == CopyEntryRule::NonlegendaryControlledCreatureOrWalker => {
                    self.preferred_controlled_copy(seat)
                }
                _ => self
                    .seat_order_from(seat)
                    .skip(1)
                    .chain(std::iter::once(seat))
                    .flat_map(|s| self.player(s).battlefield.iter().map(move |b| (s, b)))
                    .filter(|&(s, b)| rule.accepts(self, seat, s, b, &card))
                    .map(|(_, b)| b)
                    .max_by_key(|b| crate::state_evaluator::deploy_value(b.copyable_card())),
            };
            if let Some(source) = source {
                let mut copy = source.copy_for(&card);
                copy_counters = rule.apply(&mut copy, card.x_paid);
                let replaced = std::mem::replace(&mut card, copy);
                original.get_or_insert_with(|| Box::new(replaced));
            }
        }
        let (counters, enters_tapped, tap_on_entry) =
            self.entry_setup(seat, &card, origin, copy_counters);
        let choice_kind = self.entry_choice_kind(seat, &card);
        let chosen = choice_kind.map(|kind| self.default_entry_choice(seat, kind, &card));
        let (enchanted, enchanted_player, enchanted_graveyard) = match choice {
            Some(ResolutionChoice::CopyPermanent {
                attachment: Some(target),
                ..
            }) => match target {
                Target::Creature { controller, id } => {
                    (Some(PermanentRef { controller, id }), None, None)
                }
                Target::Player(player) => (None, Some(player), None),
                _ => (
                    None,
                    None,
                    super::cauldron::GraveyardCard::from_target(target),
                ),
            },
            _ if card.aura.is_some()
                && (original.is_some() || !matches!(origin, EntryOrigin::Stack { .. })) =>
            {
                (
                    self.choose_enchanted(seat, &card, false),
                    self.choose_enchanted_player(seat, &card, false),
                    match choice {
                        Some(ResolutionChoice::GraveyardAuraAttachment(host)) => Some(host),
                        _ => self.choose_graveyard_attachment(seat, &card, false),
                    },
                )
            }
            _ => (None, None, None),
        };
        Entry {
            turn: self.turn,
            from_graveyard: matches!(origin, EntryOrigin::Graveyard { .. }),
            cast_from_graveyard: matches!(
                origin,
                EntryOrigin::Stack {
                    from_graveyard: true,
                    ..
                }
            ),
            riot_haste: false,
            mana_haste,
            copy_counters,
            enchanted,
            enchanted_player,
            enchanted_graveyard,
            copy_origin_to_exile,
            card,
            choice_kind,
            chosen,
            original,
            counters,
            tapped: tapped || enters_tapped,
            tapped_by_effect: tapped,
            tap_on_entry,
        }
    }

    pub(super) fn entry_choice_kind(
        &self,
        seat: Seat,
        card: &Card,
    ) -> Option<super::cast_restriction::ChoiceKind> {
        if matches!(
            card.entry_choice,
            Some(super::cast_restriction::ChoiceKind::ManaColor { .. })
        ) {
            return card
                .as_entering(self.player(seat), &self.land_effects, self.active == seat)
                .entry_choice;
        }
        card.entry_choice
    }
}
