use super::{CombatDefender, Game, InPlay, PermanentRef, Seat, Stats, TableAttack, TableBlock};
use std::{cmp::Reverse, collections::HashSet};

impl Game<'_> {
    pub(in crate::game) fn choose_table_attackers(&self) -> Result<Vec<TableAttack>, &'static str> {
        if self.attacks_prohibited() {
            return Ok(Vec::new());
        }
        let maximum = self
            .combat_limit(|card| card.max_attackers)
            .unwrap_or(usize::MAX);
        let mut attackers = self.required_table_attackers(maximum);
        let mut optional: Vec<_> = self
            .turn_players()
            .filter(|&seat| self.decision_controller(seat) == seat)
            .flat_map(|seat| {
                self.player(seat)
                    .battlefield
                    .iter()
                    .filter(|body| body.can_declare_attack())
                    .map(move |body| {
                        (
                            PermanentRef {
                                controller: seat,
                                id: body.id,
                            },
                            body,
                        )
                    })
            })
            .collect();
        optional
            .sort_by_key(|(_, body)| Reverse(body.power_toughness().map_or(0, |(power, _)| power)));
        for (reference, body) in optional {
            if attackers.len() == maximum {
                break;
            }
            if attackers.iter().any(|a| a.attacker == reference) {
                continue;
            }
            if let Some(defender) = self.best_table_defender(reference.controller, body, &attackers)
            {
                attackers.push(TableAttack {
                    attacker: reference,
                    defender,
                });
            }
        }
        self.validate_table_attackers(&attackers)?;
        Ok(attackers)
    }

    fn best_table_defender(
        &self,
        seat: Seat,
        attacker: &InPlay,
        declared: &[TableAttack],
    ) -> Option<CombatDefender> {
        let stats = Stats::read(attacker)?;
        if stats.power == 0 {
            return None;
        }
        self.opponents(seat)
            .filter_map(|defending| {
                if !self.defender_has_attack_land(defending, attacker) {
                    return None;
                }
                let fallback = if self.defender_permits_attacker(defending, attacker) {
                    self.free_combat_defender(defending)?
                } else {
                    self.battle_defenders(defending).next()?
                };
                let blockers = self
                    .playing_seats()
                    .filter(|&member| self.shares_combat_with(defending, member))
                    .flat_map(|member| {
                        self.player(member).battlefield.iter().filter(move |body| {
                            attacker.keywords().landwalk & self.player(member).landwalk_qualities()
                                == 0
                                && body.legal_blocker_for(attacker, self.blocking_power_limit())
                        })
                    });
                let mut can_block = 0;
                let mut will_trade_down = false;
                for body in blockers {
                    let blocker = Stats::read(body).expect("legal blocker");
                    can_block += 1;
                    let survives = blocker.power == 0
                        || !lethal(blocker, stats)
                        || stats.strikes(true) && !blocker.strikes(true) && lethal(stats, blocker);
                    let favorable = lethal(stats, blocker)
                        && crate::state_evaluator::sacrifice_value(body)
                            >= crate::state_evaluator::sacrifice_value(attacker);
                    will_trade_down |= !survives && !favorable;
                }
                let committed = declared
                    .iter()
                    .filter(|attack| self.shares_combat_with(defending, attack.defender.player()))
                    .count();
                let unblocked = can_block <= committed || stats.keywords.menace && can_block < 2;
                let life = self.player(defending).life;
                let lethal = unblocked
                    && matches!(fallback, CombatDefender::Player(_))
                    && !self.loss_prevented(defending)
                    && i32::from(stats.power) >= life;
                let siege = if unblocked
                    && !lethal
                    && self.player(seat).seen_battle
                    && attacker.attack_requirement_score(Some(defending))
                        == attacker.attack_requirement_score(None)
                {
                    self.battle_defenders(defending)
                        .find(|defender| match *defender {
                            CombatDefender::Battle { battle, .. } if battle.controller == seat => {
                                self.permanent_by_ref(battle).is_some_and(|body| {
                                    let power = u32::from(stats.power)
                                        * (1 + u32::from(stats.keywords.double_strike));
                                    body.defense_counters > 0
                                        && power >= u32::from(body.defense_counters)
                                        && !declared.iter().any(|a| a.defender == *defender)
                                })
                            }
                            _ => false,
                        })
                } else {
                    None
                };
                (!will_trade_down || unblocked).then_some((
                    siege.unwrap_or(fallback),
                    (
                        lethal,
                        siege.is_some(),
                        unblocked,
                        Reverse(can_block),
                        Reverse(life),
                    ),
                ))
            })
            .max_by_key(|(_, value)| *value)
            .map(|(defender, _)| defender)
    }

    pub(in crate::game) fn choose_table_blockers(&self) -> Vec<TableBlock> {
        let maximum = self
            .combat_limit(|card| card.max_blockers)
            .unwrap_or(usize::MAX);
        let mut attacks: Vec<_> = self
            .table_fights()
            .iter()
            .filter_map(|fight| {
                let body = self.permanent_by_ref(fight.attack.attacker)?;
                let stats = Stats::read(body)?;
                body.is_attacking().then_some((fight.attack, stats))
            })
            .collect();
        let mut pressure = [0i64; Seat::MAX];
        for (attack, stats) in &attacks {
            if let CombatDefender::Player(seat) = attack.defender {
                pressure[self.turn_lead(seat) as usize] += i64::from(stats.power);
            }
        }
        attacks.sort_by_key(|(_, stats)| Reverse(stats.power));
        let mut chosen = Vec::new();
        let mut used = HashSet::new();
        for (attack, stats) in attacks {
            let defender = attack.defender.player();
            let lead = self.turn_lead(defender) as usize;
            let protects = match attack.defender {
                CombatDefender::Player(_) => {
                    pressure[lead] >= i64::from(self.player(defender).life)
                }
                CombatDefender::Planeswalker(walker) => self
                    .permanent_by_ref(walker)
                    .is_some_and(|body| stats.power >= body.loyalty_counters),
                CombatDefender::Battle { battle, .. } => {
                    battle.controller == defender
                        && self
                            .permanent_by_ref(battle)
                            .is_some_and(|body| stats.power >= body.defense_counters)
                }
            };
            let (blockers, stopped) =
                self.best_table_block(attack, stats, protects, &used, maximum - chosen.len());
            if matches!(attack.defender, CombatDefender::Player(_)) {
                pressure[lead] -= i64::from(stopped);
            }
            for blocker in blockers {
                used.insert(blocker);
                chosen.push(TableBlock {
                    attacker: attack.attacker,
                    blocker,
                });
            }
        }
        self.complete_table_block_plan(chosen)
    }

    fn best_table_block(
        &self,
        attack: TableAttack,
        stats: Stats,
        protects: bool,
        used: &HashSet<PermanentRef>,
        limit: usize,
    ) -> (Vec<PermanentRef>, u16) {
        let minimum = if stats.keywords.menace { 2 } else { 1 };
        if limit < minimum || stats.power == 0 {
            return (Vec::new(), 0);
        }
        let Some(attacker) = self.permanent_by_ref(attack.attacker) else {
            return (Vec::new(), 0);
        };
        let mut candidates: Vec<_> = self
            .playing_seats()
            .flat_map(|seat| {
                self.player(seat)
                    .battlefield
                    .iter()
                    .filter_map(move |body| {
                        let blocker = PermanentRef {
                            controller: seat,
                            id: body.id,
                        };
                        let legal = !used.contains(&blocker)
                            && self.can_block_at_table(TableBlock {
                                attacker: attack.attacker,
                                blocker,
                            });
                        legal.then(|| {
                            (
                                blocker,
                                Stats::read(body).expect("legal blocker"),
                                crate::state_evaluator::sacrifice_value(body),
                            )
                        })
                    })
            })
            .collect();
        candidates.sort_by_key(|&(_, blocker, value)| {
            let kills_first =
                blocker.strikes(true) && !stats.strikes(true) && lethal(blocker, stats);
            let survives = !lethal(stats, blocker) || kills_first;
            Reverse((
                kills_first,
                survives,
                lethal(blocker, stats),
                blocker.power,
                Reverse(value),
            ))
        });
        let mut damage = 0u32;
        let mut cost = 0i64;
        let mut remaining = stats.power;
        let mut best = Vec::new();
        let mut best_stopped = 0;
        let mut best_value = 0;
        for (i, &(_, blocker, value)) in candidates.iter().take(limit).enumerate() {
            let soaks = remaining.min(blocker.lethal_from(stats.deathtouch));
            let strikes = !stats.strikes(true)
                || blocker.strikes(true)
                || soaks < blocker.lethal_from(stats.deathtouch);
            if strikes {
                damage = damage.saturating_add(u32::from(blocker.power));
                if blocker.deathtouch && blocker.power > 0 {
                    damage = damage.max(u32::from(stats.lethal_from(false)));
                }
            }
            if soaks == blocker.lethal_from(stats.deathtouch) && soaks > 0 {
                cost += value;
            }
            remaining -= soaks;
            if i + 1 < minimum {
                continue;
            }
            let dies =
                damage >= u32::from(stats.lethal_from(false)) && !attacker.has_indestructible();
            let stopped = if stats.keywords.trample {
                stats.power - remaining
            } else {
                stats.power
            };
            let trade = i64::from(stopped)
                + if dies {
                    crate::state_evaluator::sacrifice_value(attacker)
                } else {
                    0
                }
                - cost;
            let score = trade
                + if protects && stopped > 0 {
                    1_000 + i64::from(stopped) * 100
                } else {
                    0
                };
            if score > best_value {
                best_value = score;
                best_stopped = stopped;
                best = candidates[..=i]
                    .iter()
                    .map(|(reference, _, _)| *reference)
                    .collect();
            }
        }
        (best, best_stopped)
    }
}

fn lethal(from: Stats, to: Stats) -> bool {
    from.power > 0 && (from.deathtouch || from.power >= to.lethal_from(false))
}
