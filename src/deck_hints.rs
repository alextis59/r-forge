//! Forge's DeckHints, DeckNeeds and DeckHas filters for building a deck from printed rules.
use crate::{deck::front_colors, token::TokenDb, translation::CardTranslations};
use std::collections::{BTreeMap, HashMap, HashSet};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum HintType {
    Ability,
    Color,
    Keyword,
    Name,
    Type,
    None,
}

#[derive(Debug)]
pub struct DeckHints<'a> {
    filters: Vec<(HintType, &'a str)>,
    tokens: bool,
}

impl<'a> DeckHints<'a> {
    pub fn parse(text: &'a str) -> Self {
        let mut hints = Self {
            filters: Vec::new(),
            tokens: true,
        };
        for piece in text.split('&') {
            let Some((kind, value)) = piece.trim().trim_end_matches('$').split_once('$') else {
                continue;
            };
            if value.contains('$') {
                continue;
            }
            let kind = match kind.to_ascii_uppercase().as_str() {
                "MODIFIER" => {
                    if value.contains("NoToken") {
                        hints.tokens = false;
                    }
                    continue;
                }
                "ABILITY" => HintType::Ability,
                "COLOR" => HintType::Color,
                "KEYWORD" => HintType::Keyword,
                "NAME" => HintType::Name,
                "TYPE" => HintType::Type,
                "NONE" => HintType::None,
                _ => continue,
            };
            hints.filters.push((kind, value));
        }
        hints
    }

    pub fn is_valid(&self) -> bool {
        !self.filters.is_empty()
    }
    pub fn contains(&self, kind: HintType, part: &str) -> bool {
        self.filters
            .iter()
            .any(|(k, v)| *k == kind && v.contains(part))
    }
    fn has_exactly(&self, kind: HintType, parts: &[&str]) -> bool {
        let matches = parts
            .iter()
            .map(|p| {
                self.filters
                    .iter()
                    .filter(|(k, v)| *k == kind && v == p)
                    .count()
            })
            .sum::<usize>();
        !parts.is_empty() && matches >= parts.len()
    }

    /// Results contain one entry per matching predicate. A matching DeckHas annotation and
    /// a matching printed rule can both contribute to Forge's synergy weight for a card.
    pub fn filter_by_type(
        &self,
        pool: &[HintCard],
        index: &HintIndex,
    ) -> BTreeMap<HintType, Vec<usize>> {
        let mut groups: BTreeMap<HintType, Vec<usize>> = BTreeMap::new();
        for &(kind, value) in &self.filters {
            let parts: Vec<_> = value.trim_end_matches('|').split_terminator('|').collect();
            let mut matches = Vec::new();
            let mut select =
                |predicate: &dyn Fn(&HintCard) -> bool| {
                    matches.extend(pool.iter().enumerate().filter_map(|(i, c)| {
                        index.matches(c, self.tokens, predicate).then_some(i)
                    }));
                };
            for part in &parts {
                select(&|c| c.has.as_ref().is_some_and(|h| h.contains(kind, part)));
            }
            if parts.len() > 1 {
                select(&|c| c.has.as_ref().is_some_and(|h| h.has_exactly(kind, &parts)));
            }
            for part in parts {
                match kind {
                    HintType::Name => select(&|c| {
                        c.names.iter().any(|&n| {
                            n == part
                                || index.translations.is_some_and(|t| t.name(n) == part)
                                || (!n.is_ascii()
                                    && n.nfd().filter(|&x| !is_combining_mark(x)).eq(part.chars()))
                        })
                    }),
                    HintType::Keyword => select(&|c| c.keyword(part)),
                    HintType::Color => {
                        let mask = color_name(part);
                        select(&|c| {
                            if mask == 0 {
                                c.colors == 0
                            } else {
                                c.colors & mask != 0
                            }
                        });
                    }
                    HintType::Type => {
                        let lower = part.to_lowercase();
                        let creature = index.creature_types.contains(part);
                        select(&|c| {
                            c.types.iter().any(|t| t.contains(&lower))
                                || index.translations.is_some_and(|t| {
                                    c.names.iter().any(|name| {
                                        t.types(name, "").to_lowercase().contains(&lower)
                                    })
                                })
                                || creature && c.keyword("Changeling")
                        });
                    }
                    HintType::Ability | HintType::None => {}
                }
            }
            if let Some(prior) = groups.get(&kind) {
                let previous: HashSet<_> = prior.iter().copied().collect();
                matches.retain(|i| previous.contains(i));
            }
            groups.insert(kind, matches);
        }
        groups
    }

    pub fn filter(&self, pool: &[HintCard], index: &HintIndex) -> Vec<usize> {
        self.filter_by_type(pool, index)
            .into_values()
            .flatten()
            .collect()
    }
}

fn color_name(s: &str) -> u8 {
    if s == "all" {
        return 31;
    }
    if s.is_ascii() && s.len() == 2 {
        return color_name(&s[..1]) | color_name(&s[1..]);
    }
    match s.to_ascii_lowercase().as_str() {
        "w" | "white" => 1,
        "u" | "blue" => 2,
        "b" | "black" => 4,
        "r" | "red" => 8,
        "g" | "green" => 16,
        _ => 0,
    }
}

pub struct HintCard<'a> {
    names: Vec<&'a str>,
    types: Vec<String>,
    colors: u8,
    keywords: Vec<&'a str>,
    tokens: Vec<&'a str>,
    pub hints: Option<DeckHints<'a>>,
    pub needs: Option<DeckHints<'a>>,
    pub has: Option<DeckHints<'a>>,
}

impl<'a> HintCard<'a> {
    pub fn read(script: &'a str) -> Self {
        let mut c = Self {
            names: vec![],
            types: vec![],
            colors: 0,
            keywords: vec![],
            tokens: vec![],
            hints: None,
            needs: None,
            has: None,
        };
        let mut split = false;
        for (i, face) in script.split("\nALTERNATE").enumerate() {
            let mut cost = "";
            let mut indicator = None;
            for (field, v) in face
                .lines()
                .filter_map(|l| l.trim_start_matches('\u{feff}').split_once(':'))
            {
                let v = v.trim();
                match field {
                    "Name" => c.names.push(v),
                    "Types" => c.types.push(v.to_lowercase()),
                    "ManaCost" => cost = v,
                    "Colors" => indicator = Some(v),
                    "K" => c.keywords.push(v),
                    "AlternateMode" => split = v == "Split",
                    "DeckHints" => c.hints = Some(DeckHints::parse(v)),
                    "DeckNeeds" => c.needs = Some(DeckHints::parse(v)),
                    "DeckHas" => c.has = Some(DeckHints::parse(v)),
                    _ => {}
                }
                if let Some((before, rest)) = v.split_once("TokenScript$")
                    && !before.is_empty()
                {
                    c.tokens
                        .extend(rest.split('|').next().unwrap_or_default().trim().split(','));
                }
            }
            if i == 0 || split {
                // Printed color in Forge's deck hints comes from the indicator or mana cost.
                c.colors |= indicator.map_or_else(
                    || front_colors(cost, None, false).unwrap_or_default(),
                    |s| s.split(',').fold(0, |mask, v| mask | color_name(v)),
                );
            }
        }
        c
    }
    pub fn name(&self) -> &str {
        self.names.first().copied().unwrap_or_default()
    }
    fn keyword(&self, prefix: &str) -> bool {
        self.keywords.iter().any(|v| v.starts_with(prefix))
    }
}

/// Token rules are parsed once for the supplied database and reused for all candidate pools.
pub struct HintIndex<'a> {
    creature_types: HashSet<String>,
    tokens: HashMap<&'a str, HintCard<'a>>,
    translations: Option<&'a CardTranslations>,
}
pub(crate) fn creature_type_names(type_list: &str) -> impl Iterator<Item = &str> {
    type_list
        .lines()
        .map(str::trim)
        .skip_while(|s| *s != "[CreatureTypes]")
        .skip(1)
        .take_while(|s| !s.starts_with('['))
        .filter(|s| !s.is_empty())
        .map(|s| s.split(':').next().unwrap())
}
impl<'a> HintIndex<'a> {
    pub fn new(type_list: &str, db: Option<&'a TokenDb>) -> Self {
        let creature_types = creature_type_names(type_list).map(str::to_owned).collect();
        let mut tokens = HashMap::new();
        if let Some(db) = db {
            for id in db.ids() {
                if let Some(script) = db.rules(id) {
                    tokens.insert(id, HintCard::read(script));
                }
            }
        }
        Self {
            creature_types,
            tokens,
            translations: None,
        }
    }
    pub fn with_translations(mut self, translations: &'a CardTranslations) -> Self {
        self.translations = Some(translations);
        self
    }
    fn matches(
        &self,
        card: &HintCard,
        include_tokens: bool,
        predicate: &dyn Fn(&HintCard) -> bool,
    ) -> bool {
        if predicate(card) {
            return true;
        }
        if !include_tokens || card.tokens.is_empty() || self.tokens.is_empty() {
            return false;
        }
        let mut remaining = card.tokens.clone();
        let mut visited = HashSet::new();
        while let Some(id) = remaining.pop() {
            if !visited.insert(id) {
                continue;
            }
            if let Some(token) = self.tokens.get(id) {
                if predicate(token) {
                    return true;
                }
                remaining.extend(token.tokens.iter().copied());
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_type_filters_intersect_and_annotations_can_add_weight() {
        let index = HintIndex::new("", None);
        let pool = [
            HintCard::read("Name:Both\nDeckHas:Ability$Draw & Ability$Discard"),
            HintCard::read("Name:One\nDeckHas:Ability$Draw"),
        ];
        assert_eq!(
            DeckHints::parse("Ability$Draw|Discard").filter(&pool, &index),
            [0, 1, 0, 0]
        );
        assert_eq!(
            DeckHints::parse("Ability$Draw & Ability$Discard").filter(&pool, &index),
            [0]
        );
        assert!(!DeckHints::parse("Bad$Draw & Modifier$NoToken & Type$").is_valid());
    }

    #[test]
    fn nested_token_rules_resolve_once_per_candidate_and_stop_at_cycles() {
        let mut index = HintIndex::new("[CreatureTypes]\nGriffin:Griffins\n[SpellTypes]", None);
        let maker = "Name:Maker\nA:AB$ Token | TokenScript$ egg";
        index.tokens.insert(
            "egg",
            HintCard::read("Name:Egg\nA:AB$ Token | TokenScript$ egg,bird"),
        );
        index
            .tokens
            .insert("bird", HintCard::read("Name:Bird\nK:Changeling"));
        let pool = [HintCard::read(maker), HintCard::read(maker)];
        assert_eq!(
            DeckHints::parse("Type$Griffin").filter(&pool, &index),
            [0, 1]
        );
        assert!(
            DeckHints::parse("Type$Griffin & Modifier$NoToken")
                .filter(&pool, &index)
                .is_empty()
        );
        assert!(
            DeckHints::parse("Type$Land")
                .filter(&pool, &index)
                .is_empty()
        );
    }
}
