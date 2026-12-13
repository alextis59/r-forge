use forge_native::{
    catalog::Catalog,
    deck::{
        Printed,
        generation::{Options, generate},
    },
    mana::Color::{Black, Blue, White},
    printing::PrintDb,
};
use std::{collections::BTreeMap, sync::OnceLock};

fn database() -> (&'static Catalog, &'static PrintDb) {
    static DB: OnceLock<(Catalog, PrintDb)> = OnceLock::new();
    let (cards, prints) = DB.get_or_init(|| {
        let cards = Catalog::installed().unwrap();
        let prints = PrintDb::installed(&cards).unwrap();
        (cards, prints)
    });
    (cards, prints)
}

#[test]
fn constructed_profiles_produce_sixty_cards() {
    let (catalog, prints) = database();
    for (slots, palette) in [
        (2, &[Some(White), Some(Blue)][..]),
        (3, &[Some(White), Some(Blue), Some(Black)][..]),
        (5, &[None; 5][..]),
    ] {
        let deck = generate(catalog, prints, Options::new(palette, 60, 117), |_| true).unwrap();
        let mut counts = BTreeMap::new();
        for card in &deck.main {
            if !card.print.is_basic_land() {
                *counts.entry(card.print.name.as_str()).or_insert(0) += 1;
            }
        }
        assert_eq!(deck.main.len(), 60, "{slots} colors");
        assert!(counts.values().all(|&n| n <= 4));
        println!(
            "TRACE deck-generation|constructed|{slots}|{}",
            deck.main.len()
        );
    }
}

#[test]
fn filtered_pool_keeps_the_curve_color_demand_printings_and_dual_lands() {
    let (catalog, prints) = database();
    let names = [
        "Wall of Omens",
        "Aven Fisher",
        "Air Elemental",
        "Raise the Alarm",
        "Concentrate",
        "Opportunity",
        "Llanowar Elves",
        "Sol Ring",
        "Tranquil Cove",
    ];
    for size in [12, 16] {
        let mut options = Options::new(&[Some(White), Some(Blue)], size, 117);
        options.use_artifacts = false;
        let deck = generate(catalog, prints, options, |p| {
            names.contains(&p.name.as_str())
        })
        .unwrap();
        let mut counts = BTreeMap::new();
        let mut lands = 0;
        for paper in &deck.main {
            let name = paper.print.name.as_str();
            *counts.entry(name).or_insert(0) += 1;
            let rules = Printed::read(catalog.get(name).unwrap()).unwrap();
            lands += usize::from(rules.has_type("Land"));
        }
        assert_eq!(deck.main.len(), size);
        assert!(!counts.contains_key("Llanowar Elves"));
        assert!(!counts.contains_key("Sol Ring"));
        if size == 12 {
            assert_eq!(
                counts,
                BTreeMap::from([
                    ("Air Elemental", 1),
                    ("Aven Fisher", 2),
                    ("Concentrate", 1),
                    ("Island", 3),
                    ("Plains", 2),
                    ("Raise the Alarm", 1),
                    ("Wall of Omens", 2),
                ])
            );
            let cards = counts
                .iter()
                .map(|(name, count)| format!("{name}={count}"))
                .collect::<Vec<_>>()
                .join(",");
            println!("TRACE deck-generation|curve|{}|{cards}", deck.main.len());
            let printings: BTreeMap<_, _> = deck
                .main
                .iter()
                .map(|paper| {
                    (
                        paper.print.name.as_str(),
                        format!("{}/{}", paper.edition.code, paper.print.collector),
                    )
                })
                .collect();
            let printings = printings
                .iter()
                .map(|(name, printing)| format!("{name}={printing}"))
                .collect::<Vec<_>>()
                .join(", ");
            println!("TRACE deck-generation|printings|{{{printings}}}");
        } else {
            assert_eq!(lands, 7);
            assert_eq!(counts["Tranquil Cove"], 1);
            println!(
                "TRACE deck-generation|dual|{}|{lands}|{}|{}|{}",
                deck.main.len(),
                counts["Tranquil Cove"],
                counts.contains_key("Llanowar Elves"),
                counts.contains_key("Sol Ring")
            );
        }
    }
}

#[test]
fn singleton_respects_ai_hints_and_stops_when_the_pool_runs_out() {
    let (catalog, prints) = database();
    for (ai, expected_reward) in [(false, 1), (true, 0)] {
        let mut options = Options::new(&[Some(White), Some(Blue)], 12, 117);
        options.singleton = true;
        options.for_ai = ai;
        let deck = generate(catalog, prints, options, |p| {
            matches!(p.name.as_str(), "Wall of Omens" | "Acolyte's Reward")
        })
        .unwrap();
        let quantity = |name| {
            deck.main
                .iter()
                .filter(|paper| paper.print.name == name)
                .count()
        };
        let plains = quantity("Plains");
        let reward = quantity("Acolyte's Reward");
        let wall = quantity("Wall of Omens");
        assert_eq!(
            (deck.main.len(), plains, reward, wall),
            (6 + expected_reward, 5, expected_reward, 1)
        );
        println!(
            "TRACE deck-generation|singleton|{ai}|{}|{plains}|{reward}|{wall}",
            deck.main.len()
        );
    }
}
