use super::*;
use crate::game::ability_loss::TemporaryKeyword;

/// Forge's divided planeswalker counter abilities target at most three creatures.
pub type CounterTargets = [Option<(PermanentRef, u16)>; 3];
pub(super) type LockedCounters = [Option<(Visit, u16)>; 3];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CounterDistribution {
    pub(crate) total: u16,
    pub(crate) minimum: usize,
    pub(crate) maximum: usize,
    pub(crate) controlled: bool,
    pub(crate) vigilance: bool,
}

impl CounterDistribution {
    fn legal(self, game: &Game, seat: Seat, colors: u8, r: PermanentRef) -> bool {
        (!self.controlled || r.controller == seat)
            && game.permanent_by_ref(r).is_some_and(|b| {
                b.power_toughness().is_some()
                    && b.permanent_targetable_from(seat, r.controller, colors)
            })
    }

    pub(super) fn lock(
        self,
        game: &Game,
        seat: Seat,
        colors: u8,
        shares: CounterTargets,
    ) -> Option<LockedCounters> {
        let n = shares.iter().flatten().count();
        if !(self.minimum..=self.maximum).contains(&n) {
            return None;
        }
        let mut locked = [None; 3];
        let mut sum = 0u32;
        for (i, pick) in shares.into_iter().enumerate() {
            if let Some((r, amount)) = pick {
                if amount == 0
                    || !self.legal(game, seat, colors, r)
                    || shares[..i].iter().flatten().any(|&(target, _)| target == r)
                {
                    return None;
                }
                locked[i] = Some((Visit::of(game.permanent_by_ref(r)?)?, amount));
                sum += u32::from(amount);
            }
        }
        (n == 0 || sum == u32::from(self.total)).then_some(locked)
    }

    pub(super) fn resolve(self, game: &mut Game, seat: Seat, colors: u8, locked: LockedCounters) {
        let stamp = game.next_effect_timestamp();
        let mut placed = [Vec::new(), Vec::new()];
        for (visit, n) in locked.into_iter().flatten() {
            let Some(r) = visit.find(game) else { continue };
            if !self.legal(game, seat, colors, r) {
                continue;
            }
            if self.vigilance {
                game.player_mut(r.controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == r.id)
                    .unwrap()
                    .grant_until_cleanup(TemporaryKeyword::Vigilance, stamp);
            }
            let added =
                game.apply_stat_counters(r.controller, r.id, crate::game::StatCounter::Plus, n);
            placed[r.controller as usize].push((r.id, added));
        }
        for (controller, ids) in [Seat::One, Seat::Two].into_iter().zip(placed) {
            game.observe_placed_plus_counters(seat, controller, &ids);
        }
    }

    pub(super) fn has_target(self, g: &Game, seat: Seat, colors: u8) -> bool {
        [seat, seat.opponent()].into_iter().any(|controller| {
            g.player(controller).battlefield.iter().any(|b| {
                self.legal(
                    g,
                    seat,
                    colors,
                    PermanentRef {
                        controller,
                        id: b.id,
                    },
                )
            })
        })
    }
}

impl Game<'_> {
    /// Match Forge's simulation picker by taking successive groups of legal targets,
    /// dividing evenly and assigning any remainder to the first creature.
    pub fn divided_loyalty_plays(&self, seat: Seat, source: u64, ability: usize) -> Vec<Play> {
        let Some(host) = self.loyalty_host(seat, source) else {
            return Vec::new();
        };
        let Some(Ability {
            effect: Effect::DistributeCounters(rule),
            ..
        }) = host.card.loyalty_abilities.get(ability)
        else {
            return Vec::new();
        };
        let targets: Vec<_> = [seat, seat.opponent()]
            .into_iter()
            .flat_map(|controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .map(move |b| PermanentRef {
                        controller,
                        id: b.id,
                    })
            })
            .filter(|&r| rule.legal(self, seat, host.card.colors, r))
            .collect();
        let mut plays = Vec::new();
        for start in 0..targets.len() {
            let group = &targets[start..(start + rule.maximum).min(targets.len())];
            if group.len() < rule.minimum {
                break;
            }
            let mut shares = [None; 3];
            let n = group.len() as u16;
            for (i, &r) in group.iter().enumerate() {
                let remainder = if i == 0 { rule.total % n } else { 0 };
                shares[i] = Some((r, rule.total / n + remainder));
            }
            let play = Play {
                source,
                ability,
                targets: Targets::Divided(shares),
                x: 0,
            };
            if self.can_activate_loyalty(seat, play) {
                plays.push(play);
            }
        }
        if targets.is_empty() && rule.minimum == 0 {
            let play = Play {
                source,
                ability,
                targets: Targets::None,
                x: 0,
            };
            if self.can_activate_loyalty(seat, play) {
                plays.push(play);
            }
        }
        plays
    }
}
