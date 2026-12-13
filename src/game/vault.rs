//! Extra-turn scheduling, Time Vault's optional replacement, and targeted Key activations.
use super::{
    Game, ManaCost, Outcome, PaymentPlan, Phase, Restrictions, Seat, StackItem,
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum AttackerTarget {
    Any,
    WithShadow,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Abilities {
    pub extra_turn: bool,
    pub stays_tapped: bool,
    pub skip_to_untap: bool,
    pub untap: Option<(ManaCost, bool)>,
    pub unblockable: Option<ManaCost>,
    pub prevent_attacker_damage: Option<AttackerTarget>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    ExtraTurn,
    Untap(PermanentRef),
    MakeUnblockable(PermanentRef),
    PreventAttackerDamage(PermanentRef),
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Pending<'a> {
    pub source: PermanentRef,
    pub colors: u8,
    pub(super) action: Action,
    card: Option<(&'a str, super::card_identity::CardId)>,
    edition: &'a str,
    shadow_only: bool,
}
impl<'a> Game<'a> {
    pub fn pending_extra_turns(&self, seat: Seat) -> usize {
        let partner = self.shared_partner(seat);
        self.pending_extra
            .iter()
            .filter(|(s, _)| *s == seat || Some(*s) == partner)
            .count()
    }
    pub(super) fn next_scheduled_turn(&mut self) -> (Seat, bool) {
        loop {
            let next = self.next_turn_candidate();
            if !self.consume_skip(next.0, super::skipped_step::Step::Turn) {
                return next;
            }
        }
    }

    fn next_turn_candidate(&mut self) -> (Seat, bool) {
        if let Some((seat, delayed_loss)) = self.pending_extra.pop() {
            return (self.turn_lead(seat), delayed_loss);
        }
        let seat = if self.player_result(self.normal_next) == Some(super::PlayerResult::Playing) {
            self.normal_next
        } else {
            self.next_regular_player(self.normal_next)
                .expect("game has a next player")
        };
        self.normal_next = self
            .next_regular_player(seat)
            .expect("game has a next player");
        (seat, false)
    }
    /// Choose the tapped Vault that replaces each successive incoming turn. The first
    /// turn without a replacement begins normally, including its untap and upkeep.
    pub fn advance_skipping_vault_turns(
        &mut self,
        skips: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if skips.is_empty() {
            return self.advance();
        }
        if self.phase != Phase::End {
            return Err("turn skips apply at the end of the preceding turn");
        }
        let mut next = self.clone();
        next.advance_skips(skips)?;
        self.commit_game_copy(next);
        Ok(())
    }
    fn vault_target(&self, pending: Pending<'_>) -> bool {
        let reference = match pending.action {
            Action::ExtraTurn => return true,
            Action::Untap(r) | Action::MakeUnblockable(r) | Action::PreventAttackerDamage(r) => r,
        };
        let Some(b) = self
            .player(reference.controller)
            .battlefield
            .iter()
            .find(|b| b.id == reference.id)
        else {
            return false;
        };
        let source = pending.source;
        let colors = self
            .player(source.controller)
            .battlefield
            .iter()
            .find(|b| b.id == source.id)
            .map_or(pending.colors, |b| b.card.colors);
        !b.has_shroud()
            && (source.controller == reference.controller || !b.has_hexproof())
            && !b.keywords().protected_from(colors)
            && match pending.action {
                Action::Untap(_) => b.card.has_type("Artifact"),
                Action::MakeUnblockable(_) => b.power_toughness().is_some(),
                Action::PreventAttackerDamage(_) => {
                    matches!(self.phase, Phase::Combat | Phase::CombatEnd)
                        && self.active == reference.controller
                        && b.declared_attacker
                        && !b.removed_from_combat
                        && (!pending.shadow_only || b.keywords().shadow)
                        && b.power_toughness().is_some()
                }
                Action::ExtraTurn => true,
            }
    }
    fn vault_payment(
        &self,
        source: PermanentRef,
        action: Action,
    ) -> Option<(Pending<'a>, PaymentPlan)> {
        let p = self.player(source.controller);
        let (i, host) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source.id && self.nonmana_activation_allowed(&b.card))?;
        if self.outcome != Outcome::InProgress || !host.can_pay_tap_cost() {
            return None;
        }
        let abilities = host.card.vault;
        let cost = match action {
            Action::ExtraTurn if abilities.extra_turn => ManaCost::ZERO,
            Action::Untap(target) => {
                let (cost, other) = abilities.untap?;
                if other && target == source {
                    return None;
                }
                cost
            }
            Action::MakeUnblockable(_) => abilities.unblockable?,
            Action::PreventAttackerDamage(_) if abilities.prevent_attacker_damage.is_some() => {
                ManaCost::ZERO
            }
            _ => return None,
        };
        let pending = Pending {
            source,
            action,
            colors: host.card.colors,
            card: host.card.game_id.map(|id| (host.card.name, id)),
            edition: host.card.edition,
            shadow_only: abilities.prevent_attacker_damage == Some(AttackerTarget::WithShadow),
        };
        if !self.vault_target(pending) {
            return None;
        }
        Some((
            pending,
            p.pay_source_ability(source.id, cost, 0, Restrictions::exclude(&[i]))?,
        ))
    }
    pub fn activate_vault_action(
        &mut self,
        source: PermanentRef,
        action: Action,
    ) -> Result<(), &'static str> {
        let (pending, plan) = self
            .vault_payment(source, action)
            .ok_or("illegal tap ability activation")?;
        self.spend_mana_sources(source.controller, plan);
        self.players[source.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .expect("reserved source")
            .set_tapped(true, &mut self.events);
        self.stack
            .activate(source.controller, StackItem::VaultAction(pending));
        self.check_losses();
        Ok(())
    }
    pub(super) fn can_activate_vault_action(&self, source: PermanentRef, action: Action) -> bool {
        self.vault_payment(source, action).is_some()
    }
    pub(super) fn resolve_vault_action(&mut self, pending: Pending<'a>) {
        if !self.vault_target(pending) {
            return;
        }
        match pending.action {
            Action::ExtraTurn => self.pending_extra.push((pending.source.controller, false)),
            Action::Untap(r) | Action::MakeUnblockable(r) | Action::PreventAttackerDamage(r) => {
                let b = self.players[r.controller as usize]
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == r.id)
                    .expect("legal target");
                match pending.action {
                    Action::Untap(_) => {
                        b.untap(&mut self.events);
                        return;
                    }
                    Action::MakeUnblockable(_) => b.until_end_unblockable = true,
                    Action::PreventAttackerDamage(_) => {
                        b.untap(&mut self.events);
                        b.prevent_combat_damage = true;
                    }
                    Action::ExtraTurn => unreachable!(),
                }
                self.add_combat_effect(
                    pending.source.controller,
                    r,
                    matches!(pending.action, Action::PreventAttackerDamage(_)),
                    pending.card,
                    pending.edition,
                );
            }
        }
    }
    pub fn next_vault_action(&self, seat: Seat) -> Option<(PermanentRef, Action)> {
        if self.active != seat || !self.main_with_priority() {
            return None;
        }
        let p = self.player(seat);
        let vault = p
            .battlefield
            .iter()
            .find(|b| b.card.vault.extra_turn && b.card.has_type("Artifact"));
        let reference = |id| PermanentRef {
            controller: seat,
            id,
        };
        if let Some(v) = vault
            && !v.tapped
            && self.phase == Phase::Main2
            && p.library.len() > 3
        {
            let source = reference(v.id);
            if self.vault_payment(source, Action::ExtraTurn).is_some() {
                return Some((source, Action::ExtraTurn));
            }
        }
        let target = match vault.filter(|v| v.tapped) {
            Some(v) => reference(v.id),
            None => {
                let ring = p
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == "The One Ring")?;
                if !ring.tapped || !p.can_afford_burden(ring.burden_counters) {
                    return None;
                }
                reference(ring.id)
            }
        };
        p.battlefield
            .iter()
            .filter(|b| b.id != target.id && b.card.vault.untap.is_some())
            .find_map(|b| {
                let key = PermanentRef {
                    controller: seat,
                    id: b.id,
                };
                let action = Action::Untap(target);
                self.vault_payment(key, action).map(|_| (key, action))
            })
    }
}
