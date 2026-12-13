use super::{FlatMonteCarloVintageMetaTest::BESEECH_STORM_DECK, installed_card, tournament_player};
use forge_native::{
    duel::{AiPolicy, main_phase_with_limit},
    game::{
        Game, Outcome, Phase, Player,
        Seat::{One, Two},
    },
};

#[test]
fn tendrilsIsCastWhenTheStormIsLethal() {
    let mut p = tournament_player(BESEECH_STORM_DECK);
    for n in ["Mountain"; 3].into_iter().chain(["Swamp"; 4]) {
        p.put_in_play(installed_card(n));
    }
    p.hand.extend(
        [
            "Dark Ritual",
            "Dark Ritual",
            "Dark Ritual",
            "Tendrils of Agony",
        ]
        .map(installed_card),
    );
    let mut opp = Player::default();
    opp.life = 8;
    let mut g = Game::new([p, opp]);
    g.phase = Phase::Main1;
    let cfg = forge_native::monte_carlo::Config::default();
    let policy = AiPolicy {
        attack_search: Some(cfg),
        spell_search: Some(cfg),
        decision_time: std::time::Duration::from_secs(10),
        ..AiPolicy::default()
    };
    main_phase_with_limit(&mut g, policy, 600).unwrap();
    assert!(g.outcome == Outcome::Win(One) || g.player(Two).life <= 0);
}

fn paradox(permanents: &[&str], library: usize) -> Game<'static> {
    let mut p = Player::default();
    for n in ["Mountain", "Mountain", "Mountain", "Island", "Island"] {
        p.put_in_play(installed_card(n));
    }
    for n in permanents {
        let c = super::evaluation_card(n);
        p.put_in_play(forge_native::duel::parse_card(c.script).unwrap_or(c));
    }
    p.library = vec![installed_card("Island"); library];
    p.hand.push(installed_card("Paradoxical Outcome"));
    let mut q = Player::default();
    q.life = 10;
    let mut g = Game::new([p, q]);
    g.resolve_stack().unwrap();
    g.phase = Phase::Main1;
    g
}
const ARTIFACTS: [&str; 5] = [
    "Sol Ring",
    "Mox Pearl",
    "Mox Jet",
    "Mox Ruby",
    "Mox Emerald",
];
#[test]
fn paradoxicalOutcomeReturnsAllTheCheapArtifacts() {
    let g = paradox(&ARTIFACTS, 20);
    let targets = g
        .paradox_targets(One, forge_native::game::CastFrom::Hand(0))
        .unwrap();
    assert_eq!(targets.len(), 5);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| targets.contains(&b.id))
            .all(|b| !b.card.is_land())
    );
}
#[test]
fn paradoxicalOutcomeKeepsTheVaultTheRingAndTezzeret() {
    let mut all = vec!["Time Vault", "The One Ring", "Tezzeret, Cruel Captain"];
    all.extend(ARTIFACTS);
    let g = paradox(&all, 20);
    let targets = g
        .paradox_targets(One, forge_native::game::CastFrom::Hand(0))
        .unwrap();
    assert_eq!(targets.len(), 5);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| targets.contains(&b.id))
            .all(|b| b.outcome_returnable() && ARTIFACTS.contains(&b.card.name))
    );
}
#[test]
fn paradoxicalOutcomeWaitsForEnoughPermanents() {
    assert!(
        paradox(&ARTIFACTS[..2], 20)
            .paradox_targets(One, forge_native::game::CastFrom::Hand(0))
            .is_none()
    );
}
#[test]
fn paradoxicalOutcomeDoesNotDeckTheAi() {
    assert!(
        paradox(&ARTIFACTS, 8)
            .paradox_targets(One, forge_native::game::CastFrom::Hand(0))
            .is_none()
    );
}

use forge_native::game::{depths::PermanentRef, vault::Action as VaultAction};
fn vault_board(
    phase: Phase,
    tapped: bool,
    key: bool,
    library: usize,
) -> (Game<'static>, PermanentRef, Option<PermanentRef>) {
    let mut p = Player::default();
    p.library = vec![installed_card("Island"); library];
    for _ in 0..3 {
        p.put_in_play(installed_card("Mountain"));
    }
    p.put_in_play(installed_card("Time Vault"));
    let b = p.battlefield.last_mut().unwrap();
    b.tapped = tapped;
    let vault = PermanentRef {
        controller: One,
        id: b.id,
    };
    let key = key.then(|| {
        p.put_in_play(installed_card("Manifold Key"));
        let b = p.battlefield.last_mut().unwrap();
        b.tapped = false;
        b.summoning_sick = false;
        PermanentRef {
            controller: One,
            id: b.id,
        }
    });
    let mut q = Player::default();
    q.life = 10;
    let mut g = Game::new([p, q]);
    g.phase = phase;
    (g, vault, key)
}
#[test]
fn anUntappedVaultIsTappedForAnExtraTurnInTheSecondMainPhase() {
    let (g, vault, _) = vault_board(Phase::Main2, false, false, 20);
    assert_eq!(
        g.next_vault_action(One),
        Some((vault, VaultAction::ExtraTurn))
    );
}
#[test]
fn theVaultWaitsForTheSecondMainPhase() {
    let (g, _, _) = vault_board(Phase::Main1, false, false, 20);
    assert!(g.next_vault_action(One).is_none());
}
#[test]
fn aNearlyEmptyLibraryStopsTheLoop() {
    let (g, _, _) = vault_board(Phase::Main2, false, false, 2);
    assert!(g.next_vault_action(One).is_none());
}
#[test]
fn aTappedVaultIsUntappedWithTheKey() {
    let (g, vault, key) = vault_board(Phase::Main1, true, true, 20);
    assert_eq!(
        g.next_vault_action(One),
        Some((key.unwrap(), VaultAction::Untap(vault)))
    );
}

fn ring_board(
    vault: bool,
    life: i32,
) -> (
    Game<'static>,
    PermanentRef,
    PermanentRef,
    Option<PermanentRef>,
) {
    let mut p = Player::default();
    p.life = life;
    p.library = vec![installed_card("Island"); 20];
    for _ in 0..3 {
        p.put_in_play(installed_card("Mountain"));
    }
    let mut put = |name: &str, tapped| {
        p.put_in_play(installed_card(name));
        let b = p.battlefield.last_mut().unwrap();
        b.tapped = tapped;
        b.summoning_sick = false;
        PermanentRef {
            controller: One,
            id: b.id,
        }
    };
    let vault = vault.then(|| put("Time Vault", true));
    let ring = put("The One Ring", true);
    let key = put("Manifold Key", false);
    let mut q = Player::default();
    q.life = 10;
    let mut game = Game::new([p, q]);
    game.resolve_stack().unwrap();
    game.phase = Phase::Main1;
    (game, ring, key, vault)
}
#[test]
fn aTappedRingIsUntappedWithTheKey() {
    let (g, ring, key, _) = ring_board(false, 20);
    assert_eq!(
        g.next_vault_action(One),
        Some((key, VaultAction::Untap(ring)))
    );
}
#[test]
fn theRingIsNotUntappedWithAFewCardsLeftOrALowLifeTotal() {
    let (g, _, _, _) = ring_board(false, 4);
    assert!(g.next_vault_action(One).is_none());
}
#[test]
fn theVaultComesBeforeTheRing() {
    let (g, _, key, vault) = ring_board(true, 20);
    assert_eq!(
        g.next_vault_action(One),
        Some((key, VaultAction::Untap(vault.unwrap())))
    );
}

fn tinker_game(board: &[&str], library: &[&str], can_cast: bool) -> Game<'static> {
    let mut p = Player::default();
    p.library = vec![installed_card("Island"); 20];
    p.library.extend(library.iter().map(|n| installed_card(n)));
    for _ in 0..3 {
        p.put_in_play(installed_card("Mountain"));
    }
    if can_cast {
        p.put_in_play(installed_card("Island"));
        p.hand.push(installed_card("Tinker"));
    }
    for n in board {
        p.put_in_play(installed_card(n));
    }
    let mut q = Player::default();
    q.life = 10;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
#[test]
fn tinkerIsCastForTheVaultWhenTheKeyIsInPlay() {
    let g = tinker_game(&["Manifold Key", "Mishra's Bauble"], &["Time Vault"], true);
    assert!(g.tinker_completes_loop(One, forge_native::game::CastFrom::Hand(0)));
    let s = forge_native::duel::choose_main_cast(&g).unwrap();
    assert_eq!(s.card(g.player(One)).unwrap().name, "Tinker");
}
#[test]
fn tinkerIsNotCastWhenItWouldSacrificeTheKey() {
    let g = tinker_game(&["Manifold Key"], &["Time Vault"], true);
    assert!(!g.tinker_completes_loop(One, forge_native::game::CastFrom::Hand(0)));
    assert!(forge_native::duel::choose_main_cast(&g).is_none());
}
#[test]
fn tinkerTakesTheVaultWhenTheKeyIsInPlayAndTheKeyWhenTheVaultIs() {
    let names = ["Time Vault", "Manifold Key", "Sol Ring"];
    let options = ["Sol Ring", "Manifold Key", "Time Vault"].map(installed_card);
    let g = tinker_game(&[], &names, false);
    assert!(g.player(One).tinker_pick(options.iter()).is_none());
    let g = tinker_game(&["Manifold Key"], &names, false);
    assert_eq!(
        options[g.player(One).tinker_pick(options.iter()).unwrap()].name,
        "Time Vault"
    );
}
#[test]
fn tinkerTakesTheKeyWhenTheVaultIsInPlay() {
    let options = ["Sol Ring", "Manifold Key"].map(installed_card);
    let g = tinker_game(&["Time Vault"], &["Manifold Key", "Sol Ring"], false);
    assert_eq!(
        options[g.player(One).tinker_pick(options.iter()).unwrap()].name,
        "Manifold Key"
    );
}

fn weld_game(artifacts: &[&str], graveyard: &[&str], library: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    p.library = vec![installed_card("Island"); 20];
    p.library.extend(library.iter().map(|c| installed_card(c)));
    p.graveyard
        .extend(graveyard.iter().map(|c| installed_card(c)));
    for _ in 0..3 {
        p.put_in_play(installed_card("Mountain"));
    }
    for n in artifacts {
        p.put_in_play(installed_card(n));
        let b = p.battlefield.last_mut().unwrap();
        b.summoning_sick = false;
        b.tapped = *n == "Manifold Key";
    }
    let mut q = Player::default();
    q.life = 10;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
#[test]
fn theWelderSwapsASpareArtifactForTheVaultInTheGraveyard() {
    let g = weld_game(&["Mishra's Bauble", "Goblin Welder"], &["Time Vault"], &[]);
    let a = g.next_artifact_recursion(One).unwrap();
    let p = g.player(One);
    assert_eq!(
        p.battlefield
            .iter()
            .find(|b| b.id == a.artifact.id)
            .unwrap()
            .card
            .name,
        "Mishra's Bauble"
    );
    assert_eq!(
        p.graveyard
            .iter()
            .find(|c| c.graveyard_id == Some(a.graveyard_id))
            .unwrap()
            .name,
        "Time Vault"
    );
}
#[test]
fn theEngineerSearchesForTheVaultFirstAndTheKeyNext() {
    let opts = ["Time Vault", "Manifold Key"].map(installed_card);
    let g = weld_game(&[], &[], &["Time Vault", "Manifold Key"]);
    assert_eq!(g.player(One).engineer_pick(opts.iter()), Some(0));
    let g = weld_game(&[], &["Time Vault"], &["Time Vault", "Manifold Key"]);
    assert_eq!(g.player(One).engineer_pick(opts.iter()), Some(1));
}
#[test]
fn theEngineerIsNotUsedWhileAPieceCouldBeSacrificed() {
    let g = weld_game(
        &["Manifold Key", "Mishra's Bauble", "Goblin Engineer"],
        &["Time Vault"],
        &[],
    );
    assert!(
        g.next_artifact_recursion(One)
            .is_none_or(|a| a.method != forge_native::game::artifact_recursion::Method::Engineer)
    );
}

#[test]
fn oathOfDruidsPutsTheFattyOntoTheBattlefieldAtUpkeep() {
    let mut p = Player::default();
    p.library = vec![installed_card("Island"); 10];
    p.library.push(installed_card("Atraxa, Grand Unifier"));
    p.library.extend(vec![installed_card("Island"); 3]);
    p.put_in_play(installed_card("Oath of Druids"));
    p.monte_carlo.set_enabled_override(Some(true));
    let mut q = Player::default();
    q.put_in_play(installed_card("Grizzly Bears"));
    let mut g = Game::new([p, q]);
    assert_eq!(g.phase, Phase::Upkeep);
    for _ in 0..300 {
        if g.outcome != Outcome::InProgress || g.phase == Phase::Main1 {
            break;
        }
        g.resolve_with_responses().unwrap();
        g.advance().unwrap();
    }
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Atraxa, Grand Unifier")
            .count(),
        1
    );
}

fn raker_game(board: &[&str], library_top: bool, life: i32) -> Game<'static> {
    let mut p = Player::default();
    p.library = vec![installed_card("Island"); 20];
    if library_top {
        p.library.push(installed_card("Sensei's Divining Top"));
    }
    for _ in 0..3 {
        p.put_in_play(installed_card("Mountain"));
    }
    for n in board {
        p.put_in_play(installed_card(n));
        p.battlefield.last_mut().unwrap().tapped = false;
    }
    let mut q = Player::default();
    q.life = life;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
use forge_native::game::raker::Action as ForgeLoop;
const RAKER_BOARD: [&str; 3] = [
    "Mystic Forge",
    "Glaring Fleshraker",
    "Sensei's Divining Top",
];
#[test]
fn topIsDrawnWithTheForgeAndTheFleshrakerInPlay() {
    let g = raker_game(&RAKER_BOARD, false, 10);
    assert_eq!(
        g.next_forge_loop(One),
        Some(ForgeLoop::Draw(PermanentRef {
            controller: One,
            id: g.player(One).battlefield.last().unwrap().id
        }))
    );
}
#[test]
fn noForgeLoopWithoutTheFleshraker() {
    let g = raker_game(&["Mystic Forge", "Sensei's Divining Top"], false, 10);
    assert!(g.next_forge_loop(One).is_none());
}
#[test]
fn theGameOffersTopFromTheLibraryWithTheForge() {
    let g = raker_game(&RAKER_BOARD[..2], true, 10);
    assert_eq!(
        g.player(One).visible_top().unwrap().name,
        "Sensei's Divining Top"
    );
    assert_eq!(
        forge_native::duel::choose_main_cast(&g),
        Some(forge_native::game::CastFrom::LibraryTop)
    );
    assert_eq!(g.next_forge_loop(One), Some(ForgeLoop::CastTop));
}
#[test]
fn anUntappedVaultDoesNotBlockTheOtherStepsInTheFirstMainPhase() {
    let g = raker_game(
        &[
            "Time Vault",
            "Mystic Forge",
            "Glaring Fleshraker",
            "Sensei's Divining Top",
        ],
        false,
        10,
    );
    assert!(g.next_vault_action(One).is_none());
    assert_eq!(
        g.next_forge_loop(One),
        Some(ForgeLoop::Draw(PermanentRef {
            controller: One,
            id: g.player(One).battlefield.last().unwrap().id
        }))
    );
}
#[test]
fn theForgeLoopIsOnlyStartedWhenTheLibraryOutlastsTheOpponent() {
    assert!(
        raker_game(&RAKER_BOARD, false, 10)
            .next_forge_loop(One)
            .is_some()
    );
    assert!(
        raker_game(&RAKER_BOARD, false, 40)
            .next_forge_loop(One)
            .is_none()
    );
}

fn cauldron_board(
    counter: bool,
    linked: bool,
    welder_step: bool,
) -> (Game<'static>, PermanentRef, PermanentRef) {
    let mut p = Player::default();
    p.library = vec![installed_card("Island"); 20];
    for _ in 0..3 {
        p.put_in_play(installed_card("Mountain"));
    }
    p.put_in_play(installed_card("Agatha's Soul Cauldron"));
    let cauldron = PermanentRef {
        controller: One,
        id: p.battlefield.last().unwrap().id,
    };
    p.put_in_play(installed_card(if linked {
        "Grizzly Bears"
    } else {
        "Goblin Engineer"
    }));
    let b = p.battlefield.last_mut().unwrap();
    b.summoning_sick = false;
    b.plus_one_counters = u16::from(counter);
    let creature = PermanentRef {
        controller: One,
        id: b.id,
    };
    let mut welder = installed_card("Goblin Welder");
    if linked {
        welder.exiled_by = Some((One, cauldron.id));
        p.exile.push(welder);
    } else {
        p.graveyard.push(welder);
    }
    if welder_step {
        p.graveyard.push(installed_card("Time Vault"));
        p.put_in_play(installed_card("Mishra's Bauble"));
    }
    let mut q = Player::default();
    q.life = 10;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    (g, cauldron, creature)
}
#[test]
fn theCauldronExilesAGoblinFromTheGraveyard() {
    let (g, c, _) = cauldron_board(false, false, false);
    let (source, card) = g.next_cauldron_exile(One).unwrap();
    assert_eq!(source, c);
    assert_eq!(
        g.player(card.owner)
            .graveyard
            .iter()
            .find(|v| v.graveyard_id == Some(card.id))
            .unwrap()
            .name,
        "Goblin Welder"
    );
}
#[test]
fn aCreatureWithACounterHasTheWelderAbilityFromTheCauldron() {
    let (g, _, bear) = cauldron_board(true, true, false);
    assert!(
        g.ability_definitions(bear).any(|c| c.artifact_recursion
            == Some(forge_native::game::artifact_recursion::Method::Welder))
    );
}
#[test]
fn aCreatureWithoutACounterHasNot() {
    let (g, _, bear) = cauldron_board(false, true, false);
    assert!(
        !g.ability_definitions(bear).any(|c| c.artifact_recursion
            == Some(forge_native::game::artifact_recursion::Method::Welder))
    );
}
#[test]
fn theVaultStepUsesTheWelderAbilityOfTheCreatureWithTheCounter() {
    let (g, _, bear) = cauldron_board(true, true, true);
    let a = g.next_artifact_recursion(One).unwrap();
    assert_eq!(a.source, bear);
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .find(|c| c.graveyard_id == Some(a.graveyard_id))
            .unwrap()
            .name,
        "Time Vault"
    );
}
