use forge_native::{
    deck_hints::HintIndex,
    draft_rank::{DraftCard, Ranker, Rankings},
};

#[test]
fn custom_rankings_normalize_names_and_fall_back_to_published_ranks() {
    let standard = Rankings::from_text(
        "// set\n#1|Café|C|SET\n#2|Łuna|U|SET\n#4|Fire Ice|R|SET\n\n#9|Invisible|R|SET",
    )
    .unwrap();
    assert_eq!(standard.relative("Cafe", "SET"), Some(0.25));
    assert_eq!(standard.relative("Łuna", "SET"), Some(0.5));
    assert_eq!(standard.relative("Fire // Ice", "SET"), Some(1.0));
    assert_eq!(standard.relative("Invisible", "SET"), None);
    let custom = Rankings::from_text("#2|Café|C|CUSTOM\n#8|Guest|C|CUSTOM").unwrap();
    let hints = HintIndex::new("", None);
    let ranker = Ranker {
        normal: &standard,
        custom: Some(&custom),
        hints: &hints,
        flat_mc_allowlist: false,
    };
    let cafe = DraftCard::read("Name:Café\nTypes:Creature Human\nManaCost:W", "SET").unwrap();
    assert_eq!(ranker.raw(&cafe), 87.5);
    let mut luna = DraftCard::read("Name:Łuna\nTypes:Creature Human\nManaCost:B", "SET").unwrap();
    assert_eq!(ranker.raw(&luna), 25.0);
    luna.custom = true;
    assert_eq!(ranker.raw(&luna), 50.0);
    let split=DraftCard::read("Name:Fire\nAlternateMode:Split\nTypes:Instant\nManaCost:1 R\nALTERNATE\nName:Ice\nTypes:Instant\nManaCost:1 U","SET").unwrap();
    assert_eq!(ranker.raw(&split), 0.);
}

#[test]
fn pack_color_penalties_and_hint_scores_preserve_stable_ties() {
    let standard = Rankings::from_text("#1|A|C|S\n#1|B|C|S\n#1|C|C|S").unwrap();
    let hints = HintIndex::new(include_str!("../resources/lists/TypeLists.txt"), None);
    let ranker = Ranker {
        normal: &standard,
        custom: None,
        hints: &hints,
        flat_mc_allowlist: false,
    };
    let pack = [
        "Name:A\nTypes:Creature Goblin\nManaCost:R",
        "Name:B\nTypes:Creature Elf\nManaCost:G",
        "Name:C\nTypes:Creature Goblin\nManaCost:R",
    ]
    .iter()
    .map(|s| DraftCard::read(s, "S").unwrap())
    .collect::<Vec<_>>();
    let pool = [DraftCard::read(
        "Name:Lieutenant\nTypes:Creature Goblin\nManaCost:R\nDeckHints:Type$Goblin",
        "S",
    )
    .unwrap()];
    assert_eq!(
        ranker.rank_pack(&pack, &pool, 16, false).unwrap(),
        [(1, 0.0), (0, -47.0), (2, -47.0)]
    );
    assert_eq!(
        ranker.rank_pack(&pack, &pool, 16, true).unwrap(),
        [(0, 3.0), (2, 3.0), (1, 0.0)]
    );
}

#[test]
fn drafting_deal_broker_enables_one_trade_and_copies_draft_notes_with_the_printings() {
    use forge_native::{
        catalog::Catalog,
        limited_player::LimitedPlayer,
        recognizer::Section::{Main, Sideboard},
    };
    let catalog = Catalog::installed().unwrap();
    let mut players = [
        LimitedPlayer::default(),
        LimitedPlayer::default(),
        LimitedPlayer::default(),
    ];
    players[0].draft_card(
        "Deal Broker",
        catalog.get("Deal Broker").unwrap(),
        Sideboard,
    );
    for (seat, name) in ["Shivan Dragon", "Grizzly Bears", "Grizzly Bears"]
        .into_iter()
        .enumerate()
    {
        players[seat].draft_card(name, catalog.get(name).unwrap(), Main);
    }
    players[0]
        .notes
        .insert("Shivan Dragon".into(), vec!["red".into()]);
    players[2]
        .notes
        .insert("Grizzly Bears".into(), vec!["green".into()]);
    assert_eq!(players[0].brokers, 1);
    LimitedPlayer::activate_brokers(
        &mut players,
        0,
        |seat, shown, cards| {
            assert_eq!(shown.copied(), (seat != 0).then_some("Shivan Dragon"));
            cards.iter().position(|&&c| {
                c == if seat == 0 {
                    "Shivan Dragon"
                } else {
                    "Grizzly Bears"
                }
            })
        },
        |given, offers| {
            assert_eq!(*given, "Shivan Dragon");
            assert_eq!(offers, [(2, "Grizzly Bears")]);
            Some(0)
        },
    )
    .unwrap();
    assert_eq!(players[0].brokers, 0);
    assert_eq!(
        players[0].sections[&Sideboard],
        ["Deal Broker", "Grizzly Bears"]
    );
    assert_eq!(players[1].sections[&Main], ["Grizzly Bears"]);
    assert_eq!(players[2].sections[&Sideboard], ["Shivan Dragon"]);
    assert_eq!(players[0].notes["Grizzly Bears"], ["green"]);
    assert_eq!(players[2].notes["Shivan Dragon"], ["red"]);
}
