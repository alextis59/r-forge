// Keep the upstream names for machine-checkable coverage across releases.
#![allow(non_snake_case)]
use Seat::{One, Two};
use forge_native::game::{Card, Game, Outcome, Permanent, Phase, Player, Seat};

fn at(game: &mut Game, turn: u32, phase: Phase) {
    while game.turn < turn || game.phase != phase {
        assert!(game.turn <= turn);
        game.advance().expect("game ended before expected phase");
    }
    assert_eq!(game.turn, turn);
}
fn won(game: &Game, winner: Seat, turn: u32) {
    assert_eq!((game.outcome, game.turn), (Outcome::Win(winner), turn));
}
fn player() -> Player<'static> {
    Player::default()
}
fn permanent(name: &'static str, permanent: Permanent) -> Card<'static> {
    Card {
        permanent,
        ..Card::plain(name)
    }
}
fn cast(game: &mut Game, caster: Seat, target: Seat) {
    game.cast_without_paying(caster, 0, target).unwrap();
    game.resolve_top().unwrap();
}

#[path = "upstream/keys.rs"]
mod AbilityKeyTest;
#[path = "upstream/attacks.rs"]
mod BasicAttackTests;
#[path = "upstream/blocks.rs"]
mod BasicBlockTests;
#[path = "upstream/turns.rs"]
mod ComprehensiveRulesSection103;
#[path = "upstream/outcomes.rs"]
mod ComprehensiveRulesSection104;
#[path = "upstream/mana_filters.rs"]
mod ComputerUtilManaFilterTest;
#[path = "upstream/progress_window.rs"]
mod GuiProgressBarWindowTest;
#[path = "upstream/headless_startup.rs"]
mod HeadlessStartupTest;
#[path = "upstream/conversion.rs"]
mod ManaConversionTest;
#[path = "upstream/mana.rs"]
mod ManaCostBeingPaidTest;
#[path = "upstream/mana_refund.rs"]
mod ManaRefundServiceTest;

fn combat_board(attacking: &[&'static str], defending: &[&'static str]) -> Game<'static> {
    use forge_native::duel::parse_card;
    let mut p = player();
    let mut q = player();
    q.life = 10;
    for (owner, board) in [(&mut p, attacking), (&mut q, defending)] {
        for script in board {
            owner.put_in_play(parse_card(script).unwrap());
        }
    }
    let mut game = Game::new([p, q]);
    at(&mut game, 1, Phase::Main1);
    game
}
const BEARS: &str = include_str!("../fixtures/cards/grizzly_bears.txt");
const BITER: &str = include_str!("../fixtures/cards/ankle_biter.txt");
#[path = "upstream/timeout_blocks.rs"]
mod AITimeoutBlockValidityTest;
#[path = "upstream/timeout_scenarios.rs"]
mod AITimeoutScenarioTest;
#[path = "upstream/timeout.rs"]
mod AITimeoutTrackerTest;
#[path = "upstream/additional_triggers.rs"]
mod AdditionalTriggersTest;
#[path = "upstream/data.rs"]
mod AiCardListsDataTest;
#[path = "upstream/ai_card_lists.rs"]
mod AiCardListsTest;
#[path = "upstream/card_request.rs"]
mod CardRequestTest;
#[path = "upstream/translation.rs"]
mod CardTranslationTest;
#[path = "upstream/brackets.rs"]
mod CommanderBracketDataTest;
#[path = "upstream/commander_options.rs"]
mod CommanderOptionsTest;
#[path = "upstream/comparator.rs"]
mod ComparatorUtilTest;
#[path = "upstream/concede.rs"]
mod ConcedeShould;
#[path = "upstream/deck_hints.rs"]
mod DeckHintsTest;
#[path = "upstream/mc_attacks.rs"]
mod FlatMonteCarloAttackTest;
#[path = "upstream/mc_config.rs"]
mod FlatMonteCarloConfigTest;
#[path = "upstream/mc_enhancements.rs"]
mod FlatMonteCarloEnhancementTest;
#[path = "upstream/lands.rs"]
mod LandPlannerTest;
#[path = "upstream/opening.rs"]
mod OpeningHandTest;
#[path = "upstream/viewport.rs"]
mod ScreenAspectCorrectionTest;
#[path = "upstream/terminal.rs"]
mod TerminalScoreDiscountTest;
fn card_database() -> &'static forge_native::catalog::Catalog {
    static CARDS: std::sync::OnceLock<forge_native::catalog::Catalog> = std::sync::OnceLock::new();
    CARDS.get_or_init(|| forge_native::catalog::Catalog::installed().unwrap())
}
fn list_file(name: &str) -> String {
    std::fs::read_to_string(
        forge_native::catalog::forge_home()
            .join("res/lists")
            .join(name),
    )
    .unwrap()
}
#[path = "upstream/ai_illegal_targets.rs"]
mod AiIllegalTargetCastTest;
#[path = "upstream/commander_plan.rs"]
mod FlatMonteCarloCommanderTest;
#[path = "upstream/illegal_targets.rs"]
mod MagicStackIllegalTargetTest;

#[path = "upstream/combo_data.rs"]
mod AiCombosDataTest;
#[path = "upstream/anti_combo.rs"]
mod FlatMonteCarloAntiComboTest;
#[path = "upstream/flat_mc_benchmark.rs"]
mod FlatMonteCarloBenchmark;
#[path = "upstream/combo_catalog.rs"]
mod FlatMonteCarloComboCatalogTest;
#[path = "upstream/commander_pairs.rs"]
mod FlatMonteCarloCommanderPairTest;

// These scenarios inspect a card's printed identity in a particular zone without executing its rules.
fn evaluation_card(name: &str) -> Card<'static> {
    let script = card_database()
        .get(name)
        .unwrap_or_else(|| panic!("missing rules for {name}"));
    let p = forge_native::deck::Printed::read(script).unwrap();
    Card {
        colors: p.front_colors().unwrap(),
        types: p.types,
        script: p.script,
        hold: forge_native::monte_carlo::HoldProfile::from_script(p.script),
        ..Card::plain(p.name)
    }
}

#[path = "upstream/x_choice.rs"]
mod FlatMonteCarloXChoiceTest;

fn print_database() -> &'static forge_native::printing::PrintDb {
    static PRINTS: std::sync::OnceLock<forge_native::printing::PrintDb> =
        std::sync::OnceLock::new();
    PRINTS.get_or_init(|| {
        forge_native::printing::PrintDb::open(
            &forge_native::catalog::forge_home().join("res/editions"),
            card_database(),
        )
        .unwrap()
    })
}

fn generate_constructed(colors: &[Option<forge_native::mana::Color>]) {
    use forge_native::deck::generation::{Options, generate};
    let pool = generate(
        card_database(),
        print_database(),
        Options::new(colors, 60, 117),
        |_| true,
    )
    .unwrap();
    assert_eq!(pool.main.len(), 60);
}

mod Generate2ColorDeckTest {
    #[test]
    fn generate2ColorDeckTest1() {
        use forge_native::mana::Color::{Blue, White};
        super::generate_constructed(&[Some(White), Some(Blue)]);
    }
}

mod Generate3ColorDeckTest {
    #[test]
    fn generate3ColorDeckTest1() {
        use forge_native::mana::Color::{Black, Blue, White};
        super::generate_constructed(&[Some(White), Some(Blue), Some(Black)]);
    }
}

mod Generate5ColorDeckTest {
    #[test]
    fn generate5ColorDeckTest1() {
        super::generate_constructed(&[None; 5]);
    }
}

#[path = "upstream/art_preference.rs"]
mod CardArtPreferenceTest;

#[path = "upstream/printed_cards.rs"]
mod CardDbCardMockTestCase;
#[allow(non_snake_case)]
mod CardDbWithNoImageCardDbMockTestCase {
    use super::*;
    #[test]
    fn testCardIsReturnedEvenIfThereIsNoImage() {
        use forge_native::{
            catalog::forge_home,
            printing::{ArtView, Preference, PrintDb},
        };
        // A separate database has its own empty image index, like the Java class fixture.
        let db = PrintDb::open(&forge_home().join("res/editions"), card_database()).unwrap();
        let art = ArtView::new(&db, Preference::Latest);
        let dragon = art.get_card(Some("Shivan Dragon")).unwrap();
        assert!(!db.image_available(dragon));
        assert!(!dragon.has_image(&db));
    }
}
#[path = "upstream/deck_recognizer.rs"]
mod DeckRecognizerTest;

#[path = "upstream/unknown_edition_token.rs"]
mod UnknownEditionTokenTest;

fn installed_card(name: &str) -> Card<'static> {
    forge_native::duel::parse_card(card_database().get(name).unwrap()).unwrap()
}
fn ant_queen_board(forests: usize, hand: &[&str]) -> (Game<'static>, u64) {
    let mut ai = player();
    for _ in 0..forests {
        ai.put_in_play(installed_card("Forest"));
    }
    ai.put_in_play(installed_card("Ant Queen"));
    ai.hand.extend(hand.iter().map(|n| installed_card(n)));
    let queen = ai.battlefield.last().unwrap().id;
    let mut game = Game::new([player(), ai]);
    game.active = Two;
    game.phase = Phase::Main1;
    (game, queen)
}
#[path = "upstream/original_editions.rs"]
mod CardEditionCollectionCardMockTestCase;
#[path = "upstream/player_choice.rs"]
mod ChoosePlayerAiTest;
#[path = "upstream/choose_source.rs"]
mod ChooseSourceEffectShould;
#[path = "upstream/damage_entity_choice.rs"]
mod DamageDealAiTest;
#[path = "upstream/activated_token.rs"]
mod FlatMonteCarloActivatedAbilityTest;
#[path = "upstream/activated_scenario.rs"]
mod FlatMonteCarloActivatedScenarioTest;
#[path = "upstream/fidelity.rs"]
mod FlatMonteCarloFidelityTest;
#[path = "upstream/main_effect.rs"]
mod FlatMonteCarloMainEffectTest;
#[path = "upstream/special_actions.rs"]
mod FlatMonteCarloSpecialActionTest;
#[path = "upstream/special_scenario.rs"]
mod FlatMonteCarloSpecialScenarioTest;
#[path = "upstream/timed_ability.rs"]
mod FlatMonteCarloTimedAbilityTest;
#[path = "upstream/game_simulation.rs"]
mod GameSimulationTest;
#[path = "upstream/simulator_choices.rs"]
mod GameSimulatorSpellChoiceTest;
#[path = "upstream/mana_sacrifice.rs"]
mod ManaSacrificeTest;
#[path = "upstream/rollout_players.rs"]
mod RolloutHeuristicPlayersTest;

#[path = "upstream/convoke.rs"]
mod AiConvokeTest;
#[path = "upstream/automatic_payment.rs"]
mod ComputerUtilManaTest;

#[path = "upstream/cast_plan.rs"]
mod AutoPaymentTest;

#[path = "upstream/deck_mana_base.rs"]
mod DeckManaBaseTest;

#[path = "upstream/reserve_mana.rs"]
mod ReserveManaSourcesTest;

#[path = "upstream/mc_breaker.rs"]
mod FlatMcCircuitBreakerTest;
#[path = "upstream/mc_scenarios.rs"]
mod FlatMonteCarloScenarioTest;

#[path = "upstream/cdn_cache.rs"]
mod CdnUuidCacheTest;
#[path = "upstream/mc_profiles.rs"]
mod FlatMonteCarloProfilesTest;
#[path = "upstream/mc_targets.rs"]
mod FlatMonteCarloTargetTest;
#[path = "upstream/set_sync.rs"]
mod ScryfallSetSyncTest;

#[path = "upstream/counters_put_ai.rs"]
mod CountersPutAiTest;
#[path = "upstream/perf_patch_rules.rs"]
mod PerfPatchRulesTest;
#[path = "upstream/replacement_handler.rs"]
mod ReplacementHandlerTest;

#[path = "upstream/counters_proliferate_ai.rs"]
mod CountersProliferateAiTest;

#[path = "upstream/dredge_line.rs"]
mod FlatMonteCarloDredgeLineTest;
#[path = "upstream/graveyard_lands.rs"]
mod FlatMonteCarloGraveyardLandsTest;
#[path = "upstream/saving.rs"]
mod FlatMonteCarloSavingTest;

#[path = "upstream/named_discard.rs"]
mod FlatMonteCarloNamedDiscardTest;

#[path = "upstream/dread_return.rs"]
mod FlatMonteCarloDreadReturnWinTest;

#[path = "upstream/lazy_prints.rs"]
mod CardDbLazyCardLoadingCardMockTestCase;
#[path = "upstream/counter_wall.rs"]
mod FlatMonteCarloCounterWallTest;
#[path = "upstream/doomsday_first.rs"]
mod FlatMonteCarloDoomsdayFirstTest;
#[path = "upstream/library_out.rs"]
mod FlatMonteCarloLibraryOutTest;
#[path = "upstream/life_draw.rs"]
mod FlatMonteCarloLifeDrawGuardTest;
#[path = "upstream/oops_spy.rs"]
mod FlatMonteCarloOopsSpyTest;
#[path = "upstream/pact_guards.rs"]
mod FlatMonteCarloPactGuardTest;
#[path = "upstream/stiflenought.rs"]
mod FlatMonteCarloStifleTest;
#[path = "upstream/replicate.rs"]
mod FlatMonteCarloTimingTest;
#[path = "upstream/doomsday.rs"]
mod FlatMonteCarloVintageDoomsdayTest;

#[path = "upstream/surprise_entry.rs"]
mod FlatMonteCarloSurpriseEntryTest;

#[path = "upstream/database_performance.rs"]
mod CardDbPerformanceTests;
#[path = "upstream/portable_patterns.rs"]
mod DeckRecognizerPortablePatternTest;
#[path = "upstream/mc_defense.rs"]
mod FlatMonteCarloDefenseTest;
#[path = "upstream/mc_donate.rs"]
mod FlatMonteCarloDonateComboTest;
#[path = "upstream/mc_strategy.rs"]
mod FlatMonteCarloStrategyTest;

#[path = "upstream/reanimator.rs"]
mod FlatMonteCarloComboTest;

#[path = "upstream/replenish.rs"]
mod ReplenishPlanTest;
#[path = "upstream/simultaneous_entry.rs"]
mod SimultaneousEntryReplacementTest;

fn tournament_player(text: &str) -> Player<'static> {
    let mut p = Player::default();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let (quantity, name) = line.split_once(' ').unwrap();
        p.library.extend(std::iter::repeat_n(
            evaluation_card(name),
            quantity.parse().unwrap(),
        ));
    }
    p.deck_plan = forge_native::deck_plan::DeckPlan::read(
        p.library.iter(),
        forge_native::deck_plan::Setting::Auto,
    );
    p
}

#[path = "upstream/clone_opponent.rs"]
mod CloneOpponentCreatureAiTest;
#[path = "upstream/standard_meta.rs"]
mod FlatMonteCarloStandardMetaTest;
#[path = "upstream/standard_scenario.rs"]
mod FlatMonteCarloStandardScenarioTest;
#[path = "upstream/vintage_meta.rs"]
mod FlatMonteCarloVintageMetaTest;

mod FlatMcOnlyPlayTest {
    #[test]
    fn aRemoveDeckCardIsAPlayForTheRolloutsOnly() {
        let mut p = super::player();
        p.hand
            .extend(["Parallax Wave", "Giant Growth"].map(super::installed_card));
        assert!(p.flat_mc_only_play(&p.hand[0], true));
        assert!(!p.flat_mc_only_play(&p.hand[1], true));
        assert!(!p.flat_mc_only_play(&p.hand[0], false));
    }
}

#[path = "upstream/tutor_storm.rs"]
mod FlatMonteCarloStormTest;

#[path = "upstream/storm_goldfish.rs"]
mod StormGoldfishTest;

#[path = "upstream/vintage_scenario.rs"]
mod FlatMonteCarloVintageScenarioTest;

#[path = "upstream/atog.rs"]
mod AtogComboTest;
#[path = "upstream/monarch.rs"]
mod BecomeMonarchAiTest;
#[path = "upstream/blight_ai.rs"]
mod BlightAiTest;
#[path = "upstream/flat_mc_plan.rs"]
mod FlatMonteCarloPlanTest;
#[path = "upstream/copied_effects.rs"]
mod GameCopierOrphanEffectTest;
#[path = "upstream/game_memento.rs"]
mod GameMementoTest;
#[path = "upstream/game_state_phasing.rs"]
mod GameStateEvaluatorTest;
#[path = "upstream/madness_flow.rs"]
mod MadnessFlowTest;
#[path = "upstream/madness_gate.rs"]
mod MadnessGateTest;
#[path = "upstream/madness.rs"]
mod MadnessTest;
#[path = "upstream/one_play.rs"]
mod OnePlaySafetyCheckerTest;
#[path = "upstream/collection_rules.rs"]
mod PerfPatchFollowUpRulesTest;
#[path = "upstream/snapshot_followup.rs"]
mod PerfPatchFollowUpTableTest;
#[path = "upstream/fcollection_followup.rs"]
mod PerfPatchFollowUpTest;
#[path = "upstream/snapshot_unit.rs"]
mod PerfPatchUnitTest;
#[path = "upstream/simulation_picker.rs"]
mod SpellAbilityPickerSimulationTest;
#[path = "upstream/storied_cards.rs"]
mod StoriedCardsTest;
#[path = "upstream/storied.rs"]
mod StoriedTest;
#[path = "upstream/team_games.rs"]
mod TwoHeadedGiantTest;
#[path = "upstream/collection_model.rs"]
mod collection_model;
#[path = "upstream/java_random.rs"]
mod java_random;
#[path = "upstream/madness_fixture.rs"]
mod madness_fixture;
#[path = "upstream/memento_model.rs"]
mod memento_model;
#[path = "upstream/table_model.rs"]
mod table_model;

#[path = "upstream/draft_rank.rs"]
mod CardRankerTest;

mod FCollectionTest {
    use super::*;
    use forge_native::game::card_identity::PlayerZone;
    #[test]
    fn testRemoveWhileIterating() {
        let mut p = player();
        p.hand = (0..4).map(|_| Card::plain("Card")).collect();
        let g = Game::new([p, player()]);
        let cards = g.player(One).card_ids_in_zone(PlayerZone::Hand);
        let mut seen = 0;
        for c in cards.thread_safe_iter() {
            seen += 1;
            if c.get() % 2 == 1 {
                cards.remove(&c);
            }
        }
        assert_eq!(seen, 4);
        assert_eq!(cards.len(), 2);
        assert!(cards.iter().all(|c| c.get() % 2 == 0));
    }
}

mod TinyTest {
    // The upstream framework smoke test only checks that a true assertion passes.
    #[test]
    fn test_true() {
        assert!(std::hint::black_box(true));
    }
}

#[path = "upstream/ai_integration.rs"]
mod AIIntegrationTests;
#[path = "upstream/limited_player.rs"]
mod LimitedPlayerBrokerTest;
#[path = "upstream/human_combat.rs"]
mod PlayerControllerHumanShould;
#[path = "upstream/player_must_attack.rs"]
mod PlayerMustAttackTest;

#[path = "upstream/cast_restriction.rs"]
mod CastRestrictionTest;

#[path = "upstream/cast_from_own_zone.rs"]
mod CastFromOwnZoneTest;
#[path = "upstream/granted_cast.rs"]
mod GrantedCastTest;

#[path = "upstream/beam_me_up.rs"]
mod BeamMeUpTest;

#[path = "upstream/simultaneous_triggers.rs"]
mod SimultaneousEntryTriggerTest;

#[path = "upstream/sacrifice_guard.rs"]
mod FlatMonteCarloSacrificeGuardTest;

#[path = "upstream/mc_archetypes.rs"]
mod FlatMonteCarloArchetypeTest;
#[path = "upstream/planeswalkers.rs"]
mod FlatMonteCarloPlaneswalkerTest;

#[path = "upstream/mc_activation.rs"]
mod FlatMonteCarloActivationTest;
#[path = "upstream/combo_assembly.rs"]
mod FlatMonteCarloComboAssemblyTest;

#[path = "upstream/change_zone_ai.rs"]
mod ChangeZoneAiTest;

#[path = "upstream/loop_runner.rs"]
mod FlatMonteCarloLoopRunnerTest;
#[path = "upstream/runaway_loop.rs"]
mod RunawayLoopTest;

#[path = "upstream/phase_sacrifices.rs"]
mod AiSacrificeDecisionTest;
#[path = "upstream/room_ai.rs"]
mod UnlockDoorAiTest;

#[path = "upstream/sticker_abilities.rs"]
mod StickerAbilityTest;
#[path = "upstream/sticker_choices.rs"]
mod StickerAiChoiceTest;
#[path = "upstream/sticker_apply.rs"]
mod StickerApplyTest;
#[path = "upstream/sticker_cards.rs"]
mod StickerCardTest;
#[path = "upstream/sticker_sheets.rs"]
mod StickerSheetTest;
#[path = "upstream/sticker_ticket_cards.rs"]
mod StickerTicketCardTest;
#[path = "upstream/tutor_plan.rs"]
mod TutorPlanTest;
#[path = "upstream/sticker_fixture.rs"]
mod sticker_fixture;

#[path = "upstream/guarded_abilities.rs"]
mod GuardedAbilitiesTest;

#[path = "upstream/destroy_ai.rs"]
mod DestroyAiTest;

#[path = "upstream/trigger_life_gate.rs"]
mod TriggerLifeGateTest;

#[path = "upstream/card_diagnostics.rs"]
mod FlatMonteCarloCardDiagnosticsTest;

#[path = "upstream/mandatory_loop.rs"]
mod MandatoryLoopTest;

#[path = "upstream/forwarder.rs"]
mod GameEventForwarderTest;
#[path = "upstream/game_event_records.rs"]
mod GameEventSerializationTest;
#[path = "upstream/replay.rs"]
mod ReplayRecordingShould;

#[path = "upstream/network_references.rs"]
mod NetworkReferenceResolutionShould;
#[path = "upstream/protocol_gui.rs"]
mod protocol_gui;

mod ProtocolGuiGameInProcessTest {
    #[test]
    fn humanControllerRunsThroughInProcessRemote() {
        super::protocol_gui::verify_in_process_client();
    }
}

mod ProtocolGuiGameSingleThreadTest {
    #[test]
    fn inputsCanBeAnsweredOnTheWaitingThread() {
        super::protocol_gui::verify_single_threaded_client();
    }
}
#[path = "upstream/wire_class_filter.rs"]
mod WireClassFilterTest;
#[path = "upstream/wire_objects.rs"]
mod WireDeserializationTest;

#[path = "upstream/restart.rs"]
mod RestartGameTest;

#[path = "upstream/remote_text.rs"]
mod AbuseLimitsTest;
#[path = "upstream/reconnect.rs"]
mod ClientReconnectTest;
#[path = "upstream/network_metrics.rs"]
mod DeltaSyncUnitTest;
#[path = "upstream/lobby_authorization.rs"]
mod LobbySlotAuthorizationTest;
#[path = "upstream/network_integration.rs"]
mod NetworkPlayIntegrationTest;
#[path = "upstream/suite_integrity.rs"]
mod TestSuiteIntegrityTest;
