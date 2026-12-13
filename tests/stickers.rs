use forge_native::{
    catalog::Catalog,
    deck::DeckList,
    duel::{parse_card, read_deck_list_with},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
    },
    sticker::Sheet,
};
use std::sync::{Arc, OnceLock};
fn db() -> &'static Catalog {
    static DB: OnceLock<Catalog> = OnceLock::new();
    DB.get_or_init(|| Catalog::installed().unwrap())
}
fn card(name: &str) -> Card<'static> {
    parse_card(db().get(name).unwrap()).unwrap()
}
fn game(board: &[&str], hand: &[&str]) -> Game<'static> {
    game_with_library(board, hand, &[])
}
fn game_with_library(board: &[&str], hand: &[&str], library: &[&str]) -> Game<'static> {
    sticker_game(board, hand, library, &[], &[])
}
fn sticker_game(
    board: &[&str],
    hand: &[&str],
    library: &[&str],
    opposing_board: &[&str],
    opposing_library: &[&str],
) -> Game<'static> {
    let mut p = Player::default();
    p.library = library.iter().rev().map(|n| card(n)).collect();
    for &n in board {
        p.put_in_play(card(n));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(db().get("Eldrazi Guacamole Tightrope").unwrap()).unwrap(),
        )],
        42,
    );
    let mut q = Player::default();
    q.hand.push(card("Stifle"));
    q.library = opposing_library.iter().rev().map(|n| card(n)).collect();
    for &n in opposing_board {
        q.put_in_play(card(n));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn word(
    g: &Game,
    target: PermanentRef,
    name: &str,
    position: usize,
) -> forge_native::game::stickers::Placement {
    let id = g
        .available_stickers(One, 0)
        .into_iter()
        .find(|(_, s)| s.word == name)
        .unwrap()
        .0;
    forge_native::game::stickers::Placement {
        id,
        target,
        position,
    }
}

#[test]
fn pin_collection_uses_the_x_paid_for_its_free_sticker() {
    use forge_native::game::stickers::Placement;
    for (x, accepted) in [(0, false), (1, false), (2, true), (3, true)] {
        let mut p = Player::default();
        p.reveal_sticker_sheets(
            vec![Arc::new(
                Sheet::parse(db().get("Ancestral Hot Dog Minotaur").unwrap()).unwrap(),
            )],
            42,
        );
        for _ in 0..4 {
            p.put_in_play(card("Plains"));
        }
        p.hand.push(card("Pin Collection"));
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.cast_from_x(CastFrom::Hand(0), Target::None, x).unwrap();
        g.resolve_top().unwrap();
        let id = g
            .available_stickers(One, u16::MAX)
            .into_iter()
            .find(|(_, s)| s.keywords == "Afflict:2")
            .unwrap()
            .0;
        let target = PermanentRef {
            controller: One,
            id: 4,
        };
        let choice = Placement {
            id,
            target,
            position: 0,
        };
        assert_eq!(
            g.resolve_sticker_entry(&[Some(choice)], None).is_ok(),
            accepted,
            "X = {x}"
        );
        if !accepted {
            assert_eq!(g.stack_size(), 1);
            g.resolve_sticker_entry(&[None], None).unwrap();
        }
        let p = g.player(One);
        assert_eq!(p.tickets, 0);
        assert_eq!(
            p.battlefield[4].card.stickers().len(),
            usize::from(accepted)
        );
    }
}

#[test]
fn printed_and_sticker_afflict_trigger_once_each_for_multiple_blockers() {
    use forge_native::game::Attack;
    let mut p = Player::default();
    p.put_in_play(card("Khenra Eternal"));
    p.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(db().get("Ancestral Hot Dog Minotaur").unwrap()).unwrap(),
        )],
        42,
    );
    let mut q = Player::default();
    for name in ["Grizzly Bears", "Squire", "Island"] {
        q.put_in_play(card(name));
    }
    q.hand.push(card("Stifle"));
    let mut g = Game::new([p, q]);
    let id = g
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.keywords == "Afflict:2")
        .unwrap()
        .0;
    g.place_sticker(
        One,
        id,
        PermanentRef {
            controller: One,
            id: 0,
        },
        0,
        true,
    )
    .unwrap();
    assert!(
        forge_native::duel::choose_block_groups(&g, One, &[0]).unwrap()[0]
            .blockers
            .is_empty()
    );
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    let mut unblocked = g.clone();
    unblocked
        .declare_blocks_with_priority(&[Attack {
            attacker: 0,
            blockers: vec![],
        }])
        .unwrap();
    assert_eq!(unblocked.stack_size(), 0);
    g.declare_blocks_with_priority(&[Attack {
        attacker: 0,
        blockers: vec![0, 1],
    }])
    .unwrap();
    assert_eq!(g.stack_size(), 2);
    assert_eq!(g.player(Two).life, 20);
    g.move_from_battlefield(One, 0, Destination::Hand).unwrap();
    let mut countered = g.clone();
    let trigger = countered.abilities_on_stack().last().unwrap().id;
    countered
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
        .unwrap();
    countered.resolve_stack().unwrap();
    assert!([18, 19].contains(&countered.player(Two).life));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(
        g.player(One).hand[0]
            .afflict_abilities()
            .collect::<Vec<_>>(),
        [1]
    );
}

#[test]
fn vowel_effects_use_the_selected_word_and_can_be_declined() {
    for (name, life, mana, counters) in [
        ("_____ Goblin", 20, 4, 0),
        ("_____ Bird Gets the Worm", 24, 0, 0),
        ("_____-o-saurus", 20, 0, 4),
    ] {
        let mut g = game(&["Squire"], &[name]);
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
        let target = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[1].id,
        };
        let choice = word(&g, target, "Guacamole", 0);
        let mut declined = g.clone();
        declined.resolve_sticker_entry(&[None], None).unwrap();
        let p = declined.player(One);
        assert_eq!(
            (
                p.life,
                p.mana_pool.len(),
                p.battlefield[1].plus_one_counters
            ),
            (20, 0, 0)
        );
        assert_eq!(p.battlefield[1].card.display_name(), name);
        let mut wrong = choice;
        wrong.target.id = g.player(One).battlefield[0].id;
        assert!(g.resolve_sticker_entry(&[Some(wrong)], None).is_err());
        assert_eq!(g.stack_size(), 1);
        let mut bounced = g.clone();
        bounced
            .move_from_battlefield(One, target.id, Destination::Hand)
            .unwrap();
        bounced.resolve_stack().unwrap();
        assert_eq!(bounced.player(One).life, 20);
        assert!(bounced.player(One).mana_pool.is_empty());
        g.resolve_sticker_entry(&[Some(choice)], None).unwrap();
        let p = g.player(One);
        assert!(p.battlefield[1].card.display_name().contains("Guacamole"));
        assert_eq!(p.battlefield[1].plus_one_counters, counters);
        assert_eq!(p.life, life);
        assert_eq!(p.mana_pool.as_slice(), vec![8; mana]);
    }
}

#[test]
fn wizards_allow_selecting_and_ordering_the_looked_at_cards_atomically() {
    use forge_native::game::LibraryChoice;
    let mut g = game_with_library(
        &[],
        &["Wizards of the _____"],
        &["Forest", "Island", "Mountain", "Swamp", "Plains", "Squire"],
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let choice = word(
        &g,
        PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        },
        "Guacamole",
        0,
    );
    let placements = [Some(choice)];
    assert!(
        g.resolve_sticker_entry(
            &placements,
            Some(&LibraryChoice {
                keep: vec![1],
                rest: vec![2, 1, 0]
            })
        )
        .is_err()
    );
    assert!(g.player(One).battlefield[0].card.stickers().is_empty());
    assert_eq!(g.player(One).library.len(), 6);
    assert_eq!(g.stack_size(), 1);
    g.resolve_sticker_entry(
        &placements,
        Some(&LibraryChoice {
            keep: vec![1],
            rest: vec![3, 0, 2],
        }),
    )
    .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Island");
    let library: Vec<_> = g.player(One).library.iter().rev().map(|c| c.name).collect();
    assert_eq!(library, ["Plains", "Squire", "Swamp", "Forest", "Mountain"]);
}

#[test]
fn rocketship_can_use_either_or_both_placements_and_rejects_reuse() {
    let mut g = game(&[], &["_____ _____ Rocketship"]);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let host = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let first = word(&g, host, "Tightrope", 0);
    let second = word(&g, host, "Guacamole", 0);
    let mut second_only = g.clone();
    second_only
        .resolve_sticker_entry(&[None, Some(second)], None)
        .unwrap();
    assert_eq!(
        second_only.player(One).battlefield[0].card.display_name(),
        "Guacamole _____ Rocketship"
    );
    assert!(
        g.resolve_sticker_entry(&[Some(first), Some(first)], None)
            .is_err()
    );
    assert_eq!(g.player(One).battlefield[0].card.stickers().len(), 0);
    g.resolve_sticker_entry(&[Some(first), Some(second)], None)
        .unwrap();
    assert_eq!(
        g.player(One).battlefield[0].card.display_name(),
        "Tightrope Guacamole Rocketship"
    );
}

#[test]
fn crewed_rocketship_picks_the_first_best_letter_or_the_controllers_choice() {
    use forge_native::game::tap_creatures::Activation;
    let mut g = game(&["_____ _____ Rocketship", "Grizzly Bears"], &[]);
    let host = PermanentRef {
        controller: One,
        id: 0,
    };
    for name in ["Guacamole", "Eldrazi"] {
        let c = word(&g, host, name, 0);
        g.place_sticker(One, c.id, host, 0, false).unwrap();
    }
    g.activate_tapping_creatures(&Activation {
        source: host,
        creatures: vec![1],
    })
    .unwrap();
    g.resolve_stack().unwrap();
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    let mut manual = g.clone();
    assert!(manual.resolve_sticker_letter('9').is_err());
    manual.resolve_sticker_letter('z').unwrap();
    let body = &manual.player(One).battlefield[0];
    assert_eq!(body.chosen_letter, Some('Z'));
    assert_eq!(body.power_toughness(), Some((2, 3)));
    g.resolve_stack().unwrap();
    let body = &g.player(One).battlefield[0];
    assert_eq!(body.chosen_letter, Some('E'));
    assert_eq!(body.power_toughness(), Some((3, 4)));
}
#[test]
fn ticketomaton_entry_can_be_stifled_and_the_squire_receives_the_best_sticker_on_resolution() {
    let mut g = game(
        &["Squire", "Mountain", "Mountain", "Mountain"],
        &["Ticketomaton"],
    );
    g.gain_tickets(One, 2);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).tickets, 2);
    let mut stifled = g.clone();
    let target = stifled.stack_targets().next().unwrap().1;
    stifled.cast_without_paying(Two, 0, target).unwrap();
    stifled.resolve_stack().unwrap();
    assert_eq!(stifled.player(One).tickets, 2);
    assert!(
        stifled.player(One).battlefield[0]
            .card
            .stickers()
            .is_empty()
    );
    g.resolve_stack().unwrap();
    let p = g.player(One);
    assert_eq!(p.tickets, 0);
    assert_eq!(p.battlefield[0].power_toughness(), Some((5, 3)));
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].sticker_stats(), Some((5, 3)));
    g.move_from_graveyard(One, 0, Destination::Hand).unwrap();
    assert!(g.player(One).hand[0].sticker_stats().is_none());
}
#[test]
fn graveyard_sticker_charges_two_life_on_legal_cast_and_keeps_the_sticker_after_resolution() {
    let mut g = game(&["Grizzly Bears", "Forest", "Forest"], &[]);
    let target = PermanentRef {
        controller: One,
        id: 0,
    };
    let (id, _) = g
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.graveyard_life == Some(2))
        .unwrap();
    g.place_sticker(One, id, target, 0, true).unwrap();
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    let source = CastFrom::Graveyard(g.player(One).graveyard[0].graveyard_id.unwrap());
    let mut poor = g.clone();
    poor.set_life_total(One, 1);
    assert!(poor.cast_from(source, Target::None).is_err());
    assert!(poor.player(One).battlefield.iter().all(|b| !b.tapped));
    assert_eq!(poor.player(One).graveyard.len(), 1);
    g.cast_from(source, Target::None).unwrap();
    assert_eq!(g.player(One).life, 18);
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert_eq!(g.stack_cards().next().unwrap().stickers().len(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .last()
            .unwrap()
            .card
            .stickers()
            .len(),
        1
    );
}
#[test]
fn registered_sheets_stay_out_of_the_library_and_round_trip_with_their_own_section() {
    let input = "[Main]\n7 Forest\n[Stickers]\n1 Night Brushwagg Ringmaster\n1 Eldrazi Guacamole Tightrope\n1 Urza's Dark Cannonball\n";
    let resolve = |name: &str| parse_card(db().get(name).ok_or("missing card")?);
    let deck = read_deck_list_with(input, resolve).unwrap();
    assert_eq!(deck.main.len(), 7);
    assert_eq!(deck.stickers.len(), 3);
    let output = deck.to_dck(|c| c.name);
    let again = read_deck_list_with(&output, resolve).unwrap();
    assert_eq!(again.stickers.len(), 3);
    assert!(read_deck_list_with("[Main]\n7 Forest\n[Stickers]\n1 Forest", resolve).is_err());
    assert!(
        read_deck_list_with("[Main]\n7 Forest\n1 Eldrazi Guacamole Tightrope", resolve).is_err()
    );
    let mut p = Player::default();
    let pool = db()
        .sticker_sheets()
        .take(10)
        .map(|s| Arc::new(s.unwrap()))
        .collect::<Vec<_>>();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..64 {
        p.reveal_sticker_sheets(pool.clone(), seed);
        assert_eq!(p.sticker_sheets.len(), 3);
        assert!(
            p.sticker_sheets
                .iter()
                .map(|s| s.name)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == 3
        );
        seen.extend(p.sticker_sheets.iter().map(|s| s.name));
    }
    assert_eq!(seen.len(), 10);
    let empty: DeckList<Card> = DeckList::new("empty", Vec::new());
    assert!(!empty.to_dck(|c| c.name).contains("[Stickers]"));
}
#[test]
fn unpaid_expense_or_foreign_target_does_not_consume_the_slot_or_tickets() {
    let mut g = game(&["Grizzly Bears"], &[]);
    let choice = g
        .available_stickers(One, 10)
        .into_iter()
        .find(|(_, s)| s.stats == (5, 3))
        .unwrap()
        .0;
    let host = PermanentRef {
        controller: One,
        id: 0,
    };
    assert!(g.place_sticker(One, choice, host, 0, false).is_err());
    g.gain_tickets(One, 3);
    assert!(g.place_sticker(Two, choice, host, 0, true).is_err());
    assert!(
        g.place_sticker(
            One,
            choice,
            PermanentRef {
                controller: Two,
                id: 0
            },
            0,
            false
        )
        .is_err()
    );
    assert_eq!(g.player(One).tickets, 3);
    g.place_sticker(One, choice, host, 0, false).unwrap();
    assert!(g.place_sticker(One, choice, host, 0, true).is_err());
    assert_eq!(g.player(One).tickets, 0);
}

#[test]
fn a_sticker_grants_an_activated_ability_and_a_hidden_zone_removes_it() {
    use forge_native::game::board_ability::{Play, Targets};
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(db().get("Unhinged Beast Hunt").unwrap()).unwrap(),
        )],
        42,
    );
    p.put_in_play(card("Grizzly Bears"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let target = PermanentRef {
        controller: One,
        id: 0,
    };
    let (id, _) = g
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.slot == "STK7")
        .unwrap();
    g.place_sticker(One, id, target, 0, true).unwrap();
    let play = Play {
        source: target,
        ability: 0,
        targets: Targets::All,
    };
    assert_eq!(g.preferred_board_ability(One), Some(play));
    g.activate_board_ability(play).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    g.move_from_battlefield(One, 0, Destination::Hand).unwrap();
    assert!(g.player(One).hand[0].board_abilities.is_empty());
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 21);
}

#[test]
fn borrowed_activated_sticker_follows_forges_retention_across_control_changes() {
    use forge_native::game::board_ability::{Play, Targets};
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(db().get("Unhinged Beast Hunt").unwrap()).unwrap(),
        )],
        42,
    );
    p.put_in_play(card("Clandestine Chameleon"));
    p.put_in_play(card("Grizzly Bears"));
    let mut q = Player::default();
    q.hand = vec![card("Mind Control"), card("Mind Control")];
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let receiver = PermanentRef {
        controller: One,
        id: 0,
    };
    let donor = PermanentRef {
        controller: One,
        id: 1,
    };
    let id = g
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.board.is_some())
        .unwrap()
        .0;
    g.place_sticker(One, id, donor, 0, true).unwrap();
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: 1,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].card.board_abilities.len(), 1);
    let mut phased = g.clone();
    phased.phase_out(receiver).unwrap();
    let stolen = phased
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears")
        .unwrap()
        .id;
    phased
        .move_from_battlefield(Two, stolen, Destination::Hand)
        .unwrap();
    phased.phase_in(receiver).unwrap();
    assert_eq!(
        phased.player(One).battlefield[0].card.board_abilities.len(),
        1
    );
    g.activate_board_ability(Play {
        source: receiver,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 21);
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: 0,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let stolen = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Clandestine Chameleon")
        .unwrap();
    assert_eq!(stolen.card.board_abilities.len(), 1);
    assert!(stolen.card.stickers().is_empty());
    g.move_from_battlefield(Two, stolen.id, Destination::Hand)
        .unwrap();
    assert!(
        g.player(One)
            .hand
            .last()
            .unwrap()
            .board_abilities
            .is_empty()
    );
}

#[test]
fn scavenge_counts_power_from_a_sticker_that_survived_the_move_to_the_graveyard() {
    use forge_native::game::zone_counter::Source;
    let mut g = game(&["Slitherhead", "Grizzly Bears"], &[]);
    let (id, _) = g
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.stats == (5, 3))
        .unwrap();
    g.place_sticker(
        One,
        id,
        PermanentRef {
            controller: One,
            id: 0,
        },
        0,
        true,
    )
    .unwrap();
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    let dead = &g.player(One).graveyard[0];
    assert_eq!(dead.base_creature_stats(), Some((5, 3)));
    let yard = dead.graveyard_id.unwrap();
    g.activate_zone_counters(
        One,
        Source::Scavenge(yard),
        PermanentRef {
            controller: One,
            id: 1,
        },
        0,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].plus_one_counters, 5);
    assert_eq!(g.player(One).exile[0].base_creature_stats(), Some((5, 3)));
}

#[test]
fn deathtouch_and_lifelink_granted_together_apply_to_the_same_combat_damage() {
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(db().get("Contortionist Otter Storm").unwrap()).unwrap(),
        )],
        42,
    );
    p.put_in_play(card("Grizzly Bears"));
    let mut q = Player::default();
    q.put_in_play(card("Colossal Dreadmaw"));
    let mut g = Game::new([p, q]);
    let (id, _) = g
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.keywords == "Deathtouch,Lifelink")
        .unwrap();
    g.place_sticker(
        One,
        id,
        PermanentRef {
            controller: One,
            id: 0,
        },
        0,
        true,
    )
    .unwrap();
    g.phase = Phase::Combat;
    g.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(g.player(One).life, 22);
    assert_eq!(g.player(Two).graveyard[0].name, "Colossal Dreadmaw");
}

#[test]
fn the_owner_can_sticker_a_creature_an_opponent_controls_and_each_sheet_has_distinct_slots() {
    use forge_native::game::stickers::{Choices, Put};
    use forge_native::sticker::Kind;
    let sheet = Arc::new(Sheet::parse(db().get("Eldrazi Guacamole Tightrope").unwrap()).unwrap());
    let mut p = Player::default();
    let mut q = Player::default();
    p.reveal_sticker_sheets(vec![sheet.clone()], 1);
    q.reveal_sticker_sheets(vec![sheet], 1);
    p.put_in_play(card("Grizzly Bears"));
    q.hand.push(card("Mind Control"));
    let mut g = Game::new([p, q]);
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: 0,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let bear = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears")
        .unwrap()
        .id;
    let target = PermanentRef {
        controller: Two,
        id: bear,
    };
    let theirs = g.available_stickers(Two, 0)[0].0;
    assert!(g.place_sticker(Two, theirs, target, 0, false).is_err());
    let put = Put {
        choices: Choices::Creature,
        kind: Some(Kind::Name),
        optional: true,
        no_ticket_cost: false,
        max_tickets: None,
    };
    let (our_id, chosen) = g.choose_sticker(One, put).unwrap();
    assert_eq!(chosen, target);
    g.resolve_put_sticker(One, put).unwrap();
    assert_eq!(g.available_stickers(One, 0).len(), 5);
    assert_eq!(g.available_stickers(Two, 0).len(), 6);
    assert!(
        g.available_stickers(Two, 0)
            .iter()
            .any(|(id, _)| id.slot == our_id.slot)
    );
    g.move_from_battlefield(Two, bear, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand[0].display_name(), "Grizzly Bears");
    assert_eq!(g.available_stickers(One, 0).len(), 6);
}

fn permanent(controller: forge_native::game::Seat, id: u64) -> PermanentRef {
    PermanentRef { controller, id }
}

fn pt_placement(
    g: &Game,
    target: PermanentRef,
    slot: &str,
) -> forge_native::game::stickers::Placement {
    let (id, _) = g
        .available_stickers(One, u16::MAX)
        .into_iter()
        .find(|(_, s)| s.slot == slot)
        .unwrap();
    forge_native::game::stickers::Placement {
        id,
        target,
        position: 0,
    }
}

#[test]
fn ambassador_choices_use_current_stickers_and_survive_cleanup_only_on_the_same_object() {
    let mut g = sticker_game(
        &["Ambassador Blorpityblorpboop", "Sol Ring"],
        &["Reanimate"],
        &["Forest"; 4],
        &[],
        &["Island"; 4],
    );
    let amb = permanent(One, 0);
    let rock = permanent(One, 1);
    let pts = |g: &Game| {
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Ambassador Blorpityblorpboop")
            .and_then(|b| b.signed_power_toughness())
    };
    g.advance().unwrap();
    let mut accept = g.clone();
    accept.resolve_sticker_stats(true).unwrap();
    assert_eq!(pts(&accept), None);
    assert_eq!(
        accept.player(One).graveyard[0].name,
        "Ambassador Blorpityblorpboop"
    );
    let five = pt_placement(&g, rock, "STK10");
    g.place_sticker(One, five.id, rock, 0, true).unwrap();
    g.resolve_sticker_stats(true).unwrap();
    assert_eq!(pts(&g), Some((5, 3)));
    let four = pt_placement(&g, amb, "STK9");
    g.place_sticker(One, four.id, amb, 0, true).unwrap();
    assert_eq!(pts(&g), Some((1, 4)));
    g.advance().unwrap();
    while g.phase != Phase::Combat {
        g.advance().unwrap();
        g.resolve_stack().unwrap();
    }
    assert_eq!(g.active, Two);
    assert_eq!(pts(&g), Some((6, 7)));
    g.move_from_battlefield(One, rock.id, Destination::Hand)
        .unwrap();
    assert_eq!(pts(&g), Some((6, 7)));
    g.move_from_battlefield(One, amb.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(
        g.player(One).graveyard[0].base_creature_stats(),
        Some((1, 4))
    );
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    g.cast_without_paying(
        One,
        0,
        Target::Graveyard {
            owner: One,
            first: id,
            second: None,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(pts(&g), Some((1, 4)));
}

#[test]
fn finishing_move_uses_the_stickered_sources_power_and_survives_one_illegal_target() {
    let mut initial = sticker_game(
        &["Forest", "Forest", "Forest", "Grizzly Bears", "Sol Ring"],
        &["Finishing Move"],
        &[],
        &["Hill Giant"],
        &[],
    );
    let source = permanent(One, 3);
    let victim = permanent(Two, 0);
    let rock = permanent(One, 4);
    initial.gain_tickets(One, 1);
    initial
        .cast_target_clauses(
            One,
            CastFrom::Hand(0),
            &[&[source.target()], &[victim.target()]],
        )
        .unwrap();
    let sticker = pt_placement(&initial, source, "STK10");
    let mut grown = initial.clone();
    grown.resolve_sticker_spell(Some(sticker)).unwrap();
    assert!(grown.player(Two).battlefield.is_empty());
    assert_eq!(
        grown.player(One).battlefield[3].power_toughness(),
        Some((5, 3))
    );
    assert_eq!(grown.player(One).tickets, 0);
    let mut declined = initial.clone();
    declined.resolve_sticker_spell(None).unwrap();
    assert_eq!(declined.player(One).tickets, 3);
    assert_eq!(declined.player(Two).battlefield[0].marked_damage(), 2);
    for (remove_mine, remove_theirs) in [(true, false), (false, true), (true, true)] {
        let mut g = initial.clone();
        if remove_mine {
            g.move_from_battlefield(One, 3, Destination::Hand).unwrap();
        }
        if remove_theirs {
            g.move_from_battlefield(Two, 0, Destination::Hand).unwrap();
        }
        let placement = pt_placement(&g, rock, "STK9");
        g.resolve_sticker_spell(Some(placement)).unwrap();
        let resolved = !(remove_mine && remove_theirs);
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .find(|b| b.id == rock.id)
                .unwrap()
                .card
                .stickers()
                .len(),
            usize::from(resolved)
        );
        if !remove_theirs {
            assert_eq!(g.player(Two).battlefield[0].marked_damage(), 0);
        }
    }
}

#[test]
fn power_damage_spells_distinguish_the_damage_source_from_the_spell_and_can_be_retargeted_on_a_copy()
 {
    let mut g = sticker_game(
        &[
            "Forest",
            "Forest",
            "Forest",
            "Grizzly Bears",
            "Vampire Nighthawk",
        ],
        &["Rabid Bite", "Reverberate"],
        &[],
        &["Hill Giant", "Colossal Dreadmaw"],
        &[],
    );
    let mine = permanent(One, 3).target();
    let hawk = permanent(One, 4).target();
    let giant = permanent(Two, 0).target();
    let dino = permanent(Two, 1).target();
    let victim = g.choose_hand_modes(One, 0).unwrap();
    assert_eq!(victim[0].targets, [(hawk, 1)]);
    g.cast_target_clauses(One, CastFrom::Hand(0), &[&[mine], &[giant]])
        .unwrap();
    let spell = g.stack_targets().next().unwrap().1;
    g.cast_without_paying(One, 0, spell).unwrap();
    g.resolve_copy_spell_targets(&[hawk, dino]).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 22);
    assert_eq!(g.player(Two).graveyard[0].name, "Colossal Dreadmaw");
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 2);
    assert_eq!(g.player(One).battlefield[4].marked_damage(), 0);
}

#[test]
fn creature_land_animations_and_stickers_use_the_most_recent_base_setting() {
    let mut g = game(
        &["Mutavault", "Forest", "Forest", "Forest"],
        &["Life and Limb"],
    );
    let land = permanent(One, 0);
    let mutavault = |g: &Game| g.player(One).battlefield[0].power_toughness();
    let first = pt_placement(&g, land, "STK10");
    g.place_sticker(One, first.id, land, 0, true).unwrap();
    assert_eq!(mutavault(&g), None);
    g.activate_animation(land).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(mutavault(&g), Some((2, 2)));
    let second = pt_placement(&g, land, "STK9");
    g.place_sticker(One, second.id, land, 0, true).unwrap();
    assert_eq!(mutavault(&g), Some((1, 4)));
    // Mutavault has all creature types, so Life and Limb sets its base P/T to 1/1.
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(mutavault(&g), Some((1, 1)));
    g.activate_animation(land).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(mutavault(&g), Some((2, 2)));
    assert_eq!(g.player(One).battlefield[0].card.stickers().len(), 2);
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].sticker_stats(), Some((1, 4)));
}

#[test]
fn the_main_phase_picker_holds_a_bite_for_a_larger_attacker_but_an_explicit_cast_can_mark_damage() {
    let mut g = sticker_game(
        &["Forest", "Forest", "Forest", "Grizzly Bears"],
        &["Finishing Move"],
        &[],
        &["Colossal Dreadmaw"],
        &[],
    );
    assert_eq!(forge_native::duel::choose_main_spell(&g), None);
    assert!(g.choose_hand_modes(One, 0).is_none());
    g.cast_main(0, Target::None).unwrap();
    g.resolve_sticker_spell(None).unwrap();
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 2);
    assert_eq!(g.player(One).tickets, 2);
}

#[test]
fn the_counter_in_hunters_edge_is_on_its_source_before_damage_and_survives_cleanup() {
    let mut g = sticker_game(
        &["Forest", "Forest", "Forest", "Forest", "Grizzly Bears"],
        &["Hunter's Edge"],
        &["Forest"; 2],
        &["Hill Giant"],
        &["Mountain"; 2],
    );
    g.cast_target_clauses(
        One,
        CastFrom::Hand(0),
        &[&[permanent(One, 4).target()], &[permanent(Two, 0).target()]],
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Hill Giant");
    while g.active == One {
        g.advance().unwrap();
        g.resolve_stack().unwrap();
    }
    assert_eq!(g.player(One).battlefield[4].plus_one_counters, 1);
    assert_eq!(g.player(One).battlefield[4].power_toughness(), Some((3, 3)));
}
