use super::{
    Game, ManaCost, ResolutionChoice, Restrictions, Seat, StackItem,
    board_ability::{Effect, Targets},
    stack::{AbilityKind, AbilityOrigin, StackAbility},
};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    pub(super) original: u64,
    pub(super) template: Arc<StackItem<'a>>,
    controller: Seat,
    cost: ManaCost,
    origin: Option<AbilityOrigin>,
}

impl<'a> Game<'a> {
    pub(super) fn collect_activation_copy_triggers(&mut self) {
        if self.deferring_payment_triggers || self.stack.new_activations.is_empty() {
            return;
        }
        let mut activations = std::mem::take(&mut self.stack.new_activations);
        for (seat, original) in activations.drain(..) {
            let board = &self.player(seat).battlefield;
            if !board.iter().any(|b| b.card.copy_activation.is_some()) {
                continue;
            }
            let Some((info, template)) = self.stack.ability(original) else {
                continue;
            };
            let template = Arc::new(template.clone());
            let modifiers = self.source_trigger_modifiers(&[]);
            let triggers: Vec<_> = board
                .iter()
                .filter_map(|b| {
                    let cost = b
                        .card
                        .copy_activation
                        .as_deref()
                        .copied()
                        .filter(|_| !b.card.intrinsic_abilities_removed)?;
                    Some((cost, modifiers.count(seat, b)))
                })
                .collect();
            for (cost, count) in triggers {
                self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                    StackItem::CopyActivation(Pending {
                        original,
                        template: template.clone(),
                        controller: seat,
                        cost,
                        origin: info.origin,
                    }),
                    count,
                ));
            }
        }
        self.stack.new_activations = activations;
    }

    /// Resolve a triggered offer to pay for a copy. Omit new targets to keep the original targets.
    pub fn resolve_activated_ability_copy(
        &mut self,
        pay: bool,
        targets: Option<Targets>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::CopyActivation(_))) {
            return Err("expected a triggered offer to copy an activation");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::CopyActivation { pay, targets }, None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn copy_activated_ability(
        &mut self,
        pending: Pending<'a>,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let (pay, targets) = match choice {
            ResolutionChoice::CopyActivation { pay, targets } => (Some(pay), targets),
            _ => (None, None),
        };
        if pay == Some(false) {
            return if targets.is_none() {
                Ok(())
            } else {
                Err("declining the copy leaves no targets to choose")
            };
        }
        let Some(payment) =
            self.player(pending.controller)
                .pay_ability(pending.cost, 0, Restrictions::default())
        else {
            return if pay.is_none() {
                Ok(())
            } else {
                Err("cannot pay for the ability copy")
            };
        };
        let mut copy = self
            .stack
            .ability_item(pending.original)
            .unwrap_or(&pending.template)
            .clone();
        self.spend_mana_sources(pending.controller, payment);
        if let Some(targets) = targets {
            self.retarget_ability_copy(&mut copy, targets)?;
        }
        self.stack.push_ability_copy(
            pending.controller,
            AbilityKind::Activated,
            copy,
            pending.origin,
        );
        Ok(())
    }

    fn is_artifact_ability(&self, controller: Seat, info: StackAbility) -> bool {
        info.controller == controller && info.origin.is_some_and(|origin| origin.is_artifact(self))
    }

    pub(super) fn artifact_ability_ids(&self, controller: Seat) -> impl Iterator<Item = u64> + '_ {
        self.stack
            .abilities()
            .rev()
            .filter(move |&info| self.is_artifact_ability(controller, info))
            .map(|info| info.id)
    }

    pub(super) fn artifact_ability(
        &self,
        controller: Seat,
        id: u64,
    ) -> Option<(StackAbility, &StackItem<'a>)> {
        self.stack
            .ability(id)
            .filter(|&(info, _)| self.is_artifact_ability(controller, info))
    }

    /// Resolve an ability that copies a stack ability from an artifact source.
    pub fn resolve_artifact_ability_copy(
        &mut self,
        targets: Option<Targets>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::BoardAbility(p)) if p.effect == Effect::CopyArtifactAbility)
        {
            return Err("expected an artifact ability copy");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::CopyArtifactAbility(targets), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn copy_artifact_ability(
        &mut self,
        controller: Seat,
        target: u64,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let Some((original, item)) = self.artifact_ability(controller, target) else {
            return Ok(());
        };
        let mut copy = item.clone();
        if let ResolutionChoice::CopyArtifactAbility(Some(targets)) = choice {
            self.retarget_ability_copy(&mut copy, targets)?;
        }
        self.stack
            .push_ability_copy(controller, original.kind, copy, original.origin);
        Ok(())
    }

    fn retarget_ability_copy(
        &self,
        copy: &mut StackItem<'a>,
        targets: Targets,
    ) -> Result<(), &'static str> {
        match copy {
            StackItem::BoardAbility(ability) => ability.retarget_copy(self, targets),
            StackItem::TargetedPermanents(ability) => ability.retarget_copy(self, targets),
            StackItem::Equip {
                controller,
                source,
                target,
                kind,
            } => {
                let Some(host) = self.permanent_by_ref(*source) else {
                    return Err("missing attachment source");
                };
                let Targets::One(replacement) = targets else {
                    return Err("choose one attachment target");
                };
                if replacement.controller != *controller
                    || !self.permanent_by_ref(replacement).is_some_and(|body| {
                        kind.matches(body)
                            && body.permanent_targetable_from(
                                *controller,
                                replacement.controller,
                                host.card.colors,
                            )
                    })
                {
                    return Err("illegal attachment target for the copied ability");
                }
                *target = replacement;
                Ok(())
            }
            StackItem::Damage(target, _, source) | StackItem::Prevent(target, _, source) => {
                *target = targets
                    .single()
                    .filter(|&t| source.legal_ability_target(self, t))
                    .ok_or("illegal damage target for the copied ability")?;
                Ok(())
            }
            _ => Err("cannot change the targets of this copied ability"),
        }
    }
}
