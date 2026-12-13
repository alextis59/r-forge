//! Forge's Commander strategy scan, combo protection, and rollout evaluation.
use crate::{
    ai_lists::{AiLists, Pair, deck_keys, normalize},
    deck::Printed,
    game::{Card, CommanderId, Game, Player, Seat},
    opening_hand::Archetype,
};
use std::collections::BTreeSet;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Strategy {
    Voltron,
    Tokens,
    Aristocrats,
    Spellslinger,
    Counters,
    Landfall,
    Graveyard,
    Artifacts,
    Tribal,
    Stax,
}
use Strategy::*;
const STRATEGIES: [Strategy; 10] = [
    Voltron,
    Tokens,
    Aristocrats,
    Spellslinger,
    Counters,
    Landfall,
    Graveyard,
    Artifacts,
    Tribal,
    Stax,
];
impl Strategy {
    fn marks(self) -> &'static [&'static str] {
        match self {
            Voltron => &[
                "equipment",
                "equipped creature",
                "aura",
                "enchanted creature",
                "double strike",
                "attach",
                "commander damage",
            ],
            Tokens => &["create", "token", "populate", "creatures you control get"],
            Aristocrats => &[
                "sacrifice",
                "dies",
                "whenever a creature you control dies",
                "each opponent loses",
            ],
            Spellslinger => &[
                "instant or sorcery",
                "instant and sorcery",
                "whenever you cast",
                "copy target instant",
                "magecraft",
            ],
            Counters => &["+1/+1 counter", "proliferate", "counter on"],
            Landfall => &[
                "landfall",
                "land enters",
                "play an additional land",
                "lands you control",
            ],
            Graveyard => &[
                "from your graveyard",
                "graveyard to the battlefield",
                "mill",
                "dredge",
                "flashback",
            ],
            Artifacts => &[
                "artifact",
                "treasure",
                "improvise",
                "affinity for artifacts",
            ],
            Stax => &[
                "can't cast",
                "can't attack",
                "players can't",
                "each opponent sacrifices",
                "opponents can't",
                "doesn't untap",
                "don't untap",
            ],
            Tribal => &[],
        }
    }
}
#[derive(PartialEq, Default, Debug)]
pub struct CommanderPlan {
    pub commanders: Vec<String>,
    pub strategies: Vec<Strategy>,
    pub combos: Vec<Pair>,
    tribe: BTreeSet<String>,
}
impl CommanderPlan {
    pub fn active(&self) -> bool {
        !self.commanders.is_empty()
    }
    pub fn scan<'a>(cmd: &[Printed<'a>], deck: impl IntoIterator<Item = Printed<'a>>) -> Self {
        if cmd.is_empty() {
            return Self::default();
        }
        let mut plan = Self {
            commanders: cmd.iter().map(|c| c.name.to_owned()).collect(),
            ..Self::default()
        };
        let mut points = [0usize; 10];
        for c in cmd {
            let text = c.oracle.to_lowercase();
            for s in STRATEGIES {
                if s.marks().iter().any(|m| text.contains(m)) {
                    points[s as usize] += 4;
                }
            }
            if let Some((_, types)) = c.types.split_once("Creature ") {
                let mut tribal = false;
                for t in types.split_whitespace() {
                    plan.tribe.insert(t.to_owned());
                    tribal |= text.contains(&t.to_lowercase());
                }
                if tribal {
                    points[Tribal as usize] += 4;
                }
            }
        }
        let mut names = deck_keys(cmd.iter().map(|c| c.name));
        let mut backing = [0usize; 10];
        for c in deck {
            names.extend(deck_keys([c.name]));
            if c.has_type("Land") {
                continue;
            }
            let text = c.oracle.to_lowercase();
            let has = |marks: &[&str]| marks.iter().any(|m| text.contains(m));
            let contributes = [
                c.has_type("Equipment") || c.has_type("Aura"),
                has(&["create"]) && has(&["token"])
                    || c.script
                        .lines()
                        .any(|l| l.starts_with("A:AB$ Token") || l.starts_with("A:SP$ Token")),
                has(&[
                    "sacrifice a creature",
                    "sacrifice another creature",
                    "creature you control dies",
                ]),
                c.has_type("Instant") || c.has_type("Sorcery"),
                has(&["+1/+1 counter"]),
                has(&[
                    "landfall",
                    "search your library for a basic land",
                    "additional land",
                ]),
                has(&["from your graveyard", "from a graveyard"]),
                c.has_type("Artifact"),
                c.has_type("Creature") && plan.shares_type(c.types),
                has(Stax.marks()),
            ];
            for (count, hit) in backing.iter_mut().zip(contributes) {
                *count += usize::from(hit);
            }
        }
        for (p, b) in points.iter_mut().zip(backing) {
            *p += b.min(12) / 2;
        }
        plan.strategies = STRATEGIES
            .into_iter()
            .filter(|s| points[*s as usize] >= 6)
            .collect();
        plan.strategies
            .sort_by_key(|s| std::cmp::Reverse(points[*s as usize]));
        plan.strategies.truncate(2);
        plan.combos = AiLists::bundled()
            .combos_in(&names)
            .into_iter()
            .take(40)
            .cloned()
            .collect();
        plan
    }
    fn shares_type(&self, types: &str) -> bool {
        types.split_whitespace().any(|t| self.tribe.contains(t))
    }
    pub fn for_cards<'a>(cmd: &[Card<'a>], deck: impl IntoIterator<Item = &'a str>) -> Self {
        let commanders: Vec<_> = cmd
            .iter()
            .filter_map(|c| Printed::read(c.script).ok())
            .collect();
        Self::scan(
            &commanders,
            deck.into_iter().filter_map(|s| Printed::read(s).ok()),
        )
    }
    pub fn archetype(&self, base: Archetype) -> Archetype {
        if base != Archetype::Midrange {
            return base;
        }
        self.strategies
            .iter()
            .find_map(|s| match s {
                Voltron | Tribal => Some(Archetype::Aggro),
                Stax => Some(Archetype::Control),
                Landfall => Some(Archetype::Ramp),
                _ => None,
            })
            .unwrap_or(base)
    }
    pub fn describe(&self, base: Archetype) -> String {
        let arch = self.archetype(base);
        if self.active() {
            format!("{arch:?}/CMD{:?}", self.strategies)
        } else {
            format!("{arch:?}")
        }
    }
    pub fn key_card(&self, name: &str) -> bool {
        self.commanders.iter().any(|c| c == name)
            || self
                .combos
                .iter()
                .any(|pair| pair.keys.contains(&normalize(name)))
    }
    pub fn piece_names(&self) -> BTreeSet<&str> {
        self.commanders
            .iter()
            .map(String::as_str)
            .chain(
                self.combos
                    .iter()
                    .flat_map(|c| [c.first.as_str(), c.second.as_str()]),
            )
            .collect()
    }
    fn available(p: &Player) -> BTreeSet<String> {
        deck_keys(
            p.hand
                .iter()
                .chain(&p.command_zone)
                .chain(p.battlefield.iter().map(|b| &b.card))
                .map(|c| c.name),
        )
    }
    pub fn unprotected_hand(&self, p: &Player) -> Vec<usize> {
        if self.combos.is_empty() {
            return (0..p.hand.len()).collect();
        }
        let available = Self::available(p);
        let protected: BTreeSet<_> = self
            .combos
            .iter()
            .filter(|pair| pair.count_in(&available) == 2)
            .flat_map(|pair| pair.keys.iter())
            .collect();
        p.hand
            .iter()
            .enumerate()
            .filter_map(|(i, c)| (!protected.contains(&normalize(c.name))).then_some(i))
            .collect()
    }
    pub fn term(&self, game: &Game, seat: Seat) -> i32 {
        if !self.active() {
            return 0;
        }
        let p = game.player(seat);
        let opp = game.player(seat.opponent());
        let voltron = self.strategies.contains(&Voltron);
        let mut sum = 0;
        for index in 0..p.commanders.len() {
            let id = CommanderId { owner: seat, index };
            for board in [p, opp] {
                if let Some(host) = board
                    .battlefield
                    .iter()
                    .find(|b| b.card.commander == Some(id))
                {
                    sum += if voltron {
                        60 + 25
                            * (board
                                .battlefield
                                .iter()
                                .filter(|b| b.attached_to == Some(host.id))
                                .count()
                                .min(3) as i32)
                    } else {
                        30
                    };
                }
            }
            sum += opp.damage_from(id).min(21) as i32 * if voltron { 8 } else { 4 };
        }
        for index in 0..opp.commanders.len() {
            let taken = p
                .damage_from(CommanderId {
                    owner: seat.opponent(),
                    index,
                })
                .min(21) as i32;
            sum -= 6 * taken + if taken >= 15 { 100 } else { 0 };
        }
        if !self.combos.is_empty() {
            let keys = Self::available(p);
            sum += self
                .combos
                .iter()
                .map(|c| match c.count_in(&keys) {
                    2 => 150,
                    1 => 60,
                    _ => 0,
                })
                .sum::<i32>();
        }
        let count = |pred: &dyn Fn(&crate::game::InPlay) -> bool| {
            p.battlefield.iter().filter(|b| pred(b)).count() as i32
        };
        for s in &self.strategies {
            sum += match s {
                Tokens => 6 * count(&|b| b.card.is_token && b.power_toughness().is_some()).min(8),
                Counters => {
                    4 * p
                        .battlefield
                        .iter()
                        .filter(|b| b.power_toughness().is_some())
                        .map(|b| i32::from(b.plus_one_counters))
                        .sum::<i32>()
                        .min(10)
                }
                Aristocrats => 5 * count(&|b| b.power_toughness().is_some()).min(8),
                Landfall => 6 * (count(&|b| b.card.has_type("Land")) - 5).clamp(0, 5),
                Artifacts => 4 * count(&|b| b.card.has_type("Artifact")).min(8),
                Tribal => {
                    5 * count(&|b| b.power_toughness().is_some() && self.shares_type(b.card.types))
                        .min(8)
                }
                Graveyard => {
                    4 * p
                        .graveyard
                        .iter()
                        .filter(|c| c.has_type("Creature"))
                        .count()
                        .min(8) as i32
                }
                Spellslinger => {
                    3 * p
                        .hand
                        .iter()
                        .filter(|c| c.has_type("Instant") || c.has_type("Sorcery"))
                        .count()
                        .min(6) as i32
                }
                _ => 0,
            };
        }
        sum.clamp(-300, 400)
    }
}
