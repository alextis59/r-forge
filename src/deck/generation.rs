//! Forge's color-based constructed deck generators.
use super::{DeckList, Printed};
use crate::{
    catalog::Catalog,
    deck_ai::Hints,
    duel::Rng,
    mana::{Color, printed_mana_value},
    printing::{Paper, Preference, Print, PrintDb},
};
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

const BASIC: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
const MONO: &[(u32, u32, u32)] = &[(0, 2, 10), (3, 4, 8), (5, 6, 5), (7, 20, 3)];
const TWO: &[(u32, u32, u32)] = &[(0, 2, 6), (3, 4, 4), (5, 6, 2), (7, 20, 1)];
const THREE_AND_FOUR: &[(u32, u32, u32)] = &[(0, 2, 12), (3, 5, 9), (6, 20, 3)];
const FIVE: &[(u32, u32, u32)] = &[(0, 2, 3), (3, 5, 2), (6, 20, 1)];

#[derive(Clone, Copy, Debug)]
pub struct Options<'a> {
    /// One to five requested color slots. An empty slot asks Forge to choose.
    pub colors: &'a [Option<Color>],
    pub size: usize,
    pub seed: u64,
    pub for_ai: bool,
    pub flat_mc_allowlist: bool,
    pub singleton: bool,
    pub use_artifacts: bool,
    pub art: Preference,
}

impl<'a> Options<'a> {
    pub fn new(colors: &'a [Option<Color>], size: usize, seed: u64) -> Self {
        Self {
            colors,
            size,
            seed,
            for_ai: false,
            flat_mc_allowlist: crate::ai_profile::MatchPreferences::default().flat_monte_carlo,
            singleton: false,
            use_artifacts: true,
            art: Preference::Latest,
        }
    }
}

#[derive(Clone, Copy)]
struct Profile {
    land: f32,
    creature: f32,
    spell: f32,
    curve: &'static [(u32, u32, u32)],
    dual_divisor: Option<usize>,
}

impl Profile {
    fn for_slots(count: usize) -> Result<Self, String> {
        let (land, creature, spell, curve, dual_divisor) = match count {
            1 => (0.40, 0.35, 0.25, MONO, None),
            2 => (0.42, 0.34, 0.24, TWO, Some(6)),
            3 | 4 => (0.44, 0.33, 0.23, THREE_AND_FOUR, Some(4)),
            5 => (0.44, 0.33, 0.23, FIVE, Some(4)),
            _ => return Err("a constructed generator takes one to five color slots".into()),
        };
        Ok(Self {
            land,
            creature,
            spell,
            curve,
            dual_divisor,
        })
    }
}

fn color_bit(symbol: u8) -> u8 {
    b"WUBRG"
        .iter()
        .position(|&s| s == symbol)
        .map_or(0, |i| 1 << i)
}

fn choose_colors(slots: &[Option<Color>], rng: &mut Rng) -> u8 {
    let supplied = slots
        .iter()
        .flatten()
        .fold(0u8, |mask, color| mask | (1 << *color as u8))
        & 31;
    let n = supplied.count_ones();
    match (slots.len(), n) {
        (5, _) => 31,
        (1, 0) => 1 << rng.below(5),
        (1, _) => supplied,
        (2, 0) | (3 | 4, 0) => {
            let first = rng.below(5);
            let second = (first + 1 + rng.below(4)) % 5;
            let pair = (1 << first) | (1 << second);
            if slots.len() == 2 { pair } else { 31 ^ pair }
        }
        (2, 1)
            if slots
                .iter()
                .filter(|c| c.is_some_and(|c| c != Color::Colorless))
                .count()
                == 1 =>
        {
            let second = (u64::from(supplied.trailing_zeros()) + 1 + rng.below(4)) % 5;
            supplied | (1 << second)
        }
        (3 | 4, 1 | 2) => {
            // The upstream four-slot constructor fills a partial selection to three colors.
            let mut selected = supplied;
            while selected.count_ones() < 3 {
                selected |= 1 << rng.below(5);
            }
            selected
        }
        _ => supplied,
    }
}

#[derive(Clone, Copy)]
struct Candidate<'a> {
    print: &'a Print,
    rules: Printed<'a>,
    mana_value: u32,
    mana_colors: u8,
    has_cost: bool,
    has_shards: bool,
    creature: bool,
    land: bool,
    hints: Hints,
}

impl<'a> Candidate<'a> {
    fn read(print: &'a Print, catalog: &'a Catalog) -> Option<Self> {
        let rules = Printed::read(catalog.get(&print.name)?).ok()?;
        if rules.is_variant() {
            return None;
        }
        let combine = rules
            .script
            .lines()
            .any(|line| line.trim() == "AlternateMode:Split");
        let faces = rules
            .script
            .split("\nALTERNATE")
            .take(if combine { 2 } else { 1 });
        let mut mana_value = 0;
        let mut mana_colors = 0;
        let mut has_cost = false;
        let mut has_shards = false;
        let mut creature = false;
        let mut land = false;
        for face in faces {
            let types = face
                .lines()
                .find_map(|line| line.strip_prefix("Types:"))
                .unwrap_or("");
            creature |= types.split_whitespace().any(|kind| kind == "Creature");
            land |= types.split_whitespace().any(|kind| kind == "Land");
            if let Some(cost) = face.lines().find_map(|line| line.strip_prefix("ManaCost:"))
                && !cost.is_empty()
                && cost != "no cost"
            {
                has_cost = true;
                mana_value += printed_mana_value(face);
                mana_colors |= cost
                    .bytes()
                    .fold(0, |mask, symbol| mask | color_bit(symbol));
                has_shards |= cost
                    .split_whitespace()
                    .any(|shard| !shard.bytes().all(|b| b.is_ascii_digit()));
            }
        }
        Some(Self {
            print,
            rules,
            mana_value,
            mana_colors,
            has_cost,
            has_shards,
            creature,
            land,
            hints: Hints::read(rules.script),
        })
    }

    fn playable(self, options: Options<'_>) -> bool {
        !self
            .hints
            .removed_from_random(self.rules.name, options.flat_mc_allowlist)
            && (!options.for_ai
                || !self
                    .hints
                    .removed_from_ai(self.rules.name, options.flat_mc_allowlist))
    }

    fn can_select(self, colors: u8, options: Options<'_>) -> bool {
        self.has_cost
            && !self.land
            && !self.hints.non_commander
            && self.playable(options)
            && (self.has_shards && self.rules.identity & !colors == 0
                || options.use_artifacts && self.rules.identity == 0)
    }
}

fn sample<T>(source: impl IntoIterator<Item = T>, count: usize, rng: &mut Rng) -> Vec<T> {
    let mut selected = Vec::new();
    for (index, item) in source.into_iter().enumerate() {
        if index < count {
            selected.push(item);
        } else {
            let slot = rng.below(index as u64 + 1) as usize;
            if slot < count {
                selected[slot] = item;
            }
        }
    }
    selected
}

static MANA_PATTERNS: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    [
        r"Add \{([WUBRG])\} or \{([WUBRG])\}",
        r"Add \{([WUBRG])\}, \{([WUBRG])\}, or \{([WUBRG])\}",
        r"Add \{([WUBRG])\}\{([WUBRG])\}",
        r"Add \{[WUBRG]\}\{[WUBRG]\}, \{([WUBRG])\}\{([WUBRG])\}, or \{[WUBRG]\}\{[WUBRG]\}",
    ]
    .map(|pattern| Regex::new(pattern).unwrap())
});
static FETCH_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Search your library for an* ([^\s]*) or ([^\s]*) card").unwrap());

fn duals<'a>(pool: &[Candidate<'a>], colors: u8, options: Options<'_>) -> Vec<Candidate<'a>> {
    let mut result = Vec::new();
    for (minimum, names) in [
        (4, ["Rupture Spire", "Undiscovered Paradise"]),
        (3, ["Evolving Wilds", "Terramorphic Expanse"]),
    ] {
        if colors.count_ones() >= minimum {
            result.extend(
                names
                    .into_iter()
                    .filter_map(|name| pool.iter().find(|c| c.print.name == name).copied()),
            );
        }
    }
    let lands = pool
        .iter()
        .copied()
        .filter(|c| c.land && !c.print.is_basic_land() && c.playable(options));
    for pattern in MANA_PATTERNS.iter() {
        for land in lands.clone() {
            for captures in pattern.captures_iter(land.rules.oracle) {
                let produced = captures
                    .iter()
                    .skip(1)
                    .flatten()
                    .fold(0, |mask, m| mask | color_bit(m.as_str().as_bytes()[0]));
                if produced & !colors == 0 {
                    result.push(land);
                }
            }
        }
    }
    for land in lands {
        for (_, [first, second]) in FETCH_PATTERN
            .captures_iter(land.rules.oracle)
            .map(|c| c.extract())
        {
            let fetched = [first, second].into_iter().fold(0, |mask, name| {
                mask | BASIC
                    .iter()
                    .position(|&basic| basic == name)
                    .map_or(0, |i| 1 << i)
            });
            if fetched & !colors == 0 {
                result.push(land);
            }
        }
    }
    result
}

struct Builder<'a> {
    db: &'a PrintDb,
    catalog: &'a Catalog,
    selected: Vec<Candidate<'a>>,
    counts: HashMap<&'a str, usize>,
    max_duplicates: usize,
    basic_edition: Option<&'a str>,
    art: Preference,
    rng: Rng,
}

impl<'a> Builder<'a> {
    fn add_random(&mut self, count: usize, mut options: Vec<Candidate<'a>>) -> usize {
        let before = self.selected.len();
        while self.selected.len() - before < count && !options.is_empty() {
            let index = self.rng.below(options.len() as u64) as usize;
            let card = options[index];
            let copies = self.counts.entry(&card.print.name).or_default();
            if *copies < self.max_duplicates {
                self.selected.push(card);
                *copies += 1;
                if self.basic_edition.is_none() {
                    let code = self.db.edition_of(card.print).code.as_str();
                    if self
                        .db
                        .prints_of(BASIC[0])
                        .any(|p| self.db.edition_of(p).code == code)
                    {
                        self.basic_edition = Some(code);
                    }
                }
            }
            if *copies >= self.max_duplicates {
                options.remove(index);
            }
        }
        self.selected.len() - before
    }

    fn curve(
        &mut self,
        cards: &[Candidate<'a>],
        count: usize,
        creature: bool,
        curve: &[(u32, u32, u32)],
    ) {
        let weight = curve.iter().map(|&(_, _, w)| w).sum::<u32>() as f32;
        let requested = count as f32 / weight;
        let variety = (count as f32 / (self.max_duplicates as f32 * 0.6)) / weight;
        for &(min, max, weight) in curve {
            let matching = cards
                .iter()
                .copied()
                .filter(|card| card.creature == creature && (min..=max).contains(&card.mana_value));
            let pool = sample(
                matching,
                (weight as f32 * variety).ceil() as usize,
                &mut self.rng,
            );
            self.add_random((weight as f32 * requested).round() as usize, pool);
        }
    }

    fn adjust_size(&mut self, target: usize) {
        if self.selected.len() < target {
            self.add_random(target - self.selected.len(), self.selected.clone());
            return;
        }
        if self.selected.len() == target {
            return;
        }
        let excess = self.selected.len() - target;
        let removable = self
            .selected
            .iter()
            .enumerate()
            .filter_map(|(i, card)| (!card.print.is_basic_land()).then_some(i));
        let mut removed = sample(removable, excess, &mut self.rng);
        removed.sort_unstable();
        for i in removed.into_iter().rev() {
            self.selected.remove(i);
        }
    }

    fn basics(&mut self, count: usize) -> Result<(), String> {
        if count == 0 {
            return Ok(());
        }
        let mut demand = [0usize; 5];
        for card in &self.selected {
            if card.mana_colors != 0 {
                demand[card.mana_colors.trailing_zeros() as usize] += 1;
            }
        }
        let mut total: usize = demand.iter().sum();
        if total == 0 {
            demand[0] = count;
            total = count;
        }
        let mut left = count;
        let edition = self.basic_edition.unwrap_or("BFZ");
        // Forge's basic-land demand map is ordered alphabetically by land name.
        for i in [4, 1, 3, 0, 2] {
            let amount =
                left.min((count as f32 * demand[i] as f32 / total as f32).round() as usize);
            if amount == 0 {
                continue;
            }
            let name = BASIC[i];
            let prints = self
                .db
                .prints_of(name)
                .filter(|p| self.db.edition_of(p).code == edition);
            let pool = self.db.generation_pool(prints, self.art);
            let p = pool
                .get(name)
                .copied()
                .ok_or_else(|| format!("missing {name} in the {edition} basic land pool"))?;
            let card = Candidate::read(p, self.catalog)
                .ok_or_else(|| format!("missing rules for {name}"))?;
            self.counts.insert(&p.name, amount);
            self.selected.extend(std::iter::repeat_n(card, amount));
            left -= amount;
        }
        Ok(())
    }
}

/// Generate from the eligible print pool. Card scripts are read for printed characteristics,
/// so this works with the entire installed card database regardless of simulator coverage.
pub fn generate<'a>(
    catalog: &'a Catalog,
    db: &'a PrintDb,
    options: Options<'_>,
    eligible: impl Fn(&Print) -> bool,
) -> Result<DeckList<Paper<'a>>, String> {
    let profile = Profile::for_slots(options.colors.len())?;
    let printing_pool = db.generation_pool(db.prints.iter().filter(|p| eligible(p)), options.art);
    let mut pool: Vec<_> = printing_pool
        .into_values()
        .filter_map(|p| Candidate::read(p, catalog))
        .collect();
    pool.sort_unstable_by(|a, b| a.print.name.cmp(&b.print.name));
    let mut builder = Builder {
        db,
        catalog,
        selected: Vec::new(),
        counts: HashMap::new(),
        basic_edition: None,
        max_duplicates: if options.singleton { 1 } else { 4 },
        art: options.art,
        rng: Rng::new(options.seed),
    };
    let colors = choose_colors(options.colors, &mut builder.rng);
    let spells: Vec<_> = pool
        .iter()
        .copied()
        .filter(|c| c.can_select(colors, options))
        .collect();
    let total = options.size as f32;
    builder.curve(
        &spells,
        (profile.creature * total).ceil() as usize,
        true,
        profile.curve,
    );
    builder.curve(
        &spells,
        (profile.spell * total).ceil() as usize,
        false,
        profile.curve,
    );
    let mut lands = (profile.land * total).round() as usize;
    if let Some(divisor) = profile.dual_divisor {
        builder.adjust_size(options.size - lands);
        lands -= builder.add_random(lands / divisor, duals(&pool, colors, options));
    }
    builder.basics(lands)?;
    builder.adjust_size(options.size);
    let names = crate::color_set::ColorSet::from_mask(colors).symbols();
    Ok(DeckList::new(
        format!("Generated {names}"),
        builder
            .selected
            .into_iter()
            .map(|card| Paper {
                print: card.print,
                edition: db.edition_of(card.print),
                foil: false,
            })
            .collect(),
    ))
}
