//! Forge opening-hand scoring and London mulligan decisions.
use crate::mana::ManaCost;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Archetype {
    Aggro,
    Burn,
    Control,
    Ramp,
    Midrange,
    Lands,
    Combo,
}

impl Archetype {
    // Land target, deadline, early spell mana value, desired plays and key cards.
    fn targets(self) -> (usize, usize, u32, f64, f64) {
        match self {
            Self::Aggro => (3, 3, 3, 3., 2.),
            Self::Burn => (3, 4, 3, 2., 2.),
            Self::Control => (4, 5, 4, 2., 2.),
            Self::Ramp => (3, 3, 4, 2., 2.),
            Self::Lands => (4, 4, 3, 1., 1.),
            Self::Combo => (3, 4, 3, 1., 2.),
            Self::Midrange => (3, 4, 4, 2., 2.),
        }
    }
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandCard<'a> {
    name: &'a str,
    pub(crate) board_roles: Option<crate::deck_plan::board::Roles>,
    pub(crate) cantrip: Option<bool>,
    pub(crate) storm: Option<crate::game::storm::Role>,
    pub(crate) ai_hints: Option<crate::deck_ai::Hints>,
    pub(crate) cheat: Option<crate::game::show_and_tell::Role>,
    pub(crate) mass: Option<crate::game::mass_reanimation::Pieces>,
    pub(crate) reanimation: Option<crate::game::reanimation_plan::Role>,
    pub dredge_outlet: bool,
    dredge_piece: bool,
    dredge_key: bool,
    produces_mana: bool,
    pub depths_piece: crate::game::depths::Piece,
    pub stifle_role: StifleRole,
    mana_value: u32,
    needs: u8,
    produces: u8,
    land: bool,
    mana_land: bool,
    creature: bool,
    haste: bool,
    damage: bool,
    control: bool,
    ramp: bool,
    cheap_source: bool,
    lands_key: bool,
    combo_key: bool,
}
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub enum StifleRole {
    #[default]
    Other,
    SacrificeOnEntry,
    AbilityCounter,
}
impl StifleRole {
    fn read(text: &str, land: bool, permanent: bool) -> Self {
        if land {
            return Self::Other;
        }
        let text = text.to_ascii_lowercase();
        if permanent && text.contains("sacrifice it unless") {
            Self::SacrificeOnEntry
        } else if text.contains("counter target activated or triggered ability")
            || text.contains("counter target triggered ability")
        {
            Self::AbilityCounter
        } else {
            Self::Other
        }
    }
}
pub fn stiflenought_hand_bonus(hand: &[HandCard]) -> u8 {
    let mut lands = 0;
    let mut sacrifice = false;
    let mut counter = false;
    for c in hand {
        lands += usize::from(c.land);
        sacrifice |= c.stifle_role == StifleRole::SacrificeOnEntry;
        counter |= c.stifle_role == StifleRole::AbilityCounter;
    }
    if lands >= 2 && sacrifice && counter {
        25
    } else {
        0
    }
}

impl<'a> HandCard<'a> {
    pub fn from_script(script: &'a str) -> Result<Self, String> {
        let field = |prefix| script.lines().find_map(|line| line.strip_prefix(prefix));
        let types = field("Types:").ok_or("missing card types")?;
        let has_type = |kind| types.split_whitespace().any(|ty| ty == kind);
        let cost = match field("ManaCost:").ok_or("missing mana cost")? {
            "no cost" => ManaCost::ZERO,
            raw => raw.parse()?,
        };
        let source = crate::mana_sources::Source::parse(script)?;
        let mut card = Self {
            name: field("Name:").unwrap_or(""),
            board_roles: Some(crate::deck_plan::board::Roles::read(
                field("Name:").unwrap_or(""),
                types,
                script,
                crate::mana::printed_mana_value(script),
            )),
            storm: Some(crate::game::storm::Role::read(
                field("Name:").unwrap_or(""),
                types,
                script,
                crate::mana::printed_mana_value(script),
            )),
            ai_hints: Some(crate::deck_ai::Hints::read(script)),
            cantrip: Some(crate::game::cantrip::from_script(
                types,
                script,
                cost.remaining(),
            )),
            depths_piece: crate::game::depths::Piece::read(
                field("Name:").unwrap_or(""),
                types,
                script,
            ),
            cheat: Some(crate::game::show_and_tell::Role::read(
                field("Name:").unwrap_or(""),
                types,
                script,
                cost.remaining(),
            )),
            mass: Some(crate::game::mass_reanimation::Pieces::read(
                field("Name:").unwrap_or(""),
                types,
                script,
            )),
            reanimation: Some(crate::game::reanimation_plan::Role::read(
                field("Name:").unwrap_or(""),
                types,
                script,
                cost.remaining(),
                crate::game::reanimation_plan::printed_power(script),
            )),
            dredge_outlet: crate::game::dredge::discard_outlet(types, script),
            dredge_piece: !has_type("Land")
                && (script.lines().any(|l| l.starts_with("K:Dredge:"))
                    || crate::game::dredge::works_from_graveyard(types, script)),
            dredge_key: crate::ai_lists::AiLists::bundled().has("DREDGE_PAYOFF", field("Name:"))
                || script.lines().any(|l| l.starts_with("K:Cycling:")),
            produces_mana: !source.abilities.is_empty(),
            mana_value: cost.remaining(),
            needs: cost.color_profile(),
            produces: source.colors(),
            land: has_type("Land"),
            creature: has_type("Creature"),
            haste: script.lines().any(|line| line == "K:Haste"),
            ..Self::default()
        };
        card.lands_key =
            !card.land && crate::deck_plan::land_matters(field("Oracle:").unwrap_or(""));
        card.combo_key = script.lines().any(|l| l == "K:Storm");
        let permanent = !has_type("Instant") && !has_type("Sorcery");
        card.stifle_role =
            StifleRole::read(field("Oracle:").unwrap_or_default(), card.land, permanent);
        card.ramp = permanent && (!source.abilities.is_empty() || source.hand_exile_mana.is_some());
        card.cheap_source = permanent
            && card.mana_value <= 2
            && script
                .lines()
                .filter_map(|l| l.strip_prefix("A:"))
                .any(|a| {
                    crate::ability::field(a, "AB") == Some("Mana")
                        && crate::ability::field(a, "Cost")
                            .is_some_and(|v| v.split_whitespace().any(|c| c == "T"))
                });
        card.mana_land = card.land && !source.abilities.is_empty();
        for ability in script.lines().filter_map(|line| line.strip_prefix("A:")) {
            let mut fields = ability
                .split('|')
                .filter_map(|part| part.trim().split_once('$'))
                .map(|(k, v)| (k.trim(), v.trim()));
            let Some((tag, api)) = fields.next() else {
                continue;
            };
            if !matches!(tag, "AB" | "SP") {
                continue;
            }
            card.combo_key |= card.mana_value <= 2 && matches!(api, "Mana" | "Draw")
                || api == "ChangeZone"
                    && fields.clone().any(|kv| kv == ("Origin", "Library"))
                    && fields.clone().any(|kv| kv == ("Destination", "Hand"));
            match api {
                "DealDamage" => card.damage = true,
                "Counter" | "Destroy" | "DestroyAll" | "DamageAll" | "Draw" | "Sacrifice"
                | "Fight" => card.control = true,
                "ChangeZone"
                    if fields.clone().any(|kv| kv == ("Origin", "Library"))
                        && fields.any(|kv| kv == ("Destination", "Battlefield")) =>
                {
                    card.ramp = true;
                    card.lands_key |= !card.land;
                    card.mana_land |= card.land;
                }
                _ => {}
            }
        }
        Ok(card)
    }
    pub fn is_land(self) -> bool {
        self.land
    }
    pub fn key(self, plan: Archetype) -> bool {
        let mv = self.mana_value;
        match plan {
            Archetype::Aggro => self.creature && mv <= 2 || self.haste && mv <= 3,
            Archetype::Burn => {
                mv <= 3 && (self.damage && !self.creature || self.creature && mv <= 2)
            }
            Archetype::Control => mv <= 4 && self.control,
            Archetype::Ramp => mv <= 3 && self.ramp,
            Archetype::Lands => mv <= 3 && self.lands_key,
            Archetype::Combo => self.combo_key,
            Archetype::Midrange => (2..=4).contains(&mv) && !self.land,
        }
    }
}

/// Hypergeometric probability of drawing at least the given number of successes.
pub fn at_least(needed: usize, draws: usize, size: usize, good: usize) -> f64 {
    let n = draws.min(size);
    let good = good.min(size);
    if needed == 0 {
        return 1.;
    }
    if needed > n || needed > good {
        return 0.;
    }
    fn log_choose(n: usize, k: usize) -> f64 {
        let k = k.min(n - k);
        (1..=k).map(|i| ((n - k + i) as f64 / i as f64).ln()).sum()
    }
    let denominator = log_choose(size, n);
    let miss: f64 = (n.saturating_sub(size - good)..needed)
        .map(|i| (log_choose(good, i) + log_choose(size - good, n - i) - denominator).exp())
        .sum();
    (1. - miss).clamp(0., 1.)
}

#[derive(Default)]
pub struct Library {
    creature_copy: bool,
    wide: bool,
    atog: bool,
    madness: bool,
    mill: bool,
    affinity: bool,
    storm: crate::deck_plan::engines::Pieces,
    cascade: crate::deck_plan::engines::Pieces,
    primary: Option<crate::deck_plan::Combo>,
    tutor_storm: bool,
    cheat: bool,
    mass: crate::game::mass_reanimation::Plan,
    reanimator: bool,
    dredge: bool,
    dark_depths: bool,
    size: usize,
    lands: usize,
    producers: [usize; 5],
}
impl Library {
    pub fn new<'a>(cards: impl IntoIterator<Item = HandCard<'a>>) -> Self {
        let mut library = Self::default();
        for c in cards {
            library.size += 1;
            if c.mana_land {
                library.lands += 1;
                for (i, n) in library.producers.iter_mut().enumerate() {
                    *n += usize::from(c.produces & (1 << i) != 0);
                }
            }
        }
        library
    }
    pub fn with_deck_plan(mut self, plan: &crate::deck_plan::DeckPlan) -> Self {
        self.storm = plan.engines.storm.clone();
        self.cascade = plan.engines.cascade.clone();
        self.primary = plan.combos.first().map(|&(kind, _)| kind);
        self.creature_copy = plan.engines.creature_copy.strength > 0;
        self.wide = plan.engines.wide.strength > 0;
        self.atog = plan.engines.atog.strength > 0;
        self.madness = plan.engines.madness.strength > 0;
        self.mill = plan.engines.mill.strength > 0;
        self.affinity = plan.engines.affinity.strength > 0;
        self.tutor_storm = plan.engines.tutor_storm.strength > 0;
        self.dark_depths = plan.dark_depths;
        self.dredge = plan.dredge;
        self.cheat = plan.cheat_fatty;
        self.mass = plan.mass_reanimation;
        self.reanimator = plan.reanimator;
        self
    }
    /// Opening-hand bonus from Forge's Madness and Atog plans.
    pub fn discard_combo_hand_bonus(&self, kept: &[HandCard]) -> u8 {
        use crate::deck_plan::board::Role;
        let lands = kept.iter().filter(|c| c.land).count();
        let roles = kept.iter().filter_map(|c| c.board_roles);
        if self.madness
            && lands >= 2
            && roles.clone().any(|r| r.madness == Role::Payoff)
            && roles.clone().any(|r| r.madness == Role::Enabler)
        {
            20
        } else if self.atog && lands >= 3 && roles.clone().any(|r| r.atog == Role::Payoff) {
            15
        } else {
            0
        }
    }

    fn raw_score(&self, kept: &[HandCard], on_play: bool, plan: Archetype) -> f64 {
        use crate::deck_plan::{Combo, board::Role};
        let (target, turn, early_mv, plays_wanted, keys_wanted) = match self.primary {
            _ if self.dredge => (2, 3, 2, 2., 2.),
            Some(Combo::MassReanimation) => (2, 3, 2, 2., 2.),
            Some(Combo::Reanimator | Combo::Storm) => (2, 3, 2, 1., 2.),
            Some(Combo::Mill) => (3, 4, 3, 2., 2.),
            Some(Combo::CheatFatty) => (3, 4, 3, 1., 2.),
            Some(Combo::Affinity) => (2, 2, 2, 3., 2.),
            Some(Combo::GoWide) => (2, 3, 2, 3., 2.),
            _ => plan.targets(),
        };
        let mut lands = 0;
        let mut rocks = 0;
        let mut colors = 0;
        let mut spells = 0;
        for &card in kept {
            if card.mana_land {
                lands += 1;
                if card.produces != 0 {
                    colors |= card.produces;
                } else {
                    for (i, &n) in self.producers.iter().enumerate() {
                        if n > 0 {
                            colors |= 1 << i;
                        }
                    }
                }
            } else if !card.land {
                spells += 1;
                rocks += usize::from(card.cheap_source);
            }
        }
        use crate::game::depths::Piece;
        let land_keys = if self.dark_depths {
            kept.iter()
                .filter(|c| c.land && c.depths_piece != Piece::Other)
                .count()
        } else {
            0
        };
        if spells == 0 && land_keys == 0 {
            return 0.;
        }
        let sources = lands
            + if plan == Archetype::Ramp && lands >= 2 {
                rocks.min(2)
            } else {
                0
            };
        let hit = at_least(
            target.saturating_sub(sources),
            turn - usize::from(on_play),
            self.size,
            self.lands,
        );
        let mut early = 0.;
        let mut keys = land_keys as f64;
        for &c in kept.iter().filter(|c| !c.land) {
            if c.mana_value <= early_mv {
                let missing = c.needs & !colors;
                if missing == 0 {
                    early += 1.;
                } else if self
                    .producers
                    .iter()
                    .enumerate()
                    .all(|(i, n)| missing & (1 << i) == 0 || *n >= 4)
                {
                    early += 0.5;
                }
            }
            if c.key(plan)
                || self.storm.contains(c.name)
                || self.cascade.contains(c.name)
                || c.board_roles.is_some_and(|r| {
                    self.creature_copy && r.creature_copy != Role::Other
                        || self.wide && r.wide != Role::Other
                        || self.mill && r.mill != Role::Other
                        || self.affinity && r.affinity != Role::Other
                })
                || self.reanimator
                    && c.reanimation.unwrap_or_default()
                        != crate::game::reanimation_plan::Role::Other
                || self.cheat
                    && c.cheat.unwrap_or_default() != crate::game::show_and_tell::Role::Other
                || self.mass.active()
                    && c.mass
                        .is_some_and(|r| r.fuel || r.payoff || self.mass.cascade_safe && r.cascade)
                || self.dark_depths && c.depths_piece != Piece::Other
                || self.dredge && (c.dredge_outlet || c.dredge_piece || c.dredge_key)
            {
                keys += 1.;
            }
        }
        let quality = 0.6 * (early / plays_wanted).min(1.) + 0.4 * (keys / keys_wanted).min(1.);
        let mut score = 100. * (0.55 * hit + 0.45 * quality) * hit.sqrt();
        if lands == 0 {
            score -= 60.;
        }
        if kept.len() >= 5 && lands >= kept.len() - 1 {
            score -= 35.;
        } else if kept.len() >= 6
            && lands >= kept.len() - 2
            && spells <= 2
            && !matches!(plan, Archetype::Lands | Archetype::Ramp)
        {
            score -= 15.;
        }
        let mut combo_bonus: Option<f64> = None;
        if self.storm.strength > 0
            || self.cascade.strength > 0
            || self.creature_copy
            || self.wide
            || self.mill
            || self.affinity
            || self.atog
            || self.madness
        {
            let roles = kept.iter().filter_map(|c| c.board_roles);
            let lands = kept.iter().filter(|c| c.land).count();
            let mut bonus = f64::from(self.discard_combo_hand_bonus(kept));
            if lands >= 1
                && self.storm.strength > 0
                && kept.iter().filter(|c| self.storm.enabler(c.name)).count() >= 3
            {
                bonus = bonus.max(if kept.iter().any(|c| self.storm.payoff(c.name)) {
                    25.
                } else {
                    20.
                });
            }
            if lands >= 3
                && self.cascade.strength > 0
                && kept.iter().any(|c| self.cascade.enabler(c.name))
            {
                bonus = bonus.max(12.);
            }
            if self.creature_copy
                && lands >= 3
                && roles.clone().any(|r| r.creature_copy == Role::Payoff)
                && roles.clone().any(|r| r.creature_copy == Role::Enabler)
            {
                bonus = bonus.max(25.);
            }
            if self.wide
                && lands >= 2
                && roles.clone().filter(|r| r.wide == Role::Enabler).count() >= 3
            {
                bonus = bonus.max(12.);
            }
            if self.mill
                && lands >= 2
                && roles.clone().filter(|r| r.mill != Role::Other).count() >= 3
            {
                bonus = bonus.max(15.);
            }
            if self.affinity
                && lands >= 1
                && roles
                    .clone()
                    .filter(|r| r.affinity == Role::Enabler)
                    .count()
                    >= 3
            {
                bonus = bonus.max(if roles.clone().any(|r| r.affinity == Role::Payoff) {
                    23.
                } else {
                    15.
                });
            }
            combo_bonus = Some(bonus);
        }
        if self.dark_depths {
            combo_bonus = Some(combo_bonus.unwrap_or(0.));
            let has = |piece| kept.iter().any(|c| c.depths_piece == piece);
            let wiper = has(Piece::CounterWiper);
            if (has(Piece::Depths) || has(Piece::LandTutor))
                && (wiper || has(Piece::Stage))
                && lands + usize::from(lands >= 2 && rocks > 0) >= 2 + usize::from(!wiper)
            {
                score += 25.;
            }
        }
        if self.dredge {
            combo_bonus = Some(combo_bonus.unwrap_or(0.).max(0.));
        }
        if self.dredge
            && lands >= 1
            && kept.iter().any(|c| c.dredge_outlet)
            && kept.iter().any(|c| c.dredge_piece)
        {
            score += 20.;
        }
        if self.mass.active() {
            let roles = kept.iter().filter_map(|c| c.mass);
            let enough = kept.iter().filter(|c| c.land).count() >= 2
                && roles.clone().filter(|r| r.fuel).count() >= 2;
            let bonus = if !enough {
                0.
            } else if roles
                .clone()
                .any(|r| r.payoff || self.mass.cascade_safe && r.cascade)
            {
                28.
            } else {
                20.
            };
            combo_bonus = Some(combo_bonus.unwrap_or(0.).max(bonus));
        }
        if self.cheat {
            use crate::game::show_and_tell::Role;
            let has = |r| kept.iter().any(|c| c.cheat == Some(r));
            let lands = kept.iter().filter(|c| c.land).count();
            let bonus = match (has(Role::Enabler), has(Role::Payoff)) {
                (true, true) if lands >= 2 => 25.,
                (true, _) if lands >= 3 => 8.,
                (false, true) => -30.,
                _ => 0.,
            };
            combo_bonus = Some(combo_bonus.map_or(bonus, |v| v.max(bonus)));
        }
        if self.reanimator {
            use crate::game::reanimation_plan::Role;
            let has = |r| kept.iter().any(|c| c.reanimation == Some(r));
            let bonus = if has(Role::Spell) && has(Role::Target) && kept.iter().any(|c| c.land) {
                25.
            } else if has(Role::Spell) && has(Role::Fuel) && kept.iter().any(|c| c.land) {
                18.
            } else if has(Role::Target) && !has(Role::Spell) && !has(Role::Fuel) {
                -60.
            } else {
                0.
            };
            // Forge uses the best generic bonus across the deck's detected combinations.
            combo_bonus = Some(combo_bonus.map_or(bonus, |v| v.max(bonus)));
        }
        score + combo_bonus.unwrap_or(0.) + f64::from(stiflenought_hand_bonus(kept))
    }
    pub fn score(&self, kept: &[HandCard], on_play: bool, plan: Archetype) -> f64 {
        self.raw_score(kept, on_play, plan).clamp(0., 100.)
    }
    /// Return original hand indices, preserving Forge's first-in-hand tie break.
    pub fn to_bottom(
        &self,
        hand: &[HandCard],
        count: usize,
        on_play: bool,
        plan: Archetype,
    ) -> Vec<usize> {
        let mut kept: Vec<_> = (0..hand.len()).collect();
        let mut bottom = Vec::new();
        let mut rest = Vec::with_capacity(hand.len());
        for _ in 0..count.min(hand.len()) {
            let mut best = f64::NEG_INFINITY;
            let mut worst = 0;
            for (pos, &drop) in kept.iter().enumerate() {
                rest.clear();
                rest.extend(kept.iter().filter(|&&i| i != drop).map(|&i| hand[i]));
                let score = self.raw_score(&rest, on_play, plan);
                if score > best {
                    best = score;
                    worst = pos;
                }
            }
            bottom.push(kept.remove(worst));
        }
        bottom
    }
    pub fn keep(
        &self,
        hand: &[HandCard],
        bottom_count: usize,
        on_play: bool,
        plan: Archetype,
        threshold: usize,
    ) -> bool {
        let size = hand.len().saturating_sub(bottom_count);
        if size < threshold || hand.is_empty() || self.lands == 0 {
            return true;
        }
        let bottom = self.to_bottom(hand, bottom_count, on_play, plan);
        let kept: Vec<_> = hand
            .iter()
            .enumerate()
            .filter(|(i, _)| !bottom.contains(i))
            .map(|(_, c)| *c)
            .collect();
        let lands = kept.iter().filter(|c| c.mana_land).count();
        let rocks = kept.iter().filter(|c| !c.land && c.cheap_source).count();
        if lands == 0 || size >= 6 && (lands == 1 && rocks < 2 || lands >= size - 1) {
            let mut sources = kept.iter().filter(|c| c.land && c.produces_mana);
            if !self.dredge
                || !sources.next().is_some_and(|land| {
                    sources.next().is_none()
                        && kept.iter().any(|c| {
                            c.dredge_outlet && c.mana_value <= 1 && c.needs & !land.produces == 0
                        })
                })
            {
                return false;
            }
        }
        if self.tutor_storm {
            return crate::game::storm::keeps_hand(
                kept.iter().map(|c| (c.land, c.storm.unwrap_or_default())),
                size,
            );
        }
        let bar = match size {
            7.. => 55.,
            6 => 45.,
            5 => 30.,
            _ => f64::NEG_INFINITY,
        };
        self.score(&kept, on_play, plan) >= bar
    }
}
