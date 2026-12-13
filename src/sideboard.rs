//! Forge's matchup-based sideboarding advice, preserving the printing of each swap.
use crate::{
    catalog::Catalog,
    deck::Printed,
    deck_plan::{DeckPlan, Setting},
    game::Card,
    printing::Paper,
};
use regex::RegexSet;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    ArtifactRemoval,
    GraveyardHate,
    CreatureRemoval,
    Sweeper,
    Counterspell,
    FlyerDefense,
    HandDisruption,
}
use Role::*;
const ROLES: [Role; 7] = [
    ArtifactRemoval,
    GraveyardHate,
    CreatureRemoval,
    Sweeper,
    Counterspell,
    FlyerDefense,
    HandDisruption,
];

static PATTERNS: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
    r"(destroy|exile|return|counter)( up to (one|two|three))? target (artifact|enchantment|nonland permanent|permanent)|destroy (all|each|target) (artifact|enchantment)|destroy target (artifact or enchantment|artifact, enchantment)|exile target (artifact|enchantment)",
    r"exile (target player's|all|each|target opponent's|that player's|up to \w+ target cards? from)[^.]*graveyard|exile (all|each) graveyard|exile target card from a graveyard|exile all cards from (all|each|target)",
    r"(destroy|exile) target (nonblack |nonartifact |attacking |tapped |nonland )?(creature|permanent)|deals? \d+ damage to (any target|target creature)|target creature gets -\d+/-\d+|deals damage equal to [^.]* to target creature|fights? target creature",
    r"destroy all creatures|deals? \d+ damage to each creature|all creatures get -\d+/-\d+|exile all creatures|each creature (gets|loses|is dealt)|destroy each creature",
    r"counter target (noncreature |creature |instant |sorcery )?spell",
    r"(if it's|that's|is|are) (a |an )?(white|blue|black|red|green|monocolored|multicolored)",
    r"target (opponent|player) (reveals|discards)|target opponent discards|each opponent discards|look at target opponent's hand",
    r"\b(graveyard|flashback|dredge|unearth|escape|delve|embalm|eternalize)\b",
]).expect("sideboard rules")
});

struct Rules<'a> {
    card: Card<'a>,
    roles: Vec<Role>,
    mana: u32,
    color: u8,
    land: bool,
    creature: bool,
    artifact_or_enchantment: bool,
    instant_or_sorcery: bool,
    flying: bool,
    uses_graveyard: bool,
    produces_mana: bool,
    remove_ai: bool,
}
impl<'a> Rules<'a> {
    fn read(script: &'a str) -> Result<Self, String> {
        let front = Printed::read(script)?;
        let mut color = front.front_colors()?;
        let mut mana = crate::mana::printed_mana_value(script);
        let mut oracle = front.oracle.to_owned();
        let other = if script.lines().any(|l| l == "AlternateMode:Split") {
            script
                .split_once("\nALTERNATE")
                .map(|(_, right)| Printed::read(right.trim_start()))
                .transpose()?
        } else {
            None
        };
        if let Some(other) = other {
            oracle.push_str("\n\n");
            oracle.push_str(other.oracle);
            color |= other.front_colors()?;
            mana += crate::mana::printed_mana_value(other.script);
        }
        let has_type = |ty| front.has_type(ty) || other.is_some_and(|p| p.has_type(ty));
        let creature = has_type("Creature");
        let land = has_type("Land");
        let produces_mana = oracle.contains("Add {") || oracle.contains("Add one mana");
        let text = oracle.replace("\\n", "\n").to_lowercase();
        let matched = PATTERNS.matches(&text);
        let flying = text.contains("flying");
        let roles = if land {
            vec![]
        } else {
            ROLES
                .into_iter()
                .filter(|r| match r {
                    ArtifactRemoval => {
                        matched.matched(0)
                            && (text.contains("artifact") || text.contains("enchantment"))
                    }
                    GraveyardHate => matched.matched(1),
                    CreatureRemoval => {
                        matched.matched(2)
                            && !matched.matched(3)
                            && !matched.matched(5)
                            && !creature
                    }
                    Sweeper => matched.matched(3),
                    Counterspell => matched.matched(4) && !matched.matched(5),
                    FlyerDefense => creature && (flying || text.contains("reach")),
                    HandDisruption => matched.matched(6),
                })
                .collect()
        };
        let card = Card {
            types: front.types,
            script,
            colors: color,
            ..Card::plain(front.name)
        };
        let remove_ai = card.ai_hints().ai;
        Ok(Self {
            card,
            roles,
            mana,
            color,
            land,
            creature,
            flying,
            produces_mana,
            remove_ai,
            artifact_or_enchantment: has_type("Artifact") || has_type("Enchantment"),
            instant_or_sorcery: has_type("Instant") || has_type("Sorcery"),
            uses_graveyard: matched.matched(7) && !matched.matched(1),
        })
    }
}

#[derive(Default, Debug)]
pub struct Profile {
    pub spells: usize,
    pub creatures: usize,
    pub flyers: usize,
    pub artifacts_and_enchantments: usize,
    pub graveyard_users: usize,
    pub instants_and_sorceries: usize,
    pub graveyard_combo: bool,
    pub combos: usize,
}
impl Profile {
    fn add(&mut self, r: &Rules) {
        if r.land {
            return;
        }
        self.spells += 1;
        self.creatures += usize::from(r.creature);
        self.flyers += usize::from(r.creature && r.flying);
        self.artifacts_and_enchantments += usize::from(r.artifact_or_enchantment);
        self.graveyard_users += usize::from(r.uses_graveyard);
        self.instants_and_sorceries += usize::from(r.instant_or_sorcery);
    }
    fn need(&self, role: Role, creature_share: f64) -> f64 {
        match role {
            ArtifactRemoval => (self.artifacts_and_enchantments as f64 / 2.).min(3.),
            GraveyardHate => (self.graveyard_users as f64 / 2.
                + if self.graveyard_combo { 2. } else { 0. })
            .min(3.),
            CreatureRemoval => (self.creatures as f64 / 6.).min(2.5),
            Sweeper => {
                ((self.creatures as f64 - 6.) / 3.).clamp(0., 3.)
                    * if creature_share > 0.4 { 0.3 } else { 1. }
            }
            Counterspell => (3. * (self.spells - self.creatures) as f64
                / self.spells.max(1) as f64
                + f64::from(self.combos > 0))
            .min(3.),
            FlyerDefense => (self.flyers as f64 / 3.).min(2.5),
            HandDisruption if self.combos > 0 => 2.5,
            HandDisruption
                if self.instants_and_sorceries as f64 / self.spells.max(1) as f64 >= 0.4 =>
            {
                1.5
            }
            HandDisruption => 0.7,
        }
    }
    fn reason(&self, role: Option<Role>) -> String {
        match role {
            Some(ArtifactRemoval) => format!(
                "artifact/enchantment removal: the opponent plays {} artifacts/enchantments",
                self.artifacts_and_enchantments
            ),
            Some(GraveyardHate) if self.graveyard_combo => {
                "graveyard hate: the opponent's deck plays from the graveyard".into()
            }
            Some(GraveyardHate) => {
                format!("graveyard hate: {} graveyard cards", self.graveyard_users)
            }
            Some(CreatureRemoval) => format!(
                "creature removal: the opponent plays {} creatures",
                self.creatures
            ),
            Some(Sweeper) => format!("sweeper: the opponent plays {} creatures", self.creatures),
            Some(Counterspell) => format!(
                "counterspell: {} of their {} spells are not creatures",
                self.spells - self.creatures,
                self.spells
            ),
            Some(FlyerDefense) => format!(
                "defence against flyers: the opponent plays {} flyers",
                self.flyers
            ),
            Some(HandDisruption) if self.combos > 0 => {
                "hand disruption: the opponent plays a combo".into()
            }
            Some(HandDisruption) => "hand disruption".into(),
            None => "a better card for this matchup".into(),
        }
    }
    fn value(&self, r: &Rules, share: f64, changed: &[usize; 7]) -> (f64, Option<Role>) {
        let mut best = (
            if r.creature || r.roles.is_empty() {
                1.
            } else {
                0.25
            },
            None,
        );
        for &role in &r.roles {
            let n = self.need(role, share) - 0.5 * changed[role as usize] as f64;
            if n > best.0 {
                best = (n, Some(role));
            }
        }
        best
    }
}
impl std::fmt::Display for Profile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} spells: {} creatures, {} flyers, {} artifacts/enchantments, {} graveyard cards",
            self.spells,
            self.creatures,
            self.flyers,
            self.artifacts_and_enchantments,
            self.graveyard_users
        )?;
        if self.combos > 0 {
            write!(f, ", {} combo(s)", self.combos)?;
        }
        Ok(())
    }
}
#[derive(Debug)]
pub struct Swap<'a> {
    pub outgoing: Paper<'a>,
    pub incoming: Paper<'a>,
    pub gain: f64,
    pub reason: String,
}
#[derive(Debug)]
pub struct Advice<'a> {
    pub swaps: Vec<Swap<'a>>,
    pub profile: Profile,
    pub report: Vec<String>,
}
pub fn max_swaps_for(main_size: usize) -> usize {
    (main_size / 8).clamp(2, 7)
}

pub fn advise<'a>(
    catalog: &'a Catalog,
    main: &[Paper<'a>],
    side: &[Paper<'a>],
    opponents: &[(&str, &[Paper<'a>])],
    max_swaps: usize,
) -> Result<Advice<'a>, String> {
    let mut rules = HashMap::new();
    for p in main
        .iter()
        .chain(side)
        .chain(opponents.iter().flat_map(|(_, deck)| deck.iter()))
    {
        let name = p.print.name.as_str();
        if let std::collections::hash_map::Entry::Vacant(entry) = rules.entry(name) {
            let script = catalog
                .get(name)
                .ok_or_else(|| format!("no card rules for {name}"))?;
            entry.insert(Rules::read(script)?);
        }
    }
    let scan = |cards: &[Paper<'a>]| {
        DeckPlan::read(
            cards.iter().map(|pc| &rules[pc.print.name.as_str()].card),
            Setting::Auto,
        )
    };
    let mut profile = Profile::default();
    for (_, cards) in opponents {
        for pc in *cards {
            profile.add(&rules[pc.print.name.as_str()]);
        }
        let plan = scan(cards);
        profile.combos += plan.combos.len();
        profile.graveyard_combo |= plan.reanimator || plan.mass_reanimation.active();
    }
    let who = opponents
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(" and ");
    let mut swaps = Vec::new();
    if profile.spells == 0 || side.is_empty() {
        return Ok(Advice {
            swaps,
            profile,
            report: vec![format!("studied the deck of {who} and made no changes")],
        });
    }
    let plan = scan(main);
    let mut main_colors = 0;
    let mut creatures = 0;
    let mut spells = 0;
    for pc in main {
        let r = &rules[pc.print.name.as_str()];
        if !r.land {
            spells += 1;
            creatures += usize::from(r.creature);
            main_colors |= r.color;
        }
    }
    let share = creatures as f64 / spells.max(1) as f64;
    let (mut main, mut side) = (main.to_vec(), side.to_vec());
    let mut changed = [0; 7];
    let mut just_in = Vec::new();
    for _ in 0..max_swaps {
        let mut best = None;
        let mut gain = 0.7;
        for (i, inc) in side.iter().enumerate() {
            let name = inc.print.name.as_str();
            let a = &rules[name];
            if a.land || a.remove_ai || a.color & !main_colors != 0 {
                continue;
            }
            let (worth, role) = profile.value(a, share, &changed);
            for (j, out) in main.iter().enumerate() {
                let other = out.print.name.as_str();
                let b = &rules[other];
                let distance = a.mana.abs_diff(b.mana);
                if b.land
                    || distance > 1
                    || name == other
                    || a.creature != b.creature
                    || b.produces_mana
                    || plan.registered_piece(other)
                    || just_in.contains(out)
                {
                    continue;
                }
                let delta = worth - profile.value(b, share, &[0; 7]).0;
                let tie = (distance, name, other);
                if delta > gain + 1e-9
                    || best.is_some_and(|(_, _, _, prev)| (delta - gain).abs() < 1e-9 && tie < prev)
                {
                    gain = delta;
                    best = Some((i, j, role, tie));
                }
            }
        }
        let Some((i, j, role, _)) = best else {
            break;
        };
        let (incoming, outgoing) = (side.remove(i), main.remove(j));
        main.push(incoming);
        side.push(outgoing);
        just_in.push(incoming);
        if let Some(role) = role {
            changed[role as usize] += 1;
        }
        swaps.push(Swap {
            outgoing,
            incoming,
            gain,
            reason: profile.reason(role),
        });
    }
    let mut report = vec![format!("studied the deck of {who} ({profile})")];
    if swaps.is_empty() {
        report.push("made no changes from the sideboard".into());
    }
    report.extend(swaps.iter().map(|s| {
        format!(
            "-{} +{} ({})",
            s.outgoing.print.name, s.incoming.print.name, s.reason
        )
    }));
    Ok(Advice {
        swaps,
        profile,
        report,
    })
}
