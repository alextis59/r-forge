use super::{card_database, evaluation_card, installed_card};
use forge_native::{
    deck_plan::{DeckPlan, Setting},
    game::{
        Card, Game, Permanent, Player,
        Seat::{One, Two},
    },
};
const REANIMATOR: &[(&str, usize)] = &[
    ("Reanimate", 4),
    ("Animate Dead", 4),
    ("Exhume", 2),
    ("Entomb", 4),
    ("Griselbrand", 4),
    ("Archon of Cruelty", 3),
    ("Faithless Looting", 4),
    ("Careful Study", 2),
    ("Thoughtseize", 4),
    ("Cabal Therapy", 2),
    ("Swamp", 12),
];
fn deck(list: &[(&str, usize)]) -> Player<'static> {
    let mut p = Player::default();
    p.library = list
        .iter()
        .flat_map(|(n, count)| std::iter::repeat_n(evaluation_card(n), *count))
        .collect();
    p.deck_plan = DeckPlan::read(p.library.iter(), Setting::Auto);
    p
}
fn printed(name: &str) -> Card<'static> {
    evaluation_card(name)
}
#[test]
fn rakdosReanimatorIsReadAsReanimator() {
    let list = &[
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
    assert!(deck(list).deck_plan.reanimator);
}
#[test]
fn reanimatorDiscardsTheBigCreatureAndKeepsTheReanimationSpell() {
    let mut p = deck(&[
        ("Reanimate", 4),
        ("Animate Dead", 4),
        ("Exhume", 2),
        ("Entomb", 4),
        ("Griselbrand", 4),
        ("Archon of Cruelty", 3),
        ("Faithless Looting", 4),
        ("Careful Study", 2),
        ("Thoughtseize", 4),
        ("Swamp", 12),
        ("Polluted Delta", 4),
        ("Cabal Therapy", 2),
        ("Dark Ritual", 3),
    ]);
    assert!(p.deck_plan.reanimator);
    p.hand = ["Griselbrand", "Swamp", "Reanimate"]
        .map(installed_card)
        .to_vec();
    let discards = p.reanimator_discards(&p.hand, 1).unwrap();
    assert_eq!(p.hand[discards[0]].name, "Griselbrand");
}
#[test]
fn selfDiscardAndLootSpellsAreFuelForReanimator() {
    for n in ["Faithless Looting", "Careful Study"] {
        let mut p = deck(REANIMATOR);
        p.hand.push(installed_card(n));
        assert!(p.deck_plan.reanimator);
        assert!(p.reanimator_fuel_play(&p.hand[0]));
    }
}
#[test]
fn removeAiLootingIsAKeyCardOfTheReanimatorDeck() {
    let mut p = deck(REANIMATOR);
    p.hand.push(installed_card("Faithless Looting"));
    assert!(
        card_database()
            .get("Faithless Looting")
            .unwrap()
            .lines()
            .any(|l| l == "AI:RemoveDeck:All")
    );
    assert!(p.deck_plan.reanimator_key_card(p.hand[0].name));
    p.hand.push(installed_card("Swamp"));
    assert!(!p.deck_plan.reanimator_key_card(p.hand[1].name));
}
#[test]
fn reanimationNeverTargetsALegendThatIsAlreadyWorking() {
    let mut p = deck(REANIMATOR);
    p.put_in_play(installed_card("Griselbrand"));
    p.graveyard
        .extend(["Griselbrand", "Archon of Cruelty"].map(printed));
    p.hand.extend(["Reanimate", "Animate Dead"].map(printed));
    let g = Game::new([Player::default(), p]);
    let p = g.player(Two);
    for spell in &p.hand {
        assert_eq!(
            g.reanimation_target_problem(Two, spell, &p.graveyard[0]),
            Some("legend-rule")
        );
        assert_eq!(
            g.reanimation_target_problem(Two, spell, &p.graveyard[1]),
            None
        );
    }
}
#[test]
fn aLegendThatIsUselessMayBeReplaced() {
    let mut p = deck(REANIMATOR);
    p.put_in_play(installed_card("Griselbrand"));
    p.graveyard.push(installed_card("Griselbrand"));
    let g = Game::new([Player::default(), p.clone()]);
    assert!(g.duplicates_working_legend(Two, &g.player(Two).graveyard[0]));
    let Permanent::Creature { power, .. } = &mut p.battlefield[0].card.permanent else {
        panic!("expected creature");
    };
    *power = 0;
    let g = Game::new([Player::default(), p]);
    assert!(!g.duplicates_working_legend(Two, &g.player(Two).graveyard[0]));
}
#[test]
fn aLegendTheOpponentHasDoesNotCount() {
    let mut q = Player::default();
    q.put_in_play(installed_card("Griselbrand"));
    let mut p = deck(REANIMATOR);
    p.graveyard.push(installed_card("Griselbrand"));
    let g = Game::new([q, p]);
    assert_eq!(g.player(One).battlefield.len(), 1);
    assert!(!g.duplicates_working_legend(Two, &g.player(Two).graveyard[0]));
}
#[test]
fn reanimatorTermIgnoresTheLegendThatIsAlreadyInPlay() {
    let mut p = deck(REANIMATOR);
    p.hand.push(installed_card("Reanimate"));
    p.graveyard.push(installed_card("Griselbrand"));
    let g = Game::new([Player::default(), p.clone()]);
    let before = g.reanimation_progress(Two);
    assert!(before > 0);
    p.put_in_play(installed_card("Griselbrand"));
    let g = Game::new([Player::default(), p]);
    assert!(g.reanimation_progress(Two) < before);
}

#[test]
fn thoughtseizeOnYourselfOnlyWhenABigCreatureAndAReanimationSpellAreInHand() {
    let mut p = deck(REANIMATOR);
    p.hand.push(installed_card("Thoughtseize"));
    let g = Game::new([Player::default(), p.clone()]);
    let mut target = forge_native::game::Target::None;
    assert!(g.aim_spell(Two, &p.hand[0], &mut target, Two.into()));
    assert!(!p.wants_reanimator_self_discard());
    p.hand.push(installed_card("Griselbrand"));
    assert!(!p.wants_reanimator_self_discard());
    p.hand.push(installed_card("Reanimate"));
    assert!(p.wants_reanimator_self_discard());
    assert!(p.reanimator_fuel_play(&p.hand[0]));
    p.life = 3;
    assert!(!p.wants_reanimator_self_discard());
}

pub(super) const LIVING_END: &[(&str, usize)] = &[
    ("Living End", 4),
    ("Violent Outburst", 4),
    ("Demonic Dread", 4),
    ("Shardless Agent", 4),
    ("Street Wraith", 4),
    ("Architects of Will", 4),
    ("Curator of Mysteries", 4),
    ("Waker of Waves", 4),
    ("Fury", 3),
    ("Grief", 3),
    ("Swamp", 8),
    ("Mountain", 4),
    ("Forest", 4),
];
#[test]
fn livingEndDeckIsReadAsMassReanimationWithCyclingPriority() {
    let p = deck(LIVING_END);
    assert_eq!(
        p.deck_plan.archetype,
        forge_native::opening_hand::Archetype::Combo
    );
    assert_eq!(p.deck_plan.scanned_cards, p.library.len());
    assert!(p.deck_plan.mass_reanimation.active());
    assert!(p.cycling_priority());
    assert!(p.deck_plan.mass_reanimation.cascade_safe);
}
#[test]
fn livingEndListIsReadAsMassReanimation() {
    let p = deck(&[
        ("Breeding Pool", 1),
        ("Curator of Mysteries", 2),
        ("Endurance", 4),
        ("Force of Negation", 4),
        ("Forest", 1),
        ("Generous Ent", 3),
        ("Island", 1),
        ("Living End", 3),
        ("Misty Rainforest", 4),
        ("Oliphaunt", 4),
        ("Sacred Foundry", 1),
        ("Shardless Agent", 4),
        ("Street Wraith", 4),
        ("Striped Riverwinder", 2),
        ("Subtlety", 4),
        ("Violent Outburst", 4),
        ("Waker of Waves", 1),
        ("Wistfulness", 4),
    ]);
    assert!(p.deck_plan.mass_reanimation.active());
}

#[test]
fn entombTakesTheBestCreature() {
    let p = deck(REANIMATOR);
    let g = Game::new([p, Player::default()]);
    let options: Vec<_> = g
        .player(One)
        .library
        .iter()
        .filter(|c| matches!(c.name, "Swamp" | "Griselbrand"))
        .collect();
    let i = g
        .graveyard_fuel_choice(One, options.iter().copied())
        .unwrap();
    assert_eq!(options[i].name, "Griselbrand");
}

const CHEAT_DECK: &[(&str, usize)] = &[
    ("Show and Tell", 4),
    ("Sneak Attack", 3),
    ("Through the Breach", 2),
    ("Emrakul, the Aeons Torn", 3),
    ("Griselbrand", 3),
    ("Inferno Titan", 3),
    ("Ponder", 4),
    ("Brainstorm", 4),
    ("Island", 12),
    ("Mountain", 6),
    ("Counterspell", 4),
    ("Lightning Bolt", 4),
];

#[test]
fn cheatingSpellPutsTheWinCardIntoPlayNotALand() {
    let mut p = deck(CHEAT_DECK);
    assert!(p.deck_plan.cheat_fatty);
    p.hand
        .extend(["Island", "Emrakul, the Aeons Torn", "Mountain"].map(printed));
    let g = Game::new([p, Player::default()]);
    let hand = &g.player(One).hand;
    let i = g.hand_entry_choice(One, hand).unwrap();
    assert_eq!(hand[i].name, "Emrakul, the Aeons Torn");
}
#[test]
fn cheatingChoiceTakesAnotherCreatureWhenTheLegendIsAlreadyInPlay() {
    let mut p = deck(CHEAT_DECK);
    let emrakul = printed("Emrakul, the Aeons Torn");
    let mut body = emrakul.clone();
    body.permanent = Permanent::Creature {
        power: 15,
        toughness: 15,
        lifelink: false,
        deathtouch: false,
    };
    p.put_in_play(body);
    p.hand.extend([emrakul, installed_card("Griselbrand")]);
    let g = Game::new([p, Player::default()]);
    assert_eq!(g.hand_entry_choice(One, &g.player(One).hand), Some(1));
}
#[test]
fn aSecondOmnisciencePutIntoPlayIsNotChosenAndShowAndTellIsNotCastForIt() {
    let mut p = deck(CHEAT_DECK);
    assert!(p.deck_plan.cheat_fatty);
    p.put_in_play(installed_card("Omniscience"));
    p.hand
        .extend(["Show and Tell", "Omniscience"].map(installed_card));
    let g = Game::new([p.clone(), Player::default()]);
    assert_eq!(
        g.cheat_cast_problem(One, &g.player(One).hand[0]),
        Some("cheat-redundant")
    );
    assert_eq!(
        g.cheat_cast_problem(One, &g.player(One).hand[1]),
        Some("duplicate-engine")
    );
    p.hand.push(printed("Emrakul, the Aeons Torn"));
    let g = Game::new([p, Player::default()]);
    assert_eq!(g.cheat_cast_problem(One, &g.player(One).hand[0]), None);
    assert_eq!(g.hand_entry_choice(One, &g.player(One).hand[1..]), Some(1));
}

#[test]
fn cantripsAreToldApartFromLootingAndOtherSpells() {
    let mut p = deck(CHEAT_DECK);
    for (name, expected) in [
        ("Brainstorm", true),
        ("Ponder", true),
        ("Preordain", true),
        ("Opt", true),
        ("Lightning Bolt", false),
        ("Faithless Looting", false),
        ("Thoughtseize", false),
        ("Counterspell", false),
        ("Divination", false),
    ] {
        p.hand.push(printed(name));
        assert_eq!(p.hand.last().unwrap().is_cantrip(), expected, "{name}");
    }
}
#[test]
fn cantripsAreSavedOnlyWhenTheWinIsNear() {
    let mut p = deck(REANIMATOR);
    let mut q = Player::default();
    let likely = |p: &Player<'static>, q: &Player<'static>| {
        Game::new([p.clone(), q.clone()]).win_likely_soon(One)
    };
    assert!(!likely(&p, &q));
    p.put_in_play(installed_card("Griselbrand"));
    assert!(!likely(&p, &q));
    q.life = 5;
    assert!(likely(&p, &q));
    q.put_in_play(installed_card("Serra Angel"));
    assert!(!likely(&p, &q));
}
#[test]
fn aBlockerThatCannotBlockTheAttackerDoesNotStopTheWin() {
    let mut p = deck(REANIMATOR);
    let mut q = Player::default();
    q.life = 5;
    p.put_in_play(installed_card("Griselbrand"));
    q.put_in_play(installed_card("Grizzly Bears"));
    assert!(Game::new([p, q]).win_likely_soon(One));
}
#[test]
fn aWorkingOmniscienceWithAWinCardInHandIsAConfidentWin() {
    let mut p = deck(CHEAT_DECK);
    p.hand.push(printed("Emrakul, the Aeons Torn"));
    assert!(!Game::new([p.clone(), Player::default()]).win_likely_soon(One));
    p.put_in_play(installed_card("Omniscience"));
    assert!(Game::new([p, Player::default()]).win_likely_soon(One));
}
#[test]
fn removeDeckAllDoesNotHideAComboPieceFromFlatMc() {
    let mut p = deck(REANIMATOR);
    p.hand.push(printed("Faithless Looting"));
    let c = &p.hand[0];
    if forge_native::deck_ai::Hints::read(c.script).ai {
        assert!(p.deck_plan.overrides_ai_removal(c));
    }
    p.hand.push(printed("Swamp"));
    assert!(!p.deck_plan.overrides_ai_removal(&p.hand[1]));
}
#[test]
fn comboPiecesAreNotRemovedFromTheDeckWhenFlatMcIsOn() {
    use forge_native::{deck_ai::AiMode, recognizer::Recognizer};
    let review = Recognizer::new(super::print_database(), super::card_database());
    let list = REANIMATOR
        .iter()
        .filter(|(n, _)| *n != "Cabal Therapy")
        .map(|(n, count)| format!("{count} {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let complains = |mode| {
        review
            .ai_deck_complaints(&list, mode, false)
            .unwrap()
            .values()
            .flatten()
            .any(|s| forge_native::card_request::Request::parse(s).name == "Faithless Looting")
    };
    assert!(
        forge_native::deck_ai::Hints::read(printed("Faithless Looting").script)
            .removed_from_ai("Faithless Looting", false)
    );
    assert!(complains(AiMode::Heuristic));
    assert!(!complains(AiMode::FlatMonteCarlo));
}

fn strategy_deck(label: &str) -> Player<'static> {
    let list = include_str!("../../fixtures/strategy-decks.tsv")
        .lines()
        .map(|line| line.split('\t'))
        .find(|fields| fields.clone().next() == Some(label))
        .unwrap()
        .nth(1)
        .unwrap();
    let entries: Vec<_> = list
        .split('|')
        .map(|s| {
            let (n, name) = s.split_once(' ').unwrap();
            (name, n.parse().unwrap())
        })
        .collect();
    deck(&entries)
}

#[test]
fn ordinaryDecksAreNotComboDecks() {
    let p = strategy_deck("ordinary");
    assert_eq!(p.deck_plan.scanned_cards, p.library.len());
    assert!(!p.deck_plan.has_combo());
}

#[test]
fn millListIsReadAsMill() {
    assert!(strategy_deck("mill").deck_plan.engines.mill.strength > 0);
}

#[test]
fn modernAffinityWithImproviseIsReadAsAffinity() {
    let p = strategy_deck("affinity");
    assert!(p.deck_plan.engines.affinity.strength > 0);
    assert_eq!(p.deck_plan.engines.artifacts.strength, 0);
}

#[test]
fn elvesWithOneCraterhoofAndTutorsAreReadAsGoWide() {
    let mut p = strategy_deck("elves");
    assert!(p.deck_plan.engines.wide.strength > 0);
    p.hand.push(printed("Green Sun's Zenith"));
    assert!(p.deck_plan.registered_piece(p.hand[0].name));
}

#[test]
fn aWideDeckWithOneFinisherAndNoTutorsIsNotGoWide() {
    assert_eq!(
        strategy_deck("wide-no-tutors")
            .deck_plan
            .engines
            .wide
            .strength,
        0
    );
}

#[test]
fn alurenListIsReadAsFreeCast() {
    let mut p = strategy_deck("aluren");
    assert!(p.deck_plan.engines.free.strength > 0);
    p.hand.push(printed("Acererak the Archlich"));
    assert!(p.deck_plan.registered_piece(p.hand[0].name));
}

#[test]
fn alurenInPlayWithACreatureToCastIsWorthMoreThanTheCardsApart() {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = Game::new([strategy_deck("aluren"), Player::default()]);
    let before = g.combo_progress(One);
    g.add_card_to_zone(One, PlayerZone::Hand, printed("Acererak the Archlich"));
    let held = g.combo_progress(One);
    g.add_card_to_zone(One, PlayerZone::Battlefield, printed("Aluren"));
    assert!(held > before);
    assert!(g.combo_progress(One) > held);
}

#[test]
fn mysticForgeListIsReadAsArtifactEngine() {
    let mut p = strategy_deck("mystic_forge");
    assert!(p.deck_plan.engines.artifacts.strength > 0);
    p.hand.push(printed("Manifold Key"));
    assert!(p.deck_plan.overrides_ai_removal(&p.hand[0]));
}

#[test]
fn artifactEnginesInPlayAreWorthMoreThanInHand() {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = Game::new([strategy_deck("mystic_forge"), Player::default()]);
    let mut in_hand = g.clone();
    in_hand.add_card_to_zone(One, PlayerZone::Hand, printed("Mystic Forge"));
    let held = in_hand.combo_progress(One);
    for n in ["Mystic Forge", "Paradox Engine"] {
        g.add_card_to_zone(One, PlayerZone::Battlefield, printed(n));
    }
    assert!(g.combo_progress(One) > held);
}

#[test]
fn millAffinityAndDredgeDecksAreRead() {
    assert!(strategy_deck("simple-mill").deck_plan.engines.mill.strength > 0);
    assert!(
        strategy_deck("simple-affinity")
            .deck_plan
            .engines
            .affinity
            .strength
            > 0
    );
    assert!(strategy_deck("dredge").deck_plan.dredge);
}

#[test]
fn dredgeTermPunishesDeckingTheAiItself() {
    let mut p = strategy_deck("dredge");
    p.hand = p.library.extract_if(.., |c| c.name != "Swamp").collect();
    p.library.truncate(8);
    p.deck_plan = DeckPlan::read(p.library.iter().chain(&p.hand), Setting::Auto);
    let g = Game::new([p, Player::default()]);
    assert!(g.player(One).deck_plan.dredge);
    assert!(g.combo_progress(One) < 0);
}

#[test]
fn mulliganNeverKeepsAHandWithoutLandsOrNearlyOnlyLands() {
    use forge_native::opening_hand::Library;
    let cards: Vec<_> = (0..40)
        .map(|i| installed_card(if i < 20 { "Mountain" } else { "Lightning Bolt" }))
        .collect();
    let plan = DeckPlan::read(cards.iter(), Setting::Auto);
    let lib = Library::new(cards.iter().map(|c| c.opening)).with_deck_plan(&plan);
    for (lands, keep) in [(0, false), (1, false), (6, false), (3, true)] {
        let hand: Vec<_> = (0..7)
            .map(|i| cards[if i < lands { 0 } else { 20 }].opening)
            .collect();
        assert_eq!(lib.keep(&hand, 0, true, plan.archetype, 4), keep);
    }
}

#[test]
fn sideboardingBringsInAnswersToWhatTheOpponentPlays() {
    let papers = |entries: &[(&str, usize)]| {
        entries
            .iter()
            .flat_map(|(name, n)| {
                std::iter::repeat_n(super::print_database().request(name).unwrap(), *n)
            })
            .collect::<Vec<_>>()
    };
    let main = papers(&[
        ("Lightning Bolt", 4),
        ("Goblin Guide", 4),
        ("Monastery Swiftspear", 4),
        ("Chain Lightning", 4),
        ("Searing Spear", 4),
        ("Skullcrack", 4),
        ("Rift Bolt", 4),
        ("Mountain", 24),
    ]);
    let side = papers(&[
        ("Ancient Grudge", 2),
        ("Pyroblast", 3),
        ("Anger of the Gods", 2),
    ]);
    let artifacts = papers(&[
        ("Ensnaring Bridge", 4),
        ("Smokestack", 2),
        ("Mother of Runes", 4),
        ("Wurmcoil Engine", 4),
        ("Chalice of the Void", 4),
        ("Sol Ring", 4),
        ("Mishra's Bauble", 4),
        ("Plains", 22),
    ]);
    let creatures = papers(&[
        ("Llanowar Elves", 4),
        ("Grizzly Bears", 4),
        ("Goblin Guide", 4),
        ("Delver of Secrets", 4),
        ("Serra Angel", 4),
        ("Mother of Runes", 4),
        ("Plains", 24),
    ]);
    let advise = |name, opponent: &[_]| {
        forge_native::sideboard::advise(
            card_database(),
            &main,
            &side,
            &[(name, opponent)],
            forge_native::sideboard::max_swaps_for(main.len()),
        )
        .unwrap()
    };
    let result = advise("Artifacts", &artifacts);
    assert!(!result.swaps.is_empty());
    for swap in result.swaps {
        assert_eq!(swap.incoming.print.name, "Ancient Grudge");
        assert_ne!(swap.outgoing.print.name, "Mountain");
    }
    assert_eq!(
        advise("Creatures", &creatures).swaps[0].incoming.print.name,
        "Anger of the Gods"
    );
}
