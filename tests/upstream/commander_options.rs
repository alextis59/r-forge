use forge_native::deck::{DeckList, Kind, Printed};
macro_rules! card {
    ($name:literal) => {
        Printed::read(include_str!(concat!(
            "../../fixtures/cards/",
            $name,
            ".txt"
        )))
        .unwrap()
    };
}
fn abzan() -> DeckList<Printed<'static>> {
    let mut d = DeckList::new(
        "Abzan test",
        vec![
            card!("anafenza_the_foremost"),
            card!("azusa_lost_but_seeking"),
            card!("tymna_the_weaver"),
            card!("ikra_shidiqi_the_usurper"),
            card!("raised_by_giants"),
            card!("llanowar_elves"),
            card!("swords_to_plowshares"),
            card!("doom_blade"),
        ],
    );
    d.main.extend([card!("forest"); 3]);
    d.commanders.push(card!("ghave_guru_of_spores"));
    d
}
fn names(d: &DeckList<Printed<'_>>) -> Vec<String> {
    d.options()
        .iter()
        .map(|o| {
            format!(
                "{}:{:?}",
                o.cards
                    .iter()
                    .map(|c| c.name)
                    .collect::<Vec<_>>()
                    .join(" + "),
                o.kind
            )
        })
        .collect()
}
#[test]
fn optionsListDefaultThenSuggestedThenOthers() {
    let mut deck = abzan();
    for name in [
        "Sol Ring",
        "Azusa, Lost but Seeking",
        "Anafenza, the Foremost",
    ] {
        deck.add_alternate(name);
    }
    assert_eq!(
        names(&deck),
        [
            "Ghave, Guru of Spores:Default",
            "Anafenza, the Foremost:Suggested",
            "Ikra Shidiqi, the Usurper:Other",
            "Tymna the Weaver:Other"
        ]
    );
}
#[test]
fn partnerThatCannotLeadAloneOffersItsPartner() {
    let deck = abzan();
    let tymna = card!("tymna_the_weaver");
    let ana = card!("anafenza_the_foremost");
    assert!(!deck.can_lead_alone(tymna));
    assert!(deck.can_lead_alone(ana));
    assert_eq!(
        deck.partners_for(tymna),
        [card!("ikra_shidiqi_the_usurper")]
    );
    assert!(deck.partners_for(ana).is_empty());
}
#[test]
fn withCommandersSwapsCardsWithoutChangingTheBaseDeck() {
    let base = abzan();
    let ghave = card!("ghave_guru_of_spores");
    let ana = card!("anafenza_the_foremost");
    let d = base.with_commanders(&[ana]).unwrap();
    assert_eq!(d.name, base.name);
    assert_eq!(d.commanders, [ana]);
    assert_eq!(d.main.len(), base.main.len());
    assert!(d.main.contains(&ghave));
    assert!(!d.main.contains(&ana));
    assert_eq!(base.commanders, [ghave]);
    assert!(base.main.contains(&ana));
    let pair = d
        .with_commanders(&[card!("tymna_the_weaver"), card!("ikra_shidiqi_the_usurper")])
        .unwrap();
    assert_eq!(pair.commanders.len(), 2);
    assert_eq!(pair.main.len() + 1, base.main.len());
    assert!(pair.main.contains(&ghave) && pair.main.contains(&ana));
    assert_eq!(pair.commander_problem(), None);
}
#[test]
fn defaultPartnerPairIsOneOptionAndEachHalfCanTakeAnotherPartner() {
    let tymna = card!("tymna_the_weaver");
    let ikra = card!("ikra_shidiqi_the_usurper");
    let reyhan = card!("reyhan_last_of_the_abzan");
    let mut deck = abzan().with_commanders(&[tymna, ikra]).unwrap();
    deck.main.push(reyhan);
    let opts = deck.options();
    assert_eq!(opts[0].kind, Kind::Default);
    assert_eq!(opts[0].cards.len(), 2);
    assert_eq!(
        names(&deck)[1..],
        [
            "Ikra Shidiqi, the Usurper:Other",
            "Tymna the Weaver:Other",
            "Anafenza, the Foremost:Other",
            "Ghave, Guru of Spores:Other",
            "Reyhan, Last of the Abzan:Other"
        ]
    );
    assert_eq!(deck.partners_for(tymna), [ikra, reyhan]);
}
#[test]
fn commanderConformanceReportsOffColorCards() {
    let deck = abzan()
        .with_commanders(&[card!("azusa_lost_but_seeking")])
        .unwrap();
    let problem = deck.commander_problem().unwrap();
    assert!(
        problem.starts_with(
            "contains one or more cards that do not match the commanders color identity"
        )
    );
    assert_eq!(deck.conformance_problem(), Some(problem));
}
#[test]
fn altCommandersSurviveSavingAndLoading() {
    let mut deck = abzan();
    deck.add_alternate("Anafenza, the Foremost");
    deck.add_alternate("Tymna the Weaver");
    let file = std::env::temp_dir().join(format!("magic-world-options-{}.dck", std::process::id()));
    std::fs::write(&file, deck.to_dck(|c| c.name)).unwrap();
    let source = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    let loaded = DeckList::parse(&source, |n| {
        deck.main
            .iter()
            .chain(&deck.commanders)
            .find(|c| c.name == n)
            .copied()
            .ok_or_else(|| n.to_string())
    })
    .unwrap();
    assert_eq!(
        loaded.alt_commanders,
        ["Anafenza, the Foremost", "Tymna the Weaver"]
    );
    assert_eq!(loaded.clone().alt_commanders, loaded.alt_commanders);
}
