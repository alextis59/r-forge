//! Named Forge AI profiles and the fallback values declared by AiProps in the pinned release.
use crate::{duel::AiPolicy, monte_carlo::Config};
use std::{collections::BTreeMap, path::Path, sync::OnceLock, time::Duration};

/// Match-level AI preferences saved in Forge's forge.preferences file.
/// A player's profile configures the search once the match has enabled it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MatchPreferences {
    pub flat_monte_carlo: bool,
}

impl Default for MatchPreferences {
    fn default() -> Self {
        Self {
            flat_monte_carlo: true,
        }
    }
}

impl MatchPreferences {
    pub fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for line in text.lines().map(str::trim) {
            if let Some(value) = line.strip_prefix("MATCH_AI_FLAT_MONTE_CARLO=") {
                // AbstractPreferences discards trailing empty fields in split("=").
                let value = value.trim_end_matches('=');
                if !value.contains('=') {
                    prefs.flat_monte_carlo = value.eq_ignore_ascii_case("true");
                }
            }
        }
        prefs
    }

    pub fn policy(self) -> AiPolicy {
        AiPolicy {
            spell_search: self.flat_monte_carlo.then(Config::default),
            ..Default::default()
        }
    }
}

pub fn defaults() -> &'static BTreeMap<&'static str, &'static str> {
    static DEFAULTS: OnceLock<BTreeMap<&str, &str>> = OnceLock::new();
    DEFAULTS.get_or_init(|| {
        include_str!("../resources/ai/property-defaults.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once('='))
            .collect()
    })
}

#[derive(Debug, Default)]
pub struct Profile {
    overrides: BTreeMap<String, String>,
}
impl Profile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut overrides = BTreeMap::new();
        for line in text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            // The profile reader takes a key and a value separated by '='. Preserve the
            // explicit empty values for callers inspecting a shipped profile.
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if key.is_empty() && value.trim_end_matches('=').is_empty() {
                continue;
            }
            let value = value.trim_end_matches('=');
            if value.contains('=') {
                continue;
            }
            if !defaults().contains_key(key) {
                return Err(format!("unknown AI property {key}"));
            }
            overrides.insert(key.to_string(), value.to_string());
        }
        Ok(Self { overrides })
    }
    pub fn installed(name: &str) -> Result<Self, String> {
        if name.is_empty() || Path::new(name).file_name().is_none_or(|part| part != name) {
            return Err("expected an AI profile name".into());
        }
        let file = crate::catalog::forge_home()
            .join("res/ai")
            .join(format!("{name}.ai"));
        Self::parse(
            &std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?,
        )
    }
    pub fn overrides(&self) -> &BTreeMap<String, String> {
        &self.overrides
    }
    pub fn value(&self, key: &str) -> Option<&str> {
        self.overrides
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
            .or_else(|| defaults().get(key).copied())
    }
    fn switch(&self, key: &str) -> bool {
        self.value(key)
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    }
    fn number(&self, key: &str, min: i32, max: i32) -> i32 {
        self.value(key)
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or_else(|| defaults()[key].parse().expect("integer Forge default"))
            .clamp(min, max)
    }
    pub fn search_config(&self) -> Config {
        let n = |key, min, max| self.number(key, min, max) as usize;
        Config {
            max_candidates: n("FLAT_MC_MAX_CANDIDATES", 2, 8),
            rollouts_per_candidate: n("FLAT_MC_ROLLOUTS_PER_CANDIDATE", 1, 10),
            max_playout_plays: n("FLAT_MC_MAX_PLAYOUT_PLAYS", 0, 20),
            combo_playout_plays: n("FLAT_MC_COMBO_PLAYOUT_PLAYS", 0, 30),
            budget: Duration::from_millis(n("FLAT_MC_DECISION_BUDGET_MS", 0, 10000) as u64),
            turn_budget: Duration::from_millis(n("FLAT_MC_TURN_BUDGET_MS", 0, 60000) as u64),
            heuristic_bonus: self.number("FLAT_MC_HEURISTIC_BONUS", 0, 100000),
            consider_holding: self.switch("FLAT_MC_CONSIDER_HOLDING"),
            land_choice: self.switch("FLAT_MC_LAND_CHOICE"),
            hold_mana_weight_percent: n("FLAT_MC_HOLD_MANA_WEIGHT", 0, 1000) as u32,
            strategic_weight_percent: n("FLAT_MC_STRATEGIC_WEIGHT", 0, 300) as u32,
            risk_weight_percent: n("FLAT_MC_RISK_WEIGHT", 0, 1000) as u32,
            majority_percent: n("FLAT_MC_OVERRIDE_MAJORITY", 0, 99) as u32,
            extra_rounds: n("FLAT_MC_EXTRA_ROUNDS", 0, 10),
            pruning: self.switch("FLAT_MC_PRUNING"),
            category_hold: self.switch("FLAT_MC_CATEGORY_HOLD"),
            adaptive_playout: self.switch("FLAT_MC_ADAPTIVE_PLAYOUT"),
            target_variants: n("FLAT_MC_TARGET_VARIANTS", 0, 4),
            discovery: self.switch("FLAT_MC_DISCOVERY"),
            extra_candidates: n("FLAT_MC_EXTRA_CANDIDATES", 0, 8),
            broad_discovery: self.switch("FLAT_MC_BROAD_DISCOVERY"),
            opponent_lookahead_percent: n("FLAT_MC_OPPONENT_LOOKAHEAD", 0, 100) as u32,
            ..Default::default()
        }
    }
    pub fn policy(&self, mut policy: AiPolicy) -> AiPolicy {
        let config = self.search_config();
        policy.play_aggro = self.switch("PLAY_AGGRO");
        policy.danger_thresholds = (
            self.number("AI_IN_DANGER_THRESHOLD", 0, u8::MAX.into()) as u8,
            self.number("AI_IN_DANGER_MAX_THRESHOLD", 0, u8::MAX.into()) as u8,
        );
        let n = |key| self.number(key, 0, i32::MAX) as usize;
        policy.land_removal = crate::game::depths::RemovalPolicy {
            lands_for_tempo: n("STRIPMINE_MIN_LANDS_OTB_FOR_NO_TEMPO_CHECK"),
            lands_for_timing: n("STRIPMINE_MIN_LANDS_FOR_NO_TIMING_CHECK"),
            spare_in_hand: n("STRIPMINE_MIN_LANDS_IN_HAND_TO_ACTIVATE"),
            lock_limit: n("STRIPMINE_MAX_LANDS_TO_ATTEMPT_MANALOCKING"),
            prioritize_missed_drop: self.switch("STRIPMINE_HIGH_PRIORITY_ON_SKIPPED_LANDDROP"),
        };
        policy.scry_settings = crate::game::ScrySettings {
            seek_land_below: n("SCRY_NUM_LANDS_TO_STILL_NEED_MORE"),
            leave_land_from: n("SCRY_NUM_LANDS_TO_NOT_NEED_MORE"),
            excess_creatures: n("SCRY_NUM_CREATURES_TO_NOT_NEED_SUBPAR_ONES"),
            developed_creatures: n("SCRY_EVALTHR_CREATCOUNT_TO_SCRY_AWAY_LOWCMC"),
            weak_creature_score: n("SCRY_EVALTHR_TO_SCRY_AWAY_LOWCMC_CREATURE"),
            low_mana_value: n("SCRY_EVALTHR_CMC_THRESHOLD"),
            reject_uncastable: self.switch("SCRY_IMMEDIATELY_UNCASTABLE_TO_BOTTOM"),
            uncastable_gap: n("SCRY_IMMEDIATELY_UNCASTABLE_CMC_DIFF"),
            surveil_min_library: n("SURVEIL_NUM_CARDS_IN_LIBRARY_TO_BAIL"),
        };
        policy.deck_plan = crate::deck_plan::Setting::from_profile(self.value("FLAT_MC_DECK_PLAN"));
        policy.land_planner = self.switch("LAND_PLANNER");
        let enabled = self.switch("FLAT_MC_ENABLED");
        policy.spell_search = enabled.then_some(config);
        policy.attack_search = (enabled
            && (self.switch("FLAT_MC_ATTACK")
                || policy.strength.searches_attacks()
                || policy.attack_search.is_some()))
        .then_some(config);
        if !enabled {
            policy.strength = Default::default();
        }
        policy
    }
}
