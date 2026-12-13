//! Permanent artifact type changes and control effects last through the current battlefield visit.
use super::{
    Game, ManaCost, Outcome, PaymentPlan, Restrictions, Seat, StackItem, control::Visit,
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    MakeArtifact,
    GainControl,
}
#[derive(Clone, Default, Debug, Eq, PartialEq)]
pub struct Abilities {
    pub make: Option<ManaCost>,
    pub gain: Option<ManaCost>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Play {
    pub source: PermanentRef,
    pub target: PermanentRef,
    pub action: Action,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    actor: Seat,
    source: Visit,
    pub(super) target: Visit,
    colors: u8,
    action: Action,
}
impl Action {
    fn legal(self, game: &Game, target: PermanentRef, actor: Seat, colors: u8) -> bool {
        game.permanent_by_ref(target).is_some_and(|b| {
            (self == Self::MakeArtifact || b.card.has_type("Artifact"))
                && b.permanent_targetable_from(actor, target.controller, colors)
        })
    }
}
impl Game<'_> {
    fn artifact_control_payment(&self, play: Play) -> Option<(Pending, PaymentPlan)> {
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let actor = play.source.controller;
        let host = self.nonmana_source(play.source.controller, play.source.id)?;
        let abilities = host.card.artifact_control.as_deref()?;
        let cost = match play.action {
            Action::MakeArtifact => abilities.make?,
            Action::GainControl => abilities.gain?,
        };
        if !play
            .action
            .legal(self, play.target, actor, host.card.colors)
        {
            return None;
        }
        let pending = Pending {
            actor,
            action: play.action,
            source: Visit::of(host)?,
            target: Visit::of(self.permanent_by_ref(play.target)?)?,
            colors: host.card.colors,
        };
        let payment =
            self.player(actor)
                .pay_source_ability(host.id, cost, 0, Restrictions::default())?;
        Some((pending, payment))
    }
    pub fn activate_artifact_control(&mut self, play: Play) -> Result<(), &'static str> {
        let (pending, payment) = self
            .artifact_control_payment(play)
            .ok_or("illegal artifact ability or insufficient mana")?;
        self.spend_mana_sources(pending.actor, payment);
        self.stack
            .activate(pending.actor, StackItem::ArtifactControl(pending));
        self.check_losses();
        Ok(())
    }
    pub(crate) fn artifact_control_plays(&self, seat: Seat) -> impl Iterator<Item = Play> + '_ {
        let p = self.player(seat);
        p.battlefield
            .iter()
            .filter(|b| b.card.artifact_control.is_some())
            .flat_map(move |host| {
                let source = PermanentRef {
                    controller: seat,
                    id: host.id,
                };
                self.player(seat.opponent())
                    .battlefield
                    .iter()
                    .filter_map(move |b| {
                        let action = if b.card.has_type("Artifact") {
                            Action::GainControl
                        } else {
                            Action::MakeArtifact
                        };
                        let play = Play {
                            source,
                            target: PermanentRef {
                                controller: seat.opponent(),
                                id: b.id,
                            },
                            action,
                        };
                        self.artifact_control_payment(play)
                            .is_some()
                            .then_some(play)
                    })
            })
    }
    pub(crate) fn preferred_artifact_control(&self, seat: Seat) -> Option<Play> {
        self.artifact_control_plays(seat).max_by_key(|p| {
            (
                p.action == Action::GainControl,
                crate::state_evaluator::deploy_value(
                    &self.permanent_by_ref(p.target).unwrap().card,
                ),
            )
        })
    }
    pub(super) fn resolve_artifact_control(&mut self, pending: Pending) {
        let Some(target) = pending.target.find(self) else {
            return;
        };
        let colors = pending
            .source
            .find(self)
            .and_then(|r| self.permanent_by_ref(r))
            .map_or(pending.colors, |b| b.card.colors);
        if !pending.action.legal(self, target, pending.actor, colors) {
            return;
        }
        match pending.action {
            Action::MakeArtifact => {
                let order = self.land_effects.clone();
                let stamp = self.land_animation_stamps;
                let b = self
                    .player_mut(target.controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == target.id)
                    .unwrap();
                b.artifact_type_effect = true;
                b.apply_land_types(&order, stamp);
                self.refresh_reflected_mana();
            }
            Action::GainControl => self.gain_control(target, pending.actor, false),
        }
    }
}
