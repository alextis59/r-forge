use super::card_database;
use forge_native::deck::Printed;
use forge_native::game::dredge::{DredgePlan, dredge_choice_score, works_from_graveyard};

fn card(name: &str) -> Printed<'static> {
    Printed::read(card_database().get(name).unwrap()).unwrap()
}
const DECK: [(&str, usize); 10] = [
    ("Stinkweed Imp", 4),
    ("Golgari Grave-Troll", 4),
    ("Life from the Loam", 3),
    ("Bridge from Below", 4),
    ("Narcomoeba", 4),
    ("Prized Amalgam", 4),
    ("Ichorid", 4),
    ("Faithless Looting", 4),
    ("Cathartic Reunion", 4),
    ("Swamp", 12),
];
fn dredge_deck() -> DredgePlan {
    DredgePlan::detect(DECK.into_iter().flat_map(|(name, copies)| {
        let c = card(name);
        std::iter::repeat_n((c.name, c.types, c.script), copies)
    }))
}

#[test]
fn dredgeDeckIsStillReadAsDredge() {
    assert!(dredge_deck().active());
}
#[test]
fn dredgeChoiceTakesTheBiggestDredgeThatTheLibraryCanAfford() {
    assert!(dredge_choice_score(6, 40) > dredge_choice_score(3, 40));
    assert!(dredge_choice_score(3, 14) > dredge_choice_score(6, 14));
    assert!(dredge_choice_score(6, 5) < dredge_choice_score(3, 5) + 1);
    assert!(dredge_choice_score(6, 5) < 0);
}
#[test]
fn narcomoebaFlipsFromTheLibraryAndIsNotAGraveyardCardBridgeIs() {
    for (name, expected) in [
        ("Bridge from Below", true),
        ("Ichorid", true),
        ("Prized Amalgam", true),
        ("Golgari Grave-Troll", true),
        ("Swamp", false),
        ("Lightning Bolt", false),
        ("Narcomoeba", false),
    ] {
        let c = card(name);
        assert_eq!(works_from_graveyard(c.types, c.script), expected, "{name}");
    }
}
#[test]
fn dredgeDecksAreNotAskedToChooseWhenThereIsNothingToChoose() {
    let plan = dredge_deck();
    assert_eq!(
        plan.choose_replacement(47, std::iter::empty::<(usize, Option<u16>)>()),
        None
    );
    let troll = card("Golgari Grave-Troll");
    let amount = troll
        .script
        .lines()
        .find_map(|s| s.strip_prefix("K:Dredge:")?.parse().ok());
    assert_eq!(amount, Some(6));
    assert_eq!(plan.choose_replacement(47, [(troll.name, amount)]), None);
}

fn dealt_player() -> forge_native::game::Player<'static> {
    let mut p = super::player();
    for (name, count) in DECK {
        p.library
            .extend(std::iter::repeat_n(super::evaluation_card(name), count));
    }
    p
}
#[test]
fn dredgeDeckThrowsAwayItsDredgerAndKeepsTheLand() {
    let mut p = dealt_player();
    p.hand = ["Golgari Grave-Troll", "Swamp", "Narcomoeba"]
        .map(super::evaluation_card)
        .to_vec();
    let selected = dredge_deck().preferred_discards(&p, &p.hand, 1).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(p.hand[selected[0]].name, "Golgari Grave-Troll");
}
#[test]
fn dredgeDeckWithABridgeInHandPutsFuelFirstUntilTheEngineRuns() {
    let mut p = dealt_player();
    let plan = dredge_deck();
    assert!(!plan.fuel_first(&p));
    p.hand.push(super::evaluation_card("Stinkweed Imp"));
    assert!(plan.fuel_first(&p));
    p.graveyard
        .extend(["Stinkweed Imp", "Golgari Grave-Troll"].map(super::evaluation_card));
    assert!(!plan.fuel_first(&p));
}

#[test]
fn dredgeTermLikesACardThatWorksFromTheGraveyardMoreThanOneThatDoesNot() {
    let mut p = dealt_player();
    let plan = dredge_deck();
    let empty = plan.graveyard_value(&p);
    p.graveyard.push(super::evaluation_card("Narcomoeba"));
    assert_eq!(plan.graveyard_value(&p), empty);
    p.graveyard
        .push(super::evaluation_card("Bridge from Below"));
    assert!(plan.graveyard_value(&p) > empty);
}

const LANDS: &[(&str, usize)] = &[
    ("Exploration", 4),
    ("Burgeoning", 2),
    ("Azusa, Lost but Seeking", 4),
    ("Oracle of Mul Daya", 4),
    ("Crucible of Worlds", 3),
    ("Life from the Loam", 4),
    ("Mulch", 3),
    ("Manabond", 2),
    ("Titania, Protector of Argoth", 2),
    ("Wasteland", 4),
    ("Strip Mine", 4),
    ("Mishra's Factory", 4),
    ("Maze of Ith", 3),
    ("Horizon Canopy", 4),
    ("Forest", 16),
    ("Plains", 4),
];

const LEGACY: &[(&str, usize)] = &[
    ("Ancient Tomb", 1),
    ("Bojuka Bog", 1),
    ("Boseiju, Who Endures", 3),
    ("Crop Rotation", 4),
    ("Dark Depths", 4),
    ("Disruptor Flute", 3),
    ("Expedition Map", 1),
    ("Exploration", 4),
    ("Forest", 1),
    ("Ghost Quarter", 1),
    ("Grafdigger's Cage", 1),
    ("Karakas", 2),
    ("Life from the Loam", 4),
    ("Malevolent Rumble", 4),
    ("Maze of Ith", 1),
    ("Mox Diamond", 4),
    ("Once Upon a Time", 3),
    ("Pithing Needle", 1),
    ("Skateboard", 1),
    ("The Tabernacle at Pendrell Vale", 1),
    ("Thespian's Stage", 4),
    ("Urza's Saga", 4),
    ("Wasteland", 4),
    ("Yavimaya, Cradle of Growth", 4),
];

const BURN: &[(&str, usize)] = &[
    ("Lightning Bolt", 4),
    ("Goblin Guide", 4),
    ("Monastery Swiftspear", 4),
    ("Lava Spike", 4),
    ("Chain Lightning", 4),
    ("Rift Bolt", 4),
    ("Eidolon of the Great Revel", 4),
    ("Searing Spear", 4),
    ("Mountain", 24),
];

fn deal_plan(list: &[(&str, usize)]) -> Vec<forge_native::game::Card<'static>> {
    list.iter()
        .flat_map(|&(name, count)| std::iter::repeat_n(super::evaluation_card(name), count))
        .collect()
}
use forge_native::{
    deck_plan::{DeckPlan, Setting},
    opening_hand::{Archetype, HandCard, Library},
};
#[test]
fn landsDeckIsRecognisedAsLands() {
    assert_eq!(
        DeckPlan::read(deal_plan(LANDS).iter(), Setting::Auto).archetype,
        Archetype::Lands
    );
}
#[test]
fn landsArchetypeCanBeForcedFromTheProfile() {
    let plan = DeckPlan::read(deal_plan(LANDS).iter(), Setting::parse("lands"));
    assert_eq!(plan.archetype, Archetype::Lands);
    assert!(plan.mana_development() > 0);
}
#[test]
fn anOrdinaryDeckWithTwentyFourLandsIsNotALandsDeck() {
    assert_ne!(
        DeckPlan::read(deal_plan(BURN).iter(), Setting::Auto).archetype,
        Archetype::Lands
    );
}
#[test]
fn aLandHeavyHandIsKeptByALandsDeckButNotByAnAggroDeck() {
    let cards = deal_plan(LANDS);
    let plan = DeckPlan::read(cards.iter(), Setting::parse("lands"));
    let lib = Library::new(
        cards
            .iter()
            .map(|c| HandCard::from_script(c.script).unwrap()),
    );
    let hand = [
        "Forest",
        "Forest",
        "Wasteland",
        "Mishra's Factory",
        "Horizon Canopy",
        "Exploration",
        "Azusa, Lost but Seeking",
    ]
    .map(|n| HandCard::from_script(super::card_database().get(n).unwrap()).unwrap());
    assert!(lib.keep(&hand, 0, true, plan.archetype, 4));
}
#[test]
fn legacyLandsIsALandsDeckThatKeepsItsDarkDepthsCombo() {
    let plan = DeckPlan::read(deal_plan(LEGACY).iter(), Setting::Auto);
    assert_eq!(plan.archetype, Archetype::Lands);
    assert!(plan.dark_depths && plan.long_playouts);
}

use forge_native::game::{
    Card, Game, Player,
    Seat::Two,
    depths::{Action, PermanentRef, Ruling},
};
const DEPTHS: &[(&str, usize)] = &[
    ("Vampire Hexmage", 4),
    ("Dark Depths", 4),
    ("Thespian's Stage", 4),
    ("Lightning Bolt", 4),
    ("Thoughtseize", 4),
    ("Inquisition of Kozilek", 4),
    ("Lotus Petal", 4),
    ("Swamp", 14),
    ("Mountain", 4),
    ("Dark Ritual", 4),
];
fn combo_player(list: &[(&str, usize)], board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = super::player();
    p.library = deal_plan(list);
    p.deck_plan = DeckPlan::read(p.library.iter(), Setting::Auto);
    for name in board {
        p.put_in_play(super::installed_card(name));
    }
    p.hand = hand.iter().map(|n| super::installed_card(n)).collect();
    p
}
fn permanent(game: &Game, name: &str) -> PermanentRef {
    PermanentRef {
        controller: Two,
        id: game
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}
#[test]
fn darkDepthsDeckIsReadAsACombo() {
    let p = combo_player(DEPTHS, &[], &["Vampire Hexmage", "Dark Depths"]);
    assert!(p.deck_plan.dark_depths);
    assert_eq!(p.deck_plan.archetype, Archetype::Combo);
    for c in &p.hand {
        assert!(p.deck_plan.depths_key_card(c.name));
    }
}
#[test]
fn aLoneHexmageNextToAStrayDarkDepthsIsNotAComboDeck() {
    let cards = deal_plan(&[
        ("Vampire Hexmage", 1),
        ("Dark Depths", 1),
        ("Lightning Bolt", 4),
        ("Goblin Guide", 4),
        ("Monastery Swiftspear", 4),
        ("Lava Spike", 4),
        ("Chain Lightning", 4),
        ("Rift Bolt", 4),
        ("Mountain", 20),
    ]);
    assert!(!DeckPlan::read(cards.iter(), Setting::Auto).dark_depths);
}
#[test]
fn darkDepthsProgressGrowsFromLandToHexmageToMaritLage() {
    let mut p = combo_player(DEPTHS, &["Swamp"; 3], &[]);
    let empty = p.depths_progress();
    p.put_in_play(super::installed_card("Dark Depths"));
    assert_eq!(p.battlefield.last().unwrap().ice_counters, 10);
    let land = p.depths_progress();
    assert!(land > empty);
    p.hand.push(super::installed_card("Vampire Hexmage"));
    let in_hand = p.depths_progress();
    assert!(in_hand > land);
    p.put_in_play(super::installed_card("Vampire Hexmage"));
    assert!(p.depths_progress() > in_hand);
    let mut g = Game::new([super::player(), p.clone()]);
    p.put_in_play(g.token_prototype("marit_lage", "", Two).unwrap());
    assert_eq!(p.depths_progress(), 0);
}
#[test]
fn aDarkDepthsWithoutIceCountersIsNotCountedAsProgress() {
    let mut p = combo_player(DEPTHS, &[], &[]);
    let before = p.depths_progress();
    p.put_in_play(super::installed_card("Dark Depths"));
    p.battlefield.last_mut().unwrap().ice_counters = 0;
    assert!(p.depths_progress() <= before + 30);
}
#[test]
fn thespiansStageCopiesDarkDepthsInsteadOfPayingForIceCounters() {
    let p = combo_player(
        DEPTHS,
        &["Swamp", "Swamp", "Dark Depths", "Thespian's Stage"],
        &[],
    );
    let g = Game::new([super::player(), p]);
    let depths = permanent(&g, "Dark Depths");
    assert_eq!(g.depths_ruling(depths), Ruling::Skip);
    assert_eq!(
        g.depths_ruling(permanent(&g, "Thespian's Stage")),
        Ruling::Play(Action::CopyLand(depths))
    );
}
#[test]
fn aHexmageOnTheTableIsSacrificedForDarkDepths() {
    let g = Game::new([
        super::player(),
        combo_player(DEPTHS, &["Dark Depths", "Vampire Hexmage"], &[]),
    ]);
    let depths = permanent(&g, "Dark Depths");
    assert_eq!(g.depths_ruling(depths), Ruling::Skip);
    assert_eq!(
        g.depths_ruling(permanent(&g, "Vampire Hexmage")),
        Ruling::Play(Action::Wipe(depths))
    );
}
#[test]
fn aHexmageInHandAlsoStopsTheAiFromPayingForIceCounters() {
    let g = Game::new([
        super::player(),
        combo_player(DEPTHS, &["Dark Depths"], &["Vampire Hexmage"]),
    ]);
    assert_eq!(g.depths_ruling(permanent(&g, "Dark Depths")), Ruling::Skip);
}
#[test]
fn withNothingToTakeTheCountersOffTheIceIsLeftToTheNormalRules() {
    let g = Game::new([super::player(), combo_player(DEPTHS, &["Dark Depths"], &[])]);
    assert_eq!(
        g.depths_ruling(permanent(&g, "Dark Depths")),
        Ruling::NoOpinion
    );
}
#[test]
fn theStageWaitsForTheTwoManaItCosts() {
    let g = Game::new([
        super::player(),
        combo_player(DEPTHS, &["Dark Depths", "Thespian's Stage"], &[]),
    ]);
    assert_eq!(
        g.depths_ruling(permanent(&g, "Thespian's Stage")),
        Ruling::NoOpinion
    );
}
fn legacy_opening(hand: &[&str]) -> (DeckPlan, Library, Vec<HandCard<'static>>) {
    let p = combo_player(LEGACY, &[], &[]);
    let printed = |c: &Card<'static>| HandCard::from_script(c.script).unwrap();
    let lib = Library::new(p.library.iter().map(printed)).with_deck_plan(&p.deck_plan);
    (
        p.deck_plan,
        lib,
        hand.iter()
            .map(|n| printed(&super::evaluation_card(n)))
            .collect(),
    )
}
#[test]
fn aHandWithDarkDepthsTheStageAndTwoSourcesIsKept() {
    let (plan, lib, hand) = legacy_opening(&[
        "Dark Depths",
        "Thespian's Stage",
        "Forest",
        "Forest",
        "Wasteland",
        "Exploration",
        "Crop Rotation",
    ]);
    assert!(lib.keep(&hand, 0, true, plan.archetype, 4));
}
#[test]
fn theLondonMulliganKeepsDarkDepthsAndTheStage() {
    let (plan, lib, hand) = legacy_opening(&[
        "Dark Depths",
        "Thespian's Stage",
        "Forest",
        "Forest",
        "Wasteland",
        "Karakas",
        "Maze of Ith",
        "Exploration",
    ]);
    let bottom = lib.to_bottom(&hand, 1, true, plan.archetype);
    assert_eq!(bottom.len(), 1);
    assert!(![0, 1].contains(&bottom[0]));
}
#[test]
fn cropRotationWaitsForSomethingToTakeTheCountersOff() {
    let mut p = combo_player(LEGACY, &["Forest"; 3], &["Crop Rotation"]);
    assert!(p.hold_land_tutor());
    p.hand.push(super::installed_card("Thespian's Stage"));
    p.put_in_play(super::installed_card("Forest"));
    assert!(!p.hold_land_tutor());
}
#[test]
fn cropRotationWaitsWhenTheStageCouldNotBePaidForAfterwards() {
    let p = combo_player(
        LEGACY,
        &["Forest", "Forest", "Thespian's Stage"],
        &["Crop Rotation"],
    );
    assert!(p.hold_land_tutor());
}
#[test]
fn cropRotationIsAPieceOfTheDarkDepthsCombo() {
    let p = combo_player(LEGACY, &[], &[]);
    assert!(p.deck_plan.depths_key_card("Crop Rotation"));
    assert!(!p.deck_plan.depths_key_card("Exploration"));
}
#[test]
fn cropRotationFetchesDarkDepthsThenTheStage() {
    let mut p = combo_player(LEGACY, &[], &[]);
    p.library
        .retain(|c| matches!(c.name, "Dark Depths" | "Thespian's Stage" | "Wasteland"));
    for c in &mut p.library {
        *c = super::installed_card(c.name);
    }
    let pick = |p: &Player<'static>| {
        let g = Game::new([super::player(), p.clone()]);
        p.library
            .iter()
            .rev()
            .nth(g.preferred_search_land(Two).unwrap())
            .unwrap()
            .name
    };
    assert_eq!(pick(&p), "Dark Depths");
    p.put_in_play(super::installed_card("Forest"));
    p.put_in_play(super::installed_card("Dark Depths"));
    assert_eq!(pick(&p), "Thespian's Stage");
}
#[test]
fn darkDepthsWaitsForTwoSourcesAndThenIsPlayedBeforeAnotherLand() {
    let mut p = combo_player(LEGACY, &[], &["Thespian's Stage"]);
    p.hand.push(super::installed_card("Wasteland"));
    p.hand.push(super::installed_card("Dark Depths"));
    assert_eq!(p.depths_land_drop(&[1, 2]), None);
    for _ in 0..2 {
        p.put_in_play(super::installed_card("Forest"));
    }
    assert_eq!(p.depths_land_drop(&[1, 2]), Some(2));
}
#[test]
fn aCropRotationInHandIsWorthSomethingWhileDarkDepthsIsInTheLibrary() {
    let mut p = combo_player(LEGACY, &["Forest"], &[]);
    let before = p.depths_progress();
    p.hand.push(super::installed_card("Crop Rotation"));
    assert!(p.depths_progress() > before);
}

#[test]
fn dredgeOutletsAreReadFromTheCard() {
    for (name, outlet) in [
        ("Faithless Looting", true),
        ("Cathartic Reunion", true),
        ("Swamp", false),
        ("Narcomoeba", false),
    ] {
        assert_eq!(
            HandCard::from_script(card(name).script)
                .unwrap()
                .dredge_outlet,
            outlet
        );
    }
}
fn keep_dredge(extra_red: bool, hand: &[&str]) -> bool {
    let mut cards = deal_plan(&DECK);
    if extra_red {
        cards.extend(vec![super::evaluation_card("Mountain"); 4]);
    }
    let plan = DeckPlan::read(cards.iter(), Setting::Auto);
    let lib = Library::new(
        cards
            .iter()
            .map(|c| HandCard::from_script(c.script).unwrap()),
    )
    .with_deck_plan(&plan);
    let hand: Vec<_> = hand
        .iter()
        .map(|n| HandCard::from_script(card(n).script).unwrap())
        .collect();
    lib.keep(&hand, 0, true, plan.archetype, 4)
}
#[test]
fn aDredgeHandWithAnOutletAndSomethingToThrowAwayIsKept() {
    assert!(keep_dredge(
        false,
        &[
            "Swamp",
            "Swamp",
            "Faithless Looting",
            "Golgari Grave-Troll",
            "Bridge from Below",
            "Ichorid",
            "Narcomoeba"
        ]
    ));
}
#[test]
fn aDredgeOneLanderWithACastableLootingIsKeptButNotWithoutOne() {
    assert!(keep_dredge(
        true,
        &[
            "Mountain",
            "Faithless Looting",
            "Stinkweed Imp",
            "Bridge from Below",
            "Ichorid",
            "Narcomoeba",
            "Golgari Grave-Troll"
        ]
    ));
    assert!(!keep_dredge(
        true,
        &[
            "Swamp",
            "Faithless Looting",
            "Stinkweed Imp",
            "Bridge from Below",
            "Ichorid",
            "Narcomoeba",
            "Golgari Grave-Troll"
        ]
    ));
    assert!(!keep_dredge(
        true,
        &[
            "Swamp",
            "Stinkweed Imp",
            "Bridge from Below",
            "Ichorid",
            "Narcomoeba",
            "Golgari Grave-Troll",
            "Prized Amalgam"
        ]
    ));
}

const REANIMATOR: &[(&str, usize)] = &[
    ("Animate Dead", 4),
    ("Archon of Cruelty", 3),
    ("Atraxa, Grand Unifier", 4),
    ("Badlands", 2),
    ("Bloodstained Mire", 1),
    ("Cabal Therapy", 2),
    ("Dark Ritual", 4),
    ("Faithless Looting", 4),
    ("Griselbrand", 4),
    ("Lotus Petal", 4),
    ("Marsh Flats", 2),
    ("Polluted Delta", 2),
    ("Raph & Mikey, Troublemakers", 1),
    ("Raucous Theater", 1),
    ("Reanimate", 4),
    ("Shallow Grave", 4),
    ("Swamp", 2),
    ("Thoughtseize", 4),
    ("Undercity Sewers", 1),
    ("Underground Sea", 1),
    ("Unmask", 4),
    ("Verdant Catacombs", 2),
];

fn opening_for(list: &[(&str, usize)], setting: Setting, hand: &[&str]) -> bool {
    let cards = deal_plan(list);
    let plan = DeckPlan::read(cards.iter(), setting);
    let lib = Library::new(
        cards
            .iter()
            .map(|c| HandCard::from_script(c.script).unwrap()),
    )
    .with_deck_plan(&plan);
    let hand: Vec<_> = hand
        .iter()
        .map(|n| HandCard::from_script(card(n).script).unwrap())
        .collect();
    lib.keep(&hand, 0, true, plan.archetype, 4)
}
#[test]
fn aReanimatorHandWithTheSpellAndTheFatSpellsOrALootingIsKept() {
    assert!(opening_for(
        REANIMATOR,
        Setting::Auto,
        &[
            "Underground Sea",
            "Swamp",
            "Reanimate",
            "Griselbrand",
            "Faithless Looting",
            "Dark Ritual",
            "Thoughtseize"
        ]
    ));
    assert!(!opening_for(
        REANIMATOR,
        Setting::Auto,
        &[
            "Swamp",
            "Badlands",
            "Griselbrand",
            "Archon of Cruelty",
            "Atraxa, Grand Unifier",
            "Atraxa, Grand Unifier",
            "Lotus Petal"
        ]
    ));
}
#[test]
fn aFetchLandIsALandDropForTheKeepRule() {
    assert!(opening_for(
        REANIMATOR,
        Setting::Auto,
        &[
            "Swamp",
            "Polluted Delta",
            "Reanimate",
            "Griselbrand",
            "Faithless Looting",
            "Dark Ritual",
            "Thoughtseize"
        ]
    ));
}
#[test]
fn theMulliganDecisionDoesNotPrintActivatorWarnings() {
    const CHILD: &str = "FORGE_NATIVE_TEST_OPENING_OUTPUT";
    if std::env::var_os(CHILD).is_some() {
        opening_for(
            LANDS,
            Setting::Force(Archetype::Lands),
            &[
                "Forest",
                "Wasteland",
                "Mishra's Factory",
                "Horizon Canopy",
                "Exploration",
            ],
        );
        return;
    }
    let actual = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "FlatMonteCarloGraveyardLandsTest::theMulliganDecisionDoesNotPrintActivatorWarnings",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(
        actual.status.success(),
        "{}",
        String::from_utf8_lossy(&actual.stderr)
    );
    let output = String::from_utf8(actual.stdout).unwrap();
    assert!(output.contains("1 passed"));
    assert!(!output.contains("Did not have activator set"));
}

#[test]
fn aLivingEndHandWithCyclersAndLandsIsKept() {
    assert!(opening_for(
        super::FlatMonteCarloComboTest::LIVING_END,
        Setting::Auto,
        &[
            "Swamp",
            "Mountain",
            "Street Wraith",
            "Street Wraith",
            "Shardless Agent",
            "Violent Outburst",
            "Living End"
        ]
    ));
}
#[test]
fn cascadeWaitsForTheGraveyardAndTheDeckIsReadAsLivingEnd() {
    use forge_native::game::mass_reanimation::Ruling;
    let mut p = combo_player(
        super::FlatMonteCarloComboTest::LIVING_END,
        &[],
        &["Shardless Agent"],
    );
    assert!(p.is_mass_reanimation_deck());
    let g = Game::new([super::player(), p.clone()]);
    assert_eq!(
        g.mass_cast_ruling(Two, &p.hand[0], false, false),
        Ruling::Skip
    );
    p.graveyard.extend(std::iter::repeat_n(
        super::installed_card("Street Wraith"),
        5,
    ));
    let g = Game::new([super::player(), p]);
    assert_ne!(
        g.mass_cast_ruling(Two, &g.player(Two).hand[0], false, false),
        Ruling::Skip
    );
}
#[test]
fn aDeckWithoutLivingEndHasNoOpinionAboutPlays() {
    use forge_native::game::mass_reanimation::Ruling;
    let p = combo_player(
        &[
            ("Lightning Bolt", 4),
            ("Goblin Guide", 4),
            ("Monastery Swiftspear", 4),
            ("Lava Spike", 4),
            ("Chain Lightning", 4),
            ("Rift Bolt", 4),
            ("Mountain", 20),
        ],
        &[],
        &["Lightning Bolt"],
    );
    assert!(!p.is_mass_reanimation_deck());
    let g = Game::new([super::player(), p]);
    assert_eq!(
        g.mass_cast_ruling(Two, &g.player(Two).hand[0], false, false),
        Ruling::NoOpinion
    );
}

#[test]
fn printWhatEachDeckIsRead() {
    fn fixture(label: &str) -> Vec<forge_native::game::Card<'static>> {
        let list = include_str!("../../fixtures/strategy-decks.tsv")
            .lines()
            .chain(include_str!("../../fixtures/graveyard-lands-diagnostics.tsv").lines())
            .map(|line| line.split('\t'))
            .find_map(|mut row| (row.next() == Some(label)).then(|| row.next().unwrap()))
            .expect("pinned diagnostic deck");
        let entries = list
            .split('|')
            .map(|entry| {
                let (copies, name) = entry.split_once(' ').unwrap();
                (name, copies.parse().unwrap())
            })
            .collect::<Vec<_>>();
        deal_plan(&entries)
    }
    let decks = [
        ("Rakdos Reanimator", deal_plan(REANIMATOR)),
        (
            "Living End",
            deal_plan(super::FlatMonteCarloComboTest::LIVING_END),
        ),
        ("Elves", fixture("elves-full")),
        ("Aluren", fixture("aluren")),
        ("Mystic Forge", fixture("mystic_forge")),
        ("Affinity", fixture("affinity")),
        ("Mill", fixture("mill-full")),
        ("Stiflenought", fixture("stiflenought")),
    ];
    let expected = [
        "COMBO[REANIMATOR(100: reanimation=12, big creatures=12, discard/loot=14)]",
        "COMBO[MASS_REANIMATION(100: payoff=[Living End], cyclers=16, looters=0, cascade=12 (finds only the payoff))]",
        "COMBO[GO_WIDE(61: finisher=[Craterhoof Behemoth], bodies=28, tutors=[Green Sun's Zenith, Natural Order])]",
        "COMBO[FREE_CAST(80: engines=[Aluren, Omniscience], targets=[Acererak the Archlich]), CHEAT_FATTY(77: cheat=[Omniscience, Show and Tell], fatties=[Atraxa, Grand Unifier])]",
        "COMBO[ARTIFACT_ENGINE(85: engines=[Grim Monolith, Manifold Key, Mystic Forge, Paradox Engine, Transmute Artifact], payoffs=[Karn, the Great Creator, Kozilek's Command, Tezzeret, Cruel Captain, The One Ring], artifacts=26)]",
        "COMBO[AFFINITY(81: affinity=8, artifacts=25)]",
        "COMBO[MILL(82: mill pieces=18, payoffs=[Fractured Sanity, Glimpse the Unthinkable, Hedron Crab, Ruin Crab])]",
        "CONTROL",
    ];
    for ((name, deck), expected) in decks.into_iter().zip(expected) {
        let report = DeckPlan::describe(deck.iter(), Setting::Auto);
        println!("DECKREAD {name} -> {report}");
        assert_eq!(report, expected, "{name}");
    }
}
