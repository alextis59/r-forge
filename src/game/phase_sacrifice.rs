//! Sacrifice instructions resolve with the original trigger controller and turn player.
pub use super::phase_trigger::PlayerFilter;
use super::{
    Destination, Game, InPlay, Outcome, Phase, PlayerResult, Seat, StackItem, control::Visit,
};
use crate::mana::ManaCost;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Who {
    Controller,
    Opponent,
    Active,
    Each,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Amount {
    Fixed(u16),
    GraveyardSpells(u16),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Penalty {
    pub life: Amount,
    pub sacrifice_source: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Instruction<'a> {
    Source {
        unless: Option<Arc<ManaCost>>,
    },
    Choose {
        who: Who,
        valid: &'a str,
        penalty: Option<Penalty>,
    },
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub phase: Phase,
    pub turn: PlayerFilter,
    pub enchanted_player_only: bool,
    pub instruction: Instruction<'a>,
}
#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    controller: Seat,
    active: Seat,
    source: Visit,
    instruction: Instruction<'a>,
    mandatory_sacrifice: bool,
}
impl<'a> Pending<'a> {
    pub(super) fn opponents(controller: Seat, active: Seat, source: Visit, valid: &'a str) -> Self {
        Self {
            controller,
            active,
            source,
            instruction: Instruction::Choose {
                who: Who::Opponent,
                valid,
                penalty: None,
            },
            mandatory_sacrifice: true,
        }
    }

    fn recipients<'g>(&'g self, game: &'g Game, who: Who) -> impl Iterator<Item = Seat> + 'g {
        game.seat_order_from(self.active)
            .filter(|&seat| game.player_result(seat) == Some(PlayerResult::Playing))
            .filter(move |s| match who {
                Who::Each => true,
                Who::Controller => *s == self.controller,
                Who::Active => *s == self.active,
                Who::Opponent => !game.allied(*s, self.controller),
            })
    }
    fn eligible(&self, body: &InPlay, valid: &str) -> bool {
        body.can_be_sacrificed()
            && valid.split(',').any(|clause| {
                let (kind, quality) = clause.split_once('.').unwrap_or((clause, ""));
                let matches_type = match kind {
                    "Permanent" => true,
                    "Creature" => body.power_toughness().is_some(),
                    _ => body.card.has_type(kind),
                };
                matches_type
                    && match quality {
                        "" => true,
                        "!token" => !body.card.is_token,
                        "Other" => Visit::of(body) != Some(self.source),
                        "MonoColor" => body.card.colors.count_ones() == 1,
                        other => other
                            .strip_prefix("non")
                            .is_some_and(|kind| !body.card.has_type(kind)),
                    }
            })
    }
    fn loss(&self, game: &Game, penalty: Option<Penalty>) -> i32 {
        match penalty.map(|p| p.life) {
            None => 0,
            Some(Amount::Fixed(n)) => n.into(),
            Some(Amount::GraveyardSpells(n)) => {
                let count = game
                    .player(self.controller)
                    .graveyard
                    .iter()
                    .filter(|c| !c.is_token && (c.has_type("Instant") || c.has_type("Sorcery")))
                    .count();
                i32::try_from(count)
                    .unwrap_or(i32::MAX)
                    .saturating_mul(n.into())
            }
        }
    }
}

impl<'a> Game<'a> {
    pub(super) fn queue_phase_sacrifices(&mut self, controller: Seat) {
        let player = &self.players[controller as usize];
        if !player.seen_phase_sacrifice {
            return;
        }
        let mut triggers = Vec::new();
        for body in &player.battlefield {
            let Some(source) = Visit::of(body) else {
                continue;
            };
            for rule in body
                .card
                .phase_sacrifices
                .iter()
                .filter(|rule| rule.phase == self.phase)
            {
                let names_player = matches!(
                    rule.instruction,
                    Instruction::Choose {
                        who: Who::Active,
                        ..
                    }
                );
                for active in self.phase_trigger_players(controller, rule.turn, names_player) {
                    if rule.enchanted_player_only && body.enchanted_player != Some(active) {
                        continue;
                    }
                    triggers.push(StackItem::PhaseSacrifice(Pending {
                        controller,
                        active,
                        source,
                        instruction: rule.instruction.clone(),
                        mandatory_sacrifice: rule.enchanted_player_only,
                    }));
                }
            }
        }
        if self.phase == Phase::Upkeep {
            self.pending_triggers[controller as usize].extend(triggers);
        } else {
            self.stack.triggers(controller, triggers);
        }
    }
    /// Choose a permanent per sacrificing seat. An optional sacrifice can be declined.
    pub fn resolve_phase_sacrifice<const N: usize>(
        &mut self,
        choices: [Option<u64>; N],
    ) -> Result<(), &'static str> {
        let Some(StackItem::PhaseSacrifice(p)) = self.stack.last() else {
            return Err("expected phase sacrifice");
        };
        self.validate_sacrifice_choices(p, &choices)?;
        let pending = p.clone();
        self.stack.pop();
        self.apply_phase_sacrifice(pending, Some(&choices), true);
        self.check_losses();
        Ok(())
    }

    pub(super) fn validate_sacrifice_choices(
        &self,
        p: &Pending,
        choices: &[Option<u64>],
    ) -> Result<(), &'static str> {
        if choices.iter().skip(self.seats().len()).any(Option::is_some) {
            return Err("a sacrifice choice names a seat outside the game");
        }
        let Instruction::Choose {
            who,
            valid,
            penalty,
        } = p.instruction
        else {
            return Err("expected a choice of permanents");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        for &seat in self.seats() {
            let recipient = p.recipients(self, who).any(|s| s == seat);
            let mut candidates = self
                .player(seat)
                .battlefield
                .iter()
                .filter(|b| p.eligible(b, valid));
            match choices.get(seat as usize).copied().flatten() {
                Some(id) if !recipient || !candidates.any(|b| b.id == id) => {
                    return Err("ineligible sacrifice");
                }
                None if recipient
                    && (penalty.is_none() || p.mandatory_sacrifice)
                    && candidates.next().is_some() =>
                {
                    return Err("a sacrifice is required");
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub fn resolve_phase_mana_payment(&mut self, pay: bool) -> Result<(), &'static str> {
        let Some(StackItem::PhaseSacrifice(p)) = self.stack.last() else {
            return Err("expected phase sacrifice");
        };
        let Instruction::Source { unless: Some(cost) } = &p.instruction else {
            return Err("expected a mana payment");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if pay
            && self
                .player(p.controller)
                .pay_ability(**cost, 0, Default::default())
                .is_none()
        {
            return Err("cannot pay the mana cost");
        }
        let pending = p.clone();
        self.stack.pop();
        self.apply_phase_sacrifice(pending, None, pay);
        self.check_losses();
        Ok(())
    }
    pub(super) fn apply_phase_sacrifice(
        &mut self,
        p: Pending,
        choices: Option<&[Option<u64>]>,
        pay: bool,
    ) {
        let sacrifice_source = match &p.instruction {
            Instruction::Source { unless } => {
                if pay
                    && let Some(cost) = unless
                    && let Some(plan) =
                        self.player(p.controller)
                            .pay_ability(**cost, 0, Default::default())
                {
                    self.spend_mana_sources(p.controller, plan);
                    return;
                }
                true
            }
            Instruction::Choose {
                who,
                valid,
                penalty,
            } => {
                let loss = p.loss(self, *penalty);
                let mut lost = Vec::new();
                let mut declined = Vec::new();
                for seat in p.recipients(self, *who) {
                    let player = self.player(seat);
                    let choose = choices.map_or_else(
                        || {
                            let lethal = loss >= player.life
                                && !player.life_total_frozen()
                                && !self.loss_prevented(seat);
                            if penalty.is_some()
                                && !p.mandatory_sacrifice
                                && seat != p.controller
                                && !lethal
                            {
                                return None;
                            }
                            crate::state_evaluator::choose_fodder(
                                player.battlefield.iter().filter(|b| p.eligible(b, valid)),
                            )
                            .map(|b| b.id)
                        },
                        |ids| ids.get(seat as usize).copied().flatten(),
                    );
                    if let Some(id) = choose {
                        lost.push((seat, id));
                    } else {
                        declined.push(seat);
                    }
                }
                let moved = lost
                    .into_iter()
                    .map(|(seat, id)| {
                        let board = &mut self.player_mut(seat).battlefield;
                        let index = board.iter().position(|b| b.id == id).unwrap();
                        (seat, board.remove(index))
                    })
                    .collect::<Vec<_>>();
                self.leave_together(moved, Destination::Graveyard);
                for &seat in &declined {
                    self.change_life(seat, -loss);
                }
                !declined.is_empty() && penalty.is_some_and(|p| p.sacrifice_source)
            }
        };
        if sacrifice_source
            && let Some(source) = p.source.find(self)
            && source.controller == p.controller
        {
            self.sacrifice_permanent_id(source.controller, source.id);
        }
    }
}
