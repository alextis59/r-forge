//! Modal triggered abilities announce their modes and targets before priority.
use super::{ModeAction, ModeChoice, SpellChoiceSpec};
use crate::game::{
    Card, Game, InPlay, ResolutionChoice, Seat, StackItem, card_identity::CardId,
    damage::DamageSource,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub(in crate::game) struct ModeSource<'a> {
    pub(in crate::game) name: &'a str,
    pub(in crate::game) card_id: Option<CardId>,
    pub(in crate::game) edition: &'a str,
    pub(in crate::game) x: u16,
    pub(in crate::game) damage: DamageSource,
}

impl<'a> ModeSource<'a> {
    pub(in crate::game) fn new(card: &Card<'a>, damage: DamageSource) -> Self {
        Self {
            name: card.name,
            card_id: card.game_id,
            edition: card.edition,
            x: card.x_paid,
            damage,
        }
    }
}

#[derive(Clone, Debug)]
pub(in crate::game) struct TriggeredModes<'a> {
    pub(in crate::game) controller: Seat,
    pub(in crate::game) source: ModeSource<'a>,
    pub(in crate::game) spec: Arc<SpellChoiceSpec<'a>>,
    pub(in crate::game) choices: Option<Vec<ModeChoice>>,
    pub(in crate::game) needs_no_tapped_lands: bool,
}

impl<'a> TriggeredModes<'a> {
    pub(in crate::game) fn new(
        controller: Seat,
        host: &InPlay<'a>,
        spec: &Arc<SpellChoiceSpec<'a>>,
        needs_no_tapped_lands: bool,
    ) -> Self {
        Self {
            controller,
            source: ModeSource::new(&host.card, DamageSource::permanent(controller, host)),
            spec: spec.clone(),
            choices: None,
            needs_no_tapped_lands,
        }
    }

    pub(in crate::game) fn announce(&mut self, game: &Game<'a>) -> bool {
        if self.choices.is_some() {
            return true;
        }
        let Self {
            controller,
            source,
            spec,
            ..
        } = self;
        let (controller, source) = (*controller, *source);
        let mut best = None;
        let mut best_score = (false, i64::MIN, 0);
        let protection = source.damage.at_resolution(game).protection_source;
        spec.visit_choices(game, controller, source.damage.colors, source.x, |choices| {
            if choices.iter().flat_map(|c| &c.targets).any(|&(target, _)| {
                game.protected_against(target, protection)
            }) {
                return true;
            }
            if crate::ai_timeout::check().is_err() {
                if best.is_none() {
                    best = Some(choices.to_vec());
                }
                return false;
            }
            let repeats_copy = choices.iter().any(|choice| {
                spec.modes[choice.index].actions.contains(&ModeAction::SetTapped(false))
                    && choice.targets.iter().any(|&(target, _)| {
                        matches!(target, super::Target::Creature { controller: owner, id } if owner == controller
                            && game.player(owner).battlefield.iter().any(|b| b.id == id && game.untap_enables_token_copy(owner, b)))
                    })
            });
            if best_score.0 && !repeats_copy {
                return true;
            }
            let mut after = game.clone();
            if after
                .resolve_modes(controller, spec, source, choices, ResolutionChoice::Auto)
                .is_ok()
            {
                after.check_losses();
                let score = (
                    repeats_copy,
                    crate::state_evaluator::game_position(&after, controller).strategic,
                    after.player(controller).tickets,
                );
                if best.is_none() || score > best_score {
                    best_score = score;
                    best = Some(choices.to_vec());
                }
            }
            true
        });
        self.choices = best;
        self.choices.is_some()
    }
}

impl<'a> Game<'a> {
    pub(in crate::game) fn announce_entry_modes(
        &self,
        controller: Seat,
        host: &InPlay<'a>,
        spec: &Arc<SpellChoiceSpec<'a>>,
        needs_no_tapped_lands: bool,
    ) -> Option<TriggeredModes<'a>> {
        let mut trigger = TriggeredModes::new(controller, host, spec, needs_no_tapped_lands);
        trigger.announce(self).then_some(trigger)
    }

    /// Set all modes and targets as part of the trigger's announcement.
    pub fn choose_entry_modes(&mut self, choices: &[ModeChoice]) -> Result<(), &'static str> {
        self.choose_triggered_modes(choices)
    }

    pub fn choose_triggered_modes(&mut self, choices: &[ModeChoice]) -> Result<(), &'static str> {
        let Some(StackItem::TriggeredModes(pending)) = self.stack.announced() else {
            return Err("expected a modal trigger");
        };
        let damage = pending.source.damage.at_resolution(self);
        if !pending.spec.valid_choices(
            self,
            pending.controller,
            damage.colors,
            choices,
            pending.source.x,
        ) || choices
            .iter()
            .flat_map(|c| &c.targets)
            .any(|&(target, _)| self.protected_against(target, damage.protection_source))
        {
            return Err("illegal triggered modes or targets");
        }
        self.stack.revise_targets(|item| {
            let StackItem::TriggeredModes(pending) = item else {
                unreachable!()
            };
            pending.choices = Some(choices.to_vec());
        });
        Ok(())
    }
}
