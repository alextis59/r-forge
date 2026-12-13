use super::evaluation_card as card;
use super::{installed_card, tournament_player};
use forge_native::deck_ai::Hints;
use forge_native::{
    deck_plan::Combo,
    game::{
        Game, Player,
        Seat::{One, Two},
    },
};

#[test]
fn fourColorReanimatorIsReadAsReanimator() {
    assert!(tournament_player(REANIMATOR_4C).deck_plan.reanimator);
}

#[test]
fn dimirReanimatorWithTheorixIsReadAsReanimator() {
    assert!(tournament_player(DIMIR_REANIMATOR).deck_plan.reanimator);
}

#[test]
fn aBringerInTheGraveyardWithSpiderManInHandIsWorthMoreThanSpiderManAlone() {
    let mut p = tournament_player(REANIMATOR_4C);
    p.hand.push(installed_card("Superior Spider-Man"));
    let score = |p| Game::new([Player::default(), p]).combo_progress(Two);
    let spider_only = score(p.clone());
    p.graveyard.push(installed_card("Bringer of the Last Gift"));
    assert!(score(p) > spider_only);
}

#[test]
fn dimirExcruciatorIsALibraryCutDeck() {
    let p = excruciator_player();
    assert!(
        p.deck_plan
            .combos
            .iter()
            .any(|&(kind, _)| kind == Combo::LibraryCut)
    );
}

#[test]
fn theExcruciatorIsNotABigCreatureToReanimateForItsSize() {
    let mut p = excruciator_player();
    p.graveyard.push(installed_card("Doomsday Excruciator"));
    p.hand.push(installed_card("Superior Spider-Man"));
    assert!(!p.deck_plan.reanimator);
}

#[test]
fn theCutIsOnlySafeWithAFinisher() {
    let mut p = excruciator_player();
    p.put_in_play(installed_card("Swamp"));
    assert!(!p.library_cut_safe());
    p.put_in_play(installed_card("Restless Reef"));
    assert!(p.library_cut_safe());
}

#[test]
fn insatiableAvariceInHandIsAFinisherToo() {
    let mut p = excruciator_player();
    assert!(!p.library_cut_safe());
    p.hand.push(installed_card("Insatiable Avarice"));
    assert!(p.library_cut_safe());
}

#[test]
fn theGuardRefusesTheExcruciatorWithoutAFinisherAndAllowsItWithOne() {
    let mut p = excruciator_player();
    p.hand.push(installed_card("Doomsday Excruciator"));
    let problem = |p| {
        let g = Game::new([Player::default(), p]);
        g.library_cut_problem(Two, &g.player(Two).hand[0])
    };
    assert_eq!(problem(p.clone()), Some("library-cut-unsafe"));
    p.put_in_play(installed_card("Restless Reef"));
    assert_eq!(problem(p), None);
}

#[test]
fn spiderManIsRefusedWhenTheOnlyCreatureToCopyIsTheExcruciatorAndTheCutIsUnsafe() {
    let mut p = excruciator_player();
    p.graveyard.push(installed_card("Doomsday Excruciator"));
    p.hand.push(installed_card("Superior Spider-Man"));
    let problem = |p| {
        let g = Game::new([Player::default(), p]);
        g.library_cut_problem(Two, &g.player(Two).hand[0])
    };
    assert_eq!(problem(p.clone()), Some("library-cut-unsafe"));
    p.graveyard.push(installed_card("Seasoned Cryomancer"));
    assert_eq!(problem(p.clone()), None);
    p.put_in_play(installed_card("Restless Reef"));
    assert_eq!(problem(p), None);
}

#[test]
fn spiderManCopiesTheExcruciatorOnlyWhenTheCutIsSafe() {
    let mut p = excruciator_player();
    p.graveyard.extend([
        installed_card("Doomsday Excruciator"),
        installed_card("Seasoned Cryomancer"),
    ]);
    let index = |p: &Player<'static>| {
        let choice = p.library_cut_clone_choice(p.graveyard.iter()).unwrap();
        p.graveyard
            .iter()
            .position(|c| std::ptr::eq(choice, c))
            .unwrap()
    };
    assert_eq!(index(&p), 1);
    p.put_in_play(installed_card("Restless Reef"));
    assert_eq!(index(&p), 0);
    p.library.truncate(6);
    assert_eq!(index(&p), 1);
}

#[test]
fn afterTheCutTheRaceDecidesTheValue() {
    let mut p = excruciator_player();
    p.library.truncate(6);
    let mut opponent = Player::default();
    opponent
        .library
        .extend(std::iter::repeat_n(installed_card("Island"), 6));
    let score = |p, opponent| Game::new([p, opponent]).combo_progress(One);
    let before = score(p.clone(), opponent.clone());
    p.put_in_play(installed_card("Restless Reef"));
    let with_reef = score(p.clone(), opponent.clone());
    assert!(with_reef > before);
    opponent.library.clear();
    assert!(score(p, opponent) > with_reef);
}

const KONA_OMNISCIENCE: &str = r"4 Bounce Off
4 Formidable Speaker
4 Kona, Rescue Beastie
3 Marang River Regent
2 North Wind Avatar
4 Omniscience
3 Opt
2 Spell Pierce
3 Spell Snare
4 Stock Up
2 Winternight Stories
4 Island
4 Forest
4 Breeding Pool
4 Stormcarved Coast
3 Willowrush Verge
";
#[test]
fn theRemoveDeckCardsOfTheMetaAreStillMarked() {
    let mut p = super::tournament_player(KONA_OMNISCIENCE);
    p.hand.push(card("Springleaf Drum"));
    assert!(Hints::read(p.hand.last().unwrap().script).ai);
    for n in [
        "Demolition Field",
        "Flamebraider",
        "Doorkeeper Thrull",
        "Lunar Convocation",
        "Omniscience",
    ] {
        p.hand.push(card(n));
        assert!(Hints::read(p.hand.last().unwrap().script).random, "{n}");
    }
    assert!(p.deck_plan.registered_piece("Omniscience"));
}

#[test]
fn konaOmnisciencePlaysOmniscienceAsAFreeCastEngine() {
    assert!(
        super::tournament_player(KONA_OMNISCIENCE)
            .deck_plan
            .engines
            .free
            .strength
            > 0
    );
}

const DIMIR_EXCRUCIATOR: &str = include_str!("../../fixtures/decks/dimir_excruciator.dck");
fn excruciator_player() -> Player<'static> {
    tournament_player(DIMIR_EXCRUCIATOR.split_once("[main]\n").unwrap().1)
}

const REANIMATOR_4C: &str = r"2 Ardyn, the Usurper
1 Island
4 Bringer of the Last Gift
4 Overgrown Tomb
4 Cache Grab
2 Overlord of the Balemurk
3 Cavern of Souls
3 Starting Town
4 Formidable Speaker
4 Oblivious Bookworm
4 Breeding Pool
2 Rapid Rescue
2 Deceit
1 Forest
1 Awaken the Honored Dead
2 Wastewood Verge
2 Willowrush Verge
2 Wistfulness
3 Watery Grave
2 Terror of the Peaks
4 Seasoned Cryomancer
4 Superior Spider-Man";

const DIMIR_REANIMATOR: &str = r"3 Seasoned Cryomancer
2 Uldaros Theorix
3 Theorix Charm
2 Restless Reef
1 Harvester of Misery
4 Deceit
1 Winternight Stories
5 Swamp
1 Island
3 Bitter Triumph
2 Multiversal Passage
2 Spell Snare
4 Superior Spider-Man
4 Shipwreck Marsh
2 Undercity Sewers
3 The Theorist, Jace Beleren
4 Requiting Hex
2 Stock Up
4 Watery Grave
1 Strategic Betrayal
4 Gloomlake Verge
3 Overlord of the Balemurk";

const TEMUR_BATTLECRIER: &str = r"4 Devastating Onslaught
1 Willowrush Verge
3 Michelangelo's Technique
2 Forest
4 Interdimensional Web Watch
1 Stormcarved Coast
2 Abrade
1 Dragonhawk, Fate's Tempest
4 Starting Town
4 Temur Battlecrier
4 Stomping Ground
4 Llanowar Elves
4 Outcaster Trailblazer
4 Breeding Pool
1 Island
2 Multiversal Passage
2 Marang River Regent
1 Spell Pierce
4 Heartwood Crafter
2 Quantum Riddler
1 Riverpyre Verge
2 Botanical Sanctum
1 Hex Magic
1 Formidable Speaker
1 Lavaleaper
";

const BANT_AIRBENDING: &str = r"1 Craterhoof Behemoth
1 Forest
4 Interdimensional Web Watch
4 Aang, Swift Savior
3 Starting Town
4 Temple Garden
2 Floodfarm Verge
4 Llanowar Elves
3 Hallowed Fountain
2 Aang, at the Crossroads
4 Breeding Pool
4 Bramble Familiar
1 Island
3 Great Divide Guide
2 Cavern of Souls
2 Airbender Ascension
3 Hushwood Verge
1 Shang-Chi, Master of Kung Fu
4 Doc Aurlock, Grizzled Genius
1 Plains
1 Avatar's Wrath
2 Formidable Speaker
4 Appa, Steadfast Guardian
";

#[test]
fn temurBattlecrierIsACreatureCopyDeck() {
    let p = tournament_player(TEMUR_BATTLECRIER);
    assert!(
        p.deck_plan
            .combos
            .iter()
            .any(|&(kind, _)| kind == Combo::CreatureCopy)
    );
}
#[test]
fn onslaughtWithABigEnterTriggerIsWorthMoreThanOnslaughtAlone() {
    let mut p = tournament_player(TEMUR_BATTLECRIER);
    p.hand.push(installed_card("Devastating Onslaught"));
    let score = |p| Game::new([Player::default(), p]).combo_progress(Two);
    let alone = score(p.clone());
    p.hand.push(card("Marang River Regent"));
    assert!(score(p) > alone);
}
#[test]
fn bantAirbendingIsAFreeCastDeck() {
    let p = tournament_player(BANT_AIRBENDING);
    assert!(
        p.deck_plan
            .combos
            .iter()
            .any(|&(kind, _)| kind == Combo::FreeCast)
    );
}
#[test]
fn docAurlockWithAangInHandIsWorthMoreThanAangAlone() {
    let mut p = tournament_player(BANT_AIRBENDING);
    p.hand.push(card("Aang, Swift Savior"));
    let score = |p| Game::new([Player::default(), p]).combo_progress(Two);
    let alone = score(p.clone());
    p.put_in_play(card("Doc Aurlock, Grizzled Genius"));
    assert!(score(p) > alone);
}

fn bant_board(names: &[&str]) -> Game<'static> {
    let mut p = tournament_player(BANT_AIRBENDING);
    for &name in names {
        p.put_in_play(installed_card(name));
    }
    Game::with_starting_player([Player::default(), p], Two)
}

fn permanent(g: &Game, name: &str) -> forge_native::game::depths::PermanentRef {
    forge_native::game::depths::PermanentRef {
        controller: Two,
        id: g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}

#[test]
fn anAirbendIsAimedAtTheOtherCreatureOfTheLoopOnlyWithDocInPlay() {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = bant_board(&[
        "Aang, Swift Savior",
        "Appa, Steadfast Guardian",
        "Llanowar Elves",
    ]);
    let aang = permanent(&g, "Aang, Swift Savior");
    assert!(g.airbend_loop_targets(Two, aang).is_empty());
    g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Doc Aurlock, Grizzled Genius"),
    );
    assert_eq!(
        g.airbend_loop_targets(Two, aang),
        [permanent(&g, "Appa, Steadfast Guardian")]
    );
}

#[test]
fn otherAangsAndKalastriaHealerAreLoopCreatures() {
    let g = bant_board(&[
        "Aang, Airbending Master",
        "Doc Aurlock, Grizzled Genius",
        "Kalastria Healer",
    ]);
    let aang = permanent(&g, "Aang, Airbending Master");
    let list = g.airbend_loop_targets(Two, aang);
    assert!(list.contains(&permanent(&g, "Kalastria Healer")));
    assert!(!list.contains(&aang));
}

#[test]
fn theLoopCapGrowsWithAPayoffInPlayAndTheOpponentsLife() {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = bant_board(&[]);
    assert_eq!(g.airbend_loop_cap(Two), 12);
    g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Bontu's Monument"),
    );
    assert_eq!(g.airbend_loop_cap(Two), g.player(One).life as u32 + 10);
}

#[test]
fn semblanceAnvilWithACreatureImprintedMakesTheRecastFreeToo() {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = bant_board(&["Aang, Swift Savior", "Appa, Steadfast Guardian"]);
    for name in ["Semblance Anvil", "Llanowar Elves"] {
        g.add_card_to_zone(Two, PlayerZone::Hand, installed_card(name));
    }
    g.put_from_hand_onto_battlefield(Two, 0).unwrap();
    let aang = permanent(&g, "Aang, Swift Savior");
    assert!(g.airbend_loop_targets(Two, aang).is_empty());
    g.resolve_imprint_from_hand(Some(0)).unwrap();
    assert_eq!(
        g.airbend_loop_targets(Two, aang),
        [permanent(&g, "Appa, Steadfast Guardian")]
    );
}
