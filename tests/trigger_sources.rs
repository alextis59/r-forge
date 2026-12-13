use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CombatDefender, Game, Phase, Player,
        Seat::{One, Three, Two},
        TableAttack, Target, board_ability,
        card_identity::PlayerZone,
        cast_restriction::EntryChoice,
        depths::PermanentRef,
        player_effect::PlayerEffect,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn preston_copies_uncast_nontokens_and_can_sacrifice_five_illusions_to_exile() {
    let mut p = Player::default();
    add_permanents(&mut p, "Plains", 3);
    p.put_in_play(card("Forest"));
    p.put_in_play(card("Preston, the Vanisher"));
    p.hand = vec![card("Runeclaw Bear"); 6];
    p.hand[5].types = "Artifact Creature Time Lord Doctor";
    let mut q = Player::default();
    q.put_in_play(card("Forest"));
    q.put_in_play(card("Sol Ring"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(
        game.stack_size(),
        0,
        "a cast creature doesn't trigger Preston"
    );
    for _ in 0..5 {
        game.put_from_hand_onto_battlefield(One, 0).unwrap();
        assert_eq!(game.stack_size(), 1);
        game.resolve_top().unwrap();
        assert_eq!(
            game.stack_size(),
            0,
            "the token copy doesn't trigger Preston"
        );
    }

    let body = &game.player(One).battlefield;
    let illusions: Vec<_> = body
        .iter()
        .filter(|b| b.card.is_token && b.card.has_type("Illusion"))
        .map(|b| b.id)
        .collect();
    assert_eq!(illusions.len(), 5);
    let replaced = body
        .iter()
        .find(|b| b.card.is_token && b.card.has_type("Artifact"))
        .unwrap();
    assert!(replaced.card.has_type("Illusion"));
    assert!(!replaced.card.has_type("Time Lord"));
    assert!(!replaced.card.has_type("Doctor"));
    let source = PermanentRef {
        controller: One,
        id: body
            .iter()
            .find(|b| b.card.name == "Preston, the Vanisher")
            .unwrap()
            .id,
    };
    let at = |i: usize| board_ability::Play {
        source,
        ability: 0,
        targets: board_ability::Targets::One(PermanentRef {
            controller: Two,
            id: game.player(Two).battlefield[i].id,
        }),
    };
    let ring = at(1);
    let land = at(0);
    assert!(
        game.activate_board_ability_sacrificing(land, &illusions)
            .is_err()
    );
    assert!(
        game.activate_board_ability_sacrificing(ring, &illusions[..4])
            .is_err()
    );
    assert!(
        game.activate_board_ability_sacrificing(ring, &[illusions[0]; 5])
            .is_err()
    );
    assert_eq!(game.stack_size(), 0);
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        5
    );
    game.activate_board_ability_sacrificing(ring, &illusions)
        .unwrap();
    assert!(!game.player(One).battlefield.iter().any(|b| b.card.is_token));
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).exile[0].name, "Sol Ring");
    assert_eq!(game.player(Two).battlefield[0].card.name, "Forest");
}

#[test]
fn dack_gives_each_creature_to_a_different_opponent_and_they_attack_elsewhere() {
    let mut p = Player::default();
    p.hand.push(card("Dack Fayden, Helping Hand"));
    p.library = vec![card("Plains"); 12];
    p.library
        .extend([card("Grizzly Bears"), card("Plains"), card("Runeclaw Bear")]);
    let mut other = Player::default();
    other.library = vec![card("Forest"); 12];
    let mut game =
        Game::before_table_play([other.clone(), p, other].into(), Two, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    game.put_from_hand_onto_battlefield(Two, 0).unwrap();
    assert!(game.resolve_goad_recipients(|_, _| One).is_err());
    assert_eq!(game.stack_size(), 1);
    assert!(game.player(One).battlefield.is_empty());
    assert_eq!(game.player(Two).library.len(), 15);
    game.resolve_goad_recipients(|card, choices| {
        if card.name == "Runeclaw Bear" {
            assert_eq!(choices, &[One, Three]);
            One
        } else {
            assert_eq!(card.name, "Grizzly Bears");
            assert_eq!(choices, &[Three]);
            Three
        }
    })
    .unwrap();
    assert_eq!(game.player(Two).library.len(), 13);
    assert_eq!(game.player(One).battlefield[0].card.owner, Some(Two));
    assert_eq!(game.player(Three).battlefield[0].card.owner, Some(Two));
    assert!(game.player(One).battlefield[0].is_goaded_by(Two));
    assert!(game.player(Three).battlefield[0].is_goaded_by(Two));
    while game.active != Three || game.phase != Phase::Combat {
        game.advance().unwrap();
        game.resolve_stack().unwrap();
    }
    let attack = |target| TableAttack {
        attacker: PermanentRef {
            controller: Three,
            id: game.player(Three).battlefield[0].id,
        },
        defender: CombatDefender::Player(target),
    };
    assert!(game.validate_table_attackers(&[]).is_err());
    assert!(game.validate_table_attackers(&[attack(Two)]).is_err());
    game.declare_table_attackers(&[attack(One)]).unwrap();
}

fn add_permanents(p: &mut Player<'static>, name: &str, count: usize) {
    for _ in 0..count {
        p.put_in_play(card(name));
    }
}

fn throne(game: &mut Game<'static>, ty: &str) -> u64 {
    let physical = game
        .with_entry_choices(&[(One, EntryChoice::CreatureType(ty))], |g| {
            Ok(g.add_card_to_zone(One, PlayerZone::Battlefield, card("Roaming Throne")))
        })
        .unwrap();
    let body = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(physical))
        .unwrap();
    assert_eq!(body.chosen_creature_type(), Some(ty));
    assert!(body.card.has_type(ty));
    assert!(body.card.has_type("Golem"));
    body.id
}

#[test]
fn bifur_as_the_third_historic_permanent_gets_two_separately_targeted_entry_triggers() {
    let mut p = Player::default();
    add_permanents(&mut p, "Plains", 6);
    add_permanents(&mut p, "Sol Ring", 2);
    p.hand.push(card("Bifur, Melodic Rider"));
    let mut q = Player::default();
    q.put_in_play(card("Grizzly Bears"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;

    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).has_effect(PlayerEffect::EnduringStory));
    assert_eq!(game.stack_size(), 2);

    let bear = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    game.choose_triggered_counter_target(bear).unwrap();
    game.resolve_top().unwrap();
    let bifur = PermanentRef {
        controller: One,
        id: game.player(One).battlefield.last().unwrap().id,
    };
    game.choose_triggered_counter_target(bifur).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).battlefield[0].plus_one_counters, 1);
    assert_eq!(
        game.player(One)
            .battlefield
            .last()
            .unwrap()
            .plus_one_counters,
        1
    );
}

#[test]
fn bifur_entry_counts_match_the_reference_as_story_and_thrones_are_added() {
    for (rings, thrones, expected) in [(0, 0, 1), (1, 0, 1), (2, 0, 2), (1, 1, 3), (0, 2, 4)] {
        let mut p = Player::default();
        add_permanents(&mut p, "Plains", 6);
        add_permanents(&mut p, "Sol Ring", rings);
        p.hand.push(card("Bifur, Melodic Rider"));
        let mut game = Game::new([p, Player::default()]);
        game.phase = Phase::Main1;
        for _ in 0..thrones {
            throne(&mut game, "Dwarf");
        }
        game.cast_main(0, Target::None).unwrap();
        game.resolve_top().unwrap();
        assert_eq!(
            game.player(One).has_effect(PlayerEffect::EnduringStory),
            rings + thrones >= 2
        );
        assert_eq!(
            game.stack_size(),
            expected,
            "{rings} Rings and {thrones} Thrones"
        );
    }
}

#[test]
fn the_story_and_two_matching_thrones_add_independent_attack_triggers() {
    let mut p = Player::default();
    p.put_in_play(card("Bifur, Melodic Rider"));
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Combat;
    let mut without_story = game.clone();
    without_story.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(without_story.stack_size(), 1);

    throne(&mut game, "Dwarf");
    throne(&mut game, "Dwarf");
    game.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(game.stack_size(), 4);
    let bifur = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    for i in 1..=4 {
        game.choose_triggered_counter_target(bifur).unwrap();
        game.resolve_top().unwrap();
        assert_eq!(game.player(One).battlefield[0].plus_one_counters, i);
    }
}

#[test]
fn a_throne_uses_the_sources_creature_type_for_a_spell_cast_trigger() {
    let mut p = Player::default();
    p.put_in_play(card("Monastery Swiftspear"));
    p.put_in_play(card("Mountain"));
    p.hand.push(card("Lightning Bolt"));
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    throne(&mut game, "Human");
    throne(&mut game, "Dwarf");
    game.cast_main(0, Target::Player(Two)).unwrap();
    assert_eq!(game.stack_size(), 3);
    game.resolve_stack().unwrap();
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((3, 4))
    );
    assert_eq!(game.player(Two).life, 17);
}

#[test]
fn a_throne_dying_simultaneously_still_adds_a_death_trigger_for_another_creature() {
    let mut p = Player::default();
    p.put_in_play(card("Doomed Dissenter"));
    add_permanents(&mut p, "Plains", 4);
    p.hand.push(card("Wrath of God"));
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    throne(&mut game, "Human");
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    assert_eq!(
        game.player(One)
            .graveyard
            .iter()
            .filter(|c| c.has_type("Creature"))
            .count(),
        2
    );
    game.resolve_stack().unwrap();
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Zombie"))
            .count(),
        2
    );
}

#[test]
fn a_throne_doubles_another_matching_thrones_ward_but_its_own_rule_excludes_itself() {
    let mut opponent = Player::default();
    add_permanents(&mut opponent, "Mountain", 1);
    opponent.hand.push(card("Lightning Bolt"));
    let mut game = Game::with_starting_player([Player::default(), opponent], Two);
    game.phase = Phase::Main1;

    let first = throne(&mut game, "Golem");
    let mut solo = game.clone();
    let target = Target::Creature {
        controller: One,
        id: first,
    };
    solo.cast_main(0, target).unwrap();
    assert_eq!(solo.stack_size(), 2);

    throne(&mut game, "Golem");
    game.cast_main(0, target).unwrap();
    assert_eq!(game.stack_size(), 3);
    game.resolve_ward(None).unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[0].marked_damage(), 0);
}
