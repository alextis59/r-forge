//! Compare the ordered candidates and their multiplicities for the same filters as DeckHintsTrace.
use forge_native::{
    catalog::{Catalog, forge_home},
    deck_hints::{DeckHints, HintCard, HintIndex},
    token::TokenDb,
};
use std::fs;

fn main() -> Result<(), String> {
    let fixture = fs::read_to_string(std::env::args().nth(1).ok_or("expected fixture path")?)
        .map_err(|e| e.to_string())?;
    let (cards, filters) = fixture.split_once("[Filters]").ok_or("missing filters")?;
    let db = Catalog::installed()?;
    let types = fs::read_to_string(forge_home().join("res/lists/TypeLists.txt"))
        .map_err(|e| e.to_string())?;
    let pool = cards
        .lines()
        .skip(1)
        .map(|n| {
            db.get(n)
                .map(HintCard::read)
                .ok_or_else(|| format!("unknown card {n}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut groups = vec![("en-US", Vec::new())];
    for line in filters.trim().lines() {
        if let Some(locale) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            groups.push((locale, Vec::new()));
        } else {
            groups.last_mut().unwrap().1.push(line);
        }
    }
    for (locale, lines) in groups {
        let translations = forge_native::translation::CardTranslations::installed(locale)?;
        let index =
            HintIndex::new(&types, Some(TokenDb::shared()?)).with_translations(&translations);
        for line in lines {
            for (k, hits) in DeckHints::parse(line).filter_by_type(&pool, &index) {
                let kind = format!("{k:?}").to_ascii_uppercase();
                let ids = hits
                    .into_iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                println!("HINT\t{locale}\t{line}\t{kind}\t{ids}");
            }
        }
    }
    Ok(())
}
