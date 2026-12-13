//! The archetype counters, life weights and mana-development preferences in Forge's DeckPlan.
pub(crate) mod board;
pub mod engines;
pub(crate) mod report;
use crate::{
    ability::field,
    game::{Card, Player},
    opening_hand::Archetype,
};
use std::sync::LazyLock;

pub fn land_matters(oracle: &str) -> bool {
    static LAND: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
        r"(?i)landfall|whenever a land|whenever a (forest|island|swamp|mountain|plains)|additional land|lands? cards? from your graveyard|play lands from|lands? you control|sacrifice (a|any number of) lands?|destroy target (nonbasic )?land").unwrap()
    });
    LAND.is_match(oracle)
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Setting {
    Off,
    #[default]
    Auto,
    Force(Archetype),
}
impl Setting {
    pub fn from_profile(value: Option<&str>) -> Self {
        value.map_or(Self::Off, Self::parse)
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "off" | "false" => Self::Off,
            "aggro" => Self::Force(Archetype::Aggro),
            "burn" => Self::Force(Archetype::Burn),
            "control" => Self::Force(Archetype::Control),
            "ramp" => Self::Force(Archetype::Ramp),
            "midrange" => Self::Force(Archetype::Midrange),
            "combo" => Self::Force(Archetype::Combo),
            "lands" => Self::Force(Archetype::Lands),
            _ => Self::Auto,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Combo {
    MassReanimation,
    Reanimator,
    Storm,
    TutorStorm,
    CreatureCopy,
    CascadePayoff,
    CheatFatty,
    GoWide,
    Mill,
    Affinity,
    Dredge,
    Madness,
    Atog,
    Replenish,
    DarkDepths,
    FreeCast,
    ArtifactEngine,
    LibraryOut,
    Pair,
    LibraryCut,
    Doomsday,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeckPlan {
    pub archetype: Archetype,
    pub enabled: bool,
    /// Up to three combinations, strongest first; ties retain Forge scan order.
    pub combos: std::sync::Arc<[(Combo, usize)]>,
    pub dark_depths: bool,
    pub dredge: bool,
    pub reanimator: bool,
    pub engines: engines::Engines,
    pub replenish: crate::game::replenish::Plan,
    pub mass_reanimation: crate::game::mass_reanimation::Plan,
    pub scanned_cards: usize,
    pub cheat_fatty: bool,
    cheat_enablers: std::sync::Arc<[Box<str>]>,
    cheat_payoffs: std::sync::Arc<[Box<str>]>,
    mass_payoffs: std::sync::Arc<[Box<str>]>,
    reanimator_keys: std::sync::Arc<[Box<str>]>,
    other_keys: std::sync::Arc<[Box<str>]>,
    safe_cascaders: std::sync::Arc<[Box<str>]>,
    depths_keys: std::sync::Arc<[Box<str>]>,
    pub long_playouts: bool,
}
impl Default for DeckPlan {
    fn default() -> Self {
        Self {
            enabled: true,
            combos: Default::default(),
            archetype: Archetype::Midrange,
            dark_depths: false,
            dredge: false,
            reanimator: false,
            engines: Default::default(),
            replenish: Default::default(),
            mass_reanimation: Default::default(),
            scanned_cards: 0,
            cheat_fatty: false,
            cheat_enablers: Default::default(),
            cheat_payoffs: Default::default(),
            mass_payoffs: Default::default(),
            reanimator_keys: Default::default(),
            other_keys: Default::default(),
            safe_cascaders: Default::default(),
            depths_keys: Default::default(),
            long_playouts: false,
        }
    }
}
impl DeckPlan {
    pub fn read<'a, 'c>(cards: impl Iterator<Item = &'c Card<'a>> + Clone, setting: Setting) -> Self
    where
        'a: 'c,
    {
        Self::read_with_report(cards, setting, None)
    }

    fn read_with_report<'a: 'c, 'c>(
        cards: impl Iterator<Item = &'c Card<'a>> + Clone,
        setting: Setting,
        mut report: Option<&mut report::Details>,
    ) -> Self {
        if setting == Setting::Off {
            return Self {
                enabled: false,
                ..Default::default()
            };
        }
        let mut cheat_enablers = std::collections::BTreeSet::new();
        let mut cheat_payoffs = std::collections::BTreeSet::new();
        let (mut enablers, mut fatties) = (0, 0);
        let mut engine_scan = engines::Scan::default();
        let mut mass_scan = crate::game::mass_reanimation::Scan::default();
        let mut mass_payoffs = std::collections::BTreeSet::new();
        let mut reanimator_names = std::collections::BTreeSet::new();
        let mut reanimation = crate::game::reanimation_plan::Counts::default();
        let mut has_dredge = false;
        let mut has_doomsday = false;
        let mut has_empty_library_payoff = false;
        let (mut spells, mut lands, mut cmc, mut big, mut creatures) = (0, 0, 0, 0, 0);
        let (mut burn, mut mana, mut counters, mut reactive, mut rituals, mut payoffs) =
            (0, 0, 0, 0, 0, 0);
        let (mut depths, mut stages, mut tutors, mut wipers) = (0, 0, 0, 0);
        let has_library_cut = cards.clone().any(|c| {
            !c.is_token && crate::ai_lists::AiLists::bundled().has("LIBRARY_CUT", Some(c.name))
        });
        for c in cards.clone().filter(|c| !c.is_token) {
            has_doomsday |= c.name == "Doomsday";
            has_empty_library_payoff |= matches!(
                c.name,
                "Thassa's Oracle" | "Laboratory Maniac" | "Jace, Wielder of Mysteries"
            );
            let land = c.has_type("Land") || c.is_land();
            if has_library_cut {
                engine_scan.register_library_cut(c, land);
            }
            let creature = c.has_type("Creature");
            let mv = c.printed_mana_value();
            let instant = c.has_type("Instant");
            let spell = instant || c.has_type("Sorcery");
            let mut source = false;
            let mut draw = false;
            let mut utility = false;
            let mut tutor = false;
            let mut wiper = c.name == "Vampire Hexmage";
            let mut flash = false;
            let mut storm = false;
            for l in c.script.lines().take_while(|l| *l != "ALTERNATE") {
                flash |= l == "K:Flash";
                storm |= l == "K:Storm";
                has_dredge |= l.starts_with("K:Dredge:");
                let Some(a) = l.strip_prefix("A:") else {
                    continue;
                };
                let ab = field(a, "AB");
                let op = ab.or_else(|| field(a, "SP"));
                if land {
                    utility |= ab.is_some()
                        && matches!(op, Some("Animate" | "Destroy" | "Clone" | "Untap"));
                    continue;
                }
                match op {
                    Some("Counter") => counters += 1,
                    Some("Draw") => draw = true,
                    Some("DealDamage") if spell => burn += 1,
                    Some("Mana") => {
                        source = true;
                        rituals += u32::from(mv <= 1 && !creature);
                    }
                    Some("RemoveCounter") => {
                        wiper |= field(a, "CounterNum") == Some("All")
                            && field(a, "CounterType") == Some("All")
                    }
                    Some("ChangeZone") if spell && ab.is_none() => {
                        tutor |= field(a, "Origin") == Some("Library")
                            && field(a, "Destination") == Some("Battlefield")
                            && field(a, "ChangeType").is_some_and(|v| v.contains("Land"))
                            && field(a, "Cost").is_some_and(|v| v.contains("Sac<"))
                    }
                    _ => {}
                }
            }
            if land {
                lands += 1;
                payoffs += u32::from(utility);
                depths += u32::from(c.name == "Dark Depths");
                stages += u32::from(c.name == "Thespian's Stage");
            } else {
                use crate::game::show_and_tell::Role;
                match c.cheat_role() {
                    Role::Payoff => {
                        fatties += 1;
                        cheat_payoffs.insert(c.name);
                    }
                    Role::Enabler => {
                        enablers += 1;
                        cheat_enablers.insert(c.name);
                    }
                    Role::Other => {}
                }
                engine_scan.add(c, source, draw);
                let pieces = c.mass_pieces();
                if pieces.payoff {
                    mass_payoffs.insert(c.name);
                }
                mass_scan.add(pieces, mv);
                let role = c.reanimator_role();
                reanimation.add(role);
                if role != crate::game::reanimation_plan::Role::Other {
                    reanimator_names.insert(c.name);
                }
                spells += 1;
                cmc += mv;
                big += u32::from(mv >= 5);
                creatures += u32::from(creature);
                reactive += u32::from(instant || flash);
                rituals += 2 * u32::from(storm);
                mana += u32::from(source && mv <= 3);
                let text = c
                    .script
                    .lines()
                    .find_map(|l| l.strip_prefix("Oracle:"))
                    .unwrap_or("");
                payoffs += u32::from(land_matters(text));
                tutors += u32::from(tutor);
                wipers += u32::from(wiper);
            }
        }
        let dredge_plan = (spells >= 12 && has_dredge).then(|| {
            crate::game::dredge::DredgePlan::detect(
                cards.clone().map(|c| (c.name, c.types, c.script)),
            )
        });
        let mut mass_reanimation = mass_scan.plan(creatures, spells);
        if spells >= 12
            && !mass_reanimation.active()
            && let Some(highest) = mass_scan.cascade_ceiling()
        {
            engine_scan.scan_cascade(cards.clone(), highest);
        }
        if let Some(details) = &mut report {
            engine_scan.describe(details);
            details.insert(Combo::Reanimator, reanimation.describe());
            let cascade = if mass_reanimation.cascade_safe {
                " (finds only the payoff)"
            } else {
                ""
            };
            let mut cyclers = 0;
            let mut looters = 0;
            let mut cascaders = 0;
            for c in cards.clone().filter(|c| !c.is_token && !c.is_land()) {
                let p = c.mass_pieces();
                if p.fuel {
                    if crate::game::mass_reanimation::has_cycling(c.script) {
                        cyclers += 1;
                    } else {
                        looters += 1;
                    }
                }
                cascaders += usize::from(p.cascade);
            }
            details.insert(
                Combo::MassReanimation,
                format!(
                    "payoff={}, cyclers={cyclers}, looters={looters}, cascade={cascaders}{cascade}",
                    details.names(&mass_payoffs)
                ),
            );
            details.insert(
                Combo::CheatFatty,
                format!(
                    "cheat={}, fatties={}",
                    details.names(&cheat_enablers),
                    details.names(&cheat_payoffs)
                ),
            );
            details.insert(
                Combo::DarkDepths,
                format!("depths={depths}, hexmage={wipers}, stage={stages}, tutor={tutors}"),
            );
            if let Some(dredge) = &dredge_plan {
                details.insert(Combo::Dredge, dredge.describe(details));
            }
            details.other_details(cards.clone());
        }
        let mut engines = engine_scan.finish(spells);
        let mut replenish = if spells >= 12 {
            crate::game::replenish::Plan::detect(cards.clone())
        } else {
            Default::default()
        };
        let scanned_cards = cards.clone().count();
        let mut combos = Vec::new();
        if spells >= 12 {
            use Combo::*;
            let depths_strength =
                if depths >= 2 && (wipers + stages >= 3 || wipers + stages >= 2 && tutors >= 4) {
                    30 + 6 * depths.min(4) + 5 * (wipers + stages).min(8) + 2 * tutors.min(4)
                } else {
                    0
                };
            let cheat_strength = if enablers >= 3 && (fatties >= 3 || fatties >= 2 && enablers >= 6)
            {
                25 + 6 * enablers.min(8) + 4 * fatties.min(6)
            } else {
                0
            };
            let library_out = if has_empty_library_payoff {
                crate::game::LibraryOutPlan::detect(cards.clone()).strength
            } else {
                0
            };
            let doomsday = if has_doomsday {
                crate::game::doomsday::strength(cards.clone())
            } else {
                0
            };
            combos.extend(
                [
                    (MassReanimation, mass_reanimation.strength),
                    (Reanimator, reanimation.strength()),
                    (Storm, engines.storm.strength),
                    (TutorStorm, engines.tutor_storm.strength),
                    (CreatureCopy, engines.creature_copy.strength),
                    (CascadePayoff, engines.cascade.strength),
                    (CheatFatty, cheat_strength),
                    (GoWide, engines.wide.strength),
                    (Mill, engines.mill.strength),
                    (Affinity, engines.affinity.strength),
                    (Dredge, dredge_plan.as_ref().map_or(0, |p| p.strength())),
                    (Madness, engines.madness.strength),
                    (Atog, engines.atog.strength),
                    (Replenish, replenish.strength),
                    (DarkDepths, depths_strength as usize),
                    (FreeCast, engines.free.strength),
                    (ArtifactEngine, engines.artifacts.strength),
                    (LibraryOut, usize::from(library_out)),
                    (Pair, engines.pair.strength),
                    (LibraryCut, engines.library_cut.strength),
                    (Doomsday, doomsday),
                ]
                .into_iter()
                .filter(|(_, s)| *s > 0)
                .map(|(k, s)| (k, s.min(100))),
            );
            combos.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
            combos.truncate(3);
        }
        let has = |kind| combos.iter().any(|&(k, _)| k == kind);
        engines.retain(has);
        if !has(Combo::Replenish) {
            replenish = Default::default();
        }
        if !has(Combo::MassReanimation) {
            mass_reanimation = Default::default();
        }
        let (depths, dredge, cheat_fatty, reanimator, doomsday) = (
            has(Combo::DarkDepths),
            has(Combo::Dredge),
            has(Combo::CheatFatty),
            has(Combo::Reanimator),
            has(Combo::Doomsday),
        );
        let combo = !combos.is_empty();
        let classified = if spells < 12 {
            Archetype::Midrange
        } else if rituals >= 6 {
            Archetype::Combo
        } else if burn * 100 / spells >= 25 && creatures * 100 / spells <= 35 {
            Archetype::Burn
        } else if lands >= 26 && lands * 100 >= 45 * (spells + lands) && payoffs >= 10 {
            Archetype::Lands
        } else if counters >= 3 || reactive * 100 / spells >= 30 && creatures * 100 / spells <= 40 {
            Archetype::Control
        } else if mana >= 6 && big >= 4 {
            Archetype::Ramp
        } else if cmc * 10 <= 24 * spells && creatures * 100 / spells >= 45 {
            Archetype::Aggro
        } else {
            Archetype::Midrange
        };
        let archetype = match setting {
            Setting::Force(a) => a,
            _ if combo && !(depths && classified == Archetype::Lands) => Archetype::Combo,
            _ => classified,
        };
        let mut other_keys = std::collections::BTreeSet::new();
        if doomsday {
            other_keys.extend(
                cards
                    .clone()
                    .filter(|c| crate::game::doomsday::key(c))
                    .map(|c| c.name),
            );
        }
        let mut safe_cascaders = std::collections::BTreeSet::new();
        if mass_reanimation.active() {
            for c in cards.clone().filter(|c| !c.is_token && !c.is_land()) {
                let pieces = c.mass_pieces();
                if pieces.fuel || pieces.payoff {
                    other_keys.insert(c.name);
                }
                if pieces.cascade && mass_reanimation.cascade_safe {
                    safe_cascaders.insert(c.name);
                }
            }
        }
        if let Some(plan) = dredge_plan.filter(|_| dredge) {
            other_keys.extend(cards.clone().filter(|c| plan.piece(c.name)).map(|c| c.name));
        }
        let mut keys = std::collections::BTreeSet::new();
        if depths {
            for c in cards.filter(|c| !c.is_token) {
                if !keys.contains(c.name)
                    && crate::game::depths::Piece::read(c.name, c.types, c.script)
                        != crate::game::depths::Piece::Other
                {
                    keys.insert(c.name);
                }
            }
        }
        Self {
            archetype,
            scanned_cards,
            engines,
            cheat_fatty,
            cheat_enablers: cheat_enablers.into_iter().map(Box::from).collect(),
            cheat_payoffs: cheat_payoffs.into_iter().map(Box::from).collect(),
            replenish,
            mass_reanimation,
            mass_payoffs: mass_payoffs.into_iter().map(Box::from).collect(),
            other_keys: other_keys.into_iter().map(Box::from).collect(),
            safe_cascaders: safe_cascaders.into_iter().map(Box::from).collect(),
            depths_keys: keys.into_iter().map(Box::from).collect(),
            dredge,
            reanimator,
            reanimator_keys: if reanimator {
                reanimator_names.into_iter().map(Box::from).collect()
            } else {
                Default::default()
            },
            enabled: true,
            combos: combos.into(),
            dark_depths: depths,
            long_playouts: combo || archetype == Archetype::Combo,
        }
    }
    pub fn cheat_payoff(&self, name: &str) -> bool {
        self.cheat_fatty
            && self
                .cheat_payoffs
                .binary_search_by(|c| c.as_ref().cmp(name))
                .is_ok()
    }
    pub fn cheat_enabler(&self, name: &str) -> bool {
        self.cheat_fatty
            && self
                .cheat_enablers
                .binary_search_by(|c| c.as_ref().cmp(name))
                .is_ok()
    }
    pub fn mass_payoff(&self, name: &str) -> bool {
        self.mass_payoffs
            .binary_search_by(|n| n.as_ref().cmp(name))
            .is_ok()
    }
    pub fn reanimator_key_card(&self, name: &str) -> bool {
        self.reanimator_keys
            .binary_search_by(|c| c.as_ref().cmp(name))
            .is_ok()
    }
    pub fn depths_key_card(&self, name: &str) -> bool {
        self.depths_keys
            .binary_search_by(|c| c.as_ref().cmp(name))
            .is_ok()
    }
    fn payoff_or_enabler(&self, name: &str) -> bool {
        self.engines.contains(name)
            || self.cheat_enabler(name)
            || self.cheat_payoff(name)
            || self.depths_key_card(name)
            || self.reanimator_key_card(name)
            || self.replenish.enabler(name)
            || self.replenish.payoff(name)
            || self
                .other_keys
                .binary_search_by(|n| n.as_ref().cmp(name))
                .is_ok()
    }
    pub fn overrides_ai_removal(&self, c: &Card) -> bool {
        c.ai_hints().ai && self.payoff_or_enabler(c.name)
    }
    /// Preserve held combo payoffs unless the creature is itself a reanimation target.
    pub(crate) fn protects_from_discard(&self, c: &Card) -> bool {
        use crate::game::reanimation_plan::Role;
        let n = c.name;
        if self.engines.cascade.enabler(n)
            || self
                .safe_cascaders
                .binary_search_by(|s| s.as_ref().cmp(n))
                .is_ok()
            || self.reanimator && self.reanimator_key_card(n) && c.reanimator_role() == Role::Spell
        {
            return true;
        }
        (self.replenish.payoff(n)
            || self.mass_reanimation.active() && self.mass_payoff(n)
            || self.cheat_payoff(n)
            || self.dark_depths && n == "Dark Depths"
            || [
                &self.engines.creature_copy,
                &self.engines.wide,
                &self.engines.mill,
                &self.engines.affinity,
                &self.engines.storm,
                &self.engines.tutor_storm,
                &self.engines.cascade,
                &self.engines.free,
                &self.engines.artifacts,
                &self.engines.pair,
                &self.engines.library_cut,
            ]
            .iter()
            .any(|p| p.payoff(n)))
            && !(c.has_type("Creature") && c.reanimator_role() == Role::Target)
    }
    pub(crate) fn sacrifice_problem(&self, card: &Card) -> Option<&'static str> {
        let protected = self.has_combo()
            && (self.registered_piece(card.name)
                || ["BIG_TARGET", "CHEAT_TARGET"]
                    .iter()
                    .any(|role| crate::ai_lists::AiLists::bundled().has(role, Some(card.name))));
        protected.then_some("sacrifice-key")
    }
    pub fn registered_piece(&self, name: &str) -> bool {
        self.payoff_or_enabler(name)
            || self.engines.wide_tutor(name)
            || self
                .safe_cascaders
                .binary_search_by(|n| n.as_ref().cmp(name))
                .is_ok()
    }
    pub fn has_combo(&self) -> bool {
        !self.combos.is_empty()
    }
    pub fn risk_percent(&self) -> u32 {
        match self.archetype {
            Archetype::Aggro => 70,
            Archetype::Burn => 60,
            Archetype::Control => 130,
            _ => 100,
        }
    }
    pub fn mana_development(&self) -> i64 {
        match self.archetype {
            Archetype::Ramp => 8,
            Archetype::Lands => 6,
            _ => 0,
        }
    }
    pub fn term(&self, ai: &Player, opp: &Player) -> i64 {
        let (their_life, our_life) = match self.archetype {
            Archetype::Aggro => (4, 1),
            Archetype::Burn => (6, 0),
            Archetype::Control => (0, 3),
            Archetype::Combo => (1, 1),
            Archetype::Ramp => (0, 1),
            Archetype::Lands => (1, 2),
            Archetype::Midrange => (0, 0),
        };
        let mut score = their_life * i64::from((20 - opp.life).clamp(0, 20))
            - our_life * i64::from((20 - ai.life).clamp(0, 20));
        let weight = self.mana_development();
        if weight > 0 {
            let dead = ai
                .conversion()
                .map(|profile| profile.dead)
                .unwrap_or_default();
            let sources = ai
                .battlefield
                .iter()
                .enumerate()
                .filter(|(i, b)| {
                    !dead.contains(i)
                        && (b.card.is_land()
                            || b.card.mana_production().is_some()
                            || !b.card.mana_filters.is_empty()
                            || b.card.dynamic_mana.is_some())
                })
                .count();
            score += weight * sources.saturating_sub(4).min(4) as i64;
        }
        score
    }
}
impl Player<'_> {
    pub(crate) fn conversion(&self) -> Option<crate::mana_sources::Profile> {
        if !self
            .battlefield
            .iter()
            .any(|b| b.card.mana_filters.iter().any(|f| f.fee.remaining() > 0))
        {
            return None;
        }
        let sources: Vec<_> = self
            .battlefield
            .iter()
            .map(|b| {
                crate::mana_sources::Source::parse_on_board(
                    b.card.script,
                    self.commander_color_identity(),
                    Some((self, &b.card)),
                )
                .unwrap_or_default()
            })
            .collect();
        Some(crate::mana_sources::analyze(&sources, true))
    }
}
