use super::CardTranslations;
use regex::Regex;
use std::{borrow::Cow, sync::LazyLock};

static MARKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{[^}]{1,6}\}|[+-]\d+/[+-]\d+").unwrap());
static REMINDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(.*\)").unwrap());
static PARENTHESES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^()]*\)").unwrap());

pub(super) fn nickname(name: &str) -> &str {
    for sep in [',', ':', ' '] {
        if let Some((first, _)) = name.split_once(sep) {
            return first;
        }
    }
    name
}
fn placeholders(s: &str, name: &str) -> String {
    if name.is_empty() {
        return s.to_owned();
    }
    let short = nickname(name);
    let full = s.replace(name, "CARDNAME");
    if short == name || short.is_empty() {
        full
    } else {
        full.replace(short, "NICKNAME")
    }
}
fn without_reminder(s: &str) -> Cow<'_, str> {
    if s.starts_with('(') {
        Cow::Borrowed(s)
    } else {
        REMINDER.replace_all(s, "")
    }
}
fn marks(line: &str) -> Vec<&str> {
    MARKS.find_iter(line).map(|m| m.as_str()).collect()
}

fn leading_offset(english: &[&str], translated: &[&str]) -> usize {
    if english.len() != translated.len() + 1 {
        return 0;
    }
    let bare = PARENTHESES.replace_all(english[0], "");
    let bare = bare.trim();
    if !english[0].starts_with("Enchant ")
        && (bare.ends_with('.') || bare.split_whitespace().count() > 5)
    {
        return 0;
    }
    let (mut aligned, mut shifted) = (0, 0);
    for (i, line) in translated.iter().enumerate() {
        let theirs = marks(line);
        if !theirs.is_empty() {
            let agreement = |s: &str| {
                let found = marks(s);
                if found.is_empty() {
                    0
                } else if found == theirs {
                    1
                } else {
                    -1
                }
            };
            aligned += agreement(english[i]);
            shifted += agreement(english[i + 1]);
        }
    }
    usize::from(aligned <= shifted)
}

// Forge compares Java UTF-16 code units, up to one third of the shorter line's length.
fn distance(left: &[u16], right: &[u16], limit: usize) -> Option<usize> {
    if left.len().abs_diff(right.len()) > limit {
        return None;
    }
    let mut prior = (0..=right.len()).collect::<Vec<_>>();
    let mut next = vec![0; right.len() + 1];
    let outside = limit + 1;
    for (i, &a) in left.iter().enumerate() {
        let row = i + 1;
        let first = row.saturating_sub(limit).max(1);
        let last = (row + limit).min(right.len());
        next[0] = row;
        if first > 1 {
            next[first - 1] = outside;
        }
        for col in first..=last {
            next[col] = (prior[col] + 1)
                .min(next[col - 1] + 1)
                .min(prior[col - 1] + usize::from(a != right[col - 1]));
        }
        if last < right.len() {
            next[last + 1] = outside;
        }
        std::mem::swap(&mut prior, &mut next);
    }
    (prior[right.len()] <= limit).then_some(prior[right.len()])
}

impl CardTranslations {
    pub fn register_face(&mut self, name: &str, oracle: &str, variant: Option<&str>) {
        let key = variant.map_or_else(|| name.to_owned(), |v| format!("{name} ${v}"));
        if self.mappings.contains_key(&key) {
            return;
        }
        let text = self.oracle(&key);
        if text.is_empty() {
            return;
        }
        let en: Vec<_> = oracle.split("\\n").collect();
        let foreign: Vec<_> = text.split("\r\n\r\n").collect();
        let offset = leading_offset(&en, &foreign);
        let translated_name = self.name(&key);
        let mapping = en
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let original = placeholders(s, name);
                let translated = i
                    .checked_sub(offset)
                    .and_then(|n| foreign.get(n))
                    .map(|s| placeholders(s, &translated_name));
                (without_reminder(&original).into_owned(), translated)
            })
            .collect();
        self.mappings.insert(key, mapping);
    }
    pub fn translate_line(&mut self, key: &str, line: &str) -> String {
        if let Some(hit) = self.by_card.get(key).and_then(|m| m.get(line)) {
            return hit.clone();
        }
        let Some(mapping) = self.mappings.get(key) else {
            return self
                .shared
                .get(line)
                .map_or_else(|| line.to_owned(), Clone::clone);
        };
        let needle: Vec<_> = without_reminder(line).encode_utf16().collect();
        let mut best = needle.len();
        let mut result = line;
        for (english, translated) in mapping {
            let hay: Vec<_> = english.encode_utf16().collect();
            let limit = hay.len().min(needle.len()) / 3;
            if let Some(n) = distance(&hay, &needle, limit)
                && n < best
            {
                best = n;
                result = translated.as_deref().unwrap_or(line);
                if n == 0 {
                    break;
                }
            }
        }
        let result = result.to_owned();
        self.by_card
            .entry(key.to_owned())
            .or_default()
            .insert(line.to_owned(), result.clone());
        if result != line {
            self.shared
                .entry(line.to_owned())
                .or_insert_with(|| result.clone());
        }
        result
    }
    pub fn description(&mut self, key: &str, text: &str) -> String {
        let mut rendered = text.to_owned();
        for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
            let translation = self.translate_line(key, line);
            if translation != line {
                rendered = rendered.replace(line, &translation);
            } else if line.contains(", ") {
                for word in line
                    .split(", ")
                    .filter(|s| !s.contains(' ') && !s.is_empty())
                {
                    let t = self.translate_line(key, word);
                    if t != word {
                        rendered = rendered.replace(word, &t);
                    }
                }
            }
        }
        rendered
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_utf16_distance_matches_full_matrix() {
        let words = ["", "a", "ab", "ba", "cab", "aß", "🂡", "a🂡", "🂡b"];
        for a in words.map(|s| s.encode_utf16().collect::<Vec<_>>()) {
            for b in words.map(|s| s.encode_utf16().collect::<Vec<_>>()) {
                let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
                for (i, r) in rows.iter_mut().enumerate() {
                    r[0] = i;
                }
                for (i, d) in rows[0].iter_mut().enumerate() {
                    *d = i;
                }
                for i in 0..a.len() {
                    for j in 0..b.len() {
                        rows[i + 1][j + 1] = (rows[i][j] + usize::from(a[i] != b[j]))
                            .min(rows[i][j + 1] + 1)
                            .min(rows[i + 1][j] + 1);
                    }
                }
                let answer = rows[a.len()][b.len()];
                for limit in 0..=4 {
                    assert_eq!(
                        distance(&a, &b, limit),
                        (answer <= limit).then_some(answer),
                        "{a:?} -> {b:?} at {limit}"
                    );
                }
            }
        }
    }

    #[test]
    fn unnamed_clones_reuse_translations_without_overwriting_card_specific_text() {
        let mut bundle = CardTranslations::default();
        for (name, foreign) in [("One", "Première"), ("Two", "Deuxième")] {
            bundle
                .mappings
                .insert(name.into(), vec![("Draw.".into(), Some(foreign.into()))]);
        }
        assert_eq!(bundle.translate_line("One", "Draw."), "Première");
        assert_eq!(bundle.translate_line("Two", "Draw."), "Deuxième");
        assert_eq!(bundle.translate_line("Clone", "Draw."), "Première");
        bundle
            .mappings
            .insert("Third".into(), vec![("Draw.".into(), None)]);
        assert_eq!(bundle.translate_line("Third", "Draw."), "Draw.");
    }
}
