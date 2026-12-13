//! Fading and the Parallax cards' separate activated exile and leave-play return abilities.
use super::{
    Card, Destination, Game, InPlay, Outcome, ResolutionChoice, Seat, StackItem,
    aura::{GraveyardAttachment, Subject},
    control::Visit,
    counters::EntryOrigin,
    depths::PermanentRef,
};

fn linked_to(card: &Card, source: PermanentRef, visit: Option<Visit>) -> bool {
    card.exiled_by == Some((source.controller, source.id))
        || visit.is_some_and(|visit| card.exiled_by_visit == Some(visit))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FadeTarget {
    Creature,
    Land,
}
impl FadeTarget {
    fn legal(self, source: Seat, target: Seat, b: &InPlay, colors: u8) -> bool {
        let kind = match self {
            Self::Creature => b.card.has_type("Creature"),
            Self::Land => b.card.is_land(),
        };
        kind && !b.has_shroud()
            && (source == target || !b.has_hexproof())
            && !b.keywords().protected_from(colors)
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Exile {
    pub source: PermanentRef,
    pub target: PermanentRef,
    pub kind: FadeTarget,
    pub colors: u8,
}
impl Game<'_> {
    pub fn activate_fade_exile(
        &mut self,
        source: PermanentRef,
        target: PermanentRef,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let player = self.player(source.controller);
        let (index, host) = player
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source.id && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing exile source")?;
        let kind = host
            .card
            .fade_exile
            .ok_or("source has no fade-counter exile ability")?;
        let colors = host.card.colors;
        if host.fade_counters == 0
            || !self.player(target.controller).battlefield.iter().any(|b| {
                b.id == target.id && kind.legal(source.controller, target.controller, b, colors)
            })
        {
            return Err("missing fade counter or illegal exile target");
        }
        let payment = player
            .pay_activation_surcharge(
                index,
                super::Restrictions {
                    no_sacrifice: &[index],
                    ..Default::default()
                },
            )
            .ok_or("cannot pay fade exile surcharge")?;
        self.spend_mana_sources(source.controller, payment);
        self.player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .unwrap()
            .fade_counters -= 1;
        self.stack.activate(
            source.controller,
            StackItem::FadeExile(Exile {
                source,
                target,
                kind,
                colors,
            }),
        );
        self.check_losses();
        Ok(())
    }
    pub(crate) fn use_fade_exile(&mut self, seat: Seat, limit: usize) -> Result<(), &'static str> {
        for _ in 0..limit {
            if self.outcome != Outcome::InProgress {
                break;
            }
            let mut best: Option<(i64, PermanentRef, PermanentRef)> = None;
            for b in &self.player(seat).battlefield {
                let Some(kind) = b.card.fade_exile else {
                    continue;
                };
                if b.fade_counters == 0 || !self.nonmana_activation_allowed(&b.card) {
                    continue;
                }
                for target in &self.player(seat.opponent()).battlefield {
                    if !kind.legal(seat, seat.opponent(), target, b.card.colors) {
                        continue;
                    }
                    let threat = crate::state_evaluator::creature(target).unwrap_or_else(|| {
                        if target.card.zero_ice_token.is_some() {
                            150
                        } else if target.tapped {
                            10
                        } else {
                            30
                        }
                    });
                    if best.is_none_or(|(rank, ..)| threat > rank) {
                        best = Some((
                            threat,
                            PermanentRef {
                                controller: seat,
                                id: b.id,
                            },
                            PermanentRef {
                                controller: seat.opponent(),
                                id: target.id,
                            },
                        ));
                    }
                }
            }
            let Some((_, source, target)) = best else {
                break;
            };
            self.activate_fade_exile(source, target)?;
            self.resolve_with_responses()?;
        }
        Ok(())
    }
    pub(super) fn resolve_fade(&mut self, source: PermanentRef) {
        let Some(host) = self
            .player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
        else {
            return;
        };
        if host.fade_counters > 0 {
            host.fade_counters -= 1;
        } else {
            self.sacrifice_permanent_id(source.controller, source.id);
        }
    }
    pub(super) fn resolve_fade_exile(&mut self, event: Exile) {
        let Exile {
            source,
            target,
            kind,
            colors,
        } = event;
        let colors = self
            .player(source.controller)
            .battlefield
            .iter()
            .find(|b| b.id == source.id)
            .map_or(colors, |b| b.card.colors);
        let board = &mut self.player_mut(target.controller).battlefield;
        if let Some(i) = board.iter().position(|b| {
            b.id == target.id && kind.legal(source.controller, target.controller, b, colors)
        }) {
            let mut body = board.remove(i);
            body.card.exiled_by = Some((source.controller, source.id));
            self.leave_battlefield(target.controller, body, Destination::Exile);
        }
    }
    /// Choose graveyard creatures for linked Auras returning during the top trigger.
    pub fn resolve_linked_exile_with_graveyard_attachments(
        &mut self,
        choices: &[GraveyardAttachment],
    ) -> Result<(), &'static str> {
        let Some(&StackItem::ReturnLinkedExile(source, visit)) = self.stack.last() else {
            return Err("expected a linked exile return trigger");
        };
        for (index, choice) in choices.iter().enumerate() {
            if !self.seats().contains(&choice.owner)
                || !self.seats().contains(&choice.enchanted.owner)
                || self.graveyard_creature(choice.enchanted).is_none()
                || choices[..index].iter().any(|other| {
                    other.owner == choice.owner && other.aura_exile_id == choice.aura_exile_id
                })
                || !self.player(choice.owner).exile.iter().any(|card| {
                    card.exile_id == Some(choice.aura_exile_id)
                        && linked_to(card, source, visit)
                        && card
                            .aura
                            .as_deref()
                            .is_some_and(|r| r.subject == Subject::GraveyardCreature)
                })
            {
                return Err("illegal Aura attachment for the linked return");
            }
        }
        self.resolve_top_choices(ResolutionChoice::LinkedExileAttachments(choices), None)
    }

    pub(super) fn return_linked_exile(
        &mut self,
        source: PermanentRef,
        visit: Option<Visit>,
        choices: &[GraveyardAttachment],
    ) {
        if choices.iter().any(|choice| {
            self.seats().iter().any(|&owner| {
                self.player(owner).graveyard.iter().any(|card| {
                    card.has_type("Creature")
                        && (owner != choice.enchanted.owner
                            || card.graveyard_id != Some(choice.enchanted.id))
                })
            })
        }) {
            self.clear_trigger_repeats();
        }
        let mut returning = std::array::from_fn::<_, { Seat::MAX }, _>(|_| Vec::new());
        for &seat in self.seats() {
            let eligible: Vec<_> = self
                .player(seat)
                .exile
                .iter()
                .filter(|card| {
                    linked_to(card, source, visit) && self.can_enter_attached(seat, card)
                })
                .filter_map(|card| card.exile_id)
                .collect();
            returning[seat as usize].extend(self.player_mut(seat).exile.extract_if(.., |card| {
                card.exile_id.is_some_and(|id| eligible.contains(&id))
            }));
        }
        let entries =
            returning.map(|cards| cards.into_iter().map(|card| (card, EntryOrigin::Exile)));
        self.enter_simultaneously_with_attachments(entries, false, |seat, card| {
            choices
                .iter()
                .find(|choice| choice.owner == seat && Some(choice.aura_exile_id) == card.exile_id)
                .map(|choice| choice.enchanted)
        });
    }
}
