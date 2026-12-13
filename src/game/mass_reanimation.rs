//! Forge's mass-reanimation deck scan, opening pieces and cascade timing.
use super::{Card, Game, Seat};
use crate::{ability::field, ai_lists::AiLists, state_evaluator};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Pieces {
    pub payoff: bool,
    pub fuel: bool,
    pub cascade: bool,
}
pub(crate) fn has_cycling(script: &str) -> bool {
    script
        .lines()
        .take_while(|line| *line != "ALTERNATE")
        .any(|l| {
            l.starts_with("K:Cycling:")
                || l.starts_with("K:TypeCycling:")
                || l.strip_prefix("A:AB$ ")
                    .and_then(|a| field(a, "Cost"))
                    .is_some_and(|cost| cost.contains("Discard<1/CARDNAME"))
        })
}

impl Pieces {
    pub fn read(name: &str, types: &str, script: &str) -> Self {
        let has_type = |t| types.split_whitespace().any(|s| s == t);
        if has_type("Land") {
            return Self::default();
        }
        let front = script.split("ALTERNATE").next().unwrap_or_default();
        let spell = has_type("Instant") || has_type("Sorcery");
        let payoff = spell
            && (AiLists::bundled().has("MASS_PAYOFF", Some(name))
                || front
                    .lines()
                    .filter_map(|l| l.strip_prefix("A:"))
                    .any(|a| matches!(field(a, "AILogic"), Some("LivingDeath" | "ReanimateAll"))));
        let cycling = has_cycling(front);
        Self {
            payoff,
            fuel: cycling || spell && super::dredge::self_fuel(front),
            cascade: front.lines().any(|l| l == "K:Cascade"),
        }
    }
}
impl Card<'_> {
    pub(crate) fn mass_pieces(&self) -> Pieces {
        self.opening
            .mass
            .unwrap_or_else(|| Pieces::read(self.name, self.types, self.script))
    }
}
#[derive(Default)]
pub(crate) struct Scan {
    payoffs: usize,
    fuel: usize,
    cascades: usize,
    max_cascade: u32,
    cheapest_other: Option<u32>,
}
impl Scan {
    pub(crate) fn add(&mut self, role: Pieces, value: u32) {
        self.payoffs += usize::from(role.payoff);
        self.fuel += usize::from(role.fuel);
        if role.cascade {
            self.cascades += 1;
            self.max_cascade = self.max_cascade.max(value);
        } else if !role.payoff {
            self.cheapest_other = Some(self.cheapest_other.map_or(value, |v| v.min(value)));
        }
    }
    pub(crate) fn cascade_ceiling(&self) -> Option<u32> {
        (self.cascades >= 4).then_some(self.max_cascade)
    }
    pub(crate) fn plan(&self, creatures: u32, spells: u32) -> Plan {
        let safe = self.cascades >= 2 && self.cheapest_other.is_none_or(|v| v >= self.max_cascade);
        if spells < 12
            || self.payoffs == 0
            || creatures < 10
            || self.fuel < 4 && !(safe && self.cascades >= 3)
        {
            return Plan::default();
        }
        Plan {
            strength: 25
                + 3 * self.fuel.min(12)
                + if safe { 4 * self.cascades.min(8) } else { 0 }
                + 5 * self.payoffs.min(4),
            cascade_safe: safe,
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Plan {
    pub strength: usize,
    pub cascade_safe: bool,
}
impl Plan {
    pub fn active(self) -> bool {
        self.strength > 0
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ruling {
    NoOpinion,
    Skip,
    Play,
}

impl super::Player<'_> {
    pub fn cycling_priority(&self) -> bool {
        self.deck_plan.mass_reanimation.active()
            && self
                .library
                .iter()
                .any(|c| self.deck_plan.mass_payoff(c.name))
    }
    pub fn is_mass_reanimation_deck(&self) -> bool {
        self.cycling_priority() || self.library.iter().any(|c| c.name == "Living End")
    }
}
impl Game<'_> {
    fn swap_swing(&self, seat: Seat) -> i64 {
        let net = |side| {
            let p = self.player(side);
            p.graveyard
                .iter()
                .filter(|c| c.has_type("Creature"))
                .map(state_evaluator::deploy_value)
                .sum::<i64>()
                - p.battlefield
                    .iter()
                    .filter_map(state_evaluator::creature)
                    .sum::<i64>()
        };
        net(seat) - net(seat.opponent())
    }
    pub fn mass_reanimation_progress(&self, seat: Seat) -> i64 {
        let p = self.player(seat);
        let plan = p.deck_plan.mass_reanimation;
        if !plan.active() {
            return 0;
        }
        let available = p.cycling_priority();
        let lands = p.battlefield.iter().filter(|b| b.card.is_land()).count();
        let access = p.hand.iter().any(|c| {
            p.deck_plan.mass_payoff(c.name)
                || available
                    && plan.cascade_safe
                    && c.cascade > 0
                    && c.printed_mana_value() as usize <= lands + 1
        }) || p.exile.iter().any(|c| {
            c.time_counters > 0
                && (p.deck_plan.mass_payoff(c.name) || plan.cascade_safe && c.cascade > 0)
        });
        if access || available {
            self.swap_swing(seat) * if access { 65 } else { 35 } / 100
        } else {
            0
        }
    }
    pub fn mass_cast_ruling(&self, seat: Seat, card: &Card, payable: bool, danger: bool) -> Ruling {
        let p = self.player(seat);
        if !p.is_mass_reanimation_deck() {
            return Ruling::NoOpinion;
        }
        let pieces = card.mass_pieces();
        if pieces.fuel
            && (card.has_type("Instant") || card.has_type("Sorcery"))
            && payable
            && p.library.len() >= 10
            && super::dredge::self_fuel(card.script)
        {
            return Ruling::Play;
        }
        if !pieces.cascade {
            return Ruling::NoOpinion;
        }
        let board = p
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count();
        if danger {
            return if board < 4 {
                Ruling::Play
            } else {
                Ruling::NoOpinion
            };
        }
        if board >= 4
            || (p
                .graveyard
                .iter()
                .filter(|c| c.has_type("Creature"))
                .count()
                <= 4
                && !(p.deck_plan.mass_reanimation.active() && self.swap_swing(seat) >= 220))
        {
            return Ruling::Skip;
        }
        if payable && (card.has_type("Instant") || card.has_type("Sorcery")) {
            Ruling::Play
        } else {
            Ruling::NoOpinion
        }
    }
    pub(crate) fn prepare_mass_reanimation(
        &mut self,
        seat: Seat,
        limit: usize,
    ) -> Result<(), &'static str> {
        for _ in 0..limit {
            let p = self.player(seat);
            if self.outcome != super::Outcome::InProgress
                || !p.is_mass_reanimation_deck()
                || p.library.len() < 10
            {
                break;
            }
            let Some(i) = p.hand.iter().enumerate().position(|(i, c)| {
                c.cycling.is_some()
                    && (c.cycling_life == 0
                        || self.loss_prevented(seat)
                        || p.life > 2 * i32::from(c.cycling_life))
                    && self.willing_to_cycle(seat, i)
            }) else {
                break;
            };
            self.cycle(seat, i)?;
            self.resolve_with_responses()?;
        }
        Ok(())
    }
}
