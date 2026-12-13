//! Free-cast, artifact and two-piece decks from Forge's named role lists.
use crate::{
    ai_lists::AiLists,
    game::{Card, Player},
};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Pieces {
    pub strength: usize,
    enablers: Arc<[Box<str>]>,
    payoffs: Arc<[Box<str>]>,
}
impl Pieces {
    pub fn enabler(&self, name: &str) -> bool {
        self.enablers
            .binary_search_by(|s| s.as_ref().cmp(name))
            .is_ok()
    }
    pub fn payoff(&self, name: &str) -> bool {
        self.payoffs
            .binary_search_by(|s| s.as_ref().cmp(name))
            .is_ok()
    }
    pub fn contains(&self, name: &str) -> bool {
        self.enabler(name) || self.payoff(name)
    }
}
#[derive(Default)]
struct Roles<'a> {
    enablers: BTreeSet<&'a str>,
    payoffs: BTreeSet<&'a str>,
    enabler_count: usize,
    payoff_count: usize,
}
impl<'a> Roles<'a> {
    fn add(&mut self, name: &'a str, enabler: bool, payoff: bool) {
        if enabler {
            self.enabler_count += 1;
            self.enablers.insert(name);
        } else if payoff {
            self.payoff_count += 1;
            self.payoffs.insert(name);
        }
    }
    fn finish(self, strength: usize) -> Pieces {
        if strength == 0 {
            return Pieces::default();
        }
        Pieces {
            strength,
            enablers: self.enablers.into_iter().map(Box::from).collect(),
            payoffs: self.payoffs.into_iter().map(Box::from).collect(),
        }
    }
}
#[derive(Default)]
pub(super) struct Scan<'a> {
    free: Roles<'a>,
    creature_copy: Roles<'a>,
    artifacts: Roles<'a>,
    pair: Roles<'a>,
    library_cut: Roles<'a>,
    cut_copiers: usize,
    artifact_count: usize,
    storm: Roles<'a>,
    rituals: usize,
    cantrips: usize,
    cascade: Roles<'a>,
    tutor_storm: Roles<'a>,
    fast_mana: usize,
    wide: Roles<'a>,
    wide_tutors: BTreeSet<&'a str>,
    tutor_copies: usize,
    affinity: Roles<'a>,
    mill: Roles<'a>,
    atog: Roles<'a>,
    madness: Roles<'a>,
    tutors: usize,
    recursion: usize,
}
impl<'a> Scan<'a> {
    pub fn register_library_cut(&mut self, c: &Card<'a>, land: bool) {
        let lists = AiLists::bundled();
        let cut = !land && lists.has("LIBRARY_CUT", Some(c.name));
        let finisher = !cut && lists.has("LIBRARY_CUT_FINISHER", Some(c.name));
        let copier = !cut
            && !finisher
            && !land
            && c.has_type("Creature")
            && c.reanimator_role() == crate::game::reanimation_plan::Role::Spell;
        self.cut_copiers += usize::from(copier);
        self.library_cut.add(c.name, finisher || copier, cut);
    }

    pub fn scan_cascade<'c>(&mut self, cards: impl Iterator<Item = &'c Card<'a>>, highest: u32)
    where
        'a: 'c,
    {
        for c in cards.filter(|c| !c.is_token && !c.is_land()) {
            let cascade = c.mass_pieces().cascade;
            self.cascade.add(
                c.name,
                cascade,
                !cascade && c.printed_mana_value() < highest,
            );
            if self.cascade.payoffs.len() > 2 {
                self.cascade = Roles::default();
                break;
            }
        }
    }

    pub fn add(&mut self, c: &Card<'a>, mana: bool, draw: bool) {
        use super::board::Role::{Enabler, Payoff, Tutor};
        let roles = c.opening.board_roles.unwrap_or_else(|| {
            super::board::Roles::read(c.name, c.types, c.script, c.printed_mana_value())
        });
        self.creature_copy.add(
            c.name,
            roles.creature_copy == Enabler,
            roles.creature_copy == Payoff,
        );
        self.wide
            .add(c.name, roles.wide == Enabler, roles.wide == Payoff);
        if roles.wide == Tutor {
            self.wide_tutors.insert(c.name);
            self.tutor_copies += 1;
        }
        self.affinity
            .add(c.name, roles.affinity == Enabler, roles.affinity == Payoff);
        self.mill
            .add(c.name, roles.mill == Enabler, roles.mill == Payoff);
        self.atog
            .add(c.name, roles.atog == Enabler, roles.atog == Payoff);
        self.madness
            .add(c.name, roles.madness == Enabler, roles.madness == Payoff);
        let storm = c.storm_role();
        let cheap_enabler = !storm.finisher && !c.has_type("Creature");
        let ritual = cheap_enabler && mana && c.printed_mana_value() <= 2;
        let cantrip = cheap_enabler && !ritual && draw && c.printed_mana_value() <= 1;
        self.rituals += usize::from(ritual);
        self.cantrips += usize::from(cantrip);
        self.storm.add(c.name, ritual || cantrip, storm.finisher);
        self.tutor_storm.add(
            c.name,
            !storm.finisher && (storm.tutor || storm.recursion || storm.fast_mana),
            storm.finisher,
        );
        if !storm.finisher {
            if storm.tutor {
                self.tutors += 1;
            } else if storm.recursion {
                self.recursion += 1;
            } else if storm.fast_mana {
                self.fast_mana += 1;
            }
        }
        let has = |role| AiLists::bundled().has(role, Some(c.name));
        self.free.add(
            c.name,
            has("FREE_CAST_ENGINE"),
            has("FREE_CAST_TARGET") || has("AIRBEND_PAYOFF"),
        );
        self.artifacts
            .add(c.name, has("ARTIFACT_ENGINE"), has("ARTIFACT_PAYOFF"));
        self.artifact_count += usize::from(c.has_type("Artifact"));
        // The pair's engine is its payoff, and the partner enables it.
        let engine = has("PAIR_ENGINE");
        self.pair
            .add(c.name, !engine && has("PAIR_PARTNER"), engine);
    }
    pub(super) fn describe(&self, d: &mut super::report::Details) {
        use super::Combo::*;
        d.insert(
            FreeCast,
            format!(
                "engines={}, targets={}",
                d.names(&self.free.enablers),
                d.names(&self.free.payoffs)
            ),
        );
        d.insert(
            CreatureCopy,
            format!(
                "engine={}, targets={}",
                d.names(&self.creature_copy.payoffs),
                d.names(&self.creature_copy.enablers)
            ),
        );
        d.insert(
            ArtifactEngine,
            format!(
                "engines={}, payoffs={}, artifacts={}",
                d.names(&self.artifacts.enablers),
                d.names(&self.artifacts.payoffs),
                self.artifact_count
            ),
        );
        d.insert(
            Pair,
            format!(
                "engine={}, partner={}",
                d.names(&self.pair.payoffs),
                d.names(&self.pair.enablers)
            ),
        );
        d.insert(
            LibraryCut,
            format!(
                "cut={}, copiers/finishers={}",
                d.names(&self.library_cut.payoffs),
                d.names(&self.library_cut.enablers)
            ),
        );
        d.insert(
            Storm,
            format!(
                "payoff={}, rituals={}, cantrips={}",
                d.names(&self.storm.payoffs),
                self.rituals,
                self.cantrips
            ),
        );
        d.insert(
            CascadePayoff,
            format!(
                "cascade={}, finds only {}",
                self.cascade.enabler_count,
                d.names(&self.cascade.payoffs)
            ),
        );
        d.insert(
            TutorStorm,
            format!(
                "finishers={}, tutors={}, fast mana={}, engines={}",
                d.names(&self.tutor_storm.payoffs),
                self.tutors,
                self.fast_mana,
                self.recursion
            ),
        );
        let mut wide = format!(
            "finisher={}, bodies={}",
            d.names(&self.wide.payoffs),
            self.wide.enabler_count
        );
        if !self.wide_tutors.is_empty() {
            wide.push_str(&format!(", tutors={}", d.names(&self.wide_tutors)));
        }
        d.insert(GoWide, wide);
        d.insert(
            Affinity,
            format!(
                "affinity={}, artifacts={}",
                self.affinity.payoff_count, self.affinity.enabler_count
            ),
        );
        d.insert(
            Mill,
            format!(
                "mill pieces={}, payoffs={}",
                self.mill.enabler_count + self.mill.payoff_count,
                d.names(&self.mill.payoffs)
            ),
        );
        d.insert(
            Atog,
            format!(
                "atogs={}, fillers={}",
                self.atog.payoff_count, self.atog.enabler_count
            ),
        );
        d.insert(
            Madness,
            format!(
                "madness={}, outlets={}",
                self.madness.payoff_count, self.madness.enabler_count
            ),
        );
    }

    pub fn finish(self, spells: u32) -> Engines {
        if spells < 12 {
            return Engines::default();
        }
        let (e, t) = (self.free.enabler_count, self.free.payoff_count);
        let free = if e >= 3 && t >= 3 {
            30 + 5 * e.min(8) + 5 * t.min(8)
        } else {
            0
        };
        let (e, t) = (self.artifacts.enabler_count, self.artifacts.payoff_count);
        let artifacts = if e >= 6 && t >= 3 && self.artifact_count >= 16 {
            25 + 2 * e.min(12) + 3 * t.min(8) + self.artifact_count.min(24) / 2
        } else {
            0
        };
        let (e, t) = (self.pair.payoff_count, self.pair.enabler_count);
        let cuts = self.library_cut.payoff_count;
        let copiers = self.cut_copiers;
        let mill_finishers = self.library_cut.enabler_count - copiers;
        let library_cut = if cuts >= 2 && (copiers >= 3 || cuts >= 4) && mill_finishers >= 3 {
            30 + 5 * cuts.min(4) + 4 * copiers.min(4) + 3 * mill_finishers.min(6)
        } else {
            0
        };
        let pair = if e >= 2 && t >= 3 {
            30 + 6 * e.min(4) + 6 * t.min(6)
        } else {
            0
        };
        let finishers = self.tutor_storm.payoff_count;
        let tutor_storm = if finishers >= 1 && self.tutors >= 3 && self.fast_mana >= 8 {
            25 + 4 * self.fast_mana.min(8)
                + 3 * self.tutors.min(6)
                + 8 * finishers.min(3)
                + 6 * usize::from(self.recursion > 0)
        } else {
            0
        };
        let (bodies, finishers, tutors) = (
            self.wide.enabler_count,
            self.wide.payoff_count,
            self.tutor_copies,
        );
        let wide = if bodies >= 16 && (finishers >= 2 || finishers >= 1 && tutors >= 4) {
            20 + 5 * finishers.min(6) + bodies.min(24) + 2 * tutors.min(6)
        } else {
            0
        };
        let (cheap, payoffs) = (self.affinity.enabler_count, self.affinity.payoff_count);
        let affinity = if cheap >= 12 && payoffs >= 4 {
            25 + 3 * payoffs.min(8) + 2 * cheap.min(16)
        } else {
            0
        };
        let total = self.mill.enabler_count + self.mill.payoff_count;
        let mill = if total >= 8 && !self.mill.payoffs.is_empty() {
            20 + 3 * total.min(14) + 5 * self.mill.payoffs.len().min(4)
        } else {
            0
        };
        let (bodies, fillers) = (self.atog.payoff_count, self.atog.enabler_count);
        let atog = if bodies >= 3 && fillers >= 10 {
            20 + 6 * bodies.min(8) + 2 * fillers.min(15)
        } else {
            0
        };
        let copy_engines = self.creature_copy.payoffs.len();
        let copy_targets = self.creature_copy.enabler_count;
        let creature_copy = if copy_engines > 0 && copy_targets >= 2 {
            30 + 8 * copy_targets.min(6) + 8 * copy_engines
        } else {
            0
        };
        Engines {
            creature_copy: self.creature_copy.finish(creature_copy),
            madness: {
                let (outlets, spells) = (self.madness.enabler_count, self.madness.payoff_count);
                let strength = if spells >= 3 && outlets >= 3 {
                    25 + 6 * spells.min(8) + 5 * outlets.min(8)
                } else {
                    0
                };
                self.madness.finish(strength)
            },
            atog: self.atog.finish(atog),
            wide: self.wide.finish(wide),
            wide_tutors: if wide > 0 {
                self.wide_tutors.into_iter().map(Box::from).collect()
            } else {
                Default::default()
            },
            affinity: self.affinity.finish(affinity),
            mill: self.mill.finish(mill),
            storm: {
                let strength = if self.storm.payoff_count >= 2 && self.rituals + self.cantrips >= 8
                {
                    25 + 4 * self.rituals.min(8)
                        + 2 * self.cantrips.min(8)
                        + 6 * self.storm.payoffs.len().min(4)
                } else {
                    0
                };
                self.storm.finish(strength)
            },
            cascade: {
                let strength = if self.cascade.payoffs.is_empty() {
                    0
                } else {
                    20 + 5 * self.cascade.enabler_count.min(8)
                };
                self.cascade.finish(strength)
            },
            tutor_storm: self.tutor_storm.finish(tutor_storm),
            free: self.free.finish(free),
            artifacts: self.artifacts.finish(artifacts),
            pair: self.pair.finish(pair),
            library_cut: self.library_cut.finish(library_cut),
        }
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Engines {
    pub creature_copy: Pieces,
    pub madness: Pieces,
    pub atog: Pieces,
    pub wide: Pieces,
    wide_tutors: Arc<[Box<str>]>,
    pub affinity: Pieces,
    pub mill: Pieces,
    pub storm: Pieces,
    pub cascade: Pieces,
    pub tutor_storm: Pieces,
    pub free: Pieces,
    pub artifacts: Pieces,
    pub pair: Pieces,
    pub library_cut: Pieces,
}
impl Engines {
    pub(super) fn retain(&mut self, has: impl Fn(super::Combo) -> bool) {
        use super::Combo::*;
        for (pieces, kind) in [
            (&mut self.creature_copy, CreatureCopy),
            (&mut self.wide, GoWide),
            (&mut self.mill, Mill),
            (&mut self.affinity, Affinity),
            (&mut self.atog, Atog),
            (&mut self.madness, Madness),
            (&mut self.artifacts, ArtifactEngine),
            (&mut self.free, FreeCast),
            (&mut self.pair, Pair),
            (&mut self.library_cut, LibraryCut),
            (&mut self.storm, Storm),
            (&mut self.cascade, CascadePayoff),
            (&mut self.tutor_storm, TutorStorm),
        ] {
            if pieces.strength > 0 && !has(kind) {
                *pieces = Pieces::default();
            }
        }
        if self.wide.strength == 0 && !self.wide_tutors.is_empty() {
            self.wide_tutors = Default::default();
        }
    }
    pub fn wide_tutor(&self, name: &str) -> bool {
        self.wide_tutors
            .binary_search_by(|s| s.as_ref().cmp(name))
            .is_ok()
    }
    pub fn active(&self) -> bool {
        self.creature_copy.strength > 0
            || self.wide.strength > 0
            || self.atog.strength > 0
            || self.madness.strength > 0
            || self.mill.strength > 0
            || self.affinity.strength > 0
            || self.storm.strength > 0
            || self.cascade.strength > 0
            || self.tutor_storm.strength > 0
            || self.free.strength > 0
            || self.artifacts.strength > 0
            || self.pair.strength > 0
            || self.library_cut.strength > 0
    }
    pub fn contains(&self, name: &str) -> bool {
        self.creature_copy.contains(name)
            || self.wide.contains(name)
            || self.atog.contains(name)
            || self.madness.contains(name)
            || self.mill.contains(name)
            || self.affinity.contains(name)
            || self.storm.contains(name)
            || self.cascade.contains(name)
            || self.tutor_storm.contains(name)
            || self.free.contains(name)
            || self.artifacts.contains(name)
            || self.pair.contains(name)
            || self.library_cut.contains(name)
    }
    pub fn progress_against(&self, p: &Player, opponent: &Player) -> i64 {
        let lib = opponent.library.len();
        let mill = if self.mill.strength > 0 {
            (40usize.saturating_sub(lib) * 5) as i64 + 100 * i64::from(lib <= 10)
        } else {
            0
        };
        self.progress(p) + mill
    }
    pub fn progress(&self, p: &Player) -> i64 {
        let mut points = 0;
        if self.atog.strength > 0 {
            let on_board = p.battlefield.iter().any(|b| self.atog.payoff(b.card.name));
            let in_hand = p.hand.iter().any(|c| self.atog.payoff(c.name));
            let yard_weight = if on_board {
                10
            } else if in_hand {
                6
            } else {
                2
            };
            let hand_value = if on_board { 6 * p.hand.len().min(4) } else { 0 };
            points += (p.graveyard.len().min(12) * yard_weight + hand_value).min(160) as i64;
        }
        if self.wide.strength > 0 {
            let direct = p.hand.iter().any(|c| self.wide.payoff(c.name));
            let tutored = !direct
                && p.hand.iter().any(|c| self.wide_tutor(c.name))
                && p.library.iter().any(|c| self.wide.payoff(c.name));
            if direct || tutored {
                let creatures = p
                    .battlefield
                    .iter()
                    .filter(|b| b.power_toughness().is_some())
                    .count() as i64;
                let pump = (25 * creatures).min(160);
                points += if tutored { pump * 3 / 4 } else { pump };
            }
        }
        if self.affinity.strength > 0 {
            let artifacts = p
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Artifact"))
                .count() as i64;
            let payoff = p.hand.iter().any(|c| self.affinity.payoff(c.name));
            points += (artifacts * if payoff { 25 } else { 10 }).min(180);
        }
        if self.free.strength > 0 {
            let lands = p.battlefield.iter().filter(|b| b.card.is_land()).count();
            let deployed = p.battlefield.iter().any(|b| self.free.enabler(b.card.name));
            let in_hand = p
                .hand
                .iter()
                .any(|c| self.free.enabler(c.name) && c.printed_mana_value() as usize <= lands + 1);
            let target = p
                .hand
                .iter()
                .chain(p.battlefield.iter().map(|b| &b.card))
                .any(|c| self.free.payoff(c.name));
            points += match (deployed, in_hand, target) {
                (true, _, true) => 300,
                (true, _, false) => 75,
                (false, true, true) => 150,
                (false, true, _) | (_, _, true) => 40,
                _ => 0,
            };
        }
        if self.artifacts.strength > 0 {
            let engines = p
                .battlefield
                .iter()
                .filter(|b| self.artifacts.enabler(b.card.name))
                .count()
                .min(3) as i64;
            let artifacts = p
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Artifact"))
                .count()
                .min(8) as i64;
            let ready = engines > 0 && p.hand.iter().any(|c| self.artifacts.payoff(c.name));
            points += (60 * engines + 15 * artifacts + 40 * i64::from(ready)).min(300);
        }
        for pair in [&self.pair, &self.creature_copy]
            .into_iter()
            .filter(|pair| pair.strength > 0)
        {
            let visible = p.hand.iter().chain(p.battlefield.iter().map(|b| &b.card));
            let a = visible.clone().any(|c| pair.enabler(c.name));
            let b = visible.clone().any(|c| pair.payoff(c.name));
            points += if a && b {
                150
            } else if a || b {
                40
            } else {
                0
            };
        }
        points
    }
}
