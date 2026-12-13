//! Stack copies inherit the original choices. A controller may change legal targets.
use super::{Card, Effect, Game, ResolutionChoice, Seat, Spell, StackItem, Target};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) struct CopyTargets<'c> {
    target: Target,
    modes: &'c [super::modal::ModeChoice],
    division: &'c [(Target, u16)],
    permanents: &'c [super::depths::PermanentRef],
    graveyard: &'c [super::cauldron::GraveyardCard],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChainCopy {
    AfterDiscard,
    AfterDestruction,
}

impl ChainCopy {
    fn recipient(self, target: Target) -> Option<Seat> {
        match (self, target) {
            (Self::AfterDiscard, Target::Player(seat))
            | (
                Self::AfterDestruction,
                Target::Creature {
                    controller: seat, ..
                },
            ) => Some(seat),
            _ => None,
        }
    }
}

fn target_or_controller(target: Target) -> Option<Seat> {
    match target {
        Target::Player(seat)
        | Target::Creature {
            controller: seat, ..
        } => Some(seat),
        _ => None,
    }
}

impl Card<'_> {
    pub fn repeated_effect_wastes_target(&self) -> bool {
        crate::ability::front(self.script)
            .filter_map(|l| l.strip_prefix("A:"))
            .find_map(|l| crate::ability::field(l, "SP"))
            .is_some_and(|api| {
                matches!(
                    api,
                    "Counter" | "Tap" | "TapAll" | "Untap" | "ChangeZone" | "Destroy" | "Sacrifice"
                )
            })
    }
}
impl<'a> Game<'a> {
    fn legal_chain_copy_target(&self, seat: Seat, original: &Spell, target: Target) -> bool {
        target == original.target
            || target_or_controller(target).is_some_and(|p| self.seats().contains(&p))
                && self.valid_spell_target(seat, &original.card, target, original.mana)
    }

    /// Resolve a chain that offers a card discard. Choosing a target also accepts the copy.
    pub fn resolve_discard_to_copy(
        &mut self,
        discard: Option<usize>,
        target: Option<Target>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Spell(s)) if s.card.spell.contains(&Effect::OfferDiscardToCopy))
        {
            return Err("expected a spell offering to discard for a copy");
        }
        if target.is_some() && discard.is_none() {
            return Err("discard a card to create the copy");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::DiscardForCopy { discard, target }, None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn offer_discard_to_copy(
        &mut self,
        original: &Spell<'a>,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let Some(seat) = target_or_controller(original.target) else {
            return Ok(());
        };
        let (discard, target) = match selection {
            ResolutionChoice::DiscardForCopy { discard, target } => (discard, target),
            _ => {
                if self.player(seat).hand.is_empty() {
                    return Ok(());
                }
                let Some(target) = self.exile_target(seat, &original.card).filter(|&target| {
                    target_or_controller(target).is_some_and(|p| !self.allied(seat, p))
                }) else {
                    return Ok(());
                };
                (self.choose_discards(seat, 1).first().copied(), Some(target))
            }
        };
        if let Some(discard) = discard {
            if target.is_some_and(|target| !self.legal_chain_copy_target(seat, original, target)) {
                return Err("invalid chain copy target");
            }
            self.discard_cards(seat, 1, &[discard])?;
            if let Some(target) = target {
                self.push_spell_copy(seat, original, target);
            }
        }
        Ok(())
    }

    /// Resolve a chain with an explicit copy target, or decline the copy with `None`.
    /// When supplied, `discards` contains the target player's required hand selections.
    pub fn resolve_free_chain_copy(
        &mut self,
        copy: Option<Target>,
        discards: Option<&[usize]>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a spell offering a copy");
        };
        let rule = spell
            .card
            .spell
            .iter()
            .find_map(|effect| match effect {
                Effect::OfferFreeChainCopy(rule) => Some(*rule),
                _ => None,
            })
            .ok_or("expected a spell offering a free copy")?;
        if discards.is_some() && rule != ChainCopy::AfterDiscard {
            return Err("resolving spell does not ask for a discard");
        }
        let mut next = self.clone();
        let mut choose = |_: &[Card<'a>], _: usize| discards.unwrap_or_default().to_vec();
        let hand_choice = if discards.is_some() {
            Some(super::HandChoice::Discard(&mut choose))
        } else {
            None
        };
        next.resolve_top_choices(ResolutionChoice::FreeChainCopy(copy), hand_choice)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn offer_free_chain_copy(
        &mut self,
        original: &Spell<'a>,
        rule: ChainCopy,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let Some(controller) = rule.recipient(original.target) else {
            return Ok(());
        };
        let target = match selection {
            ResolutionChoice::FreeChainCopy(choice) => choice,
            _ => self.free_chain_target(controller, original, rule),
        };
        if let Some(target) = target {
            if !self.legal_chain_copy_target(controller, original, target) {
                return Err("invalid chain copy target");
            }
            self.push_spell_copy(controller, original, target);
        }
        Ok(())
    }

    fn free_chain_target(
        &self,
        controller: Seat,
        original: &Spell,
        rule: ChainCopy,
    ) -> Option<Target> {
        match rule {
            ChainCopy::AfterDiscard => {
                if !self.player(controller).hand.is_empty() {
                    return None;
                }
                // Skip an empty-handed opponent to avoid a copy loop that changes neither hand.
                self.opponents(controller)
                    .find(|&seat| {
                        !self.player(seat).hand.is_empty() && self.legal_discard_target(seat)
                    })
                    .map(Target::Player)
            }
            ChainCopy::AfterDestruction => {
                let lands = self
                    .player(controller)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.is_land())
                    .count();
                let opposing = self.opponents(controller).flat_map(|seat| {
                    self.player(seat)
                        .battlefield
                        .iter()
                        .filter(|b| !b.card.has_type("Creature"))
                        .map(move |b| (seat, b))
                });
                if lands <= opposing.clone().count() + 2 {
                    return None;
                }
                opposing
                    .filter_map(|(seat, b)| {
                        let target = Target::Creature {
                            controller: seat,
                            id: b.id,
                        };
                        self.valid_spell_target(controller, &original.card, target, original.mana)
                            .then_some((b.card.printed_mana_value(), target))
                    })
                    .min_by_key(|&(value, _)| value)
                    .map(|(_, target)| target)
            }
        }
    }

    /// Resolve a spell that offers its target a mana payment and then an optional copy.
    pub fn resolve_paid_copy(
        &mut self,
        pay: bool,
        target: Option<Target>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(s)) = self.stack.last() else {
            return Err("expected a spell");
        };
        let cost = s
            .card
            .spell
            .iter()
            .find_map(|e| match e {
                Effect::OfferPaidCopy(cost) => Some(*cost),
                _ => None,
            })
            .ok_or("expected a spell with a copy payment")?;
        let seat = target_or_controller(s.target).ok_or("expected a player or permanent target")?;
        if pay
            && self
                .player(seat)
                .pay_ability(cost, 0, Default::default())
                .is_none()
            || target.is_some_and(|t| {
                !pay || t != s.target && !self.valid_spell_target(seat, &s.card, t, s.mana)
            })
        {
            return Err("invalid payment or copy target");
        }
        self.resolve_top_choices(super::ResolutionChoice::PaidCopy { pay, target }, None)
    }

    pub(super) fn offer_paid_copy(
        &mut self,
        original: &Spell<'a>,
        cost: super::ManaCost,
        selection: &super::ResolutionChoice,
    ) {
        let Some(seat) = target_or_controller(original.target) else {
            return;
        };
        if matches!(
            selection,
            super::ResolutionChoice::PaidCopy { pay: false, .. }
        ) {
            return;
        }
        let Some(payment) = self.player(seat).pay_ability(cost, 0, Default::default()) else {
            return;
        };
        let target = match selection {
            super::ResolutionChoice::PaidCopy { target, .. } => *target,
            _ => {
                let Some(t) = self.exile_target(seat, &original.card) else {
                    return;
                };
                Some(t)
            }
        };
        self.spend_mana_sources(seat, payment);
        if let Some(t) = target {
            self.push_spell_copy(seat, original, t);
        }
    }

    /// Return a different target only when another copy or the original already uses this one.
    pub fn alternative_copy_target(
        &self,
        seat: Seat,
        spell_id: u64,
        current: Target,
    ) -> Option<Target> {
        self.retarget_copy(seat, self.spell(spell_id)?, current)
    }

    pub(super) fn retarget_copy(
        &self,
        seat: Seat,
        spell: &Spell<'a>,
        current: Target,
    ) -> Option<Target> {
        if current == Target::None
            || !spell.card.repeated_effect_wastes_target()
            || !spell.modes.is_empty()
            || spell.division.len() > 1
            || !spell.permanent_targets.is_empty()
        {
            return None;
        }
        let taken: HashSet<_> = self
            .stack
            .iter()
            .filter_map(|item| match item {
                StackItem::Spell(s) if s.card.name == spell.card.name => Some(s.recipients()),
                _ => None,
            })
            .flatten()
            .collect();
        if !taken.contains(&current) {
            return None;
        }
        if spell
            .card
            .spell
            .iter()
            .any(|e| matches!(e, Effect::Counter(..)))
        {
            self.stack.iter().rev().find_map(|item| {
                let StackItem::Spell(s) = item else {
                    return None;
                };
                let target = Target::Spell(s.id);
                (s.card.name != spell.card.name
                    && !taken.contains(&target)
                    && self.valid_spell_target(seat, &spell.card, target, spell.mana))
                .then_some(target)
            })
        } else {
            self.alternative_spell_targets(seat, &spell.card, current, 30)
                .into_iter()
                .find(|t| !taken.contains(t))
        }
    }

    pub fn resolve_copy_spell(&mut self, target: Target) -> Result<(), &'static str> {
        if target == Target::None {
            self.resolve_copy_spell_targets(&[])
        } else if let Target::Gift {
            recipient,
            permanent,
        } = target
        {
            self.resolve_copy_spell_targets(&[Target::Player(recipient), permanent.target()])
        } else {
            self.resolve_copy_spell_targets(&[target])
        }
    }

    /// New targets are in announcement order. The slots, modes, X and division of the original are retained.
    pub fn resolve_copy_spell_targets(&mut self, targets: &[Target]) -> Result<(), &'static str> {
        let Some(StackItem::Spell(copy_spell)) = self.stack.last() else {
            return Err("expected a copy spell");
        };
        if !copy_spell
            .card
            .spell
            .contains(&Effect::CopyInstantOrSorcery)
        {
            return Err("expected a copy spell");
        }
        let Target::Spell(id) = copy_spell.target else {
            return Err("missing original spell");
        };
        let caster = copy_spell.caster;
        let mut copy = self
            .spell(id)
            .ok_or("original spell left the stack")?
            .clone();
        let count = copy.recipients().filter(|t| *t != Target::None).count();
        if targets.len() != count {
            return Err("copy must keep its number of targets");
        }
        let distinct = |slice: &[Target]| {
            slice
                .iter()
                .enumerate()
                .all(|(i, t)| !slice[..i].contains(t))
        };
        if let Some(modal) = copy.card.choice_spec() {
            let mut used = 0;
            for mode in &mut copy.modes {
                let (previous, remaining) = targets.split_at(used);
                let next = &remaining[..mode.targets.len()];
                used += next.len();
                if modal.modes[mode.index].unique_from_previous
                    && next.iter().any(|t| previous.contains(t))
                {
                    return Err("targets in different clauses must be distinct");
                }
                if !distinct(next) {
                    return Err("duplicate target within a mode");
                }
                for (i, ((old, _), &new)) in mode.targets.iter_mut().zip(next).enumerate() {
                    if new != *old
                        && !modal.modes[mode.index].target.permits_copy_target(
                            i,
                            self,
                            caster,
                            copy.card.colors,
                            new,
                            copy.card.x_paid,
                        )
                    {
                        return Err("invalid copy target for mode");
                    }
                    *old = new;
                }
            }
        } else if !copy.graveyard_targets.is_empty() {
            if !distinct(targets) {
                return Err("duplicate graveyard target");
            }
            let rule = copy
                .card
                .reanimation()
                .expect("graveyard targets belong to a reanimation spell");
            let mut retained_values = HashSet::new();
            for (&old, &new) in copy.graveyard_targets.iter().zip(targets) {
                if new == old.target()
                    && let Some(card) = self
                        .player(old.owner)
                        .graveyard
                        .iter()
                        .find(|card| card.graveyard_id == Some(old.id))
                {
                    retained_values.insert(card.printed_mana_value());
                }
            }
            for (old, &new) in copy.graveyard_targets.iter_mut().zip(targets) {
                if new == old.target() {
                    continue;
                }
                let chosen = super::cauldron::GraveyardCard::from_target(new)
                    .ok_or("expected a graveyard target")?;
                let card = rule
                    .eligible_target(self, caster, chosen, copy.card.x_paid)
                    .ok_or("invalid graveyard copy target")?;
                if !retained_values.insert(card.printed_mana_value()) {
                    return Err("graveyard copy targets must have distinct mana values");
                }
                *old = chosen;
            }
        } else if !copy.permanent_targets.is_empty() {
            if !distinct(targets) {
                return Err("duplicate permanent target");
            }
            for (old, &new) in copy.permanent_targets.iter_mut().zip(targets) {
                let Target::Creature { controller, id } = new else {
                    return Err("expected a permanent");
                };
                let chosen = super::depths::PermanentRef { controller, id };
                if chosen != *old && !self.legal_permanent_target(caster, &copy.card, chosen) {
                    return Err("invalid permanent target");
                }
                *old = chosen;
            }
        } else if !copy.division.is_empty() {
            if !distinct(targets) {
                return Err("duplicate divided damage target");
            }
            for ((old, _), &new) in copy.division.iter_mut().zip(targets) {
                if new == Target::None
                    || new != *old && !self.valid_spell_target(caster, &copy.card, new, copy.mana)
                {
                    return Err("invalid divided damage target");
                }
                *old = new;
            }
            copy.target = copy.division[0].0;
        } else if let Target::Gift {
            recipient,
            permanent,
        } = copy.target
        {
            let [Target::Player(player), Target::Creature { controller, id }] = targets else {
                return Err("a gift targets a player and a permanent");
            };
            let body = super::depths::PermanentRef {
                controller: *controller,
                id: *id,
            };
            let new = Target::Gift {
                recipient: *player,
                permanent: body,
            };
            let (player_legal, body_legal) = self.gift_legality(caster, &copy.card, new);
            if (*player != recipient && !player_legal) || (body != permanent && !body_legal) {
                return Err("invalid gift copy targets");
            }
            copy.target = new;
        } else if let Some(&new) = targets.first() {
            if new == Target::None
                || new != copy.target
                    && !self.valid_spell_target(caster, &copy.card, new, copy.mana)
                || new != copy.target
                    && copy.card.bounce_exact_x().is_some()
                    && !self.bounce_legal(caster, &copy.card, new, Some(copy.card.x_paid))
            {
                return Err("invalid copy target");
            }
            copy.target = new;
        }
        self.resolve_top_choices(
            ResolutionChoice::CopyOf(CopyTargets {
                target: copy.target,
                modes: &copy.modes,
                division: &copy.division,
                permanents: &copy.permanent_targets,
                graveyard: &copy.graveyard_targets,
            }),
            None,
        )
    }

    pub(super) fn push_targeted_copy(
        &mut self,
        caster: Seat,
        id: u64,
        choices: Option<CopyTargets>,
    ) {
        let Some(mut original) = self.spell(id).cloned() else {
            return;
        };
        let target = if let Some(choices) = choices {
            original.modes.clone_from_slice(choices.modes);
            original.division.copy_from_slice(choices.division);
            original
                .permanent_targets
                .copy_from_slice(choices.permanents);
            original
                .graveyard_targets
                .copy_from_slice(choices.graveyard);
            choices.target
        } else {
            self.retarget_copy(caster, &original, original.target)
                .unwrap_or(original.target)
        };
        self.push_spell_copy(caster, &original, target);
    }

    /// Compare copying the top spell with passing. Resolve both choices on private boards.
    pub(super) fn choose_copy_response(&self) -> Option<(Seat, usize, Target)> {
        let StackItem::Spell(original) = self.stack.last()? else {
            return None;
        };
        if (!original.card.has_type("Instant") && !original.card.has_type("Sorcery"))
            || original.card.spell.contains(&Effect::CopyInstantOrSorcery)
        {
            return None;
        }
        let target = Target::Spell(original.id);
        for seat in [original.caster, original.caster.opponent()] {
            let Some((index, _)) = self.player(seat).hand.iter().enumerate().find(|(i, c)| {
                c.spell.contains(&Effect::CopyInstantOrSorcery)
                    && self
                        .payment_from_x(seat, super::CastFrom::Hand(*i), target, 0, true)
                        .is_ok()
            }) else {
                continue;
            };
            let mut pass = self.simulation_copy(super::SimulationKind::Standard, true);
            let mut cast = pass.clone();
            if cast
                .cast_with_priority(seat, super::CastFrom::Hand(index), target, 0)
                .is_ok()
                && cast.resolve_stack().is_ok()
                && pass.resolve_stack().is_ok()
                && crate::duel::position_value(&cast, seat)
                    > crate::duel::position_value(&pass, seat)
            {
                return Some((seat, index, target));
            }
        }
        None
    }

    pub(super) fn push_spell_copy(&mut self, caster: Seat, original: &Spell<'a>, target: Target) {
        let mut copy = original.clone();
        copy.caster = caster;
        copy.card.owner = Some(caster);
        copy.card.commander = None;
        copy.card
            .apply_stack_enchantment(self.enchants_nonlands(caster));
        copy.card.clear_hidden_on_copy();
        copy.card.beheld_card = None;
        copy.card.delve_cards = None;
        copy.card.game_id = Some(self.next_card_id());
        copy.card.perpetual = Default::default();
        copy.id = self.next_spell;
        self.next_spell += 1;
        copy.target = target;
        if let Some(first) = copy.division.first_mut() {
            first.0 = target;
        }
        copy.copied = true;
        copy.bloodthirst_granted = 0;
        copy.card.phyrexian_life_paid = 0;
        copy.card.cast_mana = Default::default();
        self.stack.begin_target_batch();
        self.queue_spell_copy_triggers(caster, &copy.card);
        self.stack.push_spell(Box::new(copy));
        self.stack.finish_target_batch(self.active);
    }
}
