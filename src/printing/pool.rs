use super::{Edition, Preference, Print, PrintDb};
use std::collections::HashMap;

impl PrintDb {
    /// The earliest point at which all cards in the pool had been released.
    pub fn latest_original_edition<'a>(
        &'a self,
        pool: impl IntoIterator<Item = &'a Print>,
    ) -> &'a Edition {
        pool.into_iter()
            .map(|print| {
                let original = self.select(
                    &print.name,
                    super::Selection {
                        preference: Some(Preference::OriginalRegular),
                        ..Default::default()
                    },
                );
                original.map_or_else(|| self.edition_of(print), |paper| paper.edition)
            })
            .max_by(|a, b| a.date.cmp(&b.date).then_with(|| a.name.cmp(&b.name)))
            .unwrap_or_else(|| self.edition("???").expect("installed UNKNOWN edition"))
    }
    /// Select the reference set used when assigning consistent art to an imported deck.
    pub fn pivot<'a>(
        &'a self,
        pool: impl IntoIterator<Item = (&'a Print, u32)>,
        preference: Preference,
        latest: bool,
    ) -> Option<&'a Edition> {
        let mut counts = HashMap::<usize, u64>::new();
        for (p, n) in pool {
            if !p.basic && n > 0 {
                *counts.entry(p.edition).or_default() += u64::from(n);
            }
        }
        let total: u64 = counts.values().sum();
        let modern: u64 = counts
            .iter()
            .filter(|(ed, _)| self.editions[**ed].date.as_str() > "2003-07-27")
            .map(|(_, n)| *n)
            .sum();
        let modern = match modern.cmp(&(total - modern)) {
            std::cmp::Ordering::Equal => preference.latest(),
            v => v.is_gt(),
        };
        let mut editions: Vec<_> = counts
            .into_iter()
            .map(|(id, n)| (&self.editions[id], n))
            .collect();
        if preference.regular() && editions.iter().any(|(e, _)| e.regular()) {
            editions.retain(|(e, _)| e.regular());
        }
        if preference.black() && editions.iter().any(|(e, _)| preference.rank(Some(e)) != 2) {
            editions.retain(|(e, _)| preference.rank(Some(e)) != 2);
        }
        editions.sort_by(|(a, _), (b, _)| a.date.cmp(&b.date).then_with(|| a.name.cmp(&b.name)));
        let highest = editions.iter().map(|(_, n)| *n).max()?;
        let total: u64 = editions.iter().map(|(_, n)| n).sum();
        if (highest as f32) / (total as f32) < 0.33 {
            let mut seen = 0;
            return editions.into_iter().find_map(|(ed, n)| {
                seen += n;
                (seen >= total.div_ceil(2)).then_some(ed)
            });
        }
        if latest != modern {
            editions.reverse();
        }
        editions
            .into_iter()
            .find_map(|(e, n)| (n == highest).then_some(e))
    }

    /// Keep one deterministic representative per card name in a deck generator's pool.
    pub fn generation_pool<'a>(
        &'a self,
        prints: impl IntoIterator<Item = &'a Print>,
        preference: Preference,
    ) -> HashMap<&'a str, &'a Print> {
        let mut selected = HashMap::<&str, &Print>::new();
        for p in prints {
            let best = selected.entry(p.name.as_str()).or_insert(p);
            let (a, b) = (self.edition_of(p), self.edition_of(best));
            if a.code == b.code && p.collector == best.collector {
                continue;
            }
            let cmp = preference
                .compare(a, b)
                .then_with(|| {
                    Preference::OriginalBlack
                        .rank(Some(a))
                        .cmp(&Preference::OriginalBlack.rank(Some(b)))
                })
                .then_with(|| self.is_traditional(best).cmp(&self.is_traditional(p)))
                .then_with(|| {
                    p.collector
                        .to_ascii_lowercase()
                        .cmp(&best.collector.to_ascii_lowercase())
                })
                .then_with(|| {
                    a.code
                        .to_ascii_lowercase()
                        .cmp(&b.code.to_ascii_lowercase())
                });
            if cmp.is_lt() {
                *best = p;
            }
        }
        selected
    }
}
