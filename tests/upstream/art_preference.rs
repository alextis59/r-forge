use super::print_database as db;
use forge_native::printing::{
    ArtView, Edition, Paper, Preference, Preference::*, Print, Selection,
};

const NAMES: [&str; 10] = [
    "Shivan Dragon",
    "Lightning Dragon",
    "Hymn to Tourach",
    "Counterspell",
    "Llanowar Elves",
    "Lightning Bolt",
    "Serra Angel",
    "Sol Ring",
    "Dark Ritual",
    "Wrath of God",
];
const BLACK: [Preference; 2] = [OriginalBlack, OriginalBlackRegular];

fn accepted(name: &str, pref: Preference) -> Vec<&'static Edition> {
    db().prints_of(name)
        .map(|p| db().edition_of(p))
        .filter(|ed| pref.accepts(Some(ed)))
        .collect()
}
fn pick(name: &str, pref: Preference) -> Paper<'static> {
    db().select(
        name,
        Selection {
            preference: Some(pref),
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn testPreferenceFactoryMapsEveryCombination() {
    for (latest, regular, black, expected) in [
        (true, false, false, Latest),
        (true, true, false, LatestRegular),
        (false, false, false, Original),
        (false, true, false, OriginalRegular),
        (false, false, true, OriginalBlack),
        (false, true, true, OriginalBlackRegular),
        (true, false, true, Latest),
        (true, true, true, LatestRegular),
    ] {
        assert_eq!(Preference::new(latest, regular, black), expected);
    }
}
#[test]
fn testAcceptFollowsBorderAndSetType() {
    for pref in Preference::ALL {
        for e in &db().editions {
            let types = ["CORE", "EXPANSION", "REPRINT"];
            assert_eq!(
                pref.accepts(Some(e)),
                (!pref.black() || e.border == "BLACK")
                    && (!pref.regular() || types.contains(&e.kind.as_str()))
            );
        }
        assert!(!pref.accepts(None));
    }
}
#[test]
fn testEditionRanks() {
    let mut saw = [false; 3];
    for e in &db().editions {
        for pref in Preference::ALL {
            let rank = if !pref.black() {
                0
            } else {
                let expected = match e.kind.as_str() {
                    "CORE" | "EXPANSION" => 0,
                    "REPRINT" | "PROMO" | "COLLECTOR_EDITION" | "ONLINE" | "BOXED_SET"
                    | "DUEL_DECK" => 2,
                    _ => 1,
                };
                saw[expected] = true;
                expected as u8
            };
            assert_eq!(pref.rank(Some(e)), rank);
        }
    }
    assert_eq!(saw, [true; 3]);
    assert_eq!(OriginalBlack.rank(None), 0);
}
#[test]
fn testComparatorOrdersBorderThenRankThenDate() {
    let mut ordered: Vec<_> = db().editions.iter().collect();
    ordered.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.name.cmp(&a.name)));
    for pref in Preference::ALL {
        for a in &ordered {
            for b in ordered.iter().take(40) {
                let cmp = pref.compare(a, b);
                if pref.regular() && a.regular() != b.regular() {
                    assert_eq!(cmp.is_lt(), a.regular());
                    continue;
                }
                assert_eq!(cmp, pref.compare(b, a).reverse());
                if pref.black() && (a.border == "BLACK") != (b.border == "BLACK") {
                    assert_eq!(cmp.is_lt(), a.border == "BLACK");
                }
            }
        }
    }
}
#[test]
fn testEveryPreferencePicksTheBestAcceptedEdition() {
    let mut checked = 0;
    for pref in Preference::ALL {
        for name in NAMES {
            let Some(best) = accepted(name, pref).into_iter().min_by(|a, b| {
                pref.rank(Some(a)).cmp(&pref.rank(Some(b))).then_with(|| {
                    if pref.latest() {
                        b.date.cmp(&a.date)
                    } else {
                        a.date.cmp(&b.date)
                    }
                })
            }) else {
                continue;
            };
            let e = pick(name, pref).edition;
            assert!(pref.accepts(Some(e)));
            assert_eq!(
                (pref.rank(Some(e)), &e.date),
                (pref.rank(Some(best)), &best.date)
            );
            checked += 1;
        }
    }
    assert!(checked > NAMES.len());
}
#[test]
fn testLatestArtPicksNewestAndOriginalArtPicksOldest() {
    for name in NAMES {
        let prints = accepted(name, Latest);
        if prints.len() < 2 {
            continue;
        }
        let dates = prints.iter().map(|ed| &ed.date);
        assert_eq!(
            &pick(name, Latest).edition.date,
            dates.clone().max().unwrap()
        );
        assert_eq!(&pick(name, Original).edition.date, dates.min().unwrap());
    }
}
#[test]
fn testBlackBorderPreferencesNeverPickAWhiteBorderWhenABlackOneExists() {
    for pref in BLACK {
        for name in NAMES {
            if !accepted(name, pref).is_empty() {
                assert_eq!(pick(name, pref).edition.border, "BLACK");
            }
        }
    }
}
#[test]
fn testBlackBorderRanksCoreAndExpansionBeforePromosAndCompilations() {
    let mut checked = 0;
    for name in NAMES {
        if accepted(name, OriginalBlack)
            .iter()
            .any(|e| OriginalBlack.rank(Some(e)) == 0)
        {
            assert!(matches!(
                pick(name, OriginalBlack).edition.kind.as_str(),
                "CORE" | "EXPANSION"
            ));
            checked += 1;
        }
    }
    assert!(checked > 0);
}
#[test]
fn testBlackBorderPicksTraditionalFrame() {
    for name in NAMES {
        if !accepted(name, OriginalBlack).is_empty() {
            let p = pick(name, OriginalBlack).print;
            if !db().traditional_prints(p).is_empty() {
                assert!(db().is_traditional(p));
            }
        }
    }
}
#[test]
fn testPreferenceDoesNotChangeTheCardIdentity() {
    for pref in Preference::ALL {
        for name in NAMES {
            assert_eq!(pick(name, pref).print.name, name);
        }
    }
}
#[test]
fn testUniqueIndexFollowsEveryPreference() {
    let mut view = ArtView::new(db(), Latest);
    for pref in Preference::ALL {
        view.preference = pref;
        assert_eq!(view.preference, pref);
        for name in NAMES {
            let picked = view.unique(name).unwrap();
            if pref.black()
                && db()
                    .prints_of(name)
                    .any(|p| p.rarity != 'S' && pref.accepts(Some(db().edition_of(p))))
            {
                assert_eq!(picked.edition.border, "BLACK");
            }
        }
    }
}
fn other(name: &str, base: Paper<'static>, black: bool) -> &'static Print {
    db().prints_of(name)
        .filter(|p| {
            p.rarity != 'S'
                && (!black || db().edition_of(p).border == "BLACK")
                && (p.collector != base.print.collector || db().edition_of(p) != base.edition)
        })
        .last()
        .unwrap()
}
fn prefer(view: &mut ArtView<'static>, p: &'static Print) {
    let ed = db().edition_of(p);
    view.set_language(Some(Box::new(move |set, cn| {
        set.eq_ignore_ascii_case(&ed.scryfall) && cn == p.collector
    })));
}
#[test]
fn testPreferredLanguagePrintWinsTheUniqueIndex() {
    let mut view = ArtView::new(db(), Original);
    for name in ["Shivan Dragon", "Lightning Bolt", "Counterspell"] {
        let target = other(name, view.unique(name).unwrap(), false);
        prefer(&mut view, target);
        let p = view.unique(name).unwrap();
        assert_eq!(
            (p.edition, &p.print.collector),
            (db().edition_of(target), &target.collector)
        );
        view.set_language(None);
    }
}
#[test]
fn testEnglishFallbackWhenNoPrintHasThePreferredLanguage() {
    for pref in Preference::ALL {
        let mut view = ArtView::new(db(), pref);
        let baseline = NAMES.map(|n| view.unique(n).unwrap());
        view.set_language(Some(Box::new(|_, _| false)));
        assert_eq!(NAMES.map(|n| view.unique(n).unwrap()), baseline);
    }
}
#[test]
fn testClearingTheLanguagePreferenceRestoresTheDefaultChoice() {
    let mut view = ArtView::new(db(), Original);
    let name = "Shivan Dragon";
    let baseline = view.unique(name).unwrap();
    let p = other(name, baseline, false);
    prefer(&mut view, p);
    assert_eq!(view.unique(name).unwrap().edition, db().edition_of(p));
    view.set_language(None);
    assert_eq!(view.unique(name).unwrap(), baseline);
}
#[test]
fn testLanguageAppliesUnderEveryPreferenceButNeverBreaksBlackBorder() {
    for pref in Preference::ALL {
        let mut view = ArtView::new(db(), pref);
        for name in ["Shivan Dragon", "Lightning Bolt", "Serra Angel"] {
            let base = view.unique(name).unwrap();
            if db()
                .prints_of(name)
                .filter(|p| {
                    p.rarity != 'S' && (!pref.black() || db().edition_of(p).border == "BLACK")
                })
                .count()
                < 2
            {
                continue;
            }
            let target = other(name, base, pref.black());
            prefer(&mut view, target);
            let p = view.unique(name).unwrap();
            assert_eq!(
                (p.edition, &p.print.collector),
                (db().edition_of(target), &target.collector)
            );
            view.set_language(None);
        }
    }
}
#[test]
fn testLanguageNeverBeatsBlackBorderWithAWhiteBorderedTranslation() {
    for pref in BLACK {
        let mut view = ArtView::new(db(), pref);
        let mut checked = 0;
        for name in NAMES {
            let mut prints = db().prints_of(name).filter(|p| p.rarity != 'S');
            if !prints.clone().any(|p| db().edition_of(p).border == "BLACK") {
                continue;
            }
            let Some(white) = prints.find(|p| db().edition_of(p).border != "BLACK") else {
                continue;
            };
            prefer(&mut view, white);
            assert_eq!(view.unique(name).unwrap().edition.border, "BLACK");
            view.set_language(None);
            checked += 1;
        }
        assert!(checked > 0);
    }
}

fn distinct_from_set(kind: &str, n: usize) -> Vec<&'static Print> {
    use std::collections::{HashMap, HashSet};
    let mut sets = HashMap::<&str, Vec<&Print>>::new();
    for p in &db().prints {
        let e = db().edition_of(p);
        if e.kind == kind {
            sets.entry(&e.code).or_default().push(p);
        }
    }
    let set = sets
        .into_iter()
        .filter(|(_, ps)| ps.iter().map(|p| &p.name).collect::<HashSet<_>>().len() >= n)
        .max_by_key(|(code, _)| {
            let e = db().edition(code).unwrap();
            (&e.date, &e.name)
        })
        .unwrap()
        .1;
    let mut used = HashSet::new();
    set.into_iter()
        .filter(|p| !p.is_basic_land() && used.insert(&p.name))
        .take(n)
        .collect()
}
#[test]
fn testPivotEditionIgnoresPromosForCoreExpansionPreferences() {
    let mut cards = distinct_from_set("PROMO", 4);
    cards.extend(distinct_from_set("CORE", 2));
    for pref in [LatestRegular, OriginalRegular, OriginalBlackRegular] {
        let pivot = db()
            .pivot(cards.iter().map(|&p| (p, 1)), pref, pref.latest())
            .unwrap();
        assert!(pivot.regular());
    }
}
#[test]
fn testPivotEditionStillUsesPromosWhenTheDeckHasNothingElse() {
    let cards = distinct_from_set("PROMO", 3);
    let promo = db().edition_of(cards[0]);
    assert_eq!(
        db().pivot(cards.iter().map(|&p| (p, 1)), LatestRegular, true),
        Some(promo)
    );
}
#[test]
fn testGeneratedDeckPoolKeepsThePreferredPrintWhateverTheOrder() {
    for pref in Preference::ALL {
        for name in NAMES {
            let prints: Vec<_> = db().prints_of(name).collect();
            if prints.len() < 2 {
                continue;
            }
            let forward = db().generation_pool(prints.iter().copied(), pref)[name];
            let backward = db().generation_pool(prints.iter().rev().copied(), pref)[name];
            assert_eq!(
                (db().edition_of(forward), &forward.collector),
                (db().edition_of(backward), &backward.collector)
            );
            let best = prints
                .iter()
                .map(|p| db().edition_of(p))
                .min_by(|a, b| pref.compare(a, b))
                .unwrap();
            assert_eq!(
                pref.compare(db().edition_of(forward), best),
                std::cmp::Ordering::Equal
            );
        }
    }
}
#[test]
fn testCardArtLanguageFallsBackToEnglishWhenNotAvailable() {
    let mut cache = forge_native::printing::art_language::ImageLanguages::new(
        forge_native::catalog::forge_home().join("res"),
    );
    for lang in [Some("en"), Some(""), None] {
        assert_eq!(cache.resolve(lang, "lea", "175", "en"), "en");
    }
    assert_eq!(cache.resolve(Some("es"), "lea", "175", "es"), "es");
    assert_eq!(
        cache.resolve(Some("es"), "zzz-no-such-set", "1", "en"),
        "en"
    );
    assert!(!cache.available(Some("zzz-no-such-set"), "1", "es"));
    assert!(!cache.available(None, "1", "es"));
}
