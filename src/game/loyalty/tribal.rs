use super::*;
use crate::game::ability_loss::TemporaryKeyword;
use crate::game::{Destination, ResolutionChoice, counters::EntryOrigin};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptionalChoice {
    Decline,
    BottomRevealed(bool),
    Deploy(usize),
    SacrificeArtifact(u64),
    Sacrifice { permanent: u64, target: Target },
}

#[derive(Clone, Copy, Debug)]
pub(in crate::game) struct Drain {
    pub(in crate::game) source: DamageSource,
    seat: Seat,
    target: Locked,
    damage: u16,
    life: u16,
}

impl Game<'_> {
    /// Choose a card or decline as the optional loyalty effect resolves. An invalid
    /// choice leaves the ability on the stack and preserves the battlefield.
    pub fn resolve_optional_loyalty(&mut self, choice: OptionalChoice) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Loyalty(Pending {
                effect: Effect::SacrificeForDrain { .. }
                    | Effect::DeployCreature(_)
                    | Effect::SacrificeArtifactToReturn
                    | Effect::RevealCreatureOrWalker,
                ..
            }))
        ) {
            return Err("expected an optional loyalty effect");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::LoyaltyOptional(choice), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn best_tribal_hand_card(&self, seat: Seat, tribe: &str) -> Option<usize> {
        self.player(seat)
            .hand
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.has_type("Creature") && c.has_type(tribe) && self.can_enter_attached(seat, c)
            })
            .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
            .map(|(i, _)| i)
    }

    fn drain_target(&self, seat: Seat, colors: u8, n: u16) -> Option<Target> {
        let enemy = seat.opponent();
        let player = Target::Player(enemy);
        let player_valid = self.damage_target_legal(seat, player, colors);
        if player_valid && self.player(enemy).life <= i32::from(n) {
            return Some(player);
        }
        let mut best = None;
        for b in &self.player(enemy).battlefield {
            let t = Target::Creature {
                controller: enemy,
                id: b.id,
            };
            if !self.damage_target_legal(seat, t, colors) {
                continue;
            }
            let kills = b.is_planeswalker() && b.loyalty_counters <= n
                || b.power_toughness().is_some_and(|(_, h)| {
                    u32::from(h) <= u32::from(n).saturating_add(b.marked_damage())
                        && !b.has_indestructible()
                });
            let value = if kills {
                crate::state_evaluator::deploy_value(&b.card)
            } else {
                0
            };
            if best.is_none_or(|(v, _)| value > v) {
                best = Some((value, t));
            }
        }
        best.filter(|(v, _)| *v > 0)
            .map(|(_, t)| t)
            .or(player_valid.then_some(player))
            .or(best.map(|(_, t)| t))
    }

    pub(super) fn resolve_tribal(
        &mut self,
        p: Pending,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let seat = p.seat;
        let chosen = match selection {
            ResolutionChoice::LoyaltyOptional(c) => Some(c),
            _ => None,
        };
        let colors = p.source.at_resolution(self).colors;
        match p.effect {
            Effect::TribalPump(tribe) => {
                let Locked::Permanent(v) = p.targets else {
                    return Err("missing pump target");
                };
                let Some(r) = v.find(self) else {
                    return Ok(());
                };
                if self
                    .lock_loyalty_targets(seat, colors, &p.effect, Targets::Permanent(r))
                    .is_none()
                {
                    return Ok(());
                }
                let stamp = self.next_effect_timestamp();
                let b = self
                    .player_mut(r.controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == r.id)
                    .unwrap();
                b.grant_until_cleanup(TemporaryKeyword::Deathtouch, stamp);
                b.grant_until_cleanup(TemporaryKeyword::Lifelink, stamp);
                if b.card.has_type(tribe) {
                    self.put_plus_counters(seat, r.controller, r.id, 1);
                }
            }
            Effect::DeployCreature(tribe) => {
                let i = match chosen {
                    Some(OptionalChoice::Decline) => return Ok(()),
                    Some(OptionalChoice::Deploy(i)) => i,
                    None => {
                        let Some(i) = self.best_tribal_hand_card(seat, tribe) else {
                            return Ok(());
                        };
                        i
                    }
                    _ => return Err("expected a hand card"),
                };
                if !self.player(seat).hand.get(i).is_some_and(|c| {
                    c.has_type("Creature") && c.has_type(tribe) && self.can_enter_attached(seat, c)
                }) {
                    return Err("illegal creature in hand");
                }
                let c = self.player_mut(seat).hand.remove(i);
                self.enter_permanents(seat, c, false, 1, EntryOrigin::Hand);
            }
            Effect::SacrificeForDrain {
                tribe,
                damage,
                life,
            } => {
                let (victim, explicit) = match chosen {
                    Some(OptionalChoice::Decline) => return Ok(()),
                    Some(OptionalChoice::Sacrifice { permanent, target }) => {
                        (permanent, Some(target))
                    }
                    None => {
                        let p = self.player(seat);
                        let Some(fodder) = crate::state_evaluator::choose_fodder(
                            p.battlefield.iter().filter(|b| b.card.has_type(tribe)),
                        ) else {
                            return Ok(());
                        };
                        let Some(aim) = self.drain_target(seat, colors, damage) else {
                            return Ok(());
                        };
                        let worth = match aim {
                            Target::Player(s) if self.player(s).life <= i32::from(damage) => {
                                i64::MAX
                            }
                            Target::Creature { controller, id } => self
                                .loyalty_host(controller, id)
                                .map_or(0, |b| crate::state_evaluator::sacrifice_value(b)),
                            _ => 0,
                        };
                        if crate::state_evaluator::sacrifice_value(fodder) > worth {
                            return Ok(());
                        }
                        (fodder.id, None)
                    }
                    _ => return Err("expected a sacrifice decision"),
                };
                let pseat = self.player_mut(seat);
                let idx = pseat
                    .battlefield
                    .iter()
                    .position(|b| b.id == victim && b.card.has_type(tribe) && b.can_be_sacrificed())
                    .ok_or("illegal sacrifice")?;
                let victim = pseat.battlefield.remove(idx);
                let creature = victim.power_toughness().is_some();
                self.leave_battlefield(seat, victim, Destination::Graveyard);
                if !creature {
                    return Ok(());
                }
                let Some(target) = explicit.or_else(|| self.drain_target(seat, colors, damage))
                else {
                    return Ok(());
                };
                if !self.damage_target_legal(seat, target, colors) {
                    return Err("illegal sacrifice trigger target");
                }
                let target = match target {
                    Target::Player(s) => Locked::Player(s),
                    Target::Creature { controller, id } => Locked::Permanent(
                        Visit::of(self.loyalty_host(controller, id).unwrap())
                            .ok_or("missing target identity")?,
                    ),
                    _ => return Err("expected a damage target"),
                };
                self.pending_triggers[seat as usize].push(StackItem::SacrificeDrain(Drain {
                    source: p.source,
                    seat,
                    target,
                    damage,
                    life,
                }));
            }
            _ => return Err("expected a tribal loyalty ability"),
        }
        Ok(())
    }

    pub(in crate::game) fn resolve_sacrifice_drain(&mut self, d: Drain) {
        let target = match d.target {
            Locked::Player(s) => Target::Player(s),
            Locked::Permanent(v) => {
                let Some(r) = v.find(self) else { return };
                Target::Creature {
                    controller: r.controller,
                    id: r.id,
                }
            }
            _ => return,
        };
        if d.source.legal_ability_target(self, target) {
            self.deal_damage(target, d.damage, true, d.source);
            self.change_life_from_ability(d.seat, i32::from(d.life), d.seat);
        }
    }
}
