//! Editable declarations retain battlefield object IDs while the defender assigns blockers.
use super::{Attack, Engagement, Game, Outcome, Phase, Seat};
use crate::game::{CombatStep, depths::PermanentRef};

#[derive(Clone, Debug)]
pub struct BlockDeclaration {
    attacking_player: Seat,
    fights: Vec<Engagement>,
}

impl BlockDeclaration {
    pub fn new(attacking_player: Seat) -> Self {
        Self {
            attacking_player,
            fights: Vec::new(),
        }
    }

    pub fn add_attacker(&mut self, attacker: u64) {
        if !self.is_attacking(attacker) {
            self.fights.push(Engagement {
                attacker,
                blockers: Vec::new(),
            });
        }
    }

    pub fn is_attacking(&self, id: u64) -> bool {
        self.fights.iter().any(|fight| fight.attacker == id)
    }

    pub fn blockers_of(&self, attacker: u64) -> &[u64] {
        self.fights
            .iter()
            .find(|f| f.attacker == attacker)
            .map_or(&[], |f| f.blockers.as_slice())
    }

    pub fn add_blocker(&mut self, attacker: u64, blocker: u64) -> Result<(), &'static str> {
        let fight = self
            .fights
            .iter_mut()
            .find(|f| f.attacker == attacker)
            .ok_or("missing attacker")?;
        if !fight.blockers.contains(&blocker) {
            fight.blockers.push(blocker);
        }
        Ok(())
    }

    pub fn remove_block_assignment(&mut self, attacker: u64, blocker: u64) {
        if let Some(fight) = self.fights.iter_mut().find(|f| f.attacker == attacker) {
            fight.blockers.retain(|&id| id != blocker);
        }
    }

    pub fn undo_blocking_assignment(&mut self, blocker: u64) {
        for fight in &mut self.fights {
            fight.blockers.retain(|&id| id != blocker);
        }
    }

    fn indices(&self, game: &Game) -> Result<Vec<Attack>, &'static str> {
        if game.active != self.attacking_player
            || game.phase != Phase::Combat
            || game.combat_step != CombatStep::DeclareAttackers
            || game.outcome != Outcome::InProgress
            || !game.stack.is_empty()
        {
            return Err("outside blocker declaration");
        }
        let attacking = &game.player(game.active).battlefield;
        let defending = &game.player(game.active.opponent()).battlefield;
        if self.fights.len() != attacking.iter().filter(|b| b.is_attacking()).count() {
            return Err("attackers changed during blocker declaration");
        }
        self.fights
            .iter()
            .map(|fight| {
                let attacker = attacking
                    .iter()
                    .position(|b| b.id == fight.attacker && b.is_attacking())
                    .ok_or("attacker left combat")?;
                let blockers = fight
                    .blockers
                    .iter()
                    .map(|&id| {
                        defending
                            .iter()
                            .position(|b| b.id == id)
                            .ok_or("blocker left the battlefield")
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Attack { attacker, blockers })
            })
            .collect()
    }
}

impl Game<'_> {
    pub fn block_declaration(&self) -> BlockDeclaration {
        let mut declaration = BlockDeclaration::new(self.active);
        let saved = self
            .proposed_blocks
            .as_deref()
            .or(self.declared_blocks.as_deref())
            .unwrap_or_default();
        let defenders = &self.player(self.active.opponent()).battlefield;
        for b in &self.player(self.active).battlefield {
            if b.is_attacking() {
                let blockers = saved
                    .iter()
                    .find(|f| f.attacker == b.id)
                    .into_iter()
                    .flat_map(|f| &f.blockers)
                    .filter(|&&id| defenders.iter().any(|d| d.id == id && d.is_blocking()))
                    .copied()
                    .collect();
                declaration.fights.push(Engagement {
                    attacker: b.id,
                    blockers,
                });
            }
        }
        declaration
    }

    /// Show a partial selection to the live game. Mandatory blocks are checked on confirmation.
    pub fn preview_block_declaration(
        &mut self,
        draft: &BlockDeclaration,
    ) -> Result<(), &'static str> {
        let attacks = draft.indices(self)?;
        let fights = self.block_engagements(&attacks, false)?;
        self.show_blockers(&fights);
        self.proposed_blocks = Some(fights.into());
        Ok(())
    }

    pub fn confirm_block_declaration(
        &mut self,
        draft: &BlockDeclaration,
    ) -> Result<(), &'static str> {
        self.declare_blocks_with_priority(&draft.indices(self)?)
    }

    pub(super) fn show_blockers(&mut self, fights: &[Engagement]) {
        let defender = self.active.opponent();
        for b in &mut self.player_mut(defender).battlefield {
            b.declared_blocker = fights.iter().any(|f| f.blockers.contains(&b.id));
            if b.declared_blocker {
                b.removed_from_combat = false;
            }
        }
    }

    pub(in crate::game) fn untap_and_withdraw(&mut self, visit: crate::game::control::Visit) {
        if let Some(r) = visit.find(self)
            && let Some(body) = self.players[r.controller as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == r.id)
        {
            body.untap(&mut self.events);
            if body.is_attacking() || body.is_blocking() {
                body.remove_from_combat();
            }
        }
    }

    /// The defending player may let the trigger's controller draw to withdraw the attacker.
    pub fn resolve_attack_draw_payment(&mut self, pay: bool) -> Result<(), &'static str> {
        let Some(&crate::game::StackItem::DrawToWithdraw(controller, _)) = self.stack.last() else {
            return Err("expected defending player draw choice");
        };
        if pay && !self.can_draw(controller) {
            return Err("cannot pay the draw cost");
        }
        self.resolve_top_choices(
            crate::game::ResolutionChoice::DefendingPlayerPaysDraw(pay),
            None,
        )
    }

    /// The attacking player decides on resolution whether to untap the creature and withdraw it.
    pub fn resolve_blocked_withdrawal(&mut self, accept: bool) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(crate::game::StackItem::WithdrawAttacker(_))
        ) {
            return Err("expected optional combat withdrawal");
        }
        self.resolve_top_choices(
            crate::game::ResolutionChoice::WithdrawAttacker(accept),
            None,
        )
    }

    pub fn remove_combatant(&mut self, target: PermanentRef) {
        if let Some(body) = self
            .player_mut(target.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id)
            && (body.is_attacking() || body.is_blocking())
        {
            body.remove_from_combat();
        }
    }

    pub(in crate::game) fn end_combat(&mut self) {
        self.block_requirements
            .retain(|rule| !rule.expires_after_combat);
        self.clear_table_combat();
        self.declared_blocks = None;
        self.proposed_blocks = None;
        for player in &mut self.players {
            for b in &mut player.battlefield {
                b.declared_attacker = false;
                b.declared_blocker = false;
                b.combat_defender = None;
                b.must_attack_this_combat = false;
            }
            for entry in &mut player.phased {
                entry.body.must_attack_this_combat = false;
            }
        }
    }
}
