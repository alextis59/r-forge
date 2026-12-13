use super::*;
use forge_native::game::depths::PermanentRef;

pub(super) fn trait_edit_fixture() -> (Game<'static>, PermanentRef, Card<'static>) {
    let printed = forge_native::duel::parse_card(concat!(
        "Name:Grizzly Bears\n",
        "ManaCost:1 G\n",
        "Types:Creature Bear\n",
        "PT:2/2\n",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1\n",
        "R:Event$ DamageDone | Prevent$ True | ValidTarget$ Card.Self\n",
    ))
    .unwrap();
    let mut own = player();
    for name in ["Grizzly Bears", "Silvercoat Lion", "Mountain", "Mountain"] {
        own.put_in_play(installed_card(name));
    }
    let mut other = player();
    other.put_in_play(installed_card("Grizzly Bears"));
    let mut game = Game::new([own, other]);
    game.phase = Phase::Main1;
    let reference = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    (game, reference, printed)
}

#[test]
fn directAddAndRemove_ofStaticAndReplacement() {
    use forge_native::game::card_identity::PlayerZone::Hand;

    let (mut game, target, printed) = trait_edit_fixture();
    assert!(game.player(One).battlefield[0].card.anthems.is_empty());
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((2, 2))
    );
    let initial = game.copy_last_state_battlefield();
    game.edit_intrinsic_traits(target, |rules| *rules.anthems = printed.anthems.clone())
        .unwrap();
    let live = &game.player(One).battlefield;
    assert_eq!(live[0].card.anthems, printed.anthems);
    assert!(initial[0].1.card.anthems.is_empty());
    assert_eq!(live[0].power_toughness(), Some((3, 2)));
    assert_eq!(live[1].power_toughness(), Some((3, 2)));
    assert_eq!(
        game.player(Two).battlefield[0].power_toughness(),
        Some((2, 2))
    );
    game.edit_intrinsic_traits(target, |rules| *rules.anthems = Default::default())
        .unwrap();
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((2, 2))
    );

    assert!(
        game.player(One).battlefield[0]
            .card
            .self_damage_prevention
            .is_empty()
    );
    game.edit_intrinsic_traits(target, |rules| {
        *rules.self_damage_prevention = printed.self_damage_prevention.clone();
    })
    .unwrap();
    assert_eq!(
        game.copy_last_state_battlefield()[0]
            .1
            .card
            .self_damage_prevention,
        printed.self_damage_prevention
    );
    game.add_card_to_zone(One, Hand, installed_card("Lightning Bolt"));
    game.cast_main(0, target.target()).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[0].id, target.id);
    assert_eq!(game.player(One).battlefield[0].marked_damage(), 0);
    game.edit_intrinsic_traits(target, |rules| {
        *rules.self_damage_prevention = Default::default()
    })
    .unwrap();
    game.add_card_to_zone(One, Hand, installed_card("Lightning Bolt"));
    game.cast_main(0, target.target()).unwrap();
    game.resolve_top().unwrap();
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .all(|body| body.id != target.id)
    );
}

#[test]
fn everyOtherMutatorOfTheCachedListsInvalidatesTheCache() {
    let (mut game, target, printed) = trait_edit_fixture();
    let anthem = &printed.anthems[0];
    let prevention = printed.self_damage_prevention[0];
    let alternate = forge_native::game::SelfDamagePrevention {
        maximum: Some(3),
        ..prevention
    };
    game.edit_intrinsic_traits(target, |rules| {
        *rules.anthems = [anthem.clone(), anthem.clone()].into();
        *rules.self_damage_prevention = [prevention, alternate].into();
    })
    .unwrap();
    let primed = game.copy_last_state_battlefield();
    assert_eq!(primed[0].1.card.anthems.len(), 2);
    assert_eq!(primed[0].1.card.self_damage_prevention.len(), 2);
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((4, 2))
    );
    game.edit_intrinsic_traits(target, |rules| {
        // Remove one ability instance while retaining the other identical instance.
        *rules.anthems = rules.anthems[1..].into();
    })
    .unwrap();
    let current = game.copy_last_state_battlefield();
    assert_eq!(
        current[0].1.card.anthems.as_ref(),
        std::slice::from_ref(anthem)
    );
    assert_eq!(
        current[0].1.card.self_damage_prevention.as_ref(),
        &[prevention, alternate]
    );
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((3, 2))
    );
    game.edit_intrinsic_traits(target, |rules| {
        *rules.anthems = Default::default();
        *rules.self_damage_prevention = rules.self_damage_prevention[1..].into();
    })
    .unwrap();
    let current = game.copy_last_state_battlefield();
    assert!(current[0].1.card.anthems.is_empty());
    assert_eq!(
        current[0].1.card.self_damage_prevention.as_ref(),
        &[alternate]
    );
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((2, 2))
    );
    assert_eq!(
        primed[0].1.card.anthems.as_ref(),
        &[anthem.clone(), anthem.clone()]
    );
    assert_eq!(
        primed[0].1.card.self_damage_prevention.as_ref(),
        &[prevention, alternate]
    );
}

#[test]
fn copyFrom_bumpsVersionsSoCopiedTraitsAreSeen() {
    use forge_native::game::{
        board_ability::{Play, Targets},
        depths::PermanentRef,
    };

    let mut player = player();
    for name in [
        "Mirage Mirror",
        "Lord of Atlantis",
        "Tranquil Cove",
        "Serra Angel",
        "Merfolk of the Pearl Trident",
        "Island",
        "Island",
        "Island",
        "Island",
        "Island",
        "Island",
    ] {
        player.put_in_play(installed_card(name));
    }
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    let board = &game.player(One).battlefield;
    let physical = board[0].card.game_id;
    let mirror = PermanentRef {
        controller: One,
        id: board[0].id,
    };
    let templates = [1, 2, 3].map(|index| PermanentRef {
        controller: One,
        id: board[index].id,
    });
    assert!(board[0].card.anthems.is_empty());
    assert!(board[0].card.tap_on_entry.is_none());
    assert_eq!(board[4].power_toughness(), Some((2, 2)));
    let trace = |game: &Game, step| {
        let board = &game.player(One).battlefield;
        let current = &board[0].card;
        println!(
            "TRACE permanent-copy|{step}|{}|{}|{}|{}|{}|{}|{}",
            current.name,
            !current.anthems.is_empty(),
            current.tap_on_entry.is_some(),
            board[0].keywords().flying,
            board[0].has_vigilance(),
            board[4].power_toughness().unwrap().0,
            game.stack_size()
        );
    };
    trace(&game, "original");

    // Queue all activations while the original still has its copy ability.
    for target in templates.into_iter().rev() {
        game.activate_board_ability(Play {
            source: mirror,
            ability: 0,
            targets: Targets::One(target),
        })
        .unwrap();
    }
    for (step, name, anthem, replacement, merfolk_power) in [
        ("lord", "Lord of Atlantis", true, false, 3),
        ("cove", "Tranquil Cove", false, true, 2),
        ("angel", "Serra Angel", false, false, 2),
    ] {
        game.resolve_top().unwrap();
        let board = &game.player(One).battlefield;
        let copy = &board[0].card;
        let fresh = installed_card(name);
        assert_eq!(copy.name, name);
        assert_eq!(copy.game_id, physical);
        assert_eq!(!copy.anthems.is_empty(), anthem);
        assert_eq!(copy.anthems, fresh.anthems);
        assert_eq!(copy.tap_on_entry.is_some(), replacement);
        assert_eq!(copy.tap_on_entry, fresh.tap_on_entry);
        assert_eq!(board[0].keywords().flying, fresh.keywords.flying);
        assert_eq!(board[0].has_vigilance(), fresh.keywords.vigilance);
        assert_eq!(
            board[4].power_toughness(),
            Some((merfolk_power, merfolk_power))
        );
        trace(&game, step);
    }
    game.phase = Phase::End;
    game.advance().unwrap();
    let restored = &game.player(One).battlefield[0].card;
    assert_eq!(restored.name, "Mirage Mirror");
    assert_eq!(restored.game_id, physical);
    assert_eq!(
        restored.board_abilities,
        installed_card("Mirage Mirror").board_abilities
    );
    trace(&game, "cleanup");
}

#[test]
fn mutatingAReturnedCachedListMustNotPoisonTheCache() {
    use forge_native::game::card_identity::PlayerZone::Battlefield;
    use std::sync::Arc;
    let mut game = Game::new([player(), player()]);
    let lord = game.add_card_to_zone(One, Battlefield, installed_card("Lord of Atlantis"));
    game.add_card_to_zone(
        One,
        Battlefield,
        installed_card("Merfolk of the Pearl Trident"),
    );
    let mut snapshot = game.copy_last_state_battlefield();
    let (_, body) = snapshot
        .iter_mut()
        .find(|(_, b)| b.card.game_id == Some(lord))
        .unwrap();
    let live = game.card_by_id(lord).unwrap();
    assert!(!live.anthems.is_empty());
    assert!(Arc::ptr_eq(&body.card.anthems, &live.anthems));

    Arc::make_mut(&mut body.card.anthems)[0].power = 99;
    body.card.anthems = Arc::default();
    game.check_state_effects();
    let now = game.card_by_id(lord).unwrap();
    assert_eq!(now.anthems, installed_card("Lord of Atlantis").anthems);
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((2, 2))
    );
    assert_coherent_all(&game);
}

#[test]
fn humility_removesAndRestoresKeywordsAndAbilities() {
    use forge_native::game::{Destination, card_identity::PlayerZone::Battlefield};
    let mut game = Game::new([player(), player()]);
    game.add_card_to_zone(One, Battlefield, installed_card("Serra Angel"));
    let angel = &game.player(One).battlefield[0];
    assert!(angel.keywords().flying && angel.has_vigilance());
    assert_eq!(angel.power_toughness(), Some((4, 4)));
    game.add_card_to_zone(One, Battlefield, installed_card("Humility"));
    let angel = &game.player(One).battlefield[0];
    assert!(!angel.keywords().flying && !angel.has_vigilance());
    assert_eq!(angel.power_toughness(), Some((1, 1)));
    assert_coherent_all(&game);

    let source = game.player(One).battlefield[1].id;
    game.move_from_battlefield(One, source, Destination::Graveyard)
        .unwrap();
    game.check_state_effects();
    let angel = &game.player(One).battlefield[0];
    assert!(angel.keywords().flying && angel.has_vigilance());
    assert_eq!(angel.power_toughness(), Some((4, 4)));
    assert_coherent_all(&game);
}

#[test]
fn etbCounters_andCounterDoubling() {
    let mut p = player();
    for name in ["Kalonian Hydra", "Doubling Season", "Kalonian Hydra"] {
        p.hand.push(installed_card(name));
    }
    let mut game = Game::new([p, player()]);
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 4);
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(game.player(One).battlefield[2].plus_one_counters, 8);

    assert_coherent_all(&game);
}

#[test]
fn multiStateCards_cacheMatchesGroundTruthInEveryState() {
    use forge_native::game::{card_identity::PlayerZone, split_card::Half};

    for (name, face_count) in [
        ("Fire // Ice", 3),
        ("Bonecrusher Giant", 2),
        ("Agadeem's Awakening", 2),
        ("The Eldest Reborn", 1),
        ("Jace Beleren", 1),
        ("Invasion of Zendikar", 2),
        ("Grizzly Bears", 1),
    ] {
        for zone in [
            PlayerZone::Battlefield,
            PlayerZone::Hand,
            PlayerZone::Graveyard,
        ] {
            let mut game = Game::new([player(), player()]);
            let loaded = installed_card(name);
            let id = if zone == PlayerZone::Battlefield {
                game.add_scenario_battlefield_card(One, loaded)
            } else {
                game.add_card_to_zone(One, zone, loaded)
            };
            let live = game.card_by_id(id).expect("card in its scenario zone");
            let mut rebuilt = installed_card(name);
            rebuilt.owner = live.owner;
            rebuilt.graveyard_id = live.graveyard_id;
            assert_eq!(live, &rebuilt, "{name} in {zone:?}");

            let states = [
                live.split_half(Half::Left),
                live.split_half(Half::Right),
                live.adventure_spell(),
                live.other_face(),
            ];
            let rebuilt_states = [
                rebuilt.split_half(Half::Left),
                rebuilt.split_half(Half::Right),
                rebuilt.adventure_spell(),
                rebuilt.other_face(),
            ];
            assert_eq!(1 + states.iter().flatten().count(), face_count, "{name}");
            for (state, fresh) in states.iter().zip(&rebuilt_states) {
                assert_eq!(state, fresh, "{name} in {zone:?}");
            }
        }
    }
}

fn assert_coherent_all(game: &Game) {
    // Compare live static and replacement definitions against an independent script
    // compilation. Native cards share one definition for both Java rules-host views.
    let players = [One, Two].map(|seat| {
        let mut p = player();
        for b in &game.player(seat).battlefield {
            let mut fresh = forge_native::duel::parse_card(b.card.script).unwrap();
            fresh.owner = b.card.owner;
            p.put_in_play(fresh);
        }
        p
    });
    let rebuilt = Game::before_first_upkeep(players, game.active);
    for seat in [One, Two] {
        let p = game.player(seat);
        let fresh_board = &rebuilt.player(seat).battlefield;
        assert_eq!(p.battlefield.len(), fresh_board.len());
        for (live, fresh) in p.battlefield.iter().zip(fresh_board) {
            assert_eq!(
                live.card, fresh.card,
                "{} on the battlefield",
                live.card.name
            );
        }
        let cards = p
            .hand
            .iter()
            .chain(&p.library)
            .chain(&p.graveyard)
            .chain(&p.exile)
            .chain(&p.command_zone)
            .chain(game.stack_cards_of(seat));
        for live in cards {
            let mut fresh = forge_native::duel::parse_card(live.script).unwrap();
            fresh.graveyard_id = live.graveyard_id;
            fresh.exile_id = live.exile_id;
            fresh.owner = live.owner;
            assert_eq!(live, &fresh);
        }
    }
}

#[test]
fn randomizedFuzz_cachesStayCoherent() {
    use super::java_random::JavaRandom;
    use forge_native::game::{
        Destination,
        card_identity::CardId,
        depths::PermanentRef,
        modular::Amount,
        rule_counters::{Kind, Replacement},
    };
    use std::collections::{HashMap, HashSet};

    let pool = [
        "Grizzly Bears",
        "Serra Angel",
        "Lord of Atlantis",
        "Arcbound Worker",
        "Humility",
        "Blood Moon",
        "Urborg, Tomb of Yawgmoth",
        "Rest in Peace",
        "Authority of the Consuls",
        "Doubling Season",
        "Forest",
        "Command Tower",
        "Kalonian Hydra",
        "Jace Beleren",
        "Bonecrusher Giant",
        "Fire // Ice",
    ]
    .map(|name| (installed_card(name), card_database().get(name).unwrap()));
    let modular = Amount::Fixed(2);
    for seed in [1, 2, 3, 4] {
        let mut game = Game::new([player(), player()]);
        let mut rng = JavaRandom::new(seed);
        let mut intrinsic_modular = HashSet::new();
        let mut scripts = HashMap::new();
        let mut counters: HashMap<CardId, [u16; 3]> = HashMap::new();
        for step in 0..150 {
            let context = format!("seed={seed} step={step}");
            let seat = [One, Two][rng.next(2) as usize];
            let board: Vec<_> = [One, Two]
                .into_iter()
                .flat_map(|controller| {
                    game.player(controller).battlefield.iter().map(move |body| {
                        (
                            PermanentRef {
                                controller,
                                id: body.id,
                            },
                            body.card.game_id.unwrap(),
                        )
                    })
                })
                .collect();
            let pick = (!board.is_empty()).then(|| board[rng.next(board.len() as i32) as usize]);
            let action = rng.next(8);
            match (action, pick) {
                (0..=2, _) | (_, None) => {
                    let (card, script) = &pool[rng.next(pool.len() as i32) as usize];
                    let id = game.add_scenario_battlefield_card(seat, card.clone());
                    scripts.insert(id, *script);
                }
                (3..=4, Some((target, _))) => {
                    let destination = if action == 3 {
                        Destination::Graveyard
                    } else if rng.next(2) != 0 {
                        Destination::Exile
                    } else {
                        Destination::Hand
                    };
                    game.move_from_battlefield(target.controller, target.id, destination)
                        .unwrap();
                }
                (5, Some((target, id))) => {
                    let kind = rng.next(3) as usize;
                    game.add_scenario_rule_counter(
                        target,
                        [Kind::Shield, Kind::Stun, Kind::Finality][kind],
                    )
                    .unwrap();
                    counters.entry(id).or_default()[kind] += 1;
                }
                (6, Some((target, id))) => {
                    let body = game.card_by_id(id).unwrap();
                    if body.has_type("Creature") {
                        let enabled = !body.modular.contains(&modular);
                        if enabled {
                            intrinsic_modular.insert(id);
                        } else {
                            intrinsic_modular.remove(&id);
                        }
                        game.set_intrinsic_modular(target, modular, enabled)
                            .unwrap();
                    }
                }
                _ => {}
            }
            game.check_state_effects();

            let compile = |live: &Card<'static>| {
                let id = live.game_id.unwrap();
                let mut printed = forge_native::duel::parse_card(scripts[&id]).unwrap();
                if intrinsic_modular.contains(&id) {
                    printed.modular = printed.modular.iter().copied().chain([modular]).collect();
                }
                printed.owner = live.owner;
                printed.graveyard_id = live.graveyard_id;
                printed.exile_id = live.exile_id;
                printed
            };
            let mut snapshot = game.copy_last_state_battlefield();
            snapshot.sort_by_key(|(_, body)| body.card.game_id);
            assert_eq!(
                snapshot.len(),
                game.player(One).battlefield.len() + game.player(Two).battlefield.len(),
                "{context}"
            );
            assert!(
                snapshot
                    .windows(2)
                    .all(|pair| pair[0].1.card.game_id != pair[1].1.card.game_id),
                "{context}"
            );
            let mut rebuilt = Game::new([player(), player()]);
            let paired: Vec<_> = snapshot
                .iter()
                .map(|(controller, body)| {
                    let fresh =
                        rebuilt.add_scenario_battlefield_card(*controller, compile(&body.card));
                    (body, fresh)
                })
                .collect();
            rebuilt.check_state_effects();
            for (saved, fresh) in paired {
                let live = game.card_by_id(saved.card.game_id.unwrap()).unwrap();
                assert_eq!(&saved.card, live, "snapshot differed {context}");
                assert!(
                    rebuilt.card_by_id(fresh) == Some(live),
                    "fresh rules for {} differed {context}",
                    live.display_name()
                );
                let [shield, stun, finality] = counters
                    .get(&live.game_id.unwrap())
                    .copied()
                    .unwrap_or_default();
                let expected = [
                    (Replacement::Damage, shield),
                    (Replacement::Destruction, shield),
                    (Replacement::Untap, stun),
                    (Replacement::Graveyard, finality),
                ]
                .into_iter()
                .filter_map(|(rule, count)| (count > 0).then_some(rule));
                assert!(
                    saved.rule_counter_replacements().eq(expected),
                    "counter replacements differed {context}"
                );
            }
            for seat in [One, Two] {
                let p = game.player(seat);
                for live in p.hand.iter().chain(&p.graveyard).chain(&p.exile) {
                    assert_eq!(&compile(live), live, "off-board rules differed {context}");
                }
            }
        }
    }
}

#[test]
fn etb_selfReplacement_landEntersTapped() {
    let mut p = player();
    p.hand
        .extend([installed_card("Tranquil Cove"), installed_card("Forest")]);
    let mut game = Game::new([p, player()]);
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert!(game.player(One).battlefield[0].tapped);
    assert!(!game.player(One).battlefield[1].tapped);
    assert_coherent_all(&game);
}
#[test]
fn etb_replacementFromAnotherPermanent_appliesOnlyToOpponentCreatures() {
    let mut p = player();
    let mut q = player();
    p.put_in_play(installed_card("Authority of the Consuls"));
    p.hand.push(installed_card("Grizzly Bears"));
    q.hand.extend([
        installed_card("Grizzly Bears"),
        installed_card("Grizzly Bears"),
    ]);
    let mut game = Game::new([p, q]);
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.put_from_hand_onto_battlefield(Two, 0).unwrap();
    assert!(!game.player(One).battlefield[1].tapped);
    assert!(game.player(Two).battlefield[0].tapped);
    let id = game.player(One).battlefield[0].id;
    game.move_from_battlefield(One, id, forge_native::game::Destination::Graveyard)
        .unwrap();
    game.put_from_hand_onto_battlefield(Two, 0).unwrap();
    assert!(!game.player(Two).battlefield[1].tapped);
    assert_coherent_all(&game);
}

fn zones_game() -> (
    forge_native::game::Game<'static>,
    Vec<forge_native::game::card_identity::CardId>,
) {
    use forge_native::game::{
        Game, Player,
        Seat::{One, Two},
        card_identity::PlayerZone::*,
    };
    let mut g = Game::new([Player::default(), Player::default()]);
    let mut expected = Vec::new();
    for seat in [One, Two] {
        let mut ids = Vec::new();
        for (zone, name) in [
            (Hand, "Grizzly Bears"),
            (Hand, "Forest"),
            (Library, "Serra Angel"),
            (Library, "Forest"),
            (Graveyard, "Lord of Atlantis"),
            (Exile, "Tranquil Cove"),
            (Battlefield, "Grizzly Bears"),
            (Battlefield, "Command Tower"),
        ] {
            ids.push(g.add_card_to_zone(seat, zone, super::installed_card(name)));
        }
        expected.extend([4, 0, 1, 2, 3, 6, 7, 5].map(|i| ids[i]));
    }
    (g, expected)
}

#[test]
fn getCardsInGame_sameCardsAndOrderAsForEachCardInGame() {
    let (g, expected) = zones_game();
    let visited: Vec<_> = g.cards_in_game().map(|c| c.game_id.unwrap()).collect();
    assert_eq!(visited, expected);
    assert_eq!(g.all_card_ids().to_vec(), visited);
}

fn phased_bear(
    g: &mut forge_native::game::Game<'static>,
) -> forge_native::game::card_identity::CardId {
    use forge_native::game::{
        Seat::One, card_identity::PlayerZone::Battlefield, depths::PermanentRef,
    };
    let id = g.add_card_to_zone(One, Battlefield, super::installed_card("Grizzly Bears"));
    let permanent = g.player(One).battlefield.last().unwrap().id;
    g.phase_out(PermanentRef {
        controller: One,
        id: permanent,
    })
    .unwrap();
    id
}

#[test]
fn getCardsInGame_withPhasedOutCreature() {
    let (mut g, _) = zones_game();
    let phased = phased_bear(&mut g);
    let visited: Vec<_> = g.cards_in_game().map(|c| c.game_id.unwrap()).collect();
    assert_eq!(g.all_card_ids().to_vec(), visited);
    assert!(visited.contains(&phased));
}

#[test]
fn getCardsInOwnedBy_stillIncludesPhasedOutPermanents() {
    use forge_native::game::{
        Seat::One,
        card_identity::PlayerZone::{Battlefield, Exile, Graveyard, Hand},
    };
    let (mut g, _) = zones_game();
    let hidden = phased_bear(&mut g);
    let zones = [Battlefield, Hand, Graveyard, Exile];
    let expected: Vec<_> = g
        .card_ids_including_phased(&zones)
        .iter()
        .filter(|&id| g.card_by_id(id).unwrap().owner == Some(One))
        .collect();
    assert!(expected.contains(&hidden));
    assert_eq!(g.card_ids_owned_by(&zones, One).to_vec(), expected);
    assert!(!g.card_ids_in_zones(&[Battlefield]).contains(&hidden));
}

#[test]
fn getCardsIn_variantsMatchTheDefinition() {
    use forge_native::game::{
        Seat::{One, Two},
        card_identity::PlayerZone::*,
    };
    let (g, _) = zones_game();
    for z in [Hand, Library, Graveyard, Exile, Battlefield] {
        let expected: Vec<_> = [One, Two]
            .into_iter()
            .flat_map(|seat| g.player(seat).card_ids_in_zone(z).to_vec())
            .collect();
        assert_eq!(g.card_ids_in_zones(&[z]).to_vec(), expected);
        let mut manual = Vec::new();
        for seat in [One, Two] {
            let p = g.player(seat);
            match z {
                Hand => manual.extend(p.hand.iter().map(|c| c.game_id.unwrap())),
                Library => manual.extend(p.library.iter().rev().map(|c| c.game_id.unwrap())),
                Graveyard => manual.extend(p.graveyard.iter().map(|c| c.game_id.unwrap())),
                Battlefield => manual.extend(p.battlefield.iter().map(|b| b.card.game_id.unwrap())),
                Exile => manual.extend(p.exile.iter().map(|c| c.game_id.unwrap())),
                Command | AttractionDeck | Junkyard => unreachable!(),
            }
        }
        assert_eq!(manual, expected);
    }
    assert_eq!(
        g.stack_card_ids().to_vec(),
        g.stack_cards()
            .map(|c| c.game_id.unwrap())
            .collect::<Vec<_>>()
    );
    let zones = [Hand, Battlefield, Graveyard];
    let g = &g;
    let expected = |order: &[_]| {
        order
            .iter()
            .flat_map(|&z| {
                [One, Two]
                    .into_iter()
                    .flat_map(move |s| g.player(s).card_ids_in_zone(z).to_vec())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(g.card_ids_in_zones(&zones).to_vec(), expected(&zones));
    assert_eq!(
        g.card_ids_in_zone_set(&zones.into()).to_vec(),
        expected(&[Hand, Graveyard, Battlefield])
    );
    assert!(g.card_ids_in_zone_set(&Default::default()).is_empty());
    let creatures = g
        .battlefield_ids_matching(|b| b.card.has_type("Creature"))
        .to_vec();
    let expected: Vec<_> = [One, Two]
        .into_iter()
        .flat_map(|s| {
            g.player(s)
                .battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some())
                .map(|b| b.card.game_id.unwrap())
        })
        .collect();
    assert_eq!(creatures, expected);
    let green = g
        .battlefield_ids_matching(|b| b.card.colors & 16 != 0)
        .to_vec();
    assert_eq!(
        green,
        g.card_ids_in_zones(&[Battlefield])
            .iter()
            .filter(|&id| g.card_by_id(id).unwrap().colors & 16 != 0)
            .collect::<Vec<_>>()
    );
}

#[test]
fn restInPeace_exilesInsteadOfGraveyard_andStopsWhenGone() {
    use forge_native::game::{Destination, card_identity::PlayerZone};
    let mut p = player();
    p.put_in_play(installed_card("Grizzly Bears"));
    p.put_in_play(installed_card("Rest in Peace"));
    let mut g = Game::new([p, player()]);
    let bear = g.player(One).battlefield[0].id;
    let rip = g.player(One).battlefield[1].id;
    g.check_state_effects();
    g.move_from_battlefield(One, bear, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(One).exile[0].name, "Grizzly Bears");
    g.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Grizzly Bears"),
    );
    let second = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, rip, Destination::Exile)
        .unwrap();
    g.check_state_effects();
    g.move_from_battlefield(One, second, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Grizzly Bears");
    // Confirm replacement and static rules for every card's current zone.
    assert_coherent_all(&g);
}

#[test]
fn copyLastState_hasSameCardsAsTheZone() {
    use forge_native::game::card_identity::PlayerZone::Battlefield;
    let (game, _) = zones_game();
    let snapshot = game.copy_last_state_battlefield();
    let ids: Vec<_> = snapshot
        .iter()
        .map(|(_, b)| b.card.game_id.unwrap())
        .collect();
    assert_eq!(ids, game.card_ids_in_zones(&[Battlefield]).to_vec());
}

#[test]
fn bloodMoon_landTypeChangeRemovesIntrinsicAbilitiesAndRestores() {
    use forge_native::game::{Destination, card_identity::PlayerZone::Battlefield};
    use forge_native::mana::Color;
    let mut game = Game::new([player(), player()]);
    game.add_card_to_zone(One, Battlefield, installed_card("Command Tower"));
    game.add_card_to_zone(One, Battlefield, installed_card("Forest"));
    assert!(!game.player(One).battlefield[0].card.has_type("Mountain"));
    game.add_card_to_zone(One, Battlefield, installed_card("Blood Moon"));
    let board = &game.player(One).battlefield;
    assert!(board[0].card.has_type("Mountain"));
    assert!(!board[1].card.has_type("Mountain"));
    let mana: Vec<_> = board[0].card.mana_abilities().collect();
    assert_eq!(mana.len(), 1);
    assert_eq!(mana[0].colors, 1 << Color::Red as u8);
    assert!(board[0].card.intrinsic_abilities_removed);
    assert_coherent_all(&game);
    game.move_from_battlefield(
        One,
        game.player(One).battlefield[2].id,
        Destination::Graveyard,
    )
    .unwrap();
    game.check_state_effects();
    let tower = &game.player(One).battlefield[0].card;
    assert!(!tower.has_type("Mountain"));
    assert!(!tower.intrinsic_abilities_removed);
    assert_coherent_all(&game);
}

#[test]
fn urborg_addsSwampToAllLands_andBloodMoonTimestampInteraction() {
    use forge_native::game::{Destination, card_identity::PlayerZone::Battlefield};
    let mut game = Game::new([player(), player()]);
    game.add_card_to_zone(One, Battlefield, installed_card("Forest"));
    game.add_card_to_zone(One, Battlefield, installed_card("Urborg, Tomb of Yawgmoth"));
    let forest = &game.player(One).battlefield[0].card;
    assert!(forest.has_type("Swamp"));
    assert_eq!(forest.mana_abilities().count(), 2);
    assert_coherent_all(&game);
    game.add_card_to_zone(One, Battlefield, installed_card("Blood Moon"));
    let board = &game.player(One).battlefield;
    assert!(board[1].card.has_type("Mountain"));
    assert!(!board[0].card.has_type("Swamp"));
    assert_eq!(board[0].card.mana_abilities().count(), 1);
    let moon = board[2].id;
    assert_coherent_all(&game);
    game.move_from_battlefield(One, moon, Destination::Graveyard)
        .unwrap();
    game.check_state_effects();
    assert!(game.player(One).battlefield[0].card.has_type("Swamp"));
    assert_coherent_all(&game);
}

#[path = "../scenarios/card_validity.rs"]
mod validity_fixture;

#[test]
fn isValid_parsedRestrictionCacheEqualsLegacyParsing() {
    validity_fixture::run(
        super::card_database(),
        |round, restriction, actual, expected| {
            assert_eq!(actual, expected, "round {round}, restriction {restriction}");
        },
    )
    .unwrap();
}

#[test]
fn humility_removesIntrinsicReplacementEffectsAndRestoresThem() {
    use forge_native::game::{Destination, card_identity::PlayerZone::Battlefield};
    let mut game = Game::new([player(), player()]);
    game.add_card_to_zone(One, Battlefield, installed_card("Arcbound Worker"));
    let replacements = game.player(One).battlefield[0].card.modular_instances();
    assert!(replacements > 0);
    game.add_card_to_zone(One, Battlefield, installed_card("Humility"));
    assert_coherent_all(&game);
    let source = game.player(One).battlefield[1].id;
    game.move_from_battlefield(One, source, Destination::Graveyard)
        .unwrap();
    game.check_state_effects();
    assert_eq!(
        game.player(One).battlefield[0].card.modular_instances(),
        replacements
    );
    assert_coherent_all(&game);
}

#[test]
fn shieldStunFinalityCounters_areHiddenCacheInputs() {
    use forge_native::game::{
        card_identity::PlayerZone,
        depths::PermanentRef,
        rule_counters::{Kind, Replacement},
    };
    let mut game = Game::new([player(), player()]);
    game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Grizzly Bears"),
    );
    let target = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    let rules = |g: &Game| {
        g.player(One).battlefield[0]
            .rule_counter_replacements()
            .collect::<Vec<_>>()
    };
    let initial = rules(&game);
    assert!(initial.is_empty());
    assert_coherent_all(&game);
    for (counter, added) in [
        (
            Kind::Shield,
            &[Replacement::Damage, Replacement::Destruction][..],
        ),
        (Kind::Stun, &[Replacement::Untap][..]),
        (Kind::Finality, &[Replacement::Graveyard][..]),
    ] {
        let before = rules(&game);
        assert_eq!(game.put_rule_counters(target, counter, 1).unwrap(), 1);
        assert!(rules(&game).len() > before.len());
        assert_eq!(rules(&game), added);
        assert_coherent_all(&game);
        assert_eq!(game.remove_rule_counters(target, counter, 1).unwrap(), 1);
        assert_eq!(rules(&game), before);
        assert_coherent_all(&game);
    }
    assert_eq!(rules(&game), initial);
}

#[test]
fn combat_simulationCopyDoesNotTouchViews_realCombatDoes() {
    use forge_native::game::{BlockDeclaration, depths::PermanentRef};
    let mut game = combat_board(&[BEARS], &[BEARS]);
    game.advance().unwrap();
    let a = game.player(One).battlefield[0].id;
    let b = game.player(Two).battlefield[0].id;
    let mut simulation = BlockDeclaration::new(One);
    simulation.add_attacker(a);
    assert!(simulation.is_attacking(a));
    assert!(!game.player(One).battlefield[0].is_attacking());

    game.declare_attackers(&[0], |_| false).unwrap();
    assert!(game.player(One).battlefield[0].is_attacking());
    let mut real = game.block_declaration();
    real.add_blocker(a, b).unwrap();
    game.preview_block_declaration(&real).unwrap();
    assert!(game.player(Two).battlefield[0].is_blocking());
    real.remove_block_assignment(a, b);
    game.preview_block_declaration(&real).unwrap();
    assert!(!game.player(Two).battlefield[0].is_blocking());
    real.add_blocker(a, b).unwrap();
    game.preview_block_declaration(&real).unwrap();
    real.undo_blocking_assignment(b);
    game.preview_block_declaration(&real).unwrap();
    assert!(!game.player(Two).battlefield[0].is_blocking());
    game.remove_combatant(PermanentRef {
        controller: One,
        id: a,
    });
    assert!(!game.player(One).battlefield[0].is_attacking());
}

#[test]
fn combat_removalAfterCombatWasUninstalled_mustNotLeaveStaleAttackingFlag() {
    use forge_native::game::depths::PermanentRef;
    let mut game = combat_board(&[BEARS], &[]);
    game.advance().unwrap();
    let a = game.declare_attackers(&[0], |_| false).unwrap()[0];
    assert!(game.player(One).battlefield[0].is_attacking());
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::CombatEnd);
    game.advance().unwrap();
    game.remove_combatant(PermanentRef {
        controller: One,
        id: a,
    });
    assert!(!game.player(One).battlefield[0].is_attacking());
}
