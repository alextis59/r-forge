//! Storm finishers, tutors and mana development in Forge's Tutor Storm deck plan.
mod search;
use super::{Card, Game, Player, Seat, dredge::has_linked_effect};
use crate::{ability::field, ai_lists::AiLists};
pub use search::{Line, Step};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Role {
    pub finisher: bool,
    pub tutor: bool,
    pub recursion: bool,
    pub fast_mana: bool,
    pub bargain: bool,
    storm: bool,
    sacrifice_for_mana: bool,
    per_copy: i32,
}
impl Role {
    pub fn takes_life(self) -> bool {
        self.per_copy > 0
    }
    pub(crate) fn read(name: &str, types: &str, script: &str, mana: u32) -> Self {
        if types
            .split_whitespace()
            .any(|t| matches!(t, "Land" | "Creature"))
        {
            return Self::default();
        }
        let front = script.split("ALTERNATE").next().unwrap_or_default();
        let mut role = Self::default();
        let mut counter = false;
        let mut per_copy = None;
        for line in front.lines() {
            if let Some(a) = line.strip_prefix("A:") {
                counter |= field(a, "AB").or_else(|| field(a, "SP")) == Some("Counter");
                role.sacrifice_for_mana |= matches!(field(a, "AB"), Some("Mana" | "ManaReflected"))
                    && field(a, "Cost").is_some_and(|c| c.contains("Sac<"));
            }
            role.storm |= line == "K:Storm";
            role.bargain |= line == "K:Bargain";
            role.recursion |= line
                .strip_prefix("A:")
                .is_some_and(|a| field(a, "AILogic") == Some("YawgmothsWill"));
        }
        has_linked_effect(front, true, |api, a| {
            match api {
                "Mana" | "ManaReflected" => role.fast_mana = mana <= 2,
                "LoseLife" | "DealDamage" if per_copy.is_none() => {
                    let amount = if api == "LoseLife" {
                        "LifeAmount"
                    } else {
                        "NumDmg"
                    };
                    if let Some(value) = field(a, amount) {
                        per_copy = Some(value.trim().parse().unwrap_or(0));
                    }
                }
                "ChangeZone" => {
                    let origin = field(a, "Origin").unwrap_or("");
                    let sideboard = origin.contains("Sideboard");
                    let ty = field(a, "ChangeType").unwrap_or("");
                    role.tutor |= (sideboard || origin.contains("Library"))
                        && matches!(field(a, "Destination"), Some("Hand" | "Exile"))
                        && (ty.starts_with("Card") || sideboard && !ty.is_empty());
                }
                _ => {}
            }
            false
        });
        role.per_copy = per_copy.unwrap_or(0);
        role.finisher =
            !counter && (role.storm || AiLists::bundled().has("STORM_PAYOFF", Some(name)));
        role
    }
}
impl Card<'_> {
    pub fn storm_role(&self) -> Role {
        self.opening.storm.unwrap_or_else(|| {
            Role::read(
                self.name,
                self.types,
                self.script,
                self.printed_mana_value(),
            )
        })
    }
}
impl Player<'_> {
    fn storm_mana(&self) -> usize {
        self.mana_pool.len()
            + self
                .battlefield
                .iter()
                .filter(|b| !b.tapped && self.effective_abilities(&b.card).next().is_some())
                .count()
    }
}
impl Game<'_> {
    pub fn storm_is_lethal(&self, seat: Seat, finisher: &Card) -> bool {
        let role = finisher.storm_role();
        role.storm
            && lethal(
                role.per_copy,
                self.storm_count(),
                self.player(seat.opponent()).life,
            )
    }
    pub fn storm_progress(&self, seat: Seat) -> i64 {
        let p = self.player(seat);
        let plan = &p.deck_plan.engines.tutor_storm;
        if plan.strength == 0 {
            return 0;
        }
        let finisher = p.hand.iter().find(|c| plan.payoff(c.name));
        if finisher.is_none()
            && !(p.hand.iter().any(|c| c.storm_role().tutor)
                && p.library.iter().any(|c| plan.payoff(c.name)))
        {
            return 0;
        }
        let mana = p.storm_mana();
        let storm = self.storm_count();
        let mut sum = if finisher.is_some() { 120 } else { 40 };
        sum += mana.min(10) as i64 * 10 + storm.min(12) as i64 * 12;
        if let Some(c) = finisher {
            let per = c.storm_role().per_copy;
            let life = self.player(seat.opponent()).life;
            if per > 0 && life > 0 {
                let damage = copies_loss(per, storm);
                sum += (damage.saturating_mul(100) / i64::from(life)).min(100) * 2;
                if mana >= c.printed_mana_value() as usize && damage >= i64::from(life) {
                    sum += 300;
                }
            }
        }
        sum
    }
}
fn copies_loss(per: i32, storm: usize) -> i64 {
    i64::from(per).saturating_mul(i64::try_from(storm).unwrap_or(i64::MAX).saturating_add(1))
}
fn lethal(per: i32, storm: usize, life: i32) -> bool {
    per > 0 && copies_loss(per, storm) >= i64::from(life)
}

pub fn keeps_hand(roles: impl IntoIterator<Item = (bool, Role)>, size: usize) -> bool {
    if size <= 5 {
        return true;
    }
    let (mut lands, mut tutors, mut engines, mut mana) = (0, 0, 0, 0);
    for (land, r) in roles {
        if land {
            lands += 1;
        } else if r.tutor {
            tutors += 1;
        } else if r.recursion {
            engines += 1;
        } else if r.fast_mana {
            mana += 1;
        }
    }
    tutors >= 2
        || tutors == 1 && (mana >= 1 || engines >= 1 || lands >= 2)
        || mana + lands >= 4 && (tutors + engines >= 1 || mana >= 3)
}

impl Player<'_> {
    fn storm_bargain_ready(&self) -> bool {
        self.hand.iter().any(|c| {
            let r = c.storm_role();
            r.tutor && r.bargain
        }) && !self.battlefield.iter().any(|b| !b.card.is_land())
    }
    pub(crate) fn holds_storm_mana(&self, c: &Card) -> bool {
        if self.deck_plan.engines.tutor_storm.strength == 0 {
            return false;
        }
        if c.name == "Infernal Tutor" && self.hand.len() > 1 {
            return true;
        }
        let r = c.storm_role();
        r.fast_mana
            && (c.has_type("Instant")
                || c.has_type("Sorcery")
                || r.sacrifice_for_mana && !self.storm_bargain_ready())
    }
    pub fn wastes_storm_fodder(&self, c: &Card) -> bool {
        if self.deck_plan.engines.tutor_storm.strength == 0
            || c.is_land()
            || c.has_type("Creature")
            || !(c.has_type("Artifact")
                || c.has_type("Enchantment")
                || c.has_type("Battle")
                || c.has_type("Planeswalker"))
            || c.printed_mana_value() > 1
            || c.storm_role().finisher
        {
            return false;
        }
        let imprint = c
            .script
            .lines()
            .find_map(|l| l.strip_prefix("Oracle:"))
            .is_some_and(|o| o.contains("Imprint"));
        let free_mana = !imprint
            && c.script
                .lines()
                .filter_map(|l| l.strip_prefix("A:"))
                .any(|a| {
                    matches!(field(a, "AB"), Some("Mana" | "ManaReflected"))
                        && field(a, "Cost").is_some_and(|cost| {
                            !cost.split_whitespace().any(|v| {
                                v == "X"
                                    || v.parse::<u32>().is_ok_and(|n| n > 0)
                                    || v.chars().all(|c| "WUBRGC".contains(c))
                            })
                        })
                });
        !free_mana && !self.storm_bargain_ready()
    }
}

impl Game<'_> {
    /// Select from the supplied library choices in their original order. A free cast
    /// is the bargained Beseech case and limits the spell to mana value four.
    pub fn storm_tutor_pick<'a, 'c>(
        &self,
        seat: Seat,
        options: impl Iterator<Item = &'c Card<'a>> + Clone,
        free_cast: bool,
    ) -> Option<usize>
    where
        'a: 'c,
    {
        let p = self.player(seat);
        let plan = &p.deck_plan.engines.tutor_storm;
        if plan.strength == 0 {
            return None;
        }
        let hand_finisher = p.hand.iter().any(|c| plan.payoff(c.name));
        let mana = p.storm_mana();
        let fast = p.hand.iter().filter(|c| c.storm_role().fast_mana).count();
        let engine = p
            .hand
            .iter()
            .chain(&p.graveyard)
            .any(|c| c.storm_role().recursion);
        let replay = p
            .graveyard
            .iter()
            .filter(|c| !c.is_land() && !c.storm_role().recursion)
            .count();
        let pieces = p
            .graveyard
            .iter()
            .any(|c| c.storm_role().fast_mana || plan.enabler(c.name));
        let per = p
            .hand
            .iter()
            .chain(&p.library)
            .chain(&p.graveyard)
            .chain(&p.exile)
            .filter(|c| plan.payoff(c.name))
            .map(|c| c.storm_role().per_copy)
            .find(|&n| n > 0)
            .unwrap_or(0);
        let life = self.player(seat.opponent()).life;
        let storm = self.storm_count();
        let ready = lethal(
            per,
            storm + fast + if engine { replay + 1 } else { 0 } + 1,
            life,
        );
        let engine_found = options.clone().any(|c| c.storm_role().recursion);
        let mut best = None;
        let mut best_value = 0;
        for (i, c) in options.enumerate() {
            let mv = c.printed_mana_value() as usize;
            let r = c.storm_role();
            if free_cast && (c.is_land() || mv > 4) {
                continue;
            }
            let value = if plan.payoff(c.name) {
                if free_cast && !self.storm_is_lethal(seat, c) {
                    continue;
                }
                if hand_finisher {
                    5
                } else if mana + fast + 1 >= mv && ready {
                    500
                } else {
                    150
                }
            } else if r.recursion {
                if free_cast {
                    if pieces { 300 } else { 150 }
                } else if lethal(per, storm + 1 + replay, life) {
                    260
                } else {
                    60
                }
            } else if free_cast && r.tutor && r.bargain {
                if engine_found { 120 } else { 280 }
            } else if r.fast_mana {
                if !ready || mana < 5 { 200 } else { 90 }
            } else if r.tutor {
                110
            } else if c.is_land() {
                1
            } else if plan.enabler(c.name) {
                40
            } else {
                0
            };
            if value > best_value {
                best = Some(i);
                best_value = value;
            }
        }
        best
    }
}
