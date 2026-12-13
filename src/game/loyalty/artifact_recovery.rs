use super::{Effect, Game, InPlay, Pending, Seat, StackItem, Targets};
use crate::game::{
    Card, Destination, GameLogEntry, ResolutionChoice, card_identity::CardId, depths::PermanentRef,
};

#[derive(Clone, Copy)]
enum Origin {
    Sideboard,
    Exile,
}

impl InPlay<'_> {
    pub(super) fn is_noncreature_artifact(&self) -> bool {
        self.card.has_type("Artifact") && !self.card.has_type("Creature")
    }
}

impl<'a> Game<'a> {
    pub(super) fn choose_artifact_to_animate(&self, seat: Seat, colors: u8) -> Targets {
        self.seats()
            .iter()
            .flat_map(|&controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .map(move |body| (controller, body))
            })
            .filter(|&(controller, body)| {
                body.is_noncreature_artifact()
                    && body.permanent_targetable_from(seat, controller, colors)
            })
            .filter_map(|(controller, body)| {
                let mana_value = body.card.printed_mana_value();
                let score = if !self.allied(seat, controller) && mana_value == 0 {
                    (2, true, 0)
                } else if seat == controller && mana_value != 0 && !body.tapped {
                    (1, !body.entered_since_untap || body.has_haste(), mana_value)
                } else {
                    return None;
                };
                let target = PermanentRef {
                    controller,
                    id: body.id,
                };
                Some((score, target))
            })
            .max_by_key(|&(score, _)| score)
            .map_or(Targets::None, |(_, r)| Targets::Permanent(r))
    }

    fn owned_artifacts(&self, seat: Seat) -> impl Iterator<Item = (Origin, usize, &Card<'a>)> {
        let player = self.player(seat);
        player
            .sideboard
            .iter()
            .enumerate()
            .map(|(i, card)| (Origin::Sideboard, i, card))
            .chain(
                player
                    .exile
                    .iter()
                    .enumerate()
                    .map(|(i, card)| (Origin::Exile, i, card)),
            )
            .filter(move |&(_, _, card)| {
                card.owner.unwrap_or(seat) == seat
                    && !card.face_down
                    && !card.is_token
                    && card.has_type("Artifact")
            })
    }

    pub(super) fn best_owned_artifact(&self, seat: Seat) -> Option<&Card<'a>> {
        let locks_artifacts = self.player(seat).battlefield.iter().any(|body| {
            body.card
                .battlefield_activation_restriction
                .is_some_and(|rule| {
                    rule.valid == "Artifact.OppCtrl"
                        && rule.blocks == crate::game::activation_restriction::Blocked::ALL
                })
        });
        self.owned_artifacts(seat)
            .map(|(_, _, card)| card)
            .max_by_key(|card| {
                (
                    locks_artifacts && card.name == "Mycosynth Lattice",
                    crate::state_evaluator::deploy_value(card),
                )
            })
    }

    /// List the controller's eligible cards while the artifact recovery ability is on top.
    pub fn loyalty_artifact_choices(&self, seat: Seat) -> Vec<CardId> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Loyalty(Pending {
                effect: Effect::RecoverOwnedArtifact,
                seat: controller,
                ..
            })) if *controller == seat
        ) {
            return Vec::new();
        }
        self.owned_artifacts(seat)
            .filter_map(|(_, _, card)| card.game_id)
            .collect()
    }

    /// Resolve the artifact recovery ability with a revealed card, or decline it.
    pub fn resolve_loyalty_artifact(&mut self, chosen: Option<CardId>) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Loyalty(Pending {
                effect: Effect::RecoverOwnedArtifact,
                ..
            }))
        ) {
            return Err("expected an artifact recovery ability");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::OwnedArtifact(chosen), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_owned_artifact(
        &mut self,
        seat: Seat,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let chosen = match choice {
            ResolutionChoice::OwnedArtifact(chosen) => chosen,
            ResolutionChoice::Auto => self.best_owned_artifact(seat).and_then(|c| c.game_id),
            _ => return Err("expected an artifact choice"),
        };
        let Some(chosen) = chosen else {
            return Ok(());
        };
        let (origin, index, _) = self
            .owned_artifacts(seat)
            .find(|&(_, _, card)| card.game_id == Some(chosen))
            .ok_or("expected an owned artifact in the sideboard or face up in exile")?;
        let player = self.player_mut(seat);
        let card = match origin {
            Origin::Sideboard => player.sideboard.remove(index),
            Origin::Exile => player.exile.remove(index),
        };
        self.log_reveal(GameLogEntry::Revealed {
            player: seat,
            name: card.name.to_owned(),
        });
        let hand_index = self.player(seat).hand.len();
        self.move_card(seat, card, Destination::Hand);
        if let Some(card) = self.player_mut(seat).hand.get_mut(hand_index) {
            card.revealed_in_hand = true;
            let observer = self.opponents(seat).next();
            if let Some(observer) = observer {
                self.remember_revealed_in_hand(observer, seat, hand_index)?;
            }
        }
        Ok(())
    }
}
