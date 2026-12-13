#[path = "../../examples/commander_pairs/fixture.rs"]
mod fixture;

use forge_native::combo_catalog::{Catalog, PAIR_NUMBER_BASE};
#[test]
fn thePairsAreRead() {
    let entries = Catalog::commander_entries();
    assert!(entries.len() > 1000);
    for e in entries {
        assert_eq!(e.specs.len(), 2);
        assert!(e.number >= PAIR_NUMBER_BASE);
    }
}

#[test]
fn aPairOfTheAiCommanderListIsAssembled() {
    assert!(
        super::FlatMonteCarloComboAssemblyTest::commander_pair_choice(&[
            "Devoted Druid",
            "Melira, Sylvok Outcast"
        ])
        .is_some()
    );
}

#[test]
fn aPairWithASpellIsLeftToTheAisOwnPlay() {
    assert_eq!(
        super::FlatMonteCarloComboAssemblyTest::commander_pair_choice(&[
            "Peer into the Abyss",
            "Bloodletter of Aclazotz"
        ]),
        None
    );
}

#[test]
fn thePairIsPutTogetherWhenBothCardsAreInHand() {
    let stride = std::env::var("FORGE_PAIR_STRIDE")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(50)
        .max(1);
    let fixture = fixture::Fixture::new(super::card_database()).unwrap();
    let failures = fixture::cases(stride)
        .enumerate()
        .filter_map(|(index, pair)| match fixture.run(pair, index as u64 + 42) {
            fixture::ResultOfPair::Passed | fixture::ResultOfPair::Skipped => None,
            fixture::ResultOfPair::Unsupported(error) | fixture::ResultOfPair::Failed(error) => {
                Some(format!("{}: {error}", pair.name))
            }
        })
        .collect::<Vec<_>>();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
