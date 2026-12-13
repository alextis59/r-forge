//! Edit a permanent's current face below its continuous effects.
use super::{Game, SelfDamagePrevention, anthem::Anthem, depths::PermanentRef, modular::Amount};
use std::sync::Arc;

pub struct IntrinsicTraits<'b, 'a> {
    pub anthems: &'b mut Arc<[Anthem<'a>]>,
    pub self_damage_prevention: &'b mut Arc<[SelfDamagePrevention]>,
    pub modular: &'b mut Arc<[Amount]>,
}

impl<'a> Game<'a> {
    /// Apply a rules edit and refresh derived characteristics. Call `check_state_effects`
    /// when the enclosing action has finished and state-based actions should be checked.
    pub fn edit_intrinsic_traits(
        &mut self,
        target: PermanentRef,
        edit: impl FnOnce(IntrinsicTraits<'_, 'a>),
    ) -> Result<(), &'static str> {
        let player = self
            .players
            .get_mut(target.controller as usize)
            .ok_or("missing controller for intrinsic ability")?;
        let body = player
            .battlefield
            .iter_mut()
            .find(|body| body.id == target.id)
            .ok_or("missing permanent for intrinsic ability")?;
        body.undo_land_type();
        let card = &mut body.card;
        edit(IntrinsicTraits {
            anthems: &mut card.anthems,
            self_damage_prevention: &mut card.self_damage_prevention,
            modular: &mut card.modular,
        });
        player.has_anthem_source |= !card.anthems.is_empty();
        body.apply_land_types(&self.land_effects, self.land_animation_stamps);
        self.refresh_characteristics();
        Ok(())
    }
}
