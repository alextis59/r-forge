use super::{
    HostedMatch, Peer,
    priority::{marked_selection, text},
    view,
};
use crate::{
    duel::{choose_attack_with_policy, choose_declared_blocks},
    game::{BlockDeclaration, CombatDefender, CombatStep, Game, Phase, Seat, depths::PermanentRef},
    netplay::gui::{PlayerInput, card_reference, player_reference},
};
use std::io;

pub(super) enum Declaration {
    Attackers {
        defender: Option<CombatDefender>,
        attackers: Vec<(u64, Option<CombatDefender>)>,
    },
    Blockers {
        attacker: Option<u64>,
        draft: BlockDeclaration,
    },
}

impl Declaration {
    pub(super) fn owner(&self, game: &Game) -> Seat {
        match self {
            Self::Attackers { .. } => game.active,
            Self::Blockers { .. } => game.active.opponent(),
        }
    }

    pub(super) fn phase(&self) -> &'static str {
        match self {
            Self::Attackers { .. } => "COMBAT_DECLARE_ATTACKERS",
            Self::Blockers { .. } => "COMBAT_DECLARE_BLOCKERS",
        }
    }
}

impl HostedMatch<'_, '_> {
    pub(super) fn advance_combat_window(&mut self) -> io::Result<()> {
        let declaration = match self.game.combat_step {
            CombatStep::Begin => Declaration::Attackers {
                defender: None,
                attackers: Vec::new(),
            },
            CombatStep::DeclareAttackers => {
                let draft = self.game.block_declaration();
                let attacker = self
                    .game
                    .player(self.game.active)
                    .battlefield
                    .iter()
                    .find(|body| body.is_attacking())
                    .map(|body| body.id);
                if attacker.is_none() {
                    return self.game.advance().map_err(io::Error::other);
                }
                Declaration::Blockers { attacker, draft }
            }
            _ => return self.start_damage_step(),
        };
        let remote = self.remote.as_mut().expect("remote priority");
        remote.combat = Some(declaration);
        remote.reset_prompt();
        Ok(())
    }

    pub(super) fn advance_declaration(
        &mut self,
        peer: &mut Peer<'_>,
        input: Option<PlayerInput>,
    ) -> io::Result<bool> {
        let declaration = self
            .remote
            .as_mut()
            .expect("remote priority")
            .combat
            .as_mut()
            .expect("combat declaration");
        if declaration.owner(self.game) != self.info.viewer {
            match declaration {
                Declaration::Attackers { .. } => {
                    let active = self.game.active;
                    let seed = self.seed.wrapping_add(u64::from(self.game.turn));
                    let indices = choose_attack_with_policy(
                        self.game,
                        &self.sessions,
                        self.policies[active as usize],
                        seed,
                    );
                    let defenders = self.game.preferred_combat_defenders(active, &indices);
                    self.game
                        .declare_attacks_at_defenders(&indices, &defenders, |_| true)
                        .map_err(io::Error::other)?;
                }
                Declaration::Blockers { .. } => {
                    self.declare_ai_blocks().map_err(io::Error::other)?
                }
            }
            self.remote.as_mut().expect("remote priority").combat = None;
            return Ok(true);
        }
        let Some(input) = input else {
            if !self
                .remote
                .as_ref()
                .is_some_and(super::priority::RemotePriority::is_open)
            {
                self.open_remote_prompt(peer)?;
            }
            return Ok(false);
        };
        if input == PlayerInput::Pass {
            let result = match declaration {
                Declaration::Attackers { attackers, .. } => confirm_attackers(self.game, attackers),
                Declaration::Blockers { draft, .. } => self.game.confirm_block_declaration(draft),
            };
            if let Err(message) = result {
                self.send_call(peer, "showErrorDialog", &[text(message), text("Combat")])?;
                return Ok(false);
            }
            self.remote.as_mut().expect("remote priority").combat = None;
        } else if edit_declaration(self.game, declaration, input).is_err() {
            self.input_error(peer)?;
            return Ok(false);
        }
        self.remote
            .as_mut()
            .expect("remote priority")
            .reset_prompt();
        Ok(true)
    }

    fn declare_ai_blocks(&mut self) -> Result<(), &'static str> {
        let defender = self.game.active.opponent();
        let blocks = self.sessions.with_session(
            defender as u64,
            self.policies[defender as usize].decision_time,
            || choose_declared_blocks(self.game),
        )?;
        self.game.declare_blocks_with_priority(&blocks)
    }

    pub(super) fn finish_released_combat_step(&mut self) -> io::Result<()> {
        self.game
            .resolve_with_responses()
            .map_err(io::Error::other)?;
        if self.game.phase != Phase::Combat || self.game.outcome != crate::game::Outcome::InProgress
        {
            return Ok(());
        }
        if self.game.combat_step == CombatStep::DeclareAttackers {
            self.declare_ai_blocks().map_err(io::Error::other)?;
            self.game
                .resolve_with_responses()
                .map_err(io::Error::other)?;
        }
        if self.game.outcome == crate::game::Outcome::InProgress && self.game.phase == Phase::Combat
        {
            self.game.advance().map_err(io::Error::other)?;
        }
        Ok(())
    }

    pub(super) fn send_combat_prompt(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        let declaration = self
            .remote
            .as_ref()
            .and_then(|remote| remote.combat.as_ref())
            .expect("combat declaration");
        let owner = declaration.owner(self.game);
        let viewer = player_reference(owner as i32);
        let board = &self.game.player(owner).battlefield;
        let (message, confirm, alternate, chosen, actionable) = match declaration {
            Declaration::Attackers { attackers, .. } => (
                "Choose attackers and their defenders.",
                "Declare attackers",
                if attackers.is_empty() {
                    "Attack with all"
                } else {
                    "Clear attackers"
                },
                board
                    .iter()
                    .filter(|body| attackers.iter().any(|&(id, _)| id == body.id))
                    .map(|body| view::card_id(&body.card).map(card_reference))
                    .collect::<io::Result<Vec<_>>>()?,
                board
                    .iter()
                    .filter(|body| !self.game.attacks_prohibited() && body.can_declare_attack())
                    .map(|body| view::card_id(&body.card).map(card_reference))
                    .collect::<io::Result<Vec<_>>>()?,
            ),
            Declaration::Blockers { attacker, .. } => (
                "Choose an attacker, then choose its blockers.",
                "Declare blockers",
                "Clear blocks",
                self.game
                    .player(owner.opponent())
                    .battlefield
                    .iter()
                    .filter(|body| *attacker == Some(body.id))
                    .map(|body| view::card_id(&body.card).map(card_reference))
                    .collect::<io::Result<Vec<_>>>()?,
                board
                    .iter()
                    .filter(|body| body.power_toughness().is_some() && !body.tapped)
                    .map(|body| view::card_id(&body.card).map(card_reference))
                    .collect::<io::Result<Vec<_>>>()?,
            ),
        };
        let selection = marked_selection(0, Vec::new(), Vec::new(), chosen, actionable);
        self.send_call(peer, "setSelection", &[selection])?;
        self.send_call(
            peer,
            "showPromptMessage",
            &[viewer.clone(), text(message), None],
        )?;
        self.send_buttons_with_cancel(peer, viewer, confirm, true, Some(alternate))?;
        self.send_call(peer, "showCombat", &[])
    }
}

fn confirm_attackers(
    game: &mut Game,
    attackers: &[(u64, Option<CombatDefender>)],
) -> Result<(), &'static str> {
    let active = game.active;
    let mut indices = Vec::new();
    let mut defenders = Vec::new();
    for &(id, defender) in attackers {
        let index = game
            .player(active)
            .battlefield
            .iter()
            .position(|body| body.id == id)
            .ok_or("attacker left the battlefield")?;
        indices.push(index);
        if let Some(defender) = defender {
            defenders.push((index, defender));
        }
    }
    game.declare_attacks_at_defenders(&indices, &defenders, |_| true)
        .map(|_| ())
}

fn edit_declaration(
    game: &mut Game,
    declaration: &mut Declaration,
    input: PlayerInput,
) -> Result<(), &'static str> {
    let active = game.active;
    match (declaration, input) {
        (Declaration::Attackers { defender, .. }, PlayerInput::SelectPlayer(id))
            if id == active.opponent() as i32 =>
        {
            *defender = None;
        }
        (
            Declaration::Attackers {
                defender,
                attackers,
            },
            PlayerInput::SelectCard(card),
        ) => {
            let opposing = active.opponent();
            let selected_defender = [active, opposing].into_iter().find_map(|controller| {
                let player = game.player(controller);
                let body = player
                    .battlefield
                    .iter()
                    .find(|b| view::card_id(&b.card).ok() == Some(card))?;
                let permanent = PermanentRef {
                    controller,
                    id: body.id,
                };
                if body.battle_protector() == Some(opposing) {
                    Some(CombatDefender::Battle {
                        battle: permanent,
                        protector: opposing,
                    })
                } else if controller == opposing && body.is_planeswalker() {
                    Some(CombatDefender::Planeswalker(permanent))
                } else {
                    None
                }
            });
            if selected_defender.is_some() {
                *defender = selected_defender;
            } else {
                let body = game
                    .player(active)
                    .battlefield
                    .iter()
                    .find(|body| {
                        body.can_declare_attack() && view::card_id(&body.card).ok() == Some(card)
                    })
                    .filter(|_| !game.attacks_prohibited())
                    .ok_or("illegal attacker")?;
                if let Some(index) = attackers.iter().position(|&(id, _)| id == body.id) {
                    if attackers[index].1 == *defender {
                        attackers.remove(index);
                    } else {
                        attackers[index].1 = *defender;
                    }
                } else {
                    attackers.push((body.id, *defender));
                }
            }
        }
        (Declaration::Attackers { attackers, .. }, PlayerInput::Cancel)
            if !attackers.is_empty() =>
        {
            attackers.clear()
        }
        (
            Declaration::Attackers {
                defender,
                attackers,
            },
            PlayerInput::AlphaStrike | PlayerInput::Cancel,
        ) => {
            if !game.attacks_prohibited() {
                for body in &game.player(active).battlefield {
                    if body.can_declare_attack() && !attackers.iter().any(|&(id, _)| id == body.id)
                    {
                        attackers.push((body.id, *defender));
                    }
                }
            }
        }
        (Declaration::Blockers { attacker, draft }, PlayerInput::SelectCard(card)) => {
            if let Some(body) =
                game.player(active).battlefield.iter().find(|body| {
                    body.is_attacking() && view::card_id(&body.card).ok() == Some(card)
                })
            {
                *attacker = Some(body.id);
            } else {
                let attacker = attacker.ok_or("choose an attacker first")?;
                let blocker = game
                    .player(active.opponent())
                    .battlefield
                    .iter()
                    .find(|body| view::card_id(&body.card).ok() == Some(card))
                    .ok_or("blocker is not controlled by the defender")?
                    .id;
                let mut next = draft.clone();
                if next.blockers_of(attacker).contains(&blocker) {
                    next.remove_block_assignment(attacker, blocker);
                } else {
                    next.undo_blocking_assignment(blocker);
                    next.add_blocker(attacker, blocker)?;
                }
                game.preview_block_declaration(&next)?;
                *draft = next;
            }
        }
        (Declaration::Blockers { draft, .. }, PlayerInput::Cancel) => {
            let mut next = BlockDeclaration::new(active);
            for body in &game.player(active).battlefield {
                if body.is_attacking() {
                    next.add_attacker(body.id);
                }
            }
            game.preview_block_declaration(&next)?;
            *draft = next;
        }
        _ => return Err("invalid combat input"),
    }
    Ok(())
}
