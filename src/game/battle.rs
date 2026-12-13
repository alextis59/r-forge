//! Siege protection, defense counters, and the triggered back-face cast.
use super::{
    CastCosts, CastFrom, CombatDefender, Destination, Game, InPlay, ResolutionChoice, Seat,
    StackItem, Target,
    commander::{ExileCast, ExilePermission},
    control::Visit,
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Defeated {
    controller: Seat,
    source: Visit,
}

impl InPlay<'_> {
    pub fn battle_protector(&self) -> Option<Seat> {
        self.battle_protector.filter(|_| self.is_battle())
    }

    pub(crate) fn is_battle(&self) -> bool {
        self.card.has_type("Battle")
    }

    pub(super) fn remove_defense(&mut self, n: u16, controller: Seat) -> Option<Defeated> {
        if self.defense_counters == 0 || n == 0 || !self.is_battle() {
            return None;
        }
        self.defense_counters = self.defense_counters.saturating_sub(n);
        (self.defense_counters == 0).then(|| Defeated {
            controller,
            source: Visit::of(self).expect("a battle on the battlefield has an identity"),
        })
    }
}

impl Game<'_> {
    pub(super) fn refresh_battle_protectors(&mut self, controller: Seat) {
        if !self.player(controller).seen_battle {
            return;
        }
        let valid = self
            .opponents(controller)
            .fold(0u8, |mask, s| mask | (1 << s as u8));
        let first = self.opponents(controller).next();
        let attacked = self.attacked_battles(controller);
        for body in &mut self.player_mut(controller).battlefield {
            let old = body.battle_protector;
            if body.is_battle()
                && (old == Some(controller)
                    || old.is_none_or(|s| valid & (1 << s as u8) == 0)
                        && !attacked.contains(&body.id))
            {
                body.battle_protector = first;
            }
        }
    }

    fn attacked_battles(&self, controller: Seat) -> Vec<u64> {
        self.players
            .iter()
            .flat_map(|p| &p.battlefield)
            .filter_map(|b| match b.assigned_defender() {
                Some(super::CombatDefender::Battle { battle, .. })
                    if battle.controller == controller && b.is_attacking() =>
                {
                    Some(battle.id)
                }
                _ => None,
            })
            .collect()
    }

    pub(super) fn battles_to_graveyard(&self, controller: Seat) -> Vec<u64> {
        if !self.player(controller).seen_battle {
            return Vec::new();
        }
        self.player(controller)
            .battlefield
            .iter()
            .filter(|b| {
                b.is_battle()
                    && (b.battle_protector.is_none()
                        || b.defense_counters == 0 && !self.battle_trigger_waits(b))
            })
            .map(|b| b.id)
            .collect()
    }

    fn battle_trigger_waits(&self, battle: &InPlay) -> bool {
        let source = Visit::of(battle);
        let matches = |item: &StackItem| match item {
            StackItem::BattleDefeated(defeated) => Some(defeated.source) == source,
            StackItem::Entry { source_visit, .. } => source.is_some() && *source_visit == source,
            _ => false,
        };
        self.stack.has_source_trigger(matches)
            || self.pending_triggers.iter().flatten().any(matches)
    }

    pub fn remove_defense_counters(
        &mut self,
        target: PermanentRef,
        count: u16,
    ) -> Result<(), &'static str> {
        let battle = self
            .player_mut(target.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id && b.is_battle())
            .ok_or("battle is no longer on the battlefield")?;
        if let Some(defeated) = battle.remove_defense(count, target.controller) {
            self.queue_battle_defeat(defeated);
        }
        self.check_losses();
        Ok(())
    }

    pub(super) fn queue_battle_defeat(&mut self, defeated: Defeated) {
        self.pending_triggers[defeated.controller as usize]
            .push(StackItem::BattleDefeated(defeated));
    }

    pub(crate) fn preferred_combat_defenders(
        &self,
        seat: Seat,
        attackers: &[usize],
    ) -> Vec<(usize, CombatDefender)> {
        let opponent = seat.opponent();
        let mut assigned = self
            .preferred_walker_defenders(seat, attackers)
            .into_iter()
            .map(|(index, id)| {
                (
                    index,
                    CombatDefender::Planeswalker(PermanentRef {
                        controller: opponent,
                        id,
                    }),
                )
            })
            .collect::<Vec<_>>();
        let player = self.player(seat);
        if !player.seen_battle || attackers.is_empty() {
            return assigned;
        }
        let mut sieges = player
            .battlefield
            .iter()
            .filter(|b| b.defense_counters > 0 && b.battle_protector() == Some(opponent))
            .collect::<Vec<_>>();
        if sieges.is_empty() {
            return assigned;
        }
        let taxed = self.attack_tax(seat) > 0;
        let enemy = self.player(opponent);
        let mut attackers = attackers
            .iter()
            .filter_map(|&index| {
                let body = player.battlefield.get(index)?;
                let stats = super::combat::Stats::read(body)?;
                let can_block = enemy
                    .battlefield
                    .iter()
                    .any(|b| b.legal_blocker_for(body, self.blocking_power_limit()));
                let power = u32::from(stats.power) * (1 + u32::from(stats.keywords.double_strike));
                Some((index, power, can_block, stats.keywords.infect, body))
            })
            .collect::<Vec<_>>();
        if !taxed
            && attackers
                .iter()
                .filter(|(_, _, blocked, infect, _)| !blocked && !infect)
                .map(|(_, power, _, _, _)| power)
                .sum::<u32>()
                >= enemy.life.max(1) as u32
        {
            return assigned;
        }
        attackers.retain(|(index, power, _, _, body)| {
            *power != 0
                && !assigned.iter().any(|&(i, _)| i == *index)
                && (taxed
                    || body.attack_requirement_score(Some(opponent))
                        == body.attack_requirement_score(None))
        });
        attackers.sort_by_key(|(_, power, blocked, _, _)| (*blocked, std::cmp::Reverse(*power)));
        sieges.sort_by_key(|body| body.defense_counters);
        let mut next = 0;
        for siege in sieges {
            let defender = CombatDefender::Battle {
                battle: PermanentRef {
                    controller: seat,
                    id: siege.id,
                },
                protector: opponent,
            };
            let mut required = u32::from(siege.defense_counters);
            let mut end = next;
            while required > 0 {
                let Some(&(_, power, blocked, _, _)) = attackers.get(end) else {
                    break;
                };
                if blocked && !taxed {
                    break;
                }
                required = required.saturating_sub(power);
                end += 1;
            }
            if required == 0 || taxed {
                assigned.extend(
                    attackers[next..end]
                        .iter()
                        .map(|(i, _, _, _, _)| (*i, defender)),
                );
                next = end;
            }
        }
        assigned
    }

    /// Resolve the defeat trigger. An absent target declines the cast.
    pub fn resolve_battle_defeat(&mut self, cast: Option<Target>) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::BattleDefeated(_))) {
            return Err("expected a Siege defeat trigger");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::CastDefeatedBattle(cast), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn apply_battle_defeat(
        &mut self,
        defeated: Defeated,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let Some(location) = defeated.source.find(self) else {
            return Ok(());
        };
        let body = self.permanent_by_ref(location).expect("battlefield visit");
        let owner = body.card.owner.unwrap_or(location.controller);
        let id = self.player(owner).next_exile;
        self.remove_target(
            Target::Creature {
                controller: location.controller,
                id: location.id,
            },
            Destination::Exile,
        );
        if matches!(selection, ResolutionChoice::CastDefeatedBattle(None)) {
            return Ok(());
        }

        let mut next = self.clone();
        let Some(card) = next
            .player_mut(owner)
            .exile
            .iter_mut()
            .find(|c| c.exile_id == Some(id) && c.game_id == Some(defeated.source.card_id()))
        else {
            return Ok(());
        };
        if card.other_face().is_none_or(|back| back.is_land()) {
            return Ok(());
        }
        card.change_face(true);
        card.exile_id = Some(id);
        let caster = defeated.controller;
        let from = CastFrom::EffectExile(ExileCast {
            id,
            owner: Some(owner),
            permission: ExilePermission::Free,
        });
        let target = match selection {
            ResolutionChoice::CastDefeatedBattle(choice) => choice,
            _ => next.exile_target(
                caster,
                from.card_in(&next, caster).expect("exiled back face"),
            ),
        };
        if let Some(target) = target {
            match next.commit_cast(caster, from, target, CastCosts::default(), |_, _| {}) {
                Ok(()) => self.commit_game_copy(next),
                Err(error) if matches!(selection, ResolutionChoice::CastDefeatedBattle(_)) => {
                    return Err(error);
                }
                Err(_) => {}
            }
        }
        Ok(())
    }
}
