use super::{
    Destination, EntryPermanentEffect, Game, InPlay, Seat, StackItem,
    artifact_attachments::AttachTrigger, control::Visit, depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CombatEffect {
    Remove,
    OptionalTap,
    Mentor,
    Provoke(Seat),
}

#[derive(Clone, Debug)]
enum Effect<'a> {
    Combat(CombatEffect),
    Counters(u16, CounterTarget),
    Attach(AttachTrigger<'a>, Visit),
    Destroy {
        filter: super::board_ability::Filter<'a>,
        regenerate: bool,
    },
    Exile {
        count: u16,
        opponents_only: bool,
    },
    ReturnOtherNonlands {
        maximum: u16,
    },
    ReturnCreature,
    Entry {
        valid: &'a str,
        effect: EntryPermanentEffect,
        minimum: u16,
        maximum: u16,
        cast_source: Option<(u64, super::protection::Source)>,
    },
    Phase(Box<super::phase_trigger::Pending<'a>>),
}

#[derive(Clone, Copy, Debug)]
enum CounterTarget {
    AnyCreature,
    ControlledCreature,
    Attacker,
}
impl Effect<'_> {
    fn bounds(&self) -> (usize, usize) {
        match self {
            Self::Destroy { .. } | Self::Combat(_) | Self::Counters(..) | Self::ReturnCreature => {
                (1, 1)
            }
            Self::Exile { count, .. } => (usize::from(*count), usize::from(*count)),
            Self::Attach(rule, _) => (rule.minimum, rule.maximum),
            Self::ReturnOtherNonlands { maximum } => (0, usize::from(*maximum)),
            Self::Entry {
                minimum, maximum, ..
            } => (usize::from(*minimum), usize::from(*maximum)),
            Self::Phase(trigger) => {
                let (selection, _) = trigger.target_spec().expect("targeted phase trigger");
                (
                    usize::from(selection.minimum),
                    usize::from(selection.maximum),
                )
            }
        }
    }

    fn destination(&self) -> Option<Destination> {
        match self {
            Self::Combat(_) | Self::Counters(..) | Self::Attach(..) => None,
            Self::Destroy { .. } => Some(Destination::Graveyard),
            Self::Exile { .. } => Some(Destination::Exile),
            Self::ReturnOtherNonlands { .. } | Self::ReturnCreature => Some(Destination::Hand),
            Self::Entry {
                effect: EntryPermanentEffect::Move(destination),
                ..
            } => Some(*destination),
            Self::Entry { .. } => None,
            Self::Phase(trigger) => trigger.target_spec()?.1.destination(),
        }
    }

    fn helps_target(&self) -> bool {
        match self {
            Self::Counters(..) | Self::Combat(CombatEffect::Mentor) => true,
            Self::Entry {
                effect: EntryPermanentEffect::Explore { .. },
                ..
            } => true,
            Self::Phase(trigger) => trigger
                .target_spec()
                .is_some_and(|(_, action)| action.helps_target()),
            _ => false,
        }
    }

    fn places_counters(&self) -> bool {
        match self {
            Self::Counters(..) | Self::Combat(CombatEffect::Mentor) => true,
            Self::Phase(trigger) => trigger
                .target_spec()
                .is_some_and(|(_, action)| action.is_counter()),
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    caster: Seat,
    colors: u8,
    source: Option<Visit>,
    effect: Effect<'a>,
    optional: bool,
    pub(super) targets: Vec<Visit>,
}

impl<'a> Pending<'a> {
    pub(super) fn origin(&self) -> Option<super::stack::AbilityOrigin> {
        match &self.effect {
            Effect::Phase(trigger) => Some(super::stack::AbilityOrigin::damage(trigger.damage)),
            _ => self.source.map(super::stack::AbilityOrigin::visit),
        }
    }

    fn validated_targets(
        &self,
        game: &Game,
        chosen: &[PermanentRef],
    ) -> Result<Vec<Visit>, &'static str> {
        let (minimum, maximum) = self.effect.bounds();
        if !(minimum..=maximum).contains(&chosen.len()) {
            return Err("incorrect number of targets");
        }
        let mut targets = Vec::with_capacity(chosen.len());
        for &reference in chosen {
            let visit = self
                .target(game, reference)
                .ok_or("illegal permanent target")?;
            if targets.contains(&visit) {
                return Err("duplicate permanent target");
            }
            targets.push(visit);
        }
        Ok(targets)
    }

    pub(super) fn retarget_copy(
        &mut self,
        game: &Game,
        targets: super::board_ability::Targets,
    ) -> Result<(), &'static str> {
        let chosen: Vec<_> = targets.iter().collect();
        if self.targets.len() != chosen.len() || chosen.is_empty() {
            return Err("a copy must keep the original number of targets");
        }
        self.targets = self.validated_targets(game, &chosen)?;
        Ok(())
    }
    pub(super) fn source_card(&self) -> Option<super::card_identity::CardId> {
        self.source.map(Visit::card_id)
    }

    pub(super) fn taps_or_untaps(&self) -> bool {
        matches!(
            self.effect,
            Effect::Entry {
                effect: EntryPermanentEffect::TapOrUntap,
                ..
            }
        )
    }

    pub(super) fn explores(&self) -> bool {
        matches!(
            self.effect,
            Effect::Entry {
                effect: EntryPermanentEffect::Explore { .. },
                ..
            }
        )
    }

    pub(super) fn phase(
        caster: Seat,
        colors: u8,
        trigger: super::phase_trigger::Pending<'a>,
    ) -> Self {
        Self {
            caster,
            colors,
            source: Some(trigger.source()),
            optional: trigger.is_optional(),
            effect: Effect::Phase(Box::new(trigger)),
            targets: Vec::new(),
        }
    }

    pub(super) fn phase_trigger(&self) -> Option<&super::phase_trigger::Pending<'a>> {
        match &self.effect {
            Effect::Phase(trigger) => Some(trigger),
            _ => None,
        }
    }

    pub(super) fn phase_trigger_mut(&mut self) -> Option<&mut super::phase_trigger::Pending<'a>> {
        match &mut self.effect {
            Effect::Phase(trigger) => Some(trigger),
            _ => None,
        }
    }

    pub(super) fn has_resolving_targets(&self, game: &Game) -> bool {
        self.targets.is_empty()
            || self.targets.iter().any(|visit| {
                visit
                    .find(game)
                    .and_then(|reference| self.target(game, reference))
                    .is_some()
            })
    }

    pub(super) fn destruction(
        caster: Seat,
        host: &InPlay,
        filter: super::board_ability::Filter<'a>,
        regenerate: bool,
    ) -> Self {
        Self {
            caster,
            colors: host.card.colors,
            source: Visit::of(host),
            effect: Effect::Destroy { filter, regenerate },
            optional: false,
            targets: Vec::new(),
        }
    }

    pub(super) fn combat(caster: Seat, host: &InPlay, effect: CombatEffect) -> Self {
        Self {
            caster,
            colors: host.card.colors,
            source: Visit::of(host),
            effect: Effect::Combat(effect),
            optional: matches!(effect, CombatEffect::Provoke(_)),
            targets: Vec::new(),
        }
    }

    pub(super) fn counters(caster: Seat, host: &InPlay, count: u16) -> Self {
        Self {
            caster,
            colors: host.card.colors,
            source: Visit::of(host),
            effect: Effect::Counters(count, CounterTarget::AnyCreature),
            optional: false,
            targets: Vec::new(),
        }
    }

    pub(super) fn with_controller_only(mut self, own: bool) -> Self {
        if own && let Effect::Counters(count, _) = self.effect {
            self.effect = Effect::Counters(count, CounterTarget::ControlledCreature);
        }
        self
    }

    pub(super) fn with_attacking_only(mut self, attacking: bool) -> Self {
        if attacking && let Effect::Counters(count, _) = self.effect {
            self.effect = Effect::Counters(count, CounterTarget::Attacker);
        }
        self
    }

    pub(super) fn attach(
        caster: Seat,
        host: &InPlay,
        entrant: &InPlay,
        rule: AttachTrigger<'a>,
    ) -> Option<Self> {
        let anchor = Visit::of(if rule.use_entrant { entrant } else { host })?;
        Some(Self {
            caster,
            colors: host.card.colors,
            source: Visit::of(host),
            effect: Effect::Attach(rule, anchor),
            optional: rule.optional,
            targets: Vec::new(),
        })
    }

    fn prefers_attachment(
        game: &Game,
        rule: AttachTrigger,
        anchor: PermanentRef,
        target: PermanentRef,
    ) -> bool {
        let (gear, recipient) = rule.pair(anchor, target);
        game.gear_can_attach(gear, recipient)
            && game
                .permanent_by_ref(gear)
                .and_then(|b| b.equipment_target(gear.controller))
                != Some(recipient)
    }

    pub(super) fn return_creature(caster: Seat, host: &InPlay) -> Self {
        Self {
            caster,
            colors: host.card.colors,
            source: Visit::of(host),
            effect: Effect::ReturnCreature,
            optional: false,
            targets: Vec::new(),
        }
    }

    pub(super) fn with_optional_choice(mut self, optional: bool) -> Self {
        self.optional = optional;
        self
    }

    pub(super) fn entry_permanent(
        caster: Seat,
        host: &InPlay,
        valid: &'a str,
        effect: EntryPermanentEffect,
        minimum: u16,
        maximum: u16,
    ) -> Self {
        Self {
            caster,
            colors: host.card.colors,
            source: Visit::of(host),
            effect: Effect::Entry {
                valid,
                effect,
                minimum,
                maximum,
                cast_source: None,
            },
            optional: false,
            targets: Vec::new(),
        }
    }

    pub(super) fn from_cast(
        spell: &super::Spell<'a>,
        valid: &'a str,
        effect: EntryPermanentEffect,
        minimum: u16,
        maximum: u16,
    ) -> Self {
        Self {
            caster: spell.caster,
            colors: spell.card.colors,
            source: Visit::from_card(&spell.card),
            effect: Effect::Entry {
                valid,
                effect,
                minimum,
                maximum,
                cast_source: Some((
                    spell.id,
                    super::protection::Source::cast_ability(&spell.card),
                )),
            },
            optional: false,
            targets: Vec::new(),
        }
    }

    pub(super) fn can_regenerate_target(&self, game: &Game, target: PermanentRef) -> bool {
        matches!(
            self.effect,
            Effect::Destroy {
                regenerate: true,
                ..
            }
        ) && self
            .target(game, target)
            .is_some_and(|visit| self.targets.contains(&visit))
    }

    pub(super) fn on_draw(caster: Seat) -> Self {
        Self {
            caster,
            colors: 0,
            source: None,
            effect: Effect::Exile {
                count: 1,
                opponents_only: true,
            },
            optional: false,
            targets: Vec::new(),
        }
    }

    pub(super) fn permanent(caster: Seat, host: &InPlay) -> Self {
        Self {
            caster,
            colors: host.card.colors,
            source: Visit::of(host),
            effect: Effect::Exile {
                count: 1,
                opponents_only: false,
            },
            optional: false,
            targets: Vec::new(),
        }
    }

    pub(super) fn return_other_nonlands(caster: Seat, host: &InPlay, maximum: u16) -> Self {
        Self {
            caster,
            colors: host.card.colors,
            source: Visit::of(host),
            effect: Effect::ReturnOtherNonlands { maximum },
            optional: false,
            targets: Vec::new(),
        }
    }

    fn target(&self, game: &Game, reference: PermanentRef) -> Option<Visit> {
        let b = game.permanent_by_ref(reference)?;
        let visit = Visit::of(b)?;
        let eligible = match &self.effect {
            Effect::Combat(CombatEffect::Mentor) => {
                b.is_attacking()
                    && b.signed_power_toughness().is_some_and(|(power, _)| {
                        self.source
                            .and_then(|source| source.last_known(game))
                            .and_then(InPlay::signed_power_toughness)
                            .is_some_and(|(mentor_power, _)| power < mentor_power)
                    })
            }
            Effect::Combat(CombatEffect::Provoke(defender)) => {
                reference.controller == *defender && b.power_toughness().is_some()
            }
            Effect::Combat(kind) => {
                b.power_toughness().is_some()
                    && (*kind == CombatEffect::OptionalTap || b.is_attacking() || b.is_blocking())
            }
            Effect::Counters(_, filter) => {
                b.power_toughness().is_some()
                    && match filter {
                        CounterTarget::AnyCreature => true,
                        CounterTarget::ControlledCreature => reference.controller == self.caster,
                        CounterTarget::Attacker => b.is_attacking(),
                    }
            }
            Effect::Attach(rule, _) => {
                game.player_result(reference.controller) == Some(super::PlayerResult::Playing)
                    && super::validity::battlefield_matches_in_game(
                        game,
                        b,
                        rule.valid,
                        reference.controller,
                        self.caster,
                        self.source,
                    )
            }
            Effect::Destroy { filter, .. } => filter.matches(
                b,
                reference.controller,
                self.caster,
                self.source.and_then(|v| v.find(game)),
                game.turn,
            ),
            Effect::Exile { opponents_only, .. } => {
                !*opponents_only || reference.controller != self.caster
            }
            Effect::ReturnOtherNonlands { .. } => !b.card.is_land() && Some(visit) != self.source,
            Effect::ReturnCreature => b.power_toughness().is_some(),
            Effect::Entry { valid, .. } => super::validity::battlefield_matches_in_game(
                game,
                b,
                valid,
                reference.controller,
                self.caster,
                self.source,
            ),
            Effect::Phase(trigger) => {
                let (selection, _) = trigger.target_spec().expect("targeted phase trigger");
                game.player_result(reference.controller) == Some(super::PlayerResult::Playing)
                    && super::validity::battlefield_matches_in_game(
                        game,
                        b,
                        selection.valid,
                        reference.controller,
                        self.caster,
                        self.source,
                    )
            }
        };
        let targeter = if game.allied(self.caster, reference.controller) {
            reference.controller
        } else {
            self.caster
        };
        let protection = match self.effect {
            Effect::Entry {
                cast_source: Some((id, snapshot)),
                ..
            } => Some(game.spell(id).map_or(snapshot, |spell| {
                super::protection::Source::cast_ability(&spell.card)
            })),
            _ => self
                .source
                .and_then(|source| source.last_known(game))
                .map(|source| super::protection::Source::permanent(&source.card)),
        };
        let legal = protection.map_or_else(
            || b.permanent_targetable_from(targeter, reference.controller, self.colors),
            |source| b.permanent_targetable_by_source(targeter, reference.controller, source),
        );
        (eligible && legal).then_some(visit)
    }

    pub(super) fn announce_target(&mut self, game: &Game) -> bool {
        let (minimum, maximum) = self.effect.bounds();
        let mut candidates = Vec::new();
        let helpful = self.effect.helps_target();
        let phase = self.phase_trigger().is_some();
        let entry = matches!(self.effect, Effect::Entry { .. });
        let tap = matches!(
            self.effect,
            Effect::Entry {
                effect: EntryPermanentEffect::Tap,
                ..
            }
        );
        let attachment = match self.effect {
            Effect::Attach(rule, anchor) => Some((rule, anchor.find(game))),
            _ => None,
        };
        for &controller in game.seats() {
            if !phase && !entry && attachment.is_none() && minimum == 0 && controller == self.caster
            {
                continue;
            }
            for b in &game.player(controller).battlefield {
                let reference = PermanentRef {
                    controller,
                    id: b.id,
                };
                if let Some(visit) = self.target(game, reference) {
                    let friendly = game.allied(controller, self.caster);
                    let mut preferred = attachment.map_or(friendly == helpful, |(rule, anchor)| {
                        (rule.targets_equipment || friendly)
                            && anchor.is_some_and(|anchor| {
                                Self::prefers_attachment(game, rule, anchor, reference)
                            })
                    });
                    let misses_preference = attachment
                        .and_then(|(rule, _)| rule.preferred)
                        .is_some_and(|valid| {
                            !super::validity::battlefield_matches_in_game(
                                game,
                                b,
                                valid,
                                controller,
                                self.caster,
                                self.source,
                            )
                        });
                    let value = match self.effect {
                        Effect::Entry {
                            effect: EntryPermanentEffect::AdjustStats { power, toughness },
                            ..
                        } => {
                            let change = game.temporary_stat_value(
                                b,
                                i32::from(power),
                                i32::from(toughness),
                            );
                            let gain = if friendly { change } else { -change };
                            preferred = gain > 0;
                            gain
                        }
                        Effect::Entry {
                            effect: EntryPermanentEffect::FightEnchanted,
                            ..
                        } => {
                            let gain = self.enchanted_fighter(game).map_or(0, |fighter| {
                                game.fight_value(self.caster, fighter.target(), reference.target())
                            });
                            preferred = gain > 0;
                            gain
                        }
                        Effect::Entry {
                            effect: EntryPermanentEffect::TapOrUntap,
                            ..
                        } => {
                            preferred = friendly == b.tapped;
                            crate::state_evaluator::sacrifice_value(b)
                                + if controller == self.caster
                                    && game.untap_enables_token_copy(controller, b)
                                {
                                    1000
                                } else {
                                    0
                                }
                        }
                        Effect::Entry {
                            effect: EntryPermanentEffect::Untap,
                            ..
                        } => {
                            preferred = friendly && b.tapped;
                            crate::state_evaluator::sacrifice_value(b)
                        }
                        Effect::Combat(CombatEffect::Provoke(_)) => {
                            let value = self.source.and_then(|source| source.find(game)).and_then(
                                |attacker| game.provoke_value(self.caster, attacker, reference),
                            );
                            preferred = value.is_some();
                            value.unwrap_or_else(|| crate::state_evaluator::sacrifice_value(b))
                        }
                        _ => crate::state_evaluator::sacrifice_value(b),
                    };
                    candidates.push((
                        (
                            !preferred,
                            misses_preference,
                            (tap || matches!(
                                self.effect,
                                Effect::Combat(CombatEffect::OptionalTap)
                            )) && b.tapped,
                            if preferred { -value } else { value },
                            b.id,
                        ),
                        visit,
                    ));
                }
            }
        }
        if candidates.len() < minimum {
            return false;
        }
        candidates.sort_unstable_by_key(|c| c.0);
        let count = if phase || entry || attachment.is_some() {
            candidates
                .iter()
                .filter(|(score, _)| !score.0)
                .count()
                .clamp(minimum, maximum)
        } else {
            maximum
        };
        self.targets = candidates
            .into_iter()
            .take(count)
            .map(|(_, visit)| visit)
            .collect();
        true
    }

    fn enchanted_fighter(&self, game: &Game) -> Option<PermanentRef> {
        self.source?.last_known(game)?.enchanted
    }
}
impl<'a> Game<'a> {
    pub(super) fn put_cast_exile_trigger(&mut self, caster: Seat, colors: u8, count: u16) {
        let mut pending = Pending {
            caster,
            colors,
            source: None,
            effect: Effect::Exile {
                count,
                opponents_only: false,
            },
            optional: false,
            targets: Vec::new(),
        };
        if count > 0 && pending.announce_target(self) {
            self.stack
                .trigger(caster, StackItem::TargetedPermanents(pending));
        }
    }

    pub fn triggered_zone_change_targets(&self) -> Option<Vec<PermanentRef>> {
        let StackItem::TargetedPermanents(pending) = self.stack.announced()? else {
            return None;
        };
        pending.effect.destination()?;
        Some(
            pending
                .targets
                .iter()
                .filter_map(|visit| visit.find(self))
                .collect(),
        )
    }

    pub fn choose_cast_exile_targets(
        &mut self,
        chosen: &[PermanentRef],
    ) -> Result<(), &'static str> {
        self.choose_triggered_exile_targets(chosen)
    }
    pub fn choose_triggered_exile_targets(
        &mut self,
        chosen: &[PermanentRef],
    ) -> Result<(), &'static str> {
        self.choose_zone_change_targets(Destination::Exile, chosen)
    }
    pub fn choose_triggered_destroy_target(
        &mut self,
        chosen: PermanentRef,
    ) -> Result<(), &'static str> {
        self.choose_zone_change_targets(Destination::Graveyard, &[chosen])
    }
    pub fn choose_triggered_return_targets(
        &mut self,
        chosen: &[PermanentRef],
    ) -> Result<(), &'static str> {
        self.choose_zone_change_targets(Destination::Hand, chosen)
    }
    fn choose_zone_change_targets(
        &mut self,
        destination: Destination,
        chosen: &[PermanentRef],
    ) -> Result<(), &'static str> {
        let Some(StackItem::TargetedPermanents(pending)) = self.stack.announced() else {
            return Err("expected a targeted zone-change trigger");
        };
        if pending.effect.destination() != Some(destination) {
            return Err("unexpected trigger destination");
        }
        self.rechoose_permanents(chosen)
    }
    pub fn choose_triggered_combat_target(
        &mut self,
        chosen: PermanentRef,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.announced(), Some(StackItem::TargetedPermanents(p)) if matches!(p.effect, Effect::Combat(_)))
        {
            return Err("expected a targeted combat trigger");
        }
        self.rechoose_permanents(&[chosen])
    }

    pub fn choose_triggered_explorer(&mut self, chosen: PermanentRef) -> Result<(), &'static str> {
        if !matches!(self.stack.announced(), Some(StackItem::TargetedPermanents(p)) if p.explores())
        {
            return Err("expected a targeted explore trigger");
        }
        self.rechoose_permanents(&[chosen])
    }

    pub fn choose_triggered_tap_targets(
        &mut self,
        targets: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.announced(), Some(StackItem::TargetedPermanents(p))
            if matches!(p.effect, Effect::Entry { effect: EntryPermanentEffect::Tap | EntryPermanentEffect::Untap | EntryPermanentEffect::TapOrUntap, .. }))
        {
            return Err("expected a targeted tap trigger");
        }
        self.rechoose_permanents(targets)
    }

    pub fn choose_sticker_trigger_targets(
        &mut self,
        targets: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.announced(), Some(StackItem::TargetedPermanents(p))
            if matches!(p.effect, Effect::Entry { effect: EntryPermanentEffect::AdjustStats { .. }
                | EntryPermanentEffect::FightEnchanted, .. }))
        {
            return Err("expected a targeted sticker trigger");
        }
        self.rechoose_permanents(targets)
    }

    pub fn choose_triggered_counter_target(
        &mut self,
        chosen: PermanentRef,
    ) -> Result<(), &'static str> {
        self.choose_triggered_counter_targets(&[chosen])
    }

    /// Choose the permanents named by a counter-placement trigger before responses.
    pub fn choose_triggered_counter_targets(
        &mut self,
        chosen: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.announced(), Some(StackItem::TargetedPermanents(p)) if p.effect.places_counters())
        {
            return Err("expected a targeted counter trigger");
        }
        self.rechoose_permanents(chosen)
    }

    pub fn phase_trigger_targets(&self) -> Option<Vec<PermanentRef>> {
        let StackItem::TargetedPermanents(pending) = self.stack.announced()? else {
            return None;
        };
        pending.phase_trigger()?;
        Some(
            pending
                .targets
                .iter()
                .filter_map(|visit| visit.find(self))
                .collect(),
        )
    }

    pub fn choose_phase_trigger_targets(
        &mut self,
        chosen: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.announced(), Some(StackItem::TargetedPermanents(p)) if p.phase_trigger().is_some())
        {
            return Err("expected a targeted phase trigger");
        }
        self.rechoose_permanents(chosen)
    }
    pub fn attachment_trigger_targets(&self) -> Option<Vec<PermanentRef>> {
        let StackItem::TargetedPermanents(pending) = self.stack.announced()? else {
            return None;
        };
        if !matches!(pending.effect, Effect::Attach(..)) {
            return None;
        }
        Some(
            pending
                .targets
                .iter()
                .filter_map(|visit| visit.find(self))
                .collect(),
        )
    }

    pub fn choose_attachment_trigger_targets(
        &mut self,
        chosen: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.announced(), Some(StackItem::TargetedPermanents(p)) if matches!(p.effect, Effect::Attach(..)))
        {
            return Err("expected a targeted attachment trigger");
        }
        self.rechoose_permanents(chosen)
    }
    pub fn resolve_optional_attack_tap(&mut self, accept: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::TargetedPermanents(p)) if matches!(p.effect, Effect::Combat(CombatEffect::OptionalTap)))
        {
            return Err("expected an optional attack tap trigger");
        }
        self.resolve_top_choices(super::ResolutionChoice::AttackTap(accept), None)
    }

    pub fn resolve_optional_permanent_trigger(&mut self, accept: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::TargetedPermanents(p)) if p.optional)
            && !matches!(self.stack.last(), Some(StackItem::PhaseTrigger(p)) if p.is_optional())
            && !matches!(self.stack.last(), Some(StackItem::Entry { trigger, .. }) if trigger.optional || matches!(trigger.action, super::EntryAction::OptionalDraw(_)))
            && !matches!(self.stack.last(), Some(StackItem::EntryPump(p)) if p.optional)
            && !matches!(self.stack.last(), Some(StackItem::EntryDamage(p)) if p.optional)
            && !matches!(self.stack.last(), Some(StackItem::DiceTrigger(p)) if p.optional)
            && !matches!(self.stack.last(), Some(StackItem::SharedCreatureTypeMana(trigger)) if trigger.optional)
            && !matches!(
                self.stack.last(),
                Some(StackItem::PutStatCounters { optional: true, .. })
            )
        {
            return Err("expected an optional permanent trigger");
        }
        let phase = match self.stack.last() {
            Some(StackItem::PhaseTrigger(pending)) => Some(&**pending),
            Some(StackItem::TargetedPermanents(pending)) => pending.phase_trigger(),
            _ => None,
        };
        if accept && phase.is_some_and(|phase| !phase.accepts_mana_payment(self)) {
            return Err("cannot pay phase trigger cost");
        }
        self.resolve_top_choices(
            super::ResolutionChoice::OptionalPermanentTrigger(accept),
            None,
        )
    }
    fn rechoose_permanents(&mut self, chosen: &[PermanentRef]) -> Result<(), &'static str> {
        let Some(StackItem::TargetedPermanents(pending)) = self.stack.announced() else {
            return Err("expected a targeted permanent trigger");
        };
        let targets = pending.validated_targets(self, chosen)?;
        self.stack.revise_targets(|item| {
            let StackItem::TargetedPermanents(pending) = item else {
                unreachable!()
            };
            pending.targets = targets;
        });
        Ok(())
    }

    pub(super) fn resolve_targeted_permanents(
        &mut self,
        pending: Pending<'a>,
        choice: super::ResolutionChoice,
    ) -> Result<(), &'static str> {
        let legal: Vec<_> = pending
            .targets
            .iter()
            .filter_map(|visit| {
                let r = visit.find(self)?;
                pending.target(self, r).map(|_| r)
            })
            .collect();
        if let Effect::Phase(phase) = pending.effect {
            if !pending.targets.is_empty() && legal.is_empty() {
                return Ok(());
            }
            return self.resolve_phase_trigger(*phase, choice, &legal);
        }
        if pending.taps_or_untaps() {
            if !matches!(
                choice,
                super::ResolutionChoice::OptionalPermanentTrigger(false)
            ) {
                for target in legal {
                    let tap = match choice {
                        super::ResolutionChoice::TapOrUntap(tap) => tap,
                        _ => !self.allied(pending.caster, target.controller),
                    };
                    if let Some(body) = self.players[target.controller as usize]
                        .battlefield
                        .iter_mut()
                        .find(|body| body.id == target.id)
                    {
                        body.set_tapped_by_effect(tap, &mut self.events);
                    }
                }
            }
            return Ok(());
        }
        if let Effect::Attach(rule, anchor) = pending.effect {
            let anchor = anchor.find(self);
            let bonus = |game: &Game, target: PermanentRef| {
                rule.follow_up.filter(|bonus| {
                    bonus.valid.is_none_or(|valid| {
                        game.permanent_by_ref(target).is_some_and(|body| {
                            super::validity::battlefield_matches_in_game(
                                game,
                                body,
                                valid,
                                target.controller,
                                pending.caster,
                                pending.source,
                            )
                        })
                    })
                })
            };
            if pending.optional {
                let accept = match choice {
                    super::ResolutionChoice::OptionalPermanentTrigger(accept) => accept,
                    _ => legal.iter().any(|&target| {
                        anchor.is_some_and(|anchor| {
                            Pending::prefers_attachment(self, rule, anchor, target)
                        }) || bonus(self, target).is_some()
                    }),
                };
                if !accept {
                    return Ok(());
                }
            }
            for target in legal {
                if let Some(anchor) = anchor {
                    let (gear, recipient) = rule.pair(anchor, target);
                    self.attach_gear(gear, recipient);
                }
                if let Some(bonus) = bonus(self, target) {
                    let stamp = self.next_effect_timestamp();
                    if let Some(body) = self
                        .player_mut(target.controller)
                        .battlefield
                        .iter_mut()
                        .find(|body| body.id == target.id)
                    {
                        bonus.pump.apply(body, stamp);
                    }
                }
            }
            return Ok(());
        }
        if pending.optional {
            let accept = match choice {
                super::ResolutionChoice::OptionalPermanentTrigger(accept) => accept,
                _ if matches!(pending.effect, Effect::Combat(CombatEffect::Provoke(_))) => pending
                    .source
                    .and_then(|source| source.find(self))
                    .is_some_and(|attacker| {
                        legal.iter().any(|&blocker| {
                            self.provoke_value(pending.caster, attacker, blocker)
                                .is_some()
                        })
                    }),
                _ => legal.iter().any(|target| {
                    self.allied(pending.caster, target.controller)
                        == matches!(pending.effect, Effect::Counters(..))
                }),
            };
            if !accept {
                return Ok(());
            }
        }
        if let Effect::Counters(count, _) = pending.effect {
            for target in legal {
                self.put_plus_counters(pending.caster, target.controller, target.id, count);
            }
            return Ok(());
        }
        if let Effect::Destroy { regenerate, .. } = pending.effect {
            for target in legal {
                self.destroy_target(target.target(), regenerate);
            }
            return Ok(());
        }
        if let Effect::Combat(effect) = pending.effect {
            for target in legal {
                match effect {
                    CombatEffect::Remove => self.remove_combatant(target),
                    CombatEffect::Mentor => {
                        self.put_plus_counters(pending.caster, target.controller, target.id, 1)
                    }
                    CombatEffect::Provoke(_) => {
                        if let Some(body) = self.players[target.controller as usize]
                            .battlefield
                            .iter_mut()
                            .find(|body| body.id == target.id)
                        {
                            body.set_tapped_by_effect(false, &mut self.events);
                            if let Some((attacker, blocker)) = pending.source.zip(Visit::of(body)) {
                                self.block_requirements.push(
                                    super::block_requirements::Requirement {
                                        attacker,
                                        blocker,
                                        expires_after_combat: true,
                                    },
                                );
                            }
                        }
                    }
                    CombatEffect::OptionalTap => {
                        let tap = match choice {
                            super::ResolutionChoice::AttackTap(accept) => accept,
                            _ => target.controller != pending.caster,
                        };
                        if tap
                            && let Some(b) = self.players[target.controller as usize]
                                .battlefield
                                .iter_mut()
                                .find(|b| b.id == target.id)
                        {
                            b.set_tapped(true, &mut self.events);
                        }
                    }
                }
            }
            return Ok(());
        }
        if let Effect::Entry {
            effect: EntryPermanentEffect::AdjustStats { power, toughness },
            ..
        } = pending.effect
        {
            let stamp = self.next_effect_timestamp();
            let adjustment = super::batch_entry::TargetPump {
                power,
                toughness,
                ..Default::default()
            };
            for target in legal {
                if let Some(body) = self
                    .player_mut(target.controller)
                    .battlefield
                    .iter_mut()
                    .find(|body| body.id == target.id)
                {
                    adjustment.apply(body, stamp);
                }
            }
            return Ok(());
        }
        if let Effect::Entry {
            effect: EntryPermanentEffect::FightEnchanted,
            ..
        } = pending.effect
        {
            if let Some(fighter) = pending.enchanted_fighter(self)
                && let Some(target) = legal.first()
            {
                self.fight(fighter.target(), target.target());
            }
            return Ok(());
        }
        if let Effect::Entry {
            effect: EntryPermanentEffect::Explore { count, protection },
            ..
        } = pending.effect
        {
            for target in legal {
                self.protect_and_explore(target, count, protection, choice);
            }
            return Ok(());
        }
        if matches!(
            pending.effect,
            Effect::Entry {
                effect: EntryPermanentEffect::Tap | EntryPermanentEffect::Untap,
                ..
            }
        ) {
            let tap = matches!(
                pending.effect,
                Effect::Entry {
                    effect: EntryPermanentEffect::Tap,
                    ..
                }
            );
            for target in legal {
                if let Some(body) = self.players[target.controller as usize]
                    .battlefield
                    .iter_mut()
                    .find(|body| body.id == target.id)
                {
                    body.set_tapped_by_effect(tap, &mut self.events);
                }
            }
            return Ok(());
        }
        self.move_targeted_permanents(
            legal,
            pending.effect.destination().expect("zone-change effect"),
        );
        Ok(())
    }

    pub(super) fn move_targeted_permanents(
        &mut self,
        legal: impl IntoIterator<Item = PermanentRef>,
        destination: Destination,
    ) {
        let departing: Vec<_> = legal
            .into_iter()
            .filter_map(|r| {
                let board = &mut self.player_mut(r.controller).battlefield;
                let index = board.iter().position(|b| b.id == r.id)?;
                Some((r.controller, board.remove(index)))
            })
            .collect();
        self.leave_together(departing, destination);
    }
}
