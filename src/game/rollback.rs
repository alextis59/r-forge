//! A cast commits after target and cost validation. Explicit undo marks also restore resolved actions.
use super::{CastFrom, Game, Target};

pub const MAX_ILLEGAL_ADDITIONS_PER_TURN: u8 = 2;
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CastFailures {
    turn: u32,
    count: u8,
    failed_ai: bool,
}
pub struct RollbackMark<'a> {
    owner: u64,
    snapshot: super::history::GameSnapshot<'a>,
}
impl<'a> RollbackMark<'a> {
    pub fn restore(&self, game: &mut Game<'a>) -> bool {
        if game.board_id.0 != self.owner {
            return false;
        }
        self.snapshot.restore(game);
        game.undo_epoch += 1;
        game.after_rollback_priority();
        true
    }
    pub fn capture_bytes(&self) -> usize {
        self.snapshot.capture_bytes()
    }
}
impl<'a> Game<'a> {
    pub fn undo_marks_taken(&self) -> u64 {
        self.undo_marks
    }
    pub fn set_undo_enabled(&mut self, enabled: bool) {
        if enabled != self.undo_enabled {
            self.set_undo_mode(if enabled {
                super::UndoMode::Free
            } else {
                super::UndoMode::Off
            });
        }
    }
    pub fn mark_for_rollback(&mut self) -> Option<RollbackMark<'a>> {
        if !self.undo_enabled {
            return None;
        }
        self.mark_for_rollback_with_memory(super::UndoMemory::system())
    }
    pub fn mark_for_rollback_with_memory(
        &mut self,
        memory: Option<super::UndoMemory>,
    ) -> Option<RollbackMark<'a>> {
        if !self.undo_enabled || !self.admits_rollback(memory) {
            return None;
        }
        self.undo_marks += 1;
        let snapshot = super::history::GameSnapshot::capture(self);
        self.record_rollback_bytes(snapshot.capture_bytes());
        Some(RollbackMark {
            owner: self.board_id.0,
            snapshot,
        })
    }
    pub fn rollback_to(&mut self, mark: Option<RollbackMark<'a>>) -> bool {
        mark.is_some_and(|m| m.restore(self))
    }
    pub fn repeatedly_failed_to_add(&self, source: CastFrom) -> bool {
        source
            .card_in(self, self.active)
            .is_some_and(|c| c.illegal_additions(self.turn) >= MAX_ILLEGAL_ADDITIONS_PER_TURN)
    }
    pub fn ai_failed_to_cast(&self, source: CastFrom) -> bool {
        source
            .card_in(self, self.active)
            .is_some_and(|c| c.failed_ai_cast(self.turn))
    }
    pub(super) fn record_invalid_cast(
        &mut self,
        seat: super::Seat,
        source: CastFrom,
        ai: bool,
        reached_stack: bool,
    ) {
        let turn = self.turn;
        let card = match source {
            CastFrom::GrantedExile { owner, id } | CastFrom::FreeExile { owner, id } => self
                .player_mut(owner)
                .exile
                .iter_mut()
                .find(|c| c.exile_id == Some(id)),
            CastFrom::Escape { owner, id }
            | CastFrom::GrantedEscape { owner, id, .. }
            | CastFrom::CreatureGraveyard { owner, id, .. } => self
                .player_mut(owner)
                .graveyard
                .iter_mut()
                .find(|c| c.graveyard_id == Some(id)),
            CastFrom::OtherGraveyard { owner, id, .. } => self
                .player_mut(owner)
                .graveyard
                .iter_mut()
                .find(|c| c.graveyard_id == Some(id)),
            CastFrom::EffectGraveyard(grant) => self
                .player_mut(grant.owner)
                .graveyard
                .iter_mut()
                .find(|c| c.graveyard_id == Some(grant.id)),
            _ => source.card_mut(self.player_mut(seat)),
        };
        if let Some(card) = card {
            if card.failures.turn != turn {
                card.failures = CastFailures {
                    turn,
                    ..Default::default()
                };
            }
            if reached_stack {
                card.failures.count = card.failures.count.saturating_add(1);
            }
            card.failures.failed_ai |= ai;
        }
    }
    /// Let a controller select targets on the unchanged game, then commit the entire cast.
    pub fn try_ai_cast(
        &mut self,
        source: CastFrom,
        choose: impl FnOnce(&Game<'a>) -> Target,
    ) -> Result<(), &'static str> {
        self.try_ai_cast_observing_payment(source, choose, |_, _| {})
    }
    pub fn try_ai_cast_observing_payment(
        &mut self,
        source: CastFrom,
        choose: impl FnOnce(&Game<'a>) -> Target,
        on_tapped: impl FnMut(&super::InPlay, &mut Target),
    ) -> Result<(), &'static str> {
        if self.ai_failed_to_cast(source) {
            return Err("already failed this turn");
        }
        let target = choose(self);
        let bounce = source
            .card_in(self, self.active)
            .is_some_and(|c| c.spell.contains(&super::Effect::ReturnXNonlands));
        let returned = if bounce {
            self.preferred_bounce_targets(self.active, source)
        } else {
            super::paradox_outcome::controlled_refs(
                self.active,
                &self
                    .paradox_targets(self.active, source)
                    .unwrap_or_default(),
            )
        };
        let repeats = self.ai_replicates(self.active, source, target, u16::MAX);
        let kicker = self.payable_kicker_choices(self.active, source, target, repeats);
        let evidence = self.preferred_evidence(self.active, source);
        let result = self.commit_cast(
            self.active,
            source,
            target,
            super::CastCosts {
                ai: true,
                x: if bounce {
                    returned.len() as u16
                } else {
                    self.ai_x(source, target)
                },
                permanent_targets: &returned,
                bargain: self.preferred_bargain(self.active, source, target),
                blight: self.preferred_blight_cost(self.active, source, target),
                evidence: evidence.as_deref(),
                repeats,
                kicks: kicker.first,
                second_kick: kicker.second,
                ..Default::default()
            },
            on_tapped,
        );
        if matches!(
            result,
            Err("cannot pay cost" | "cannot pay additional spell cost")
        ) {
            // Forge moves a spell to the stack zone before paying. An abandoned cast
            // returns to its original zone and is subject to graveyard replacements.
            self.record_invalid_cast(self.active, source, true, false);
            if let Some(id) = source
                .card_in(self, self.active)
                .and_then(|c| c.graveyard_id)
                && matches!(
                    super::cast_restriction::CastZone::from(source),
                    super::cast_restriction::CastZone::Graveyard
                        | super::cast_restriction::CastZone::ResolvingGraveyard
                )
            {
                let owner = source.zone_owner(self.active);
                let card = self.take_graveyard_spell(owner, id);
                self.send_to_graveyard(owner, card);
            }
        }
        result
    }
}

impl super::Card<'_> {
    pub fn illegal_additions(&self, turn: u32) -> u8 {
        if self.failures.turn == turn {
            self.failures.count
        } else {
            0
        }
    }
    pub fn failed_ai_cast(&self, turn: u32) -> bool {
        self.failures.turn == turn
            && (self.failures.failed_ai || self.failures.count >= MAX_ILLEGAL_ADDITIONS_PER_TURN)
    }
}
