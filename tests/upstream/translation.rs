//! Equivalent language changes, card construction order and assertions to CardTranslationTest.
use super::card_database;
use forge_native::translation::CardTranslations;
use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};

const AURA: &str = "Pemmin's Aura";
const OPAL: &str = "Opal-Eye, Konda's Yojimbo";
const SIX: [&str; 6] = ["de-DE", "es-ES", "fr-FR", "it-IT", "pt-BR", "zh-CN"];
fn texts(t: &mut CardTranslations, name: &str) -> Vec<String> {
    t.activated_texts(card_database().get(name).unwrap(), super::print_database())
        .unwrap()
}
fn symbols(locale: &str, name: &str) -> Vec<Vec<String>> {
    static MARKS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\{[^}]{1,6}\}|[+-]\d+/[+-]\d+").unwrap());
    texts(&mut CardTranslations::installed(locale).unwrap(), name)
        .into_iter()
        .map(|s| MARKS.find_iter(&s).map(|m| m.as_str().to_owned()).collect())
        .collect()
}
fn match_symbols(name: &str, lang: &[&str]) {
    let baseline = symbols("en-US", name);
    assert!(!baseline.is_empty());
    for locale in lang {
        assert_eq!(symbols(locale, name), baseline, "{locale}: {name}");
    }
}
fn distinct(name: &str, lang: &[&str], n: usize) {
    for locale in lang {
        let lines = texts(&mut CardTranslations::installed(locale).unwrap(), name);
        let mut seen = HashSet::new();
        for s in &lines {
            assert!(!s.trim().is_empty(), "{locale}: empty ability");
            assert!(seen.insert(s), "{locale}: duplicate ability {s}");
        }
        assert_eq!(lines.len(), n, "{locale}: {name}");
    }
}
#[test]
fn testAuraAbilitiesKeepTheirOwnSymbolsWhenTheEnchantLineIsMissing() {
    match_symbols(AURA, &["de-DE", "es-ES", "it-IT", "pt-BR"]);
}
#[test]
fn testAbilitiesKeepTheirOwnSymbolsWhenANonAuraKeywordLineIsMerged() {
    match_symbols(OPAL, &SIX);
}
#[test]
fn testFreedFromTheRealTapAndUntapReadDifferently() {
    distinct("Freed from the Real", &SIX, 2);
}
#[test]
fn testEveryAbilityOfPemminsAuraIsShownWithItsOwnText() {
    distinct(AURA, &SIX[..5], 4);
}
#[test]
fn testTranslationDoesNotDependOnWhichCardWasBuiltFirst() {
    let curator = "Keen-Eyed Curator";
    let wretch = "Withered Wretch";
    let mut first = CardTranslations::installed("it-IT").unwrap();
    let curator_first = texts(&mut first, curator).remove(0);
    let wretch_second = texts(&mut first, wretch).remove(0);
    let mut second = CardTranslations::installed("it-IT").unwrap();
    let wretch_first = texts(&mut second, wretch).remove(0);
    let curator_second = texts(&mut second, curator).remove(0);
    assert_eq!(curator_first, curator_second);
    assert_eq!(wretch_first, wretch_second);
    assert_ne!(curator_first, wretch_first);
}
