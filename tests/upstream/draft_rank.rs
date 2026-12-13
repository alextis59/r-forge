use forge_native::{
    catalog::Catalog,
    deck_hints::HintIndex,
    draft_rank::{DraftCard, Ranker, Rankings},
    token::TokenDb,
};
#[test]
fn testRank() {
    let db = Catalog::installed().unwrap();
    let normal = Rankings::installed().unwrap();
    let hints = HintIndex::new(
        include_str!("../../resources/lists/TypeLists.txt"),
        Some(TokenDb::shared().unwrap()),
    );
    let ranker = Ranker {
        normal,
        custom: None,
        hints: &hints,
        flat_mc_allowlist: false,
    };
    let cards = [
        "Makindi Patrol",
        "Hero of Goma Fada",
        "Altar's Reap",
        "Plains",
    ]
    .iter()
    .map(|n| DraftCard::read(db.get(n).unwrap(), "BFZ").unwrap())
    .collect::<Vec<_>>();
    let start = std::time::Instant::now();
    let order = ranker
        .rank_deck(&cards)
        .into_iter()
        .map(|(i, _)| cards[i].rules.name)
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            "Hero of Goma Fada",
            "Makindi Patrol",
            "Altar's Reap",
            "Plains"
        ]
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
}
