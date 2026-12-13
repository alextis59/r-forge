//! Token copies retain the source's copiable values, including characteristic-defining abilities.
use super::{
    Card, Game, ManaCost, Outcome, ResolutionChoice, Restrictions, Seat, StackItem,
    animation::Animation, control::Visit, counters::EntryOrigin, depths::PermanentRef,
};
use std::sync::Arc;

/// Exceptions applied to the copiable values of each face of a token.
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub struct Characteristics<'a> {
    pub(crate) subtype: &'a str,
    pub(crate) colors: u8,
    pub(crate) power: u16,
    pub(crate) toughness: u16,
    pub(crate) nonlegendary: bool,
    pub(crate) replace_creature_types: bool,
    pub(crate) replace_colors: bool,
}

impl Characteristics<'_> {
    pub(super) fn apply(self, card: &mut Card) {
        card.modify_copiable_faces(|face| {
            let mut types = Vec::new();
            let mut original = face.current_types().split_ascii_whitespace().peekable();
            while let Some(ty) = original.next() {
                if self.nonlegendary && ty == "Legendary" {
                    continue;
                }
                if self.replace_creature_types {
                    if ty == "Time" && original.peek() == Some(&"Lord") {
                        original.next();
                        continue;
                    }
                    if super::animation::creature_type(ty) {
                        continue;
                    }
                }
                types.push(ty);
            }
            if (!self.replace_creature_types
                || types.contains(&"Creature")
                || types.contains(&"Kindred")
                || types.contains(&"Tribal"))
                && !types.contains(&self.subtype)
            {
                types.push(self.subtype);
            }
            face.battlefield_types = Some(types.join(" ").into());
            if self.nonlegendary {
                face.legendary = false;
            }
            if self.replace_creature_types {
                face.all_creature_types = false;
            }
            if self.replace_colors {
                face.colors = self.colors;
            } else {
                face.colors |= self.colors;
            }
            if let super::Permanent::Creature {
                power, toughness, ..
            } = &mut face.permanent
            {
                *power = self.power;
                *toughness = self.toughness;
                face.defined_stats = None;
            }
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CopyEffect {
    Plain,
    CopiableHasteSacrifice,
    CopiableHasteExile,
    GrantedHasteSacrifice,
    GrantedHasteExile,
    ArtifactHasteExile,
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    pub source: PermanentRef,
    pub copy: Box<Card<'a>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaidEntryCopy<'a> {
    pub(crate) cost: ManaCost,
    pub(crate) animation: Arc<Animation<'a>>,
}

#[derive(Clone, Debug)]
pub(super) struct EnteringCopy<'a> {
    pub controller: Seat,
    pub entrant: Visit,
    pub snapshot: Arc<Card<'a>>,
    pub rule: PaidEntryCopy<'a>,
}

#[derive(PartialEq, Clone, Debug)]
pub(super) struct DelayedTokens {
    pub visits: Vec<super::control::Visit>,
    pub sacrifice_by: Option<Seat>,
}

impl<'a> Game<'a> {
    /// Choose whether to pay for a token copy made by the resolving entry trigger.
    pub fn resolve_top_paying_for_entry_copy(&mut self, pay: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::CopyEnteringPermanent(_))) {
            return Err("expected an entry copy payment");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::PayForEntryCopy(pay), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_entry_copy_trigger(
        &mut self,
        pending: EnteringCopy<'a>,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let pay = match selection {
            ResolutionChoice::PayForEntryCopy(pay) => Some(pay),
            _ => None,
        };
        if pay == Some(false) {
            return Ok(());
        }
        let seat = pending.controller;
        let Some(payment) = self
            .player(seat)
            .pay_ability(pending.rule.cost, 0, Default::default())
        else {
            return if pay == Some(true) {
                Err("cannot pay for the entry copy")
            } else {
                Ok(())
            };
        };
        self.spend_mana_sources(seat, payment);
        let copy = match pending.entrant.last_known(self) {
            Some(body) => body.copiable_characteristics(),
            None => Arc::unwrap_or_clone(pending.snapshot),
        };
        let first = self.player(seat).next_permanent;
        self.create_token_copies(seat, copy, CopyEffect::Plain, 1)?;
        let tokens: Vec<_> = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.id >= first && b.card.is_token && !b.card.has_type("Creature"))
            .map(|b| PermanentRef {
                controller: seat,
                id: b.id,
            })
            .collect();
        for token in tokens {
            self.resolve_animation(token, Arc::clone(&pending.rule.animation));
        }
        Ok(())
    }

    fn copy_payment(&self, source: PermanentRef, discard: usize) -> Option<super::PaymentPlan> {
        let p = self.player(source.controller);
        let index = p
            .battlefield
            .iter()
            .position(|b| b.id == source.id && self.nonmana_activation_allowed(&b.card))?;
        let cost = p.battlefield[index].card.discard_to_copy.as_deref()?;
        p.pay_source_ability(
            source.id,
            *cost,
            0,
            Restrictions {
                protected_hand_card: Some(discard),
                no_sacrifice: &[index],
                ..Default::default()
            },
        )
    }
    pub fn activate_discard_to_copy(
        &mut self,
        source: PermanentRef,
        discard: usize,
    ) -> Result<(), &'static str> {
        let seat = source.controller;
        if self.outcome != Outcome::InProgress || discard >= self.player(seat).hand.len() {
            return Err("cannot discard to copy");
        }
        let payment = self
            .copy_payment(source, discard)
            .ok_or("cannot pay for token copy")?;
        let copy = Box::new(
            self.permanent_by_ref(source)
                .unwrap()
                .copyable_card()
                .copy_characteristics(),
        );
        let discard = discard - payment.exiles_before(discard);
        self.spend_mana_sources(seat, payment);
        let cost = self.player_mut(seat).hand.remove(discard);
        self.stack
            .activate(seat, StackItem::CopySelfToken(Pending { source, copy }));
        self.discard_one(seat, cost);
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }
    pub(super) fn resolve_copy_token(&mut self, pending: Pending<'a>) -> Result<(), &'static str> {
        let seat = pending.source.controller;
        let card = if let Some(body) = self.permanent_by_ref(pending.source) {
            body.copyable_card().copy_characteristics()
        } else {
            *pending.copy
        };
        self.create_token_copies(seat, card, CopyEffect::Plain, 1)
    }

    pub(super) fn create_token_copies(
        &mut self,
        seat: Seat,
        mut card: Card<'a>,
        effect: CopyEffect,
        amount: usize,
    ) -> Result<(), &'static str> {
        let count = self.token_count(seat, amount)?;
        card.game_id = None;
        card.zone_changes = 0;
        card.escaped = false;
        card.colors = card.colors_before_reanimation.take().unwrap_or(card.colors);
        card.owner = Some(seat);
        card.commander = None;
        card.is_token = true;
        if let Some(faces) = &mut card.transforming {
            faces.copied_permanent = true;
        }
        card.change_face(card.is_transformed());
        match effect {
            CopyEffect::Plain
            | CopyEffect::GrantedHasteSacrifice
            | CopyEffect::GrantedHasteExile => {}
            CopyEffect::CopiableHasteSacrifice | CopyEffect::CopiableHasteExile => {
                card.add_copiable_haste()
            }
            CopyEffect::ArtifactHasteExile => card.add_copiable_types("Artifact"),
        }
        let first = self.player(seat).next_permanent;
        self.enter_permanents(seat, card, false, count, EntryOrigin::Token);
        match effect {
            CopyEffect::Plain => {}
            CopyEffect::CopiableHasteSacrifice | CopyEffect::CopiableHasteExile => {
                let sacrifice = (effect == CopyEffect::CopiableHasteSacrifice).then_some(seat);
                self.delay_token_removal(seat, seat, first, sacrifice);
            }
            CopyEffect::ArtifactHasteExile
            | CopyEffect::GrantedHasteSacrifice
            | CopyEffect::GrantedHasteExile => {
                for b in self
                    .player_mut(seat)
                    .battlefield
                    .iter_mut()
                    .filter(|b| b.id >= first && b.card.is_token)
                {
                    // Forge grants PumpKeywords for the life of the token unless PumpDuration is set.
                    b.effect_haste = true;
                }
                let sacrifice = (effect == CopyEffect::GrantedHasteSacrifice).then_some(seat);
                self.delay_token_removal(seat, seat, first, sacrifice);
            }
        }
        Ok(())
    }

    pub(super) fn delay_token_removal(
        &mut self,
        activator: Seat,
        controller: Seat,
        first: u64,
        sacrifice_by: Option<Seat>,
    ) {
        let visits: Vec<_> = self
            .player(controller)
            .battlefield
            .iter()
            .filter(|b| b.id >= first && b.card.is_token)
            .filter_map(super::control::Visit::of)
            .collect();
        self.end_step_tokens[activator as usize].push(DelayedTokens {
            visits,
            sacrifice_by,
        });
    }

    pub(super) fn remove_delayed_tokens(&mut self, tokens: DelayedTokens) {
        let mut leaving = Vec::new();
        for &seat in self.seats() {
            if tokens.sacrifice_by.is_some_and(|s| s != seat) {
                continue;
            }
            self.player_mut(seat).battlefield.retain(|b| {
                if super::control::Visit::of(b).is_some_and(|v| tokens.visits.contains(&v)) {
                    leaving.push((seat, b.clone()));
                    false
                } else {
                    true
                }
            });
        }
        self.leave_together(
            leaving,
            if tokens.sacrifice_by.is_some() {
                super::Destination::Graveyard
            } else {
                super::Destination::Exile
            },
        );
    }
    pub(crate) fn discard_copy_plays(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (PermanentRef, usize)> + '_ {
        let p = self.player(seat);
        p.battlefield
            .iter()
            .filter(|b| b.card.discard_to_copy.is_some())
            .flat_map(move |b| {
                let source = PermanentRef {
                    controller: seat,
                    id: b.id,
                };
                (0..p.hand.len())
                    .filter_map(move |i| self.copy_payment(source, i).map(|_| (source, i)))
            })
    }
    pub(crate) fn preferred_discard_copy(&self, seat: Seat) -> Option<(PermanentRef, usize)> {
        let mut plays = self.discard_copy_plays(seat).peekable();
        plays.peek()?;
        let mut best = crate::state_evaluator::game_position(self, seat).strategic;
        let mut pick = None;
        for (source, discard) in plays {
            if let Ok(score) =
                self.score_one_play(seat, |g| g.activate_discard_to_copy(source, discard))
                && score.strategic > best
            {
                best = score.strategic;
                pick = Some((source, discard));
            }
        }
        pick
    }
}
