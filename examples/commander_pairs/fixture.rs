//! Shared setup and outcome checks for Forge's one-turn Commander pair test.
use forge_native::{
    ai_timeout::{Sessions, with_deadline},
    catalog::Catalog,
    combo_catalog::{Catalog as Combos, Entry},
    deck::Printed,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{Card, Game, Outcome, Phase, Player, Seat::Two},
    mana::printed_mana_value,
};
use std::time::{Duration, Instant};

// The original fixture leaves these cards to their own conditions for casting.
const HELD_BY_DESIGN: &[&str] = &[
    "Auton Soldier",
    "Machine God's Effigy",
    "Vesuvan Shapeshifter",
    "Progenitor Mimic",
    "Spark Double",
    "Flesh Duplicate",
    "Clever Impersonator",
    "Omni-Changeling",
    "Unstable Shapeshifter",
    "Vesuvan Doppelganger",
    "Mirrorhall Mimic",
    "Sakashima's Protege",
    "Vizier of Many Faces",
    "Mercurial Pretender",
    "Moritte of the Frost",
    "Mirror-Mad Phantasm",
    "Astral Dragon",
    "Minion Reflector",
    "Flameshadow Conjuring",
    "Day of the Dragons",
    "Shrieking Drake",
    "Cavern Harpy",
    "Fleetfoot Panther",
    "Horned Kavu",
    "Lava Zombie",
    "Silver Drake",
    "Ancestral Statue",
    "Acererak the Archlich",
    "Transcendence",
    "Mind Over Matter",
    "Lich",
    "Nefarious Lich",
    "Lich's Mastery",
    "Humility",
    "Forsaken Wastes",
    "Sulfuric Vortex",
    "Ethereal Absolution",
    "Rain of Gore",
    "Intruder Alarm",
    "Marina Vendrell's Grimoire",
    "Mindslaver",
    "Whip of Erebos",
    "Necromancy",
    "Elesh Norn, Grand Cenobite",
    "Massacre Wurm",
    "Rakdos, Lord of Riots",
    "Worldgorger Dragon",
    "Realm Razer",
    "Volcano Hellion",
    "Zedruu the Greathearted",
    "Aluren",
    "Stormfront Riders",
    "Sporemound",
    "Doomwake Giant",
    "Ethereal Champion",
];

fn scenario<'a>(catalog: &'a Catalog, pair: &Entry) -> Result<Option<Vec<Printed<'a>>>, String> {
    let mut cards = Vec::new();
    for name in &pair.specs {
        let Some(script) = catalog.get(name) else {
            return Ok(None);
        };
        cards.push(Printed::read(script).map_err(|error| format!("{name}: {error}"))?);
    }
    let eligible = cards.iter().all(|c| {
        c.types.split_whitespace().any(|ty| {
            matches!(
                ty,
                "Creature" | "Artifact" | "Enchantment" | "Planeswalker" | "Battle"
            )
        }) && !c
            .types
            .split_whitespace()
            .any(|ty| matches!(ty, "Land" | "Aura"))
    }) && cards
        .iter()
        .map(|c| printed_mana_value(c.script))
        .sum::<u32>()
        <= 12
        && !pair
            .specs
            .iter()
            .any(|name| HELD_BY_DESIGN.contains(&name.as_str()));
    Ok(eligible.then_some(cards))
}

fn play<'a>(
    pair: &Entry,
    basics: &[Card<'a>],
    pieces: Vec<Card<'a>>,
    seed: u64,
) -> Result<(), String> {
    let mut ai = Player::default();
    ai.library = vec![basics[0].clone(); 20];
    for basic in basics {
        for _ in 0..5 {
            ai.put_in_play(basic.clone());
        }
    }
    ai.hand = pieces;
    let mut game = Game::with_starting_player([Player::default(), ai], Two);
    game.phase = Phase::Main1;
    game.set_random_seed(seed);
    game.check_state_effects();
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        decision_time: Duration::from_secs(10),
        ..Default::default()
    };
    let sessions = Sessions::default();
    let deadline = Instant::now() + Duration::from_secs(180);
    with_deadline(deadline, false, || {
        for _ in 0..800 {
            if game.outcome != Outcome::InProgress || game.active != Two || game.phase == Phase::End
            {
                break;
            }
            if Instant::now() >= deadline {
                return Err("the original one-turn scenario timed out");
            }
            play_ai_phase(&mut game, &sessions, &[policy; 2], seed)?;
        }
        Ok(())
    })?;
    let left: Vec<_> = game
        .player(Two)
        .hand
        .iter()
        .map(|card| card.name)
        .filter(|name| pair.specs.iter().any(|piece| piece == name))
        .collect();
    if left.is_empty() {
        Ok(())
    } else {
        Err(format!("still in hand: {}", left.join(", ")))
    }
}

pub(crate) enum ResultOfPair {
    Passed,
    Skipped,
    Unsupported(String),
    Failed(String),
}

pub(crate) struct Fixture<'a> {
    catalog: &'a Catalog,
    basics: Vec<Card<'a>>,
}

pub(crate) fn cases(stride: usize) -> impl Iterator<Item = &'static Entry> {
    Combos::commander_entries()
        .iter()
        .filter(|pair| !pair.has_dedicated_play())
        .step_by(stride)
}

impl<'a> Fixture<'a> {
    pub(crate) fn new(catalog: &'a Catalog) -> Result<Self, String> {
        let basics = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
            .into_iter()
            .map(|name| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { catalog, basics })
    }

    pub(crate) fn run(&self, pair: &Entry, seed: u64) -> ResultOfPair {
        let cards = match scenario(self.catalog, pair) {
            Ok(Some(cards)) => cards,
            Ok(None) => return ResultOfPair::Skipped,
            Err(error) => return ResultOfPair::Unsupported(error),
        };
        let mut pieces = Vec::new();
        let mut errors = Vec::new();
        for card in cards {
            match parse_card(card.script) {
                Ok(card) => pieces.push(card),
                Err(error) => errors.push(format!("{}: {error}", card.name)),
            }
        }
        if !errors.is_empty() {
            return ResultOfPair::Unsupported(errors.join(" | "));
        }
        match play(pair, &self.basics, pieces, seed) {
            Ok(()) => ResultOfPair::Passed,
            Err(error) => ResultOfPair::Failed(error),
        }
    }
}
